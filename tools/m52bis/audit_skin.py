"""Read-only validation of packaged humanoid GLBs. Requires NumPy."""
import argparse
import json
import struct
from pathlib import Path

import numpy as np


def audit(path):
    with path.open("rb") as f:
        magic, version, _, size, kind = struct.unpack("<4sIII4s", f.read(20))
        if (magic, version, kind) != (b"glTF", 2, b"JSON"):
            raise ValueError(path)
        doc = json.loads(f.read(size))
        size, kind = struct.unpack("<I4s", f.read(8))
        if kind != b"BIN\0":
            raise ValueError(path)
        data = f.read(size)

    def read(index):
        a = doc["accessors"][index]
        view = doc["bufferViews"][a["bufferView"]]
        if "sparse" in a or view["buffer"] != 0:
            raise ValueError("Expected dense embedded accessors")
        dtype = np.dtype({5121: "u1", 5123: "<u2", 5126: "<f4"}[a["componentType"]])
        width = {"VEC4": 4, "MAT4": 16}[a["type"]]
        offset = view.get("byteOffset", 0) + a.get("byteOffset", 0)
        arr = np.ndarray((a["count"], width), dtype, data, offset,
                         (view.get("byteStride", width * dtype.itemsize), dtype.itemsize))
        return arr / np.iinfo(dtype).max if a.get("normalized") else arr

    nodes = doc["nodes"]
    parents = {}
    for i, n in enumerate(nodes):
        for j in n.get("children", []):
            if j in parents:
                raise ValueError("Multiple parents")
            parents[j] = i

    def world(index, chain=()):
        if index in chain:
            raise ValueError("Joint cycle")
        n = nodes[index]
        if "matrix" in n:
            m = np.array(n["matrix"]).reshape(4, 4).T
        else:
            x, y, z, w = n.get("rotation", [0, 0, 0, 1])
            skew = np.array([[0, -z, y], [z, 0, -x], [-y, x, 0]])
            m = np.eye(4)
            m[:3, :3] = (np.eye(3) + 2*(w*skew + skew@skew)) * n.get("scale", [1]*3)
            m[:3, 3] = n.get("translation", [0]*3)
        return world(parents[index], chain+(index,)) @ m if index in parents else m

    results = []
    for i, n in enumerate(nodes):
        if "skin" not in n:
            continue
        skin = doc["skins"][n["skin"]]
        ids = skin["joints"]
        bind = np.array([world(j) for j in ids])
        ibm = read(skin["inverseBindMatrices"]).reshape(-1, 4, 4).transpose(0, 2, 1)
        # glTF skinning uses global joint * inverse bind. The transform
        # of the node carrying the mesh cancels at draw time.
        palette = bind @ ibm
        joints = [{"name": nodes[j]["name"], "parent": nodes[parents[j]].get("name") if j in parents else None,
                   "xyz": b[:3, 3].tolist(), "scale": np.linalg.norm(b[:3, :3], axis=0).tolist(),
                   "bind_error": float(np.max(abs(p - np.eye(4))))}
                  for j, b, p in zip(ids, bind, palette)]
        for prim in doc["meshes"][n["mesh"]]["primitives"]:
            attrs = prim["attributes"]
            sets = sorted(k[7:] for k in attrs if k.startswith("JOINTS_"))
            idx, weights = [np.hstack([read(attrs[prefix+s]) for s in sets])
                            for prefix in ("JOINTS_", "WEIGHTS_")]
            bad = ~np.isfinite(weights) | (weights < 0)
            results.append(dict(joints=joints, vertices=len(idx), invalid_indices=int((idx >= len(ids)).sum()),
                                mesh_node_scale=np.linalg.norm(world(i)[:3, :3], axis=0).tolist(),
                                invalid_weights=int(bad.sum()), zero=int((weights.sum(1) == 0).sum()),
                                unnormalized=int((abs(weights.sum(1)-1) > 1e-4).sum()),
                                over_four=int(((weights > 0).sum(1) > 4).sum()),
                                max_bind_error=float(np.max(abs(palette-np.eye(4))))))
    if not results:
        raise ValueError(f"No skin in {path}")
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("models", nargs="+", type=Path)
    parser.add_argument("--out", required=True, type=Path)
    args = parser.parse_args()
    report = {p.name: audit(p) for p in args.models}
    args.out.write_text(json.dumps(report, indent=2, allow_nan=False))
    for name, meshes in report.items():
        for mesh in meshes:
            print(name, len(mesh["joints"]), {k:v for k,v in mesh.items() if k != "joints"})
