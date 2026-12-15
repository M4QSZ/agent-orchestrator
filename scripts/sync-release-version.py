"""Copy the Cargo workspace version into Cockpit distribution files."""
import json
import re
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SEMVER = r"\d+\.\d+\.\d+"
cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
workspace = cargo.split("[workspace.package]", 1)[1].split("[", 1)[0]
version = re.search(rf'^version = "({SEMVER})"$', workspace, re.M)[1]


def sync(path, *prefixes, count=1, build_prefix=None):
    file = ROOT / path
    # Preserve the BOM and Windows line endings in installer scripts.
    original = text = file.read_bytes().decode("utf-8")
    for prefix in prefixes:
        pattern = re.escape(prefix) + SEMVER
        text, hits = re.subn(pattern, lambda _: prefix + version, text)
        if hits != count:
            raise ValueError(f"{path}: expected {count} matches for {prefix!r}, got {hits}")
    if text == original:
        return
    if build_prefix:
        # Increment the mobile build number only once per version.
        text, hits = re.subn(
            re.escape(build_prefix) + r"(\d+)",
            lambda m: build_prefix + str(int(m[1]) + 1),
            text,
        )
        if hits != 1:
            raise ValueError(f"{path}: expected one build number, got {hits}")
    file.write_bytes(text.encode("utf-8"))


# Capture the version transition once, including when the action is retried.
manifest = ROOT / "package.json"
previous = json.loads(manifest.read_bytes())
sync("package.json", '"version": "')
if previous["version"] != version and version not in previous["releaseTimes"]:
    times = previous["releaseTimes"]
    times[version] = int(time.time())
    text = manifest.read_text(encoding="utf-8")
    block = json.dumps(dict(list(times.items())[-24:]), indent=2).replace("\n", "\n  ")
    text, hits = re.subn(r'"releaseTimes": \{[^}]*\}', '"releaseTimes": ' + block, text)
    if hits != 1:
        raise ValueError("Invalid release history in package.json")
    manifest.write_text(text, encoding="utf-8")
sync("ios/project.yml", 'MARKETING_VERSION: "', build_prefix='CURRENT_PROJECT_VERSION: "')
sync("android/app/build.gradle.kts", 'versionName = "', build_prefix="versionCode = ")
sync("scripts/build-installer.ps1", "AppVersion=")
sync("scripts/installer.iss", '#define MyAppVersion "')
# setup-macos.sh reads Cargo.toml or the bundled Info.plist at install time.
sync("scripts/winget/update-manifest.ps1", '$Version = "')
sync("README.md", "Download_v", "Download Cockpit v", "Direct Download (`v")
