"""Run via blender --background --factory-startup --python ... -- manifest output."""
import json
import sys
from pathlib import Path

import bpy

manifest, output = map(Path, sys.argv[sys.argv.index("--") + 1:])
report = {}
for rel in json.loads(manifest.read_text())["models"]:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    path = (manifest.parent / rel).resolve()
    bpy.ops.import_scene.gltf(filepath=str(path))
    rig, = [obj for obj in bpy.context.scene.objects if obj.type == "ARMATURE"]
    rig.data.pose_position = "REST"
    bpy.context.view_layer.update()
    report[path.name] = {
        "bones": {b.name: list(rig.matrix_world @ b.head_local) for b in rig.data.bones},
        "meshes": [obj.name for obj in bpy.context.scene.objects if obj.type == "MESH"],
        "actions": [a.name for a in bpy.data.actions],
    }
output.write_text(json.dumps(report, indent=2, allow_nan=False))
