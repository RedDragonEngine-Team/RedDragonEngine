"""Install optional, authorized animation sources into the existing engine library."""
import argparse
import hashlib
import json
from pathlib import Path
import sys

LIBRARY = Path(__file__).resolve().parents[1] / "assets/animations/mixamo"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def install(sources, library=LIBRARY):
    entries = json.loads((library / "local_clips.json").read_text(encoding="utf8"))["clips"]
    wanted = {item["sha256"]: item for item in entries}
    if len(wanted) != len(entries):
        raise ValueError("Duplicate animation in local_clips.json")
    candidates = {}
    for folder in sources:
        if not folder.is_dir():
            raise ValueError(f"Missing directory {folder}")
        for path in sorted(folder.rglob("*")):
            if path.suffix.lower() == ".fbx" and path.is_file():
                sha = digest(path)
                if sha in wanted:
                    candidates.setdefault(sha, path)
    installed = problems = 0
    for sha, item in wanted.items():
        name = item["relative_ref"].removeprefix("EngineMixamo/")
        if not name.startswith("Local_") or not name.endswith(".fbx") or any(c in name for c in "/\\:"):
            raise ValueError(name)
        target = library / name
        if not target.exists() and sha in candidates:
            data = candidates[sha].read_bytes()
            if hashlib.sha256(data).hexdigest() != sha:
                raise ValueError(f"Source changed while reading {candidates[sha]}")
            with target.open("xb") as out:
                out.write(data)
            installed += 1
        if not target.is_file() or digest(target) != sha:
            print("MISMATCH" if target.exists() else "MISSING", item["source"])
            problems += 1
    print(f"{len(entries)} optional clips, {installed} installed, {problems} unavailable")
    return int(bool(problems))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sources", nargs="*", type=Path, help="Authorized directories. Omit to verify only.")
    sys.exit(install(parser.parse_args().sources))
