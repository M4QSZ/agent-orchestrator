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
    if ! printf '%s\n' "$repo" | grep -Eq '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$'; then
        printf 'Invalid COCKPIT_REPO slug: %s\n' "$repo" >&2
        exit 1
    fi
    case "$repo" in
        ./*|*/.|../*|*/..)
            printf 'Invalid COCKPIT_REPO slug: %s\n' "$repo" >&2
            exit 1
            ;;
    esac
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
    if ! status=$(curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL --retry 2 --write-out '%{http_code}' --output "$stage/release.tar.gz" "$url"); then
        if [ "$status" = 404 ]; then
            printf 'No matching asset in the latest release. Build Cockpit from source:\n' >&2
            printf '  https://github.com/%s#build-from-source\n' "$repo" >&2
        fi
        exit 1
    fi

    sums_url="https://github.com/$repo/releases/latest/download/SHA256SUMS"
    if curl --proto '=https' --proto-redir '=https' --tlsv1.2 -fsSL --retry 2 --output "$stage/SHA256SUMS" "$sums_url" 2>/dev/null; then
        expected_sha=$(awk -v target="$release.tar.gz" '
            NF >= 2 {
                fname = $2
                sub(/^\*/, "", fname)
                sub(/^.*\//, "", fname)
                if (fname == target && $1 ~ /^[0-9A-Fa-f]{64}$/) {
                    print tolower($1)
                    exit
                }
            }
        ' "$stage/SHA256SUMS")
        if [ -n "$expected_sha" ]; then
            if command -v shasum >/dev/null 2>&1; then
                actual_sha=$(shasum -a 256 "$stage/release.tar.gz" | awk '{print tolower($1)}')
            elif command -v sha256sum >/dev/null 2>&1; then
                actual_sha=$(sha256sum "$stage/release.tar.gz" | awk '{print tolower($1)}')
            else
                printf 'Cannot verify SHA256SUMS: neither shasum nor sha256sum is installed.\n' >&2
                exit 1
            fi
            if [ "$actual_sha" != "$expected_sha" ]; then
                printf 'SHA-256 verification failed for %s.tar.gz!\n' "$release" >&2
                printf '  Expected: %s\n  Actual:   %s\n' "$expected_sha" "$actual_sha" >&2
                exit 1
            fi
            printf 'Verified SHA-256 checksum for %s.tar.gz.\n' "$release"
        fi
    fi

    if tar -tzf "$stage/release.tar.gz" | grep -Eq '(^/|^\.\./|/\.\./|/\.\.$|^\.\.$)'; then
        printf 'Unsafe path detected inside release archive; aborting.\n' >&2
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
            if ! codesign --verify --deep --strict "$bundle" >/dev/null 2>&1; then
                printf 'Code signature verification failed for %s; refusing to strip Gatekeeper quarantine.\n' "$bundle" >&2
                exit 1
            fi
            killall Cockpit 2>/dev/null || true
            if [ -e "$app" ] || [ -L "$app" ]; then
                mv "$app" "$stage/previous.app"
            fi
            mv "$bundle" "$app"
            xattr -dr com.apple.quarantine "$app" 2>/dev/null || true
            # Preserve macOS TCC permissions across updates when local signing cert exists.
            local_cert="${COCKPIT_SIGN_IDENTITY:-Cockpit Local Signer}"
            local_keychain="$HOME/Library/Keychains/login.keychain-db"
            if [ -f "$local_keychain" ]; then
                local_sha="$(security find-certificate -a -c "$local_cert" -Z "$local_keychain" 2>/dev/null | awk '/SHA-1 hash:/ {print $3; exit}')"
                if [ -n "$local_sha" ]; then
                    codesign --force --deep --sign "$local_sha" "$app" >/dev/null 2>&1 \
                        && codesign --verify --deep --strict "$app" >/dev/null 2>&1 \
                        && printf 'Re-signed %s with local identity "%s" to preserve macOS permissions.\n' "$app" "$local_cert" || true
                fi
            fi
            ln -sfn "$app/Contents/MacOS/Cockpit" "$launcher"
            printf 'Installed %s (signature verified, Gatekeeper quarantine cleared).\n' "$app"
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
