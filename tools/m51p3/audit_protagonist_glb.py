#!/usr/bin/env python3
r"""
WS00 & WS01 — Complete Non-Destructive glTF 2.0 Technical Audit & Comparison
Compares `C:\Users\Marco\Downloads\protagonista.glb` (Meshy 7.5) against
`Salvo_Ironclad.glb` (previous Meshy protagonist) and extracts embedded textures
for inspection without ever modifying the original files.
r"""
import hashlib, io, json, os, struct
import numpy as np
from PIL import Image, ImageDraw

EV_DIR = r"D:\rde-m51p3-evidence"
NEW_GLB = r"C:\Users\Marco\Downloads\protagonista.glb"
OLD_GLB = r"C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi\Content\Characters\Salvo\Salvo_Ironclad.glb"
OLD_DL = r"C:\Users\Marco\Downloads\Meshy_AI_ironclad_rebel_rigged_20261212_animate (1).glb"

COMP_FMT = {5120: ("b", 1), 5121: ("B", 1), 5122: ("h", 2), 5123: ("H", 2), 5125: ("I", 4), 5126: ("f", 4)}
TYPE_CNT = {"SCALAR": 1, "VEC2": 2, "VEC3": 3, "VEC4": 4, "MAT2": 4, "MAT3": 9, "MAT4": 16}

def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()

def read_glb(path):
    data = open(path, "rb").read()
    magic, version, length = struct.unpack_from("<III", data, 0)
    assert magic == 0x46546C67, f"Not a GLB: {path}"
    jlen, jtype = struct.unpack_from("<II", data, 12)
    g = json.loads(data[20:20 + jlen].decode("utf-8"))
    off = 20 + jlen
    bin_blob = b""
    if off + 8 <= len(data):
        blen, btype = struct.unpack_from("<II", data, off)
        bin_blob = data[off + 8:off + 8 + blen]
    return g, bin_blob, len(data)

def read_accessor(g, blob, acc_idx):
    acc = g["accessors"][acc_idx]
    bv = g["bufferViews"][acc["bufferView"]]
    comp_fmt, comp_sz = COMP_FMT[acc["componentType"]]
    n_comp = TYPE_CNT[acc["type"]]
    count = acc["count"]
    base_off = bv.get("byteOffset", 0) + acc.get("byteOffset", 0)
    stride = bv.get("byteStride", comp_sz * n_comp)
    elem_sz = comp_sz * n_comp
    if stride == elem_sz:
        dtype_map = {5120: np.int8, 5121: np.uint8, 5122: np.int16, 5123: np.uint16, 5125: np.uint32, 5126: np.float32}
        arr = np.frombuffer(blob, dtype=dtype_map[acc["componentType"]], count=count * n_comp, offset=base_off)
        return arr.reshape((count, n_comp)) if n_comp > 1 else arr
    out = np.empty((count, n_comp), dtype=np.float32 if comp_fmt == "f" else np.int64)
    fmt = "<" + comp_fmt * n_comp
    for i in range(count):
        out[i] = struct.unpack_from(fmt, blob, base_off + i * stride)
    return out if n_comp > 1 else out[:, 0]

def analyze_glb(path, label, extract_tex_dir=None):
    g, blob, fsize = read_glb(path)
    sha = sha256_file(path)
    meshes = g.get("meshes", [])
    nodes = g.get("nodes", [])
    materials = g.get("materials", [])
    textures = g.get("textures", [])
    images = g.get("images", [])
    skins = g.get("skins", [])
    anims = g.get("animations", [])

    total_verts = 0
    total_tris = 0
    total_morphs = 0
    has_normals = True
    has_tangents = True
    has_uv0 = True
    has_uv1 = False
    tangent_w_hist = {}
    uv_min = [1e9, 1e9]
    uv_max = [-1e9, -1e9]
    pos_all = []
    prim_summaries = []
    degen_tris = 0
    edge_counts = {}
    weight_sums_min = 1e9
    weight_sums_max = -1e9
    bone_vert_counts = {}
    active_inf_hist = {0: 0, 1: 0, 2: 0, 3: 0, 4: 0}

    # Build node global transform for root scale inspection
    parent_map = {}
    for ni, n in enumerate(nodes):
        for c in n.get("children", []):
            parent_map[c] = ni

    def qmat(q):
        x, y, z, w = q
        return np.array([
            [1 - 2*(y*y + z*z), 2*(x*y - z*w), 2*(x*z + y*w), 0],
            [2*(x*y + z*w), 1 - 2*(x*x + z*z), 2*(y*z - x*w), 0],
            [2*(x*z - y*w), 2*(y*z + x*w), 1 - 2*(x*x + y*y), 0],
            [0, 0, 0, 1],
        ], dtype=np.float64)

    def nmat(n):
        if "matrix" in n:
            return np.array(n["matrix"], dtype=np.float64).reshape(4, 4).T
        t = n.get("translation", [0, 0, 0])
        r = n.get("rotation", [0, 0, 0, 1])
        s = n.get("scale", [1, 1, 1])
        T = np.eye(4); T[:3, 3] = t
        S = np.diag([s[0], s[1], s[2], 1.0])
        return T @ qmat(r) @ S

    def gmat(i):
        m = nmat(nodes[i])
        while i in parent_map:
            i = parent_map[i]
            m = nmat(nodes[i]) @ m
        return m

    for mi, m in enumerate(meshes):
        for pi, p in enumerate(m.get("primitives", [])):
            attrs = p["attributes"]
            pos = read_accessor(g, blob, attrs["POSITION"]).astype(np.float64)
            v_cnt = len(pos)
            total_verts += v_cnt
            pos_all.append(pos)
            if "indices" in p:
                idx = read_accessor(g, blob, p["indices"]).astype(np.int64)
            else:
                idx = np.arange(v_cnt, dtype=np.int64)
            t_cnt = len(idx) // 3
            total_tris += t_cnt
            tris = idx[:t_cnt * 3].reshape(-1, 3)

            # Degenerate check & manifold edges
            v0, v1, v2 = pos[tris[:, 0]], pos[tris[:, 1]], pos[tris[:, 2]]
            areas = 0.5 * np.linalg.norm(np.cross(v1 - v0, v2 - v0), axis=1)
            degen_tris += int(np.sum(areas < 1e-10))

            # Welded positions for manifold check
            qpos = np.round(pos * 1e4).astype(np.int64)
            _, inv_w = np.unique(qpos, axis=0, return_inverse=True)
            wtris = inv_w[tris]
            for a, b, c in wtris:
                for u, v in ((a, b), (b, c), (c, a)):
                    k = (int(min(u, v)), int(max(u, v)))
                    edge_counts[k] = edge_counts.get(k, 0) + 1

            has_n = "NORMAL" in attrs
            has_t = "TANGENT" in attrs
            has_u0 = "TEXCOORD_0" in attrs
            has_u1 = "TEXCOORD_1" in attrs
            has_normals = has_normals and has_n
            has_tangents = has_tangents and has_t
            has_uv0 = has_uv0 and has_u0
            has_uv1 = has_uv1 or has_u1
            if has_t:
                tng = read_accessor(g, blob, attrs["TANGENT"])
                for wv in np.unique(np.round(tng[:, 3], 2)):
                    key = str(float(wv))
                    tangent_w_hist[key] = tangent_w_hist.get(key, 0) + int(np.sum(np.round(tng[:, 3], 2) == wv))
            if has_u0:
                uv = read_accessor(g, blob, attrs["TEXCOORD_0"])
                uv_min = [min(uv_min[0], float(uv[:, 0].min())), min(uv_min[1], float(uv[:, 1].min()))]
                uv_max = [max(uv_max[0], float(uv[:, 0].max())), max(uv_max[1], float(uv[:, 1].max()))]
            if "JOINTS_0" in attrs and "WEIGHTS_0" in attrs:
                j0 = read_accessor(g, blob, attrs["JOINTS_0"])
                w0 = read_accessor(g, blob, attrs["WEIGHTS_0"]).astype(np.float64)
                ws = w0.sum(axis=1)
                weight_sums_min = min(weight_sums_min, float(ws.min()))
                weight_sums_max = max(weight_sums_max, float(ws.max()))
                act = np.sum(w0 > 1e-4, axis=1)
                for k in range(5):
                    active_inf_hist[k] += int(np.sum(act == k))
                for k in range(4):
                    mask = w0[:, k] > 0.05
                    for ji in np.unique(j0[mask, k]):
                        bone_vert_counts[int(ji)] = bone_vert_counts.get(int(ji), 0) + int(np.sum((j0[:, k] == ji) & mask))

            morphs = len(p.get("targets", []))
            total_morphs += morphs
            prim_summaries.append({
                "mesh": m.get("name", f"mesh_{mi}"),
                "prim_idx": pi,
                "vertices": v_cnt,
                "triangles": t_cnt,
                "material_index": p.get("material"),
                "attributes": sorted(attrs.keys()),
                "morph_targets": morphs,
            })

    pos_cat = np.vstack(pos_all) if pos_all else np.zeros((1, 3))
    bmin = pos_cat.min(axis=0).tolist()
    bmax = pos_cat.max(axis=0).tolist()
    # Welded count across whole model
    qall = np.round(pos_cat * 1e4).astype(np.int64)
    unique_welded = int(len(np.unique(qall, axis=0)))

    # Skeleton info
    skel_info = []
    for si, sk in enumerate(skins):
        j_nodes = sk.get("joints", [])
        j_names = [nodes[j].get("name", f"node_{j}") for j in j_nodes]
        finger_bones = [n for n in j_names if any(k in n.lower() for k in ("thumb", "index", "middle", "ring", "pinky", "finger"))]
        face_bones = [n for n in j_names if any(k in n.lower() for k in ("eye", "jaw", "mouth", "brow", "lid", "lip", "headfront", "cheek"))]
        root_joint = j_nodes[0] if j_nodes else None
        arm_node = parent_map.get(root_joint) if root_joint is not None else None
        arm_info = None
        if arm_node is not None:
            an = nodes[arm_node]
            arm_info = {
                "node_index": arm_node,
                "name": an.get("name"),
                "translation": an.get("translation", [0, 0, 0]),
                "rotation": an.get("rotation", [0, 0, 0, 1]),
                "scale": an.get("scale", [1, 1, 1]),
            }
        # Compute world positions of LeftArm/LeftHand/RightArm/RightHand to check T-Pose vs A-Pose
        joint_world_pos = {}
        for jidx in j_nodes:
            jn = nodes[jidx].get("name", "")
            if any(k in jn.lower() for k in ("hips", "spine2", "head", "leftarm", "lefthand", "rightarm", "righthand", "leftfoot", "rightfoot")):
                joint_world_pos[jn] = [round(float(x), 4) for x in gmat(jidx)[:3, 3]]
        skel_info.append({
            "skin_index": si,
            "name": sk.get("name"),
            "joint_count": len(j_nodes),
            "joints": j_names,
            "finger_bone_count": len(finger_bones),
            "face_bone_count": len(face_bones),
            "face_bones": face_bones,
            "armature_parent": arm_info,
            "key_joint_world_positions": joint_world_pos,
        })

    # Materials & Textures
    tex_info = []
    extracted_paths = []
    if extract_tex_dir:
        os.makedirs(extract_tex_dir, exist_ok=True)
    for ii, img in enumerate(images):
        mime = img.get("mimeType", "image/png")
        ext = ".jpg" if "jpeg" in mime else ".png"
        iname = img.get("name", f"image_{ii}")
        entry = {"image_index": ii, "name": iname, "mime": mime}
        if "bufferView" in img:
            bv = g["bufferViews"][img["bufferView"]]
            raw = blob[bv.get("byteOffset", 0):bv.get("byteOffset", 0) + bv["byteLength"]]
            im = Image.open(io.BytesIO(raw))
            arr = np.array(im)
            entry.update({
                "width": im.width,
                "height": im.height,
                "mode": im.mode,
                "bytes": len(raw),
                "mean_rgb": [round(float(x), 2) for x in arr.reshape(-1, arr.shape[-1])[:, :3].mean(axis=0)] if arr.ndim == 3 else [round(float(arr.mean()), 2)],
            })
            if extract_tex_dir:
                out_p = os.path.join(extract_tex_dir, f"{label}_img{ii:02d}_{iname}{ext}")
                with open(out_p, "wb") as f:
                    f.write(raw)
                entry["extracted_path"] = out_p
                extracted_paths.append((f"img{ii:02d} {iname} ({im.width}x{im.height} {im.mode})", out_p))
        tex_info.append(entry)

    # Contact sheet of extracted textures
    if extract_tex_dir and extracted_paths:
        cols = min(3, len(extracted_paths))
        rows = (len(extracted_paths) + cols - 1) // cols
        cell = 512
        sheet = Image.new("RGB", (cols * cell, rows * (cell + 36)), (18, 20, 28))
        draw = ImageDraw.Draw(sheet)
        for idx_i, (cap, p) in enumerate(extracted_paths):
            r, c = divmod(idx_i, cols)
            im = Image.open(p).convert("RGB").resize((cell, cell), Image.LANCZOS)
            sheet.paste(im, (c * cell, r * (cell + 36) + 36))
            draw.text((c * cell + 8, r * (cell + 36) + 10), cap, fill=(235, 240, 255))
        sheet.save(os.path.join(EV_DIR, "textures", f"{label}_textures_contact_sheet.png"))

    anim_info = []
    for ai, a in enumerate(anims):
        max_t = 0.0
        for s in a.get("samplers", []):
            inp = g["accessors"][s["input"]]
            if "max" in inp and inp["max"]:
                max_t = max(max_t, float(inp["max"][0]))
        anim_info.append({
            "index": ai,
            "name": a.get("name", f"Anim_{ai}"),
            "channels": len(a.get("channels", [])),
            "duration_s": round(max_t, 4),
        })

    edge_vals = list(edge_counts.values())
    return {
        "label": label,
        "path": path,
        "size_bytes": fsize,
        "sha256": sha,
        "generator": g.get("asset", {}).get("generator"),
        "extensions_used": g.get("extensionsUsed", []),
        "mesh_count": len(meshes),
        "primitive_count": len(prim_summaries),
        "primitives": prim_summaries,
        "total_vertices": total_verts,
        "unique_welded_vertices": unique_welded,
        "total_triangles": total_tris,
        "degenerate_triangles": degen_tris,
        "edges": {
            "manifold_2": sum(1 for v in edge_vals if v == 2),
            "boundary_1": sum(1 for v in edge_vals if v == 1),
            "non_manifold_gt2": sum(1 for v in edge_vals if v > 2),
        },
        "bbox_min_local": [round(x, 4) for x in bmin],
        "bbox_max_local": [round(x, 4) for x in bmax],
        "size_local_m": [round(bmax[i] - bmin[i], 4) for i in range(3)],
        "has_normals": has_normals,
        "has_tangents": has_tangents,
        "tangent_w_hist": tangent_w_hist,
        "has_uv0": has_uv0,
        "has_uv1": has_uv1,
        "uv0_range": [uv_min, uv_max],
        "morph_targets_total": total_morphs,
        "materials": materials,
        "textures_table": textures,
        "images": tex_info,
        "skeletons": skel_info,
        "skin_weight_sum_min_max": [round(weight_sums_min, 6), round(weight_sums_max, 6)] if weight_sums_min < 1e8 else None,
        "active_influences_hist": active_inf_hist,
        "animations": anim_info,
    }

def main():
    new_rep = analyze_glb(NEW_GLB, "protagonista_m75", os.path.join(EV_DIR, "textures", "protagonista_raw"))
    old_rep = analyze_glb(OLD_GLB, "salvo_ironclad_prev", os.path.join(EV_DIR, "textures", "salvo_prev_raw"))
    out = {
        "new_protagonist_meshy_75": new_rep,
        "previous_salvo_ironclad": old_rep,
        "previous_downloads_sha256": sha256_file(OLD_DL) if os.path.isfile(OLD_DL) else None,
    }
    out_path = os.path.join(EV_DIR, "audit", "ws00_ws01_asset_audit.json")
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(out, f, indent=2, ensure_ascii=False)
    print("=== AUDIT SUMMARY ===")
    for k in ("new_protagonist_meshy_75", "previous_salvo_ironclad"):
        r = out[k]
        sk = r["skeletons"][0] if r["skeletons"] else {}
        print(f"\n[{r['label']}] {r['size_bytes']/1e6:.2f} MB | SHA256={r['sha256'][:16]}...")
        print(f"  Generator: {r['generator']} | Exts: {r['extensions_used']}")
        print(f"  Meshes: {r['mesh_count']} | Prims: {r['primitive_count']} | Verts: {r['total_vertices']} (welded {r['unique_welded_vertices']}) | Tris: {r['total_triangles']} (degen {r['degenerate_triangles']})")
        print(f"  Edges: {r['edges']} | Size(local): {r['size_local_m']} | Morphs: {r['morph_targets_total']}")
        print(f"  Attrs: N={r['has_normals']} T={r['has_tangents']} (w={r['tangent_w_hist']}) UV0={r['has_uv0']} UV1={r['has_uv1']}")
        print(f"  Materials: {len(r['materials'])} | Images: {[(i['width'], i['height'], i['mode'], i['mime']) for i in r['images'] if 'width' in i]}")
        print(f"  Skeleton: joints={sk.get('joint_count', 0)} fingers={sk.get('finger_bone_count', 0)} face={sk.get('face_bone_count', 0)} armature={sk.get('armature_parent')}")
        print(f"  Key joint world pos: {sk.get('key_joint_world_positions')}")
        print(f"  Animations: {r['animations']}")

if __name__ == "__main__":
    main()
