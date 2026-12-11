"""Generate native standalone fixtures isolating light intensity and parent transforms."""

import argparse
import json
import math
from pathlib import Path
import uuid


def write(path, value):
    with path.open("x", encoding="utf-8") as stream:
        json.dump(value, stream, indent=2)


def fixture(output, scale=1.0, parented=False, sun_shadows=None):
    output.mkdir()
    entities = {}

    def spawn(name, position, *, size=(1, 1, 1), mesh=None, material=None, parent=None, light=None):
        key = str(uuid.uuid5(uuid.NAMESPACE_URL, f"reddragon/38/light-lab/{name}"))
        entities[key] = {
            "id": key, "name": name, "active": True, "persistent": True, "parent": parent,
            "tags": ["NoCollision"],
            "transform": {"position": position, "rotation": [0, 0, 0, 1], "scale": size},
            "mesh": mesh, "material": material, "light": light, "components": {},
        }
        return key

    spawn("Linear gray card", [0, 1, 0], size=[3, 2.0, .1], mesh="cube", material="Gray 18%")
    position = [0, 1, 2]
    parent = spawn("Light rig", position) if parented else None
    lamp = spawn("Calibrated light", [0, 0, 0] if parent else position, parent=parent, light={
        "kind": "Point" if sun_shadows is None else "Directional",
        "color": [1, 1, 1], "intensity": 450.0 if sun_shadows is None else 24_000.0, "radius": 12.0,
        "inner_cone_deg": 25.0, "outer_cone_deg": 40.0, "rect_width": 2.0, "rect_height": 1.0,
        "cast_shadows": bool(sun_shadows), "physical_mode": True,
        "photometric_unit": "Candela" if sun_shadows is None else "Lux",
        "source_radius": .05, "direct_intensity_scale": scale,
    })
    if sun_shadows is not None:
        # Light travels along (+sin(30), 0, -cos(30)). The occluder is
        # outside the camera's center ray but blocks the directional ray.
        entities[lamp]["transform"]["rotation"] = [0, -math.sin(math.pi / 12), 0, math.cos(math.pi / 12)]
        spawn("Offset shadow occluder", [-.98, 1, 1.75], size=[.65, .65, .65], mesh="cube", material="Gray 18%")
    write(output / "game.scene.json", {"level_name": "38 Light calibration", "entities": entities})
    write(output / "game.materials.json", [{
        "id": str(uuid.uuid5(uuid.NAMESPACE_URL, "reddragon/38/gray18")),
        "name": "Gray 18%", "base_color": [.18, .18, .18, 1],
        "linear_color_factors": True, "metallic": 0, "roughness": 1,
        "emissive": [0, 0, 0], "emissive_strength": 0, "ambient_occlusion": 1,
        "opacity": 1, "double_sided": False, "retro_nearest_filter": False,
        "physical": {
            "surface_type": "Concrete", "density_kg_m3": 2400, "friction": .75, "restitution": 0,
            "flammability": 0, "conductivity": 0, "penetration_resistance": .8,
            "viscosity": 0, "wetness": 0, "acoustic_tag": "impact_concrete",
        },
    }])
    write(output / "game.config.json", {
        "window_width": 640, "window_height": 480,
        "engine_settings": {
            "gi_intensity": 0, "sun_intensity": 0, "bloom_intensity": 0, "fog_density": 0,
            "saturation": 1, "vignette": 0, "exposure": 1, "raster_aa": "Native",
        },
    })
    write(output / "capture-view.json", {"position": [0, 1, 4], "target": [0, 1, 0], "fov": 42})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--shadows", action="store_true")
    args = parser.parse_args()
    args.output.mkdir(parents=True)
    if args.shadows:
        for name, shadows in (("shadow-off", False), ("shadow-on", True)):
            fixture(args.output / name, sun_shadows=shadows)
        raise SystemExit(0)
    for name, scale, parented in (
        ("half", .5, False), ("unit", 1, False), ("double", 2, False), ("parented", 1, True),
    ):
        fixture(args.output / name, scale, parented)
