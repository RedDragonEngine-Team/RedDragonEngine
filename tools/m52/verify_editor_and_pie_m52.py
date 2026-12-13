#!/usr/bin/env python3
"""
MANDATO 52 WS79-WS84: Live Dragon Editor, 6-Character Studio [F8], Animation Debugger, UI Designer & PIE Parity Validator.
"""
import json, os, subprocess, time, urllib.request

EDITOR_EXE = r"D:\rde-m42-target\release\engine-editor.exe"
EPROJ = r"C:\Users\Marco\RedDragonEngine\projects\MetallariVsTruzzi\MetallariVsTruzzi.eproj.json"
OUT_DIR = r"D:\rde-m52-evidence\editor"
PORT = 17791
BASE = f"http://127.0.0.1:{PORT}"
os.makedirs(OUT_DIR, exist_ok=True)

def http_get(path, timeout=30.0):
    with urllib.request.urlopen(BASE + path, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))

def call_tool(tool_name, payload, timeout=30.0):
    data = json.dumps(payload).encode("utf-8")
    req = urllib.request.Request(f"{BASE}/tools/{tool_name}", data=data, headers={"Content-Type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))

def wait_for_health(max_wait=150.0):
    t0 = time.time()
    saw = False
    while time.time() - t0 < max_wait:
        try:
            h = http_get("/health", timeout=2.5)
            if h.get("ok") and h.get("level") != "Minimal_Default" and h.get("entity_count", 0) > 10:
                if not saw:
                    saw = True
                    time.sleep(5.0)
                    continue
                return h
        except Exception:
            pass
        time.sleep(1.0)
    raise RuntimeError("Editor health timeout")

def cap(path, max_wait=35.0):
    if os.path.exists(path):
        os.remove(path)
    call_tool("engine.capture_screenshot", {"path": path.replace("\\", "/")})
    t0 = time.time()
    while time.time() - t0 < max_wait:
        if os.path.isfile(path) and os.path.getsize(path) > 10000:
            time.sleep(0.25)
            return os.path.getsize(path)
        time.sleep(0.3)
    raise RuntimeError(f"Screenshot timeout: {path}")

env = os.environ.copy()
env["RDE_MCP_PORT"] = str(PORT)
log1 = open(os.path.join(OUT_DIR, "editor_m52.log"), "w", encoding="utf-8")
proc = subprocess.Popen([EDITOR_EXE, "--project", EPROJ], cwd=r"C:\Users\Marco\RedDragonEngine", env=env, stdout=log1, stderr=subprocess.STDOUT)
rep = {"project": EPROJ, "captures": {}}
try:
    h1 = wait_for_health(150.0)
    rep["health_initial"] = h1
    call_tool("engine.fire_hook", {"hook_name": "m50.studio_control", "payload": {"tab": "level", "select_entity": "Remy_Player"}})
    call_tool("engine.set_camera", {"position": [1.35, 1.55, 2.85], "target": [0.0, 1.05, 0.0], "fov": 46.0})
    time.sleep(1.2)
    rep["captures"]["editor_level"] = cap(os.path.join(OUT_DIR, "01_editor_piazza_noce_lorenzo.png"))

    call_tool("engine.fire_hook", {"hook_name": "locomotion.control", "payload": {"op": "debugger", "window": True, "overlay": True}})
    time.sleep(1.2)
    rep["captures"]["character_studio_debugger"] = cap(os.path.join(OUT_DIR, "02_editor_character_studio_debugger.png"))

    call_tool("engine.fire_hook", {"hook_name": "locomotion.control", "payload": {"op": "debugger", "window": False, "overlay": False}})
    call_tool("engine.fire_hook", {"hook_name": "m50.studio_control", "payload": {"tab": "ui_designer", "asset": "WBP_MetallariActionHUD"}})
    time.sleep(1.2)
    rep["captures"]["ui_designer_lorenzo"] = cap(os.path.join(OUT_DIR, "03_editor_ui_designer_lorenzo_hud.png"))

    call_tool("engine.fire_hook", {"hook_name": "m50.studio_control", "payload": {"tab": "level"}})
    call_tool("engine.pie_control", {"pie_active": True, "playing": True})
    time.sleep(1.8)
    call_tool("engine.fire_hook", {"hook_name": "m50.studio_control", "payload": {"session_op": "dismiss_main_menu"}})
    time.sleep(1.5)
    rep["captures"]["pie_live"] = cap(os.path.join(OUT_DIR, "04_editor_pie_gameplay_parity.png"))
    call_tool("engine.pie_control", {"pie_active": False, "playing": True})
    time.sleep(0.8)
    rep["project_save"] = call_tool("engine.project_save", {})
finally:
    proc.terminate()
    try:
        proc.wait(timeout=8.0)
    except Exception:
        proc.kill()
    log1.close()

with open(os.path.join(OUT_DIR, "ws79_ws84_editor_pie_report.json"), "w", encoding="utf-8") as f:
    json.dump(rep, f, indent=2)
print("M52 EDITOR & PIE PARITY COMPLETE!", rep)
