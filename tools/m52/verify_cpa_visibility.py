#!/usr/bin/env python3
r"""
MANDATO 52 CP-A Verification (`WS05`, `WS06`, `WS11`, `WS38`):
1. Syncs M52 Standalone (`D:\rde-m52-evidence\STANDALONE\MetallariVsTruzzi`).
2. Captures Piazza Noce gameplay spawn (proving Lorenzo spawns UNARMED without guitar on back/hands,
   HUD displays 'Lorenzo', and Explorer Guitar sits in Piazza Noce as world pickup near Dario).
3. Captures Piazza Noce population panoramic view showing Truzzo, Truzzo 2, Nicolò, Dario & Civilians visible in 3D!
4. Captures individual close-ups of all 5 new Meshy NPC models using RDE_PROTAGONIST_MODEL_OVERRIDE
   to verify material fidelity & geometry integrity (`WS05`).
"""
import json, os, re, subprocess, sys
from pathlib import Path

EXE = r"D:\rde-m52-evidence\STANDALONE\MetallariVsTruzzi\MetallariVsTruzzi.exe"
STAND = Path(r"D:\rde-m52-evidence\STANDALONE\MetallariVsTruzzi")
SCENE = str(STAND / "game.scene.json")
EVID = Path(r"D:\rde-m52-evidence")
VIEWS = EVID / "views"
CHARS = EVID / "characters"
SHOTS = EVID / "shots"
for d in (VIEWS, CHARS, SHOTS):
    d.mkdir(parents=True, exist_ok=True)

def write_view(name, pos, target, fov=45.0):
    p = VIEWS / f"{name}.json"
    p.write_text(json.dumps({"position": pos, "target": target, "fov": fov, "soak_seconds": 0}), encoding="utf-8")
    return str(p)

def cap(view, out_png, extra=None):
    env = os.environ.copy()
    env["RDE_RUNTIME_CAPTURE"] = "1"
    env["RDE_SKIP_MAIN_MENU"] = "1"
    if extra:
        env.update({k: str(v) for k, v in extra.items()})
    res = subprocess.run([EXE, "--capture", view, str(out_png), SCENE], env=env, capture_output=True, text=True)
    if res.returncode != 0:
        print(f"CAPTURE ERROR ({out_png}):\n{res.stderr[-800:]}")
        sys.exit(res.returncode)
    info = ""
    for ln in res.stdout.splitlines():
        if "Standalone capture" in ln or "SkeletalNpcFleet" in ln or "UnifiedSession" in ln:
            info += " | " + ln.strip()
    print(f"  OK: {Path(out_png).name}{info[:180]}")

subprocess.run(["powershell", "-ExecutionPolicy", "Bypass", "-File", r"C:\Users\Marco\RedDragonEngine\tools\m52\sync_standalone.ps1"], check=True)

# Note: Piazza Noce PlayerStart is around [-2.2, 0.85, 19.6] depending on game.scene.json; wait let's read PlayerStart from game.scene.json!
sc = json.loads((STAND / "game.scene.json").read_text(encoding="utf-8"))
ps_pos = [0.0, 0.0, 0.0]
for ent in sc.get("entities", {}).values():
    if ent.get("class_name") == "PlayerStart" or "PlayerStart" in ent.get("tags", []):
        p = ent["transform"]["position"]
        ps_pos = [p[0], max(0.0, p[1] - 0.9), p[2]]
        break
print(f"Detected PlayerStart ground origin: {ps_pos}")

px, py, pz = ps_pos
v_unarmed = write_view("cpa_lorenzo_unarmed", [px + 0.5, py + 1.55, pz + 3.1], [px, py + 1.15, pz], 45.0)
v_piazza_overview = write_view("cpa_piazza_population", [px + 2.5, py + 5.2, pz + 4.8], [px + 0.2, py + 1.0, pz - 11.5], 54.0)
v_piazza_low = write_view("cpa_truzzi_nicolo_lineup", [px - 1.5, py + 1.85, pz - 4.2], [px + 0.3, py + 1.15, pz - 14.5], 48.0)
v_guitar_pickup = write_view("cpa_guitar_dario_spot", [px + 1.8, py + 1.75, pz - 0.8], [px + 4.1, py + 0.85, pz - 4.3], 45.0)

cap(v_unarmed, SHOTS / "cpa_01_lorenzo_unarmed_hud.png", {})
cap(v_piazza_overview, SHOTS / "cpa_02_piazza_noce_population.png", {"RDE_CAPTURE_HIDE_UI": "1"})
cap(v_piazza_low, SHOTS / "cpa_03_truzzi_and_nicolo_visible.png", {"RDE_CAPTURE_HIDE_UI": "1"})
cap(v_guitar_pickup, SHOTS / "cpa_04_guitar_pickup_and_dario.png", {"RDE_CAPTURE_HIDE_UI": "1"})

# Verify each of the 6 characters individually (WS05)
v_solo = write_view("cpa_char_solo", [px + 0.25, py + 1.38, pz + 2.65], [px, py + 1.02, pz], 42.0)
models = [
    ("01_lorenzo", "Content/Characters/Lorenzo/Lorenzo_Meshy75.glb"),
    ("02_persona_civilian", "Content/Characters/Civilians/Persona_Civilian.glb"),
    ("03_metalhead_friend", "Content/Characters/Metalheads/Metalhead_Friend.glb"),
    ("04_truzzo_01", "Content/Characters/Truzzi/Truzzo_01.glb"),
    ("05_truzzo_02", "Content/Characters/Truzzi/Truzzo_02.glb"),
    ("06_nicolo_boss", "Content/Characters/Nicolo/Nicolo_Boss.glb"),
]
for slug, mpath in models:
    cap(v_solo, CHARS / f"{slug}_front.png", {
        "RDE_PROTAGONIST_MODEL_OVERRIDE": mpath,
        "RDE_CAPTURE_HIDE_UI": "1",
        "RDE_CAPTURE_STATE": "Idle",
        "RDE_CAPTURE_CLIP_TIME": "0.25",
    })
print("CP-A VERIFICATION CAPTURES COMPLETE!")
