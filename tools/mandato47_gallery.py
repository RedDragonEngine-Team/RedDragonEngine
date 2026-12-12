"""Generate a local, dependency-free evidence gallery without copying any PNG."""
import html
import json
from pathlib import Path
import sys

root = Path(sys.argv[1])
labels = {
    "final_raster":"Release M47 · Raster", "final_rt":"Release M47 · RTX adattivo",
    "final_full":"Release M47 · RTX dispersione completa", "final_4k":"Release M47 · 4K",
    "baseline":"M46 · Raster", "rt46":"M46 · RTX", "stress46":"M46 · 1.024 luci",
    "city1024":"Strada · 1.024 luci", "city8192":"Strada · 8.192 luci",
    "rtx_before":"RTX · Prima del ciclo RGB", "rtx_compact":"RTX · Dopo il ciclo RGB",
    "vsm":"Pagine solari", "fixed":"Atlante tradizionale", "atlas":"Timing ombre",
    "ao":"AO e contatto", "abbe56":"Abbe 56", "legacy":"Ottica legacy",
    "hybrid":"GI Ultra e riflessi", "hybrid_control":"Controllo High", "progressive":"Cache progressiva",
    "temporal_a":"Temporale A · controllo", "temporal_b":"Temporale B · 4 tap",
    "temporal_c":"Temporale C · adattivo", "xess":"Intel XeSS",
}
rows=[]
links=[]
for folder in sorted(root.iterdir(),key=lambda p:(list(labels).index(p.name) if p.name in labels else 999,p.name)):
    file=folder/"results.json"
    if not file.exists():
        continue
    name=folder.name
    data=json.loads(file.read_text())
    for item in data["scenes"]:
        img=folder/"screenshots"/Path(item["screenshot_png"]).name
        if not img.exists():
            continue
        validation=item["validation"]
        state="VVL assente" if validation is None else "VVL "+str(validation)
        if name.startswith("lights") or name=="ddgi_vvl":
            state="Tentativo escluso · "+state
        title=labels.get(name,name)
        rows.append(dict(name=name,label=title,scene=item["scene"],file=img.relative_to(root).as_posix()))
        seq=f'<a href="{name}/frame_sequences/">600 frame RGBA</a>' if name.startswith("temporal_") else ""
        links.append(f"""<article data-scene="{html.escape(item['scene'])}" data-name="{name}">
<a href="{rows[-1]['file']}"><img loading="lazy" src="{rows[-1]['file']}" alt="{html.escape(item['scene'])}"></a>
<div><small>{html.escape(item['scene'])}</small><h3>{title}</h3>
GPU P50 {item['gpu_frame_p50_ms']:.3f} ms · {state}<p><a href="{name}/screenshots/">PNG</a> <a href="{name}/results.json">JSON</a> {seq}</p><small>{name}</small></div></article>""")
page="""<!doctype html><html lang="it"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>RedDragonEngine · M47</title>
<style>body{background:#10141a;color:#ecf0f3;font:16px/1.5 system-ui;max-width:1460px;margin:auto;padding:3vw}h1{font-size:clamp(28px,4vw,48px);letter-spacing:-.05em;margin:0}a{color:#86dcc7;margin-right:14px}small{color:#a7b3c2}main{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,360px),1fr));gap:18px}article{background:#1b222d;border-radius:12px;overflow:hidden}img{width:100%;display:block}article div{padding:18px}h3{margin:4px 0 10px}select,button{padding:10px;border:1px solid #49596c;background:#1b222d;color:white;border-radius:6px;max-width:100%;margin:5px 8px 8px 0}section{position:relative;max-width:1040px}#right{position:absolute;inset:0;height:100%}input{width:min(100%,1040px);accent-color:#86dcc7}nav{margin:18px 0}summary{cursor:pointer}article>a{margin:0}</style>
<small>RED DRAGON ENGINE / MANDATO 47</small><h1>Prove di illuminazione</h1>
<nav><a href="TUTTI_GLI_SCREEN/">Tutti i PNG</a><a href="screenshots_sha256.csv">Hash delle copie</a><a href="soak/soak.jsonl">Soak per frame</a><a href="hardware.csv">Hardware</a><a href="workspace_final.log">Test</a><a href="assets.csv">Inventario</a><a href="file:///D:/RedDragonEngine-M42/docs/MANDATO_47_REPORT.md">Report</a></nav>
<p>Seleziona una scena per confrontare due catture. Il cursore separa le immagini. I tempi delle prove debug e delle esecuzioni concorrenti non sono benchmark isolati.</p>
<select id="scene"></select><br><label>A <select id="a"></select></label><label>B <select id="b"></select></label>
<section><img id="left"><img id="right"></section><input aria-label="Divisore A B" type="range" id="split" min="0" max="100" value="50">
<h2>Archivio delle catture</h2><button id="all">Mostra tutte</button><small id="count"></small><main>"""+"".join(links)+"""</main>
<script>const rows=DATA, el=id=>document.getElementById(id);
const scenes=[...new Set(rows.map(x=>x.scene))].sort();
for(const s of scenes)el('scene').add(new Option(s,s));
function filter(all){let n=0;for(const x of document.querySelectorAll('article')){x.hidden=!all&&x.dataset.scene!==el('scene').value;if(!x.hidden)n++}el('count').textContent=n+' immagini'}
function draw(){el('left').src=el('a').value;el('right').src=el('b').value;el('right').style.clipPath='inset(0 0 0 '+el('split').value+'%)'}
function set(){const list=rows.filter(x=>x.scene===el('scene').value);for(const id of ['a','b']){let s=el(id);s.replaceChildren();for(const x of list)s.add(new Option(x.label,x.file));let preferred=id==='a'?['baseline','fixed','rt46']:['final_raster','vsm','final_rt'];let opt=list.find(x=>preferred.includes(x.name)&&!(id==='b'&&x.file===el('a').value));s.value=(opt||list[id==='a'?0:Math.min(1,list.length-1)]).file}filter(false);draw()}
el('scene').onchange=set;for(const k of ['a','b','split'])el(k).oninput=draw;el('all').onclick=()=>filter(true);set();filter(true)</script></html>"""
(root/"INDICE_M47.html").write_text(page.replace("rows=DATA","rows="+json.dumps(rows).replace("<","\\u003c")),encoding="utf8")
print(len(rows),"captures")
