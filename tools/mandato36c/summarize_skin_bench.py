"""Summarize matched CPU/GPU skin benchmarks produced by the M36 Raster harness."""

import argparse
import csv
import json
import math
from pathlib import Path
from statistics import mean


def summarize(path):
    run = json.loads(path.read_text(encoding="utf-8"))
    samples = run["samples"]
    wall = sorted(frame["frame_wall_ms"] for frame in samples)

    def percentile(p):
        return round(wall[math.ceil(len(wall) * p) - 1], 3)

    def average(field):
        values = [frame[field] for frame in samples if frame[field] is not None]
        return round(mean(values), 3) if values else ""

    return {
        "run": path.parent.name,
        "backend": run["backend"],
        "instances": run["instances"],
        "extent": "x".join(map(str, run["extent"])),
        "internal_extent": "x".join(map(str, run["internal_extent"])),
        "warmup": run["warmup"],
        "frames": len(samples),
        "fps_mean": round(1000 / mean(wall), 2),
        "fps_1pct_low": round(1000 / mean(wall[-math.ceil(len(wall) * 0.01):]), 2),
        "wall_p50_ms": percentile(0.50),
        "wall_p95_ms": percentile(0.95),
        "wall_p99_ms": percentile(0.99),
        "frame_gpu_avg_ms": average("completed_frame_gpu_ms"),
        "animation_cpu_avg_ms": average("animation_cpu_ms"),
        "pose_queue_cpu_avg_ms": average("queue_skin_cpu_ms"),
        "compute_record_cpu_avg_ms": average("compute_record_cpu_ms"),
        "compute_gpu_avg_ms": average("completed_skin_gpu_ms"),
        "draw_calls_max": max(frame["draw_calls"] for frame in samples),
        "triangles_max": max(frame["triangles"] for frame in samples),
        "animated_vertices": run["animated_vertices"],
        "bones_per_character": run["skeleton_bones_per_character"],
        "working_set_mib": round(run["host_after"]["process_working_set_mib"], 1),
        "device_local_used_mib": run["device_local_usage_mib"],
        "compute_buffer_bytes": run["compute_buffer_bytes"],
        "active_gpu_meshes": run["active_gpu_meshes"],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("captures", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    paths = sorted(args.captures.glob("bench-*/skin_benchmark.json"))
    if not paths:
        parser.error("no benchmark runs in the capture directory")
    rows = [summarize(path) for path in paths]
    with args.output.open("w", newline="", encoding="utf-8") as output:
        writer = csv.DictWriter(output, rows[0].keys())
        writer.writeheader()
        writer.writerows(rows)


if __name__ == "__main__":
    main()
