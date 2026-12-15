#!/usr/bin/env node
// Stage the existing (unchanged) frontend for the Tauri build.
//
// Tauri embeds every file in its frontend directory into the binary, so it
// can't point at the repo root (node_modules alone is 365 MB). This copies
// exactly the files index.html loads into ui-dist/, then makes two edits to
// the staged index.html only:
//   1. loads bridge/tauri-bridge.js first, which provides window.electronAPI
//      on top of Tauri's invoke(), so app.js runs unmodified (and points the
//      vendor scripts at vendor/);
//   2. extends the CSP's connect-src with Tauri's IPC endpoints. Without it,
//      the existing `default-src 'self'` blocks the fast custom-protocol IPC
//      and Tauri silently falls back to slower postMessage IPC.
// Run by tauri.conf.json's beforeBuildCommand / beforeDevCommand.
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '..');
const OUT = path.join(ROOT, 'ui-dist');

// [source in repo, path in ui-dist]. Tauri refuses a frontend folder that
// contains node_modules/, so the two vendor libraries move to vendor/.
const FILES = [
    ['app.js', 'app.js'],
    ['styles.css', 'styles.css'],
    ['lib/parse-json-array.js', 'lib/parse-json-array.js'],
    ['lib/stages.js', 'lib/stages.js'],
    ['node_modules/marked/lib/marked.umd.js', 'vendor/marked.umd.js'],
    ['node_modules/dompurify/dist/purify.min.js', 'vendor/purify.min.js'],
];

fs.rmSync(OUT, { recursive: true, force: true });
for (const [src, rel] of FILES) {
    const dest = path.join(OUT, rel);
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    fs.copyFileSync(path.join(ROOT, src), dest);
}
fs.copyFileSync(path.join(ROOT, 'src-tauri/bridge/tauri-bridge.js'), path.join(OUT, 'tauri-bridge.js'));

let html = fs.readFileSync(path.join(ROOT, 'index.html'), 'utf8');
const firstScript = '<script src="node_modules/marked/lib/marked.umd.js"></script>';
const csp = "default-src 'self';";
if (!html.includes(firstScript) || !html.includes(csp)) {
    throw new Error('index.html changed: update scripts/stage-ui.js');
}
html = html.replace(firstScript, `<script src="tauri-bridge.js"></script>\n    ${firstScript}`);
html = html.replace(csp, `${csp} connect-src 'self' ipc: http://ipc.localhost;`);
for (const [src, rel] of FILES) {
    if (src !== rel) html = html.replace(`src="${src}"`, `src="${rel}"`);
}
if (html.includes('node_modules/')) {
    throw new Error('staged index.html still references node_modules/');
}
fs.writeFileSync(path.join(OUT, 'index.html'), html);

console.log(`staged ${FILES.length + 2} files into ui-dist/`);
