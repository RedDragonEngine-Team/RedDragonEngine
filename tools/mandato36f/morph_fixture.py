"""Generate a glTF 2.0 two-target/two-key fixture; no third-party assets."""

import argparse
import json
import struct
import uuid
from pathlib import Path


def generate(output: Path):
    output.mkdir(parents=True, exist_ok=True)
    data = bytearray()
    views = []
    accessors = []

    def accessor(values, shape="SCALAR", components=1, kind=5126, bounds=False):
        offset = len(data)
        data.extend(struct.pack(f"<{len(values)}{'f' if kind == 5126 else 'H'}", *values))
        while len(data) % 4:
            data.append(0)
        views.append({
            "buffer": 0, "byteOffset": offset,
            "byteLength": len(values) * (4 if kind == 5126 else 2),
        })
        result = {"bufferView": len(views) - 1, "componentType": kind,
                  "count": len(values) // components, "type": shape}
        if bounds:
            result["min"] = [min(values[i::components]) for i in range(components)]
            result["max"] = [max(values[i::components]) for i in range(components)]
        accessors.append(result)
        return len(accessors) - 1

    normals = accessor([0, 0, 1] * 3, "VEC3", 3)
    tangents = accessor([1, 0, 0, 1] * 3, "VEC4", 4)
    uv = accessor([0, 0, 1, 0, .5, 1], "VEC2", 2)
    joints = accessor([0, 0, 0, 0] * 3, "VEC4", 4, 5123)
    skin_weights = accessor([.65, 0, 0, 0] * 3, "VEC4", 4)
    secondary_weights = accessor([.35, 0, 0, 0] * 3, "VEC4", 4)
    indices = accessor([0, 1, 2], kind=5123)
    shape_a = accessor([0, 0, 0, 0, 0, 0, .18, .25, .1], "VEC3", 3)
    shape_b = accessor([-.3, 0, -.15, 0, 0, 0, 0, 0, 0], "VEC3", 3)
    tangent_delta = accessor([0, .1, 0] * 3, "VEC3", 3)
    times = accessor([0, 2], bounds=True)
    translation = accessor([0, 0, 0, 0, .08, 0], "VEC3", 3)
    meshes = []
    nodes = [{"name": "Root"}]
    channels = [{"sampler": 0, "target": {"node": 0, "path": "translation"}}]
    samplers = [{"input": times, "output": translation, "interpolation": "LINEAR"}]
    for i, interpolation in enumerate(("STEP", "LINEAR", "CUBICSPLINE")):
        x = (i - 1) * 1.4
        pos = accessor([x - .5, 0, 0, x + .5, 0, 0, x, 1, 0], "VEC3", 3, bounds=True)
        meshes.append({"name": interpolation, "weights": [0, 1],
                       "extras": {"targetNames": ["Lift", "Spread"]}, "primitives": [{
            "attributes": {"POSITION": pos, "NORMAL": normals, "TANGENT": tangents, "TEXCOORD_0": uv,
                           "JOINTS_0": joints, "WEIGHTS_0": skin_weights,
                           "JOINTS_1": joints, "WEIGHTS_1": secondary_weights},
            "indices": indices,
            "targets": [{"POSITION": shape_a, "TANGENT": tangent_delta}, {"POSITION": shape_b}],
        }]})
        node = {"mesh": i, "skin": 0}
        if interpolation == "STEP":
            node["weights"] = [.8, .2]
        nodes.append(node)
        keys = [0, 1, 1, 0] if i != 2 else [0, 0, 0, 1, 2, -2, 0, 0, 1, 0, 0, 0]
        samplers.append({"input": times, "output": accessor(keys), "interpolation": interpolation})
        channels.append({"sampler": i + 1, "target": {"node": i + 1, "path": "weights"}})
    gltf = {
        "asset": {"version": "2.0", "generator": "RedDragonEngine Mandato 36-F fixture"},
        "scene": 0, "scenes": [{"nodes": list(range(len(nodes)))}],
        "nodes": nodes, "meshes": meshes, "skins": [{"joints": [0]}],
        "animations": [{"name": "BlendShapes", "samplers": samplers, "channels": channels}],
        "buffers": [{"byteLength": len(data), "uri": "morph.bin"}],
        "bufferViews": views, "accessors": accessors,
    }
    (output / "morph.bin").write_bytes(data)
    (output / "morph.gltf").write_text(json.dumps(gltf, indent=2), encoding="utf-8")
    return gltf, bytes(data)


def package_runtime(output, gltf, data):
    project = output / "runtime"
    target = project / "assets/characters/remy"
    target.mkdir(parents=True)
    gltf["buffers"][0].pop("uri")
    document = json.dumps(gltf, separators=(",", ":")).encode()
    document += b" " * (-len(document) % 4)
    (target / "Remy.glb").write_bytes(
        struct.pack("<4sIII4s", b"glTF", 2, 28 + len(document) + len(data), len(document), b"JSON")
        + document + struct.pack("<I4s", len(data), b"BIN\0") + data
    )
    entities = {}

    def entity(name, mesh=None, parent=None):
        key = str(uuid.uuid5(uuid.NAMESPACE_URL, f"red-dragon/36f/morph/{name}"))
        entities[key] = {
            "id": key, "name": name, "active": True, "persistent": True, "parent": parent,
            "transform": {"position": [0, 0, 0], "rotation": [0, 0, 0, 1], "scale": [1, 1, 1]},
            "mesh": mesh, "material": None, "tags": [], "components": {},
        }
        return key

    root = entity("Remy_Player")
    for mesh in gltf["meshes"]:
        entity(mesh["name"], f"Remy_{mesh['name']}_p0", root)
    (project / "main.scene.json").write_text(
        json.dumps({"level_name": "36-F Morph Tracks", "entities": entities}), encoding="utf-8",
    )
    (project / "capture-view.json").write_text(
        json.dumps({"position": [0, 1.8, 5], "target": [0, 0.7, 0], "fov": 50}), encoding="utf-8",
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--runtime-project", action="store_true")
    args = parser.parse_args()
    gltf, data = generate(args.output)
    if args.runtime_project:
        package_runtime(args.output, gltf, data)
