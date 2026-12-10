"""Publish lightweight DragonVault catalog metadata for an engine material pack."""

import argparse
import hashlib
import json
from pathlib import Path


MAP_ROLES = {
    "basecolor": ("Base Color", "sRGB color"),
    "normal": ("Normal", "Linear tangent-space XYZ normal"),
    "mr": ("Metallic Roughness", "Linear packed map: G roughness, B metallic"),
}


def publish(folder):
    source = folder / "materials.json"
    definition = source.read_text(encoding="utf-8-sig")
    pack = json.loads(definition)
    if source.read_bytes() != definition.encode("utf-8"):
        source.write_bytes(definition.encode("utf-8"))
    namespace = pack["namespace"]
    entries = []

    def entry(content_id, kind, title, description, file, tags, dependencies=()):
        data = file.read_bytes()
        return {
            "id": content_id, "content_type": kind, "schema_version": 1,
            "version": {"major": 1, "minor": 0, "patch": 0},
            "title": title, "short_description": description,
            "category": "Materials" if kind == "material" else "Textures",
            "subcategory": folder.name, "tags": ["pbr_material_pack", namespace, *tags],
            "author": pack.get("author", "RedDragonEngine"),
            "license": pack.get("license", "NOASSERTION"),
            "provenance": f"content/MaterialPacks/{folder.name}",
            "size_bytes": len(data), "content_hash": hashlib.sha256(data).hexdigest(),
            "payload_path": file.name, "dependencies": list(dependencies),
            "thumbnail": file.name if kind == "texture" else f"{tags[0]}_basecolor.png",
        }

    for spec in pack["materials"]:
        stem = spec["id"]
        name = f"{namespace}_{stem}"
        title = f"{folder.name} / {stem.replace('_', ' ').title()}"
        deps = []
        for suffix, (role, encoding) in MAP_ROLES.items():
            tex_id = f"rde.official.texture.{name}_{suffix}"
            if suffix == "basecolor" and spec.get("blend_mode") == "Masked":
                encoding += f"; alpha coverage cutoff {spec.get('alpha_cutoff', 0.5)}"
            elif suffix == "basecolor" and spec.get("blend_mode") == "Translucent":
                encoding += "; alpha stores opacity"
            entries.append(entry(tex_id, "texture", f"{title} / {role}", encoding,
                                 folder / f"{stem}_{suffix}.png", [stem, suffix, "pbr"]))
            deps.append({"asset_id": tex_id, "min_version": None, "optional": False})
        entries.append(entry(f"rde.official.material.{name}", "material", title,
                             f"{spec['surface']} PBR material ({spec.get('shading_model', 'DefaultLit')}, "
                             f"{spec.get('blend_mode', 'Opaque')}) with base color, normal and metallic/roughness maps",
                             source, [stem, spec["surface"].lower(), "pbr"], deps))

    output = {"schema_version": 1, "provider_name": folder.name, "entries": entries}
    (folder / "manifest.json").write_text(json.dumps(output, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("pack", type=Path)
    publish(parser.parse_args().pack)
