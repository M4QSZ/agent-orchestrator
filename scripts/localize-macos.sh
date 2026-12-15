#!/usr/bin/env bash
# Run after writing Info.plist and before signing the app.
set -euo pipefail
contents=${1:?Pass the Cockpit.app/Contents directory}
plist="$contents/Info.plist"
case "$(plutil -extract CFBundleIdentifier raw -o - "$plist")" in
    com.m4qsz.cockpit|com.cockpit.desktop) ;;
    *) echo "Expected Cockpit bundle" >&2; exit 1 ;;
esac
plutil -insert CFBundleDevelopmentRegion -string en "$plist"
for lang in en es; do
    mkdir -p "$contents/Resources/$lang.lproj"
    plutil -create binary1 "$contents/Resources/$lang.lproj/InfoPlist.strings"
done

description() {
    plutil -insert "$1" -string "$2" "$plist"
    plutil -insert "$1" -string "$2" "$contents/Resources/en.lproj/InfoPlist.strings"
    plutil -insert "$1" -string "$3" "$contents/Resources/es.lproj/InfoPlist.strings"
}

description NSMicrophoneUsageDescription \
    "Cockpit uses the microphone for voice notes and Live Voice sessions." \
    "Cockpit usa el micrófono para las notas de voz y las sesiones de Voz en Vivo."
description NSAudioCaptureUsageDescription \
    "Cockpit reads system audio levels to animate the chat timeline equalizer." \
    "Cockpit mide el nivel de audio del equipo para animar el ecualizador del chat."
description NSLocalNetworkUsageDescription \
    "Cockpit discovers paired devices and syncs chats over your local Wi-Fi network (TCP 47823 / UDP 47824)." \
    "Cockpit encuentra equipos enlazados y sincroniza chats en tu red Wi-Fi local (TCP 47823 / UDP 47824)."
description NSAppleEventsUsageDescription \
    "Cockpit automates approved apps such as Chrome and Finder when requested." \
    "Cockpit automatiza las apps que autorices, como Chrome y Finder, cuando lo solicites."
description NSScreenCaptureUsageDescription \
    "Cockpit captures screen context when PC Control or visual QA is used." \
    "Cockpit captura la pantalla cuando usas el control del equipo o solicitas una revisión visual."
