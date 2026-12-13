"""Read structural metadata without importing or executing archived models."""
import csv
import json
import re
import struct
import sys
from pathlib import Path


def fbx(stream, length):
    if stream.read(23) != b"Kaydara FBX Binary  \x00\x1a\x00":
        stream.seek(0)
        match = re.match(rb"; FBX (\d+)\.(\d+)\.(\d+) project file", stream.readline(100))
        if not match:
            raise ValueError("Unknown FBX header")
        major, minor, patch = map(int, match.groups())
        counts = dict.fromkeys([b"Geometry", b"Material", b"Texture", b"Deformer",
                                b"AnimationStack", b"AnimationCurve"], 0)
        for line in stream:
            node = re.match(rb"\s*(\w+):\s*-?\d+\s*,", line)
            if node and node[1] in counts:
                counts[node[1]] += 1
        return [major * 1000 + minor * 100 + patch * 10, *counts.values(), "", ""]
    version, = struct.unpack("<I", stream.read(4))
    header = struct.Struct("<QQQB" if version >= 7500 else "<IIIB")

    def nodes(end):
        while stream.tell() + header.size <= end:
            stop, _, props, size = header.unpack(stream.read(header.size))
            if not stop:
                break
            if not stream.tell() + size + props <= stop <= end:
                raise ValueError("Invalid node bounds")
            tag = stream.read(size)
            stream.seek(props, 1)
            yield tag, stop
            stream.seek(stop)

    for tag, stop in nodes(length):
        if tag == b"Objects":
            counts = dict.fromkeys([b"Geometry", b"Material", b"Texture", b"Deformer",
                                    b"AnimationStack", b"AnimationCurve"], 0)
            for child, _ in nodes(stop):
                if child in counts:
                    counts[child] += 1
            return [version, *counts.values(), "", ""]
    raise ValueError("No Objects section")


def glb(stream, length):
    magic, version, total, size, kind = struct.unpack("<4sIII4s", stream.read(20))
    if (magic, version, total, kind) != (b"glTF", 2, length, b"JSON") or size > 64 << 20:
        raise ValueError("Unsupported GLB header")
    data = json.loads(stream.read(size))
    meshes = data.get("meshes", [])
    triangles = 0
    for mesh in meshes:
        for part in mesh["primitives"]:
            mode = part.get("mode", 4)
            index = part["indices"] if "indices" in part else part["attributes"]["POSITION"]
            count = data["accessors"][index]["count"]
            if mode == 4:
                triangles += count // 3
            elif mode in (5, 6):
                triangles += max(0, count - 2)
    return [version, len(meshes), len(data.get("materials", [])), len(data.get("textures", [])),
            "", len(data.get("animations", [])), "", len(data.get("skins", [])), triangles]


def main(root, inventory, output):
    if output.resolve().is_relative_to(root.resolve()):
        raise ValueError("Choose an output outside the archive")
    with inventory.open(encoding="utf-8-sig", newline="") as src, output.open(
        "x", encoding="utf-8-sig", newline=""
    ) as dst:
        writer = csv.writer(dst)
        writer.writerow("path version geometry materials textures deformers animations curves skins triangles error".split())
        for row in csv.DictReader(src):
            reader = {"fbx": fbx, "glb": glb}.get(row["format"])
            if not reader:
                continue
            path = root / row["path"]
            try:
                if not path.resolve().is_relative_to(root.resolve()):
                    raise ValueError("Outside archive")
                with path.open("rb") as stream:
                    writer.writerow([row["path"], *reader(stream, path.stat().st_size), ""])
            except (OSError, ValueError, KeyError, TypeError, IndexError, struct.error) as error:
                writer.writerow([row["path"], *([""] * 9), str(error)])


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
