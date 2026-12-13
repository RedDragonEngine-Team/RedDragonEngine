"""Check M51 standalone asset references and compare them with the game project."""
import hashlib
import json
from pathlib import Path
import sys


def read(path):
    return json.loads(path.read_bytes())


def check(package, project):
    errors = []
    references = set()
    for name in ("game.scene.json", "game.materials.json", "game.config.json",
                 "Saved/gis_fused_navmesh.json", "Saved/gis_fused_pois.json"):
        read(package / name)
    for name in ("Data/action_sounds.json", "Data/player_clips.json", "Data/protagonist.json",
                 "Data/abilities.json", "UI/WBP_MetallariActionHUD.ui.json",
                 "UI/WBP_QuestJournal.ui.json"):
        references.add(Path("Content", name))
    data = package / "Content/Data"
    for filename, gain in read(data / "action_sounds.json").values():
        references.add(Path("Content/Audio", filename))
        if not 0 <= gain <= 1:
            errors.append(f"Invalid gain {filename}")
    for filename in read(data / "player_clips.json").values():
        references.add(Path("Content/Animations", filename))
    protagonist = read(data / "protagonist.json")
    for key in ("character_model", "movement_profile", "portrait_icon"):
        if protagonist.get(key):
            references.add(Path(protagonist[key]))
    references.add(Path("Content/Data/weapon_socket.json"))
    shared = Path("Content/Animations/EngineMixamo")
    library = Path(__file__).resolve().parents[2] / "assets/animations/mixamo"
    shared_count = 0
    for relative in sorted(references):
        source_root, source_relative = project, relative
        if relative.is_relative_to(shared):
            source_root, source_relative = library, relative.relative_to(shared)
            shared_count += 1
        source = (source_root / source_relative).resolve()
        target = (package / relative).resolve()
        if not source.is_relative_to(source_root.resolve()) or not target.is_relative_to(package.resolve()):
            errors.append(f"Outside package or source: {relative}")
        elif not source.is_file():
            errors.append(f"Missing source {relative}")
        elif not target.is_file():
            errors.append(f"Missing {relative}")
        elif target.read_bytes() != source.read_bytes():
            errors.append(f"Source differs {relative}")
    for path in package.rglob("*.json"):
        if b"materiale-per-engine" in path.read_bytes().lower():
            errors.append(f"Archive reference {path.relative_to(package)}")
    for mat in read(package / "game.materials.json"):
        for key, value in mat.items():
            if key.endswith("_texture") and isinstance(value, str) and value:
                file = (package / value).resolve()
                if not file.is_relative_to(package.resolve()) or not file.is_file():
                    errors.append(f"Missing local texture {mat['name']} {key}: {value}")
    exe = package / "MetallariVsTruzzi.exe"
    return dict(exe_sha256=hashlib.sha256(exe.read_bytes()).hexdigest(),
                selected_project_files=len(references) - shared_count,
                shared_engine_clips=shared_count, errors=errors)


if __name__ == "__main__":
    result = check(*map(Path, sys.argv[1:]))
    print(json.dumps(result, indent=2))
    sys.exit(bool(result["errors"]))
