//! Differential-testing helper: one JSON document per line on stdin; prints
//! one JSON result per line: {"ok":true,"saved":"<JSON.stringify(v,null,2)>"}
//! or {"ok":false,"error":"..."}. Driven by scripts/parity/differential.py.
use std::io::{BufRead, Write};

fn main() {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in std::io::stdin().lock().lines() {
        let value: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
        let result = match inkdrift_lib::validate::validate_todos(&value) {
            Ok(()) => {
                serde_json::json!({ "ok": true, "saved": inkdrift_lib::storage::Storage::to_js_json(&value) })
            }
            Err(e) => serde_json::json!({ "ok": false, "error": e }),
        };
        writeln!(out, "{result}").unwrap();
    }
}
