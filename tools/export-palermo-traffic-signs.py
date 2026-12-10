"""Export sign faces and road paint from a Palermo Drive tile directory to a supplemental project catalog."""
import argparse
import json
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tiles", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    catalog = {}
    for tile in sorted(args.tiles.glob("*.json")):
        data = json.loads(tile.read_bytes())
        layer = data.get("signage", {})
        records = {key: layer[key] for key in ("signs", "controls", "laneMarks") if layer.get(key)}
        if records:
            catalog[tile.stem] = records
    if not catalog:
        parser.error("No tiles have signage data")
    metadata = {
        "source": "Palermo Drive world/tiles, derived from OpenStreetMap contributors",
        "attribution_url": "https://www.openstreetmap.org/copyright",
        "license": "ODbL-1.0",
        "tiles": catalog,
    }
    args.output.write_text(json.dumps(metadata, ensure_ascii=False, separators=(",", ":"))+"\n", encoding="utf-8")
    print(f"{len(catalog)} tiles, {sum(len(v) for tile in catalog.values() for v in tile.values())} records")


if __name__ == "__main__":
    main()
