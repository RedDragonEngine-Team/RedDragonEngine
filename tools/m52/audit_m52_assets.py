#!/usr/bin/env python3
r"""
MANDATO 52 (WS01) — Complete 6-Character GLB Asset & Texture & Skeleton Audit
Inspects all 6 Meshy GLBs in C:\Users\Marco\Downloads and verifies bit-exact copies in project.
Outputs D:\rde-m52-evidence\audit\ws01_six_characters_audit.json
"""
import hashlib, io, json, struct
from pathlib import Path
from PIL import Image
import numpy as np

DL = Path(r"C:\Users\Marco\Downloads")
PROJ_CHARS = Path(r"C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi\Content\Characters")
OUT_JSON = Path(r"D:\rde-m52-evidence\audit\ws01_six_characters_audit.json")

TARGETS = [
    ("Lorenzo", "protagonista.glb", PROJ_CHARS / "Lorenzo" / "Lorenzo_Meshy75.glb"),
    ("PersonaComune", "persona.glb", PROJ_CHARS / "Civilians" / "Persona_Civilian.glb"),
    ("MetallaroAmico", "metalhead-friend.glb", PROJ_CHARS / "Metalheads" / "Metalhead_Friend.glb"),
    ("Truzzo", "truzzo.glb", PROJ_CHARS / "Truzzi" / "Truzzo_01.glb"),
    ("Truzzo2", "truzzo2.glb", PROJ_CHARS / "Truzzi" / "Truzzo_02.glb"),
    ("NicoloBoss", "truzzoboss.glb", PROJ_CHARS / "Nicolo" / "Nicolo_Boss.glb"),
]

def audit_glb(name, src_path, proj_path):
    raw = src_path.read_bytes()
    sha = hashlib.sha256(raw).hexdigest()
    proj_sha = hashlib.sha256(proj_path.read_bytes()).hexdigest() if proj_path.exists() else None
    jlen = struct.unpack_from("<I", raw, 12)[0]
    g = json.loads(raw[20:20+jlen].decode("utf-8"))
    bin_off = 20 + jlen + 8
    blob = raw[bin_off:]
    bvs = g.get("bufferViews", [])
    accs = g.get("accessors", [])
    nodes = g.get("nodes", [])
    skins = g.get("skins", [])
    meshes = g.get("meshes", [])
    mats = g.get("materials", [])
    imgs = g.get("images", [])
    anims = g.get("animations", [])

    verts, tris = 0, 0
    has_normals, has_tangents, has_uv, has_weights, has_morphs = False, False, False, False, False
    mins, maxs = [], []
    for m in meshes:
        for pr in m.get("primitives", []):
            attrs = pr.get("attributes", {})
            pa = accs[attrs["POSITION"]]
            verts += pa["count"]
            if "min" in pa and "max" in pa:
                mins.append(pa["min"])
                maxs.append(pa["max"])
            if "indices" in pr:
                tris += accs[pr["indices"]]["count"] // 3
            has_normals = has_normals or ("NORMAL" in attrs)
            has_tangents = has_tangents or ("TANGENT" in attrs)
            has_uv = has_uv or ("TEXCOORD_0" in attrs)
            has_weights = has_weights or ("WEIGHTS_0" in attrs and "JOINTS_0" in attrs)
            if pr.get("targets"):
                has_morphs = True

    mn = np.min(mins, axis=0).tolist() if mins else [0, 0, 0]
    mx = np.max(maxs, axis=0).tolist() if maxs else [0, 0, 0]
    bbox_sz = [round(mx[i] - mn[i], 4) for i in range(3)]

    tex_info = []
    for idx, im_def in enumerate(imgs):
        if "bufferView" in im_def:
            bv = bvs[im_def["bufferView"]]
            off = bv.get("byteOffset", 0)
            ln = bv["byteLength"]
            pil_im = Image.open(io.BytesIO(blob[off:off+ln]))
            tex_info.append({
                "index": idx,
                "mime": im_def.get("mimeType", ""),
                "width": pil_im.width,
                "height": pil_im.height,
                "mode": pil_im.mode,
                "bytes": ln,
            })

    joints = [nodes[j].get("name", "") for j in skins[0]["joints"]] if skins else []
    has_mixamo = any("mixamorig:" in jn for jn in joints)
    finger_joints = [jn for jn in joints if any(k in jn.lower() for k in ("thumb", "index", "middle", "ring", "pinky"))]
    arm_scales = [{"node": n.get("name", ""), "scale": n["scale"]} for n in nodes if "scale" in n and any(abs(s - 1.0) > 1e-3 for s in n["scale"])]

    return {
        "role_key": name,
        "source_path": str(src_path),
        "project_copy_path": str(proj_path),
        "sha256": sha,
        "bit_exact_copy": sha == proj_sha,
        "size_bytes": len(raw),
        "vertices": verts,
        "triangles": tris,
        "meshes_count": len(meshes),
        "materials_count": len(mats),
        "has_normals": has_normals,
        "has_tangents": has_tangents,
        "has_uv0": has_uv,
        "has_skin_weights": has_weights,
        "has_morph_targets": has_morphs,
        "bbox_min": [round(x, 4) for x in mn],
        "bbox_max": [round(x, 4) for x in mx],
        "bbox_size": bbox_sz,
        "joints_count": len(joints),
        "joint_names": joints,
        "has_mixamo_prefix": has_mixamo,
        "finger_joints_count": len(finger_joints),
        "non_unit_scales": arm_scales,
        "textures": tex_info,
        "embedded_animations": [a.get("name", "") for a in anims],
    }

report = [audit_glb(name, DL / sfn, pp) for name, sfn, pp in TARGETS]
OUT_JSON.parent.mkdir(parents=True, exist_ok=True)
OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
print(f"Audited {len(report)} GLB characters -> {OUT_JSON}")
for r in report:
    t_res = ", ".join(f"{t['width']}x{t['height']}" for t in r["textures"])
    print(f"  {r['role_key']:15s} | tris={r['triangles']:6d} | joints={r['joints_count']:2d} | H={r['bbox_size'][1]:.2f}m | tex=[{t_res}] | anims={r['embedded_animations']} | bit_exact={r['bit_exact_copy']}")
