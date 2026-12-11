# MANDATO 39 — Baseline & Audit of Mandato 38 (WS00)

Date: 2026-12-12
Branch: `feature/mandato-39-visual-fidelity`
Worktree: `C:\Users\Marco\RedDragonEngine-M39`
Base Commit (`main`): `74d32f0583c6f2b238002fbabe4d5cc4827cecce` (includes Michele's Mandato 37/38 through `7076a08` + Marco's P01 merge)
Cargo Target Dir: `D:\rde-p01-target`
Evidence Dir: `D:\rde-m39-evidence`

## 1. Workstation Verification (Actual Hardware Executed On)

| Item | Verified Value |
|---|---|
| CPU | Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz (6C/12T) |
| RAM | 31.96 GB |
| GPU | **NVIDIA GeForce RTX 3060 (12 GB)** *(Note: benchmarks on this workstation reflect RTX 3060 12 GB, NOT RTX 5060 Ti 16 GB)* |
| OS | Windows |
| Drive `D:` | Free ~261 GB (used for Cargo target & M39 evidence) |
| `C:\Users\Michele\Desktop\Asset` | **Not present on this workstation** |
| `D:\materiale-per-engine` | Present (read-only): 5,924 files / 18,423.15 MB (`5,468 .fbx`, `207 .jpg`, `93 .png`, `30 .exr`, `19 .glb`, `11 .TGA`) |
| `assets/` (in-repo) | Present: 57 files / 166.79 MB (`30 .png`, `9 .glb`, `8 .hdr`, `6 .json`, `3 .fbx`) |

## 2. Mandato 38 Subsystem Classification (WS00 Baseline)

| Technology | M38 Status | Notes |
|---|---|---|
| Vulkan Core Pipeline & RenderGraph | `PRODUCTION_READY` | Stable on RTX 3060 & RTX 5060 Ti; 0 validation regressions |
| Raster PBR Renderer (`shaders.rs`, `material_brdf.wgsl`) | `IMPLEMENTED_LIVE` | GGX + Turquin multiscatter + Charlie sheen + Aniso + Thin-film; needs Lagarde specular occlusion, dual-lobe clear coat energy attenuation, POM self-shadow, SSS wrap |
| RTX Hybrid (`vulkan/rtx_production.rs`) | `IMPLEMENTED_LIVE` | Static history invalidation on light change, `cast_shadows` respected; SVGF denoiser needs roughness-aware reflection & firefly clamp |
| Path Tracer (`path_tracer.rs`) | `IMPLEMENTED_LIVE` | Converges 64–1,024 SPP on calibration scenes |
| Reflections / SSR (`vulkan/raster_resolve.wgsl`) | `PARTIAL` | SSR confidence diagnostic live; beauty HDR specular separation pending |
| Raster GI (`gi.rs`) | `PARTIAL` | Linear probe cube with AABB occlusion; not full per-pixel DDGI |
| HDRI & IBL (`hdri_studio.rs`, `ibl.rs`, `vulkan/env_ibl.rs`) | `IMPLEMENTED_LIVE` | Shared sky & scene grading |
| Anti-Aliasing & TAA (`vulkan/raster_motion.wgsl`, `raster_resolve.wgsl`) | `IMPLEMENTED_LIVE` | Motion vectors + reactive masks; needs variance clipping tuning & upscaler capability matrix |
| Post-Processing & Tone Mapping (`tonemap.wgsl`, `color_grading.rs`, `post_process.rs`) | `IMPLEMENTED_LIVE` | ACES, AgX, Filmic, Reinhard, Neutral; needs physical camera EV100/DoF/bloom/local contrast cohesion |
| DragonGeometry (`engine_core/dragon_geometry.rs`, `vulkan/mesh_clusters.rs`) | `PARTIAL` | Static cluster hierarchy & conservative raster traversal live |
| Compute Skinning (`vulkan/compute_skinning.rs`, `gpu_skinning.rs`) | `PRODUCTION_READY` | Verified parity with CPU readback on Vulkan |
| Character Shading (`character_shading.rs`) | `IMPLEMENTED_LIVE` | Verified on Vulkan (`mandato26b_character_shading_on_vulkan`) |
| DragonWater (`water.rs`, `vulkan/dragon_fluid_pass.rs`) | `IMPLEMENTED_LIVE` | Verified on Vulkan (`mandato27_dragon_water_on_vulkan`, caustics) |
| Stylized / Anime (`stylized_anime.rs`) | `IMPLEMENTED_LIVE` | Outline SDF verified on Vulkan (`mandato30_anime_outline_sdf_on_vulkan`) |
| DLSS / FSR / XeSS SDKs | `MISSING` | Hardware RTX capable, but native third-party SDK binaries are NOT integrated; DragonTSR temporal path is available |

## 3. Baseline GPU Test Results (RTX 3060 12 GB, `74d32f0`)

- `cargo test -p engine_render`: **121 passed, 0 failed** (CPU/unit)
- `cargo test -p engine_render -- --ignored --test-threads=1`: **26 passed, 0 failed** (real Vulkan GPU execution on RTX 3060 in 20.86s)
