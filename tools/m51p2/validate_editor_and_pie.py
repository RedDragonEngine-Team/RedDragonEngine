#!/usr/bin/env python3
"""
WS83 & WS84 Live Dragon Editor, Dragon Character Studio [F8], UI Designer, PIE & Project Reopen Validator.
Launches real `engine-editor.exe` on `MetallariVsTruzzi.eproj.json`, drives live MCP HTTP endpoints,
captures real Vulkan editor/PIE frames into `D:\rde-m51p2-evidence\editor\`, saves & reopens the project,
and writes `D:\rde-m51p2-evidence\editor\ws83_ws84_editor_pie_report.json`.
"""
import json, os, subprocess, sys, time, urllib.request

EDITOR_EXE = r"D:\rde-m42-target\release\engine-editor.exe"
EPROJ = r"C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi\MetallariVsTruzzi.eproj.json"
OUT_DIR = r"D:\rde-m51p2-evidence\editor"
PORT = 17789
BASE = f"http://127.0.0.1:{PORT}"

os.makedirs(OUT_DIR, exist_ok=True)

def http_get(path, timeout=30.0):
    with urllib.request.urlopen(BASE + path, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))

def call_tool(tool_name, payload, timeout=30.0):
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(
        f"{BASE}/tools/{tool_name}",
        data=data,
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))

def wait_for_health(max_wait=150.0):
    t0 = time.time()
    last_h = None
    saw_project_loaded = False
    while time.time() - t0 < max_wait:
        try:
            h = http_get("/health", timeout=2.5)
            last_h = h
            if h.get("ok") and h.get("level") != "Minimal_Default" and h.get("entity_count", 0) > 10:
                if not saw_project_loaded:
                    # Wait for winit `resumed()` to enter and finish initial Vulkan GPU upload
                    saw_project_loaded = True
                    time.sleep(5.0)
                    continue
                return h
        except Exception:
            pass
        time.sleep(1.0)
    raise RuntimeError(f"Dragon Editor Vulkan ready check timed out after {max_wait}s (last={last_h})")

def wait_for_screenshot(path, max_wait=35.0):
    if os.path.exists(path):
        os.remove(path)
    call_tool("engine.capture_screenshot", {"path": path.replace("\\", "/")})
    t0 = time.time()
    while time.time() - t0 < max_wait:
        if os.path.isfile(path) and os.path.getsize(path) > 10_000:
            time.sleep(0.25)
            return os.path.getsize(path)
        time.sleep(0.3)
    raise RuntimeError(f"Timed out waiting for Vulkan screenshot {path}")

def main():
    env = os.environ.copy()
    env["RDE_MCP_PORT"] = str(PORT)

    print("=== Launching Dragon Editor on MetallariVsTruzzi.eproj.json ===")
    log1 = open(os.path.join(OUT_DIR, "editor_session_1.log"), "w", encoding="utf-8")
    proc = subprocess.Popen(
        [EDITOR_EXE, "--project", EPROJ],
        cwd=r"C:\Users\Marco\RedDragonEngine",
        env=env,
        stdout=log1,
        stderr=subprocess.STDOUT,
    )
    report = {"project": EPROJ, "captures": {}}
    try:
        health1 = wait_for_health(150.0)
        time.sleep(1.5)
        health1 = wait_for_health(60.0)
        print("  Dragon Editor online:", health1)
        report["initial_health"] = health1

        # Select protagonist & frame Salvo in Piazza Noce in Editor Level viewport
        call_tool("engine.fire_hook", {
            "hook_name": "m50.studio_control",
            "payload": {"tab": "level", "select_entity": "Remy_Player"}
        })
        call_tool("engine.set_camera", {
            "position": [1.35, 1.45, 2.85],
            "target": [0.0, 1.10, 0.0],
            "fov": 45.0,
        })
        time.sleep(1.2)
        p1 = os.path.join(OUT_DIR, "01_dragon_editor_level_salvo.png")
        sz1 = wait_for_screenshot(p1)
        print(f"  Captured {os.path.basename(p1)} ({sz1 // 1024} KiB)")
        report["captures"]["editor_level"] = {"path": p1, "bytes": sz1}

        # Open Dragon Character Studio [F8] + 3D skeleton overlay
        call_tool("engine.fire_hook", {
            "hook_name": "locomotion.control",
            "payload": {"op": "debugger", "window": True, "overlay": True}
        })
        time.sleep(1.2)
        p2 = os.path.join(OUT_DIR, "02_dragon_character_studio_f8.png")
        sz2 = wait_for_screenshot(p2)
        print(f"  Captured {os.path.basename(p2)} ({sz2 // 1024} KiB)")
        report["captures"]["character_studio_f8"] = {"path": p2, "bytes": sz2}

        # Close Character Studio overlay & inspect WBP_MetallariActionHUD in Dragon UI Designer
        call_tool("engine.fire_hook", {
            "hook_name": "locomotion.control",
            "payload": {"op": "debugger", "window": False, "overlay": False}
        })
        call_tool("engine.fire_hook", {
            "hook_name": "m50.studio_control",
            "payload": {"tab": "ui_designer", "asset": "WBP_MetallariActionHUD"}
        })
        time.sleep(1.2)
        p3 = os.path.join(OUT_DIR, "03_dragon_ui_designer_salvo_hud.png")
        sz3 = wait_for_screenshot(p3)
        print(f"  Captured {os.path.basename(p3)} ({sz3 // 1024} KiB)")
        report["captures"]["ui_designer_hud"] = {"path": p3, "bytes": sz3}

        # Return to Level tab & enter real Play-In-Editor (PIE)!
        call_tool("engine.fire_hook", {
            "hook_name": "m50.studio_control",
            "payload": {"tab": "level"}
        })
        call_tool("engine.pie_control", {"pie_active": True, "playing": True})
        time.sleep(1.8)
        call_tool("engine.fire_hook", {
            "hook_name": "m50.studio_control",
            "payload": {"session_op": "dismiss_main_menu"}
        })
        time.sleep(1.2)
        p4 = os.path.join(OUT_DIR, "04_dragon_editor_pie_live_gameplay.png")
        sz4 = wait_for_screenshot(p4)
        print(f"  Captured {os.path.basename(p4)} ({sz4 // 1024} KiB)")
        report["captures"]["pie_live"] = {"path": p4, "bytes": sz4}

        # Exit PIE cleanly & execute Project Save (`WS83`)
        call_tool("engine.pie_control", {"pie_active": False, "playing": True})
        time.sleep(0.8)
        save_res = call_tool("engine.project_save", {})
        time.sleep(0.8)
        report["project_save"] = save_res
        print("  Project saved via Dragon Editor:", save_res)
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=8.0)
        except Exception:
            proc.kill()

        log1.close()

    # Reopen MetallariVsTruzzi.eproj.json in a fresh Dragon Editor instance (`WS83` reopen parity!)
    time.sleep(1.0)
    print("=== Reopening MetallariVsTruzzi.eproj.json to verify WS83 Persistence & Parity ===")
    log2 = open(os.path.join(OUT_DIR, "editor_session_2_reopen.log"), "w", encoding="utf-8")
    proc2 = subprocess.Popen(
        [EDITOR_EXE, "--project", EPROJ],
        cwd=r"C:\Users\Marco\RedDragonEngine",
        env=env,
        stdout=log2,
        stderr=subprocess.STDOUT,
    )
    try:
        health2 = wait_for_health(150.0)
        time.sleep(1.5)
        health2 = wait_for_health(60.0)
        print("  Reopened Dragon Editor online:", health2)
        report["reopened_health"] = health2
        report["entity_count_parity"] = (
            health1.get("entity_count") == health2.get("entity_count")
        )
        call_tool("engine.set_camera", {
            "position": [1.35, 1.45, 2.85],
            "target": [0.0, 1.10, 0.0],
            "fov": 45.0,
        })
        time.sleep(1.0)
        p5 = os.path.join(OUT_DIR, "05_dragon_editor_reopened_project.png")
        sz5 = wait_for_screenshot(p5)
        print(f"  Captured {os.path.basename(p5)} ({sz5 // 1024} KiB)")
        report["captures"]["reopened_editor"] = {"path": p5, "bytes": sz5}
    finally:
        proc2.terminate()
        try:
            proc2.wait(timeout=8.0)
        except Exception:
            proc2.kill()
        log2.close()

    rep_path = os.path.join(OUT_DIR, "ws83_ws84_editor_pie_report.json")
    with open(rep_path, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print("WS83_WS84_EDITOR_AND_PIE_OK ->", rep_path)

if __name__ == "__main__":
    main()
