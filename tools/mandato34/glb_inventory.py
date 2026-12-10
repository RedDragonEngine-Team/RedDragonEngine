"""Read-only GLB / EXR inventory for Mandato 34 (WS22/WS23).

Opens every file under the given root in binary *read* mode only, parses the
GLB JSON chunk (no external deps), and reports meshes, primitives, triangle
counts (from index accessor counts), materials, glTF extensions, embedded
image formats + dimensions (PNG/JPEG header sniffing), skins, animations and
morph targets. EXR headers are parsed for resolution / channels / compression.
Outputs JSON with BLAKE2b content hashes (first 64 MiB + size to stay cheap).
"""
import hashlib
import json
import os
import struct
import sys


def png_size(b):
    if b[:8] == b"\x89PNG\r\n\x1a\n":
        w, h = struct.unpack(">II", b[16:24])
        return "png", w, h
    return None


def jpeg_size(b):
    if b[:2] != b"\xff\xd8":
        return None
    i = 2
    while i < len(b) - 9:
        if b[i] != 0xFF:
            i += 1
            continue
        marker = b[i + 1]
        if marker in (0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF):
            h, w = struct.unpack(">HH", b[i + 5:i + 9])
            return "jpeg", w, h
        seg = struct.unpack(">H", b[i + 2:i + 4])[0]
        i += 2 + seg
    return "jpeg", 0, 0


def file_hash(path, size):
    h = hashlib.blake2b(digest_size=16)
    with open(path, "rb") as f:
        h.update(f.read(64 * 1024 * 1024))
    h.update(str(size).encode())
    return h.hexdigest()


def inspect_glb(path):
    with open(path, "rb") as f:
        data = f.read()
    magic, ver, length = struct.unpack("<4sII", data[:12])
    assert magic == b"glTF", "not a GLB"
    clen, ctype = struct.unpack("<II", data[12:20])
    js = json.loads(data[20:20 + clen])
    bin_off = 20 + clen
    bin_chunk = b""
    if bin_off < len(data):
        blen, btype = struct.unpack("<II", data[bin_off:bin_off + 8])
        bin_chunk = data[bin_off + 8:bin_off + 8 + blen]
    acc = js.get("accessors", [])
    bvs = js.get("bufferViews", [])
    tris = 0
    prims = 0
    morph_prims = 0
    uv_sets = set()
    for m in js.get("meshes", []):
        for p in m.get("primitives", []):
            prims += 1
            mode = p.get("mode", 4)
            if "targets" in p:
                morph_prims += 1
            for k in p.get("attributes", {}):
                if k.startswith("TEXCOORD_"):
                    uv_sets.add(k)
            if "indices" in p:
                n = acc[p["indices"]]["count"]
            else:
                n = acc[p["attributes"]["POSITION"]]["count"]
            if mode == 4:
                tris += n // 3
            elif mode in (5, 6):
                tris += max(0, n - 2)
    images = []
    for img in js.get("images", []):
        info = {"mime": img.get("mimeType"), "uri": img.get("uri")}
        if "bufferView" in img and bin_chunk:
            bv = bvs[img["bufferView"]]
            o = bv.get("byteOffset", 0)
            blob = bin_chunk[o:o + bv["byteLength"]]
            info["bytes"] = bv["byteLength"]
            s = png_size(blob) or jpeg_size(blob)
            if s:
                info["fmt"], info["w"], info["h"] = s
            elif blob[:4] == b"RIFF":
                info["fmt"] = "webp"
            elif blob[:12] == b"\xabKTX 20\xbb\r\n\x1a\n":
                info["fmt"] = "ktx2"
        images.append(info)
    mat_feats = {}
    for mat in js.get("materials", []):
        for e in mat.get("extensions", {}):
            mat_feats[e] = mat_feats.get(e, 0) + 1
        for key in ("normalTexture", "occlusionTexture", "emissiveTexture"):
            if key in mat:
                mat_feats[key] = mat_feats.get(key, 0) + 1
        if mat.get("alphaMode", "OPAQUE") != "OPAQUE":
            mat_feats["alpha_" + mat["alphaMode"]] = mat_feats.get("alpha_" + mat["alphaMode"], 0) + 1
        if mat.get("doubleSided"):
            mat_feats["doubleSided"] = mat_feats.get("doubleSided", 0) + 1
    return {
        "generator": js.get("asset", {}).get("generator"),
        "extensionsUsed": js.get("extensionsUsed", []),
        "extensionsRequired": js.get("extensionsRequired", []),
        "nodes": len(js.get("nodes", [])),
        "meshes": len(js.get("meshes", [])),
        "primitives": prims,
        "triangles": tris,
        "materials": len(js.get("materials", [])),
        "material_features": mat_feats,
        "textures": len(js.get("textures", [])),
        "images": images,
        "skins": len(js.get("skins", [])),
        "joints_total": sum(len(s.get("joints", [])) for s in js.get("skins", [])),
        "animations": [a.get("name") for a in js.get("animations", [])],
        "morph_target_primitives": morph_prims,
        "uv_sets": sorted(uv_sets),
        "cameras": len(js.get("cameras", [])),
        "lights_punctual": len(js.get("extensions", {}).get("KHR_lights_punctual", {}).get("lights", [])),
    }


def inspect_exr(path):
    with open(path, "rb") as f:
        head = f.read(64 * 1024)
    assert head[:4] == b"\x76\x2f\x31\x01", "not EXR"
    ver = struct.unpack("<I", head[4:8])[0]
    i = 8
    attrs = {}
    while head[i] != 0:
        n_end = head.index(b"\x00", i)
        name = head[i:n_end].decode()
        t_end = head.index(b"\x00", n_end + 1)
        typ = head[n_end + 1:t_end].decode()
        size = struct.unpack("<I", head[t_end + 1:t_end + 5])[0]
        val = head[t_end + 5:t_end + 5 + size]
        attrs[name] = (typ, val)
        i = t_end + 5 + size
    out = {"version_flags": hex(ver), "tiled": bool(ver & 0x200)}
    if "dataWindow" in attrs:
        x0, y0, x1, y1 = struct.unpack("<iiii", attrs["dataWindow"][1])
        out["width"], out["height"] = x1 - x0 + 1, y1 - y0 + 1
    if "compression" in attrs:
        names = ["NONE", "RLE", "ZIPS", "ZIP", "PIZ", "PXR24", "B44", "B44A", "DWAA", "DWAB"]
        out["compression"] = names[attrs["compression"][1][0]]
    if "channels" in attrs:
        raw = attrs["channels"][1]
        chans = []
        j = 0
        while j < len(raw) and raw[j] != 0:
            e = raw.index(b"\x00", j)
            nm = raw[j:e].decode()
            pt = struct.unpack("<i", raw[e + 1:e + 5])[0]
            chans.append(nm + ":" + ["UINT", "HALF", "FLOAT"][pt])
            j = e + 1 + 16
        out["channels"] = chans
    return out


def main():
    root = sys.argv[1]
    out = sys.argv[2]
    rows = []
    for d, _, files in os.walk(root):
        for fn in sorted(files):
            p = os.path.join(d, fn)
            size = os.path.getsize(p)
            ext = os.path.splitext(fn)[1].lower()
            row = {
                "path": os.path.relpath(p, root),
                "ext": ext,
                "bytes": size,
                "hash_blake2b128_first64MiB_plus_size": file_hash(p, size),
                "license": "USER_LOCAL / LICENSE_UNKNOWN",
            }
            try:
                if ext == ".glb":
                    row["glb"] = inspect_glb(p)
                elif ext == ".exr":
                    row["exr"] = inspect_exr(p)
            except Exception as e:  # noqa: BLE001 - report, never modify
                row["error"] = str(e)
            rows.append(row)
    with open(out, "w", encoding="utf-8") as f:
        json.dump({"root": root, "read_only": True, "files": rows}, f, indent=2)
    for r in rows:
        g = r.get("glb") or r.get("exr") or {}
        print(r["path"], r["bytes"] // (1024 * 1024), "MiB", json.dumps(g)[:600])


if __name__ == "__main__":
    main()
