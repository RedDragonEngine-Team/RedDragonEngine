"""Build a native instance stress scene referencing one existing cooked mesh."""

import argparse
import copy
import json
import math
from pathlib import Path
import uuid


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    parser.add_argument("--instances", type=int, default=64)
    parser.add_argument("--spacing", type=float, default=8.0)
    args = parser.parse_args()
    if not 1 <= args.instances <= 1024 or not math.isfinite(args.spacing) or args.spacing <= 0:
        parser.error("expected 1–1024 instances and positive finite spacing")
    source = json.loads((args.package / "game.scene.json").read_text(encoding="utf-8"))
    actors = [entity for entity in source["entities"].values() if entity.get("mesh")]
    if len(actors) != 1 or actors[0].get("parent") is not None:
        parser.error("source must contain one unparented mesh instance")
    actor = actors[0]
    columns = math.ceil(math.sqrt(args.instances))
    scene = {"level_name": "DragonGeometry instance stress", "entities": {}}
    for i in range(args.instances):
        entity = copy.deepcopy(actor)
        entity["id"] = str(uuid.uuid5(uuid.NAMESPACE_URL, f"red-dragon/37/{actor['mesh']}/{i}"))
        entity["name"] = f"Stress instance {i}"
        entity["transform"]["position"][0] += (i % columns) * args.spacing
        entity["transform"]["position"][2] -= (i // columns) * args.spacing
        entity["tags"] = sorted(set(entity.get("tags", [])) | {"NoCollision"})
        scene["entities"][entity["id"]] = entity
    output = args.package / f"game.stress-{args.instances}.scene.json"
    with output.open("x", encoding="utf-8") as stream:
        json.dump(scene, stream, indent=2)
    print(output)


if __name__ == "__main__":
    main()
