#!/usr/bin/env python3
"""Validate mobile message and search hints against the two actual field backgrounds."""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
IOS = ROOT / "ios/CockpitMobile"
ANDROID = ROOT / "android/app/src/main/java/com/cockpit/mobile"


def catalog(source):
    rows = {}
    pattern = r'ThemeSpec\((?:id: )?"([^"]+)"(.*?)(?=\n\s*ThemeSpec\(|\n\s*[\]\)])'
    for name, body in re.findall(pattern, source, re.S):
        colors = [int(h, 16) for h in re.findall(r"0x([a-fA-F0-9]{6})\b", body)]
        if len(colors) != 15 or name in rows:
            raise ValueError("Unexpected palette format for " + name)
        rows[name] = ("true" in body, colors)
    if len(rows) != 23:
        raise ValueError(f"Expected 23 palettes, got {len(rows)}")
    return rows


def blend(a, b, t):
    total = 0
    for shift in (16, 8, 0):
        x, y = (a >> shift) & 255, (b >> shift) & 255
        total |= int(x + (y - x) * t + 0.5) << shift
    return total


def luminance(color):
    def linear(shift):
        c = ((color >> shift) & 255) / 255
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    return 0.2126 * linear(16) + 0.7152 * linear(8) + 0.0722 * linear(0)


def check():
    swift = (IOS / "Core/CockpitTheme.swift").read_text()
    kotlin = (ANDROID / "CockpitTheme.kt").read_text()
    for source, token in [
        (swift, "fieldHint = Color(hex: blendHex(s.muted, s.fg, t: 0.25))"),
        (kotlin, "fieldHint = blend(s.muted, s.fg, 0.25f)"),
        (swift, "s.isDark ? blendHex(s.bg, s.secondary, t: 0.65) : s.card"),
        (kotlin, "if (s.isDark) blend(s.bg, s.secondary, 0.65f) else s.card"),
    ]:
        if token not in source:
            raise ValueError("Update the test for the current field colors: " + token)
    for name in ("ComposerDockView", "SidebarDrawerView"):
        if ".foregroundColor(CockpitTheme.fieldHint)" not in (IOS / f"Views/{name}.swift").read_text():
            raise ValueError(name)
    for name in ("CockpitLayout", "CockpitUiHelpers"):
        if "setHintTextColor(CockpitTheme.fieldHint)" not in (ANDROID / f"{name}.kt").read_text():
            raise ValueError(name)
    rows = catalog(swift)
    other = catalog(kotlin)
    ratios = []
    for name, (dark, colors) in rows.items():
        if other.get(name) != (dark, colors):
            raise ValueError("iOS and Android palettes differ: " + name)
        bg, card, secondary, _, fg, muted = colors[3:9]
        hint = luminance(blend(muted, fg, 0.25))
        search = blend(bg, secondary, 0.65) if dark else card
        for role, color in (("composer", card), ("search", search)):
            low, high = sorted((hint, luminance(color)))
            ratio = (high + 0.05) / (low + 0.05)
            if ratio < 4.5:
                raise ValueError(f"{name} {role}: {ratio:.2f}")
            ratios.append((ratio, name, role))
    print(f"PASS iOS and Android, {len(rows)} palettes, {len(ratios)} field pairs each")
    print("Minimum %.2f:1 on %s %s" % min(ratios))


if __name__ == "__main__":
    check()
