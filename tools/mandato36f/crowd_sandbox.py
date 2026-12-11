"""Create a normal editor/runtime project using the bundled Remy and Zombie rigs."""

import argparse
import json
import math
import struct
import uuid
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TEMPLATE = ROOT / "examples/mandato36c/CharacterStudio"
LEVEL = "Combat & Crowd Sandbox"
DENSITIES = (10, 50, 100, 250, 500, 1000)


def read_glb_json(path):
    with path.open("rb") as source:
        magic, version, _, length, chunk = struct.unpack("<4sIII4s", source.read(20))
        if (magic, version, chunk) != (b"glTF", 2, b"JSON"):
            raise ValueError(f"Invalid glTF 2.0 binary: {path}")
        return json.loads(source.read(length))


def write(path, value):
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def generate(output, capacity, active, optimized):
    scene = json.loads((TEMPLATE / "Saved/main.scene.json").read_text(encoding="utf-8"))
    scene["level_name"] = LEVEL
    entities = scene["entities"]

    def spawn(name, position, *, mesh=None, material=None, parent=None,
              enabled=True, scale=(1, 1, 1), tags=()):
        key = str(uuid.uuid5(uuid.NAMESPACE_URL, f"red-dragon/36f/crowd/{name}"))
        entities[key] = {
            "id": key, "name": name, "active": enabled, "persistent": True,
            "parent": parent, "tags": tags,
            "transform": {"position": position, "rotation": [0, 0, 0, 1], "scale": scale},
            "mesh": mesh, "material": material, "components": {},
        }
        return key

    for entity in entities.values():
        if entity["name"] == "Floor_Terrain":
            arena_length = 105 if capacity <= 180 else 150 + capacity / 5
            entity["transform"]["scale"] = [105, 0.24, arena_length]
            entity["material"] = "Arena Asphalt"
        elif entity["parent"] is not None:
            entity["tags"].append("CharacterVisual")
    spawn("PlayerStart", [0, 0.08, 0], tags=("PlayerStart",))
    for x in (-7, 7):
        for z in (-11, 5, 19):
            spawn(f"Cover column {x}/{z}", [x, .9, z], mesh="cube", material="Arena Concrete", scale=[1.7, 1.8, 1.3])
            spawn(f"Cover trim {x}/{z}", [x, 1.8, z], mesh="cube", material="Arena Painted Steel",
                  scale=[1.77, .14, 1.37], tags=("NoCollision",))
        for z in range(-12, 16, 3):
            spawn(f"Lane {x}/{z}", [x * .75, .008, z], mesh="cube", material="Arena Painted Steel",
                  scale=[.12, .018, 1.35], tags=("NoCollision",))
    for x in (-11, 11):
        spawn(f"Perimeter rampart {x}", [x, .63, 2], mesh="cube",
              material="Arena Concrete", scale=[.32, 1.26, 25])
    for name, position, color, intensity in (
        ("Warm arena key", [-4, 6.5, -2], [1, .82, .62], 3.2),
        ("Cool arena fill", [5, 5, 5], [.52, .68, 1], 2.4),
    ):
        key = spawn(name, position)
        entities[key]["light"] = {
            "kind": "Point", "color": color, "intensity": intensity, "radius": 18,
            "inner_cone_deg": 25, "outer_cone_deg": 40, "rect_width": 2,
            "rect_height": 1, "cast_shadows": True,
        }
    zombie = read_glb_json(ROOT / "assets/characters/zombie/Zombie.glb")
    for index in range(capacity):
        ring = index // 10
        angle = 2 * math.pi * (index % 10) / 10 + ring * 0.38
        radius = 4.5 + 2.6 * ring
        if radius > 47.0:
            # Outer grid for reserve cohorts: no overlapping spawn transforms.
            x = (index % 32 - 15.5) * 2.8
            z = 49.0 + (index // 32 - 5) * 2.8
        else:
            x, z = radius * math.cos(angle), radius * math.sin(angle)
        root = spawn(f"BP_ZombieEnemy_{index + 1:04}", [x, 0, z], enabled=index < active,
                     tags=("CharacterRoot",))
        for mesh_index, mesh in enumerate(zombie["meshes"]):
            mesh_name = mesh.get("name", f"gltf_mesh_{mesh_index}")
            for primitive_index, primitive in enumerate(mesh["primitives"]):
                material_index = primitive.get("material")
                material = None if material_index is None else zombie["materials"][material_index].get("name")
                name = f"Zombie_{index + 1}_{mesh_name}_p{primitive_index}"
                spawn(name, [0, 0, 0], mesh=name, material=material, parent=root,
                      enabled=index < active, tags=("CharacterVisual",))

    saved = output / "Saved"
    saved.mkdir(parents=True)
    project = json.loads((TEMPLATE / "CharacterStudio.eproj.json").read_text(encoding="utf-8"))
    project.update(name=LEVEL, template="SurvivalHorror", level_name=LEVEL)
    write(output / "CombatCrowd.eproj.json", project)
    write(saved / "main.scene.json", scene)
    materials = []
    for name, rgb, metallic, roughness, surface in (
        ("Arena Asphalt", [.105, .138, .16], 0.02, .83, "Concrete"),
        ("Arena Concrete", [.29, .33, .36], 0.04, .71, "Concrete"),
        ("Arena Painted Steel", [.72, .34, .055], .28, .38, "Metal"),
    ):
        materials.append({
            "id": str(uuid.uuid5(uuid.NAMESPACE_URL, f"red-dragon/36f/material/{name}")),
            "name": name, "base_color": [*rgb, 1], "metallic": metallic,
            "roughness": roughness, "emissive": [0, 0, 0], "emissive_strength": 0,
            "ambient_occlusion": 1, "opacity": 1, "double_sided": False, "retro_nearest_filter": False,
            "physical": {
                "surface_type": surface, "density_kg_m3": 2400, "friction": .76, "restitution": .05,
                "flammability": 0, "conductivity": 0, "penetration_resistance": .8,
                "viscosity": 0, "wetness": 0, "acoustic_tag": "impact_concrete",
            },
        })
    write(saved / "game.materials.json", materials)
    write(saved / "game.config.json", {
        "game_title": LEVEL, "project_template": "SurvivalHorror", "show_fps_overlay": True,
        "crowd_density_steps": [density for density in DENSITIES if density <= capacity],
        "animation_lod_strides": [1, 2, 4, 8] if optimized else None,
        "engine_settings": {"camera_mode": "ThirdPerson"},
    })
    write(output / "capture-view.json", {
        "player_position": [0, 0.08, 0], "position": [8.5, 5.1, -9.4],
        "target": [0, 1.15, 0], "fov": 55,
    })


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--capacity", type=int, default=50, choices=DENSITIES)
    parser.add_argument("--active", type=int, default=10, choices=DENSITIES)
    parser.add_argument("--optimized", action="store_true", help="Enable runtime visual Animation LOD")
    args = parser.parse_args()
    if args.active > args.capacity:
        parser.error("--active exceeds --capacity")
    generate(args.output, args.capacity, args.active, args.optimized)
