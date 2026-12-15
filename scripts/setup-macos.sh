#!/usr/bin/env bash
set -euo pipefail

echo "=== Cockpit macOS Setup (Xcode CLT + Rust + release build + Cockpit.app) ==="

# 1. Verificar Xcode Command Line Tools (necesario para Metal / GPUI y compilar Rust)
if ! xcode-select -p >/dev/null 2>&1; then
  echo "Instalando Xcode Command Line Tools..."
  xcode-select --install || true
  echo "Completa la instalación de Command Line Tools y vuelve a ejecutar este script."
  exit 1
fi

# 2. Asegurar toolchain de Rust
if ! command -v cargo >/dev/null 2>&1; then
  echo "Instalando Rust (rustup)..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

# 3. Dependencias opcionales recomendadas para notas de voz en macOS
if command -v brew >/dev/null 2>&1 && ! command -v rec >/dev/null 2>&1 && ! command -v ffmpeg >/dev/null 2>&1; then
  echo "[Tip] Para notas de voz nativas en macOS, instala: brew install sox"
fi

# 4. Auto-importar perfil Proton WireGuard .conf para VPN integrada wgproxyrs
DATA_DIR="$HOME/Library/Application Support/agent-orchestrator"
VPN_DIR="$DATA_DIR/vpn-profiles"
mkdir -p "$VPN_DIR"
chmod 700 "$VPN_DIR"
for wg in "$HOME/Downloads"/*.conf; do
  dest="$VPN_DIR/$(basename "$wg")"
  if [ -f "$wg" ] && [ ! -f "$dest" ] && grep -qi "\[Interface\]" "$wg" && grep -qi "\[Peer\]" "$wg"; then
    install -m 600 "$wg" "$dest" && echo "VPN WireGuard importado en $dest (permisos 600)"
  fi
done

# 5. Usar binario precompilado (tarball release) o compilar release nativo (Metal + GPUI)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT"

if [ -x "$REPO_ROOT/orchestrator-ui" ] && [ ! -f "$REPO_ROOT/Cargo.toml" ]; then
  BIN_SRC="$REPO_ROOT/orchestrator-ui"
else
  echo "Compilando Cockpit release en $REPO_ROOT..."
  cargo build --release --bin orchestrator-ui
  BIN_SRC="$REPO_ROOT/target/release/orchestrator-ui"
fi

# 6. Preparar la actualización junto a la instalación existente.
COCKPIT_INSTALL_LIBRARY=1
# shellcheck source=install.sh
source "$SCRIPT_DIR/install.sh"
app=$(cockpit_mac_destination)
mkdir -p "$(dirname "$app")"
stage=$(mktemp -d "$(dirname "$app")/.cockpit-setup.XXXXXX")
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
APP_BUNDLE="$stage/Cockpit.app"
if [ -f "$REPO_ROOT/Cargo.toml" ]; then
  version=$(awk -F'"' '/^version = "/ {print $2; exit}' "$REPO_ROOT/Cargo.toml")
else
  version=$(plutil -extract CFBundleVersion raw -o - "$REPO_ROOT/Cockpit.app/Contents/Info.plist")
fi
test -n "$version"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"
cp "$BIN_SRC" "$APP_BUNDLE/Contents/MacOS/Cockpit"
chmod +x "$APP_BUNDLE/Contents/MacOS/Cockpit"
if [ -d "$REPO_ROOT/scripts" ]; then
  rm -rf "$APP_BUNDLE/Contents/Resources/scripts"
  cp -R "$REPO_ROOT/scripts" "$APP_BUNDLE/Contents/Resources/scripts"
fi

cat > "$APP_BUNDLE/Contents/Info.plist" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key>
  <string>Cockpit</string>
  <key>CFBundleDisplayName</key>
  <string>Cockpit</string>
  <key>CFBundleIdentifier</key>
  <string>com.m4qsz.cockpit</string>
  <key>CFBundleExecutable</key>
  <string>Cockpit</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF
plutil -insert CFBundleVersion -string "$version" "$APP_BUNDLE/Contents/Info.plist"
plutil -insert CFBundleShortVersionString -string "$version" "$APP_BUNDLE/Contents/Info.plist"
bash "$SCRIPT_DIR/localize-macos.sh" "$APP_BUNDLE/Contents"
cockpit_prepare_mac "$APP_BUNDLE" "$app"
cockpit_swap_mac "$APP_BUNDLE"
echo "Cockpit instalado en $app"
