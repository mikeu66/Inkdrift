//! Anthropic API key storage, replacing Electron's `safeStorage` (ADR 0003).
//!
//! - Primary: the OS keychain via `keyring` (macOS Keychain, Secret Service on
//!   Linux, Credential Manager on Windows).
//! - Fallback: base64 in `key-fallback.dat`, exactly as the Electron app does
//!   when OS encryption is unavailable (for example Linux without a keyring).
//! - A non-secret marker file says "the key is in the keychain". Like the
//!   Electron app's file-existence check, it lets the UI ask "is there a key?"
//!   at startup without touching the keychain, which on macOS can show a
//!   permission prompt.
//! - Legacy import: on first use, a key in Electron's `secure-key.bin`
//!   (OSCrypt) or the old plain-text `settings.json` field is moved over.
//!   Old files are removed only after the new copy is saved.

use base64::Engine;
use std::fs;

use crate::oscrypt;
use crate::storage::Storage;

// Tests use their own keychain entry so they can never touch a real key.
const SERVICE: &str = if cfg!(test) {
    "com.inkdrift.app.test"
} else {
    "com.inkdrift.app"
};
const ACCOUNT: &str = "anthropic-api-key";
const MARKER: &str = "api-key.keychain";
const LEGACY_SECURE: &str = "secure-key.bin";
const FALLBACK: &str = "key-fallback.dat";

/// Keychain names the Electron app may have used for its OSCrypt password:
/// Electron derives them from the app name. Confirmed on a real Mac before
/// release (see docs/migration/findings.md and ADR 0003).
#[cfg(target_os = "macos")]
const LEGACY_KEYCHAIN_CANDIDATES: [(&str, &str); 4] = [
    ("inkdrift Safe Storage", "inkdrift Key"),
    ("inkdrift Safe Storage", "inkdrift"),
    ("InkDrift Safe Storage", "InkDrift Key"),
    ("InkDrift Safe Storage", "InkDrift"),
];

pub struct SaveResult {
    pub saved: bool,
    pub encrypted: bool,
}

pub struct KeyStore {
    storage: Storage,
}

impl KeyStore {
    pub fn new(storage: Storage) -> Self {
        Self { storage }
    }

    fn entry() -> keyring::Result<keyring::Entry> {
        keyring::Entry::new(SERVICE, ACCOUNT)
    }

    /// Fast check, no keychain access (main.js `hasSecureKeyFile`).
    pub fn has_secure_key(&self) -> bool {
        self.storage.path(MARKER).exists() || self.storage.path(LEGACY_SECURE).exists()
    }

    /// main.js `saveApiKeySecure`: keychain if it works (verified by reading
    /// back), otherwise the base64 fallback file.
    pub fn save(&self, key: &str) -> SaveResult {
        let in_keychain = Self::entry()
            .and_then(|e| e.set_password(key).and_then(|_| e.get_password()))
            .is_ok_and(|read_back| read_back == key);
        if in_keychain
            && self
                .storage
                .write_raw(MARKER, b"API key stored in the OS keychain\n")
                .is_ok()
        {
            let _ = fs::remove_file(self.storage.path(FALLBACK));
            let _ = fs::remove_file(self.storage.path(LEGACY_SECURE));
            return SaveResult {
                saved: true,
                encrypted: true,
            };
        }
        eprintln!("Secure storage not available, falling back to basic storage");
        let _ = fs::remove_file(self.storage.path(MARKER));
        let encoded = base64::engine::general_purpose::STANDARD.encode(key);
        let saved = self.storage.write_raw(FALLBACK, encoded.as_bytes()).is_ok();
        if saved {
            let _ = fs::remove_file(self.storage.path(LEGACY_SECURE));
        }
        SaveResult {
            saved,
            encrypted: false,
        }
    }

    /// main.js `loadApiKeySecure`: keychain, then legacy import, then fallback.
    pub fn load(&self) -> Option<String> {
        if self.storage.path(MARKER).exists() {
            match Self::entry().and_then(|e| e.get_password()) {
                Ok(key) => return Some(key),
                Err(e) => eprintln!("Error loading API key from keychain: {e}"),
            }
        }
        if self.storage.path(LEGACY_SECURE).exists() {
            if let Some(key) = self.import_legacy() {
                return Some(key);
            }
        }
        let encoded = fs::read_to_string(self.storage.path(FALLBACK)).ok()?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded.trim())
            .ok()?;
        String::from_utf8(bytes).ok().filter(|k| !k.is_empty())
    }

    pub fn remove(&self) {
        if let Ok(e) = Self::entry() {
            let _ = e.delete_credential();
        }
        for name in [MARKER, LEGACY_SECURE, FALLBACK] {
            let _ = fs::remove_file(self.storage.path(name));
        }
    }

    /// One-time import of the Electron app's encrypted key. On any failure the
    /// old file is left untouched and the user is asked for the key again.
    fn import_legacy(&self) -> Option<String> {
        let blob = fs::read(self.storage.path(LEGACY_SECURE)).ok()?;
        let key = match decrypt_legacy(&blob) {
            Ok(key) => key,
            Err(reason) => {
                eprintln!("Legacy API key import failed: {reason}");
                return None;
            }
        };
        let result = self.save(&key);
        if result.saved {
            eprintln!(
                "Imported API key from the Electron app (keychain: {})",
                result.encrypted
            );
        }
        Some(key)
    }
}

#[cfg(target_os = "macos")]
fn decrypt_legacy(blob: &[u8]) -> Result<String, String> {
    let mut last = String::from("no Electron Safe Storage item found in the Keychain");
    for (service, account) in LEGACY_KEYCHAIN_CANDIDATES {
        let Ok(password) = keyring::Entry::new(service, account).and_then(|e| e.get_password())
        else {
            continue;
        };
        match oscrypt::decrypt(blob, password.as_bytes(), oscrypt::MAC_ITERATIONS) {
            Ok(key) => return Ok(key),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(not(target_os = "macos"))]
fn decrypt_legacy(blob: &[u8]) -> Result<String, String> {
    // Linux `v10` (no keyring). `v11` values need the password Chromium kept in
    // the Secret Service; those users re-enter their key.
    if blob.starts_with(b"v11") {
        return Err("v11 (keyring-backed) values are not imported".into());
    }
    oscrypt::decrypt(blob, oscrypt::LINUX_V10_PASSWORD, oscrypt::LINUX_ITERATIONS)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Only the file-based paths are tested here: the keychain is not available
    // in CI. Without a keychain, save() must fall back exactly like Electron.
    fn store() -> (tempfile::TempDir, KeyStore) {
        let dir = tempfile::tempdir().unwrap();
        let ks = KeyStore::new(Storage::at(dir.path()));
        (dir, ks)
    }

    #[test]
    fn electron_fallback_file_is_read() {
        let (dir, ks) = store();
        // What main.js saveApiKeyFallback writes for "sk-ant-abc".
        fs::write(dir.path().join(FALLBACK), "c2stYW50LWFiYw==").unwrap();
        assert_eq!(ks.load().as_deref(), Some("sk-ant-abc"));
        assert!(
            !ks.has_secure_key(),
            "fallback is not reported as secure, as in main.js"
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn legacy_linux_v10_file_is_imported() {
        let (dir, ks) = store();
        let b64 = include_str!("../tests/vectors/electron-linux-v10.b64").trim();
        fs::write(
            dir.path().join(LEGACY_SECURE),
            base64::engine::general_purpose::STANDARD
                .decode(b64)
                .unwrap(),
        )
        .unwrap();
        assert!(ks.has_secure_key());
        assert_eq!(
            ks.load().as_deref(),
            Some("sk-ant-api03-TEST-vector-0123456789")
        );
        // Saved again (keychain or fallback), so the legacy file is gone.
        assert!(!dir.path().join(LEGACY_SECURE).exists());
        assert_eq!(
            ks.load().as_deref(),
            Some("sk-ant-api03-TEST-vector-0123456789")
        );
        ks.remove();
    }

    #[test]
    fn undecryptable_legacy_file_is_left_alone() {
        let (dir, ks) = store();
        fs::write(
            dir.path().join(LEGACY_SECURE),
            b"v10garbage-garbage-garbage!!",
        )
        .unwrap();
        assert_eq!(ks.load(), None);
        assert!(dir.path().join(LEGACY_SECURE).exists());
    }

    #[test]
    fn remove_clears_everything() {
        let (dir, ks) = store();
        for name in [MARKER, LEGACY_SECURE, FALLBACK] {
            fs::write(dir.path().join(name), "x").unwrap();
        }
        ks.remove();
        for name in [MARKER, LEGACY_SECURE, FALLBACK] {
            assert!(!dir.path().join(name).exists());
        }
    }
}
