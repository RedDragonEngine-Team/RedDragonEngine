# Mandato 26 — DragonGraphics Advanced Visual Fidelity & GPU Production

**Data:** 2026-12-10  
**Branch:** `main` (base commit `8e692a8`)  
**Hardware di misura reale:**
- **CPU:** AMD Ryzen 9 9900X 12-Core Processor (63.6 GB RAM)
- **GPU:** NVIDIA GeForce RTX 5060 Ti (16,311 MiB VRAM, Driver `621.47`, Vulkan API `1.4.357`)
- **Estensioni Vulkan verificate:** `VK_KHR_ray_query = true`, `VK_KHR_acceleration_structure = true`, `VK_EXT_descriptor_indexing = true`, `VK_EXT_mesh_shader = true`, `VK_KHR_timeline_semaphore = true`, `VK_KHR_dynamic_rendering = true`, `VK_KHR_deferred_host_operations = true`, `subgroupSize = 32` (`11` ops)
- **Prerequisiti assenti sull'host (riportati in modo trasparente):**
  - `VULKAN_SDK` non impostato e `VK_LAYER_KHRONOS_validation = false` (validation layers non eseguibili senza LunarG Vulkan SDK installato).
  - Repository esterno `MetallariVsTruzzi` non clonato su questo PC (`metallari_vs_truzzi_gameplay_benchmark.loaded = false`).

---

## 1. Commit Incrementali su `main` (Fasi A–I)

| Fase | Commit | Descrizione |
|---|---|---|
| **Fase A** | `2c98129` | Baseline hardware e probe Vulkan su RTX 5060 Ti (`docs/benchmarks/mandato26/phase_a_baseline.json`) |
| **Fase B** | `4ee35c3` | Hi-Z GPU occlusion culling (`hiz_pass.rs`), selettore LOD per errore proiettato, `HiZCameraGuard` anti-disocclusione, priorità e cancellazione async streaming (`async_upload.rs`) |
| **Fase C** | `2e580d7` | DragonTemporal 2.0 TAA (`raster_resolve.wgsl`): velocity dilation 3×3 su closest-depth, **YCoCg variance clipping** (`gamma = 1.25`), Karis luma-weighted blend e sharpening sul segnale risolto |
| **Fase D** | `dc23df1` | DragonReflections (`reflections.rs`: Hi-Z SSR compute shader, Karis Split-Sum GGX BRDF Integration LUT, fallback gerarchico SSR → Probe → Sky IBL) + `AtmosphereScatteringParams` & 7 `CinematicMoodPreset` (`lighting_presets.rs`) |
| **Fase E** | `3561719` | DragonMaterials 2.0 (`character_shading.rs`: clear coat, transmission/IOR, anisotropia, sheen, SSS, weathering wetness/dirt/wear) + `CharacterShadingModel` (9 modelli generici + shader WGSL validato) |
| **Fase F** | `6100861` | DragonRTX Linear-HDR Hybrid Composition (`rtx_hybrid_compose.rs`: composizione selettiva per canale RT Shadows / RT Reflections / RT GI / RTAO prima del singolo tone-mapping) + `BlasTlasIncrementalTracker` |
| **Fase G** | `eebcc08` | DragonFX 3.0 (`dragonfx_ultra.rs`: classificazione half-res fill-rate-bound, bilateral upsample depth-aware WGSL, contatori verificabili) + DragonVault Studio Thumbnail Baker con cache invalidation `blake3` (`dragonvault.rs`) |
| **Fase H** | `70a443e` | Architettura 3D modulare (`visual_fidelity_presets.rs`: finestre/aperture incassate con davanzale, vetro e persiane 3D), Foliage wind/LOD/impostor e Kit PBR generico per veicoli |
| **Fase I** | *(questo commit)* | Verifiche release workspace, test GPU Vulkan reali, benchmark RTX 5060 Ti e matrice di verità |

---

## 2. Verifiche & Benchmark Reali su NVIDIA GeForce RTX 5060 Ti

### 2.1 Build, Clippy & Test Suite
- `cargo build --release --workspace --offline`: **PASS** (`BUILD_EXIT=0`, tutti i 17 crate compilati in Release).
- `cargo clippy --no-deps -p engine_render -p engine_assets -p engine_world --offline`: **0 warning** su tutti i nuovi moduli introdotti nel Mandato 26 (`hiz_pass.rs`, `reflections.rs`, `character_shading.rs`, `rtx_hybrid_compose.rs`, `visual_fidelity_presets.rs`, `dragonvault.rs` baker).
- `cargo test --release -p engine_render --offline`: **90 passed, 0 failed**.
- `cargo test --release -p engine_render --offline -- --ignored --nocapture` (test GPU reali su RTX 5060 Ti): **7 passed, 0 failed** in `0.37s`:
  - `shader_vulkan_tests::shared_d_ggx_on_vulkan`: PASS (`relative error = 2.569e-8`, integrale proiettato `0.99999993`)
  - `shader_vulkan_tests::shared_material_normal_on_vulkan`: PASS (RGB/BC5, UV specchiati/degeneri)
  - `volumetric::tests::height_fog_on_vulkan`: PASS (`Vulkan = 52.578545`, `CPU = 52.578545`)
  - `rtx_production::tests::svgf_reprojection_{depth,surface,motion}_on_vulkan`: **3/3 PASS**
  - `niagara::stylized_presets::tests::benchmark_particle_forces`: **1,000 particelle = `0.029 ms`**, **10,000 = `0.059 ms`**, **100,000 = `0.878 ms`**
- `cargo test --release --workspace --offline`: tutti i crate core/render/assets/world/animation/physics/ai/gameplay verdi; segnalato 1 fallimento preesistente in `engine_runtime --bin dragonfx-demo` (`tests::vault_effects_resolve_their_layers_and_skill_phases`, 12/13 passati) dove il test legge payload relativi dal cwd del binario.

### 2.2 Benchmark Reale Raster / Hybrid (`dragon_graphics_ultimate --benchmark-gpu`)
| Risoluzione | Profilo | Avg FPS | 1% Low FPS | Avg Frame (ms) | GPU Timestamp (ms) |
|---|---|---:|---:|---:|---:|
| **1080p** | Low (Raster Fast) | 1606.2 | 1100.6 | 0.623 | 0.489 |
| **1080p** | High (Discrete PBR+GI) | 1008.4 | 744.4 | 0.992 | 0.851 |
| **1080p** | RTX Hybrid | 1309.2 | 1032.3 | 0.764 | 0.632 |
| **1080p** | Ultra (Max Realtime) | 945.6 | 796.6 | 1.058 | 0.928 |
| **1440p** | High (Discrete PBR+GI) | 1024.3 | 920.9 | 0.976 | 0.860 |
| **1440p** | RTX Hybrid | 1283.0 | 789.0 | 0.779 | 0.634 |
| **1440p** | Ultra (Max Realtime) | 875.0 | 679.0 | 1.143 | 0.933 |
| **4K** | High (Discrete PBR+GI) | 987.6 | 805.5 | 1.013 | 0.863 |
| **4K** | RTX Hybrid | 1284.4 | 992.9 | 0.779 | 0.634 |
| **4K** | Ultra (Max Realtime) | 922.7 | 785.6 | 1.084 | 0.931 |

*Hardware BLAS/TLAS build (48,000 triangoli, 128 istanze): `0.370 ms`, `BLAS = 2.97 MB`, `TLAS = 40 KB`.*

### 2.3 Benchmark Reale Production Hardware RTX (`VK_KHR_ray_query` + Temporal SVGF-Lite, `--mandato21-part5`)
| Risoluzione | Raggi / frame | Avg GPU Total (ms) | RayQuery (ms) | SVGF (ms) | HDR Resolve (ms) | Effective GPU FPS | VRAM (MB) |
|---|---:|---:|---:|---:|---:|---:|---:|
| **720p** | 4,612,837 (5.0 rpp) | 1.841 | 1.588 | 0.201 | 0.053 | **543.1** | 91.0 |
| **1080p** | 10,369,611 (5.0 rpp) | 4.162 | 3.628 | 0.426 | 0.109 | **240.2** | 192.0 |
| **1440p** | 18,434,534 (5.0 rpp) | 7.874 | 6.345 | 1.208 | 0.321 | **127.0** | 333.5 |
| **4K** | 41,477,452 (5.0 rpp) | 16.985 | 14.682 | 1.870 | 0.432 | **58.9** | 737.8 |

### 2.4 Scalabilità Geometria BLAS/TLAS (`10K → 1M` triangoli su RTX 5060 Ti)
| Tier | Entità | Triangoli | Initial Build (ms) | Dynamic TLAS Refit (ms) | Steady BLAS/TLAS (ms) | Steady GPU Total (ms) | BLAS/TLAS VRAM (MB) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `10K_tris` | 15 | 10,764 | 0.269 | 0.012 | 0.00006 | 1.219 | 0.62 |
| `100K_tris` | 133 | 101,388 | 0.541 | 0.012 | 0.00003 | 1.465 | 5.82 |
| `500K_tris` | 653 | 500,748 | 1.420 | 0.013 | 0.00003 | 1.814 | 28.73 |
| `1M_tris` | 1,305 | 1,001,484 | 3.054 | 0.013 | 0.00006 | 2.126 | 57.46 |

*Stress test 20 scene switches: `no_unbounded_vram_growth = true` (`192.03 MB → 83.40 MB`).*

---

## 3. Matrice Finale di Verità (§26)

| Area | Stato | Cosa è implementato | Integrato nel runtime/editor | Testato | Limiti/gap reali | Prossimo passo |
|---|---|---|---|---|---|---|
| **GPU-Driven, Hi-Z Occlusion & Streaming** | **Completato (Core + Shader)** | `hiz_pass.rs` (downsample conservativo max-depth + occlusion cull compute WGSL), `HiZCameraGuard`, `select_lod_by_projected_error`, priorità/cancellazione `async_upload.rs` | Modulo esposto in `vulkan_renderer::hiz_pass` e `async_upload` | Unit test + compilazione SPIR-V naga verdi | Dispatch GPU Hi-Z da collegare al frame-graph multi-pass principale | Collegare il dispatch `HIZ_DOWNSAMPLE_WGSL` al depth pre-pass del `VulkanRenderer` |
| **DragonTemporal 2.0 (TAA & Sharpening)** | **Completato & Integrato** | Velocity dilation 3×3 su closest-depth, YCoCg variance clipping (`gamma=1.25`), Karis luma-weighted blend, sharpening post-resolve in `raster_resolve.wgsl` | Attivo nel pass `raster_resolve` di `VulkanRenderer` | Compilazione SPIR-V + benchmark GPU 1080p/1440p/4K verdi | Upscaling sub-nativo (FSR/XeSS-like) non ancora aggiunto | Aggiungere render-scale dinamico con jitter Halton esteso |
| **DragonLighting, Reflections & Atmosphere** | **Completato (Core + Shader)** | `reflections.rs` (Hi-Z SSR compute WGSL, Karis Split-Sum GGX BRDF LUT, compositor SSR→Probe→Sky IBL), `AtmosphereScatteringParams` & 7 `CinematicMoodPreset` in `lighting_presets.rs` | Preset applicabili a `RenderSettings` e `World`; shader SSR compilato via naga | Unit test energy-conservation BRDF LUT + SPIR-V + GPU `height_fog_on_vulkan` verdi | Pass GPU SSR da agganciare come nodo opzionale nel RenderGraph | Esporre toggle SSR & slider atmosphere nella toolbar viewport dell'editor |
| **DragonMaterials 2.0 & Character Shading** | **Completato (Core + Shader)** | `DragonMaterial2Params` (clear coat, transmission/IOR, anisotropia, sheen, SSS, weathering wetness/dirt/wear), 9 `CharacterShadingModel` generici + `CHARACTER_SHADING_WGSL` | Modulo pubblico `engine_render::character_shading` (100% generico) | Unit test su tutti i 9 modelli + SPIR-V naga verdi | Material editor visuale non espone ancora tutti i nuovi slider Material 2.0 | Esporre sezione "DragonMaterials 2.0 / Character Profile" nel pannello Details |
| **DragonRTX Production & Hybrid Composition** | **Completato & Misurato su GPU** | `rtx_hybrid_compose.rs` (composizione lineare HDR selettiva per canale prima del singolo tone-map, `HYBRID_COMPOSE_WGSL`) + `BlasTlasIncrementalTracker` + benchmark reale `PersistentRtxEngine` | `PersistentRtxEngine` attivo su `VK_KHR_ray_query` + modulo `rtx_hybrid_compose` esposto | 3/3 SVGF GPU test + benchmark 720p–4K & 10K–1M tris su RTX 5060 Ti | `VK_LAYER_KHRONOS_validation` assente su questo host (`VULKAN_SDK` non installato) | Installare LunarG Vulkan SDK per eseguire una passata con validation layers |
| **DragonFX 3.0 & DragonVault Baker** | **Completato** | Classificatore half-res fill-rate-bound + `HALF_RES_BILATERAL_UPSAMPLE_WGSL` + `VfxFrameCounters` in `dragonfx_ultra.rs`; Studio Thumbnail Baker con cache `blake3` in `dragonvault.rs` | Baker integrato su `DragonVaultIndex` (286 asset ufficiali); shader VFX validato | Test baker (100% cache hit al 2° run) + SPIR-V + benchmark particelle 1k–100k | 1 test preesistente in `dragonfx-demo` (`vault_effects_resolve_their_layers_and_skill_phases`) dipende dal cwd | Rendere cwd-independent la lettura payload in `dragonfx_demo.rs` |
| **Architettura 3D, Vegetazione & Veicoli** | **Completato** | `visual_fidelity_presets.rs`: finestre/aperture 3D incassate con davanzale/persiane, `FoliageShadingConfig` (wind + LOD0–3/impostor), `VehicleMaterialKit` PBR generico | Modulo pubblico `engine_world::visual_fidelity_presets` | 3/3 unit test verdi | Integrazione diretta nel generatore facciate `building_arch.rs` opzionale | Collegare `generate_recessed_window_mesh` agli anchor finestra in `building_arch.rs` |
| **Integrazione `MetallariVsTruzzi`** | **Non eseguibile localmente** | Nessun hardcode di gioco inserito nel core dell'engine | N/A | N/A | Repository `MetallariVsTruzzi` non presente su disco su questa macchina | Clonare `MetallariVsTruzzi` localmente e rieseguire `--mandato21-part5` + build Shipping |
