#!/usr/bin/env bash
set -euo pipefail

CERT_NAME="${COCKPIT_SIGN_IDENTITY:-Cockpit Local Signer}"
KEYCHAIN="$HOME/Library/Keychains/login.keychain-db"

trust_local_cert() {
  if [ ! -f "$KEYCHAIN" ]; then
    echo "Keychain not found: $KEYCHAIN" >&2
    exit 1
  fi
  local tmp_pem
  tmp_pem="$(mktemp /tmp/cockpit-local-signer.XXXXXX.pem)"
  trap 'rm -f "${tmp_pem:-}"' EXIT
  security find-certificate -c "$CERT_NAME" -p "$KEYCHAIN" > "$tmp_pem"
  if [ ! -s "$tmp_pem" ]; then
    echo "Certificate '$CERT_NAME' not found in $KEYCHAIN" >&2
    exit 1
  fi
  echo "Trusting '$CERT_NAME' for Code Signing in /Library/Keychains/System.keychain (requires Touch ID / password once)..."
  sudo security add-trusted-cert -d -r trustRoot -p codeSign -k /Library/Keychains/System.keychain "$tmp_pem"
  rm -f "$tmp_pem"
  trap - EXIT
  security find-identity -v -p codesigning
}

TRUST_MODE=0
if [ "${1:-}" = "--trust" ]; then
  TRUST_MODE=1
  trust_local_cert
  shift
fi

APP_PATH="${1:-/Applications/Cockpit.app}"

# Remove stray duplicate Mach-O binary next to Contents/MacOS/Cockpit if present.
if [ -f "$APP_PATH/Contents/MacOS/Cockpit" ] && [ -f "$APP_PATH/Contents/MacOS/orchestrator-ui" ]; then
  rm -f "$APP_PATH/Contents/MacOS/orchestrator-ui"
fi

SIGN_ID="-"
if [ -f "$KEYCHAIN" ]; then
  SHA="$(security find-certificate -a -c "$CERT_NAME" -Z "$KEYCHAIN" 2>/dev/null | awk '/SHA-1 hash:/ {print $3; exit}')"
  if [ -n "$SHA" ]; then
    SIGN_ID="$SHA"
  fi
fi

echo "Signing $APP_PATH with identity: $SIGN_ID ($CERT_NAME)"
xattr -dr com.apple.quarantine "$APP_PATH" 2>/dev/null || true
codesign --force --deep --sign "$SIGN_ID" "$APP_PATH"
codesign --verify --deep --strict "$APP_PATH"
codesign -dv --requirements - "$APP_PATH" 2>&1 | grep -E 'Identifier=|designated =>' || true

if [ "$TRUST_MODE" -eq 1 ]; then
  BUNDLE_ID="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP_PATH/Contents/Info.plist" 2>/dev/null || true)"
  if [ -n "$BUNDLE_ID" ]; then
    echo "Clearing stale cdhash-pinned macOS TCC entries for $BUNDLE_ID so future grants bind to '$CERT_NAME'..."
    tccutil reset All "$BUNDLE_ID" || true
  fi
  echo "Done. Fully quit (Cmd+Q) and reopen $APP_PATH, grant permissions 1 final time, and they will persist across future rebuilds/updates."
elif [ "$SIGN_ID" != "-" ] && ! codesign -v -R="anchor trusted" "$APP_PATH" >/dev/null 2>&1; then
  echo "WARNING: '$CERT_NAME' is NOT trusted in macOS System Keychain (CSSMERR_TP_NOT_TRUSTED)." >&2
  echo "macOS TCC will reset permissions on rebuild/update until you run once in Terminal:" >&2
  echo "  $0 --trust \"$APP_PATH\"" >&2
fi
