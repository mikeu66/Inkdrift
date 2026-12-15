#!/usr/bin/env bash
# Independent OSCrypt vector with macOS parameters: PBKDF2-HMAC-SHA1 from
# Python's hashlib, AES-128-CBC from openssl. Prints base64 of "v10" + ciphertext.
set -euo pipefail
KEY=$(python3 -c "import hashlib;print(hashlib.pbkdf2_hmac('sha1',b'test-keychain-password',b'saltysalt',1003,16).hex())")
IV=$(printf '%032x' 0 | sed 's/0/20/g' | cut -c1-32)   # 16 spaces
{ printf 'v10'; printf 'sk-ant-api03-TEST-vector-0123456789' | openssl enc -aes-128-cbc -K "$KEY" -iv "$IV"; } | base64 -w0
echo
