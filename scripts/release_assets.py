"""Lossless cleanup for the PNG, ICO and ICNS files compiled into Cockpit."""
from pathlib import Path
import struct
import sys


def png(data):
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("Expected PNG")
    out = bytearray(data[:8])
    pos = 8
    while pos < len(data):
        n, kind = struct.unpack_from(">I4s", data, pos)
        end = pos + n + 12
        if end > len(data):
            raise ValueError("Truncated PNG")
        if kind not in (b"eXIf", b"iTXt", b"tEXt", b"zTXt", b"tIME", b"iCCP"):
            out.extend(data[pos:end])
        pos = end
        if kind == b"IEND":
            return out
    raise ValueError("Missing IEND")


def ico(data):
    count = struct.unpack_from("<H", data, 4)[0]
    out = bytearray(data[:6 + 16 * count])
    for i in range(count):
        entry = 14 + 16 * i
        size, pos = struct.unpack_from("<II", data, entry)
        image = png(data[pos:pos + size])
        struct.pack_into("<II", out, entry, len(image), len(out))
        out.extend(image)
    return out


def icns(data):
    # iconutil re-encodes the PNG representations and adds EXIF even when
    # every source PNG is clean. Rewrite just those chunks before signing.
    if data[:4] != b"icns" or struct.unpack_from(">I", data, 4)[0] != len(data):
        raise ValueError("Invalid ICNS header")
    out = bytearray(data[:8])
    pos = 8
    while pos < len(data):
        kind, size = struct.unpack_from(">4sI", data, pos)
        if size < 8 or pos + size > len(data) or kind == b"TOC ":
            raise ValueError("Unexpected ICNS directory")
        body = data[pos + 8:pos + size]
        if body.startswith(b"\x89PNG"):
            body = png(body)
        out.extend(struct.pack(">4sI", kind, len(body) + 8))
        out.extend(body)
        pos += size
    struct.pack_into(">I", out, 4, len(out))
    return out


def clean(root):
    for file in root.rglob("*"):
        ext = file.suffix.lower()
        if ext in {".png", ".ico", ".icns"}:
            data = file.read_bytes()
            result = {".png": png, ".ico": ico, ".icns": icns}[ext](data)
            if data != result:
                print("Stripping metadata", file.name)
                file.write_bytes(result)
        elif ext in {".jpg", ".jpeg", ".pdf", ".mp3", ".wav", ".m4a", ".mov", ".mp4", ".webp"}:
            raise ValueError(f"Add a metadata scrubber before shipping {file.name}")
        elif ext == ".svg" and b"<metadata" in file.read_bytes().lower():
            raise ValueError(f"Remove SVG metadata from {file.name}")


if __name__ == "__main__":
    for path in sys.argv[1:] or ["crates/ui/assets", "ios/CockpitMobile", "android/app/src"]:
        clean(Path(path))
