#!/usr/bin/env python3
"""
M51-P2 Phase B & Phase C Automated Vulkan Capture & Preset Validator (WS06–WS20).
"""
import json, os, subprocess, sys

EXE = r"D:\rde-m42-target\release\engine-runtime.exe"
SCENE = r"D:\rde-m51-evidence\STANDALONE\MetallariVsTruzzi\game.scene.json"
VIEWS_DIR = r"D:\rde-m51p2-evidence\views"
SHOTS_DIR = r"D:\rde-m51p2-evidence\shots"
PRESETS_DIR = r"D:\rde-m51p2-evidence\shots\presets_ws20"

os.makedirs(VIEWS_DIR, exist_ok=True)
os.makedirs(SHOTS_DIR, exist_ok=True)
os.makedirs(PRESETS_DIR, exist_ok=True)

# Salvo stands at Piazza Noce center (0, 0.185, 0), height 1.80m -> head ~1.82..1.98m
VIEWS = {
    "face_front": {"position": [0.0, 1.86, 0.72], "target": [0.0, 1.83, 0.0], "fov": 27.0},
    "face_side": {"position": [0.58, 1.85, 0.42], "target": [0.0, 1.82, 0.02], "fov": 28.0},
    "eyes_closeup": {"position": [0.0, 1.86, 0.46], "target": [0.0, 1.845, 0.0], "fov": 22.0},
    "hair_closeup": {"position": [-0.36, 1.94, 0.68], "target": [0.0, 1.86, -0.02], "fov": 30.0},
    "full_front": {"position": [0.0, 1.25, 2.85], "target": [0.0, 1.05, 0.0], "fov": 43.0},
    "full_rear": {"position": [0.0, 1.28, -2.85], "target": [0.0, 1.05, 0.0], "fov": 43.0},
    "profile_left": {"position": [-2.65, 1.22, 0.15], "target": [0.0, 1.05, 0.0], "fov": 43.0},
    "profile_right": {"position": [2.65, 1.22, 0.15], "target": [0.0, 1.05, 0.0], "fov": 43.0},
    "jacket_mat": {"position": [0.22, 1.48, 1.15], "target": [0.0, 1.42, 0.0], "fov": 34.0},
    "pants_boots_mat": {"position": [0.25, 0.68, 1.65], "target": [0.0, 0.62, 0.0], "fov": 36.0},
    "hands_closeup": {"position": [-0.52, 1.12, 0.85], "target": [-0.26, 1.05, 0.05], "fov": 28.0},
}

for vname, vdata in VIEWS.items():
    with open(os.path.join(VIEWS_DIR, f"{vname}.json"), "w", encoding="utf-8") as f:
        json.dump(vdata, f)

def capture(view_name, out_path, preset="Anime Daylight", hide_ui=True, state=None, clip_time=None):
    env = os.environ.copy()
    env["RDE_RUNTIME_CAPTURE"] = "1"
    env["RDE_SKIP_MAIN_MENU"] = "1"
    env["RDE_LIGHTING_PRESET"] = preset
    if hide_ui:
        env["RDE_CAPTURE_HIDE_UI"] = "1"
    if state:
        env["RDE_CAPTURE_STATE"] = state
    if clip_time is not None:
        env["RDE_CAPTURE_CLIP_TIME"] = str(clip_time)
    vpath = os.path.join(VIEWS_DIR, f"{view_name}.json")
    res = subprocess.run([EXE, "--capture", vpath, out_path, SCENE], env=env, capture_output=True, text=True)
    gpu_line = [ln for ln in res.stdout.splitlines() if "Standalone capture on" in ln]
    print(f"[{preset}] {os.path.basename(out_path)} -> rc={res.returncode} | {gpu_line[-1] if gpu_line else 'done'}")
    if res.returncode != 0:
        print(res.stderr[-500:])
        sys.exit(res.returncode)

mode = sys.argv[1] if len(sys.argv) > 1 else "closeups"
if mode in ("closeups", "all"):
    capture("face_front", os.path.join(SHOTS_DIR, "02_face_improved.png"))
    capture("face_front", os.path.join(SHOTS_DIR, "03_face_front.png"))
    capture("face_side", os.path.join(SHOTS_DIR, "04_face_side.png"))
    capture("eyes_closeup", os.path.join(SHOTS_DIR, "05_eyes_closeup.png"))
    capture("hair_closeup", os.path.join(SHOTS_DIR, "06_hair_closeup.png"))
    capture("full_front", os.path.join(SHOTS_DIR, "10_character_front.png"))
    capture("full_rear", os.path.join(SHOTS_DIR, "11_character_rear.png"))
    capture("profile_left", os.path.join(SHOTS_DIR, "12_profile_left.png"))
    capture("profile_right", os.path.join(SHOTS_DIR, "13_profile_right.png"))
    capture("jacket_mat", os.path.join(SHOTS_DIR, "14_jacket_materials.png"))
    capture("pants_boots_mat", os.path.join(SHOTS_DIR, "15_pants_materials.png"))
    capture("hands_closeup", os.path.join(SHOTS_DIR, "16_hands_closeup.png"))

if mode in ("presets", "all"):
    PRESETS_11 = [
        ("Anime Daylight", "27_anime_daylight.png"),
        ("Anime Golden Hour", "preset_02_anime_golden_hour.png"),
        ("Anime Overcast", "preset_03_anime_overcast.png"),
        ("Anime Night", "28_anime_night.png"),
        ("Anime Urban Neon", "preset_05_anime_urban_neon.png"),
        ("Anime Rain", "preset_06_anime_rain.png"),
        ("Anime Concert", "29_anime_concert.png"),
        ("Anime Combat", "preset_08_anime_combat.png"),
        ("Anime Dialogue", "preset_09_anime_dialogue.png"),
        ("Anime Cinematic", "preset_10_anime_cinematic.png"),
        ("Anime Indoor", "preset_11_anime_indoor.png"),
    ]
    for pname, fname in PRESETS_11:
        out_p = os.path.join(SHOTS_DIR if fname[0].isdigit() else PRESETS_DIR, fname)
        capture("full_front", out_p, preset=pname, hide_ui=True)
