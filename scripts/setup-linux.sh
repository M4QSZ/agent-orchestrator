#!/usr/bin/env bash
set -euo pipefail

echo "=== Cockpit Linux Setup (deps + firewall + release build) ==="

# 1. Install GPUI / Vulkan / Wayland / Audio system deps
if command -v apt-get >/dev/null 2>&1; then
  sudo apt-get update
  sudo apt-get install -y \
    build-essential pkg-config git curl \
    libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
    libvulkan-dev mesa-vulkan-drivers libasound2-dev libssl-dev \
    libxcb1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libfontconfig1-dev libzstd-dev libsqlite3-dev
elif command -v dnf >/dev/null 2>&1; then
  sudo dnf install -y \
    gcc gcc-c++ pkgconfig git curl \
    libxkbcommon-devel libxkbcommon-x11-devel wayland-devel \
    vulkan-loader-devel alsa-lib-devel openssl-devel \
    fontconfig-devel libzstd-devel sqlite-devel
elif command -v pacman >/dev/null 2>&1; then
  sudo pacman -S --needed --noconfirm \
    base-devel pkgconf git curl \
    libxkbcommon libxkbcommon-x11 wayland \
    vulkan-icd-loader alsa-lib openssl \
    fontconfig zstd sqlite
else
  echo "[!] Gestor de paquetes no reconocido; instala manualmente libxkbcommon, wayland, vulkan, alsa y openssl."
fi

# 2. Open LAN remote + auto-discovery ports (TCP 47823 + UDP 47824) restricted to RFC1918 private LAN CIDRs
if command -v ufw >/dev/null 2>&1 && sudo ufw status | grep -qi "Status: active"; then
  echo "Abriendo puertos LAN privados (RFC1918) en ufw (47823/tcp, 47824/udp)..."
  for cidr in 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16; do
    sudo ufw allow from "$cidr" to any port 47823 proto tcp comment "Cockpit Remote LAN"
    sudo ufw allow from "$cidr" to any port 47824 proto udp comment "Cockpit LAN Discovery"
  done
elif command -v firewall-cmd >/dev/null 2>&1 && sudo firewall-cmd --state >/dev/null 2>&1; then
  echo "Abriendo puertos LAN privados (RFC1918) en firewalld (47823/tcp, 47824/udp)..."
  for cidr in 10.0.0.0/8 172.16.0.0/12 192.168.0.0/16; do
    sudo firewall-cmd --permanent --add-rich-rule="rule family=\"ipv4\" source address=\"$cidr\" port port=\"47823\" protocol=\"tcp\" accept"
    sudo firewall-cmd --permanent --add-rich-rule="rule family=\"ipv4\" source address=\"$cidr\" port port=\"47824\" protocol=\"udp\" accept"
  done
  sudo firewall-cmd --reload
fi

# 3. Ensure Rust toolchain
if ! command -v cargo >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

# 4. Auto-import Proton WireGuard .conf for built-in wgproxyrs VPN (matches app_data_dir())
DATA_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/agent-orchestrator"
VPN_DIR="$DATA_DIR/vpn-profiles"
mkdir -p "$VPN_DIR"
chmod 700 "$VPN_DIR"
for wg in "$HOME/Downloads"/*.conf; do
  dest="$VPN_DIR/$(basename "$wg")"
  if [ -f "$wg" ] && [ ! -f "$dest" ] && grep -qi "\[Interface\]" "$wg" && grep -qi "\[Peer\]" "$wg"; then
    install -m 600 "$wg" "$dest" && echo "VPN WireGuard importado en $dest (permisos 600)"
  fi
done

# 5. Use prebuilt binary (release tarball) or build release from source
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$REPO_ROOT"

if [ -x "$REPO_ROOT/orchestrator-ui" ] && [ ! -f "$REPO_ROOT/Cargo.toml" ]; then
  BIN_PATH="$REPO_ROOT/orchestrator-ui"
else
  echo "Compilando Cockpit release en $REPO_ROOT..."
  cargo build --release --bin orchestrator-ui
  BIN_PATH="$REPO_ROOT/target/release/orchestrator-ui"
fi

# 6. Install desktop launcher entry
APP_DIR="$HOME/.local/share/applications"
mkdir -p "$APP_DIR"
cat > "$APP_DIR/cockpit.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Cockpit AI Orchestrator
Comment=Multi-engine AI coding orchestrator
Exec=$BIN_PATH
Path=$REPO_ROOT
Terminal=false
Categories=Development;IDE;
EOF
chmod +x "$APP_DIR/cockpit.desktop"

echo "=== Listo! Abre 'Cockpit AI Orchestrator' desde tu menú o ejecuta: $BIN_PATH ==="
