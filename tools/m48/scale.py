"""Native resolution and light-budget sweeps. Preserve both load distributions."""
import json
from energy import root, run

summary = {}
def test(name, **settings):
    if not (root/name/"results.json").exists():
        run(name, **settings)
    data = json.loads((root/name/"results.json").read_text())
    scene = data["scenes"][0]
    meta = json.loads((root/name/"run.json").read_text())
    summary[name] = {k:scene.get(k) for k in (
        "wall_fps","gpu_frame_p50_ms","gpu_frame_p95_ms","gpu_frame_p99_ms",
        "wall_frame_p50_ms","wall_p95_ms","wall_p99_ms","internal_resolution",
        "cluster_candidates_selected_overflows_peak","restir_di_telemetry")}
    summary[name]["sha256"] = meta["sha256"]
    (root/"pi_scale.json").write_text(json.dumps(summary,indent=2))

for n in [8192,16384]:
    for dist in ["uniform","concentrated"]:
        test(f"pi_{dist}_{n}",WIDTH=1280,FRAMES=128,SCENES=18,RTX=1,
             GI_QUALITY="High",LIGHT_COUNT=n,LIGHT_DIST=dist,RESTIR_DI="restir",
             RESTIR_REF_CAP=16384)
for width in [2560,3840]:
    for mode,extra in [("raster",{}),("rtx",dict(RTX=1))]:
        test(f"pi_{mode}_{width}",WIDTH=width,FRAMES=128,SCENES=0,**extra)
