# MANDATO 32 — Genuine Timed Long-Running Stability & Soak Report (`WS27`)

**Machine-Readable Soak Artifact:** [`docs/benchmarks/mandato32/mandato32_timed_soak_report.json`](benchmarks/mandato32/mandato32_timed_soak_report.json)  
**Single-Command Launcher (5m / 30m / 60m / 240m / 480m):**
`cargo run --release -p dragon_graphics_ultimate --offline -- --soak-minutes <5|30|60|240|480>`

---

## 1. Execution Matrix & Honest Status of Timed Soak Tiers (`WS27`)

| Soak Tier | Duration Target | CLI Command | Execution Status in Mandato 32 |
|---|---|---|---|
| **Smoke Soak** | `5 minutes` (`300 s`) | `target\release\dragon_graphics_ultimate.exe --soak-minutes 5` | **`PASSED` (Executed live on RTX 5060 Ti: `300.03 s`, `2,971` iterations, `0` crashes, `0` NaN/Inf)** |
| **Stress Soak** | `30 minutes` (`1,800 s`) | `target\release\dragon_graphics_ultimate.exe --soak-minutes 30` | **NOT EXECUTED YET** *(CLI implemented & ready; not marked PASS per `WS27` honesty rule)* |
| **Standard Soak** | `1 hour` (`3,600 s`) | `target\release\dragon_graphics_ultimate.exe --soak-minutes 60` | **NOT EXECUTED YET** *(CLI implemented & ready; not marked PASS)* |
| **Extended Soak** | `4 hours` (`14,400 s`) | `target\release\dragon_graphics_ultimate.exe --soak-minutes 240` | **NOT EXECUTED YET** *(CLI implemented & ready; not marked PASS)* |
| **Unattended Overnight Soak** | `8 hours` (`28,800 s`) | `target\release\dragon_graphics_ultimate.exe --soak-minutes 480` | **NOT EXECUTED YET** *(CLI implemented & ready; not marked PASS)* |

---

## 2. Live 5-Minute Continuous GPU Soak Telemetry (`RTX 5060 Ti`, Real-World glTF Scenes)

- **Wall-Clock Duration:** **`300.027 seconds`** (`5.00 minutes`)
- **Total Iterations Completed:** **`2,971`** continuous frames (alternating Hardware RTX + Native Offscreen Raster across all 12 real-asset glTF Production Showcases)
- **Full Scene Switches:** **`100`**
- **Dynamic Resolution Switches (`720p ↔ 1080p ↔ 1440p`):** **`199`**
- **Live `MaterialGraph` → `naga` SPIR-V Recompiles:** **`67`**
- **Linear HDR NaN / Inf Pixels Detected:** **`0`**
- **Crashes, Deadlocks, or `VK_ERROR_DEVICE_LOST`:** **`0`**
- **VRAM Trajectory:** Start `652.86 MiB` → Peak `1,995.75 MiB` (heaviest 1440p multi-model scene) → **End `460.11 MiB`** (zero progressive leak).

### 30-Second Checkpoint Log

| Checkpoint (`s`) | Cumulative Iterations | Active `DEVICE_LOCAL` VRAM (`MiB`) | Cumulative HDR NaN / Inf |
|---|---|---|---|
| `30.00 s` | `380` | `841.24 MiB` | `0` |
| `60.34 s` | `680` | `727.56 MiB` | `0` |
| `90.48 s` | `912` | `1,237.46 MiB` | `0` |
| `120.63 s` | `1,210` | `1,274.74 MiB` | `0` |
| `151.40 s` | `1,471` | `750.11 MiB` | `0` |
| `180.98 s` | `1,741` | `509.47 MiB` | `0` |
| `211.17 s` | `2,071` | `577.95 MiB` | `0` |
| `240.01 s` | `2,409` | `552.79 MiB` | `0` |
| `271.12 s` | `2,701` | `686.11 MiB` | `0` |
| **`300.03 s`** | **`2,971`** | **`460.11 MiB`** | **`0`** |
