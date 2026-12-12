"""Compare independent 1024 and 4096 SPP seeds without rewriting earlier evidence."""
import json
import numpy as np
from energy import root, read, run

out = root/"pi_extended"
if not (out/"results.json").exists():
    run(out.name,WIDTH=256,FRAMES=16,SCENES="9,10,24,25,26,27",REFERENCE="compare",RTX=1,PT_SPP="4096")
a = json.loads((out/"run.json").read_text())
b = json.loads((root/"pi_after/run.json").read_text())
assert a["sha256"] == b["sha256"]
results = {}
for d in (out/"reference").iterdir():
    old = root/"pi_after/reference"/d.name
    result = {}
    for key in ["final","direct","indirect","emission"]:
        x = read(old/f"pt_{key}.f32")
        y = read(d/f"pt_{key}.f32")
        rt = read(old/f"rt_{key}.f32")
        lum = [.2126,.7152,.0722]
        mean = (y@lum).mean()
        if mean>1e-8:
            result[key] = dict(delta_pt_pct=100*((x@lum).mean()/mean-1),
                pt_relative_rmse=np.sqrt(np.mean(((x-y)@lum)**2))/mean,
                rt_bias_pct=100*((rt@lum).mean()/mean-1))
    results[d.name]=result
(root/"pi_extended.json").write_text(json.dumps(results,indent=2,allow_nan=False))
