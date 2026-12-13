"""
WS04 — Independent glTF 2.0 Reference Rendering via Blender 5.3 (Khronos-compliant glTF importer + Cycles/EEVEE PBR).
Renders both the new Meshy 7.5 `protagonista.glb` and previous `Salvo_Ironclad.glb` under identical neutral studio PBR
lighting, camera framing, exposure, and sRGB AgX/Standard view transform so we have an unbiased ground-truth reference!
"""
import bpy, math, os, sys
from mathutils import Vector

OUT_DIR = r"D:\rde-m51p3-evidence\reference_blender"
os.makedirs(OUT_DIR, exist_ok=True)

MODELS = [
    ("new_meshy75", r"C:\Users\Marco\Downloads\protagonista.glb"),
    ("old_salvo", r"C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi\Content\Characters\Salvo\Salvo_Ironclad.glb"),
]

def setup_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    # Use EEVEE Next / EEVEE for fast accurate PBR glTF 2.0 rendering
    for engine in ("BLENDER_EEVEE_NEXT", "BLENDER_EEVEE", "CYCLES"):
        try:
            scene.render.engine = engine
            break
        except Exception:
            pass
    scene.render.resolution_x = 1280
    scene.render.resolution_y = 1280
    scene.render.film_transparent = False
    scene.view_settings.view_transform = "Standard"
    scene.view_settings.exposure = 0.0

    # Neutral studio world environment (soft grey-blue daylight ambient, zero tint bias)
    world = bpy.data.worlds.new("StudioWorld")
    scene.world = world
    world.use_nodes = True
    nt = world.node_tree
    bg = nt.nodes.get("Background")
    if bg:
        bg.inputs["Color"].default_value = (0.28, 0.30, 0.34, 1.0)
        bg.inputs["Strength"].default_value = 0.85

    # Neutral 3-point studio lighting (Key + Fill + Rim)
    def add_light(name, ltype, energy, pos, target, size=2.0, color=(1.0, 1.0, 1.0)):
        ldata = bpy.data.lights.new(name, type=ltype)
        ldata.energy = energy
        ldata.color = color
        if ltype == "AREA":
            ldata.size = size
        lobj = bpy.data.objects.new(name, ldata)
        bpy.context.collection.objects.link(lobj)
        lobj.location = Vector(pos)
        direction = Vector(target) - Vector(pos)
        lobj.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()
        return lobj

    add_light("KeyLight", "AREA", 180.0, (2.2, -2.6, 2.8), (0.0, 0.0, 1.1), size=2.2, color=(1.0, 0.98, 0.96))
    add_light("FillLight", "AREA", 70.0, (-2.6, -2.0, 1.6), (0.0, 0.0, 1.0), size=3.0, color=(0.90, 0.94, 1.0))
    add_light("RimLight", "AREA", 95.0, (0.0, 2.8, 2.4), (0.0, 0.0, 1.2), size=2.0, color=(0.96, 0.98, 1.0))

    cam_data = bpy.data.cameras.new("RefCam")
    cam_obj = bpy.data.objects.new("RefCam", cam_data)
    bpy.context.collection.objects.link(cam_obj)
    scene.camera = cam_obj
    return scene, cam_obj

def aim_cam(cam_obj, pos, target, lens=50.0):
    cam_obj.data.lens = lens
    cam_obj.location = Vector(pos)
    direction = Vector(target) - Vector(pos)
    cam_obj.rotation_euler = direction.to_track_quat("-Z", "Y").to_euler()

def render_model(tag, glb_path):
    scene, cam = setup_scene()
    bpy.ops.import_scene.gltf(filepath=glb_path)
    # Force REST pose (true T-Pose / bind pose without embedded Running animation offset!)
    for obj in bpy.context.scene.objects:
        if obj.type == "ARMATURE":
            obj.data.pose_position = "REST"
    bpy.context.view_layer.update()
    # Compute combined world bbox of imported meshes in REST pose
    depsgraph = bpy.context.evaluated_depsgraph_get()
    min_v = Vector((1e9, 1e9, 1e9))
    max_v = Vector((-1e9, -1e9, -1e9))
    for obj in bpy.context.scene.objects:
        if obj.type == "MESH":
            eval_obj = obj.evaluated_get(depsgraph)
            mesh = eval_obj.to_mesh()
            for v in mesh.vertices:
                wc = eval_obj.matrix_world @ v.co
                min_v.x = min(min_v.x, wc.x); min_v.y = min(min_v.y, wc.y); min_v.z = min(min_v.z, wc.z)
                max_v.x = max(max_v.x, wc.x); max_v.y = max(max_v.y, wc.y); max_v.z = max(max_v.z, wc.z)
            eval_obj.to_mesh_clear()
    center = (min_v + max_v) * 0.5
    h = max(max_v.z - min_v.z, 0.5)
    # Blender glTF importer maps glTF +Y up -> Blender +Z up, glTF +Z front -> Blender -Y front
    views = [
        ("front_tpose", (center.x, center.y - h * 1.55, min_v.z + h * 0.52), (center.x, center.y, min_v.z + h * 0.50), 50.0),
        ("back_tpose", (center.x, center.y + h * 1.55, min_v.z + h * 0.52), (center.x, center.y, min_v.z + h * 0.50), 50.0),
        ("left_tpose", (center.x + h * 1.55, center.y, min_v.z + h * 0.52), (center.x, center.y, min_v.z + h * 0.50), 50.0),
        ("face_closeup", (center.x, center.y - h * 0.36, min_v.z + h * 0.905), (center.x, center.y, min_v.z + h * 0.895), 75.0),
        ("face_34", (center.x - h * 0.22, center.y - h * 0.34, min_v.z + h * 0.905), (center.x, center.y, min_v.z + h * 0.895), 72.0),
    ]
    print(f"[{tag}] Blender world bbox: min={tuple(round(x,3) for x in min_v)} max={tuple(round(x,3) for x in max_v)} h={h:.3f}m")
    for vname, pos, tgt, lens in views:
        aim_cam(cam, pos, tgt, lens)
        out_p = os.path.join(OUT_DIR, f"blender_{tag}_{vname}.png")
        scene.render.filepath = out_p
        bpy.ops.render.render(write_still=True)
        print(f"  Rendered {out_p}")

if __name__ == "__main__":
    for tag, p in MODELS:
        render_model(tag, p)
    print("BLENDER_REFERENCE_RENDER_OK")
