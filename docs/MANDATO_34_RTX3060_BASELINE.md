# MANDATO 34 — RTX 3060 Baseline (WS01)

**Binary**: `target/release/dgu_m34_baseline.exe` built from `99cf883` + measurement-only changes (Mandato 34 harness,
`VK_EXT_memory_budget` query, raw offscreen GPU samples, an unused 6 MiB raster-HDRI image allocated at start-up). Rendering
code paths are those of Mandato 33. Command:

```powershell
target\release\dgu_m34_baseline.exe --mandato34 baseline --tag baseline_rtx3060 --user-assets-dir "D:\materiale-per-engine"
```

Raw data: [benchmark_matrix.json](benchmarks/mandato34/baseline_rtx3060/benchmark_matrix.json),
[benchmark_matrix.csv](benchmarks/mandato34/baseline_rtx3060/benchmark_matrix.csv), screenshots in
[`baseline_rtx3060/screens/`](benchmarks/mandato34/baseline_rtx3060/screens/), log `benchmarks/mandato34/baseline_run.log`.

> [!IMPORTANT]
> Not comparable with the Mandato 33 RTX 5060 Ti numbers: different GPU/CPU/RAM/PCIe/driver **and** different scenes
> (the Mandato 33 user assets are not on this machine). Comparisons in Mandato 34 are only *before/after on this machine*.

## 1. Methodology

| Mode | What is timed |
| :--- | :--- |
| `raster_runtime` | Real `render_frame` loop on the window swapchain (shadow pass, culling/GPU-driven indirect, main forward PBR pass, resolve when enabled, present). 60 warm-up + 300 measured frames with a slow orbit. **GPU** = frame-start→frame-end timestamps; **wall** = CPU time between frames; **cpu_work** = wall − fence/acquire/present waits. Present mode IMMEDIATE (vsync off, 2 frames in flight). |
| `raster_offscreen` | `benchmark_offscreen_raster_native`: sky + forward PBR geometry into an offscreen target at the exact resolution (shadow map from warm-up frames, **no post chain**). 8 warm-up + 120 fence-serialised submissions. Used for 1440p/4K, which exceed the 3440×1440 desktop height in windowed mode. |
| `rtx_balanced` | `render_production_rtx_frame` (ray-query compute: GI, shadows, reflections, AO; temporal denoise), Balanced budget. 12 warm-up + 90 frames, submit+wait per frame. |
| `tsr_*` | `render_production_rtx_tsr_reconstructed_frame` (RTX at internal resolution + DragonTSR reconstruction), Performance1Spp internal budget, sharpening 0.22. 10 warm-up + 60 frames. |

Percentiles are nearest-rank; `low1` = 1000 / mean(slowest 1 % frames). GPU-time FPS = throughput bound, not presented FPS.
Contamination flag = other processes > 3000 MiB VRAM or > 10 % GPU utilisation at scene start. The flag fired for the 2nd/3rd scene
because **our own process** still held the previous scene's GPU memory (see §4) — the heuristic subtracts our usage measured
*before* that memory was visible to `nvidia-smi`; no external GPU load was actually observed (`utilization.gpu` 1–22 %, P8 idle at
scene boundaries). Desktop apps (browser, chat clients, launchers) were running and are disclosed as background load.

## 2. Scenes (real user assets)

| Scene | Content | Unique source tris | Rendered tris | Entities / draws | Build (import) | First frame incl. uploads |
| :--- | :--- | ---: | ---: | :--- | ---: | ---: |
| `interior` | `modernlivingroom.glb` (sky sphere removed, re-grounded) + sun + 2 point lights | 2.05 M | 2.38 M | 1638 / 1635 | 2.47 s | 0.67 s |
| `village` | `Cozy Stone Village House.glb` + 3 CC0 rocks/trunk on PH forest-ground | 0.41 M (+0.85 M CC0) | **15.1 M** (node duplicates baked) | 489 / 487 | 7.02 s | 1.57 s |
| `characters` | `fsb_operator.glb`, `base_mesh.glb`, `sword_08.glb`, calibration spheres, cyclorama | 0.20 M | 0.20 M | 76 / 71 | 4.43 s | 0.97 s |

## 3. Results (GPU ms; avg / median / p99 / p99.9 → avg FPS · 1 % low)

| Scene | Mode | Resolution (internal) | avg | med | p99 | p99.9 | FPS | 1 % low |
| :--- | :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| interior | raster runtime | 1280×720 | 2.15 | 1.86 | 3.95 | 4.12 | 465 | 247 |
| interior | raster runtime | 1920×1080 | 3.86 | 3.31 | 7.07 | 7.36 | 259 | 137 |
| interior | raster offscreen | 2560×1440 | 7.15 | 6.98 | 8.16 | 8.16 | 140 | 123 |
| interior | raster offscreen | 3840×2160 | 14.85 | 14.66 | 15.95 | 16.52 | 67 | 62 |
| interior | RTX Balanced | 1280×720 | 26.24 | 26.55 | 27.10 | 27.10 | 38 | 37 |
| interior | RTX Balanced | 1920×1080 | 64.24 | 64.12 | 65.55 | 65.55 | 15.6 | 15.3 |
| interior | RTX Balanced | 2560×1440 | 109.2 | 109.2 | 110.5 | 110.5 | 9.2 | 9.0 |
| interior | TSR Quality | 2560×1440 (1708×960) | 20.71 | 20.81 | 21.72 | 21.72 | 48 | 46 |
| interior | TSR Performance | 2560×1440 (1280×720) | 12.08 | 11.70 | 13.28 | 13.28 | 83 | 75 |
| interior | TSR Performance | 3840×2160 (1920×1080) | 26.64 | 26.86 | 27.49 | 27.49 | 37.5 | 36 |
| village | raster runtime | 1920×1080 | 6.40 | 6.30 | 7.34 | 7.51 | 156 | 135 |
| village | raster offscreen | 3840×2160 | 14.95 | 14.61 | 16.39 | 16.74 | 67 | 60 |
| village | RTX Balanced | 1920×1080 | 23.77 | 24.02 | 24.69 | 24.69 | 42 | 41 |
| village | TSR Performance | 3840×2160 (1920×1080) | 14.97 | 14.57 | 16.61 | 16.61 | 67 | 60 |
| characters | raster runtime | 1920×1080 | 1.29 | 1.24 | 1.98 | 2.06 | 778 | 487 |
| characters | RTX Balanced | 1920×1080 | 35.45 | 35.53 | 36.62 | 36.62 | 28 | 27 |
| characters | TSR Performance | 3840×2160 (1920×1080) | 23.35 | 23.46 | 24.28 | 24.28 | 43 | 41 |

Full 48-row matrix (all resolutions, wall/CPU columns) in the CSV.

## 4. Findings that define Mandato 34 work

1. **GPU memory of previous scenes is never released.** `VK_EXT_memory_budget` process usage: interior 0.7 GiB (raster) → 2.6 GiB
   (after RTX) → village 3.8 / 8.6 GiB → **characters 9.2 GiB while rendering a 0.2 M-triangle scene**. Causes: the GPU mesh cache
   keeps every mesh ever uploaded; the RTX engine keeps the previous scene's flattened BLAS/triangle buffers until the next RTX frame.
   (→ WS25/WS27: `release_scene_gpu_resources`.)
2. **glTF node instancing is flattened** by the importer: the village house stores 14.3 M triangles for 0.41 M unique ones
   (→ WS04/WS22 `preserve_instancing`).
3. **RTX path CPU overhead**: wall time per RTX frame exceeds GPU time by 40–43 ms on the interior (1080p: 107 ms wall vs 64 ms GPU),
   because each frame is submit-and-wait plus per-frame CPU scene work (→ WS11/WS28).
4. **RTX cost is per-pixel bound**: the 0.2 M-tri character studio costs more (35 ms @1080p, 10 rays/px) than the 15 M-tri village
   (24 ms, 5.3 rays/px); the interior reaches 17 rays/px (many lights × shadow rays).
5. **Raster** has ample headroom at 1080p on all scenes (≤ 6.4 ms GPU), the CPU side costs 0.16–0.96 ms/frame of real work.
6. Raster lighting of the interior is dark/flat compared with RTX (no dynamic GI in raster; HDRI was not usable in raster) and
   `.exr` HDRIs could not be loaded at all (→ WS21 raster HDRI IBL + EXR).
7. One character (`fsb_operator.glb`) rendered **upside-down and tiny**: the static-display path applied only the armature parent
   transform to bind-space vertices (→ WS22 rest-pose fix).
