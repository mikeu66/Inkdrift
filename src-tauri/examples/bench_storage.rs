//! Where does save/load time go on the Rust side? Times each backend step on
//! the perf fixtures, outside the webview and IPC.
//!     python3 perf/fixtures.py 5000 /tmp/t5000.json
//!     cargo run --release --example bench_storage -- /tmp/t5000.json
use inkdrift_lib::storage::Storage;
use inkdrift_lib::validate::validate_todos;
use std::time::Instant;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn main() {
    let path = std::env::args().nth(1).expect("fixture path");
    let text = std::fs::read_to_string(&path).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("todos.json");
    let (mut parse, mut validate, mut serialize, mut write) = (vec![], vec![], vec![], vec![]);
    for _ in 0..20 {
        let t = Instant::now();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        parse.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        let _ = validate_todos(&value);
        validate.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        let json = Storage::to_js_json(&value);
        serialize.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        std::fs::write(&out, json).unwrap();
        write.push(t.elapsed().as_secs_f64() * 1e3);
    }
    let (p, v, s, w) = (
        median(parse),
        median(validate),
        median(serialize),
        median(write),
    );
    println!("{{\"bytes\":{},\"parse_ms\":{p:.1},\"validate_ms\":{v:.1},\"serialize_ms\":{s:.1},\"write_ms\":{w:.1},\"save_path_ms\":{:.1},\"load_path_ms\":{:.1}}}",
        text.len(), p + v + s + w, p + v);
}
