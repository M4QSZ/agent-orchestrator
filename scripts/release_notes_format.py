"""Commit-to-bullet formatting and sanitization for Cockpit release notes."""
from __future__ import annotations

import re

COMMIT_RE = re.compile(
    r"^(feat|fix|perf|refactor|ui|ci|docs|chore|style|test|build)(?:\(([^)]+)\))?!?:\s*(.+)$",
    re.I,
)
SKIP_SUBJECT_RE = re.compile(
    r"^(?:chore\(release\):|release\s+v?\d+\.\d+|merge\s+(?:branch|pull request|remote-tracking))",
    re.I,
)
NOISE_TAG_RE = re.compile(r"\s*\[(?:skip ci|ci skip|skip version|local release)\]\s*", re.I)
LOCAL_URL_RE = re.compile(
    r"(?:https?|wss?)://(?:127\.0\.0\.1|localhost|0\.0\.0\.0|\[::1\]):[0-9]{1,5}\S*",
    re.I,
)
BUILD_PATH_RE = re.compile(
    r"(?:[A-Za-z]:[/\\]+Users[/\\]+|/Users/|/home/)[\w.-]+[/\\]+\S+|[/\\]agent-orchestrator[/\\](?:crates|target)[/\\]\S*",
    re.I,
)
SECRET_RE = re.compile(
    r"(?:sk-(?:proj-|ant-api\d+-)?[A-Za-z0-9_-]{24,}|gh[pousr]_[A-Za-z0-9]{20,}|sb_secret_[\w-]{16,}|AIza[\w-]{20,}|AKIA[A-Z0-9]{12,})"
)

SCOPE_LABELS = {
    "ui": "UI",
    "runtime": "Runtime",
    "core": "Core",
    "predictive": "Predictive",
    "pet": "Pets",
    "pets": "Pets",
    "suite": "Suite",
    "settings": "Settings",
    "mcp": "MCP",
    "relay": "Relay",
    "diagnostics": "Diagnostics",
    "persistence": "Persistence",
    "dive-in": "Dive In",
    "rts": "RTS",
    "android": "Android",
    "ios": "iOS",
    "mobile": "Mobile",
    "web": "Web",
    "pwa": "PWA",
    "linux": "Linux",
    "macos": "macOS",
    "windows": "Windows",
    "release": "Release",
    "updater": "Updater",
    "security": "Security",
    "voice": "Voice",
    "audio": "Audio",
    "git": "Git",
    "terminal": "Terminal",
    "browser": "Browser",
    "skills": "Skills",
    "bridge": "MCP Bridges",
    "bridges": "MCP Bridges",
    "perf": "Performance",
    "ci": "CI",
    "docs": "Docs",
    "billing": "Billing",
    "roblox": "Roblox",
    "blender": "Blender",
    "canva": "Canva",
    "cloud": "Cloud",
    "cluster": "Cluster",
}

TYPE_LABELS = {
    "feat": "Feature",
    "fix": "Fix",
    "perf": "Performance",
    "refactor": "Improvements",
    "ui": "UI",
    "docs": "Docs",
    "ci": "Release",
    "build": "Build",
    "test": "Quality",
    "style": "UI",
    "chore": "Maintenance",
}


def sanitize_text(text: str) -> str:
    out = NOISE_TAG_RE.sub(" ", text).strip()
    out = LOCAL_URL_RE.sub("local endpoint", out)
    out = BUILD_PATH_RE.sub("workspace path", out)
    out = SECRET_RE.sub("[redacted]", out)
    return re.sub(r"\s+", " ", out).strip()


def format_scope_label(commit_type: str, raw_scope: str | None) -> str:
    if raw_scope:
        parts = []
        for token in re.split(r"[,/+]", raw_scope):
            key = token.strip().lower()
            if not key:
                continue
            label = SCOPE_LABELS.get(key, key.replace("-", " ").title())
            if label not in parts:
                parts.append(label)
        if len(parts) == 1:
            return parts[0]
        if len(parts) == 2:
            return f"{parts[0]} & {parts[1]}"
        if parts:
            return ", ".join(parts[:-1]) + f" & {parts[-1]}"
    return TYPE_LABELS.get(commit_type.lower(), "Update")


def capitalize_summary(text: str) -> str:
    if not text:
        return text
    if text[0].islower() and not text.startswith(("iOS", "macOS", "iPhone", "iPad")):
        text = text[0].upper() + text[1:]
    if text[-1] not in ".!?":
        text += "."
    return text


def format_commit_bullets(commits: list[tuple[str, str]], max_items: int = 12) -> list[str]:
    bullets: list[str] = []
    seen: set[str] = set()

    def push(line: str) -> None:
        key = re.sub(r"\W+", " ", line.lower()).strip()
        if key and key not in seen and len(bullets) < max_items:
            seen.add(key)
            bullets.append(line)

    for raw_subject, raw_body in commits:
        subject = sanitize_text(raw_subject)
        if not subject or SKIP_SUBJECT_RE.match(subject):
            continue
        m = COMMIT_RE.match(subject)
        if m:
            label = format_scope_label(m[1], m[2])
            summary = capitalize_summary(sanitize_text(m[3]))
            if summary:
                push(f"- **{label}:** {summary}")
        else:
            push(f"- {capitalize_summary(subject)}")

        body_added = 0
        for raw_line in (raw_body or "").splitlines():
            line = raw_line.strip()
            if not line.startswith(("- ", "* ")):
                continue
            item = sanitize_text(line[2:])
            if not item or re.match(r"^(?:co-authored-by|signed-off-by|change-id):", item, re.I):
                continue
            if len(item) >= 12 and body_added < 3:
                push(f"- {capitalize_summary(item)}")
                body_added += 1

    if not bullets:
        bullets.append("- **Release:** Maintenance and stability updates.")
    return bullets
