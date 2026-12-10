"""Install the engine's PalermoAnime materials into the Palermo La Noce project."""

import argparse
import filecmp
import json
import re
import shutil
import uuid
from pathlib import Path


PACK = Path(__file__).resolve().parents[1] / "content" / "MaterialPacks" / "PalermoAnime"
SURFACES = {
    "urban_lidar_roads": "asphalt",
    "urban_lidar_terrain": "paving",
    "urban_sidewalks": "sidewalk_concrete",
    "urban_buildings_mat_facade_ochre": "plaster",
    "urban_buildings_mat_facade_terracotta": "plaster",
    "urban_buildings_mat_facade_cream": "limestone",
    "mesh_urban_bench": "bench_wood",
    "Remy_Body_p0": "eroe_pelle", "Remy_Eyes_p0": "eroe_iridi",
    "Remy_Eyelashes_p0": "eroe_ciglia", "Remy_Hair_p0": "eroe_capelli",
    "Remy_Tops_p0": "eroe_maglia", "Remy_Bottoms_p0": "eroe_pantaloni", "Remy_Shoes_p0": "eroe_scarpe",
}
LAYERS = {"entrance_atlas": "entrance_atlas", "sidewalk": "sidewalk_concrete", "curb": "sidewalk_curb", "railings": "balcony", "sign_atlas": "sign_atlas",
          "shutter_atlas": "shutter_atlas", "storefront_atlas": "storefront_atlas"}


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def encoded(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode()


def update_scene(data, namespace):
    # Preserve the editor's original formatting and every unrelated property.
    text = data.decode("utf-8-sig")
    scene = json.loads(text)
    if scene["level_name"] != "Palermo_LaNoce_VerticalSlice":
        raise ValueError("This installer expects the Palermo La Noce level")
    decoder = json.JSONDecoder()
    changes = []
    counts = {}
    # Only migrate authored decorative vehicles from their original island locations.
    # The playable automobile and any subsequently moved props keep their transforms.
    parking = {
        "Auto_Palermo_Rossa_1": ([-12.0, 0.0, 3.0], [-19.8, 0.08, 3.0]),
        "Auto_Palermo_Blu_2": ([13.5, 0.0, -2.5], [21.0, 0.08, -2.5]),
        "Auto_Palermo_Bianca_4": ([14.5, 0.0, 14.0], [17.6, 0.08, 14.0]),
        "Vespa_PiazzaNoce_1": ([-7.2, 0.0, 4.2], [-18.8, 0.08, 11.6]),
        "Vespa_PiazzaNoce_2": ([9.2, 0.0, 6.2], [18.0, 0.08, 8.0]),
    }
    for entity_id, entity in scene["entities"].items():
        slot = parking.get(entity["name"])
        if slot and entity["transform"]["position"] == slot[0]:
            match = re.search(r'"' + re.escape(entity_id) + r'"\s*:\s*(?=\{)', text)
            obj, end = decoder.raw_decode(text, match.end())
            transform = re.search(r'"transform"\s*:\s*(?=\{)', text[match.end():end])
            index = match.end() + transform.end()
            old = re.search(r'("position"\s*:\s*)(\[[^]]+\])', text[index:end])
            if obj != entity or json.loads(old[2]) != slot[0]:
                raise ValueError(f"Unexpected transform for {entity_id}")
            changes.append((index + old.start(2), index + old.end(2), json.dumps(slot[1])))
            entity["transform"]["position"] = slot[1]
        surface = SURFACES.get(entity.get("mesh"))
        if entity["name"].startswith("Lampione_PiazzaNoce_") and entity.get("mesh") == "cube":
            surface = "metal_iron"
        if entity["name"] == "Prop_HeavyBat":
            surface = "timber_walnut"
        if not surface:
            continue
        material = f"{namespace}_{surface}"
        counts[material] = counts.get(material, 0) + 1
        if entity["material"] == material:
            continue
        match = re.search(r'"' + re.escape(entity_id) + r'"\s*:\s*(?=\{)', text)
        obj, end = decoder.raw_decode(text, match.end())
        if obj != entity:
            raise ValueError(f"Unexpected scene entry for {entity_id}")
        old = re.search(r'("material"\s*:\s*)' + re.escape(json.dumps(obj["material"])), text[match.end():end])
        changes.append((match.end() + old.start() + len(old[1]), match.end() + old.end(), json.dumps(material)))
        entity["material"] = material
    for start, end, value in sorted(changes, reverse=True):
        text = text[:start] + value + text[end:]
    if json.loads(text) != scene:
        raise ValueError("Scene failed round-trip validation")
    return (b"\xef\xbb\xbf" if data.startswith(b"\xef\xbb\xbf") else b"") + text.encode(), counts


def install(project, dry_run):
    spec = load(PACK / "materials.json")
    namespace = spec["namespace"]
    material_dir = project / "Saved/materials"
    texture_dir = Path("Content/Textures/PalermoAnimePBR")
    outputs = {}
    for entry in spec["materials"]:
        sid = entry["id"]
        name = f"{namespace}_{sid}"
        preset = load(material_dir / f'{entry["surface"].lower()}.mat.json')
        preset.update(id=str(uuid.uuid5(uuid.NAMESPACE_URL, f"RedDragonEngine/PalermoAnime/{sid}")),
                      name=name, base_color=[1.0] * 4, metallic=1.0, roughness=1.0,
                      blend_mode="Opaque", opacity=1.0, emissive=[0.0]*3, emissive_strength=0.0,
                      linear_color_factors=True, emissive_texture=None, parent_material=None)
        for field in ("shading_model", "blend_mode", "alpha_cutoff", "double_sided"):
            if field in entry:
                preset[field] = entry[field]
        for field, role in (("albedo_texture", "basecolor"), ("normal_texture", "normal"),
                            ("metallic_roughness_texture", "mr")):
            filename = f"{sid}_{role}.png"
            source = PACK / filename
            if not source.is_file():
                raise FileNotFoundError(source)
            outputs[project / texture_dir / filename] = source
            preset[field] = (texture_dir / filename).as_posix()
        outputs[material_dir / f"{name}.mat.json"] = encoded(preset)

    scene = project / "Saved/main.scene.json"
    config = project / "Content/Data/urban_lidar_config.json"
    settings = load(config)
    settings["surface_materials"] = {key: f"{namespace}_{sid}" for key, sid in LAYERS.items()}
    facades = ("cream", "rose", "sage", "ochre", "limestone", "brick", "travertine", "concrete")
    settings["surface_materials"]["facades"] = [f"{namespace}_facade_{style}" for style in facades]
    settings["surface_materials"]["windows"] = [f"{namespace}_{name}" for name in ("window", "window_sage", "window_walnut", "window_blue", "window_aluminium")]
    finishes = {
        "threshold_limestone": "limestone", "threshold_terrazzo": "stone_graniglia",
        "threshold_dark_stone": "stone_billiemi", "threshold_ceramic": "ceramic_maiolica",
        "road_setts": "road_basalt", "road_repair": "road_patched", "road_edge_lines": "road_lane",
        "crossing_paint": "road_crossing", "crossing_tactile": "sidewalk_tactile", "gutter_drain": "sidewalk_drain",
        "rendered_pilaster": "plaster", "roof_clay": "clay_coppi", "roof_zinc": "metal_zinc", "wood_shutter": "timber_persiana",
        "piazza_island": "piazza_square", "piazza_road": "asphalt", "piazza_setts": "road_basalt",
        "piazza_monument": "limestone", "piazza_olive_facade": "facade_noce_olive",
        "piazza_awning": "awning_noce_stripe", "piazza_roller": "shutter_noce_brown",
    }
    settings["surface_materials"]["finishes"] = {role: f"{namespace}_{sid}" for role, sid in finishes.items()}
    gis_config = project / "Content/Data/gis_fusion_config.json"
    if gis_config.is_file() and (elevation := load(gis_config).get("origin_elevation_m")) is not None:
        settings["surface_materials"]["origin_elevation_m"] = elevation
    settings["surface_materials"].update(landmark_xz=[-26.79, -11.08], business_catalog="Saved/poi_businesses_catalog.json")
    available = {f"{namespace}_{item['id']}" for item in spec["materials"]}
    if f"{namespace}_traffic_signs" in available:
        settings["surface_materials"]["traffic_sign_atlas"] = f"{namespace}_traffic_signs"
        catalog = Path("Content/Data/palermo_traffic_signage.json")
        outputs[project / catalog] = PACK / "traffic_signage.json"
        settings["surface_materials"]["traffic_signage_catalog"] = catalog.as_posix()
    required = {f"{namespace}_{sid}" for sid in (*SURFACES.values(), *LAYERS.values())}
    required.update(settings["surface_materials"]["finishes"].values())
    required.update(settings["surface_materials"]["windows"] + settings["surface_materials"]["facades"])
    if required - available:
        raise ValueError(f"Missing material definitions: {sorted(required - available)}")
    outputs[config] = encoded(settings)
    outputs[scene], actors = update_scene(scene.read_bytes(), namespace)
    changed = 0
    for dest, data in outputs.items():
        if dest.exists():
            unchanged = filecmp.cmp(dest, data, shallow=False) if isinstance(data, Path) else dest.read_bytes() == data
            if unchanged:
                continue
        changed += 1
        if not dry_run:
            dest.parent.mkdir(parents=True, exist_ok=True)
            temporary = dest.with_name(dest.name + ".installing")
            if isinstance(data, Path):
                shutil.copyfile(data, temporary)
            else:
                temporary.write_bytes(data)
            temporary.replace(dest)
    print(json.dumps({"project": str(project), "dry_run": dry_run, "changed_files": changed,
                      "scene_actors": actors, "streamed_layers": settings["surface_materials"]}, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", type=Path)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args()
    install(args.project.resolve(), args.dry_run)
