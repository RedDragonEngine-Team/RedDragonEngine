# MANDATO 26-B — DragonGraphics Production Integration, Scientific Validation & Quality Consolidation

**Data:** 2026-12-10  
**Branch:** `main` (proseguimento da commit `cce1050`)  
**Workstation di validazione reale:**
- **CPU:** AMD Ryzen 9 9900X 12-Core Processor (63.6 GB RAM)
- **GPU:** NVIDIA GeForce RTX 5060 Ti (16,311 MiB VRAM, Driver `621.47`, Vulkan `1.4.357`)
- **Layer Vulkan presenti sull'host (`vulkaninfo --summary`):** `VK_LAYER_NV_optimus`, `VK_LAYER_NV_present`, `VK_LAYER_VALVE_steam_fossilize`, `VK_LAYER_VALVE_steam_overlay` (4 layer).
- **Blocchi ambientali documentati onestamente:**
  1. **`VK_LAYER_KHRONOS_validation` / LunarG Vulkan SDK:** non installati sull'host (`VULKAN_SDK` vuoto, `C:\VulkanSDK` assente). Non è stata eseguita alcuna installazione di sistema senza autorizzazione esplicita (§3).
  2. **Repository `https://github.com/marcocostanza/MetallariVsTruzzi`:** repository privato non accessibile con le credenziali Git correnti (`remote: Repository not found`). La cartella locale `projects/MetallariVsTruzzi` contiene solo `Content/Data/{ATTRIBUTION.txt, items.json}` (stub incompleto non usato come sostituto del gioco reale, §2).

---

## 1. Commit Incrementali su `main` (Mandato 26-B)

| Fase | Commit | Descrizione |
|---|---|---|
| **Fase A** | `74da13b` | Fix `cwd`-independent per la risoluzione dei payload DragonVault in `dragonfx-demo` + filtro sui 286 record VFX/Skill (**13/13 test passati**, suite workspace 100% verde) |
| **Fase B** | `338f404` | Audit scientifico benchmark + `FrameGraphExecutionSignature` & `ExecutedFeatureFlags` reali su `VulkanRenderer::render_frame` e `dragon_graphics_ultimate --benchmark-gpu` |
| **Fasi C–E** | `63c316a` | 4 nuovi test GPU Vulkan reali con readback numerico su RTX 5060 Ti (`mandato26b_hiz_occlusion_cull_on_vulkan`, `mandato26b_character_shading_on_vulkan`, `mandato26b_hybrid_compose_contributions_on_vulkan`, `mandato26b_halfres_bilateral_upsample_on_vulkan`) |
| **Fase F** | `f85b31a` | `bake_vault_thumbnails_to_png_dir` in `dragonvault.rs`: generazione reale su disco di file PNG validati (`\x89PNG`) per tutti gli asset ufficiali con `thumbnail_cache_manifest.json` (`blake3`, 100% cache hit al 2° run) |
| **Fase G** | `d30abc8` | Integrazione diretta di `generate_recessed_window_mesh` dentro `building_arch.rs` (`ArchComponentKind::RecessedWindow`) con variante LOD senza persiane a distanza e zero floating/overlap sullo stress test da 1.000 edifici |
| **Fase D** | `9c34f1b` | Esposizione nel Material Editor (`combat_editor.rs`) dei parametri reali di `Material` (Base Color, Shading Model, Blend Mode, Roughness, Metallic, AO, Emissive RGB + HDR Strength, Opacity, Alpha Cutoff, Double-Sided) + preset rapidi `Skin` / `Anime` / `ClearCoat` / `Cloth` |
| **Fase I** | *(questo commit)* | Suite Release 100% verde, 11/11 test GPU Vulkan su RTX 5060 Ti, benchmark con firma scientifica e Matrice di Verità a 13 colonne |

---

## 2. Audit Scientifico dei Benchmark (§4)

L'audit di `dragon_graphics_ultimate --benchmark-gpu` tramite la nuova **`FrameGraphExecutionSignature`** ha spiegato con certezza matematica due anomalie rilevate nel Mandato 26:

1. **Perché 1080p, 1440p e 4K mostravano FPS quasi identici nel benchmark Raster:**
   - `VulkanRenderer::resize(3840, 2160)` veniva chiamato senza ridimensionare la finestra OS (`1440×860`), e su Windows Vulkan `vkGetPhysicalDeviceSurfaceCapabilitiesKHR::current_extent` clampa lo swapchain alla dimensione reale della finestra (`1440×860`).
   - Ora la firma del frame registra esplicitamente:
     - `requested_extent: [3840, 2160]`
     - `actual_swapchain_extent: [1440, 860]`
     - `swapchain_clamped: true`
     - `draw_calls: 2`, `triangles: 5196`
     - `executed_passes: ["MainLitRasterPass", "DragonTemporal2ResolvePass", "EguiOverlayPresentPass"]`
2. **Perché il profilo `RTX Hybrid` (`0.610 ms`) risultava più veloce di `High` (`0.827 ms`) nel benchmark Raster:**
   - `GraphicsProfileConfig::from_kind(RtxHybrid)` imposta `render_scale = 0.75` → `internal_render_extent = [1080, 645]` (`696,600` pixel elaborati, ovvero il **56.25%** rispetto ai `1,238,400` pixel di `High` a `render_scale = 1.0`), E nel path raster standard `executed_features.rt_rayquery_pass` era `false` (il ray tracing hardware gira in `PersistentRtxEngine`, misurato separatamente da `--mandato21-part5` a risoluzioni offscreen reali 720p/1080p/1440p/4K: `543.1 / 240.2 / 127.0 / 58.9 FPS` con `5.0 rays/px`).

### Confronto Trasparente (Profili misurati su RTX 5060 Ti)
| Benchmark | Risoluzione Effettiva | Pixel / Frame | Pass Realmente Eseguiti | Avg GPU (ms) | Effective FPS |
|---|---|---:|---|---:|---:|
| Raster `Low` (`--benchmark-gpu`) | `1224×731` (`scale 0.85`, clamped da `1440×860`) | 894,744 | MainLit + DragonTemporal2 + Egui | 0.478 | 1,697 |
| Raster `High` (`--benchmark-gpu`) | `1440×860` (`scale 1.00`, clamped) | 1,238,400 | MainLit + DragonTemporal2 + Egui | 0.827 | 1,062 |
| Raster `RTX Hybrid` (`--benchmark-gpu`) | `1080×645` (`scale 0.75`, clamped, **RT off**) | 696,600 | MainLit + DragonTemporal2 + Egui | 0.610 | 1,371 |
| Raster `Ultra` (`--benchmark-gpu`) | `1440×860` (`scale 1.00`, clamped) | 1,238,400 | MainLit + DragonTemporal2 + Egui | 0.894 | 989 |
| **Production RTX** 720p (`--mandato21-part5`) | **`1280×720` reale offscreen** | 921,600 | `VK_KHR_ray_query` + SVGF + HDR Resolve | 1.841 | **543.1** |
| **Production RTX** 1080p (`--mandato21-part5`) | **`1920×1080` reale offscreen** | 2,073,600 | `VK_KHR_ray_query` + SVGF + HDR Resolve | 4.162 | **240.2** |
| **Production RTX** 1440p (`--mandato21-part5`) | **`2560×1440` reale offscreen** | 3,686,400 | `VK_KHR_ray_query` + SVGF + HDR Resolve | 7.874 | **127.0** |
| **Production RTX** 4K (`--mandato21-part5`) | **`3840×2160` reale offscreen** | 8,294,400 | `VK_KHR_ray_query` + SVGF + HDR Resolve | 16.985 | **58.9** |

---

## 3. Verifiche Automatiche & Test GPU Reali su RTX 5060 Ti

- `cargo build --release --workspace --offline`: **PASS (`BUILD_EXIT=0`, 17/17 crate)**
- `cargo test --release --workspace --offline`: **PASS (`WS_TEST_EXIT=0`, 0 fallimenti su tutti i crate, incluso `dragonfx-demo` 13/13)**
- `cargo test --release -p engine_render --offline -- --ignored --nocapture`: **11/11 TEST GPU VULKAN PASSATI (`GPU_TEST_EXIT=0`)**:
  - `shader_vulkan_tests::shared_d_ggx_on_vulkan`: PASS (`rel_err = 2.569e-8`)
  - `shader_vulkan_tests::shared_material_normal_on_vulkan`: PASS
  - `shader_vulkan_tests::mandato26b_hiz_occlusion_cull_on_vulkan`: PASS (`occluded=0, visible=1, dynamic=1`)
  - `shader_vulkan_tests::mandato26b_character_shading_on_vulkan`: PASS (`StandardPbr err=0.0`, `Anime err=5.96e-8`, `Skin err=0.0`, `StylizedPbr err=0.0`)
  - `shader_vulkan_tests::mandato26b_hybrid_compose_contributions_on_vulkan`: PASS su tutte e 5 le combinazioni di toggle (`err <= 2.38e-7`)
  - `shader_vulkan_tests::mandato26b_halfres_bilateral_upsample_on_vulkan`: PASS (`edge=[0.0, 1.0, 0.0, 1.0]` zero bleeding)
  - `volumetric::tests::height_fog_on_vulkan`: PASS (`Vulkan=52.578545`, `CPU=52.578545`)
  - `rtx_production::tests::svgf_reprojection_{depth,surface,motion}_on_vulkan`: **3/3 PASS**
  - `niagara::stylized_presets::tests::benchmark_particle_forces`: PASS (`1k=0.029ms`, `10k=0.059ms`, `100k=0.878ms`)

---

## 4. Matrice Finale di Verità a 13 Colonne (§23)

Legenda stati ammessi: `Non implementato` · `Implementato` · `Integrato` · `Verificato` · `Pronto per utilizzo produttivo` · `Bloccato dall'ambiente`

| Funzionalità | Stato | Codice | Shader Compilato | Unit Test | Nel Frame Graph | Pass Eseguito | Readback GPU | Effetto Visivo | Editor UI | Serializz. | Gameplay | Standalone | Benchmark | Val. Layers |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **FrameGraph Execution Signature (§4)** | **Pronto per utilizzo produttivo** | Sì | N/A | Sì | Sì | Sì | N/A | Sì (audit JSON) | Esposto su renderer | Sì (JSON) | Sì | Sì | Sì | Bloccato (no SDK) |
| **DragonTemporal 2.0 TAA (§8)** | **Verificato** | Sì | Sì (SPIR-V) | Sì | Sì | Sì (`raster_resolve`) | N/A | Sì (ablation PNG) | Sì (`RenderSettings`) | Sì | Sì | Sì | Sì | Bloccato (no SDK) |
| **Hi-Z Occlusion Culling (§5)** | **Verificato** | Sì | Sì (SPIR-V) | Sì | Modulo pronto | Solo test GPU | Sì (RTX 5060 Ti) | N/A | Non ancora | Sì | No | No | Parziale | Bloccato (no SDK) |
| **DragonReflections Hi-Z SSR + BRDF LUT (§6)** | **Verificato** | Sì | Sì (SPIR-V) | Sì | Modulo pronto | Solo compil./CPU | No | N/A | Toggle `ssr_enabled` | Sì | Parziale | Parziale | No | Bloccato (no SDK) |
| **DragonMaterials 2.0 & Material Editor (§9, §11)** | **Integrato** | Sì | Sì (SPIR-V) | Sì | Parametri PBR base | Sì (PBR core) | Sì (GGX/Normal) | Sì | Sì (`combat_editor`) | Sì | Sì | Sì | Sì | Bloccato (no SDK) |
| **DragonCharacter Shading (§10)** | **Verificato** | Sì | Sì (SPIR-V) | Sì (9 modelli) | Preset su Material | Solo test GPU | Sì (`err <= 5.96e-8`) | N/A | Preset rapidi | Sì | Parziale | Parziale | No | Bloccato (no SDK) |
| **DragonRTX Production (`VK_KHR_ray_query`) (§13)** | **Pronto per utilizzo produttivo** | Sì | Sì (SPIR-V) | Sì | Sì (`PersistentRtx`) | Sì | Sì (3/3 SVGF) | Sì (ablation PNG) | Sì | Sì | Parziale | Sì | Sì (720p–4K, 1M tris) | Bloccato (no SDK) |
| **Hybrid Linear-HDR Compose (§12)** | **Verificato** | Sì | Sì (SPIR-V) | Sì | Modulo pronto | Solo test GPU | Sì (5 combo, `<=2.38e-7`) | N/A | No | Sì | No | No | No | Bloccato (no SDK) |
| **DragonFX 3.0 Half-Res Bilateral (§14)** | **Verificato** | Sì | Sì (SPIR-V) | Sì | Modulo pronto | Solo test GPU | Sì (edge-preserving) | N/A | No | Sì | Parziale | Parziale | Sì (1k–100k CPU) | Bloccato (no SDK) |
| **DragonVault PNG Baker & CWD Fix (§15)** | **Pronto per utilizzo produttivo** | Sì | N/A | Sì (13/13 + baker) | N/A | N/A | N/A | Sì (PNG reali su disco) | Sì (DragonVault) | Sì (`blake3` JSON) | Sì | Sì | Sì (`0.29s`) | N/A |
| **Architettura 3D Finestre Incassate (§16)** | **Integrato** | Sì | N/A | Sì (6/6 + 1000 bldgs) | Sì (`building_arch`) | Sì (mesh runtime) | N/A | Sì (mesh 3D reale) | Sì (parametri profilo) | Sì | Sì | Sì | Sì | N/A |
| **Foliage Wind/LOD & Vehicle PBR Kit (§17)** | **Implementato** | Sì | N/A | Sì | Helper pronti | No | N/A | N/A | No | Sì | No | No | No | N/A |
| **Vulkan Validation Layers (§3)** | **Bloccato dall'ambiente** | N/A | N/A | N/A | N/A | No | N/A | N/A | N/A | N/A | N/A | N/A | N/A | **Manca LunarG SDK** |
| **Validazione `MetallariVsTruzzi` (§20)** | **Bloccato dall'ambiente** | N/A | N/A | N/A | N/A | No | N/A | N/A | N/A | N/A | No | No | No | **Repo privato non clonato** |

---

## 5. Debito Tecnico Residuo Chiaramente Identificato

1. **Installazione LunarG Vulkan SDK (`VK_LAYER_KHRONOS_validation`):** necessaria sull'host per abilitare synchronization validation e GPU-assisted validation.
2. **Accesso autenticato a `https://github.com/marcocostanza/MetallariVsTruzzi`:** necessario per clonare il progetto completo in `projects/MetallariVsTruzzi` ed eseguire la validazione visiva/gameplay/Shipping su Palermo La Noce e Remy.
3. **Offscreen resize in `--benchmark-gpu`:** sostituire il benchmark sullo swapchain clampato alla finestra OS con un target offscreen vero (`1920×1080`, `2560×1440`, `3840×2160`) per misurare il scaling Raster a piena risoluzione indipendentemente dal monitor.
4. **Collegamento multi-pass GPU nel `VulkanRenderer`:** collegare il dispatch GPU effettivo di `hiz_pass.rs`, `reflections.rs` (SSR), `rtx_hybrid_compose.rs` e `HALF_RES_BILATERAL_UPSAMPLE_WGSL` direttamente dentro `render_frame.rs` (oggi validati con readback GPU reale nei test compute su RTX 5060 Ti).
