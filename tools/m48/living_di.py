"""Verify direct-light tail coverage for Living Room before interpreting timings."""
import json
from energy import root, run
import numpy as np

summary = {}
for i in range(3):
    name = f"pi_living_di_{i}"
    if not (root/name/"results.json").exists():
        run(name,WIDTH=1920,FRAMES=256,SCENES=0,RTX=1,RESTIR_DI="restir")
    data=json.loads((root/name/"results.json").read_text())["scenes"][0]
    t=data["restir_di_telemetry"]
    assert t["mode"]==1 and t["tail_lights_uploaded"]==t["tail_lights_registered"]
    ms=np.array(data["wall_samples_ms"][64:])
    summary[name]=dict(fps=1000/ms.mean(),p50_p95_p99=np.percentile(ms,[50,95,99]).tolist(),
        low_1pct=1000/np.sort(ms)[-int(np.ceil(len(ms)*.01)):].mean(),
        gpu_p50=data["gpu_frame_p50_ms"],restir=t)
    (root/"pi_living_di.json").write_text(json.dumps(summary,indent=2))
