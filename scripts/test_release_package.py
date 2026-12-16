"""Run with python -B scripts/test_release_package.py."""
import struct
import tempfile
import unittest
import zipfile
from pathlib import Path

from release_assets import icns
from release_package import checked, pack, scan, verify


class ReleaseTests(unittest.TestCase):
    def test_exclusions(self):
        for name in (".env", ".env.local", "config.local.yml", "local.properties", ".idea",
                     ".DS_Store", "__MACOSX", "._file", "Thumbs.db", "desktop.ini", ".git",
                     ".cursor", "node_modules", ".vscode", "app.log", "main.js.map", "symbols.pdb"):
            with self.subTest(name), self.assertRaises(ValueError):
                checked("resources/" + name)

    def test_icns_rebuilds_sizes_after_exif_removal(self):
        png = Path("crates/ui/assets/cockpit-icon-512.png").read_bytes()
        extra = struct.pack(">I", 2) + b"eXIfII" + bytes(4)
        dirty = png[:-12] + extra + png[-12:]
        def wrap(payload):
            chunk = struct.pack(">4sI", b"ic09", len(payload) + 8) + payload
            return struct.pack(">4sI", b"icns", len(chunk) + 8) + chunk
        self.assertEqual(icns(wrap(dirty)), wrap(png))

    def test_archive_readback(self):
        with tempfile.TemporaryDirectory() as tmp:
            stage = Path(tmp) / "Cockpit"
            stage.mkdir()
            payload = stage / "app"
            payload.write_bytes(b"mask-typefilterUnitscolor-profilespacetext-decoration-fillfont")
            # Adjacent Rust string literals aren't UTF-16. Never join across NULs.
            payload.write_bytes(b":\0/\0\0https://localhost:\0\0\0\0" + b"23/other")
            scan(payload)
            for ext in [".zip", ".tar.gz"]:
                pack(stage, stage.with_suffix(ext))
            tampered = stage.with_suffix(".zip")
            with zipfile.ZipFile(tampered, "a") as fd:
                fd.writestr("extra/file", b"//# sourceMappingURL=private.map")
            with self.assertRaisesRegex(ValueError, "source map"):
                verify(tampered)
            for body in ["http://localhost:3000/".encode("utf-16le"), b"/Users/demo/.cargo/src", b"sk-proj-" + b"A" * 48,
                         b"http://localhost:5371/", b"Exif\0\0II", b"sb_secret_" + b"x" * 32,
                         r"C:\Users\user\Documents\data".encode("utf-16le")]:
                payload.write_bytes(body)
                with self.subTest(body[:5]), self.assertRaises(ValueError):
                    scan(payload)


if __name__ == "__main__":
    unittest.main()
