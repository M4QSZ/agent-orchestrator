"""Package only runtime inputs and inspect the bytes read back from each archive."""
from pathlib import Path, PurePosixPath
import gzip
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import zipfile

BAD = re.compile(r"(?i)(?:\.git|\.idea|\.vscode|\.cursor|node_modules|__pycache__|\.cache|__MACOSX|\.DS_Store|Thumbs\.db|desktop\.ini|\._.*|\.env(?:\..*)?|config\.local\..*|local\.properties|.*\.(?:log|map|pdb|dSYM|db|sqlite3?|jks|keystore|pem|p12|pyc|local\.json))")
PATTERNS = {
    "build path": rb"(?:[A-Za-z]:[/\\]+Users[/\\]+|/Users/|/home/)[\w.-]+[/\\]+(?:\.cargo|\.rustup|work|runner|Documents|Library|projects|src|Desktop|Downloads|AppData|hostedtoolcache|actions-runner)[/\\]|[/\\]agent-orchestrator[/\\](?:crates|target)[/\\]|[/\\]Documents[/\\]Codes[/\\]agent-orchestrator",
    "credential": rb"(?:(?<![a-zA-Z])sk-(?:proj-|ant-api\d+-)?[A-Za-z0-9]{20,}[A-Za-z0-9_-]{12,}|gh[pousr]_[A-Za-z0-9]{32,}|sb_secret_[\w-]{20,}|AIza[\w-]{35}|AKIA[A-Z0-9]{16}|-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|://user:pass@)",
    "fixed local URL": rb"(?:http|ws)s?://(?:127\.0\.0\.1|localhost|0\.0\.0\.0|\[::1\]):[0-9]{1,5}(?=[/\s?#\x00\"']|$)",
    "source map": rb"[#@]\s*sourceMappingURL\s*=",
    "media metadata": rb"Exif\x00\x00(?:II|MM)|<x:xmpmeta\s|\x00\x00..\x65XIf(?:II|MM)",
}
CHECKS = {name: re.compile(pat, 0 if name == "credential" else re.I) for name, pat in PATTERNS.items()}


def checked(path):
    name = PurePosixPath(str(path).replace("\\", "/"))
    if name.is_absolute() or ".." in name.parts or ":" in str(name) or any(BAD.fullmatch(p) for p in name.parts):
        raise ValueError(f"Unexpected package path {name}")
    return name


def scan(file):
    raw = file.read_bytes()
    # Collect actual wide strings. Removing every NUL concatenates unrelated
    # Rust literals, for example a URL parser prefix and an unrelated number.
    wide = b"\n".join(m[0][::2] for m in re.finditer(rb"(?:[\x20-\x7e]\x00){4,}", raw))
    for encoding, data in (("bytes", raw), ("wide", wide)):
        for label, regex in CHECKS.items():
            if hit := regex.search(data):
                detail = f" {hit[0].decode('ascii')}" if label == "fixed local URL" else ""
                raise ValueError(f"{label}{detail} in {file.name} ({encoding}, offset {hit.start()})")
        for value in os.getenv("RELEASE_DENY", "").splitlines():
            if value and value.lower().encode() in data.lower():
                raise ValueError(f"Private identifier in {file.name}")


def tree(root):
    for path in root.rglob("*"):
        checked(path.relative_to(root))
        if path.is_symlink():
            raise ValueError("Unexpected symlink")
        if path.is_file():
            scan(path)


def verify(archive):
    with tempfile.TemporaryDirectory() as tmp:
        if archive.name.endswith(".tar.gz"):
            with tarfile.open(archive) as fd:
                for item in fd:
                    checked(item.name)
                    if not (item.isfile() or item.isdir()) or item.uid or item.gid or item.uname or item.gname or item.pax_headers:
                        raise ValueError(f"Unexpected archive metadata {item.name}")
                fd.extractall(tmp, **({"filter": "data"} if hasattr(tarfile, "data_filter") else {}))
        elif archive.suffix == ".dmg":
            subprocess.run(["hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", tmp, archive], check=True)
            try:
                root = Path(tmp)
                for child in root.iterdir():
                    if child.name not in ("Cockpit.app", "Applications", ".fseventsd", ".HFS+ Private Directory Data\r", ".Trashes", ".Spotlight-V100", ".DocumentRevisions-V100"):
                        raise ValueError(f"Unexpected disk image entry {child.name}")
                if os.readlink(root / "Applications") != "/Applications":
                    raise ValueError("Invalid Applications shortcut")
                subprocess.run(["codesign", "--verify", "--deep", "--strict", root / "Cockpit.app"], check=True)
                tree(root / "Cockpit.app")
            finally:
                subprocess.run(["hdiutil", "detach", tmp], check=True)
            return
        else:
            with zipfile.ZipFile(archive) as fd:
                for item in fd.infolist():
                    checked(item.filename)
                    if item.external_attr >> 28 == 10 or (archive.suffix != ".apk" and item.extra):
                        raise ValueError(f"Unexpected zip metadata {item.filename}")
                fd.extractall(tmp)
        tree(Path(tmp))
    print("Verified", archive.name)


def pack(stage, archive):
    tree(stage)
    files = sorted(p for p in stage.rglob("*") if p.is_file())
    if archive.name.endswith(".tar.gz"):
        with archive.open("wb") as out, gzip.GzipFile(filename="", fileobj=out, mode="wb", mtime=0) as gz:
            with tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as fd:
                for path in files:
                    item = fd.gettarinfo(str(path), path.relative_to(stage.parent).as_posix())
                    item.uid = item.gid = item.mtime = 0
                    item.uname = item.gname = ""
                    item.mode = 0o755 if os.access(path, os.X_OK) else 0o644
                    with path.open("rb") as src:
                        fd.addfile(item, src)
    else:
        with zipfile.ZipFile(archive, "w") as fd:
            for path in files:
                item = zipfile.ZipInfo(path.relative_to(stage).as_posix())
                item.create_system = 3
                item.external_attr = (0o100755 if os.access(path, os.X_OK) else 0o100644) << 16
                fd.writestr(item, path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
    verify(archive)


def stage_runtime(stage):
    # git supplies names only. Never include generated notes, caches or build scripts.
    names = subprocess.check_output(["git", "ls-files", "-z", "scripts/blender", "scripts/colab",
        "scripts/observatory_lib", "scripts/build_observatory.py", "scripts/install.sh",
        "scripts/sign-macos-app.sh", "scripts/localize-macos.sh", "AGENTS.md"]).decode().split("\0")
    for name in filter(None, names):
        checked(name)
        path = Path(name)
        if path.is_symlink() or path.suffix.lower() not in {".py", ".js", ".css", ".sh", ".applescript", ".ipynb", ".md"}:
            raise ValueError(f"Review new runtime asset {name}")
        dest = stage / name
        dest.parent.mkdir(exist_ok=True, parents=True)
        shutil.copyfile(path, dest)
        dest.chmod(0o755 if path.suffix == ".sh" else 0o644)


if __name__ == "__main__":
    mode, *paths = sys.argv[1:]
    if mode == "pack":
        pack(*map(Path, paths))
    elif mode == "stage":
        stage_runtime(Path(paths[0]))
    elif mode == "verify":
        for path in paths:
            verify(Path(path))
    else:
        raise SystemExit("Expected pack, stage or verify")
