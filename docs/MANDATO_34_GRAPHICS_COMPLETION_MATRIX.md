# Mandato 34 — Graphics Completion Matrix

Classificazione rigorosa e verificata direttamente sul codice, su GPU reale (RTX 3060 12 GB) e tramite screenshot/metriche. Nessuna tecnologia `SCAFFOLD_ONLY` è promossa a `LIVE_INTEGRATED` e non vengono assegnate percentuali arbitrarie di equivalenza a Unreal Engine.

| Tecnologia | Stato M33 (Audit Iniziale) | Stato M34 (Verificato) | Note di Verifica / Gap Residui |
|---|---|---|---|
| **Vulkan Core Renderer & RenderGraph** | `LIVE_INTEGRATED` | **`GPU_VERIFIED`** | 0 errori / 0 warning con `VK_LAYER_KHRONOS_validation` + sync validation |
| **GPU Resource Lifetime & Scene Unload** | `PARTIAL` | **`GPU_VERIFIED`** | 3 leak VRAM risolti + UAF `pre_plate_cache` risolto + `drain_deferred` immediato; 0 leak in 76,440 frame / 49 switch |
| **Memory Budgeting (`VK_EXT_memory_budget`)** | `NOT_IMPLEMENTED` | **`GPU_VERIFIED`** | Query OS reale + 6 tier VRAM (`4..16+ GB`) con ≥15% headroom + UI live |
| **HDRI Studio & OpenEXR Pipeline** | `NOT_IMPLEMENTED` | **`PRODUCTION_VERIFIED`** | EXR/HDR, solid-angle downsample, 6-mip GGX Rayon, SH9, DDC validato, live Raster+RTX+Editor |
| **PBR Material System (`DragonMaterial`)** | `PARTIAL` | **`VISUALLY_VERIFIED`** | Metallic/Roughness, ClearCoat, Anisotropy, Sheen, Iridescence, Refractive Transmission, TwoSidedFoliage, Skin SSS live in Raster (`10_pbr_material_laboratory`) |
| **Shadow System (PCF + Normal Bias + RT)** | `LIVE_INTEGRATED` | **`VISUALLY_VERIFIED`** | Slope-adaptive normal-offset bias + shadow casting `sm=7..12` + RT shadows; VSM resta `SCAFFOLD_ONLY` |
| **Hardware RTX (`PersistentRtxEngine`)** | `GPU_VERIFIED` | **`GPU_VERIFIED`** | O(1) scene key + `descriptors_dirty` (24→6 write) + `release_scene_accel`; manca ancora TLAS multi-istanza (BLAS condivisi) e BLAS compaction |
| **Temporal Denoising (RTX)** | `GPU_VERIFIED` | **`GPU_VERIFIED`** | ~0.41–0.61 ms a 1080p; denoising separato per componente (diffuse/spec/AO/shadows) ancora `PARTIAL` |
| **DragonTSR (Temporal Upscaling)** | `GPU_VERIFIED` (harness) | **`GPU_VERIFIED`** | Quality/Balanced/Performance misurati 1440p/4K su RTX 3060 (+10–17% 1% low); integrazione nativa nel viewport editor resta `PARTIAL` |
| **External Upscalers (DLSS / FSR / XeSS)** | `SCAFFOLD_ONLY` | **`SCAFFOLD_ONLY`** | Solo astrazioni/interfacce modulari; nessun SDK proprietario esterno integrato |
| **Character Rendering (Skin/Rigging/Anime)** | `PARTIAL` | **`VISUALLY_VERIFIED`** | Skin SSS + rest-pose LBS con guardia rig degeneri + trasformazione tangenti + cel-shading anime verificati su `fsb_operator`, `base_mesh`, `Fox` |
| **Vegetation Rendering** | `PARTIAL` | **`VISUALLY_VERIFIED`** | `TwoSidedFoliage` backlit transmission + wind + instancing; impostor/LOD vegetazione densa `PARTIAL` |
| **Water, Reflections & Refraction** | `PARTIAL` | **`VISUALLY_VERIFIED`** | Riflessioni ibride HDRI+RTX + Snell refraction + acqua verificati in `06_water_and_reflections`; caustiche/underwater shading `NOT_IMPLEMENTED` |
| **glTF 2.0 Importer (`engine_assets`)** | `LIVE_INTEGRATED` | **`GPU_VERIFIED`** | Instancing preservato (700 MB → 46.9 MB), rest-pose LBS + tangenti, `KHR_materials_unlit`, 3/3 test; Draco/Meshopt/KTX2 runtime `PARTIAL` |
| **Dragon Graphics Studio (Editor)** | `PARTIAL` | **`EDITOR_READY`** | Sync bidirezionale pulito (`pull_from_renderer`), 20 Debug Views, A/B split, HDRI live, ToneMapper, Adaptive FPS, telemetria VRAM reale |
| **Path Tracer Reference + IQ Suite** | `PARTIAL` | **`VISUALLY_VERIFIED`** | 64/128/256 SPP CPU + PSNR/SSIM/RMSE/heatmap 4×; 512/1024 SPP e FLIP non eseguiti |
| **DragonGeometry (Meshlets / Cluster DAG)** | `PARTIAL` | **`PARTIAL`** | Frustum/indirect culling live; meshlet DAG + Hi-Z occlusion compaction ancora non cablati nel pass principale |
| **Visibility Buffer Rendering** | `NOT_IMPLEMENTED` | **`SCAFFOLD_ONLY`** | Non ancora cablato come G-buffer alternativo nel renderer principale |
| **Dragon Virtual Texturing (Sparse VT)** | `SCAFFOLD_ONLY` | **`SCAFFOLD_ONLY`** | Hardware sparse residency rilevata sulla RTX 3060 ma non ancora cablata nel pass PBR live |
| **Dynamic GI (DDGI Probe Volumes)** | `SCAFFOLD_ONLY` | **`SCAFFOLD_ONLY`** | Live GI attuale basata su HDRI SH9 / ambient cube (Raster) e Hardware Ray Query (RTX); DDGI probe volumes restano scaffold |
| **ReSTIR DI / GI** | `SCAFFOLD_ONLY` | **`SCAFFOLD_ONLY`** | Reservoir/test isolati presenti; non integrato nel renderer principale |
