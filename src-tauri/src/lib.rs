//! InkDrift's Rust backend: the Tauri replacement for main.js.
//!
//! Each `#[tauri::command]` below is the port of one `ipcMain.handle` channel
//! in main.js and returns the same JSON shape, so the unchanged app.js (via
//! bridge/tauri-bridge.js) cannot tell the two backends apart.

mod ai;
mod keys;
mod oscrypt;
pub mod perf;
pub mod storage;
pub mod validate;

use serde_json::{json, Map, Value};
use std::sync::Mutex;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

use crate::ai::{OllamaError, PingCache, RateLimiter};
use crate::keys::KeyStore;
use crate::storage::Storage;
use crate::validate::{js_len, validate_todos};

const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;

/// Lazy Claude client state, as in main.js: the keychain is only touched when
/// the user actually uses Claude, never at startup.
#[derive(Default)]
struct Claude {
    initialized: bool,
    api_key: Option<String>,
}

struct AppState {
    storage: Storage,
    keys: KeyStore,
    http: reqwest::Client,
    claude: Mutex<Claude>,
    rate: Mutex<RateLimiter>,
    ping: Mutex<PingCache>,
}

struct AiSettings {
    provider: &'static str,
    ollama_base_url: String,
    ollama_model: String,
}

impl AppState {
    /// main.js `getAiProviderSettings`.
    fn ai_settings(&self) -> AiSettings {
        let s = self.storage.load_settings();
        let text = |k: &str| {
            s.get(k)
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
                .map(String::from)
        };
        AiSettings {
            provider: if s.get("aiProvider").and_then(Value::as_str) == Some("ollama") {
                "ollama"
            } else {
                "anthropic"
            },
            ollama_base_url: text("ollamaBaseUrl")
                .unwrap_or_else(|| ai::DEFAULT_OLLAMA_BASE_URL.into()),
            ollama_model: text("ollamaModel").unwrap_or_default(),
        }
    }

    fn env_key() -> Option<String> {
        std::env::var("ANTHROPIC_API_KEY")
            .ok()
            .filter(|k| !k.is_empty())
    }

    /// main.js `initializeClaudeClient`.
    fn reload_key(&self) -> bool {
        let key = self.keys.load().or_else(Self::env_key);
        let available = key.is_some();
        self.claude.lock().unwrap().api_key = key;
        available
    }

    /// main.js `ensureClaudeClientInitialized`, including the one-time move of
    /// a legacy plain-text key out of settings.json.
    fn ensure_claude(&self) -> Option<String> {
        {
            let c = self.claude.lock().unwrap();
            if c.initialized {
                return c.api_key.clone();
            }
        }
        self.claude.lock().unwrap().initialized = true;
        let mut settings = self.storage.load_settings();
        if let Some(Value::String(plain)) = settings.get("anthropicApiKey").cloned() {
            if !plain.is_empty() {
                eprintln!("Plain-text API key found, migrating to secure storage...");
                let _ = self.keys.save(&plain);
                settings.remove("anthropicApiKey");
                self.storage.save_settings(&settings);
            }
        }
        self.reload_key();
        self.claude.lock().unwrap().api_key.clone()
    }

    async fn ollama_reachable(&self, base_url: &str) -> bool {
        if let Some(cached) = self.ping.lock().unwrap().get(base_url) {
            return cached;
        }
        let reachable = self
            .http
            .get(format!("{base_url}/api/tags"))
            .timeout(ai::OLLAMA_PING_TIMEOUT)
            .send()
            .await
            .is_ok_and(|r| r.status().is_success());
        self.ping.lock().unwrap().set(base_url, reachable);
        reachable
    }
}

fn today_utc() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

// ------------------------------------------------------------------ storage

#[tauri::command]
fn save_todos(state: State<'_, AppState>, todos: Value) -> Result<Value, String> {
    // The bridge checks this too; the backend never trusts the renderer.
    if js_len(&todos.to_string()) > 10 * 1024 * 1024 {
        return Err("Todos data too large (max 10MB)".into());
    }
    state
        .storage
        .save_todos(&todos)
        .map(|_| json!({ "success": true }))
}

#[tauri::command]
fn load_todos(state: State<'_, AppState>) -> Value {
    state.storage.load_todos()
}

#[tauri::command]
fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

// ------------------------------------------------------------------ dialogs

#[tauri::command]
async fn export_todos(app: AppHandle, todos: Value) -> Result<Value, String> {
    validate_todos(&todos)?;
    let picked = app
        .dialog()
        .file()
        .set_title("Export Tasks")
        .set_file_name(format!("todos-backup-{}.json", today_utc()))
        .add_filter("JSON Files", &["json"])
        .add_filter("All Files", &["*"])
        .blocking_save_file();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return Ok(json!({ "success": false, "cancelled": true }));
    };
    let export = json!({
        "version": "1.0.0",
        "exportDate": chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string(),
        "appVersion": app.package_info().version.to_string(),
        "todos": todos,
    });
    std::fs::write(&path, Storage::to_js_json(&export)).map_err(|e| e.to_string())?;
    Ok(json!({ "success": true, "filePath": path }))
}

/// Parse and validate an import file (split out for tests).
fn parse_import(text: &str) -> Result<Value, (String, &'static str)> {
    let data: Value = serde_json::from_str(text).map_err(|e| (e.to_string(), "INVALID_JSON"))?;
    let todos = if data.is_array() {
        data.clone()
    } else if data
        .get("version")
        .is_some_and(|v| !v.is_null() && v != &json!("") && v != &json!(false))
        && data.get("todos").is_some_and(Value::is_array)
    {
        data["todos"].clone()
    } else {
        return Err((
            "Invalid file format: expected todo array or export metadata object".into(),
            "VALIDATION_ERROR",
        ));
    };
    validate_todos(&todos).map_err(|e| (e, "VALIDATION_ERROR"))?;
    let or_null = |k: &str| {
        data.get(k)
            .filter(|v| !v.is_null() && *v != &json!(""))
            .cloned()
            .unwrap_or(Value::Null)
    };
    Ok(json!({
        "success": true,
        "count": todos.as_array().map_or(0, Vec::len),
        "todos": todos,
        "metadata": {
            "version": data.get("version").filter(|v| !v.is_null() && *v != &json!("")).cloned().unwrap_or(json!("legacy")),
            "exportDate": or_null("exportDate"),
            "appVersion": or_null("appVersion"),
        }
    }))
}

#[tauri::command]
async fn import_todos(app: AppHandle) -> Value {
    let picked = app
        .dialog()
        .file()
        .set_title("Import Tasks")
        .add_filter("JSON Files", &["json"])
        .add_filter("All Files", &["*"])
        .blocking_pick_file();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return json!({ "success": false, "cancelled": true });
    };
    let result = (|| {
        let size = std::fs::metadata(&path)
            .map_err(|e| (e.to_string(), "VALIDATION_ERROR"))?
            .len();
        if size > MAX_FILE_BYTES {
            return Err(("File too large (max 10MB)".to_string(), "VALIDATION_ERROR"));
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| (e.to_string(), "VALIDATION_ERROR"))?;
        parse_import(&text)
    })();
    result.unwrap_or_else(
        |(error, kind)| json!({ "success": false, "error": error, "errorType": kind }),
    )
}

#[tauri::command]
async fn save_brainstorm_file(
    app: AppHandle,
    content: String,
    suggested_filename: Option<String>,
) -> Value {
    let name = suggested_filename
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("project-plan-{}.md", today_utc()));
    let picked = app
        .dialog()
        .file()
        .set_title("Save Project Plan")
        .set_file_name(name)
        .add_filter("Markdown Files", &["md"])
        .add_filter("All Files", &["*"])
        .blocking_save_file();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else {
        return json!({ "success": false, "cancelled": true });
    };
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|_| std::fs::write(&path, content));
    match written {
        Ok(()) => json!({ "success": true, "filePath": path }),
        Err(e) => json!({ "success": false, "error": e.to_string() }),
    }
}

// ----------------------------------------------------------------------- AI

#[tauri::command]
async fn call_claude(state: State<'_, AppState>, params: Value) -> Result<Value, String> {
    let settings = state.ai_settings();
    let outcome: Result<Value, String> = async {
        let system_prompt = params.get("systemPrompt").and_then(Value::as_str);
        let messages = params.get("messages").and_then(Value::as_array).ok_or("Invalid params: messages must be an array")?;
        let options: Map<String, Value> = params.get("options").and_then(Value::as_object).cloned().unwrap_or_default();

        if system_prompt.is_some_and(|s| js_len(s) > 10_000) {
            return Err("System prompt too long (max 10000 characters)".into());
        }
        if messages.len() > 50 {
            return Err("Too many messages (max 50)".into());
        }
        if messages.iter().any(|m| m.get("content").and_then(Value::as_str).is_some_and(|c| js_len(c) > 50_000)) {
            return Err("Message content too long (max 50000 characters)".into());
        }

        if settings.provider == "ollama" {
            if settings.ollama_model.is_empty() {
                return Err("No Ollama model selected. Choose one in Settings.".into());
            }
            let text = ai::call_ollama(&state.http, system_prompt, messages, &options, &settings.ollama_base_url, &settings.ollama_model)
                .await
                .map_err(|e| ai::friendly_ollama_error(&e, &settings.ollama_base_url, &settings.ollama_model))?;
            return Ok(json!(text));
        }

        let key = state
            .ensure_claude()
            .ok_or("Claude client not initialized. Please configure your API key in Settings.")?;
        {
            let mut rate = state.rate.lock().unwrap();
            if !rate.can_make_call() {
                let (per_min, per_hour) = rate.remaining();
                return Err(format!(
                    "Rate limit exceeded. Please wait before making more requests. Remaining: {per_min}/min, {per_hour}/hour"
                ));
            }
            rate.record_call();
        }
        ai::call_claude(&state.http, &key, system_prompt, messages, &options).await
    }
    .await;
    Ok(match outcome {
        Ok(text) => json!({ "success": true, "text": text }),
        Err(error) => json!({ "success": false, "error": error }),
    })
}

#[tauri::command]
async fn check_claude_available(state: State<'_, AppState>) -> Result<Value, String> {
    let settings = state.ai_settings();
    if settings.provider == "ollama" {
        let reachable = state.ollama_reachable(&settings.ollama_base_url).await;
        return Ok(json!({
            "available": reachable && !settings.ollama_model.is_empty(),
            "provider": "ollama",
            "ollamaReachable": reachable,
            "ollamaModel": settings.ollama_model,
        }));
    }
    let has_secure = state.keys.has_secure_key();
    let has_env = AppState::env_key().is_some();
    let claude = state.claude.lock().unwrap();
    Ok(json!({
        "available": if claude.initialized { claude.api_key.is_some() } else { has_secure || has_env },
        "provider": "anthropic",
        "hasApiKey": has_secure || has_env,
        "keySource": if has_secure { "secure" } else if has_env { "environment" } else { "none" },
        "isEncrypted": has_secure,
    }))
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Value {
    let has_secure = state.keys.has_secure_key();
    let s = state.ai_settings();
    json!({
        "hasApiKey": has_secure,
        "apiKeyPreview": if has_secure { json!("••••••••••••••••") } else { Value::Null },
        "isEncrypted": has_secure,
        "provider": s.provider,
        "ollamaBaseUrl": s.ollama_base_url,
        "ollamaModel": s.ollama_model,
    })
}

#[tauri::command]
fn save_ai_settings(state: State<'_, AppState>, ai_settings: Value) -> Value {
    let result: Result<(), String> = (|| {
        let input = ai_settings.as_object().ok_or("Invalid settings")?;
        let mut settings = state.storage.load_settings();
        if let Some(p) = input.get("provider") {
            match p.as_str() {
                Some(p @ ("anthropic" | "ollama")) => {
                    settings.insert("aiProvider".into(), json!(p))
                }
                _ => return Err("Invalid provider".into()),
            };
        }
        if let Some(url) = input.get("ollamaBaseUrl") {
            let valid = ai::validate_ollama_base_url(url.as_str().unwrap_or(""))?;
            settings.insert("ollamaBaseUrl".into(), json!(valid));
        }
        if let Some(model) = input.get("ollamaModel") {
            match model.as_str() {
                Some(m) if js_len(m) <= 200 => {
                    settings.insert("ollamaModel".into(), json!(m.trim()))
                }
                _ => return Err("Invalid model name".into()),
            };
        }
        if !state.storage.save_settings(&settings) {
            return Err("Failed to save settings".into());
        }
        state.ping.lock().unwrap().clear();
        Ok(())
    })();
    match result {
        Ok(()) => json!({ "success": true }),
        Err(error) => json!({ "success": false, "error": error }),
    }
}

#[tauri::command]
async fn list_ollama_models(state: State<'_, AppState>, base_url: String) -> Result<Value, String> {
    let result = match ai::validate_ollama_base_url(&base_url) {
        Ok(url) => ai::fetch_ollama_models(&state.http, &url)
            .await
            .map_err(|e| ai::friendly_ollama_error(&e, &base_url, "")),
        Err(e) => Err(e),
    };
    Ok(match result {
        Ok(models) => json!({ "success": true, "models": models }),
        Err(error) => json!({ "success": false, "error": error }),
    })
}

#[tauri::command]
async fn test_ollama_connection(
    state: State<'_, AppState>,
    params: Value,
) -> Result<Value, String> {
    let base_url = params
        .get("baseUrl")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let model = params
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let result = match ai::validate_ollama_base_url(&base_url) {
        Ok(url) => ai::fetch_ollama_models(&state.http, &url)
            .await
            .map_err(|e: OllamaError| ai::friendly_ollama_error(&e, &base_url, &model)),
        Err(e) => Err(e),
    };
    Ok(match result {
        Ok(models) => {
            let found = !model.is_empty() && models.iter().any(|m| m.as_str() == Some(&model));
            json!({ "valid": true, "models": models, "modelFound": found })
        }
        Err(error) => json!({ "valid": false, "error": error }),
    })
}

#[tauri::command]
fn save_api_key(state: State<'_, AppState>, api_key: Option<String>) -> Value {
    state.claude.lock().unwrap().initialized = true;
    match api_key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        Some(key) => {
            // main.js checks `if (!saved)` on an object, which is always truthy,
            // so a failed save still reports success. Ported as is (findings F-07).
            let result = state.keys.save(key);
            let available = state.reload_key();
            let chars: Vec<char> = key.chars().collect();
            let head: String = chars.iter().take(7).collect();
            let tail: String = chars[chars.len().saturating_sub(4)..].iter().collect();
            json!({
                "success": true,
                "claudeAvailable": available,
                "isEncrypted": result.encrypted,
                "apiKeyPreview": format!("{head}...{tail}"),
            })
        }
        None => {
            state.keys.remove();
            state.claude.lock().unwrap().api_key = None;
            json!({ "success": true, "claudeAvailable": false, "isEncrypted": false, "apiKeyPreview": null })
        }
    }
}

#[tauri::command]
async fn test_api_key(state: State<'_, AppState>, api_key: String) -> Result<Value, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Ok(json!({ "valid": false, "error": "No API key provided" }));
    }
    Ok(match ai::test_api_key(&state.http, key).await {
        Ok(()) => json!({ "valid": true }),
        Err(e) if e.is_empty() => json!({ "valid": false, "error": "Invalid API key" }),
        Err(e) => json!({ "valid": false, "error": e }),
    })
}

// --------------------------------------------------------- shell and perf

/// Electron's setWindowOpenHandler: only http(s) and mailto open, externally.
#[tauri::command]
fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    let parsed = url::Url::parse(&url).map_err(|_| format!("Invalid URL blocked: {url}"))?;
    if !matches!(parsed.scheme(), "https" | "http" | "mailto") {
        return Err(format!("Blocked URL protocol: {}:", parsed.scheme()));
    }
    app.opener()
        .open_url(parsed.as_str(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn perf_emit(app: AppHandle, line: String) {
    if perf::enabled() && line.starts_with("INKDRIFT_PERF ") {
        println!("{line}");
        if line.contains("\"event\":\"done\"") {
            app.exit(0);
        }
    }
}

/// Electron's will-navigate guard: the webview may only show the app itself.
fn is_app_url(url: &url::Url) -> bool {
    url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            perf::emit("app_ready");
            let config_dir = app.path().config_dir()?;
            let storage = Storage::new(&config_dir);
            app.manage(AppState {
                keys: KeyStore::new(storage.clone()),
                storage,
                http: reqwest::Client::new(),
                claude: Mutex::new(Claude::default()),
                rate: Mutex::new(RateLimiter::new()),
                ping: Mutex::new(PingCache::default()),
            });
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("To-Do App")
                .inner_size(800.0, 600.0)
                .background_color(tauri::window::Color(0x1a, 0x1a, 0x1a, 0xff))
                .on_navigation(|url| {
                    let allowed = is_app_url(url);
                    if !allowed {
                        eprintln!("Blocked navigation to: {url}");
                    }
                    allowed
                })
                .build()?;
            Ok(())
        })
        .on_page_load(|webview, payload| {
            if payload.event() == PageLoadEvent::Finished {
                perf::emit("did_finish_load");
                if let Some(js) = perf::injection() {
                    let _ = webview.eval(js);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            save_todos,
            load_todos,
            get_app_version,
            export_todos,
            import_todos,
            save_brainstorm_file,
            call_claude,
            check_claude_available,
            get_settings,
            save_ai_settings,
            list_ollama_models,
            test_ollama_connection,
            save_api_key,
            test_api_key,
            open_external,
            perf_emit,
        ])
        .run(tauri::generate_context!())
        .expect("error while running InkDrift");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_accepts_both_formats() {
        let legacy = parse_import(r#"[{"text":"a","completed":false}]"#).unwrap();
        assert_eq!(legacy["count"], 1);
        assert_eq!(legacy["metadata"]["version"], "legacy");
        let wrapped = parse_import(
            r#"{"version":"1.0.0","exportDate":"2026-01-01T00:00:00.000Z","todos":[]}"#,
        )
        .unwrap();
        assert_eq!(wrapped["metadata"]["version"], "1.0.0");
        assert_eq!(wrapped["metadata"]["appVersion"], Value::Null);
    }

    #[test]
    fn import_reports_error_types() {
        assert_eq!(parse_import("{oops").unwrap_err().1, "INVALID_JSON");
        assert_eq!(
            parse_import(r#"{"todos":[]}"#).unwrap_err().1,
            "VALIDATION_ERROR"
        );
        assert_eq!(
            parse_import(r#"[{"text":"","completed":false}]"#)
                .unwrap_err()
                .1,
            "VALIDATION_ERROR"
        );
    }

    #[test]
    fn navigation_is_limited_to_the_app() {
        assert!(is_app_url(
            &url::Url::parse("tauri://localhost/index.html").unwrap()
        ));
        assert!(is_app_url(
            &url::Url::parse("http://tauri.localhost/index.html").unwrap()
        ));
        assert!(!is_app_url(
            &url::Url::parse("https://evil.example/").unwrap()
        ));
        assert!(!is_app_url(&url::Url::parse("file:///etc/passwd").unwrap()));
    }
}
