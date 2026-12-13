"""Refresh a packaged demo inventory after incrementally replacing the release binary."""
from collections import Counter
import json
from pathlib import Path
import sys
from blake3 import blake3

root = Path(sys.argv[1]).resolve()
manifest = root / 'manifest.json'
meta = json.loads(manifest.read_text(encoding="utf-8-sig"))
assert (root / meta["executable"]).is_file()
files = []
categories = Counter()
for file in sorted(root.rglob("*")):
    if not file.is_file() or file == manifest:
        continue
    path = file.relative_to(root).as_posix()
    if path.startswith("Saved/") and path not in (
        "Saved/gis_fused_navmesh.json", "Saved/gis_fused_pois.json", "Saved/poi_businesses_catalog.json"
    ):
        continue
    digest = blake3()
    with file.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
    size = file.stat().st_size
    files.append(dict(path=path, bytes=size, blake3=digest.hexdigest()))
    category = ("executable" if path.endswith(".exe") else
                "cooked_assets" if "/Cooked/" in path or path.endswith((".emesh", ".etex")) else
                "content" if path.startswith(("Content/", "assets/")) else
                "metadata_and_scenes" if path.endswith(".json") else "other")
    categories[category] += size
meta.update(build_profile="Release", files=files, category_breakdown=dict(categories),
            total_files=len(files), total_bytes=sum(categories.values()))
temp = manifest.with_suffix(".tmp")
temp.write_text(json.dumps(meta, indent=2), encoding="utf-8")
temp.replace(manifest)
print(len(files), sum(categories.values()))
