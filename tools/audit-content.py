"""Write a dry-run inventory of Git-tracked RedDragonEngine content."""

import argparse
from collections import defaultdict
import json
from pathlib import Path, PurePosixPath
import re
import subprocess


ROOT = Path(__file__).resolve().parents[1]
CONTENT_ROOTS = {"assets", "plugins", "projects", "scenes", "textures"}
TEXT_SUFFIXES = {".rs", ".toml", ".json", ".ron", ".yaml", ".yml", ".wgsl", ".ps1", ".py", ".lua", ".rhai"}


def tracked_files():
    index = subprocess.check_output(["git", "ls-files", "--stage", "-z"], cwd=ROOT)
    for record in index.decode("utf-8").split("\0"):
        if record:
            metadata, path = record.split("\t", 1)
            mode, blob, stage = metadata.split()
            if stage == "0" and mode.startswith("100"):
                yield PurePosixPath(path), blob


def categories(path, references):
    root = path.parts[0]
    tags = []
    if path.name == "Cargo.toml":
        tags.append("build_manifest")
    if root == "plugins":
        tags.append("plugin")
    if root == "projects":
        tags.append("project_content")
    if root == "scenes":
        tags.append("scene_data")
    if path.suffix.casefold() in {".emesh", ".etex", ".eaudio", ".spv"}:
        tags.append("cooked_or_generated")
    elif root in {"assets", "textures"}:
        tags.append("source_content")
    for crate, tag in [
        ("engine_runtime", "runtime_literal_reference"),
        ("engine_editor", "editor_literal_reference"),
        ("engine_cli", "tool_literal_reference"),
    ]:
        if any(ref.startswith(f"crates/{crate}/") for ref in references):
            tags.append(tag)
    return tags


def inventory():
    tracked = list(tracked_files())
    content = [(path, blob) for path, blob in tracked if path.parts[0] in CONTENT_ROOTS]
    names = {
        path.name.casefold()
        for path, _ in content
        if path.name not in {"Cargo.toml", "lib.rs", "README.md"}
    }
    pattern = re.compile(
        r"(?<![\w.\-])(?:" + "|".join(re.escape(name) for name in sorted(names)) + r")(?![\w.\-])",
        re.IGNORECASE,
    )
    refs_by_name = defaultdict(set)
    for path, _ in tracked:
        if path.suffix.casefold() not in TEXT_SUFFIXES:
            continue
        source = (ROOT / path).read_text(encoding="utf-8", errors="replace")
        for match in pattern.finditer(source):
            name = match.group().casefold()
            if path.name.casefold() != name:
                refs_by_name[name].add(path.as_posix())

    paths_by_blob = defaultdict(list)
    entries = []
    for path, blob in content:
        refs = sorted(refs_by_name[path.name.casefold()])
        paths_by_blob[blob].append(path.as_posix())
        entries.append({
            "path": path.as_posix(),
            "categories": categories(path, refs),
            "literal_reference_candidates": refs,
        })

    return {
        "scope": sorted(CONTENT_ROOTS),
        "tracked_content_entries": len(entries),
        "entries_with_literal_reference_candidates": sum(bool(item["literal_reference_candidates"]) for item in entries),
        "duplicate_git_blob_groups": [paths for paths in paths_by_blob.values() if len(paths) > 1],
        "limitations": [
            "The inventory uses Git index paths and blob IDs. Untracked and ignored project content is outside its scope.",
            "Literal basenames may be ambiguous. Binary resources, scripted paths, reflection, dynamic discovery and transitive consumers require separate verification.",
            "A missing literal reference or duplicate blob does not establish that a path is obsolete or safe to remove.",
        ],
        "files_removed": [],
        "entries": entries,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = json.dumps(inventory(), ensure_ascii=False, indent=2) + "\n"
    if args.out:
        args.out.write_text(report, encoding="utf-8", newline="\n")
    else:
        print(report, end="")
