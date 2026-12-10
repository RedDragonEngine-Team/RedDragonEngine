# MANDATO 32 — Independent Graphics Truthfulness Audit of Mandato 31 (`WS01`)

**Audited Baseline:** Commit `eecef5c` (`main`, 7 Mandato 31 reports + actual Rust/WGSL/Vulkan source code + 17 rendered PNGs)  
**Audit Standard:** Zero automatic inheritance of `COMPLETE` from Mandato 31. Every feature is re-verified directly against source code, GPU execution, live frame integration, imported asset support, editor wiring, serialization, visual output, benchmarks, and residual limitations.

---

## 1. Key Overstatements & Visual Discrepancies Identified in Mandato 31

Direct inspection of the Mandato 31 code and screenshots exposed **seven structural gaps** responsible for the visual discrepancy between claimed AAA technology and the rendered Mandato 31 PNGs:

1. **Primitive-Only Showcase Geometry (`examples/dragon_graphics_ultimate/src/main.rs`)**:
   - Mandato 31's 20 showcases (including `01_photoreal_apartment_interior`, `05_automotive_showroom`, `06_character_portrait_studio`, `07_anime_torii_courtyard`, `08_forest_river`, `10_snowy_alpine_chalet_village`) were constructed almost entirely from scaled boxes, spheres, and boxy palm/car primitives. A character built from a sphere head and two stacked boxes (`06_character_portrait_studio_1080p.png`) cannot validate real skin pores, eye cornea refraction, hair cards, or cloth folds.
2. **`PROD_TSR_RECONSTRUCT_WGSL` Was Spatial-Only Catmull-Rom + RCAS (`rtx_production.rs:1308`)**:
   - Despite being labeled "DragonTSR" and marked `COMPLETE` in Mandato 31, the actual WGSL compute kernel only bound `(cfg, low_bgra, high_bgra)` — with **no persistent high-resolution history buffer, no subpixel Halton jitter, no per-pixel motion-vector reprojection, no depth/disocclusion rejection, and no reactive mask**. Reclassified to **`PARTIAL`** until upgraded to genuine temporal TSR in Fase C (`WS13`).
3. **glTF 2.0 Static Multi-Node Transform & PBR Extension Blindness (`crates/engine_assets/src/lib.rs:283–470`)**:
   - `import_gltf_with_texture_dir` iterated raw `doc.meshes()` without applying glTF scene-graph node transforms (`world_mat_of`) to static meshes, causing multi-node glTF models (vehicles, furniture, helmets) to collapse sub-meshes to the origin.
   - It also lacked `occlusion_texture`, `normal_scale`, `KHR_materials_clearcoat`, `KHR_materials_transmission`, `KHR_materials_volume`, `KHR_materials_ior`, `KHR_materials_sheen`, `KHR_materials_iridescence`, `KHR_materials_anisotropy`, `KHR_texture_transform`, `KHR_materials_emissive_strength`, morph targets, and MikkTSpace tangents. Reclassified to **`PARTIAL`** until fixed in Fase A (`WS03`/`WS04`).
4. **RTX Denoising Noise & Lack of Specular/Diffuse Separation (`rtx_production.rs`)**:
   - Visible high-frequency speckle noise remains on matte ceiling/plaster surfaces (`01_photoreal_apartment_interior_1080p.png`), dark concrete hangar walls (`02_industrial_hangar_skylights_1080p.png`), and glossy asphalt reflections (`04_rainy_neon_night_city_rtx_1080p.png`) because `cs_temporal_svgf` filters combined radiance instead of demodulating albedo/specular lobes and lacks a multi-iteration à-trous pass with variance guidance.
5. **RTX vs Path Tracer Scene & Material Misalignment (`path_tracer.rs` vs `rtx_production.rs`)**:
   - The Mandato 31 Cornell Box comparison (`PSNR = 13.77 dB`, `MAE = 40.28`) compared an opaque-primary-hit `PersistentRtxEngine` scene against a refractive dielectric glass `PtScene` sphere with different light/geometry definitions. Reclassified to **`PARTIAL`** until scene/material/camera/exposure parity is enforced (`WS10`).
6. **Virtual Geometry 250M & Virtual Texturing 8K Verified via Isolated Benchmarks (`meshlets.rs`, `virtual_texture.rs`)**:
   - The 250M-triangle DAG cut and 128-texture 8K VT `100%` hit rate were measured on synthetic static working sets rather than live camera motion over real imported high-poly/4K–8K assets. Reclassified to **`GPU VERIFIED`** / **`PARTIAL`** (never `PRODUCTION VERIFIED`).
7. **Soak Test Duration (`WS30` in Mandato 31)**:
   - 240 steps took `3.91 seconds` total wall-clock time — valuable as a fast smoke test, but **not** a long-running stability soak test. Reclassified to **`PARTIAL`** until genuine timed soak modes (5m / 30m / 1h / 4h / 8h) are implemented and executed (`WS27`).

---

## 2. Reclassified Mandato 31 Subsystem Truthfulness Matrix (`WS01`)

| Subsystem | 1. Math | 2. GPU Shader | 3. GPU Res. | 4. Live Frame | 5. Imported Assets | 6. Editor | 7. Serializ. | 8. Visual Evid. | 9. Bench. | 10. Honest Reclassification (Baseline `eecef5c`) |
|---|---|---|---|---|---|---|---|---|---|---|
| **Raster Forward PBR + Turquin GGX (`SCENE_WGSL`)** | Yes | `SCENE_WGSL` | Buffers + 4 tex slots | Yes (`render_frame`) | Partial (missing glTF ext/tangents) | Yes | Yes | Primitive scenes only | 4-tier 720p–4K | **`RUNTIME INTEGRATED`** *(not Production Verified until real glTF + MikkTSpace)* |
| **Hardware RTX Ray Query (`PersistentRtxEngine`)** | Yes | `PROD_RT_WGSL` | BLAS/TLAS + FP16 | Yes (RTX mode) | Partial (albedo/norm/MR; no glass refract) | Yes | Yes | Noisy walls/ceilings | 720p–4K (host CUDA contention) | **`VISUALLY VERIFIED` / `PARTIAL`** *(needs albedo demodulation + à-trous + glass)* |
| **DragonTSR (`PROD_TSR_RECONSTRUCT_WGSL`)** | Spatial only | `cs_tsr_reconstruct` | `low_bgra → high_bgra` | Standalone RTX call | N/A | Controls only | Yes | 4K spatial upscale | 1440p/4K | **`PARTIAL`** *(spatial Catmull-Rom + RCAS only; no temporal history/jitter)* |
| **DragonPathTracer (MIS + NEE)** | Yes | CPU multi-thread | N/A (CPU ref) | Offline ref call | Primitive Cornell only | Capture button | No | 64-SPP Cornell | 64 SPP | **`CORE IMPLEMENTED`** *(needs 256/1024 SPP + shared scene parity)* |
| **DragonGeometry (DAG + VisBuffer 250M)** | Yes | `MESHLET_CLUSTER_CULL`, `VISBUFFER_DECODE` | Compute SSBOs | GPU Hi-Z indirect live; DAG/VisBuf isolated | Not tested on real high-poly glTF | Inspector | Partial | None on real meshes | Synthetic DAG | **`GPU VERIFIED`** *(isolated from main scene rasterizer)* |
| **DragonTexture (8K Virtual Texturing)** | Yes | `VT_PAGE_TRANSLATE_WGSL` | Compute SSBO | Isolated test | Not live on streaming camera | Tab 8 UI | Partial | Synthetic tile bench | Static 100% hit | **`GPU VERIFIED`** *(static working set only)* |
| **DragonLighting (Cascaded DDGI / ReSTIR)** | Yes | `SCENE_WGSL` SH/IBL + compute | Buffers | SH/IBL live; Cascaded DDGI/ReSTIR CPU-eval | Untested on multi-room interiors | Tab 3 UI | Yes | None A/B | Unit tests | **`CORE IMPLEMENTED`** *(needs A/B interior verification)* |
| **DragonShadows (CSM / PCSS / VSM)** | Yes | `SCENE_WGSL` CSM + `VSM_ATLAS_SAMPLE` | Shadow map + VSM SSBO | CSM live; VSM isolated | Untested on foliage/grates | Tab 3 UI | Yes | Basic boxes | Included in raster | **`RUNTIME INTEGRATED`** *(CSM)* / **`GPU VERIFIED`** *(VSM)* |
| **DragonCharacter (Skin/Eye/Hair/Cloth)** | Yes | `SCENE_WGSL` 9 models | Material params | Yes | Primitive mannequin only | Tab 7 UI | Yes | Sphere+box mannequin | N/A | **`PARTIAL`** *(never verified on rigged real humanoid)* |
| **DragonAnime (Cel / SDF / Outline / Halftone)** | Yes | `SCENE_WGSL` + `ANIME_OUTLINE_HALFTONE` | Post/scene | Cel live; outline compute isolated | Boxy Torii scene | Tab 7 UI | Yes | Low-poly courtyard | N/A | **`PARTIAL`** *(needs stylized rigged characters & curated anime environments)* |
| **DragonWater (3-Cascade FFT / Caustics)** | Yes | `WATER_CAUSTICS_WGSL` + water pass | Displaced mesh | Yes (ocean scenes) | Primitive lighthouse/buoys | Tab 5 UI | Yes | Stormy ocean PNG | N/A | **`VISUALLY VERIFIED` / `PARTIAL`** *(needs realistic coastline/refraction/foam)* |
| **DragonFX (Bitonic Sort / Curl / Half-Res)** | Yes | `DRAGONFX_BITONIC_SORT`, `CURL_SDF`, `vfx_upsample` | Compute + half-res RT | Half-res live; sort/curl GPU tests | 288 procedural emitters | Tab 2 UI | Yes | Minimal in 12 PNGs | GPU tests | **`GPU VERIFIED` / `PARTIAL`** |
| **DragonVault (1,564 Assets)** | N/A | Procedural thumbnail rasterizer | Disk PNGs | Catalog API | Procedural/preset heavy (few real 3D meshes) | Vault Browser | Yes | Contact sheet | Audit | **`ASSET VERIFIED` / `PARTIAL`** *(needs real 3D models, PBR sets & HDRIs)* |
| **Long-Running Soak Test** | N/A | Full renderer | `DEVICE_LOCAL` | 240 steps (`3.91 s`) | Primitive scenes | CLI only | JSON | N/A | 3.91 s | **`PARTIAL`** *(smoke test only; not 30m/1h soak)* |
| **Khronos Vulkan Validation Layers** | N/A | `VK_LAYER_KHRONOS_validation` | Host DLL | Loader wired | N/A | Diagnostics | N/A | N/A | N/A | **`BLOCKED`** *(host Windows Admin UAC required for LunarG SDK)* |
