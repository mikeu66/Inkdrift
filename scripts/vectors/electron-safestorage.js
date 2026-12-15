// Generates an OSCrypt test vector with Electron's real safeStorage.
// Linux: electron --password-store=basic --no-sandbox scripts/vectors/electron-safestorage.js
// Electron 39 only uses the basic_text backend after an explicit opt-in.
const { app, safeStorage } = require('electron');
app.whenReady().then(() => {
    safeStorage.setUsePlainTextEncryption?.(true);
    const blob = safeStorage.encryptString('sk-ant-api03-TEST-vector-0123456789');
    process.stdout.write(`backend=${safeStorage.getSelectedStorageBackend?.() ?? 'n/a'}\n`);
    process.stdout.write(`b64=${blob.toString('base64')}\n`);
}).catch(err => process.stderr.write(`FAILED ${err.message}\n`)).finally(() => app.exit(0));
