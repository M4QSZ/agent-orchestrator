#!/usr/bin/env bash
set -euo pipefail

APP_PATH="${1:-/Applications/Cockpit.app}"
CERT_NAME="${COCKPIT_SIGN_IDENTITY:-Cockpit Local Signer}"
KEYCHAIN="$HOME/Library/Keychains/login.keychain-db"

SIGN_ID="-"
if [ -f "$KEYCHAIN" ]; then
  SHA="$(security find-certificate -a -c "$CERT_NAME" -Z "$KEYCHAIN" 2>/dev/null | awk '/SHA-1 hash:/ {print $3; exit}')"
  if [ -n "$SHA" ]; then
    SIGN_ID="$SHA"
  fi
fi

echo "Signing $APP_PATH with identity: $SIGN_ID ($CERT_NAME)"
codesign --force --deep --sign "$SIGN_ID" "$APP_PATH"
codesign --verify --deep --strict "$APP_PATH"
codesign -dv --requirements - "$APP_PATH" 2>&1 | grep -E 'Identifier=|designated =>' || true
