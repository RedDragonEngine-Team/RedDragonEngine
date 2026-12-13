"""Build the offline M51 catalogue from local inventories. Originals stay in place."""
import csv
import json
import sys
from pathlib import Path
from PIL import Image


def read_rows(path):
    with path.open(encoding="utf-8-sig", newline="") as stream:
        return list(csv.DictReader(stream))


def catalogue(archive, evidence, package):
    if evidence.resolve().is_relative_to(archive.resolve()):
        raise ValueError("Output must be outside archive")
    rows = read_rows(evidence / "inventory.csv")
    models = {r["path"]: r for r in read_rows(evidence / "models-complete.csv")}
    items = []
    for row in rows:
        path = Path(row["path"])
        model = models.get(row["path"])
        if path.name.startswith("._"):
            category = "Metadati"
        elif model:
            category = "Animazioni" if int(model["animations"] or 0) else "Modelli"
        elif row["seconds"]:
            category = "Audio"
        elif row["width"]:
            category = "Immagini"
        elif row["format"] in ("zip", "rar", "7z"):
            category = "Archivi"
        else:
            category = "Altro"
        desc = ""
        if model:
            desc = f'{model["animations"]} anim. / {model["materials"]} mat.'
        elif row["width"]:
            desc = f'{row["width"]} × {row["height"]}'
        elif row["seconds"]:
            desc = f'{row["seconds"]} s / {row["hz"]} Hz'
        original = (archive / path).resolve()
        if not original.is_relative_to(archive.resolve()):
            continue
        items.append([category, str(path), original.as_uri(), desc, row["format"], int(row["bytes"] or 0)])
    html = """<!doctype html><html lang="it"><meta charset="utf-8"><title>Archivio M51</title>
<style>body{background:#12121b;color:#eee;font:16px system-ui;margin:3vw}a{color:#8bf}
input,select,button{padding:10px;font:inherit}article{display:grid;grid-template-columns:160px 1fr;gap:15px;
padding:12px;border-top:1px solid #444}img,audio{max-width:160px;max-height:90px}a{overflow-wrap:anywhere}
header{position:sticky;top:0;background:#12121b;padding:12px 0}</style>
<h1>Archivio locale · M51</h1><p>Le anteprime leggono i file originali su D. Le categorie sono tecniche. Le licenze restano da verificare.</p>
<header><input id="q" placeholder="Cerca nel percorso"><select id="category"><option value="">Tutti</option></select>
<button id="prev">Indietro</button> <button id="next">Avanti</button> <span id="count"></span></header>
<main id="results"></main><script>
const rows=DATA;
const q=document.querySelector('#q'), category=document.querySelector('#category');
for(const c of new Set(rows.map(r=>r[0])))category.add(new Option(c,c));
let page=0;
function render(){
 const list=rows.filter(r=>(!category.value||r[0]===category.value)&&r[1].toLowerCase().includes(q.value.toLowerCase()));
 const start=page*30;
 document.querySelector('#count').textContent=list.length? (start+1)+'–'+Math.min(start+30,list.length)+' di '+list.length:'Nessun risultato';
 document.querySelector('#prev').disabled=!page;
 document.querySelector('#next').disabled=start+30>=list.length;
 const main=document.querySelector('#results');main.replaceChildren();
 for(const [kind,path,url,info,ext,bytes] of list.slice(start,start+30)){
 const el=document.createElement('article'), preview=document.createElement('div'), label=document.createElement('div');
 const link=document.createElement('a'); link.href=url;link.textContent=path;
 label.append(link,document.createElement('br'),kind+' · '+ext+' · '+(bytes/1048576).toFixed(2)+' MiB · '+info);
 if(kind==='Immagini'&&['jpg','jpeg','png','webp'].includes(ext)){const im=new Image();im.loading='lazy';im.src=url;im.alt=info;preview.append(im)}
 if(kind==='Audio'){const audio=document.createElement('audio');audio.controls=true;audio.preload='none';audio.src=url;preview.append(audio)}
 el.append(preview,label);main.append(el)
 }}
q.oninput=category.onchange=()=>{page=0;render()};
document.querySelector('#prev').onclick=()=>{page--;render();scrollTo(0,0)};
document.querySelector('#next').onclick=()=>{page++;render();scrollTo(0,0)};
render()</script></html>"""
    (evidence / "catalogo.html").write_text(
        html.replace("DATA", json.dumps(items, ensure_ascii=False).replace("<", "\\u003c")), encoding="utf-8"
    )
    scene = json.loads((package / "game.scene.json").read_bytes())
    materials = json.loads((package / "game.materials.json").read_bytes())
    with (evidence / "materials.csv").open("w", encoding="utf-8-sig", newline="") as stream:
        writer = csv.writer(stream)
        writer.writerow("material active_meshes entities model albedo resolution normal roughness metallic".split())
        for mat in materials:
            users = [e["name"] for e in scene["entities"].values()
                     if e.get("mesh") and e.get("active") and e.get("material") == mat["name"]]
            albedo = mat.get("albedo_texture")
            size = ""
            if albedo:
                texture = (package / albedo).resolve()
                if texture.is_relative_to(package.resolve()) and texture.is_file():
                    with Image.open(texture) as im:
                        size = f"{im.width}x{im.height}"
                else:
                    size = "missing"
            writer.writerow([mat["name"], len(users), " | ".join(users), mat["shading_model"],
                             albedo, size, mat.get("normal_texture"), mat["roughness"], mat["metallic"]])


if __name__ == "__main__":
    catalogue(*map(Path, sys.argv[1:]))
