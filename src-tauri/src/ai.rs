//! AI providers: Anthropic Messages API and a local Ollama server.
//!
//! There is no official Anthropic Rust SDK, so this calls the HTTP API
//! directly and reproduces the parts of `@anthropic-ai/sdk` (v0.39) that the
//! user can observe: default parameters, the retry policy, and the error
//! message format the UI displays.

use serde_json::{json, Map, Value};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const DEFAULT_CLAUDE_MODEL: &str = "claude-haiku-4-5";
pub const DEFAULT_OLLAMA_BASE_URL: &str = "http://localhost:11434";
const ANTHROPIC_URL: &str = "https://api.anthropic.com/v1/messages";
const ANTHROPIC_VERSION: &str = "2023-06-01";
const ANTHROPIC_TIMEOUT: Duration = Duration::from_secs(600); // SDK default
const ANTHROPIC_MAX_RETRIES: u32 = 2; // SDK default
const OLLAMA_GENERATE_TIMEOUT: Duration = Duration::from_millis(120_000);
pub const OLLAMA_PING_TIMEOUT: Duration = Duration::from_millis(1_500);
const OLLAMA_TAGS_TIMEOUT: Duration = Duration::from_millis(5_000);

/// JS `x || fallback` for an optional JSON value.
fn or_default(v: Option<&Value>, fallback: Value) -> Value {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => fallback,
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => fallback,
        Some(Value::String(s)) if s.is_empty() => fallback,
        Some(other) => other.clone(),
    }
}

/// JS `x !== undefined ? x : fallback`: only an absent key falls back.
fn unless_absent(v: Option<&Value>, fallback: Value) -> Value {
    v.cloned().unwrap_or(fallback)
}

fn role_and_content(messages: &[Value]) -> Vec<Value> {
    messages
        .iter()
        .map(|m| {
            json!({ "role": m.get("role").cloned().unwrap_or(Value::Null),
                         "content": m.get("content").cloned().unwrap_or(Value::Null) })
        })
        .collect()
}

// ------------------------------------------------------------------ Ollama

#[derive(Debug)]
pub enum OllamaError {
    Timeout,
    Connect,
    Http { status: u16, message: String },
    Other(String),
}

impl From<reqwest::Error> for OllamaError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_timeout() {
            OllamaError::Timeout
        } else if e.is_decode() {
            OllamaError::Other(e.to_string())
        } else {
            // fetch() throws TypeError for any network-level failure.
            OllamaError::Connect
        }
    }
}

/// main.js `friendlyOllamaError`.
pub fn friendly_ollama_error(e: &OllamaError, base_url: &str, model: &str) -> String {
    match e {
        OllamaError::Timeout => {
            "Ollama request timed out. The model may be too slow for this request.".into()
        }
        OllamaError::Connect => {
            format!("Cannot connect to Ollama at {base_url}. Is Ollama running? Start it with \"ollama serve\".")
        }
        OllamaError::Http { status, message } => {
            let lower = message.to_lowercase();
            // JS: /model .* not found|not found, try pulling/i
            let not_found = lower
                .find("model ")
                .is_some_and(|i| lower[i + "model ".len()..].contains(" not found"))
                || lower.contains("not found, try pulling");
            if *status == 404 || not_found {
                format!("Model \"{model}\" not found. Pull it with \"ollama pull {model}\".")
            } else if message.is_empty() {
                "Unknown Ollama error".into()
            } else {
                message.clone()
            }
        }
        OllamaError::Other(m) if m.is_empty() => "Unknown Ollama error".into(),
        OllamaError::Other(m) => m.clone(),
    }
}

/// main.js `validateOllamaBaseUrl`: origin + path without trailing slashes.
pub fn validate_ollama_base_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("Ollama URL is required".into());
    }
    let parsed = url::Url::parse(trimmed).map_err(|_| "Invalid Ollama URL".to_string())?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err("Ollama URL must use http or https".into());
    }
    Ok(format!(
        "{}{}",
        parsed.origin().ascii_serialization(),
        parsed.path().trim_end_matches('/')
    ))
}

pub async fn call_ollama(
    http: &reqwest::Client,
    system_prompt: Option<&str>,
    messages: &[Value],
    options: &Map<String, Value>,
    base_url: &str,
    model: &str,
) -> Result<String, OllamaError> {
    let mut msgs = Vec::new();
    if let Some(sp) = system_prompt.filter(|s| !s.is_empty()) {
        msgs.push(json!({ "role": "system", "content": sp }));
    }
    msgs.extend(role_and_content(messages));
    let mut body = json!({
        "model": model,
        "stream": false,
        "messages": msgs,
        "options": {
            "num_predict": or_default(options.get("max_tokens"), json!(2048)),
            "temperature": unless_absent(options.get("temperature"), json!(0.7)),
        }
    });
    // JSON-schema `format` rather than "json": small models otherwise tend to
    // return a single object instead of the expected array.
    if options.get("responseFormat").and_then(Value::as_str) == Some("json") {
        body["format"] = json!({
            "type": "array",
            "items": {
                "type": "object",
                "properties": { "text": { "type": "string" }, "hoursNeeded": { "type": "number" } },
                "required": ["text"],
                "additionalProperties": true
            }
        });
    }

    let resp = http
        .post(format!("{base_url}/api/chat"))
        .timeout(OLLAMA_GENERATE_TIMEOUT)
        .json(&body)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        let detail = resp
            .json::<Value>()
            .await
            .ok()
            .and_then(|b| b.get("error").and_then(Value::as_str).map(String::from))
            .unwrap_or_default();
        let message = if detail.is_empty() {
            format!("Ollama request failed (HTTP {})", status.as_u16())
        } else {
            detail
        };
        return Err(OllamaError::Http {
            status: status.as_u16(),
            message,
        });
    }
    let data: Value = resp.json().await?;
    match data.pointer("/message/content").and_then(Value::as_str) {
        Some(text) if !text.is_empty() => Ok(text.to_string()),
        _ => Err(OllamaError::Other("Empty response from Ollama".into())),
    }
}

pub async fn fetch_ollama_models(
    http: &reqwest::Client,
    base_url: &str,
) -> Result<Vec<Value>, OllamaError> {
    let resp = http
        .get(format!("{base_url}/api/tags"))
        .timeout(OLLAMA_TAGS_TIMEOUT)
        .send()
        .await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(OllamaError::Http {
            status: status.as_u16(),
            message: format!("Ollama request failed (HTTP {})", status.as_u16()),
        });
    }
    let data: Value = resp.json().await?;
    Ok(data
        .get("models")
        .and_then(Value::as_array)
        .map(|models| {
            models
                .iter()
                .map(|m| m.get("name").cloned().unwrap_or(Value::Null))
                .collect()
        })
        .unwrap_or_default())
}

/// Reachability cache so per-feature prechecks don't stack latency (10 s).
#[derive(Default)]
pub struct PingCache {
    entry: Option<(String, bool, Instant)>,
}

impl PingCache {
    pub fn get(&self, base_url: &str) -> Option<bool> {
        match &self.entry {
            Some((url, ok, at)) if url == base_url && at.elapsed() < Duration::from_secs(10) => {
                Some(*ok)
            }
            _ => None,
        }
    }
    pub fn set(&mut self, base_url: &str, reachable: bool) {
        self.entry = Some((base_url.to_string(), reachable, Instant::now()));
    }
    pub fn clear(&mut self) {
        self.entry = None;
    }
}

// --------------------------------------------------------------- Anthropic

/// Calls per minute / hour, as in main.js.
pub struct RateLimiter {
    calls: VecDeque<Instant>,
}

impl RateLimiter {
    const PER_MINUTE: usize = 10;
    const PER_HOUR: usize = 60;

    pub fn new() -> Self {
        Self {
            calls: VecDeque::new(),
        }
    }

    fn prune(&mut self) {
        while self
            .calls
            .front()
            .is_some_and(|t| t.elapsed() >= Duration::from_secs(3600))
        {
            self.calls.pop_front();
        }
    }

    fn last_minute(&self) -> usize {
        self.calls
            .iter()
            .filter(|t| t.elapsed() < Duration::from_secs(60))
            .count()
    }

    pub fn can_make_call(&mut self) -> bool {
        self.prune();
        self.last_minute() < Self::PER_MINUTE && self.calls.len() < Self::PER_HOUR
    }

    pub fn record_call(&mut self) {
        self.calls.push_back(Instant::now());
    }

    pub fn remaining(&mut self) -> (usize, usize) {
        self.prune();
        (
            Self::PER_MINUTE.saturating_sub(self.last_minute()),
            Self::PER_HOUR.saturating_sub(self.calls.len()),
        )
    }
}

/// Error text in the SDK's format: "<status> <message or JSON body>".
fn sdk_error_message(status: u16, body: &str) -> String {
    match serde_json::from_str::<Value>(body) {
        Ok(v) => match v.get("message") {
            Some(Value::String(m)) => format!("{status} {m}"),
            Some(other) => format!("{status} {other}"),
            None => format!("{status} {v}"),
        },
        Err(_) if body.is_empty() => format!("{status} status code (no body)"),
        Err(_) => format!("{status} {body}"),
    }
}

fn retryable(status: u16) -> bool {
    matches!(status, 408 | 409 | 429) || status >= 500
}

/// SDK backoff: honour retry-after(-ms) when sane, else 0.5 s doubling to 8 s, minus up to 25% jitter.
fn retry_delay(headers: Option<&reqwest::header::HeaderMap>, attempt: u32) -> Duration {
    if let Some(h) = headers {
        let ms = h
            .get("retry-after-ms")
            .and_then(|v| v.to_str().ok()?.parse::<f64>().ok())
            .or_else(|| {
                h.get("retry-after")
                    .and_then(|v| v.to_str().ok()?.parse::<f64>().ok().map(|s| s * 1000.0))
            });
        if let Some(ms) = ms.filter(|ms| *ms > 0.0 && *ms < 60_000.0) {
            return Duration::from_millis(ms as u64);
        }
    }
    let base = (0.5 * 2f64.powi(attempt as i32)).min(8.0);
    // Jitter without a RNG dependency: sub-second clock noise is plenty here.
    let noise = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let jitter = 1.0 - (noise % 1000) as f64 / 1000.0 * 0.25;
    Duration::from_secs_f64(base * jitter)
}

/// POST /v1/messages with the SDK's retry policy. Returns the parsed body.
async fn messages_create(
    http: &reqwest::Client,
    api_key: &str,
    body: &Value,
) -> Result<Value, String> {
    let mut attempt = 0;
    loop {
        let sent = http
            .post(ANTHROPIC_URL)
            .timeout(ANTHROPIC_TIMEOUT)
            .header("x-api-key", api_key)
            .header("anthropic-version", ANTHROPIC_VERSION)
            .json(body)
            .send()
            .await;
        match sent {
            Ok(resp) if resp.status().is_success() => {
                return resp.json::<Value>().await.map_err(|e| e.to_string());
            }
            Ok(resp) => {
                let status = resp.status().as_u16();
                if retryable(status) && attempt < ANTHROPIC_MAX_RETRIES {
                    tokio::time::sleep(retry_delay(Some(resp.headers()), attempt)).await;
                    attempt += 1;
                    continue;
                }
                let text = resp.text().await.unwrap_or_default();
                return Err(sdk_error_message(status, &text));
            }
            Err(e) => {
                if attempt < ANTHROPIC_MAX_RETRIES {
                    tokio::time::sleep(retry_delay(None, attempt)).await;
                    attempt += 1;
                    continue;
                }
                return Err(if e.is_timeout() {
                    "Request timed out.".into()
                } else {
                    "Connection error.".into()
                });
            }
        }
    }
}

/// The renderer's `callClaude` for the Anthropic provider. Ok(text) can be
/// `null` when the first content block has no text, as in the JS version.
pub async fn call_claude(
    http: &reqwest::Client,
    api_key: &str,
    system_prompt: Option<&str>,
    messages: &[Value],
    options: &Map<String, Value>,
) -> Result<Value, String> {
    let mut body = json!({
        "model": or_default(options.get("model"), json!(DEFAULT_CLAUDE_MODEL)),
        "max_tokens": or_default(options.get("max_tokens"), json!(2048)),
        "temperature": unless_absent(options.get("temperature"), json!(1.0)),
        "messages": role_and_content(messages),
    });
    if let Some(sp) = system_prompt {
        body["system"] = json!(sp);
    }
    let resp = messages_create(http, api_key, &body).await?;
    match resp
        .get("content")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
    {
        Some(first) => Ok(first.get("text").cloned().unwrap_or(Value::Null)),
        None => Err("Empty response from Claude API".into()),
    }
}

/// main.js `test-api-key`: a 10-token request.
pub async fn test_api_key(http: &reqwest::Client, api_key: &str) -> Result<(), String> {
    let body = json!({ "model": DEFAULT_CLAUDE_MODEL, "max_tokens": 10, "messages": [{ "role": "user", "content": "Hi" }] });
    messages_create(http, api_key, &body).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_url_normalisation_matches_js_url() {
        assert_eq!(
            validate_ollama_base_url(" http://localhost:11434/ ").unwrap(),
            "http://localhost:11434"
        );
        assert_eq!(
            validate_ollama_base_url("http://LOCALHOST:80/api//").unwrap(),
            "http://localhost/api"
        );
        assert_eq!(
            validate_ollama_base_url("https://box.lan:443").unwrap(),
            "https://box.lan"
        );
        assert_eq!(
            validate_ollama_base_url("ftp://x").unwrap_err(),
            "Ollama URL must use http or https"
        );
        assert_eq!(
            validate_ollama_base_url("not a url").unwrap_err(),
            "Invalid Ollama URL"
        );
        assert_eq!(
            validate_ollama_base_url("  ").unwrap_err(),
            "Ollama URL is required"
        );
    }

    #[test]
    fn friendly_errors_match_main_js() {
        let url = "http://localhost:11434";
        assert!(friendly_ollama_error(&OllamaError::Connect, url, "m")
            .starts_with("Cannot connect to Ollama at http://localhost:11434."));
        let missing = OllamaError::Http {
            status: 500,
            message: "model 'llama9' not found, try pulling it first".into(),
        };
        assert_eq!(
            friendly_ollama_error(&missing, url, "llama9"),
            "Model \"llama9\" not found. Pull it with \"ollama pull llama9\"."
        );
        let other = OllamaError::Http {
            status: 500,
            message: "out of memory".into(),
        };
        assert_eq!(friendly_ollama_error(&other, url, "m"), "out of memory");
    }

    #[test]
    fn sdk_error_format() {
        let body = r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#;
        assert_eq!(sdk_error_message(401, body), format!("401 {body}"));
        assert_eq!(sdk_error_message(400, r#"{"message":"bad"}"#), "400 bad");
    }

    #[test]
    fn js_defaults() {
        assert_eq!(or_default(Some(&json!(0)), json!(2048)), json!(2048));
        assert_eq!(or_default(Some(&json!(100)), json!(2048)), json!(100));
        assert_eq!(unless_absent(Some(&json!(0)), json!(0.7)), json!(0));
        assert_eq!(unless_absent(None, json!(0.7)), json!(0.7));
    }

    #[test]
    fn rate_limiter_allows_ten_per_minute() {
        let mut rl = RateLimiter::new();
        for _ in 0..10 {
            assert!(rl.can_make_call());
            rl.record_call();
        }
        assert!(!rl.can_make_call());
        assert_eq!(rl.remaining(), (0, 50));
    }
}
