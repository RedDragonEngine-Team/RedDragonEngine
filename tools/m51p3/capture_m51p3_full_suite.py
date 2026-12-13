#!/usr/bin/env python3
"""
M51-P3 Master Evidence Capture, Portrait Regeneration, RTX 3060 Benchmark & Continuous Gameplay Video Suite
Covers WS10 (updated PBR), WS19 (11 presets), WS20 (5 HUD portraits), WS22-WS24 (combat/guitar/abilities),
WS28 (old vs new RTX 3060 benchmark), WS30 (continuous gameplay video), and WS31 (22+ comparative shots).
"""
import json, os, re, shutil, subprocess, sys, time
import numpy as np
from PIL import Image, ImageDraw

EXE = r"D:\rde-m42-target\release\engine-runtime.exe"
PROJ = r"C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi"
STAND = r"D:\rde-m51-evidence\STANDALONE\MetallariVsTruzzi"
SCENE = os.path.join(STAND, "game.scene.json")
EV_DIR = r"D:\rde-m51p3-evidence"
VIEWS_DIR = os.path.join(EV_DIR, "views")
SHOTS_DIR = os.path.join(EV_DIR, "shots")
PRESETS_DIR = os.path.join(EV_DIR, "shots", "presets_ws19")
VIDEOS_DIR = os.path.join(EV_DIR, "videos")
BENCH_DIR = os.path.join(EV_DIR, "bench")
COMP_DIR = os.path.join(EV_DIR, "comparison")

for d in (VIEWS_DIR, SHOTS_DIR, PRESETS_DIR, VIDEOS_DIR, BENCH_DIR, COMP_DIR):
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
    if extra_env:
        env.update({k: str(v) for k, v in extra_env.items()})
    t0 = time.perf_counter()
    res = subprocess.run([EXE, "--capture", view_path, out_png, SCENE], env=env, capture_output=True, text=True)
    wall_s = time.perf_counter() - t0
    if res.returncode != 0:
        print(f"ERROR capturing {out_png} (rc={res.returncode}):\n{res.stderr[-600:]}")
        sys.exit(res.returncode)
    gpu_ms, draws, tris = None, None, None
    for ln in res.stdout.splitlines():
        m = re.search(r"Standalone capture on .*: (\d+) draw calls, (\d+) triangles, ([0-9.]+) ms GPU", ln)
        if m:
            draws, tris, gpu_ms = int(m.group(1)), int(m.group(2)), float(m.group(3))
    print(f"  {os.path.basename(out_png)} | draws={draws} tris={tris} gpu_ms={gpu_ms} wall={wall_s:.2f}s")
    return {"file": os.path.basename(out_png), "draws": draws, "triangles": tris, "gpu_ms": gpu_ms, "wall_s": round(wall_s, 3)}

def stylize_metal_anime_portrait(src_png, out_png, accent_rgb):
    im = Image.open(src_png).convert("RGBA")
    w, h = im.size
    side = int(min(w, h) * 0.84)
    cx, cy = w // 2, int(h * 0.46)
    x0 = max(0, cx - side // 2)
    y0 = max(0, cy - side // 2)
    crop = im.crop((x0, y0, x0 + side, y0 + side)).resize((512, 512), Image.LANCZOS)
    arr = np.array(crop, dtype=np.float32)
    yy, xx = np.mgrid[0:512, 0:512]
    ax = np.abs(xx - 256.0) / 244.0
    ay = np.abs(yy - 256.0) / 244.0
    oct_d = np.maximum(np.maximum(ax, ay), (ax + ay) * 0.73)
    alpha = np.clip((1.02 - oct_d) * 32.0, 0.0, 1.0) * 255.0
    vig = np.clip(1.0 - np.maximum(oct_d - 0.72, 0.0) * 1.5, 0.28, 1.0)
    for c in range(3):
        arr[:, :, c] = arr[:, :, c] * vig + accent_rgb[c] * (1.0 - vig) * 0.35
    arr[:, :, 3] = alpha
    out_im = Image.fromarray(np.clip(arr, 0, 255).astype(np.uint8), mode="RGBA")
    draw = ImageDraw.Draw(out_im)
    poly = [(84, 14), (428, 14), (498, 84), (498, 428), (428, 498), (84, 498), (14, 428), (14, 84)]
    draw.polygon(poly, outline=(accent_rgb[0], accent_rgb[1], accent_rgb[2], 245), width=5)
    out_im.save(out_png)

def phase_portraits():
    print("=== WS20: Regenerating 5 Metal Anime HUD Portraits from New Meshy 7.5 8K Face ===")
    pv = write_view("m75_portrait_cam", [0.0, 1.91, 0.68], [0.0, 1.88, 0.0], fov=26.0)
    specs = [
        ("neutral", "Neutral", "Anime Daylight", (0, 212, 255)),
        ("combat", "Angry", "Anime Combat", (255, 58, 92)),
        ("hurt", "Hurt", "Anime Sunset", (255, 42, 42)),
        ("ultimate", "Shouting", "Anime Concert", (196, 68, 255)),
        ("dialogue", "Determined", "Anime Dialogue", (255, 196, 64)),
    ]
    proj_icons = os.path.join(PROJ, "Content", "UI", "Icons")
    stand_icons = os.path.join(STAND, "Content", "UI", "Icons")
    ev_portraits = os.path.join(EV_DIR, "textures", "portraits")
    for d in (proj_icons, stand_icons, ev_portraits):
        os.makedirs(d, exist_ok=True)
    for key, expr, preset, accent in specs:
        raw_p = os.path.join(ev_portraits, f"raw_m75_portrait_{key}.png")
        run_capture(pv, raw_p, {
            "RDE_CAPTURE_HIDE_UI": "1",
            "RDE_LIGHTING_PRESET": preset,
            "RDE_CAPTURE_EXPRESSION": expr,
            "RDE_CAPTURE_BIND_POSE": "1",
        })
        fname = f"portrait_salvo_{key}.png"
        for out_dir in (proj_icons, stand_icons, ev_portraits):
            stylize_metal_anime_portrait(raw_p, os.path.join(out_dir, fname), accent)

def phase_shots():
    print("=== WS19 & WS31: Capturing All Mandatory New Salvo Meshy 7.5 Shots + 11 Anime Presets ===")
    v_front = write_view("m75_s_front", [0.0, 1.38, 2.95], [0.0, 1.12, 0.0], fov=42.0)
    v_back = write_view("m75_s_back", [0.40, 1.38, -2.65], [0.0, 1.14, 0.0], fov=42.0)
    v_left = write_view("m75_s_left", [2.75, 1.35, 0.15], [0.0, 1.12, 0.0], fov=42.0)
    v_right = write_view("m75_s_right", [-2.75, 1.35, 0.15], [0.0, 1.12, 0.0], fov=42.0)
    v_face = write_view("m75_s_face", [0.0, 1.91, 0.68], [0.0, 1.88, 0.0], fov=26.0)
    v_eyes = write_view("m75_s_eyes", [0.0, 1.93, 0.44], [0.0, 1.92, 0.0], fov=22.0)
    v_hair = write_view("m75_s_hair", [0.42, 1.95, 0.66], [0.0, 1.90, 0.0], fov=28.0)
    v_hands = write_view("m75_s_hands", [0.65, 1.48, 0.85], [0.55, 1.44, 0.0], fov=30.0)
    v_jacket = write_view("m75_s_jacket", [0.15, 1.56, 1.05], [0.0, 1.48, 0.0], fov=32.0)
    v_pants = write_view("m75_s_pants", [0.20, 0.82, 1.45], [0.0, 0.72, 0.0], fov=36.0)
    v_action = write_view("m75_s_action", [1.35, 1.32, 2.65], [0.0, 1.08, 0.05], fov=45.0)
    v_hud = write_view("m75_s_hud", [0.42, 1.45, 3.05], [0.0, 1.12, 0.0], fov=45.0)

    shots = [
        ("01_front_idle.png", v_front, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_STATE": "Idle", "RDE_CAPTURE_CLIP_TIME": "0.25"}),
        ("02_rear_holstered.png", v_back, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_WEAPON_STATE": "holstered", "RDE_CAPTURE_STATE": "Idle", "RDE_CAPTURE_CLIP_TIME": "0.25"}),
        ("03_left_profile.png", v_left, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_STATE": "Idle", "RDE_CAPTURE_CLIP_TIME": "0.25"}),
        ("04_right_profile.png", v_right, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_STATE": "Idle", "RDE_CAPTURE_CLIP_TIME": "0.25"}),
        ("05_face_closeup.png", v_face, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_BIND_POSE": "1"}),
        ("06_eyes_closeup.png", v_eyes, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_BIND_POSE": "1"}),
        ("07_hair_closeup.png", v_hair, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_BIND_POSE": "1"}),
        ("08_hands_tpose_closeup.png", v_hands, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_BIND_POSE": "1"}),
        ("09_jacket_chain_detail.png", v_jacket, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_BIND_POSE": "1"}),
        ("10_pants_boots_detail.png", v_pants, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_BIND_POSE": "1"}),
        ("11_tpose_bind.png", v_front, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_BIND_POSE": "1"}),
        ("12_walk_native.png", v_action, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_STATE": "Walk", "RDE_CAPTURE_CLIP_TIME": "0.35"}),
        ("13_run_native.png", v_action, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_STATE": "Run", "RDE_CAPTURE_CLIP_TIME": "0.40"}),
        ("14_punch_hook.png", v_action, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_WEAPON_STATE": "holstered", "RDE_CAPTURE_STATE": "PunchHookRight", "RDE_CAPTURE_CLIP_TIME": "0.44"}),
        ("15_kick_flying.png", v_action, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_WEAPON_STATE": "holstered", "RDE_CAPTURE_STATE": "KickFlying", "RDE_CAPTURE_CLIP_TIME": "0.48"}),
        ("16_guitar_equipped_ik.png", v_action, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_WEAPON_STATE": "equipped", "RDE_CAPTURE_STATE": "Idle", "RDE_CAPTURE_CLIP_TIME": "0.25"}),
        ("17_guitar_attack_slash.png", v_action, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_WEAPON_STATE": "equipped", "RDE_CAPTURE_STATE": "GuitarHeavySlash", "RDE_CAPTURE_CLIP_TIME": "0.46"}),
        ("18_guitar_playing_concert.png", v_action, {"RDE_CAPTURE_HIDE_UI": "1", "RDE_CAPTURE_WEAPON_STATE": "playing", "RDE_CAPTURE_STATE": "GuitarPlaying", "RDE_CAPTURE_CLIP_TIME": "0.35", "RDE_LIGHTING_PRESET": "Anime Concert"}),
        ("19_hud_new_meshy75_portrait.png", v_hud, {"RDE_LIGHTING_PRESET": "Anime Daylight", "RDE_CAPTURE_WEAPON_STATE": "equipped"}),
    ]
    for fn, vp, env in shots:
        run_capture(vp, os.path.join(SHOTS_DIR, fn), env)

    # All 11 Anime Lighting Presets (`WS19`)
    presets = [
        "Anime Daylight", "Anime Golden Hour", "Anime Overcast", "Anime Night",
        "Anime Urban Neon", "Anime Rain", "Anime Concert", "Anime Combat",
        "Anime Dialogue", "Anime Cinematic", "Anime Indoor",
    ]
    preset_metrics = []
    for idx, pr in enumerate(presets, 1):
        slug = pr.lower().replace(" ", "_")
        m = run_capture(v_front, os.path.join(PRESETS_DIR, f"preset_{idx:02d}_{slug}.png"), {
            "RDE_CAPTURE_HIDE_UI": "1",
            "RDE_LIGHTING_PRESET": pr,
            "RDE_CAPTURE_STATE": "Idle",
            "RDE_CAPTURE_CLIP_TIME": "0.25",
        })
        m["preset"] = pr
        preset_metrics.append(m)
    with open(os.path.join(BENCH_DIR, "ws19_11_presets_metrics.json"), "w", encoding="utf-8") as f:
        json.dump(preset_metrics, f, indent=2)

def phase_bench():
    print("=== WS28: RTX 3060 Performance Comparison (Old Salvo vs New Meshy 7.5 Salvo, 1080p) ===")
    v_game = write_view("m75_bench_v", [0.45, 1.55, 3.20], [0.0, 1.10, 0.0], fov=45.0)
    results = {}
    for label, model in [("old_salvo_51p2", OLD_MODEL), ("new_salvo_meshy75", NEW_MODEL)]:
        gpu_samples = []
        draws, tris = None, None
        for run_i in range(5):
            out_p = os.path.join(BENCH_DIR, f"bench_{label}_{run_i}.png")
            m = run_capture(v_game, out_p, {
                "RDE_PROTAGONIST_MODEL_OVERRIDE": model,
                "RDE_LIGHTING_PRESET": "Anime Daylight",
                "RDE_CAPTURE_STATE": "Idle",
                "RDE_CAPTURE_CLIP_TIME": "0.25",
            })
            if m["gpu_ms"] is not None:
                gpu_samples.append(m["gpu_ms"])
            draws, tris = m["draws"], m["triangles"]
        arr = np.array(gpu_samples, dtype=np.float64)
        results[label] = {
            "model": model,
            "draw_calls": draws,
            "scene_triangles": tris,
            "samples_gpu_ms": [round(float(x), 2) for x in arr],
            "mean_gpu_ms": round(float(arr.mean()), 2),
            "p95_gpu_ms": round(float(np.percentile(arr, 95)), 2),
            "p99_gpu_ms": round(float(np.percentile(arr, 99)), 2),
            "equiv_gpu_fps_mean": round(1000.0 / max(float(arr.mean()), 0.1), 2),
            "equiv_gpu_fps_1pct_low": round(1000.0 / max(float(np.percentile(arr, 99)), 0.1), 2),
        }
    with open(os.path.join(BENCH_DIR, "ws28_old_vs_new_rtx3060_benchmark.json"), "w", encoding="utf-8") as f:
        json.dump(results, f, indent=2)
    print("WS28 Benchmark:", json.dumps(results, indent=2))

def encode_frames_to_mp4(frames_dir, out_mp4, fps=30):
    frames = sorted([os.path.join(frames_dir, f) for f in os.listdir(frames_dir) if f.endswith(".png")])
    ffmpeg_bin = shutil.which("ffmpeg")
    if not ffmpeg_bin:
        try:
            import imageio_ffmpeg
            ffmpeg_bin = imageio_ffmpeg.get_ffmpeg_exe()
        except Exception:
            ffmpeg_bin = None
    if ffmpeg_bin:
        subprocess.run([
            ffmpeg_bin, "-y", "-framerate", str(fps),
            "-i", os.path.join(frames_dir, "frame_%04d.png"),
            "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "20", out_mp4
        ], check=True, capture_output=True)
        return len(frames)
    import cv2
    im0 = cv2.imread(frames[0])
    h, w = im0.shape[:2]
    vw = cv2.VideoWriter(out_mp4, cv2.VideoWriter_fourcc(*"mp4v"), float(fps), (w, h))
    for fp in frames:
        vw.write(cv2.imread(fp))
    vw.release()
    return len(frames)

def phase_video():
    print("=== WS30: Recording Continuous Real Vulkan 1080p Gameplay Video (420 frames = 14s @ 30fps) ===")
    v_follow = write_view("m75_follow_v", [0.0, 1.68, 3.25], [0.0, 1.15, 0.0], fov=48.0)
    fdir = os.path.join(VIDEOS_DIR, "_frames_ws30")
    if os.path.isdir(fdir):
        shutil.rmtree(fdir)
    os.makedirs(fdir, exist_ok=True)
    # Full continuous sequence: Explore -> Walk -> Run/Sprint -> Jump -> Punches -> Kicks ->
    # Drop Guitar [X] -> Pickup [E] -> Draw [R] -> Guitar Combo -> Heavy Punch [1] -> Guitar Shockwave [2] ->
    # Scream of the Damned [3] -> Play Guitar [G] -> Drop [X] -> Pickup [E] -> QuickSave [F5] -> QuickLoad [F9]
    script = (
        "0..18:W;19..38:W+Shift;28:Space;40..50:D;"
        "54:Attack;68:Attack;82:C;96:C;"
        "112:X;128:E;154:R;176:Attack;192:Attack;208:Attack;"
        "226:1;246:2;266:3;292:G;328:R;348:X;364:E;392:F5;406:F9"
    )
    poster = os.path.join(VIDEOS_DIR, "ws30_continuous_gameplay_new_salvo_poster.png")
    run_capture(v_follow, poster, {
        "RDE_CAPTURE_FOLLOW_CAM": "1",
        "RDE_CAPTURE_VIDEO_DIR": fdir,
        "RDE_CAPTURE_VIDEO_FRAMES": "420",
        "RDE_SCRIPTED_ACTIONS": script,
    })
    out_mp4 = os.path.join(VIDEOS_DIR, "ws30_continuous_gameplay_new_salvo.mp4")
    cnt = encode_frames_to_mp4(fdir, out_mp4, fps=30)
    shutil.rmtree(fdir, ignore_errors=True)
    print(f"  Encoded {out_mp4} ({cnt} real Vulkan frames, {os.path.getsize(out_mp4)/1024:.1f} KiB)")

if __name__ == "__main__":
    arg = sys.argv[1] if len(sys.argv) > 1 else "all"
    if arg in ("portraits", "all"):
        phase_portraits()
    if arg in ("shots", "all"):
        phase_shots()
    if arg in ("bench", "all"):
        phase_bench()
    if arg in ("video", "all"):
        phase_video()
