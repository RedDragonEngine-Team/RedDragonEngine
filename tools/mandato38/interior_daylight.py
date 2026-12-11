"""Author a separate daylight variant of an existing cooked 37 interior package."""

import argparse
import json
import math
from pathlib import Path
import shutil
import uuid


def aim(position, target):
    x, y, z = (b - a for a, b in zip(position, target))
    length = math.sqrt(x * x + y * y + z * z)
    x, y, z = x / length, y / length, z / length
    length = math.sqrt(2 * (1 - z))
    return [y / length, -x / length, 0, length * 0.5]


def author(source, output):
    output.mkdir()
    shutil.copytree(source / "Content", output / "Content")
    for name in ("game.materials.json", "capture-view.json"):
        shutil.copyfile(source / name, output / name)
    scene = json.loads((source / "game.scene.json").read_text(encoding="utf-8"))
    scene["level_name"] = "DragonLighting Interior — Window daylight study"

    def light(name, position, *, kind, lumens, kelvin, radius, source_radius, width=1, height=1):
        key = str(uuid.uuid5(uuid.NAMESPACE_URL, f"reddragon/38/interior/{name}"))
        scene["entities"][key] = {
            "id": key, "name": name, "active": True, "persistent": True,
            "tags": [], "parent": None, "mesh": None, "material": None, "components": {},
            "transform": {"position": position, "rotation": aim(position, [-12.4, 4.0, -1.0]),
                          "scale": [1, 1, 1]},
            "light": {
                "kind": kind, "color": [1, 1, 1], "intensity": lumens, "radius": radius,
                "inner_cone_deg": 30, "outer_cone_deg": 50,
                "rect_width": width, "rect_height": height,
                "cast_shadows": True, "physical_mode": True, "photometric_unit": "Lumen",
                "color_temperature_k": kelvin, "use_temperature": True, "source_radius": source_radius,
            },
        }

    # A finite area emitter approximates the luminous opening just inside
    # the decorative window wall. It is an authored window proxy, not sunlight transport.
    light("Window area proxy", [-14.7, 6.6, 1.8], kind="Rect", lumens=16500, kelvin=6000,
          radius=15, source_radius=.3, width=3.4, height=2.6)
    light("Warm hearth fill", [-10.3, 4.3, -3.1], kind="Point", lumens=1800, kelvin=3050,
          radius=8, source_radius=.25)
    (output / "game.scene.json").write_text(json.dumps(scene, indent=2), encoding="utf-8")
    (output / "game.config.json").write_text(json.dumps({
        "window_width": 1280, "window_height": 720,
        "engine_settings": {
            "sun_intensity": 0, "gi_intensity": .52, "gi_ao_strength": .48,
            "fog_density": 0, "bloom_intensity": .04, "exposure": 1,
            "vignette": 0, "saturation": 1, "raster_render_scale": 1,
        },
    }, indent=2), encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    author(args.source, args.output)
