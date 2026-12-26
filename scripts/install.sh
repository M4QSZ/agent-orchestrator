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

# Shared by the standalone installer, setup-macos.sh and sign-macos-app.sh.
cockpit_mac_destination() {
    if [ -d /Applications/Cockpit.app ]; then
        printf '%s\n' /Applications/Cockpit.app
    else
        printf '%s\n' "$HOME/Applications/Cockpit.app"
    fi
}

cockpit_mac_id() {
    mac_id=$(plutil -extract CFBundleIdentifier raw -o - "$1/Contents/Info.plist") || return 1
    case "$mac_id" in
        com.m4qsz.cockpit|com.cockpit.desktop) printf '%s\n' "$mac_id" ;;
        *) printf 'Unexpected Cockpit bundle ID %s\n' "$mac_id" >&2; return 1 ;;
    esac
}

cockpit_mac_requirement() {
    details=$(codesign -dr - "$1" 2>&1) || return 1
    printf '%s\n' "$details" | awk '
        /^designated => / {print; found=1}
        /^# designated => cdhash / {print "adhoc"; found=1}
        END {if (!found) exit 1}'
}

# Only modify a staged bundle. Refuse to downgrade a stable installation
# when its original signing identity is unavailable.
cockpit_prepare_mac() (
    set -eu
    candidate=$1
    installed=$2
    incoming=$(cockpit_mac_id "$candidate")
    previous=adhoc
    if [ -e "$installed" ]; then
        codesign --verify --deep --strict "$installed"
        original=$(cockpit_mac_id "$installed")
        previous=$(cockpit_mac_requirement "$installed")
        if [ "$original" != "$incoming" ]; then
            plutil -replace CFBundleIdentifier -string "$original" "$candidate/Contents/Info.plist"
        elif [ "$previous" != adhoc ] && codesign --verify --deep --strict "$candidate" 2>/dev/null &&
             [ "$(cockpit_mac_requirement "$candidate")" = "$previous" ]; then
            exit 0
        fi
    fi
    cert_name=${COCKPIT_SIGN_IDENTITY:-Cockpit Local Signer}
    certs=$(security find-certificate -a -c "$cert_name" -Z 2>/dev/null || true)
    signer=$(printf '%s\n' "$certs" | awk '/^SHA-1 hash:/ && length($3)==40 {print $3; exit}')
    if [ -z "$signer" ]; then
        if [ "$previous" != adhoc ]; then
            printf 'Missing signing identity. Keeping %s unchanged.\n' "$installed" >&2
            exit 1
        fi
        if codesign --verify --deep --strict "$candidate" 2>/dev/null; then exit 0; fi
        printf 'No local certificate. An ad hoc signature may require new permissions.\n' >&2
        signer=-
    fi
    codesign --force --deep --sign "$signer" "$candidate"
    codesign --verify --deep --strict "$candidate"
    current=$(cockpit_mac_requirement "$candidate")
    if [ "$previous" != adhoc ] && [ "$previous" != "$current" ]; then
        printf 'The update changes the macOS identity. Keeping %s unchanged.\n' "$installed" >&2
        exit 1
    fi
)

cockpit_swap_mac() {
    if [ -e "$app" ] || [ -L "$app" ]; then
        mv "$app" "$stage/previous.app"
    fi
    # cleanup restores previous.app if the move fails.
    mv "$1" "$app"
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
            app=$(cockpit_mac_destination)
            install_dir=$(dirname "$app")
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
            cockpit_prepare_mac "$bundle" "$app"
            xattr -dr com.apple.quarantine "$bundle" 2>/dev/null || true
            cockpit_swap_mac "$bundle"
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
            ln -sfn "$launcher" "$bin_dir/orchestrator-ui"
            if [ -f "$stage/$release/cockpit-mcp" ]; then
                install -m 755 "$stage/$release/cockpit-mcp" "$stage/cockpit-mcp"
                mv -f "$stage/cockpit-mcp" "$bin_dir/cockpit-mcp"
            fi
            if [ -f "$stage/$release/cockpit-exec" ]; then
                install -m 755 "$stage/$release/cockpit-exec" "$stage/cockpit-exec"
                mv -f "$stage/cockpit-exec" "$bin_dir/cockpit-exec"
            fi
            ;;
    esac

    printf 'Launch Cockpit with "%s".\n' "$launcher"
    case ":${PATH:-}:" in
        *":$bin_dir:"*) ;;
        *) printf '%s\n' 'To use the cockpit command, add this to your shell profile:' \
            '  export PATH="$HOME/.local/bin:$PATH"' ;;
    esac
}

if [ "${COCKPIT_INSTALL_LIBRARY:-0}" != 1 ]; then
    install_cockpit
fi
