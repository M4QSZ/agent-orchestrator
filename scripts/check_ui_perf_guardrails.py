#!/usr/bin/env python3
"""Static UI performance guardrails for Cockpit.

Prevents regressions that previously caused 60 FPS full-app redraw storms and
UI-thread NTFS stalls:
  1. Root view isolation: `main.rs` must mount `AppRootShell`, never `AgentCockpitApp`.
  2. No synchronous disk I/O (`std::fs::`, `OpenOptions`, `Path::is_file`,
     `Path::is_dir`, or sync `source_size::check_files`) in UI hot render paths.
  3. Adaptive animation cadence + runtime circuit-breaker remain wired.
  4. `incident_inbox::capture` stays off-thread via `incident_io_tx()`.
"""

from __future__ import annotations

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

HOT_UI_FILES = [
    "crates/ui/src/app/render_root.rs",
    "crates/ui/src/app/sidebar.rs",
    "crates/ui/src/app/sidebar_rows.rs",
    "crates/ui/src/app/sidebar_projects/folder.rs",
    "crates/ui/src/app/sidebar_projects/section.rs",
    "crates/ui/src/app/sidebar_cache/mod.rs",
    "crates/ui/src/app/sidebar_cache/build.rs",
    "crates/ui/src/app/sidebar_cache/render.rs",
    "crates/ui/src/app/sidebar_cache/render_more.rs",
    "crates/ui/src/app/main_chat.rs",
    "crates/ui/src/app/messages_feed.rs",
    "crates/ui/src/app/header.rs",
    "crates/ui/src/app/view_islands/mod.rs",
    "crates/ui/src/app/view_islands/defs.rs",
    "crates/ui/src/app/chat_timeline.rs",
    "crates/ui/src/app/chat_timeline/bars.rs",
    "crates/ui/src/app/runtime_events_complete/completed.rs",
]

FORBIDDEN_HOT_PATTERNS = [
    (re.compile(r"\bstd::fs::"), "synchronous std::fs call in UI hot path"),
    (re.compile(r"\bOpenOptions\b"), "synchronous OpenOptions in UI hot path"),
    (re.compile(r"\bPath::is_file\b"), "synchronous Path::is_file in UI hot path"),
    (re.compile(r"\bPath::is_dir\b"), "synchronous Path::is_dir in UI hot path"),
]


def strip_test_modules(lines: list[str]) -> list[tuple[int, str]]:
    """Return (1-based line_no, text) excluding `#[cfg(test)]` blocks."""
    out: list[tuple[int, str]] = []
    skip_depth = 0
    pending_test = False
    for idx, line in enumerate(lines, start=1):
        stripped = line.strip()
        if skip_depth > 0:
            skip_depth += stripped.count("{") - stripped.count("}")
            continue
        if stripped.startswith("#[cfg(test)]"):
            pending_test = True
            continue
        if pending_test:
            if "{" in stripped:
                skip_depth = stripped.count("{") - stripped.count("}")
                pending_test = False
                continue
            if stripped.endswith(";"):
                pending_test = False
                continue
        out.append((idx, line))
    return out


def check_hot_ui_files() -> list[str]:
    errors: list[str] = []
    for rel in HOT_UI_FILES:
        path = ROOT / rel
        if not path.is_file():
            errors.append(f"{rel}: missing expected UI hot file")
            continue
        lines = path.read_text(encoding="utf-8").splitlines()
        active = strip_test_modules(lines)
        bg_depth = 0
        for line_no, raw in active:
            code = raw.split("//", 1)[0]
            if "background_executor()" in code:
                bg_depth += max(1, code.count("{") - code.count("}"))
                continue
            if bg_depth > 0:
                bg_depth = max(0, bg_depth + code.count("{") - code.count("}"))
                continue
            for pat, reason in FORBIDDEN_HOT_PATTERNS:
                if pat.search(code):
                    errors.append(f"{rel}:{line_no}: {reason}: {raw.strip()}")
            if "source_size::check_files" in code:
                errors.append(
                    f"{rel}:{line_no}: source_size::check_files must run inside background_executor().spawn"
                )
    return errors


def check_structural_invariants() -> list[str]:
    errors: list[str] = []

    main_rs = (ROOT / "crates/ui/src/main.rs").read_text(encoding="utf-8")
    if "AppRootShell::new(" not in main_rs:
        errors.append("crates/ui/src/main.rs: Root::new must mount AppRootShell::new(app_entity)")
    if "Root::new(app_entity" in main_rs:
        errors.append("crates/ui/src/main.rs: Root::new must not mount AgentCockpitApp directly")

    render_root = (ROOT / "crates/ui/src/app/render_root.rs").read_text(encoding="utf-8")
    if "impl Render for AgentCockpitApp" in render_root:
        errors.append("crates/ui/src/app/render_root.rs: AgentCockpitApp must not impl Render (use AppRootShell)")
    if "ui_jank_breaker" not in render_root:
        errors.append("crates/ui/src/app/render_root.rs: runtime ui_jank_breaker must be wired")

    anims = (ROOT / "crates/ui/src/usage_ring/animations.rs").read_text(encoding="utf-8")
    if re.search(r"const\s+SHARED_TICK_INTERVAL_MS\s*:\s*u64\s*=\s*16\b", anims):
        errors.append("crates/ui/src/usage_ring/animations.rs: fixed 16ms global ticker is forbidden; use AnimCadence")
    if "UiJankCircuitBreaker" not in anims:
        errors.append("crates/ui/src/usage_ring/animations.rs: UiJankCircuitBreaker missing")

    collector = (ROOT / "crates/runtime/src/incident_inbox/collector.rs").read_text(encoding="utf-8")
    if "incident_io_tx()" not in collector:
        errors.append("crates/runtime/src/incident_inbox/collector.rs: capture() must enqueue on incident_io_tx()")

    return errors


def main() -> int:
    errors = check_hot_ui_files() + check_structural_invariants()
    if errors:
        print("UI performance guardrails FAILED:", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1
    print(f"UI performance guardrails OK ({len(HOT_UI_FILES)} hot UI files + 5 structural invariants checked).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
