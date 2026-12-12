"""Verify the soak independently from the launcher and keep diagnostic data separate."""
import csv
import json
from collections import Counter
import re
import numpy as np
from energy import root

out = root/"pi_soak"
manifest = json.loads((out/"run.json").read_text(encoding="utf-8-sig"))
reference = json.loads((root/"pi_after/run.json").read_text())
assert manifest["sha256"].lower()==reference["sha256"].lower()
assert manifest["source"]==reference["commit"]
assert manifest["exitCode"]==0 and manifest["elapsed"]>=7200
console=(out/"console.log").read_text()
match=re.search(r"Soak elapsed=([0-9.]+)s, frames=(\d+)",console)
assert match and float(match[1])>=7200
frames=Counter()
last=-1.0
max_vvl=[0,0,0]
max_tracked=0
wall=[]
gpu=[]
with (out/"soak.jsonl").open() as stream:
    for i,line in enumerate(stream,1):
        v=json.loads(line)
        assert v["frame"]==i and v["s"]>=last
        last=v["s"]
        frames[v["scene"]+(" RTX" if v["rt"] else " raster")]+=1
        assert v["validation"] is not None
        max_vvl=[max(a,b) for a,b in zip(max_vvl,v["validation"])]
        max_tracked=max(max_tracked,v["tracked_bytes"])
        wall.append(v["wall_ms"])
        gpu.append(v["gpu_ms"])
assert i==int(match[2]) and last>7198 and np.isfinite(wall+gpu).all()
with (out/"memory.csv").open(encoding="utf-8-sig") as file:
    rows=list(csv.DictReader(file))
memory={key:max(int(r[key]) for r in rows) for key in list(rows[0])[1:]}
data=dict(elapsed=float(match[1]),last_frame_s=last,frames=i,coverage=frames,validation_max=max_vvl,
    peak_tracked_bytes=max_tracked,peaks=memory,samples=len(rows),
    wall_ms=np.percentile(wall,[50,95,99,100]).tolist(),gpu_ms=np.percentile(gpu,[50,95,99,100]).tolist())
(out/"summary.json").write_text(json.dumps(data,indent=2,allow_nan=False))
print(json.dumps(data))
