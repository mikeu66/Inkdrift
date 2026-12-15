//! Decrypts values written by Electron's `safeStorage` (Chromium OSCrypt), for
//! the one-time import of an existing API key (ADR 0003). Decrypt only: the
//! Rust app never writes this format.
//!
//! Format: `b"v10"` (or `b"v11"` on Linux with a keyring) + AES-128-CBC
//! ciphertext with PKCS#7 padding, IV = 16 spaces, and
//! key = PBKDF2-HMAC-SHA1(password, salt "saltysalt", iterations, 16 bytes).
//!
//! | Platform | Password | Iterations |
//! |---|---|---|
//! | macOS | random, from Keychain item "<app> Safe Storage" | 1003 |
//! | Linux, no keyring (`v10`) | the constant "peanuts" | 1 |

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};

type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub const MAC_ITERATIONS: u32 = 1003;
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const LINUX_ITERATIONS: u32 = 1;
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub const LINUX_V10_PASSWORD: &[u8] = b"peanuts";
const SALT: &[u8] = b"saltysalt";
const IV: [u8; 16] = [b' '; 16];

pub fn derive_key(password: &[u8], iterations: u32) -> [u8; 16] {
    let mut key = [0u8; 16];
    pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, SALT, iterations, &mut key);
    key
}

/// Returns the plaintext, or why it could not be decrypted. Never includes key material in errors.
pub fn decrypt(blob: &[u8], password: &[u8], iterations: u32) -> Result<String, String> {
    let ciphertext = blob
        .strip_prefix(b"v10")
        .or_else(|| blob.strip_prefix(b"v11"))
        .ok_or("not an OSCrypt v10/v11 value")?;
    let key = derive_key(password, iterations);
    let plain = Aes128CbcDec::new(&key.into(), &IV.into())
        .decrypt_padded_vec_mut::<Pkcs7>(ciphertext)
        .map_err(|_| "decryption failed (wrong password or corrupt data)".to_string())?;
    String::from_utf8(plain).map_err(|_| "decrypted value is not UTF-8".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;

    fn b64(s: &str) -> Vec<u8> {
        base64::engine::general_purpose::STANDARD.decode(s).unwrap()
    }

    /// Produced by Electron 39 itself on Linux (`--password-store=basic`):
    /// `safeStorage.encryptString("sk-ant-api03-TEST-vector-0123456789")`.
    /// See docs/migration/phases/1e-keys.md for the script.
    const ELECTRON_LINUX_V10: &str = include_str!("../tests/vectors/electron-linux-v10.b64");

    /// Independent vector: PBKDF2 from Python's hashlib and AES from
    /// `openssl enc`, with macOS parameters (1003 iterations) and password
    /// "test-keychain-password".
    const OPENSSL_MAC_V10: &str = include_str!("../tests/vectors/openssl-mac-v10.b64");

    #[test]
    fn decrypts_a_real_electron_value() {
        let blob = b64(ELECTRON_LINUX_V10.trim());
        assert_eq!(
            decrypt(&blob, LINUX_V10_PASSWORD, LINUX_ITERATIONS).unwrap(),
            "sk-ant-api03-TEST-vector-0123456789"
        );
    }

    #[test]
    fn decrypts_mac_parameters() {
        let blob = b64(OPENSSL_MAC_V10.trim());
        assert_eq!(
            decrypt(&blob, b"test-keychain-password", MAC_ITERATIONS).unwrap(),
            "sk-ant-api03-TEST-vector-0123456789"
        );
    }

    #[test]
    fn wrong_password_fails_cleanly() {
        let blob = b64(OPENSSL_MAC_V10.trim());
        assert!(decrypt(&blob, b"wrong", MAC_ITERATIONS).is_err());
    }

    #[test]
    fn rejects_unknown_format() {
        assert_eq!(
            decrypt(b"plain", b"x", 1).unwrap_err(),
            "not an OSCrypt v10/v11 value"
        );
    }
}
