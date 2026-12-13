#!/usr/bin/env python3
r"""
MANDATO 52 WS90 — 30-Minute Continuous Stability Soak (>= 1800s):
Runs `MetallariVsTruzzi.exe` continuously for 1805 seconds with periodic real locomotion, combat,
interaction, and F5 quicksave scripted actions, monitoring working-set RAM, device-local VRAM,
draw calls, Vulkan validation errors, and GPU frame times at every 30s interval.
"""
import ctypes, json, math, os, re, subprocess, sys, time
from pathlib import Path

STAND = Path(r"D:\rde-m52-evidence\STANDALONE\MetallariVsTruzzi")
EXE = str(STAND / "MetallariVsTruzzi.exe")
SCENE = str(STAND / "game.scene.json")
EVID = Path(r"D:\rde-m52-evidence")
VIEWS = EVID / "views"
BENCH = EVID / "bench"
for d in (VIEWS, BENCH):
    d.mkdir(parents=True, exist_ok=True)

class PROCESS_MEMORY_COUNTERS(ctypes.Structure):
    _fields_ = [
        ("cb", ctypes.c_ulong),
        ("PageFaultCount", ctypes.c_ulong),
        ("PeakWorkingSetSize", ctypes.c_size_t),
        ("WorkingSetSize", ctypes.c_size_t),
        ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPagedPoolUsage", ctypes.c_size_t),
        ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
        ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
        ("PagefileUsage", ctypes.c_size_t),
        ("PeakPagefileUsage", ctypes.c_size_t),
    ]

psapi = ctypes.WinDLL("psapi")
def get_ram(h):
    pmc = PROCESS_MEMORY_COUNTERS()
    pmc.cb = ctypes.sizeof(pmc)
    if psapi.GetProcessMemoryInfo(h, ctypes.byref(pmc), pmc.cb):
        return round(pmc.WorkingSetSize / (1024 * 1024), 1), round(pmc.PeakWorkingSetSize / (1024 * 1024), 1)
    return None, None

v_soak = VIEWS / "ws90_soak_1805s.json"
v_soak.write_text(json.dumps({
    "position": [0.0, 1.85, 3.6],
    "target": [0.0, 1.15, 0.0],
    "fov": 48.0,
    "soak_seconds": 1805,
}), encoding="utf-8")

# Periodic activity for continuous runtime verification
yaw_g = math.degrees(math.atan2(-0.65, -4.15))
actions = [f"0:Yaw={yaw_g:.1f}", "4..52:W", "60:E"]
for step_idx in range(1, 35):
    base_f = step_idx * 1800
    actions.append(f"{base_f}:Yaw={(step_idx * 67) % 360}")
    actions.append(f"{base_f+5}..{base_f+120}:W")
    actions.append(f"{base_f+140}:Attack")
    actions.append(f"{base_f+180}:Heavy")
    actions.append(f"{base_f+230}:V")
    actions.append(f"{base_f+280}:F5")
act_str = ";".join(actions)

env = os.environ.copy()
env["RDE_RUNTIME_CAPTURE"] = "1"
env["RDE_SKIP_MAIN_MENU"] = "1"
env["RDE_CAPTURE_FOLLOW_CAM"] = "1"
env["RDE_SCRIPTED_ACTIONS"] = act_str

out_png = BENCH / "ws90_soak_final_frame.png"
print("=== STARTING WS90 30-MINUTE STABILITY SOAK (1805s) ===")
t_start = time.time()
proc = subprocess.Popen(
    [EXE, "--capture", str(v_soak), str(out_png), SCENE],
    env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1,
)
samples = []
last_print = time.time()
for ln in iter(proc.stdout.readline, ""):
    s_ln = ln.strip()
    if s_ln.startswith("SOAK "):
        try:
            d = json.loads(s_ln[5:])
            ram, pk = get_ram(int(proc._handle))
            d["ram_working_set_mib"] = ram
            d["ram_peak_mib"] = pk
            samples.append(d)
            print(f"  [SOAK t={d.get('elapsed_s',0):.0f}s] frames={d.get('frames')} gpu_ms={d.get('gpu_frame_ms')} vram={d.get('device_local_mib')}MiB ram={ram}MiB draws={d.get('geometry_draws')}")
            sys.stdout.flush()
        except Exception:
            pass
rc = proc.wait()
wall_total = time.time() - t_start

first_s = samples[0] if samples else {}
last_s = samples[-1] if samples else {}
rep = {
    "target_duration_s": 1800,
    "measured_soak_elapsed_s": last_s.get("elapsed_s", round(wall_total, 2)),
    "wall_clock_total_s": round(wall_total, 2),
    "exit_code": rc,
    "crashed": rc != 0,
    "sample_count": len(samples),
    "total_frames": last_s.get("frames", 0),
    "avg_fps": round(float(last_s.get("frames", 0)) / max(float(last_s.get("elapsed_s", 1.0)), 1.0), 2),
    "vram_start_mib": first_s.get("device_local_mib"),
    "vram_end_mib": last_s.get("device_local_mib"),
    "ram_start_mib": first_s.get("ram_working_set_mib"),
    "ram_end_mib": last_s.get("ram_working_set_mib"),
    "ram_peak_mib": max((s.get("ram_peak_mib") or 0) for s in samples) if samples else None,
    "vulkan_validation": last_s.get("validation", {}),
    "samples": samples,
}
(BENCH / "ws90_soak_30min.json").write_text(json.dumps(rep, indent=2), encoding="utf-8")
print("WS90 30-MINUTE SOAK COMPLETE!", json.dumps({k: v for k, v in rep.items() if k != "samples"}, indent=2))
sys.exit(rc)
