#!/usr/bin/env python3
"""
MANDATO 52 WS88 — Full Workspace Regression Suite Runner:
Runs `cargo test -p <crate>` across all workspace crates and writes exact counts
to D:\rde-m52-evidence\bench\ws88_test_results.json.
"""
import json, os, re, subprocess, time
from pathlib import Path

MANIFEST = r"C:\Users\Marco\RedDragonEngine\Cargo.toml"
OUT = Path(r"D:\rde-m52-evidence\bench\ws88_test_results.json")
OUT.parent.mkdir(parents=True, exist_ok=True)

CRATES = [
    "engine_core",
    "engine_assets",
    "engine_animation",
    "engine_physics",
    "engine_world",
    "engine_ai",
    "engine_ui",
    "engine_render",
    "engine_gameplay",
    "engine_scripting",
    "engine_editor",
    "engine_runtime",
]

env = os.environ.copy()
env["CARGO_TARGET_DIR"] = r"D:\rde-m42-target"

summary = {"crates": [], "total_passed": 0, "total_failed": 0, "total_ignored": 0}
for crate in CRATES:
    t0 = time.perf_counter()
    res = subprocess.run(
        ["cargo", "test", "-p", crate, "--manifest-path", MANIFEST],
        env=env, capture_output=True, text=True,
    )
    dur = round(time.perf_counter() - t0, 2)
    combined = res.stdout + "\n" + res.stderr
    passed = sum(int(m.group(1)) for m in re.finditer(r"(\d+) passed;", combined))
    failed = sum(int(m.group(1)) for m in re.finditer(r"(\d+) failed;", combined))
    ignored = sum(int(m.group(1)) for m in re.finditer(r"(\d+) ignored;", combined))
    row = {
        "crate": crate,
        "exit_code": res.returncode,
        "passed": passed,
        "failed": failed,
        "ignored": ignored,
        "duration_s": dur,
    }
    summary["crates"].append(row)
    summary["total_passed"] += passed
    summary["total_failed"] += failed
    summary["total_ignored"] += ignored
    print(f"  {crate:18s}: rc={res.returncode} passed={passed:3d} failed={failed} ignored={ignored} ({dur}s)")

OUT.write_text(json.dumps(summary, indent=2), encoding="utf-8")
print("WS88 TOTALS:", summary["total_passed"], "passed,", summary["total_failed"], "failed ->", OUT)
