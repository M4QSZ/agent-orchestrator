"""Run with python -B scripts/test_release_notes.py."""
from pathlib import Path
import tempfile
import unittest

import release_notes as rn
import release_package as rp


class ReleaseNotesTests(unittest.TestCase):
    def test_formats_conventional_commits_and_skips_release_noise(self):
        commits = [
            ("chore(release): v0.2.247 [skip ci]", ""),
            ("Merge branch 'main' of origin", ""),
            ("perf(predictive): cache custom_vocab stat checks with 2s TTL", ""),
            ("feat(ui,runtime): pet portal animations & predictive upgrades [skip version]", "- Adds portal shader transitions\nCo-Authored-By: Bot <b@x>"),
            ("fix(suite): replace Tess with Cluster", ""),
        ]
        bullets = rn.format_commit_bullets(commits)
        self.assertEqual(
            bullets,
            [
                "- **Predictive:** Cache custom_vocab stat checks with 2s TTL.",
                "- **UI & Runtime:** Pet portal animations & predictive upgrades.",
                "- Adds portal shader transitions.",
                "- **Suite:** Replace Tess with Cluster.",
            ],
        )

    def test_sanitizes_local_urls_paths_and_secrets(self):
        bullets = rn.format_commit_bullets([
            ("fix(relay): stop calling http://127.0.0.1:9223/json from C:\\Users\\Miguel\\dev\\foo and sk-proj-" + "A" * 36, ""),
        ])
        joined = "\n".join(bullets)
        self.assertNotIn("127.0.0.1:9223", joined)
        self.assertNotIn("C:\\Users\\Miguel", joined)
        self.assertNotIn("sk-proj-", joined)
        with tempfile.TemporaryDirectory() as tmp:
            p = Path(tmp) / "CHANGELOG.md"
            p.write_text(joined, encoding="utf-8")
            rp.scan(p)

    def test_upsert_is_idempotent_and_sorted_descending(self):
        base = "# Changelog\n\nIntro.\n\n## 0.2.180 (2026-12-25)\n\n- Existing hand-written note.\n\n## [0.2.86] - 2026-12-11\n\n- Older note.\n"
        out = rn.upsert_changelog(base, "0.2.247", "2026-12-29", ["- **Predictive:** Cache vocab."])
        self.assertLess(out.index("## 0.2.247"), out.index("## 0.2.180"))
        self.assertLess(out.index("## 0.2.180"), out.index("## [0.2.86]"))
        # Preserves existing version if it already has bullets.
        same = rn.upsert_changelog(out, "0.2.180", "2026-12-25", ["- Should not overwrite."])
        self.assertEqual(same, out)
        self.assertIn("Existing hand-written note.", same)

    def test_extract_and_release_body_fallback(self):
        changelog = "# Changelog\n\n## 0.2.247 (2026-12-29)\n\n- **Predictive:** Cache vocab.\n\n## [0.2.86] - 2026-12-11\n\n- Zip fix.\n"
        self.assertEqual(rn.extract_version_notes(changelog, "v0.2.247"), "- **Predictive:** Cache vocab.")
        self.assertEqual(rn.extract_version_notes(changelog, "0.2.86"), "- Zip fix.")
        body = rn.build_release_body("0.2.247", "v0.2.246", "M4QSZ/agent-orchestrator", changelog)
        self.assertIn("### What's New in v0.2.247", body)
        self.assertIn("- **Predictive:** Cache vocab.", body)
        self.assertIn("compare/v0.2.246...v0.2.247", body)
        # Fallback when version missing from CHANGELOG.md.
        fb = rn.build_release_body(
            "0.2.248",
            "v0.2.247",
            "M4QSZ/agent-orchestrator",
            changelog,
            fallback_commits=[("fix(ui): show release notes automatically", "")],
        )
        self.assertIn("- **UI:** Show release notes automatically.", fb)

    def test_repo_changelog_passes_release_package_scan(self):
        changelog = Path(__file__).resolve().parents[1] / "CHANGELOG.md"
        rp.scan(changelog)


if __name__ == "__main__":
    unittest.main()
