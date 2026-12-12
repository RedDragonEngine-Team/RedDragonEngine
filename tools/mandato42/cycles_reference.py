"""Independent linear emission and white furnace calibration, Blender 4.3 Cycles."""
import math
from pathlib import Path
import bpy

root = Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.samples = 128
sc.cycles.use_denoising = False
sc.cycles.use_adaptive_sampling = False
sc.cycles.max_bounces = 6
sc.render.threads_mode = 'FIXED'
sc.render.threads = 4
sc.render.resolution_x = 1920
sc.render.resolution_y = 1080
sc.render.resolution_percentage = 100
sc.render.image_settings.file_format = 'OPEN_EXR'
sc.render.image_settings.color_depth = '32'
sc.render.image_settings.color_mode = 'RGB'
sc.world = bpy.data.worlds.new("Calibration")
sc.world.use_nodes = True
background = sc.world.node_tree.nodes.get('Background')
background.inputs['Color'].default_value = (1, 1, 1, 1)
background.inputs['Strength'].default_value = 0.0
bpy.ops.object.camera_add(location=(0,-6,0), rotation=(math.pi/2,0,0))
sc.camera = bpy.context.object
sc.camera.data.sensor_fit = 'VERTICAL'
sc.camera.data.sensor_height = 24
sc.camera.data.lens = 12 / math.tan(math.radians(20))

def patch(i, y, value=None, metallic=0):
    bpy.ops.mesh.primitive_cube_add(size=1, location=((i-2.5)*1.1,0,y))
    obj = bpy.context.object
    mat = bpy.data.materials.new('patch')
    mat.use_nodes = True
    nodes = mat.node_tree.nodes
    if value is not None:
        emission = nodes.new('ShaderNodeEmission')
        emission.inputs['Strength'].default_value = value
        mat.node_tree.links.new(emission.outputs[0], nodes.get('Material Output').inputs[0])
    else:
        shader = nodes.get('Principled BSDF')
        shader.inputs['Base Color'].default_value = (1,1,1,1)
        shader.inputs['Roughness'].default_value = i / 5
        shader.inputs['Metallic'].default_value = metallic
    obj.data.materials.append(mat)
    return obj

cubes = [patch(i,0,v) for i,v in enumerate((0.18,1,4,16,64,256))]
sc.render.filepath = str(root / 'cycles_emission.exr')
bpy.ops.render.render(write_still=True)
for obj in cubes:
    bpy.data.objects.remove(obj, do_unlink=True)
background.inputs['Strength'].default_value = 1.0
for j in range(3):
    for i in range(6):
        patch(i, (1-j)*1.1, metallic=j/2)
sc.render.filepath = str(root / 'cycles_furnace.exr')
bpy.ops.render.render(write_still=True)
