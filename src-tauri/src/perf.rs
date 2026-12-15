//! Perf harness hook: the Tauri twin of the one in main.js.
//!
//! Inert unless `INKDRIFT_PERF_SCRIPT` is set (by perf/harness.py). Then it:
//! - stores data in `INKDRIFT_USER_DATA` instead of the real directory,
//! - prints `INKDRIFT_PERF {json}` event lines to stdout,
//! - injects perf/selfbench.js once the page has loaded, with a console.log
//!   wrapper that forwards the script's own event lines to `perf_emit`.
//!
//! See docs/migration/adr/0002-measurement-methodology.md.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn script_path() -> Option<PathBuf> {
    std::env::var_os("INKDRIFT_PERF_SCRIPT").map(PathBuf::from)
}

pub fn enabled() -> bool {
    script_path().is_some()
}

pub fn user_data_override() -> Option<PathBuf> {
    if enabled() {
        std::env::var_os("INKDRIFT_USER_DATA").map(PathBuf::from)
    } else {
        None
    }
}

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

pub fn emit(event: &str) {
    if enabled() {
        println!("INKDRIFT_PERF {{\"event\":\"{event}\",\"t\":{}}}", now_ms());
    }
}

/// JavaScript to evaluate in the page after load, or None when perf is off.
pub fn injection() -> Option<String> {
    let script = std::fs::read_to_string(script_path()?).ok()?;
    let config = std::env::var("INKDRIFT_PERF_CONFIG").unwrap_or_else(|_| "{}".into());
    Some(format!(
        r#"(() => {{
  const log = console.log.bind(console);
  console.log = (...args) => {{
    if (typeof args[0] === 'string' && args[0].startsWith('INKDRIFT_PERF ')) {{
      window.__TAURI__.core.invoke('perf_emit', {{ line: args[0] }});
    }}
    log(...args);
  }};
}})();
window.__PERF_CONFIG = {config};
{script}"#
    ))
}
