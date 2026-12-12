"""Native RTX signal checks. Raw and filtered data are in scene-linear units."""
import json
import numpy as np
from energy import read, root, run

summary = {}
for name, kwargs in [
    ("normal",{}), ("repeat",{}), ("no_probes",dict(DGI_NO_PROBES=1)),
    ("ultra",dict(GI_QUALITY="Ultra")), ("motion",dict(SEQUENCE=600))
]:
    out = root/("pi_signal_"+name)
    if not (out/"results.json").exists():
        run(out.name, WIDTH=320, FRAMES=256, RTX=1, HDR_RAW=1,
            SCENES="9,10,19" if name!="motion" else "19", **kwargs)
    for path in (out/"screenshots").glob("*.hdr.f32"):
        img = read(path)
        raw = read(path.with_name(path.name.replace(".hdr.",".raw.")))
        base = read(root/"pi_signal_normal/screenshots"/path.name)
        y = [.2126,.7152,.0722]
        summary[name+"_"+path.stem] = dict(
            filtered_luma=(img@y).mean(),raw_luma=(raw@y).mean(),
            delta_pct=100*((img@y).mean()/(raw@y).mean()-1) if (raw@y).mean()>0 else None,
            rmse_vs_normal=np.sqrt(((img-base)**2).mean()))
    if name=="motion":
        frames=sorted((out/"frame_sequences").glob("*.rgba"))
        assert len(frames)==600
        diffs=[]
        prev=None
        for path in frames:
            a=np.fromfile(path,dtype=np.uint8).reshape(-1,4)[:,:3].astype(float)
            if prev is not None:
                diffs.append(abs(a-prev).mean())
            prev=a
        summary["display_frame_mad_p50_p95_max"]={
            str(i):np.percentile(diffs[i:j-1],[50,95,100]).tolist()
            for i,j in [(0,60),(60,240),(240,360),(360,480),(480,540),(540,600)]}
    (root/"pi_signals.json").write_text(json.dumps(summary,indent=2,allow_nan=False))
