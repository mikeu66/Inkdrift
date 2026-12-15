//! Port of `lib/validate-todos.js`.
//!
//! Works on `serde_json::Value` rather than a typed struct on purpose: the JS
//! validator is the specification, and it has JavaScript semantics (truthiness,
//! `undefined` vs `null`, UTF-16 string lengths) that a typed `Deserialize`
//! would silently change. Each check below mirrors one JS check, in the same
//! order, with the same error message.

use serde_json::Value;

pub const STAGES: [&str; 6] = [
    "brainstorm",
    "planning",
    "development",
    "refinement",
    "testing",
    "done",
];
const PRIORITIES: [&str; 3] = ["high", "medium", "low"];
const ALLOWED_KEYS: [&str; 14] = [
    "id",
    "text",
    "completed",
    "notes",
    "priority",
    "inProgress",
    "createdAt",
    "subtasks",
    "stage",
    "deletedAt",
    "order",
    "brainstormResult",
    "actionItems",
    "manualActionItems",
];
pub const MAX_TODOS: usize = 10_000;

/// JavaScript `String.prototype.length`: UTF-16 code units, not bytes or chars.
pub fn js_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// JavaScript truthiness for a JSON value.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// JavaScript `String.prototype.trim()` whitespace: Unicode White_Space plus
/// U+FEFF (byte order mark), which Rust's `char::is_whitespace` leaves out.
fn js_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}')
}

/// JS `typeof x === 'number' && Number.isFinite(x)`. JSON can't encode
/// Infinity or NaN, so any JSON number qualifies.
fn finite_number(v: &Value) -> Option<f64> {
    v.as_f64().filter(|f| f.is_finite())
}

pub fn validate_todos(todos: &Value) -> Result<(), String> {
    let todos = todos
        .as_array()
        .ok_or("Invalid data: todos must be an array")?;
    if todos.len() > MAX_TODOS {
        return Err(format!("Too many todos (max {MAX_TODOS})"));
    }
    for (index, todo) in todos.iter().enumerate() {
        validate_todo(index, todo)?;
    }
    Ok(())
}

fn validate_todo(index: usize, todo: &Value) -> Result<(), String> {
    let err = |msg: &str| Err(format!("Invalid todo at index {index}: {msg}"));
    // `typeof todo !== 'object' || todo === null`: arrays ARE objects in JS,
    // so they pass this check and fail on the missing `text` instead.
    let t = match todo {
        Value::Object(t) => t,
        Value::Array(_) => return err("text must be a string"),
        _ => return err("must be an object"),
    };

    let text = match t.get("text") {
        Some(Value::String(s)) => s,
        _ => return err("text must be a string"),
    };
    if !matches!(t.get("completed"), Some(Value::Bool(_))) {
        return err("completed must be a boolean");
    }
    if js_len(text) > 10_000 {
        return err("text too long (max 10000 chars)");
    }
    if js_trim(text).is_empty() {
        return err("text cannot be empty");
    }

    // `todo.notes && typeof todo.notes !== 'string'`: falsy notes are skipped.
    if truthy(t.get("notes")) {
        match t.get("notes") {
            Some(Value::String(s)) if js_len(s) > 50_000 => {
                return err("notes too long (max 50000 chars)")
            }
            Some(Value::String(_)) => {}
            _ => return err("notes must be a string"),
        }
    }

    // `!== undefined` checks: in JSON, undefined means the key is absent.
    // A present `null` is NOT undefined, so it fails these type checks.
    if let Some(p) = t.get("priority") {
        if !p.as_str().is_some_and(|p| PRIORITIES.contains(&p)) {
            return err(&format!(
                "priority must be one of: {}",
                PRIORITIES.join(", ")
            ));
        }
    }
    if let Some(v) = t.get("inProgress") {
        if !v.is_boolean() {
            return err("inProgress must be a boolean");
        }
    }
    if let Some(v) = t.get("createdAt") {
        if !finite_number(v).is_some_and(|f| f >= 0.0) {
            return err("createdAt must be a valid timestamp");
        }
    }
    if let Some(v) = t.get("id") {
        if !v.is_string() {
            return err("id must be a string");
        }
    }
    if let Some(v) = t.get("subtasks") {
        let Some(subtasks) = v.as_array() else {
            return err("subtasks must be an array");
        };
        if subtasks.len() > 1000 {
            return err("too many subtasks (max 1000)");
        }
    }
    if let Some(v) = t.get("stage") {
        if !v.as_str().is_some_and(|s| STAGES.contains(&s)) {
            return err(&format!("stage must be one of: {}", STAGES.join(", ")));
        }
    }
    if let Some(v) = t.get("deletedAt") {
        if !(v.is_null() || v.is_string()) {
            return err("deletedAt must be a string or null");
        }
    }
    if let Some(v) = t.get("order") {
        if finite_number(v).is_none() {
            return err("order must be a number");
        }
    }
    if let Some(v) = t.get("brainstormResult") {
        let Some(s) = v.as_str() else {
            return err("brainstormResult must be a string");
        };
        if js_len(s) > 100_000 {
            return err("brainstormResult too long (max 100000 chars)");
        }
    }
    if let Some(v) = t.get("actionItems") {
        validate_action_items(index, v)?;
    }

    for key in t.keys() {
        if !ALLOWED_KEYS.contains(&key.as_str()) {
            return err(&format!("unexpected property '{key}'"));
        }
    }
    Ok(())
}

fn validate_action_items(index: usize, v: &Value) -> Result<(), String> {
    let Some(items) = v.as_array() else {
        return Err(format!(
            "Invalid todo at index {index}: actionItems must be an array"
        ));
    };
    if items.len() > 1000 {
        return Err(format!(
            "Invalid todo at index {index}: too many action items (max 1000)"
        ));
    }
    for (item_index, item) in items.iter().enumerate() {
        let prefix = format!("Invalid todo at index {index}, action item {item_index}");
        // JS reads `item.children` on any value: for numbers or strings it is
        // undefined (check skipped); for null it throws a TypeError. Rejecting
        // null keeps "invalid data is never written" without copying the crash.
        let children = match item {
            Value::Null => return Err(format!("{prefix}: must be an object")),
            Value::Object(o) => o.get("children"),
            _ => None,
        };
        let Some(children) = children else { continue };
        let Some(children) = children.as_array() else {
            return Err(format!("{prefix}: children must be an array"));
        };
        if children.len() > 50 {
            return Err(format!("{prefix}: too many children (max 50)"));
        }
        for (child_index, child) in children.iter().enumerate() {
            let child_prefix = format!("{prefix}, child {child_index}");
            let c = match child {
                Value::Object(c) => Some(c),
                Value::Array(_) => None, // typeof [] === 'object' in JS
                _ => return Err(format!("{child_prefix}: must be an object")),
            };
            let Some(text) = c.and_then(|c| c.get("text")).and_then(Value::as_str) else {
                return Err(format!("{child_prefix}: text must be a string"));
            };
            if js_len(text) > 10_000 {
                return Err(format!("{child_prefix}: text too long (max 10000 chars)"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    //! The first 12 tests are 1:1 ports of test/validate-todos.test.js.
    //! The rest pin JavaScript semantics the port must keep.
    use super::*;
    use serde_json::json;

    fn make_todo(overrides: Value) -> Value {
        let mut todo = json!({ "text": "Buy milk", "completed": false });
        for (k, v) in overrides.as_object().unwrap() {
            todo[k] = v.clone();
        }
        todo
    }

    fn rejects(todos: Value, pattern: &str) {
        let err = validate_todos(&todos).expect_err("expected rejection");
        assert!(
            err.contains(pattern),
            "error {err:?} does not contain {pattern:?}"
        );
    }

    #[test]
    fn accepts_a_minimal_valid_todo() {
        assert_eq!(validate_todos(&json!([make_todo(json!({}))])), Ok(()));
    }

    #[test]
    fn accepts_a_todo_with_all_optional_fields() {
        let todo = make_todo(json!({
            "id": "abc-123", "notes": "some notes", "priority": "high", "inProgress": true,
            "createdAt": 1_700_000_000_000u64, "subtasks": [], "stage": "planning", "deletedAt": null,
            "order": 3, "brainstormResult": "# Plan",
            "actionItems": [{ "text": "step 1", "children": [{ "text": "sub-step" }] }],
            "manualActionItems": []
        }));
        assert_eq!(validate_todos(&json!([todo])), Ok(()));
    }

    #[test]
    fn rejects_non_array_input() {
        rejects(json!({}), "must be an array");
    }

    #[test]
    fn rejects_more_than_10000_todos() {
        rejects(
            Value::Array(vec![make_todo(json!({})); 10_001]),
            "Too many todos",
        );
    }

    #[test]
    fn rejects_a_todo_without_text() {
        rejects(json!([{ "completed": false }]), "text must be a string");
    }

    #[test]
    fn rejects_empty_text() {
        rejects(
            json!([make_todo(json!({ "text": "   " }))]),
            "text cannot be empty",
        );
    }

    #[test]
    fn rejects_text_over_10000_chars() {
        rejects(
            json!([make_todo(json!({ "text": "x".repeat(10_001) }))]),
            "text too long",
        );
    }

    #[test]
    fn rejects_non_boolean_completed() {
        rejects(
            json!([make_todo(json!({ "completed": "yes" }))]),
            "completed must be a boolean",
        );
    }

    #[test]
    fn rejects_invalid_priority() {
        rejects(
            json!([make_todo(json!({ "priority": "urgent" }))]),
            "priority must be one of",
        );
    }

    #[test]
    fn rejects_invalid_stage() {
        rejects(
            json!([make_todo(json!({ "stage": "shipping" }))]),
            "stage must be one of",
        );
    }

    #[test]
    fn rejects_invalid_created_at() {
        rejects(
            json!([make_todo(json!({ "createdAt": "yesterday" }))]),
            "createdAt must be a valid timestamp",
        );
        rejects(
            json!([make_todo(json!({ "createdAt": -5 }))]),
            "createdAt must be a valid timestamp",
        );
    }

    #[test]
    fn rejects_unexpected_properties() {
        rejects(
            json!([make_todo(json!({ "constructor": {} }))]),
            "unexpected property",
        );
        rejects(
            json!([make_todo(json!({ "evil": true }))]),
            "unexpected property 'evil'",
        );
    }

    #[test]
    fn rejects_action_item_children_over_the_limit() {
        let children = vec![json!({ "text": "c" }); 51];
        rejects(
            json!([make_todo(
                json!({ "actionItems": [{ "text": "step", "children": children }] })
            )]),
            "too many children",
        );
    }

    #[test]
    fn rejects_action_item_child_without_text() {
        rejects(
            json!([make_todo(
                json!({ "actionItems": [{ "text": "step", "children": [{}] }] })
            )]),
            "text must be a string",
        );
    }

    // ---- JavaScript-semantics parity ----

    #[test]
    fn exact_error_message_matches_js() {
        assert_eq!(
            validate_todos(&json!([
                make_todo(json!({})),
                make_todo(json!({ "priority": "urgent" }))
            ])),
            Err("Invalid todo at index 1: priority must be one of: high, medium, low".into())
        );
    }

    #[test]
    fn lengths_are_utf16_code_units() {
        // 5,000 emoji = 10,000 UTF-16 units (allowed) but 20,000 bytes.
        assert_eq!(
            validate_todos(&json!([make_todo(json!({ "text": "😀".repeat(5_000) }))])),
            Ok(())
        );
        rejects(
            json!([make_todo(
                json!({ "text": format!("{}x", "😀".repeat(5_000)) })
            )]),
            "text too long",
        );
    }

    #[test]
    fn trim_treats_bom_as_whitespace_like_js() {
        rejects(
            json!([make_todo(json!({ "text": "\u{feff} \u{3000}\n" }))]),
            "text cannot be empty",
        );
    }

    #[test]
    fn falsy_notes_are_not_type_checked() {
        for notes in [json!(""), json!(null), json!(0), json!(false)] {
            assert_eq!(
                validate_todos(&json!([make_todo(json!({ "notes": notes }))])),
                Ok(())
            );
        }
        rejects(
            json!([make_todo(json!({ "notes": 42 }))]),
            "notes must be a string",
        );
    }

    #[test]
    fn null_is_not_undefined() {
        rejects(
            json!([make_todo(json!({ "priority": null }))]),
            "priority must be one of",
        );
        rejects(
            json!([make_todo(json!({ "id": null }))]),
            "id must be a string",
        );
        assert_eq!(
            validate_todos(&json!([make_todo(json!({ "deletedAt": null }))])),
            Ok(())
        );
    }

    #[test]
    fn proto_key_is_rejected() {
        let todo: Value =
            serde_json::from_str(r#"{"text":"a","completed":false,"__proto__":{"x":1}}"#).unwrap();
        rejects(Value::Array(vec![todo]), "unexpected property '__proto__'");
    }

    #[test]
    fn arrays_count_as_objects_like_js_typeof() {
        rejects(
            json!([[]]),
            "Invalid todo at index 0: text must be a string",
        );
        rejects(
            json!([make_todo(json!({ "actionItems": [{ "children": [[1]] }] }))]),
            "child 0: text must be a string",
        );
    }

    #[test]
    fn non_object_action_items_skip_children_check_like_js() {
        assert_eq!(
            validate_todos(&json!([make_todo(json!({ "actionItems": [1, "x"] }))])),
            Ok(())
        );
    }
}
