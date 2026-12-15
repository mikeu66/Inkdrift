// JS side of the differential test: same protocol as src-tauri/examples/validate_stdin.rs.
const readline = require('readline');
const { validateTodos } = require('../../lib/validate-todos');
const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on('line', (line) => {
    const value = JSON.parse(line);
    let result;
    try {
        validateTodos(value);
        result = { ok: true, saved: JSON.stringify(value, null, 2) };
    } catch (e) {
        result = { ok: false, error: e.message };
    }
    process.stdout.write(JSON.stringify(result) + '\n');
});
