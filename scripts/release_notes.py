"""Generate, backfill, and extract per-version Cockpit release notes."""
from __future__ import annotations

import argparse
import datetime as dt
import json
import re
import subprocess
import sys
from pathlib import Path

from release_notes_format import (
    capitalize_summary,
    format_commit_bullets,
    format_scope_label,
    sanitize_text,
)

ROOT = Path(__file__).resolve().parents[1]
SEMVER_RE = re.compile(r"^v?(\d+)\.(\d+)\.(\d+)$")
SECTION_RE = re.compile(r"^##\s+\[?(\d+\.\d+\.\d+)\]?.*$", re.M)


def parse_semver(raw: str) -> tuple[int, int, int] | None:
    m = SEMVER_RE.match(raw.strip())
    return (int(m[1]), int(m[2]), int(m[3])) if m else None


def clean_version(raw: str) -> str:
    return raw.strip().lstrip("vV")


def has_bullets(body: str) -> bool:
    return any(line.lstrip().startswith(("- ", "* ")) for line in body.splitlines())


def split_changelog(text: str) -> tuple[str, list[tuple[str, str]]]:
    matches = list(SECTION_RE.finditer(text))
    if not matches:
        intro = text.strip() or "# Changelog\n\nAll notable changes to **Cockpit (`agent-orchestrator`)** will be documented in this file."
        return intro + "\n\n", []
    intro = text[: matches[0].start()].rstrip() + "\n\n"
    sections: list[tuple[str, str]] = []
    for idx, match in enumerate(matches):
        end = matches[idx + 1].start() if idx + 1 < len(matches) else len(text)
        sections.append((match[1], text[match.start() : end].rstrip() + "\n"))
    return intro, sections


def extract_version_notes(text: str, version: str) -> str:
    target = clean_version(version)
    _, sections = split_changelog(text)
    for ver, block in sections:
        if ver == target:
            return "\n".join(block.splitlines()[1:]).strip()
    return ""


def upsert_changelog(text: str, version: str, date_str: str, bullets: list[str]) -> str:
    target = clean_version(version)
    if parse_semver(target) is None:
        raise ValueError(f"Invalid semver: {version}")
    intro, sections = split_changelog(text)
    new_block = f"## {target} ({date_str})\n\n" + "\n".join(bullets) + "\n"

    kept: list[tuple[str, str]] = []
    replaced = False
    for ver, block in sections:
        if ver == target:
            if has_bullets("\n".join(block.splitlines()[1:]).strip()):
                return text
            kept.append((target, new_block))
            replaced = True
        else:
            kept.append((ver, block))
    if not replaced:
        kept.append((target, new_block))

    kept.sort(key=lambda item: parse_semver(item[0]) or (0, 0, 0), reverse=True)
    return intro + "\n".join(block.rstrip() + "\n" for _, block in kept)


def git_output(*args: str) -> str:
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True, encoding="utf-8", errors="replace")


def list_version_tags() -> list[str]:
    tags = [t.strip() for t in git_output("tag", "-l", "v*").splitlines() if parse_semver(t)]
    tags.sort(key=lambda t: parse_semver(t) or (0, 0, 0), reverse=True)
    return tags


def previous_tag(version: str, tags: list[str] | None = None) -> str | None:
    target = parse_semver(version)
    if target is None:
        return None
    for tag in tags if tags is not None else list_version_tags():
        parsed = parse_semver(tag)
        if parsed and parsed < target:
            return tag
    return None


def commits_in_range(prev_tag: str | None, end_ref: str = "HEAD") -> list[tuple[str, str]]:
    rev = f"{prev_tag}..{end_ref}" if prev_tag else f"{end_ref}~10..{end_ref}"
    try:
        raw = git_output("log", "--no-merges", "--format=%s%x1f%b%x1e", rev)
    except subprocess.CalledProcessError:
        raw = git_output("log", "--no-merges", "-n", "10", "--format=%s%x1f%b%x1e", end_ref)
    commits: list[tuple[str, str]] = []
    for record in raw.split("\x1e"):
        if not record.strip():
            continue
        subject, _, body = record.partition("\x1f")
        commits.append((subject.strip(), body.strip()))
    return commits


def ref_date(ref: str) -> str:
    try:
        date = git_output("log", "-1", "--format=%cs", ref).strip()
        if re.fullmatch(r"\d{4}-\d{2}-\d{2}", date):
            return date
    except subprocess.CalledProcessError:
        pass
    return dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%d")


def load_commits_json(path: Path) -> list[tuple[str, str]]:
    data = json.loads(path.read_text(encoding="utf-8"))
    items = data.get("commits", data) if isinstance(data, dict) else data
    out: list[tuple[str, str]] = []
    for entry in items or []:
        msg = (entry.get("commit", {}).get("message") if isinstance(entry, dict) else "") or ""
        subject, _, body = msg.partition("\n")
        out.append((subject.strip(), body.strip()))
    return out


def build_release_body(
    version: str,
    prev_tag: str | None,
    repo: str,
    changelog_text: str,
    fallback_commits: list[tuple[str, str]] | None = None,
) -> str:
    clean = clean_version(version)
    body = extract_version_notes(changelog_text, clean)
    if not has_bullets(body):
        body = "\n".join(format_commit_bullets(fallback_commits or []))
    lines = [f"### What's New in v{clean}", "", body.strip()]
    if prev_tag:
        lines.extend(["", f"**Full Changelog**: https://github.com/{repo}/compare/{prev_tag}...v{clean}"])
    return "\n".join(lines).strip() + "\n"


def cmd_update_changelog(args: argparse.Namespace) -> int:
    path = Path(args.changelog)
    text = path.read_text(encoding="utf-8") if path.is_file() else ""
    version = clean_version(args.version)
    prev = args.prev_tag or previous_tag(version)
    date_str = args.date or dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%d")
    bullets = format_commit_bullets(commits_in_range(prev, args.end_ref))
    path.write_text(upsert_changelog(text, version, date_str, bullets), encoding="utf-8", newline="\n")
    print(f"Updated {path} for v{version} ({len(bullets)} bullet(s), base={prev or 'HEAD~10'})")
    return 0


def cmd_release_body(args: argparse.Namespace) -> int:
    path = Path(args.changelog)
    text = path.read_text(encoding="utf-8") if path.is_file() else ""
    version = clean_version(args.version)
    prev = args.prev_tag or (previous_tag(version) if (ROOT / ".git").exists() else None)
    fallback: list[tuple[str, str]] = []
    if not has_bullets(extract_version_notes(text, version)):
        if args.commits_json:
            fallback = load_commits_json(Path(args.commits_json))
        elif (ROOT / ".git").exists():
            fallback = commits_in_range(prev, args.end_ref)
    body = build_release_body(version, prev, args.repo, text, fallback)
    if args.output:
        Path(args.output).write_text(body, encoding="utf-8", newline="\n")
    else:
        sys.stdout.write(body)
    return 0


def cmd_backfill(args: argparse.Namespace) -> int:
    path = Path(args.changelog)
    text = path.read_text(encoding="utf-8") if path.is_file() else ""
    min_ver = parse_semver(args.from_version) or (0, 2, 111)
    tags_asc = list(reversed(list_version_tags()))
    added = 0
    for idx, tag in enumerate(tags_asc):
        ver = clean_version(tag)
        parsed = parse_semver(ver)
        if not parsed or parsed < min_ver or has_bullets(extract_version_notes(text, ver)):
            continue
        prev = tags_asc[idx - 1] if idx > 0 else None
        text = upsert_changelog(text, ver, ref_date(tag), format_commit_bullets(commits_in_range(prev, tag)))
        added += 1
    path.write_text(text, encoding="utf-8", newline="\n")
    print(f"Backfilled {added} version(s) in {path}")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Cockpit release notes automation")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_up = sub.add_parser("update-changelog")
    p_up.add_argument("--version", required=True)
    p_up.add_argument("--date")
    p_up.add_argument("--prev-tag")
    p_up.add_argument("--end-ref", default="HEAD")
    p_up.add_argument("--changelog", default=str(ROOT / "CHANGELOG.md"))
    p_up.set_defaults(func=cmd_update_changelog)

    p_body = sub.add_parser("release-body")
    p_body.add_argument("--version", required=True)
    p_body.add_argument("--prev-tag")
    p_body.add_argument("--end-ref", default="HEAD")
    p_body.add_argument("--repo", default="M4QSZ/agent-orchestrator")
    p_body.add_argument("--changelog", default=str(ROOT / "CHANGELOG.md"))
    p_body.add_argument("--commits-json")
    p_body.add_argument("--output")
    p_body.set_defaults(func=cmd_release_body)

    p_bf = sub.add_parser("backfill")
    p_bf.add_argument("--from", dest="from_version", default="0.2.111")
    p_bf.add_argument("--changelog", default=str(ROOT / "CHANGELOG.md"))
    p_bf.set_defaults(func=cmd_backfill)

    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    raise SystemExit(main())
