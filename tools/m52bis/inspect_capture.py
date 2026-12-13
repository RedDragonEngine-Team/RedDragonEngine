"""Build an offline per-frame inspector for a --trace capture, with measured support intervals."""
import argparse
import collections
import html
import json
import math
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument("video", type=Path)
args = parser.parse_args()
movie = args.video
lines = movie.with_suffix(".log").read_text(encoding="utf-8", errors="replace").splitlines()
frames = [json.loads(line[7:]) for line in lines if line.startswith("MOTION ")]
count = sum("Saved " in s and "frame_" in s and ".png" in s for s in lines)
if not movie.is_file() or count < 1 or [f["frame"] for f in frames[:count]] != list(range(count)):
    raise ValueError(f"Incomplete motion recording ({len(frames)} frames, {count} screenshots)")
frames = frames[:count]
runs = []
for leg in range(len(frames[0]["feet"])):
    active = None
    for f in frames:
        foot = f["feet"][leg]
        xyz = f["joints"][foot["index"]][2]
        xz = xyz[0], xyz[2]
        if not f["grounded"] or foot["lock"] is None:
            active = None
            continue
        if active is None or active["lock"] != foot["lock"] or active["state"] != f["state"]:
            active = dict(start=f["frame"], state=f["state"], leg=leg, lock=foot["lock"],
                          first=xz, max_drift_cm=0, max_lock_error_cm=0)
            runs.append(active)
        active["end"] = f["frame"]
        active["max_drift_cm"] = max(active["max_drift_cm"], math.dist(xz, active["first"])*100)
        active["max_lock_error_cm"] = max(active["max_lock_error_cm"], math.dist(xz, foot["lock"])*100)
states = dict(collections.Counter(f["state"] for f in frames))
report = dict(frames=count, states=states, contacts=runs)
print(states)
for state in states:
    values = sorted(r["max_drift_cm"] for r in runs if r["state"] == state and r["end"]-r["start"] >= 2)
    if values:
        print(state, len(values), "P95 cm", round(values[math.ceil(0.95*len(values))-1], 3))
movie.with_suffix(".contacts.json").write_text(json.dumps(report, indent=2, allow_nan=False))
template = Path(__file__).with_name("inspector.html").read_text(encoding="utf-8-sig")
movie.with_suffix(".html").write_text(
    template.replace("__MOVIE__", html.escape(movie.name, quote=True))
    .replace("__FRAMES__", json.dumps(frames, allow_nan=False, separators=(",", ":")).replace("<", "\\u003c")),
    encoding="utf-8")
