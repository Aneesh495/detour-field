#!/usr/bin/env python3
"""
Reproducible experimental suite invoking the compiled `detour` binary across comparative
routing policies, acceptance gates, cross-validation, N-1 resilience, and microbenchmarks.
"""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EVIDENCE_DIR = ROOT / "evidence" / "research_run"


def run_detour(args: list[str]) -> str:
    bin_path = ROOT / "target" / "release" / "detour"
    if not bin_path.exists():
        subprocess.run(["cargo", "build", "--workspace", "--release"], cwd=ROOT, check=True)
    cmd = [str(bin_path), *args]
    res = subprocess.run(cmd, cwd=ROOT, check=True, capture_output=True, text=True)
    return res.stdout.strip()


def main() -> int:
    EVIDENCE_DIR.mkdir(parents=True, exist_ok=True)
    pack_path = ROOT / "data" / "seattle-pack" / "region_pack.json"
    if not pack_path.exists():
        print(run_detour(["bootstrap", "--out-dir", "data/seattle-pack"]))

    steps = [
        (["research", "--pack", str(pack_path), "--out-dir", str(EVIDENCE_DIR)], "comparative_analysis.json"),
        (["resilience", "--pack", str(pack_path), "--out", str(EVIDENCE_DIR / "resilience.json")], "resilience.json"),
        (["cross-validate", "--pack", str(pack_path), "--out", str(EVIDENCE_DIR / "cross_validation.json")], "cross_validation.json"),
        (["benchmark", "--pack", str(pack_path), "--out", str(EVIDENCE_DIR / "benchmark.json")], "benchmark.json"),
        (["invariants", "--pack", str(pack_path), "--out", str(EVIDENCE_DIR / "invariants.json")], "invariants.json"),
    ]

    summary: dict[str, object] = {}
    for cmd_args, filename in steps:
        out_line = run_detour(cmd_args)
        print(out_line)
        data_file = EVIDENCE_DIR / filename
        if data_file.exists():
            summary[filename] = json.loads(data_file.read_text(encoding="utf-8"))

    (EVIDENCE_DIR / "summary.json").write_text(
        json.dumps(summary, indent=2),
        encoding="utf-8",
    )
    print(f"Research experiment bundle written to {EVIDENCE_DIR}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
