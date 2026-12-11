"""Summarize Mandato 36-F crowd dispatches and time-series soak evidence."""

import argparse
import csv
import json
import runpy
from collections import defaultdict
from pathlib import Path
from statistics import mean


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def crowd(root, output):
    helper = Path(__file__).resolve().parents[1] / "mandato36c/summarize_skin_bench.py"
    summarize = runpy.run_path(str(helper))["summarize"]
    rows = []
    for path in sorted(root.glob("bench-*/skin_benchmark.json")):
        run = read_json(path)
        frames = run["samples"]
        row = summarize(path)
        row.update(
            deformation_groups=run.get("deformation_groups", run["instances"]),
            phase_buckets=run["phase_buckets"],
            evaluated_pose_groups_mean=round(mean(f["evaluated_pose_groups"] for f in frames), 2),
            dispatches_mean=round(mean(f["compute_dispatches"] for f in frames), 2),
            dispatched_vertices_mean=round(mean(f.get("dispatched_vertices", 0) for f in frames), 2)
            if "dispatched_vertices" in frames[0] else "",
            lod_distribution=";".join(map(str, frames[-1]["lod_distribution"])),
            shared_source_bindings=run.get("shared_source_bindings", 0),
        )
        rows.append(row)
    if not rows:
        raise SystemExit(f"No crowd runs in {root}")
    with output.open("w", newline="", encoding="utf-8") as stream:
        writer = csv.DictWriter(stream, rows[0].keys())
        writer.writeheader()
        writer.writerows(rows)


def soak(root, output):
    completed_path = root / "skin_benchmark.json"
    completed = read_json(completed_path) if completed_path.exists() else {}
    intervals = defaultdict(list)
    with (root / "soak.ndjson").open(encoding="utf-8") as stream:
        for line in stream:
            if not line.endswith("\n"):
                break
            sample = json.loads(line)
            intervals[int(sample["elapsed_s"]) // 300].append(sample)

    def summarize(items):
        def stats(values):
            return {"first": values[0], "last": values[-1], "min": min(values), "max": max(values)}

        return {
            "backend": items[0]["backend"],
            "frame_slots": items[0]["slots"],
            "samples": len(items),
            "elapsed_s": [items[0]["elapsed_s"], items[-1]["elapsed_s"]],
            "completed_frame_numbers": [items[0]["frame"], items[-1]["frame"]],
            "sampled_frame_wall_ms": stats([i["metrics"]["frame_wall_ms"] for i in items]),
            "compute_logical_bytes": stats([i["compute_bytes"] for i in items]),
            "device_local_usage_mib": stats([i["device_local_mib"] for i in items]),
            "process_working_set_mib": stats([i["host"]["process_working_set_mib"] for i in items]),
            "validation_last": items[-1]["validation"],
        }

    result = {
        "completed": bool(completed),
        "measured_frames": completed.get("measured_frames"),
        "measured_elapsed_s": completed.get("measured_elapsed_s"),
        "intervals": [summarize(items) for items in intervals.values()],
    }
    output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("kind", choices=("crowd", "soak"))
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    {"crowd": crowd, "soak": soak}[args.kind](args.root, args.output)
