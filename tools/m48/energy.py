"""Run from the repository root with Python 3 and NumPy."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import numpy as np

root = Path("D:/rde-m48-evidence")
exe = Path("D:/rde-m42-target/release/examples/dragon_graphics_production_showcase.exe")


def run(name, **settings):
    out = root / name
    out.mkdir(exist_ok=False)
    env = {k:v for k,v in os.environ.items() if not k.startswith("RDE_")}
    env.update({"RDE_"+k:str(v) for k,v in settings.items()})
    env["RDE_OUTPUT"] = str(out)
    if "VK_VALIDATION" in settings:
        env["VK_LAYER_PATH"] = "D:/rde-m42-evidence/vvl"
    import hashlib
    meta = dict(commit=subprocess.check_output(["git","rev-parse","HEAD"],text=True).strip(),
                sha256=hashlib.sha256(exe.read_bytes()).hexdigest(), settings=settings)
    (out/"run.json").write_text(json.dumps(meta,indent=2))
    with (out/"console.log").open("wb") as log:
        subprocess.run([exe],env=env,stdout=log,stderr=subprocess.STDOUT,check=True)


def read(path):
    w,h = np.fromfile(path,dtype="<u4",count=2)
    a = np.fromfile(path,dtype="<f4",offset=8).reshape(h,w,3).astype(float)
    if not np.isfinite(a).all():
        raise ValueError(path)
    return a


def gallery():
    html = """<!doctype html><meta charset=utf-8><title>M48 · Trasporto HDR</title>
<style>body{background:#121820;color:#eee;font:16px system-ui;margin:4%}
section{display:grid;grid-template-columns:repeat(4,1fr);gap:12px}
img{width:100%;image-rendering:pixelated}h2{margin-top:3em}a{color:#8edfff}</style>
<h1>M48 · Trasporto HDR</h1>RTX 256 × 144 ridotto 4× · PT 64 × 36, 1024 SPP.
Le immagini sono mappate per il display. Bias calcolato prima della mappatura.
Blu indica deficit, rosso eccesso. Il riferimento cambia tra le due prove."""
    report = {}
    scenes = sorted((root/"pi_after/reference").glob("*/comparison.json"))
    if len(scenes)!=7:
        raise ValueError("Incomplete campaign")
    for f in scenes:
        d = f.parent
        name = d.name
        b = root/"def_base/reference"/name
        html += f"<h2>{name}</h2><section>"
        for label, src in [("RTX iniziale",b/"rt_final.png"),("RTX aggiornato",d/"rt_final.png"),
                           ("PT aggiornato",d/"pt_final.png"),("Errore relativo",d/"heat_final_rel.png")]:
            html += f"<div>{label}<img src='{src.relative_to(root).as_posix()}'></div>"
        html += "</section>"
        report[name] = {}
        for channel in ("final","direct","indirect","emission"):
            ref = read(d/f"pt_{channel}.f32")
            for tag,path in [("base",b),("after",d)]:
                rt = read(path/f"rt_{channel}.f32")
                err = rt-ref
                weights = [.2126,.7152,.0722]
                mean = (ref@weights).mean()
                bias = 100*(err@weights).mean()/mean if mean>1e-8 else None
                rgb = [100*x/y if y>1e-8 else None for x,y in zip(err.mean((0,1)),ref.mean((0,1)))]
                report[name][channel+"_"+tag] = dict(bias=bias,bias_rgb=rgb,
                    rmse=float(np.sqrt((err**2).mean())),
                    abs_luma_p50_p95_p99=np.percentile(abs(err@weights),[50,95,99]).tolist())
                if channel=="final":
                    html += f"<p>{tag} · bias {bias:+.2f}%</p>" if bias is not None else "<p>Riferimento nero</p>"
        html += f"<a href='{f.relative_to(root).as_posix()}'>Metriche e convergenza</a>"
        print(name, [round(v["bias"],2) if v["bias"] is not None else None for v in report[name].values()])
    (root/"pi_metrics.json").write_text(json.dumps(report,indent=2,allow_nan=False))
    (root/"pi_gallery.html").write_text(html,encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("task",choices=["gallery","compare","validation","bench"])
    task=parser.parse_args().task
    if task=="gallery":
        gallery()
    elif task=="compare":
        run("pi_after",WIDTH=256,FRAMES=16,SCENES="28,9,24,25,26,27,10",REFERENCE="compare",RTX=1,PT_SPP="64,256,1024")
    elif task=="validation":
        for mode,extra in [("raster",{}),("rtx",dict(RTX=1))]:
            run("pi_vvl_"+mode,WIDTH=1280,FRAMES=32,SCENES="0,9,19",VK_VALIDATION=1,**extra)
    else:
        for i in range(3):
            for mode,extra in [("raster",{}),("rtx",dict(RTX=1))]:
                run(f"pi_{mode}_{i}",WIDTH=1920,FRAMES=256,SCENES="0",**extra)
