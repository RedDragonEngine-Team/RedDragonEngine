#!/usr/bin/env python3
"""
WS05, WS09 & WS10 — Controlled glTF Import & Rendering Fidelity Capture Suite
Captures exact side-by-side 1080p Vulkan frames of:
  B. RedDragonEngine Original glTF PBR (no texture edits, no anime shader) — T-Pose & Idle
  C. RedDragonEngine Original glTF PBR (neutral overcast lighting)
  D. RedDragonEngine Original glTF PBR (daylight)
  E. RedDragonEngine Original glTF textures + StylizedAnime shading
  F. RedDragonEngine Anime Cinematic
  G. Previous protagonist 51-P2 (Salvo_Ironclad.glb)
  H. New protagonist Meshy 7.5 (Salvo_Meshy75.glb)
  + WS09 Skinning fidelity (Unskinned vs BindPose vs Native Walk/Run vs Retargeted Idle)
"""
import json, os, re, subprocess, sys
from PIL import Image, ImageDraw

EXE = r"D:\rde-m42-target\release\engine-runtime.exe"
STAND = r"D:\rde-m51-evidence\STANDALONE\MetallariVsTruzzi"
SCENE = os.path.join(STAND, "game.scene.json")
EV_DIR = r"D:\rde-m51p3-evidence"
VIEWS_DIR = os.path.join(EV_DIR, "views")
COMP_DIR = os.path.join(EV_DIR, "comparison")
REF_DIR = os.path.join(EV_DIR, "reference_blender")

for d in (VIEWS_DIR, COMP_DIR):
    os.makedirs(d, exist_ok=True)

NEW_MODEL = "Content/Characters/Salvo_M75/Salvo_Meshy75.glb"
OLD_MODEL = "Content/Characters/Salvo/Salvo_Ironclad.glb"

def write_view(name, pos, target, fov=42.0):
    p = os.path.join(VIEWS_DIR, f"{name}.json")
    with open(p, "w", encoding="utf-8") as f:
        json.dump({"position": pos, "target": target, "fov": fov, "soak_seconds": 0}, f)
    return p

def run_capture(view_path, out_png, extra_env=None):
    env = os.environ.copy()
    env["RDE_RUNTIME_CAPTURE"] = "1"
    env["RDE_SKIP_MAIN_MENU"] = "1"
    env["RDE_CAPTURE_HIDE_UI"] = "1"
    if extra_env:
        env.update({k: str(v) for k, v in extra_env.items()})
    res = subprocess.run([EXE, "--capture", view_path, out_png, SCENE], env=env, capture_output=True, text=True)
    if res.returncode != 0:
        print(f"ERROR capturing {out_png} (rc={res.returncode}):\n{res.stderr[-600:]}")
        sys.exit(res.returncode)
    gpu_ms, draws, tris = None, None, None
    for ln in res.stdout.splitlines():
        m = re.search(r"Standalone capture on .*: (\d+) draw calls, (\d+) triangles, ([0-9.]+) ms GPU", ln)
        if m:
            draws, tris, gpu_ms = int(m.group(1)), int(m.group(2)), float(m.group(3))
    print(f"  {os.path.basename(out_png)} | draws={draws} tris={tris} gpu_ms={gpu_ms}")
    return {"file": os.path.basename(out_png), "draws": draws, "triangles": tris, "gpu_ms": gpu_ms}

def make_strip(title, items, out_path, cell_w=640, cell_h=640):
    cols = len(items)
    canvas = Image.new("RGB", (cols * cell_w, cell_h + 44), (16, 18, 24))
    draw = ImageDraw.Draw(canvas)
    draw.text((12, 10), title, fill=(0, 212, 255))
    for i, (label, path) in enumerate(items):
        if not os.path.isfile(path):
            continue
        im = Image.open(path).convert("RGB")
        # Center-crop square before resize
        w, h = im.size
        s = min(w, h)
        x0 = (w - s) // 2
        y0 = (h - s) // 2
        im = im.crop((x0, y0, x0 + s, y0 + s)).resize((cell_w, cell_h), Image.LANCZOS)
        canvas.paste(im, (i * cell_w, 44))
        draw.rectangle([i * cell_w + 6, 50, i * cell_w + cell_w - 6, 78], fill=(12, 14, 20))
        draw.text((i * cell_w + 14, 56), label, fill=(240, 244, 255))
    canvas.save(out_path)
    print(f"  Saved comparison strip: {out_path}")

def main():
    v_full = write_view("m75_full_front", [0.0, 1.38, 3.05], [0.0, 1.15, 0.0], fov=42.0)
    v_face = write_view("m75_face_close", [0.0, 1.91, 0.70], [0.0, 1.88, 0.0], fov=26.0)
    v_old_face = write_view("old_face_close", [0.0, 1.86, 0.70], [0.0, 1.83, 0.0], fov=26.0)

    metrics = []
    # B/C. RedDragonEngine Original glTF PBR (Neutral Overcast) — T-Pose & Face
    metrics.append(run_capture(v_full, os.path.join(COMP_DIR, "B_rde_orig_pbr_tpose_front.png"), {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": NEW_MODEL,
        "RDE_ORIGINAL_GLTF_MATERIAL": "1",
        "RDE_CAPTURE_BIND_POSE": "1",
        "RDE_LIGHTING_PRESET": "Anime Overcast",
    }))
    metrics.append(run_capture(v_face, os.path.join(COMP_DIR, "B_rde_orig_pbr_tpose_face.png"), {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": NEW_MODEL,
        "RDE_ORIGINAL_GLTF_MATERIAL": "1",
        "RDE_CAPTURE_BIND_POSE": "1",
        "RDE_LIGHTING_PRESET": "Anime Overcast",
    }))
    # WS09 Unskinned check (exact bind vertex buffer without skin matrices)
    metrics.append(run_capture(v_face, os.path.join(COMP_DIR, "WS09_unskinned_face.png"), {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": NEW_MODEL,
        "RDE_ORIGINAL_GLTF_MATERIAL": "1",
        "RDE_CAPTURE_BIND_POSE": "1",
        "RDE_CAPTURE_UNSKINNED": "1",
        "RDE_LIGHTING_PRESET": "Anime Overcast",
    }))
    # D. RedDragonEngine Original glTF PBR (Daylight, Retargeted Idle)
    metrics.append(run_capture(v_full, os.path.join(COMP_DIR, "D_rde_orig_pbr_daylight_idle.png"), {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": NEW_MODEL,
        "RDE_ORIGINAL_GLTF_MATERIAL": "1",
        "RDE_LIGHTING_PRESET": "Anime Daylight",
        "RDE_CAPTURE_STATE": "Idle",
        "RDE_CAPTURE_CLIP_TIME": "0.25",
    }))
    metrics.append(run_capture(v_face, os.path.join(COMP_DIR, "D_rde_orig_pbr_daylight_face.png"), {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": NEW_MODEL,
        "RDE_ORIGINAL_GLTF_MATERIAL": "1",
        "RDE_LIGHTING_PRESET": "Anime Daylight",
        "RDE_CAPTURE_BIND_POSE": "1",
    }))
    # E. RedDragonEngine Original glTF textures + StylizedAnime shading
    metrics.append(run_capture(v_face, os.path.join(COMP_DIR, "E_rde_orig_tex_stylized_anime_face.png"), {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": NEW_MODEL,
        "RDE_ORIGINAL_GLTF_MATERIAL": "1",
        "RDE_MATERIAL_SHADING_OVERRIDE": "StylizedAnime",
        "RDE_LIGHTING_PRESET": "Anime Daylight",
        "RDE_CAPTURE_BIND_POSE": "1",
    }))
    metrics.append(run_capture(v_full, os.path.join(COMP_DIR, "E_rde_orig_tex_stylized_anime_idle.png"), {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": NEW_MODEL,
        "RDE_ORIGINAL_GLTF_MATERIAL": "1",
        "RDE_MATERIAL_SHADING_OVERRIDE": "StylizedAnime",
        "RDE_LIGHTING_PRESET": "Anime Daylight",
        "RDE_CAPTURE_STATE": "Idle",
        "RDE_CAPTURE_CLIP_TIME": "0.25",
    }))
    # F. RedDragonEngine Anime Cinematic (Original glTF textures + StylizedAnime)
    metrics.append(run_capture(v_face, os.path.join(COMP_DIR, "F_rde_anime_cinematic_face.png"), {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": NEW_MODEL,
        "RDE_ORIGINAL_GLTF_MATERIAL": "1",
        "RDE_MATERIAL_SHADING_OVERRIDE": "StylizedAnime",
        "RDE_LIGHTING_PRESET": "Anime Cinematic",
        "RDE_CAPTURE_BIND_POSE": "1",
    }))
    # G. Previous Protagonist 51-P2 (Salvo_Ironclad.glb + palermo_anime_salvo_ironclad)
    metrics.append(run_capture(v_full, os.path.join(COMP_DIR, "G_prev_salvo_51p2_idle.png"), {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": OLD_MODEL,
        "RDE_LIGHTING_PRESET": "Anime Daylight",
        "RDE_CAPTURE_STATE": "Idle",
        "RDE_CAPTURE_CLIP_TIME": "0.25",
    }))
    metrics.append(run_capture(v_old_face, os.path.join(COMP_DIR, "G_prev_salvo_51p2_face.png"), {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": OLD_MODEL,
        "RDE_LIGHTING_PRESET": "Anime Daylight",
        "RDE_CAPTURE_BIND_POSE": "1",
    }))

    with open(os.path.join(COMP_DIR, "ws10_comparison_metrics.json"), "w", encoding="utf-8") as f:
        json.dump(metrics, f, indent=2)

    # Assemble side-by-side comparison strips!
    make_strip("WS10 Face Fidelity: Blender 5.3 glTF PBR vs RedDragonEngine PBR vs StylizedAnime vs Prev 51-P2", [
        ("A. Blender 5.3 PBR (Ref)", os.path.join(REF_DIR, "blender_new_meshy75_face_closeup.png")),
        ("B. RDE Orig glTF PBR (Overcast)", os.path.join(COMP_DIR, "B_rde_orig_pbr_tpose_face.png")),
        ("D. RDE Orig glTF PBR (Daylight)", os.path.join(COMP_DIR, "D_rde_orig_pbr_daylight_face.png")),
        ("E. RDE Orig Tex + StylizedAnime", os.path.join(COMP_DIR, "E_rde_orig_tex_stylized_anime_face.png")),
        ("G. Prev Salvo 51-P2", os.path.join(COMP_DIR, "G_prev_salvo_51p2_face.png")),
    ], os.path.join(COMP_DIR, "strip_ws10_face_comparison.png"), cell_w=480, cell_h=480)

    make_strip("WS10 Full Body: Blender 5.3 vs RDE Orig PBR (T-Pose/Idle) vs StylizedAnime vs Prev 51-P2", [
        ("A. Blender 5.3 T-Pose (Ref)", os.path.join(REF_DIR, "blender_new_meshy75_front_tpose.png")),
        ("B. RDE Orig PBR T-Pose", os.path.join(COMP_DIR, "B_rde_orig_pbr_tpose_front.png")),
        ("D. RDE Orig PBR Idle", os.path.join(COMP_DIR, "D_rde_orig_pbr_daylight_idle.png")),
        ("E. RDE StylizedAnime Idle", os.path.join(COMP_DIR, "E_rde_orig_tex_stylized_anime_idle.png")),
        ("G. Prev Salvo 51-P2 Idle", os.path.join(COMP_DIR, "G_prev_salvo_51p2_idle.png")),
    ], os.path.join(COMP_DIR, "strip_ws10_body_comparison.png"), cell_w=480, cell_h=480)

if __name__ == "__main__":
    main()
