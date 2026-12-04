#!/bin/sh

cleanup() {
    if [ -e "$stage/previous.app" ] || [ -L "$stage/previous.app" ]; then
        if [ ! -e "$app" ] && [ ! -L "$app" ]; then
            if ! mv "$stage/previous.app" "$app"; then
                printf 'Previous installation is still at %s\n' "$stage/previous.app" >&2
                return
            fi
        fi
    fi
    rm -rf "$stage"
}

install_cockpit() {
    set -eu
    repo=${COCKPIT_REPO:-M4QSZ/agent-orchestrator}
    bin_dir="$HOME/.local/bin"
    launcher="$bin_dir/cockpit"
    app="$HOME/Applications/Cockpit.app"

    platform="$(uname -s):$(uname -m)"
    case "$platform" in
        Darwin:arm64)
            release="Cockpit-macos-arm64"
            install_dir="$HOME/Applications"
            ;;
        Linux:x86_64)
            release="Cockpit-linux-x86_64"
            install_dir="$bin_dir"
            ;;
        *)
            printf 'No Cockpit release build for %s. See the source setup at:\n' "$platform" >&2
            printf '  https://github.com/%s#build-from-source\n' "$repo" >&2
            exit 1
            ;;
    esac

    mkdir -p "$install_dir" "$bin_dir"
    if [ -d "$launcher" ]; then
        printf 'Cannot install because %s is a directory.\n' "$launcher" >&2
        exit 1
    fi

    stage=$(mktemp -d "$install_dir/.cockpit-install.XXXXXX")
    trap cleanup 0
    trap 'exit 1' HUP INT TERM

    url="https://github.com/$repo/releases/latest/download/$release.tar.gz"
    printf 'Downloading %s.tar.gz from %s...\n' "$release" "$repo"
    if ! status=$(curl -fsSL --retry 2 --write-out '%{http_code}' --output "$stage/release.tar.gz" "$url"); then
        if [ "$status" = 404 ]; then
            printf 'No matching asset in the latest release. Build Cockpit from source:\n' >&2
            printf '  https://github.com/%s#build-from-source\n' "$repo" >&2
        fi
        exit 1
    fi
    tar -xzf "$stage/release.tar.gz" -C "$stage"

    case "$platform" in
        Darwin:arm64)
            bundle="$stage/$release/Cockpit.app"
            if [ ! -x "$bundle/Contents/MacOS/Cockpit" ]; then
                printf 'The release archive is missing the Cockpit app executable.\n' >&2
                exit 1
            fi
            killall Cockpit 2>/dev/null || true
            if [ -e "$app" ] || [ -L "$app" ]; then
                mv "$app" "$stage/previous.app"
            fi
            mv "$bundle" "$app"
            xattr -dr com.apple.quarantine "$app" 2>/dev/null || true
            ln -sfn "$app/Contents/MacOS/Cockpit" "$launcher"
            printf 'Installed %s (Gatekeeper quarantine cleared).\n' "$app"
            if [ "${COCKPIT_OPEN:-0}" = "1" ]; then
                open "$app" || true
            else
                printf 'Open Cockpit from Applications or run: open "%s"\n' "$app"
            fi
            ;;
        Linux:x86_64)
            install -m 755 "$stage/$release/orchestrator-ui" "$stage/cockpit"
            mv -f "$stage/cockpit" "$launcher"
            ;;
    esac

    printf 'Launch Cockpit with "%s".\n' "$launcher"
    case ":${PATH:-}:" in
        *":$bin_dir:"*) ;;
        *) printf '%s\n' 'To use the cockpit command, add this to your shell profile:' \
            '  export PATH="$HOME/.local/bin:$PATH"' ;;
    esac
}

install_cockpit
