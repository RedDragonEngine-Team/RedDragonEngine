# MANDATO 45 — M44 Final (`6af34cf`) Baseline & Forensic Audit (WS00)

Captured on commit `6af34cf` (`D:\rde-m45-evidence\baseline_m44_final\`, 1920×1080, RTX 3060 12 GB):
- `01_modern_living_room` (2.44M tris, 1637 entities): Raster **18.736 ms** (`53.4 FPS`), RTX Hybrid **11.735 ms** (`85.2 FPS`), Live XeSS UQ 104 **12.224 ms** (`81.8 FPS`).
- `02_cozy_stone_house` (14.27M instanced tris, 483 entities): Raster **18.560 ms** (`53.9 FPS`), RTX Hybrid **3.289 ms** (`304.0 FPS`), Live XeSS UQ 104 **12.052 ms** (`83.0 FPS`).
- **Root Cause of M44 Raster Variance (`16.405 ms` / `17.412 ms` / `21.121 ms`):** Cold GPU boost clock + shader cache warm-up on the first scene of a multi-scene run combined with 3–4× Late-Z overdraw caused by `discard;` in `SCENE_WGSL::fs_main` disabling Hardware Early-Z.
- **Asset Inventory:** `D:\materiale-per-engine` verified intact (`8,023` files, read-only).
