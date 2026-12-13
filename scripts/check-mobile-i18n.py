#!/usr/bin/env python3
"""Check English/Spanish display strings in Cockpit Mobile without launching a device.

This covers literal pairs, common label APIs, and template variables. It does not
classify data supplied by the user, the operating system, or another machine.
"""
import collections
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parents[1]
MOBILE = {"ios": ("ios/CockpitMobile", "*.swift"), "android": ("android/app/src/main/java", "*.kt")}
STRING = r'"((?:[^"\\\n]|\\.)*)"'
PAIRS = [
    re.compile(r'\buiText\(\s*' + STRING + r',\s*' + STRING + r'\s*\)'),
    re.compile(r'if \(MobileLanguage\.english\)\s*' + STRING + r'\s+else\s+' + STRING),
]
DIRECT = re.compile(
    r'\b(?:(?:Button|Text|Label|TextField|SecureField|Picker|navigationTitle|accessibilityHint|'
    r'accessibilityLabel|text|pillButton|showNotice|showToast|sectionHeader|field|showSheet|'
    r'showErrorDialog|setTitle|setMessage|setText)\(\s*|(?:hint|contentDescription|\.text)\s*=\s*)' + STRING
)
VARIABLE = re.compile(r'\\\((?:[^()\n]|\([^()\n]*\))*\)|\$\{[^}]*\}|\$\w+')
SHARED = {"Cockpit", "Color", "GEMINI_API_KEY (BYOK)", "Auto", "· Local", "4G", "http://192.168.1.10:47823"}


def check(text, path):
    for pattern in PAIRS:
        for match in pattern.finditer(text):
            en, es = match.groups()
            line = text.count("\n", 0, match.start()) + 1
            if not en.strip() or not es.strip():
                raise ValueError(f"{path}:{line} empty translation")
            if sorted(VARIABLE.findall(en)) != sorted(VARIABLE.findall(es)):
                raise ValueError(f"{path}:{line} template inputs differ")
            yield path, line, es, en
    for i, line in enumerate(text.splitlines(), 1):
        if line.lstrip().startswith(("//", "/*", "*")):
            continue
        for match in DIRECT.finditer(line):
            label = VARIABLE.sub("", match[1]).strip()
            if label in SHARED or not re.search(r"[a-zA-ZáéíóúñÁÉÍÓÚÑ]{2}", label):
                continue
            # A language choice inside a Swift or Kotlin interpolation is not a literal.
            if match[1].count("\\(") > match[1].count(")") or match[1].count("${") > match[1].count("}"):
                if "uiText(" in line:
                    continue
            raise ValueError(f"{path}:{i} untranslated display text {label!r}")


def catalogue():
    for system, (base, glob) in MOBILE.items():
        for path in sorted((ROOT / base).rglob(glob)):
            for entry in check(path.read_text(encoding="utf-8"), path.relative_to(ROOT)):
                yield system, *entry


def main():
    for bad in ['Button("Borrar")', 'contentDescription = "Close"', 'uiText("", "Salir")',
                r'uiText("Delete?", "¿Eliminar a \(name)?")', 'uiText("Hi $name", "Hola $id")']:
        try:
            list(check(bad, "fixture"))
        except ValueError:
            continue
        raise ValueError(f"Expected a failure for {bad!r}")
    rows = list(catalogue())
    counts = collections.Counter(row[0] for row in rows)
    for system in MOBILE:
        if not counts[system]:
            raise ValueError(f"No mobile display pairs found for {system}")
        print(f"PASS {system} checked {counts[system]} display pairs")
    print("PASS rejected 5 invalid examples")


if __name__ == "__main__":
    main()
