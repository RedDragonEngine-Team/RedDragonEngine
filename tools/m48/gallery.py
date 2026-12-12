"""Build an offline visual index without duplicating screenshots."""
from html import escape
import json
from pathlib import Path
import os
from energy import root

def src(path):
    if not path.is_file():
        raise FileNotFoundError(path)
    return escape(Path(os.path.relpath(path,root)).as_posix(),quote=True)

def figure(label,path):
    url=src(path)
    return f'<figure><a href="{url}"><img loading="lazy" src="{url}" alt="{escape(label)}"></a><figcaption>{escape(label)}</figcaption></figure>'

def capture(folder,scene):
    data=json.loads((folder/"results.json").read_text())
    row=next(s for s in data["scenes"] if scene in s["scene"])
    return row,next((folder/"screenshots").glob("*"+row["scene"]+".png"))

html="""<!doctype html><html lang="it"><meta charset="utf-8"><title>M48 · Confronti</title>
<style>body{background:#12161e;color:#eef2fa;margin:4%;font:16px/1.5 system-ui}
main{max-width:1640px;margin:auto}h1{font-size:clamp(28px,5vw,68px);line-height:1.04}
h2{border-top:1px solid #49515d;padding-top:24px;margin-top:48px}section{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(290px,100%),1fr));gap:16px}
img{width:100%;aspect-ratio:16/9;object-fit:contain;background:#090d12}figure{margin:0}a,small{color:#8fddcd}
p{max-width:90ch}figcaption{color:#b4becb}strong{color:#ffd090}</style>
<main><small>RED DRAGON ENGINE · RTX 3060 · 9dee405</small><h1>Luce diretta e indiretta</h1>
<p><strong>Checkpoint sperimentale.</strong> Le immagini sono anteprime display. I valori sono calcolati sui dati HDR lineari. Seleziona un’immagine per aprirla alla risoluzione di acquisizione.</p>
<a href="pi_gallery.html">Apri il confronto numerico a 1.024 SPP</a> · <a href="pi_metrics.json">Bias RGB e percentili</a> · <a href="pi_extended.json">Verifica a 4.096 SPP</a>"""
for mode,old,a in [("raster","final_raster","m48a_raster_1080p_rep1"),("rtx","final_rt","m48a_rtx_hybrid_1080p")]:
    html+=f"<h2>Living Room · {mode.upper()} · 1080p</h2><section>"
    current,_=capture(root/f"pi_{mode}_0","living")
    for title,d in [("M47",root.parent/"rde-m47-evidence"/old),("M48-A",root/"m48a_verify"/a),("M48 · 9dee405",root/f"pi_{mode}_0")]:
        row,path=capture(d,"living")
        for field in ("camera_eye","camera_target","resolution","triangle_count","light_count"):
            assert current[field]==row[field],field
        html+=figure(title,path)
    html+="</section><p>Posizione, bersaglio, risoluzione e conteggi di luci e triangoli coincidono. Le acquisizioni storiche non certificano la stessa esposizione, il FOV e la configurazione dei raggi. Solo consultazione visiva.</p>"
    if mode=="rtx":
        html+="<section>"+figure("ReSTIR DI · 7 luci aggiuntive caricate",capture(root/"pi_living_di_0","living")[1])+"</section>"
html+="<h2>Archivio M48-C · notte urbana</h2><section>"+figure("1280 × 720 · acquisizione storica, senza coppia equivalente",capture(root/"m48c_verify/vvl_urban_night_restir","urban")[1])+"</section>"
stats=json.loads((root/"pi_metrics.json").read_text())
for scene,data in stats.items():
    old=root/"def_base/reference"/scene
    new=root/"pi_after/reference"/scene
    pt=root/"pi_extended/reference"/scene
    if not pt.exists():
        pt=new
    html+=f'<h2>{scene.replace("_"," ")}</h2><p>Bias totale rispetto al PT a 1.024 SPP · {data["final_base"]["bias"]:+.2f}% → {data["final_after"]["bias"]:+.2f}%</p><section>'
    for label,path in [("RTX di partenza",old/"rt_final.png"),("RTX aggiornato",new/"rt_final.png"),
        ("PT a 1.024 SPP" if pt==new else "PT a 4.096 SPP",pt/"pt_final.png"),
        ("Errore a 1.024 SPP · blu deficit, rosso eccesso",new/"heat_final_rel.png")]:
        html+=figure(label,path)
    html+="</section>"
html+="</main></html>"
(root/"M48.html").write_text(html,encoding="utf-8")
