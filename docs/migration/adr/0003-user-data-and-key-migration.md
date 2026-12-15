# ADR 0003: Existing user data and API keys carry over

- **Status:** Accepted
- **Date:** 2026-12-15

## Context

Existing users have data in Electron's `userData` directory (`~/Library/Application Support/inkdrift/` on macOS):

| File | Format | Carries over how |
|---|---|---|
| `todos.json` | Plain JSON array | Read as is |
| `settings.json` | Plain JSON (AI provider, Ollama URL and model) | Read as is |
| `settings.json` → `anthropicApiKey` | **Plain text** key (legacy; the current app already migrates it away) | Import, then delete the field |
| `secure-key.bin` | Encrypted with Electron `safeStorage` | Decrypt, then import (below) |
| `key-fallback.dat` | **Base64**, used when OS encryption was unavailable | Import, then delete |

`safeStorage` is Chromium's OSCrypt. On macOS it keeps a random password in a Keychain item (service `<app name> Safe Storage`) and encrypts data with:

- a `v10` prefix,
- AES-128-CBC,
- a key derived with PBKDF2-HMAC-SHA1(password, salt `saltysalt`, 1003 iterations, 16 bytes),
- an IV of 16 spaces.

Tauri has no `safeStorage`, so a Rust app cannot read this file without reproducing that scheme.

## Options considered

- **A. Migrate tasks and keys.** Rebuild the OSCrypt decryption in Rust for a one-time import into the macOS Keychain via the `keyring` crate.
- **B. Migrate tasks only.** Users re-enter their API key once.
- **C. Clean break.** New format and location, no compatibility.

## Decision

**A, falling back to B.** On first launch the Tauri app:

1. Uses the existing `userData` directory, so tasks and settings are picked up as they are.
2. If an old key exists in any of the three legacy locations, decrypts or decodes it and saves it in the Keychain under the new app's own entry.
3. Deletes the legacy key file or field only after the new entry has been read back successfully.
4. If anything fails (the user denies Keychain access, the format is unexpected, decryption fails), logs why, leaves the old files untouched, and shows the existing "add your API key" state. Nothing breaks; the user re-enters the key.

## Consequences

- Users lose nothing, which is the standard a real migration should meet.
- macOS will probably ask once whether the new app may read the old app's Keychain item, because it was created by a different signed binary.
- The exact Keychain service and account names (`inkdrift` vs `InkDrift`) must be checked on a real Mac before implementing; they depend on Electron's app name at the time the key was saved.
- The decryption code is security-sensitive. It gets unit tests with known test vectors, never logs key material, and is removed in a later release once most users have migrated.
