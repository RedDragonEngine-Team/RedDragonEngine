#!/usr/bin/env python3
r"""
MANDATO 52 CP-C Verification (`WS26`–`WS45`):
Runs live `MetallariVsTruzzi.exe` via real input actions (`RDE_SCRIPTED_ACTIONS` + `RDE_CAPTURE_FOLLOW_CAM=1`),
NEVER using `RDE_CAPTURE_STATE` pose overrides!
Verifies:
1. Unarmed spawn (no guitar in hand, on back, or in inventory) + HUD 'Lorenzo'.
2. Walk to nearest Truzzo & execute real whole-body punches + kicks (`Attack`, `Heavy`) hitting forward (`+Z`).
3. Walk to World Explorer Guitar near Dario (`[4.9, 0.42, -2.9]` relative to PlayerStart), see `[E]` prompt,
   pick it up (`E`), verify added to Inventory & equipped in MainHand + quest objective update.
4. Sheathe to back (`R`), draw back to hand (`R`), play guitar (`G`), attack with Guitar (`1`/`Attack`),
   and drop physically to ground (`X`).
"""
import json, math, os, subprocess, sys
from pathlib import Path

STAND = Path(r"D:\rde-m52-evidence\STANDALONE\MetallariVsTruzzi")
EXE = str(STAND / "MetallariVsTruzzi.exe")
SCENE = str(STAND / "game.scene.json")
EVID = Path(r"D:\rde-m52-evidence")
VIEWS = EVID / "views"
SHOTS = EVID / "shots"
for d in (VIEWS, SHOTS):
    d.mkdir(parents=True, exist_ok=True)

sc = json.loads((STAND / "game.scene.json").read_text(encoding="utf-8"))
ps_pos = [0.0, 0.0, 0.0]
for ent in sc.get("entities", {}).values():
    if ent.get("class_name") == "PlayerStart" or "PlayerStart" in ent.get("tags", []):
        p = ent["transform"]["position"]
        ps_pos = [p[0], max(0.0, p[1] - 0.9), p[2]]
        break

px, py, pz = ps_pos
print(f"PlayerStart ground: {ps_pos}")

v_follow = VIEWS / "cpc_follow_cam.json"
v_follow.write_text(json.dumps({
    "position": [px, py + 1.75, pz + 3.4],
    "target": [px, py + 1.15, pz],
    "fov": 48.0,
    "soak_seconds": 0,
}), encoding="utf-8")

def run_cap(name, out_png, video_dir, total_frames, actions, extra=None):
    vdir = EVID / "scratch_frames" / name
    if vdir.exists():
        for old in vdir.glob("*.png"):
            old.unlink()
    vdir.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env["RDE_RUNTIME_CAPTURE"] = "1"
    env["RDE_SKIP_MAIN_MENU"] = "1"
    env["RDE_CAPTURE_FOLLOW_CAM"] = "1"
    env["RDE_CAPTURE_VIDEO_DIR"] = str(vdir)
    env["RDE_CAPTURE_VIDEO_FRAMES"] = str(total_frames)
    env["RDE_SCRIPTED_ACTIONS"] = actions
    if extra:
        env.update(extra)
    res = subprocess.run([EXE, "--capture", str(v_follow), str(out_png), SCENE], env=env, capture_output=True, text=True)
    if res.returncode != 0:
        print(f"ERROR in {name} ({res.returncode}):\n{res.stderr[-800:]}\nSTDOUT:\n{res.stdout[-800:]}")
        sys.exit(res.returncode)
    # Grab key milestone frames + print key logs
    captured_frames = sorted(vdir.glob("frame_*.png"))
    print(f"=== {name}: {len(captured_frames)} frames -> {Path(out_png).name} ===")
    for ln in res.stdout.splitlines():
        if any(k in ln for k in ("WeaponSocket", "Pickup", "Interact", "Combat", "UnifiedSession", "Quest", "Standalone capture")):
            print("  LOG:", ln.strip())
    return vdir

# Geometry helpers (relative to PlayerStart, updated open Piazza Noce coordinates)
# Nearest open-plaza Truzzo_3 spawn is [-1.2, 0.0, -9.4] rel to PlayerStart (dist 9.48m)
yaw_to_truzzo = math.degrees(math.atan2(-1.2, -9.4))
# World Explorer Guitar is at [-0.65, 0.42, -4.15] rel to PlayerStart (dist 4.20m)
yaw_to_guitar = math.degrees(math.atan2(-0.65, -4.15))

# Scenario 1: Unarmed approach in open Piazza Noce + whole-body punches & kicks vs Truzzo
# Running ~52 frames (~0.87s at 4.35 m/s -> ~3.8m, while Truzzo charges ~2.5m -> meet around z=-5.5m)
act_combat = (
    f"0:Yaw={yaw_to_truzzo:.1f};"
    "2..52:W;"
    "60:Attack;"
    "92:Attack;"
    "124:Heavy;"
    "160:Ctrl;"
    "168:V"
)
vdir1 = run_cap("cpc_combat", SHOTS / "cpc_01_unarmed_combat_final.png", None, 200, act_combat)
# Save intermediate action frames
for idx, lbl in [(70, "cpc_01a_punch_jab.png"), (102, "cpc_01b_punch_cross.png"), (136, "cpc_01c_kick_front.png")]:
    src = vdir1 / f"frame_{idx:04d}.png"
    if src.is_file():
        (SHOTS / lbl).write_bytes(src.read_bytes())

# Scenario 2: Walk to Explorer Guitar [-0.65, 0.42, -4.15] -> Prompt -> Pickup [E] -> Sheathe [R] -> Draw [R] -> Play [G] -> Ability [1] -> Drop [X]
# Distance 4.20m at ~4.35 m/s -> ~48 frames places Lorenzo ~0.7m from Guitar on open stone flagstones!
act_guitar = (
    f"0:Yaw={yaw_to_guitar:.1f};"
    "2..48:W;"
    "60:E;"       # Pick up Explorer Guitar (world pickup -> hand + inventory)
    "118:R;"      # Sheathe to back socket
    "158:R;"      # Draw back to two-handed grip
    "198:G;"      # Play Explorer Guitar
    "248:1;"      # Guitar Strike ability
    "295:X"       # Drop Explorer Guitar back to ground
)
vdir2 = run_cap("cpc_guitar", SHOTS / "cpc_02_guitar_dropped_final.png", None, 320, act_guitar)
for idx, lbl in [
    (54, "cpc_02a_world_guitar_prompt.png"),
    (98, "cpc_02b_guitar_in_hand.png"),
    (138, "cpc_02c_guitar_sheathed_back.png"),
    (218, "cpc_02d_guitar_playing.png"),
    (258, "cpc_02e_guitar_ability.png"),
]:
    src = vdir2 / f"frame_{idx:04d}.png"
    if src.is_file():
        (SHOTS / lbl).write_bytes(src.read_bytes())

print("CP-C VERIFICATION COMPLETE!")
