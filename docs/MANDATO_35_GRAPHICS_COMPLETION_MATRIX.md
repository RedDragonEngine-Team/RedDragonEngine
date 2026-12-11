# MANDATO 35 — Graphics Technology Completion Matrix (`WS00`, `WS50`)

## 1. Tassonomia Rigorosa di Classificazione
Nessuna percentuale arbitraria di equivalenza con Unreal Engine viene dichiarata. Ogni tecnologia è classificata esclusivamente secondo la tassonomia verificata:
`NOT_IMPLEMENTED` · `SCAFFOLD_ONLY` · `PARTIAL` · `IMPLEMENTED` · `LIVE_INTEGRATED` · `GPU_VERIFIED` · `VISUALLY_VERIFIED` · `EDITOR_READY` · `PRODUCTION_VERIFIED`.

---

## 2. Matrice Completa di Completamento Tecnologico post-Mandato 35

| Area / Workstream | Tecnologia | Stato M34 | Stato Finale M35 | Evidenza Tecnica / Limiti Residui |
|---|---|---|---|---|
| `WS01`–`WS03` | Semantic Asset & OpenEXR Classifier (`18` HDRI vs `12` PBR `.exr`) | `NOT_IMPLEMENTED` | **`PRODUCTION_VERIFIED`** | `semantic_classifier.rs`: `0` falsi positivi HDRI, decodifica `Y:HALF` flat-layer + DDC ORM cooking |
| `WS05` | Unified Render Scene Representation (`CanonicalCameraRig`, `CanonicalMaterialSemantic`, `CanonicalPunctualLight`) | `PARTIAL` | **`PRODUCTION_VERIFIED`** | `unified_scene.rs` condiviso tra Raster, Hardware RTX e CPU Path Tracer |
| `WS06` | Camera, FOV `60°`, Vulkan Y-Down Reprojection & Overlay Suppression Parity | `PARTIAL` | **`PRODUCTION_VERIFIED`** | Risolti FOV `45°→60°` nel Path Tracer, griglia editor off nei test scientifici e doppio Y-flip in SVGF/TSR |
| `WS07` | Unified DragonMaterial (`1024`-slot RTX Bindless Textures, ORM, IOR, Specular) | `PARTIAL` (`128` cap) | **`PRODUCTION_VERIFIED`** | `161/161` texture risolte nel villaggio (`0` overflow), risolto asfalto bianco in RTX |
| `WS08` | Physically Coherent BRDF/BTDF (GGX, Smith Aniso, Turquin MS, Charlie Sheen, ClearCoat, Exact Fresnel) | `GPU_VERIFIED` | **`PRODUCTION_VERIFIED`** | Conservazione energetica emisferica verificata (`R ≤ 1.0`, `0` NaN/Inf) |
| `WS09` | Unified Linear HDR Color Management (IEC 61966-2-1 sRGB OETF, Linear Data Maps, Dynamic `ToneMapperKind`) | `PARTIAL` | **`PRODUCTION_VERIFIED`** | `ACES`, `AgX`, `Filmic`, `Reinhard`, `Neutral`, `Artistic` allineati CPU/GPU + readback FP16 scene-linear |
| `WS10` | MikkTSpace, glTF `+Y` Normal Handedness & `object_to_world` RTX Tangent Basis | `PARTIAL` | **`VISUALLY_VERIFIED`** | `-dpdv` `+Y` OpenGL handedness + trasformazione `object_to_world` / $M^{-T}$ su istanze scalate/specchiate |
| `WS11` | Material Shader Specialization (`MaterialFeatureFlags`, Uniform Warp Branching, Tex-Fetch Skip) | `NOT_IMPLEMENTED` | **`PRODUCTION_VERIFIED`** | `-20%`..`-40%` frame time GPU Raster su `interior` e `characters` senza variant explosion |
| `WS12` | Photometric Lighting (`Lux`, `Candela`, `Lumen`, `EV100`, Kelvin, `photometric_calibration_mode`) | `PARTIAL` | **`VISUALLY_VERIFIED`** | Rimossa Rect-light `"Key"` cablata; 64 luci canoniche in RTX + fattore solare $\pi \cdot 1.15$ unificato |
| `WS13` | `KHR_lights_punctual` glTF 2.0 Importer & ECS Spawning | `NOT_IMPLEMENTED` | **`PRODUCTION_VERIFIED`** | `14` luci importate in `Cozy Stone Village House.glb`, `1` in `modernlivingroom.glb` + 4 politiche `GltfLightImportMode` |
| `WS14` | HDRI Studio Advanced (DDC v2, Solid-Angle Downsample, Sun Extraction, 8 `HdriProfessionalPreset`) | `VISUALLY_VERIFIED` | **`PRODUCTION_VERIFIED`** | Tutte le 18 HDRI 4K `.exr` validate e integrate in Raster, RTX e Path Tracer |
| `WS15` | Coherent Indirect Illumination (Multi-Bounce AO, Lagarde Specular Occlusion, 1/2-Bounce RayQuery GI) | `PARTIAL` | **`VISUALLY_VERIFIED`** | DDGI dinamico a probe e ReSTIR GI rimangono pianificati per **Mandato 37** |
| `WS16`–`WS17` | Unified Transparency & 2-Interface Snell Refraction + TIR + Beer-Lambert + Colored Transparent Shadows | `PARTIAL` (vetro opaco RTX) | **`VISUALLY_VERIFIED`** | Doppia interfaccia reale in RTX e Path Tracer; approssimazione IBL Snell in Raster; caustiche `NOT_IMPLEMENTED` |
| `WS18` & `WS32` | 27 `ProfessionalMaterialPreset` + Read-Only PBR Folder Auto-Import (`25` set utente) | `PARTIAL` | **`EDITOR_READY` / `PRODUCTION_VERIFIED`** | Separazione rigorosa `is_user_local_asset` vs preset distribuibili + cooking DDC ORM |
| `WS19` & `WS35` | Multilayer Automotive Paint & Industrial Product Visualization Studio | `PARTIAL` | **`VISUALLY_VERIFIED`** | Validati `CarPaint`, vetro, cromo e scan industriali 1M-tri/8K; nessun CAD auto full-scale nell'inventario locale |
| `WS20`–`WS25` | Shared Per-Mesh Compacted BLAS + Hardware Multi-Instance TLAS + 4-Tier Incremental AS | `NOT_IMPLEMENTED` (world-flattened) | **`PRODUCTION_VERIFIED`** | Villaggio 14,3M tri: BLAS+TLAS `1.613,5 → 10,36 MiB` (**`-99,36%`**), VRAM `7.694 → 3.319 MiB` (**`-56,86%`**), `61,0 FPS` 1080p RTX; scalabilità verificata `1 → 10.000` istanze |
| `WS26` | CPU/GPU Sync Separation, Decoupled Hierarchical Signatures & Explicit Vulkan Memory Barriers | `PARTIAL` | **`GPU_VERIFIED`** | `0,596 ms` CPU prepare su 491 istanze; streaming multi-queue asincrono pianificato per **Mandato 36** |
| `WS27`–`WS29` | Unified CPU Reference Path Tracer (Binary BVH, Unbiased MIS, `64..1024 SPP` + Independent Seeds) | `PARTIAL` (`FOV 45°`, no BVH) | **`PRODUCTION_VERIFIED`** | `PSNR 36,34 dB` e `SSIM 0,9186` a `512 vs 1024 SPP`, `0` NaN/firefly |
| `WS30` & `WS40` | Image Quality Validation Suite 2.0 & Visual Comparison Lab 2.0 | `PARTIAL` | **`PRODUCTION_VERIFIED`** | Gate `validate_scientific_alignment` + Camera/Exposure Lock reali + metriche lineari & display |
| `WS31` | glTF/GLB Importer Hardening (`KHR_materials_specular`, `KHR_lights_punctual`, MikkTSpace) | `GPU_VERIFIED` | **`PRODUCTION_VERIFIED`** | `FBX` / `USD` / `.blend` / `Draco` / `Meshopt` dichiarati onestamente `NOT_IMPLEMENTED` |
| `WS33`–`WS36`, `WS48`–`WS49` | Photorealistic Showcase 2.0 (Architecture, Character, Product, 7 Regression Scenes, 24f Sequence) | `VISUALLY_VERIFIED` | **`VISUALLY_VERIFIED`** | 29 contact sheet lossless 1080p/1440p/4K + 5,28M tri inquadrati a `52,6 FPS` RTX |
| `WS37`–`WS39` | Dragon Graphics Studio 2.0 (13 Studios incl. Material Inspector 2.0 & Live RTX Profiler) | `EDITOR_READY` | **`EDITOR_READY`** | Collegato ai contatori reali `RtxProfilerTelemetry` e `VK_EXT_memory_budget` |
| `WS43`–`WS45` | Khronos Vulkan Validation (`Core`, `Sync`, `BestPractices`, `GPU-AV`) & Extended 60m Soak | `GPU_VERIFIED` | **`PRODUCTION_VERIFIED`** | `0` errori e `0` sync violations su tutte le configurazioni sulla revisione finale |
