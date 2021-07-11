#!/usr/bin/env python3
"""
Validates public markdown documentation for formatting, absence of em dashes,
existence of required ADRs, diagrams, walkthroughs, and local markdown links.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LINK_RE = re.compile(r"\[[^\]]+\]\(([^)]+)\)")


def check_no_em_dash(path: Path, text: str, errors: list[str]) -> None:
    if "\u2014" in text:
        errors.append(f"{path.relative_to(ROOT)}: contains disallowed em dash character")


def check_links(path: Path, text: str, errors: list[str]) -> None:
    for match in LINK_RE.finditer(text):
        target = match.group(1).strip()
        if target.startswith(("http://", "https://", "mailto:", "#")):
            continue
        target_path = target.split("#", 1)[0]
        if not target_path:
            continue
        resolved = (path.parent / target_path).resolve()
        if not resolved.exists():
            errors.append(f"{path.relative_to(ROOT)}: broken relative link '{target}'")


def main() -> int:
    errors: list[str] = []
    md_files = [ROOT / "README.md", ROOT / "THIRD_PARTY_NOTICES.md"]
    docs_dir = ROOT / "docs"
    if docs_dir.exists():
        md_files.extend(sorted(docs_dir.rglob("*.md")))

    for path in md_files:
        if not path.exists():
            errors.append(f"Missing required doc: {path.relative_to(ROOT)}")
            continue
        text = path.read_text(encoding="utf-8")
        check_no_em_dash(path, text, errors)
        check_links(path, text, errors)

    if docs_dir.exists():
        adrs = sorted((docs_dir / "adr").glob("*.md"))
        if len(adrs) < 12:
            errors.append(f"Expected at least 12 ADRs, found {len(adrs)}")
        walkthroughs = sorted((docs_dir / "walkthroughs").glob("*.md"))
        if len(walkthroughs) < 4:
            errors.append(f"Expected at least 4 walkthroughs, found {len(walkthroughs)}")
        dots = sorted((docs_dir / "diagrams").glob("*.dot"))
        if len(dots) < 12:
            errors.append(f"Expected at least 12 .dot diagrams, found {len(dots)}")
        for dot_file in dots:
            if not dot_file.with_suffix(".svg").exists() or not dot_file.with_suffix(".png").exists():
                errors.append(f"Diagram {dot_file.name} missing rendered .svg or .png")

    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1
    print(f"Documentation check passed across {len(md_files)} markdown files.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
