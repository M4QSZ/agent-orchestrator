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

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
COCKPIT_INSTALL_LIBRARY=1
# shellcheck source=install.sh
source "$SCRIPT_DIR/install.sh"

if [ "${1:-}" = "--trust" ]; then
  trust_local_cert
  shift
fi

app="${1:-$(cockpit_mac_destination)}"
if [ "$#" -eq 2 ]; then
  # The caller is staging the update and owns the swap.
  cockpit_prepare_mac "$app" "$2"
else
  # Only sign a copy. Keep the current installation on any error.
  stage=$(mktemp -d "$(dirname "$app")/.cockpit-sign.XXXXXX")
  trap cleanup EXIT
  trap 'exit 1' HUP INT TERM
  ditto "$app" "$stage/Cockpit.app"
  cockpit_prepare_mac "$stage/Cockpit.app" "$app"
  cockpit_swap_mac "$stage/Cockpit.app"
fi
codesign --verify --deep --strict "$app"
codesign -dr - "$app"
