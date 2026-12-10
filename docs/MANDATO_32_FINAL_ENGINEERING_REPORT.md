# MANDATO 32 — Final Engineering, Truthfulness & Visual Fidelity Report (`WS30`)

**Baseline:** Commit `eecef5c` (`main`, conclusion of Mandato 31)  
**Workstation:** AMD Ryzen 9 9900X · 64 GB RAM · NVIDIA GeForce RTX 5060 Ti 16 GB · Vulkan `1.4.357` · Rust  
**Excluded from Scope:** `MetallariVsTruzzi` completely excluded · **Zero `git push` executed** · Zero UAC bypass · Zero external/fake screenshots.

---

## 1. All 12 Mandatory Deliverables (`docs/`)

1. [`docs/MANDATO_32_EXECUTION_TRACKER.md`](MANDATO_32_EXECUTION_TRACKER.md)
2. [`docs/MANDATO_32_GRAPHICS_TRUTHFULNESS_AUDIT.md`](MANDATO_32_GRAPHICS_TRUTHFULNESS_AUDIT.md)
3. [`docs/MANDATO_32_PRODUCTION_ASSET_MANIFEST.md`](MANDATO_32_PRODUCTION_ASSET_MANIFEST.md)
4. [`docs/MANDATO_32_IMPORT_PIPELINE_REPORT.md`](MANDATO_32_IMPORT_PIPELINE_REPORT.md)
5. [`docs/MANDATO_32_VISUAL_FIDELITY_REPORT.md`](MANDATO_32_VISUAL_FIDELITY_REPORT.md)
6. [`docs/MANDATO_32_RENDERER_INTEGRATION_MATRIX.md`](MANDATO_32_RENDERER_INTEGRATION_MATRIX.md)
7. [`docs/MANDATO_32_GPU_PERFORMANCE_REPORT.md`](MANDATO_32_GPU_PERFORMANCE_REPORT.md)
8. [`docs/MANDATO_32_MEMORY_STREAMING_REPORT.md`](MANDATO_32_MEMORY_STREAMING_REPORT.md)
9. [`docs/MANDATO_32_VULKAN_VALIDATION_REPORT.md`](MANDATO_32_VULKAN_VALIDATION_REPORT.md)
10. [`docs/MANDATO_32_LONG_RUNNING_STABILITY_REPORT.md`](MANDATO_32_LONG_RUNNING_STABILITY_REPORT.md)
11. [`docs/MANDATO_32_PRODUCTION_SHOWCASE_REPORT.md`](MANDATO_32_PRODUCTION_SHOWCASE_REPORT.md)
12. [`docs/MANDATO_32_FINAL_ENGINEERING_REPORT.md`](MANDATO_32_FINAL_ENGINEERING_REPORT.md) *(this document)*

---

## 2. Single-Command Reproducibility Launchers (`WS30`)

1. **Acquire / Verify 91 Real-World CC0 & Khronos Production Assets (`Saved/ContentPacks/mandato32_cc0/`):**
   ```powershell
   powershell -ExecutionPolicy Bypass -File tools/fetch_mandato32_assets.ps1
   ```
2. **Run All 12 Production Showcases (3 angles each, Raster + Hardware RTX 1080p PNGs + Manifest):**
   ```powershell
   cargo run --release -p dragon_graphics_ultimate --offline -- --showcase-mandato32
   ```
3. **Reproduce Real-World 3D GPU Benchmarks, Path Tracer 64/256 SPP Reference & VRAM Unload Audit:**
   ```powershell
   cargo run --release -p dragon_graphics_ultimate --offline -- --benchmark-mandato32
   ```
4. **Run Genuine Timed Long-Running GPU Soak Test (`5`, `30`, `60`, `240`, or `480` minutes):**
   ```powershell
   cargo run --release -p dragon_graphics_ultimate --offline -- --soak-minutes 30
   ```

---

## 3. Concrete Visual & Engineering Improvements Achieved Over Mandato 31

1. **Real-World CC0/Permissive Asset Acquisition (`WS02`):** 91 SHA-256 verified assets (`41` Poly Haven 3D glTF models, `22` 2K PBR texture sets, `12` 2K HDRIs, `16` Khronos GLB reference vehicles/characters/refraction models) acquired reproducibly outside Git bloat.
2. **DragonAsset glTF 2.0 & MikkTSpace Closure (`WS03`–`WS04`):** Fixed static multi-node transform baking + negative-scale winding flips, skinned `skeleton.root_transform` upright orientation, MikkTSpace tangent generation with mirrored UV handedness, `TEXCOORD_1`, morph targets, and full `KHR_*` PBR extension parsing + `GltfImportDiagnostics`.
3. **Renderer Bugs Caught & Fixed Directly via the 3 Vertical Slices (`Fase B → Fase C`):**
   - **Auto-upload of PBR textures in Raster (`render_frame.rs`)**: Eliminated white untextured glTF/Poly Haven surfaces in offscreen & live Raster rendering (`01_apartment_improved_raster_1080p.png`).
   - **Real Snell Glass Transmission & Dual-Lobe ClearCoat in Hardware RTX (`rtx_production.rs`)**: Verified visibly on `DragonAttenuation` (`12_anime_vfx_arena_hero_rtx_1080p.png`), `GlassHurricaneCandleHolder` (`01_apartment_improved_rtx_1080p.png`), and `ToyCar` (`02_automotive_improved_rtx_1080p.png`).
   - **Variance-Guided SVGF À-Trous (`rtx_production.rs`)**: Cleaned up plaster ceiling & wall diffuse GI speckle while preserving demodulated 2K wood/brick/metal detail.
   - **Genuine Temporal DragonTSR (`WS13`)**: Upgraded `PROD_TSR_RECONSTRUCT_WGSL` from spatial-only Catmull-Rom to a 5-binding temporal super-resolution pass with persistent `DEVICE_LOCAL` high-res history buffer, Halton(2,3) jitter, world-space `prev_view_proj` motion reprojection, and `3×3` YCoCg variance clipping (`0.255 ms` @ 1440p, `0.577 ms` @ 4K).
4. **Editor & DragonVault Professionalization (`WS22`, `WS23`):** Added `StudioDebugView` (12 modes) + A/B split compare to `DragonGraphicsStudio` and `AssetQualityTier` + real-manifest indexing to `DragonVault`.
5. **Measured Real-World Performance & Stability (`WS24`–`WS27`):**
   - Native 4K Raster on real 51K–152K-triangle glTF + 2K PBR scenes: **`100.9–180.0 FPS`** (even under `98%` external host CUDA contention).
   - Return-to-baseline VRAM audit: exact **`652.863 MiB → 694.293 MiB → 652.863 MiB`** (`0.000 MiB` delta).
   - Real 5-minute continuous timed GPU soak: **`300.03 s`**, **`2,971` iterations**, `100` scene switches, `199` resizes, `67` live SPIR-V recompiles, **`0` crashes**, **`0` NaN/Inf**, VRAM reclaimed to `460.11 MiB`.

---

## 4. Workspace Final Release Verification (`WS30`)

- `cargo build --release --workspace --offline` → **PASS (`exit 0`, all 17 crates)**
- `cargo test --release --workspace --offline` → **PASS (`exit 0`, `693 / 693` unit & integration tests, `0` failures)**
- `cargo test --release -p engine_render --offline -- --ignored --nocapture` → **PASS (`exit 0`, `24 / 24` real RTX 5060 Ti Vulkan GPU tests)**
- `cargo clippy --no-deps -p engine_core -p engine_assets -p engine_render -p engine_editor --offline` → **PASS (`exit 0`)**

---

## 5. Honest Open Work & Residual `PARTIAL` / `BLOCKED` Items

1. **`VK_LAYER_KHRONOS_validation` (`WS28` — `BLOCKED`):** Requires interactive Windows Administrator UAC elevation for the official LunarG Vulkan SDK installer.
2. **30m / 1h / 4h / 8h Unattended Soak Runs (`WS27` — `PARTIAL`):** CLI implemented and 5-minute real soak passed (`300.03 s`, `2,971` frames); longer 30m–8h tiers are ready for unattended workstation runs and are not prematurely marked `PASS`.
3. **1440p/4K RTX `>= 60 FPS` on `115K`-tri Real glTF Assets (`WS25` — `PARTIAL`):** Reached `38.7 FPS` @ 1440p TSR & `21.7 FPS` @ 4K TSR under `98%` concurrent host CUDA contention (`strata.exe`); needs uncontested re-measurement plus half-resolution secondary GI/reflection ray optimization.
4. **Native `.hdr` Equirectangular IBL Sampling, Photoreal Human Skin/Hair-Card CC0 Character, and Full End-to-End Visibility-Buffer / 8K VT Streaming (`WS05`, `WS06`, `WS08`, `WS14` — `PARTIAL`):** Clearly tracked for the next engineering cycle rather than overstated.
