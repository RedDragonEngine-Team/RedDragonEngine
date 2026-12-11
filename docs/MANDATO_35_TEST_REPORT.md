# MANDATO 35 — Complete Automated Test & Static Analysis Report (`WS46`)

## 1. Stato di Classificazione
- **Automated Test Suite (`cargo fmt`, `cargo check --all-targets`, `cargo clippy`, `cargo test --release --workspace`, `cargo test --release --ignored` GPU) (`WS46`)**: **`PRODUCTION_VERIFIED` / `GPU_VERIFIED`**
- **Log Completi**:
  - [`docs/benchmarks/mandato35/Validation/cargo_test_workspace.log`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Validation/cargo_test_workspace.log)
  - [`docs/benchmarks/mandato35/Validation/cargo_test_ignored_gpu.log`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Validation/cargo_test_ignored_gpu.log)
  - [`docs/benchmarks/mandato35/Validation/clippy_m35.log`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/Validation/clippy_m35.log)

---

## 2. Riepilogo Esecuzione Comandi Obbligatori (`WS46`)

Tutti i comandi sono stati eseguiti sulla revisione finale post-revisione `WS47`, senza rimuovere alcun test esistente e senza allentare soglie:

| Comando Eseguito | Exit Code | Risultato |
|---|---:|---|
| `cargo fmt --all -- --check` | **`0`** | `100%` formattazione conforme su tutto il workspace |
| `cargo check --workspace --all-targets --offline` | **`0`** | Compilazione pulita di tutti i crate, binari, esempi e target di test |
| `cargo clippy --offline -p engine_core -p engine_assets -p engine_render -p engine_editor -p dragon_graphics_ultimate` | **`0`** | `0` errori su tutti i crate modificati nel Mandato 35 (solo 3 warning `dead_code` preesistenti M31 su `StudioDebugView` in `engine_editor`) |
| `cargo test --release --workspace --offline` | **`0`** | **`712` test superati, `0` falliti** su tutti i 18 crate del workspace |
| `cargo test --release -p engine_render --offline -- --ignored` | **`0`** | **`25` test GPU Vulkan superati, `0` falliti** su NVIDIA GeForce RTX 3060 |
| **Totale Test Automatici Eseguiti** | **`0`** | **`737` test superati, `0` falliti** |

---

## 3. Dettaglio Test per Crate (`cargo test --release --workspace --offline`)

| Crate / Target | Test Passati | Falliti | Copertura Specifica Mandato 35 |
|---|---:|---:|---|
| `engine_core` | **66** | 0 | `ProfessionalMaterialPreset` (27 preset), `Material` graph/instances, asset deduplication, architectural boundaries |
| `engine_assets` (lib + `m34_gltf_import_options`) | **50** (`46 + 4`) | 0 | `semantic_classifier::distinguishes_equirect_hdri_from_single_channel_and_normal_exr`, `khr_lights_punctual_and_specular_extension_modes`, `gltf_extension_classification_never_overstates_deserialized_only`, instancing & MikkTSpace |
| `engine_render` (lib unit & SPIR-V) | **117** | 0 | `canonical_camera_ray_projection_roundtrip_subpixel_exact`, `scientific_alignment_rejects_fov_or_overlay_mismatch`, `brdf_hemisphere_energy_conservation_and_no_nan`, `build_pt_scene_from_world_preserves_exact_camera_fov_and_independent_seeds_converge`, `decoupled_signatures_detect_direct_ecs_transform_and_material_mutations`, tutti gli shader WGSL→SPIR-V 1.4 (`naga 28.0`) |
| `engine_render` (`--ignored` Vulkan GPU) | **25** | 0 | `shared_blas_multi_instance_compaction_and_incremental_tiers_on_vulkan` (`1 → 10.000` istanze), `svgf_reprojection_motion/depth/surface_on_vulkan` (NDC Vulkan Y-down), `shared_material_normal_on_vulkan`, `shared_d_ggx_on_vulkan`, `mandato31_brdf_energy_aniso_sheen_iridescence_on_vulkan` |
| `engine_editor` | **42** | 0 | `dragon_graphics_studio_default_graph_and_m35_presets_validate`, inspector undo/redo, DragonVault packager |
| `engine_gameplay` (lib + scenes) | **146** (`141 + 5`) | 0 | Nessuna regressione runtime gameplay/combattimento/veicoli/AI |
| `engine_world` | **85** | 0 | Streaming, geometria parametrica, LiDAR, vegetazione |
| `engine_physics` | **55** | 0 | Material physics SI, Rapier3D, collisioni |
| `engine_scripting` | **48** | 0 | DragonScript & Blueprint VM |
| `engine_ui` | **34** | 0 | Retained/Immediate UI & layout |
| `engine_animation` | **22** | 0 | Skinning, IK, retargeting |
| `engine_runtime` (`dragonfx_demo` + `main`) | **17** (`13 + 4`) | 0 | Runtime & VFX |
| `engine_audio` | **12** | 0 | Spatial audio & mixer |
| `plugin_survival_horror` | **7** | 0 | Isolamento plugin intatto |
| `engine_ai` | **5** | 0 | Reflection & MCP tools |
| `engine_cli` | **5** | 0 | Cross-subsystem CLI validation |
| `dragon_graphics_ultimate` | **1** | 0 | `frame_stats_percentiles_and_lows` |

---

## 4. Test Non Eseguiti / Esclusi per Vincolo
- **`MetallariVsTruzzi`**: escluso al 100% dal perimetro come prescritto dalla Sezione 1 dei vincoli operativi inderogabili.
