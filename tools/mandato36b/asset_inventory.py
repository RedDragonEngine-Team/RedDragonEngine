"""Inventory named local asset roots without converting or extracting source files."""

import argparse
from collections import Counter, defaultdict
import hashlib
import json
import math
import os
from pathlib import Path
import struct
from tempfile import NamedTemporaryFile


MAX_GLTF_JSON_BYTES = 64 * 1024 * 1024


def finite_number(value):
    number = float(value)
    if not math.isfinite(number):
        raise ValueError("non-finite number in GLB JSON")
    return number


def read_glb(path, size):
    with path.open("rb") as stream:
        magic, version, declared_size, length, chunk_type = struct.unpack(
            "<4sIII4s", stream.read(20)
        )
        if (
            magic != b"glTF"
            or version != 2
            or size != declared_size
            or chunk_type != b"JSON"
            or not 0 < length <= min(size - 20, MAX_GLTF_JSON_BYTES)
            or length % 4 != 0
        ):
            raise ValueError("invalid or oversized GLB JSON chunk")
        document = json.loads(
            stream.read(length), parse_float=finite_number, parse_constant=finite_number
        )
    if not isinstance(document, dict):
        raise ValueError("GLB JSON root is not an object")
    return document


def inspect_glb(path, size):
    return inspect_gltf_document(read_glb(path, size))


def inspect_gltf_document(document):
    accessors = document.get("accessors", [])

    def get_accessor(index):
        if type(index) is not int or not 0 <= index < len(accessors):
            raise ValueError(f"out-of-range GLB accessor: {index}")
        return accessors[index]

    meshes = document.get("meshes", [])
    primitives = [
        (index, primitive)
        for index, mesh in enumerate(meshes)
        for primitive in mesh["primitives"]
    ]
    vertices = triangles = morph_targets = 0
    uv_sets = set()
    position_bounds = []
    attribute_primitives = Counter()
    mesh_triangles = [0] * len(meshes)
    for mesh_index, primitive in primitives:
        attributes = primitive["attributes"]
        attribute_primitives.update(attributes.keys())
        position = get_accessor(attributes["POSITION"])
        vertices += position["count"]
        if "min" in position and "max" in position:
            position_bounds.append((position["min"], position["max"]))
        count = (
            get_accessor(primitive["indices"])["count"]
            if "indices" in primitive
            else position["count"]
        )
        mode = primitive.get("mode", 4)
        primitive_triangles = count // 3 if mode == 4 else max(0, count - 2) if mode in (5, 6) else 0
        triangles += primitive_triangles
        mesh_triangles[mesh_index] += primitive_triangles
        morph_targets += len(primitive.get("targets", []))
        uv_sets.update(key for key in attributes if key.startswith("TEXCOORD_"))

    nodes = document.get("nodes", [])
    scenes = document.get("scenes", [])
    pending = list(scenes[document.get("scene", 0)].get("nodes", [])) if scenes else list(range(len(nodes)))
    visited = set()
    mesh_instances = Counter()
    skinned_instances = 0
    while pending:
        index = pending.pop()
        if index in visited:
            continue
        visited.add(index)
        node = nodes[index]
        pending.extend(node.get("children", []))
        if "mesh" in node:
            mesh_instances[node["mesh"]] += 1
            skinned_instances += int("skin" in node)

    animations = []
    for animation in document.get("animations", []):
        times = [get_accessor(sampler["input"]) for sampler in animation["samplers"]]
        starts = [accessor["min"][0] for accessor in times if "min" in accessor]
        ends = [accessor["max"][0] for accessor in times if "max" in accessor]
        animations.append({
            "name": animation.get("name"),
            "channels": len(animation["channels"]),
            "keyframes_per_sampler_total": sum(accessor["count"] for accessor in times),
            "duration_seconds": (
                max(ends) - min(starts)
                if times and len(starts) == len(ends) == len(times)
                else None
            ),
        })

    bounds = None
    if position_bounds and len(position_bounds) == len(primitives):
        bounds = {
            "min": [min(low[axis] for low, _ in position_bounds) for axis in range(3)],
            "max": [max(high[axis] for _, high in position_bounds) for axis in range(3)],
        }
        bounds["enclosing_sphere_radius"] = math.dist(bounds["min"], bounds["max"]) * 0.5
    return {
        "meshes": len(document.get("meshes", [])),
        "primitives": len(primitives),
        "vertices": vertices,
        "triangles": triangles,
        "default_scene_instanced_triangles": sum(mesh_triangles[i] * n for i, n in mesh_instances.items()),
        "default_scene_mesh_instances": sum(mesh_instances.values()),
        "default_scene_skinned_instances": skinned_instances,
        "attribute_primitives": dict(attribute_primitives),
        "triangle_density": (
            "extreme" if triangles >= 1_000_000 else "high" if triangles >= 100_000
            else "medium" if triangles >= 10_000 else "low"
        ),
        "primitive_local_bounds_union": bounds,
        "materials": len(document.get("materials", [])),
        "alpha_modes": dict(Counter(
            material.get("alphaMode", "OPAQUE") for material in document.get("materials", [])
        )),
        "textures": len(document.get("textures", [])),
        "images": len(document.get("images", [])),
        "uv_sets": sorted(uv_sets),
        "nodes": len(document.get("nodes", [])),
        "skin_joint_counts": [len(skin["joints"]) for skin in document.get("skins", [])],
        "morph_targets_per_primitive_total": morph_targets,
        "animations": animations,
        "external_uris": sorted({
            entry["uri"]
            for kind in ("buffers", "images")
            for entry in document.get(kind, [])
            if "uri" in entry and not entry["uri"].startswith("data:")
        }),
        "copyright_notice": document.get("asset", {}).get("copyright"),
    }


def raise_scan_error(error):
    raise error


def inventory(roots, include_gltf=False):
    files = []
    hashes = defaultdict(list)
    for alias, root in sorted(roots.items()):
        for directory, subdirs, names in os.walk(root, onerror=raise_scan_error):
            directory = Path(directory)
            subdirs[:] = sorted(
                name for name in subdirs
                if not (directory / name).is_symlink() and not (directory / name).is_junction()
            )
            for name in sorted(names):
                path = directory / name
                if path.is_symlink() or not path.is_file():
                    continue
                relative = path.relative_to(root).as_posix()
                with path.open("rb") as stream:
                    sha256 = hashlib.file_digest(stream, "sha256").hexdigest()
                record = {
                    "root": alias,
                    "path": relative,
                    "bytes": path.stat().st_size,
                    "sha256": sha256,
                    "extension": path.suffix.lower(),
                    "license_status": "unknown",
                    "redistribution": "unverified",
                }
                if record["extension"] == ".glb" or (include_gltf and record["extension"] == ".gltf"):
                    try:
                        if record["extension"] == ".glb":
                            record["glb"] = inspect_glb(path, record["bytes"])
                        else:
                            if record["bytes"] > MAX_GLTF_JSON_BYTES:
                                raise ValueError("oversized glTF JSON")
                            record["gltf"] = inspect_gltf_document(json.loads(
                                path.read_bytes(), parse_float=finite_number, parse_constant=finite_number,
                            ))
                    except (
                        ValueError, TypeError, ArithmeticError, AttributeError, LookupError,
                        RecursionError, struct.error,
                    ) as error:
                        record["metadata_error"] = str(error)
                files.append(record)
                hashes[sha256].append(f"{alias}/{relative}")

    return {
        "schema": 1,
        "totals": {
            "files": len(files),
            "bytes": sum(record["bytes"] for record in files),
            "by_root": dict(Counter(record["root"] for record in files)),
            "by_extension": dict(Counter(record["extension"] for record in files)),
            "metadata_errors": sum("metadata_error" in record for record in files),
        },
        "duplicates": {digest: ids for digest, ids in hashes.items() if len(ids) > 1},
        "files": files,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", action="append", required=True, metavar="ALIAS=PATH")
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--include-gltf", action="store_true", help="Read metadata from textual glTF too")
    args = parser.parse_args()
    roots = {}
    for mapping in args.root:
        alias, separator, path = mapping.partition("=")
        if (
            not separator
            or not path
            or alias in ("", ".", "..")
            or not all(ch.isalnum() or ch in "_-." for ch in alias)
            or alias in roots
        ):
            parser.error(f"expected unique ALIAS=PATH: {mapping}")
        root = Path(path).resolve()
        if not root.is_dir():
            parser.error(f"source directory does not exist: {root}")
        roots[alias] = root
    output = args.output.resolve()
    if any(output.is_relative_to(root) for root in roots.values()):
        parser.error("output must be outside the source directories")
    output.parent.mkdir(parents=True, exist_ok=True)
    data = inventory(roots, args.include_gltf)
    with NamedTemporaryFile(
        mode="w", encoding="utf-8", dir=output.parent, delete=False
    ) as stream:
        temporary_path = Path(stream.name)
        try:
            json.dump(data, stream, ensure_ascii=False, allow_nan=False, indent=2)
            stream.write("\n")
            stream.close()
            temporary_path.replace(output)
        finally:
            stream.close()
            temporary_path.unlink(missing_ok=True)
    print(json.dumps(data["totals"]))


if __name__ == "__main__":
    main()
