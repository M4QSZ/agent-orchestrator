"""Validate inputs on a clean runner and remap compiler and dependency paths."""
from pathlib import Path
import os
import subprocess
from urllib.parse import urlparse
from release_package import checked
from release_assets import clean

if subprocess.check_output(["git", "status", "--porcelain", "--ignored", "--untracked-files=all"]):
    raise SystemExit("Release requires an empty build tree and clean checkout")
for path in subprocess.check_output(["git", "ls-files", "-z"]).decode().split("\0"):
    if path:
        checked(path)
for name in ("COCKPIT_SUPABASE_URL", "COCKPIT_BILLING_URL", "COCKPIT_MANAGED_RELAY_URL"):
    if value := os.environ.get(name):
        parsed = urlparse(value)
        if parsed.scheme != "https" or not parsed.hostname or parsed.username or parsed.hostname in {"localhost", "127.0.0.1", "::1", "0.0.0.0"}:
            raise ValueError(f"Invalid release origin in {name}")
if key := os.getenv("COCKPIT_SUPABASE_KEY"):
    if not key.startswith("sb_publishable_"):
        raise ValueError("Only publishable Supabase keys may be compiled")
for path in ("crates/ui/assets", "ios/CockpitMobile", "android/app/src"):
    clean(Path(path))
roots = {Path.home(): "/build/home", Path.cwd(): "/build/app",
         Path(os.environ["RUNNER_TEMP"]): "/build/tmp"}
flags = []
for root, target in roots.items():
    for prefix in sorted({str(root), root.as_posix()}):
        flags.append(f"--remap-path-prefix={prefix}={target}")
existing_rustflags = os.environ.get("RUSTFLAGS", "").strip()
merged_rustflags = " ".join([existing_rustflags, *flags]).strip()
with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as out:
    print("RUSTFLAGS=" + merged_rustflags, file=out)
    if os.name != "nt":
        flags = " ".join(f"-ffile-prefix-map={p}={t}" for p, t in roots.items())
        print("CFLAGS=" + flags, file=out)
        print("CXXFLAGS=" + flags, file=out)
    else:
        print("CL=/pathmap:" + str(Path.cwd()) + "=. /pathmap:" + str(Path.home()) + "=deps", file=out)
