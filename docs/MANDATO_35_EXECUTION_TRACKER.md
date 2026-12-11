# MANDATO 35 — Execution Tracker (`WS00`–`WS50`)

- **Commit iniziale**: `30b19c2`
- **Hardware**: Intel Core i7-8700K (6C/12T), NVIDIA GeForce RTX 3060 12 GB, 32 GB DDR4, Windows 11, Vulkan `1.4.341`, Rust `1.100.1`
- **Perimetro escluso**: `MetallariVsTruzzi` (100% intatto), `D:\materiale-per-engine` (100% sola lettura)

| Workstream | Descrizione | Stato | Evidenza Principale |
| :--- | :--- | :--- | :--- |
| **WS00** | Verifica integrità Mandato 34 | `PRODUCTION_VERIFIED` | `MANDATO_35_PREVIOUS_COMMIT_VERIFICATION.md` |
| **WS01** | Inventario completo asset (280 file, SHA-256) | `PRODUCTION_VERIFIED` | `MANDATO_35_USER_ASSET_INVENTORY.md` |
| **WS02** | Gestione intelligente asset mancanti | `PRODUCTION_VERIFIED` | `MANDATO_35_ASSET_COMPATIBILITY_REPORT.md` |
| **WS03** | Classificazione semantica HDRI/EXR/PBR | `PRODUCTION_VERIFIED` | `crates/engine_assets/src/semantic_classifier.rs` |
| **WS04** | Baseline riproducibile (`30b19c2`) | `PRODUCTION_VERIFIED` | `docs/benchmarks/mandato35/Baseline/benchmark_matrix.csv` |
| **WS05** | Unified Render Scene Architecture | `LIVE_INTEGRATED` | `crates/engine_render/src/unified_scene.rs` |
| **WS06** | Correzione Camera, Projection & Scene Parity | `VISUALLY_VERIFIED` | `MANDATO_35_CAMERA_PARITY_REPORT.md` |
| **WS07** | Unified DragonMaterial Architecture | `VISUALLY_VERIFIED` | `MANDATO_35_MATERIAL_PARITY_REPORT.md` |
| **WS08** | BRDF fisicamente coerenti | `GPU_VERIFIED` | `crates/engine_render/src/vulkan/material_brdf.wgsl` |
| **WS09** | Color Management professionale | `GPU_VERIFIED` | `MANDATO_35_COLOR_MANAGEMENT_REPORT.md` |
| **WS10** | Normal map, tangent space e geometria | `GPU_VERIFIED` | `MANDATO_35_NORMAL_TANGENT_REPORT.md` |
| **WS11** | Material Shader Specialization | `GPU_VERIFIED` | `MANDATO_35_SHADER_SPECIALIZATION_REPORT.md` |
| **WS12** | Illuminazione fisica e fotometrica | `LIVE_INTEGRATED` | `MANDATO_35_PHOTOMETRIC_LIGHTING_REPORT.md` |
| **WS13** | Importazione `KHR_lights_punctual` | `GPU_VERIFIED` | `crates/engine_assets/src/gltf_importer.rs` |
| **WS14** | HDRI Studio Advanced | `VISUALLY_VERIFIED` | `MANDATO_35_HDRI_REPORT.md` |
| **WS15** | Illuminazione indiretta coerente | `VISUALLY_VERIFIED` | `MANDATO_35_GLOBAL_ILLUMINATION_REPORT.md` |
| **WS16** | Unified Transparency System | `VISUALLY_VERIFIED` | `MANDATO_35_TRANSPARENCY_REFRACTION_REPORT.md` |
| **WS17** | Rifrazione fisicamente plausibile | `VISUALLY_VERIFIED` | `crates/engine_render/src/vulkan/rtx_production.rs` |
| **WS18** | Material Library professionale (27 preset) | `EDITOR_READY` | `crates/engine_core/src/material.rs` |
| **WS19** | Automotive / Industrial Product Showcase | `VISUALLY_VERIFIED` | `MANDATO_35_SHOWCASE_REPORT.md` |
| **WS20** | Audit completo `PersistentRtxEngine` | `PRODUCTION_VERIFIED` | `MANDATO_35_RTX_ARCHITECTURE_REPORT.md` |
| **WS21** | BLAS condivisi per-mesh | `GPU_VERIFIED` | `MANDATO_35_BLAS_TLAS_REPORT.md` |
| **WS22** | TLAS multi-istanza (1..10.000 istanze) | `GPU_VERIFIED` | `docs/benchmarks/mandato35/RTX/rtx_instance_scaling.csv` |
| **WS23** | BLAS compaction & memory optimization | `GPU_VERIFIED` | `MANDATO_35_RTX_MEMORY_REPORT.md` |
| **WS24** | Incremental Acceleration Structure Updates | `GPU_VERIFIED` | `crates/engine_render/src/vulkan/rtx_production.rs` |
| **WS25** | RTX memory stress con asset reali | `GPU_VERIFIED` | `docs/benchmarks/mandato35/RTX/rtx_stress_report.json` |
| **WS26** | Riduzione overhead CPU e sincronizzazione | `GPU_VERIFIED` | `MANDATO_35_CPU_GPU_SYNCHRONIZATION_REPORT.md` |
| **WS27** | Unified Path Tracer Reference | `VISUALLY_VERIFIED` | `MANDATO_35_PATH_TRACER_REPORT.md` |
| **WS28** | Path Tracing avanzato (NEE/MIS/BVH) | `GPU_VERIFIED` | `crates/engine_render/src/path_tracer.rs` |
| **WS29** | Convergence benchmark (`64..1024 SPP`) | `VISUALLY_VERIFIED` | `pathtracer_convergence_m35.json` |
| **WS30** | Image Quality Validation Suite 2.0 | `PRODUCTION_VERIFIED` | `MANDATO_35_IMAGE_QUALITY_REPORT.md` |
| **WS31** | Importer Production Hardening | `PRODUCTION_VERIFIED` | `MANDATO_35_IMPORTER_REPORT.md` |
| **WS32** | Material Set Auto Import + DDC Cooking | `GPU_VERIFIED` | `crates/engine_assets/src/semantic_classifier.rs` |
| **WS33** | Architecture Photorealistic Showcase | `VISUALLY_VERIFIED` | `MANDATO_35_SHOWCASE_REPORT.md` |
| **WS34** | Character Photorealistic Showcase | `VISUALLY_VERIFIED` | `MANDATO_35_SHOWCASE_REPORT.md` |
| **WS35** | Automotive / Product Showcase | `VISUALLY_VERIFIED` | `MANDATO_35_SHOWCASE_REPORT.md` |
| **WS36** | Environment Showcase & Regression Scenes | `VISUALLY_VERIFIED` | `MANDATO_35_SHOWCASE_REPORT.md` |
| **WS37** | Dragon Graphics Studio 2.0 | `EDITOR_READY` | `crates/engine_editor/src/dragon_graphics_studio.rs` |
| **WS38** | Material Inspector avanzato | `EDITOR_READY` | `MANDATO_35_EDITOR_INTEGRATION_REPORT.md` |
| **WS39** | RTX Profiler e Memory Inspector | `EDITOR_READY` | `MANDATO_35_EDITOR_INTEGRATION_REPORT.md` |
| **WS40** | Integrated Visual Comparison Lab 2.0 | `EDITOR_READY` | `MANDATO_35_EDITOR_INTEGRATION_REPORT.md` |
| **WS41** | Benchmark prestazionali completi (`postopt`) | `GPU_VERIFIED` | `docs/benchmarks/mandato35/PostOpt/benchmark_matrix.csv` |
| **WS42** | Obiettivi prestazionali | `GPU_VERIFIED` | `MANDATO_35_PERFORMANCE_BENCHMARKS.md` |
| **WS43** | Vulkan Validation completa (3 config) | `GPU_VERIFIED` | `MANDATO_35_VULKAN_VALIDATION_REPORT.md` |
| **WS44** | Stabilità e resource lifetime | `GPU_VERIFIED` | `MANDATO_35_VULKAN_VALIDATION_REPORT.md` |
| **WS45** | Soak test estesi (~14,7m / 5m+ completati) | `PARTIAL` | `MANDATO_35_SOAK_TEST_REPORT.md` |
| **WS46** | Test automatici (`737/737` passati) | `PRODUCTION_VERIFIED` | `MANDATO_35_TEST_REPORT.md` |
| **WS47** | Revisione indipendente multi-agente (3 subagenti) | `PRODUCTION_VERIFIED` | `MANDATO_35_MULTI_AGENT_REVIEW.md` |
| **WS48** | Dragon Photorealistic Showcase 2.0 (29 shot) | `VISUALLY_VERIFIED` | `MANDATO_35_SHOWCASE_REPORT.md` |
| **WS49** | Screenshot e sequenze dimostrative | `VISUALLY_VERIFIED` | `docs/benchmarks/mandato35/Showcase/` |
| **WS50** | Documentazione & Reportistica (35/35) | `PRODUCTION_VERIFIED` | `docs/MANDATO_35_*.md` |
