//! Files in the user data directory, shared with the Electron app.
//!
//! The directory is the one Electron used (`<config dir>/inkdrift`), so an
//! existing user's tasks and settings are picked up as they are (ADR 0003).

use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

use crate::validate::validate_todos;

/// Electron's `app.getName()` for this app, which names its userData folder.
const ELECTRON_APP_NAME: &str = "inkdrift";

#[derive(Clone)]
pub struct Storage {
    dir: PathBuf,
}

impl Storage {
    pub fn new(config_dir: &Path) -> Self {
        // The perf harness points the app at a throwaway directory.
        let dir =
            crate::perf::user_data_override().unwrap_or_else(|| config_dir.join(ELECTRON_APP_NAME));
        Self { dir }
    }

    #[cfg(test)]
    pub fn at(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn ensure_dir(&self) -> std::io::Result<()> {
        fs::create_dir_all(&self.dir)
    }

    /// Same bytes as `JSON.stringify(value, null, 2)`, including JavaScript's
    /// number formatting (see `JsFormatter`).
    pub fn to_js_json(value: &Value) -> String {
        use serde::Serialize;
        let mut out = Vec::new();
        let mut ser = serde_json::Serializer::with_formatter(&mut out, JsFormatter::new());
        value.serialize(&mut ser).expect("Value always serializes");
        String::from_utf8(out).expect("serde_json writes UTF-8")
    }

    // ---- todos.json ----

    pub fn save_todos(&self, todos: &Value) -> Result<(), String> {
        validate_todos(todos)?;
        self.ensure_dir().map_err(|e| e.to_string())?;
        fs::write(self.path("todos.json"), Self::to_js_json(todos)).map_err(|e| e.to_string())
    }

    /// Like main.js: a missing, unreadable or invalid file loads as `[]`.
    pub fn load_todos(&self) -> Value {
        let empty = Value::Array(vec![]);
        let Ok(text) = fs::read_to_string(self.path("todos.json")) else {
            return empty;
        };
        match serde_json::from_str::<Value>(&text) {
            Ok(todos) => match validate_todos(&todos) {
                Ok(()) => todos,
                Err(e) => {
                    eprintln!("Error loading todos: {e}");
                    empty
                }
            },
            Err(e) => {
                eprintln!("Error loading todos: {e}");
                empty
            }
        }
    }

    // ---- settings.json (non-sensitive) ----

    /// Like main.js `loadSettings`: anything unreadable becomes `{}`.
    pub fn load_settings(&self) -> Map<String, Value> {
        fs::read_to_string(self.path("settings.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    }

    /// Like main.js `saveSettings`: never writes the legacy plain-text key.
    pub fn save_settings(&self, settings: &Map<String, Value>) -> bool {
        let mut safe = settings.clone();
        safe.remove("anthropicApiKey");
        self.ensure_dir().is_ok()
            && fs::write(
                self.path("settings.json"),
                Self::to_js_json(&Value::Object(safe)),
            )
            .is_ok()
    }

    pub fn write_raw(&self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.ensure_dir()?;
        fs::write(self.path(name), bytes)
    }
}

/// `Number.prototype.toString` for a double: what JSON.stringify writes.
/// serde_json differs for -0 ("-0.0" vs "0"), integral floats ("2.0" vs
/// "2") and exponents ("1e300" vs "1e+300", "1.5e-7" vs "1.5e-7").
pub fn js_number(f: f64) -> String {
    if f == 0.0 {
        return "0".into(); // also -0
    }
    if !f.is_finite() {
        return "null".into(); // JSON.stringify(Infinity) === "null"
    }
    // Shortest round-trip digits in scientific form, e.g. "-1.5e-7".
    let sci = format!("{:e}", f.abs());
    let (mantissa, exp) = sci.split_once('e').expect("{:e} always has an exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exp.parse::<i32>().expect("integer exponent") + 1; // position of the decimal point
    let body = if k <= n && n <= 21 {
        format!("{digits}{}", "0".repeat((n - k) as usize))
    } else if 0 < n && n <= 21 {
        format!("{}.{}", &digits[..n as usize], &digits[n as usize..])
    } else if -6 < n && n <= 0 {
        format!("0.{}{digits}", "0".repeat((-n) as usize))
    } else {
        let e = n - 1;
        let sign = if e < 0 { '-' } else { '+' };
        let m = if k == 1 {
            digits.clone()
        } else {
            format!("{}.{}", &digits[..1], &digits[1..])
        };
        format!("{m}e{sign}{}", e.abs())
    };
    if f < 0.0 {
        format!("-{body}")
    } else {
        body
    }
}

/// serde_json's pretty printer (2-space indent, like JSON.stringify's `2`)
/// with JavaScript number formatting for floats. Integers parsed as i64/u64
/// already print identically.
pub struct JsFormatter(serde_json::ser::PrettyFormatter<'static>);

impl JsFormatter {
    pub fn new() -> Self {
        Self(serde_json::ser::PrettyFormatter::with_indent(b"  "))
    }
}

impl Default for JsFormatter {
    fn default() -> Self {
        Self::new()
    }
}

impl serde_json::ser::Formatter for JsFormatter {
    fn write_f64<W: ?Sized + std::io::Write>(
        &mut self,
        w: &mut W,
        value: f64,
    ) -> std::io::Result<()> {
        w.write_all(js_number(value).as_bytes())
    }
    fn begin_array<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.begin_array(w)
    }
    fn end_array<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.end_array(w)
    }
    fn begin_array_value<W: ?Sized + std::io::Write>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.0.begin_array_value(w, first)
    }
    fn end_array_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.end_array_value(w)
    }
    fn begin_object<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.begin_object(w)
    }
    fn end_object<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.end_object(w)
    }
    fn begin_object_key<W: ?Sized + std::io::Write>(
        &mut self,
        w: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.0.begin_object_key(w, first)
    }
    fn begin_object_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.begin_object_value(w)
    }
    fn end_object_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        self.0.end_object_value(w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let s = Storage::at(dir.path());
        let todos = json!([{ "id": "1", "text": "a", "completed": false, "order": 0 }]);
        s.save_todos(&todos).unwrap();
        assert_eq!(s.load_todos(), todos);
    }

    #[test]
    fn invalid_todos_are_never_written() {
        let dir = tempfile::tempdir().unwrap();
        let s = Storage::at(dir.path());
        assert!(s
            .save_todos(&json!([{ "text": "" , "completed": false }]))
            .is_err());
        assert!(!s.path("todos.json").exists());
    }

    #[test]
    fn corrupt_or_invalid_file_loads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let s = Storage::at(dir.path());
        fs::write(s.path("todos.json"), "{not json").unwrap();
        assert_eq!(s.load_todos(), json!([]));
        fs::write(
            s.path("todos.json"),
            r#"[{"text":"a","completed":false,"evil":1}]"#,
        )
        .unwrap();
        assert_eq!(s.load_todos(), json!([]));
    }

    #[test]
    fn output_matches_js_json_stringify_byte_for_byte() {
        // Expected text produced by node: JSON.stringify(value, null, 2)
        let value: Value = serde_json::from_str(
            r#"[{"text":"Ünïcode ✓ \"quoted\"\n","completed":false,"createdAt":1797296472614,"order":2.5,"notes":"","subtasks":[],"actionItems":[{"children":[]}]}]"#,
        ).unwrap();
        let expected = "[\n  {\n    \"text\": \"Ünïcode ✓ \\\"quoted\\\"\\n\",\n    \"completed\": false,\n    \"createdAt\": 1797296472614,\n    \"order\": 2.5,\n    \"notes\": \"\",\n    \"subtasks\": [],\n    \"actionItems\": [\n      {\n        \"children\": []\n      }\n    ]\n  }\n]";
        assert_eq!(Storage::to_js_json(&value), expected);
    }

    #[test]
    fn numbers_format_like_javascript() {
        // Expected values from node: String(x)
        let cases = [
            (-0.0, "0"),
            (2.0, "2"),
            (1.5, "1.5"),
            (0.1, "0.1"),
            (1e21, "1e+21"),
            (1e20, "100000000000000000000"),
            (123456.789, "123456.789"),
            (1e-6, "0.000001"),
            (1e-7, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (1e300, "1e+300"),
            (-2.5e-10, "-2.5e-10"),
            (5e-324, "5e-324"),
            (1.7976931348623157e308, "1.7976931348623157e+308"),
            (0.000123, "0.000123"),
            (-42.0, "-42"),
        ];
        for (f, expected) in cases {
            assert_eq!(js_number(f), expected, "for {f:e}");
        }
    }

    #[test]
    fn settings_never_store_the_plain_text_key() {
        let dir = tempfile::tempdir().unwrap();
        let s = Storage::at(dir.path());
        let mut m = Map::new();
        m.insert("aiProvider".into(), json!("ollama"));
        m.insert("anthropicApiKey".into(), json!("sk-ant-secret"));
        assert!(s.save_settings(&m));
        let text = fs::read_to_string(s.path("settings.json")).unwrap();
        assert!(!text.contains("sk-ant"));
        assert_eq!(s.load_settings().get("aiProvider"), Some(&json!("ollama")));
    }
}
