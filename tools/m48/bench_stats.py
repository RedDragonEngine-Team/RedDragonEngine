"""Summarize independent Living Room runs. Drop an additional 64 frames per run."""
import json
from pathlib import Path
import numpy as np

root = Path("D:/rde-m48-evidence")
stats = {}
for mode in ("raster", "rtx"):
    for i in range(3):
        name = f"pi_{mode}_{i}"
        scene = json.loads((root/name/"results.json").read_text())["scenes"][0]
        wall = np.array(scene["wall_samples_ms"][64:])
        if len(wall)<100 or not np.isfinite(wall).all() or min(wall)<=0:
            raise ValueError(name)
        n = int(np.ceil(len(wall)*0.01))
        stats[name] = dict(samples=len(wall),fps=1000/wall.mean(),
            low_1pct=1000/np.sort(wall)[-n:].mean(),
            wall_p50_p95_p99=np.percentile(wall,[50,95,99]).tolist(),
            gpu_full_run_p50=scene["gpu_frame_p50_ms"])
        print(name,stats[name])
(root/"pi_bench.json").write_text(json.dumps(stats,indent=2))
