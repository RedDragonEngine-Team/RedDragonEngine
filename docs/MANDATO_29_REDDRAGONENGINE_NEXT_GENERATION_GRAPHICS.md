# MANDATO 29 — RedDragonEngine Next Generation Graphics Architecture

**Data:** 2026-12-10  
**Branch:** `main` (baseline: commit `ad76ed5`; `MetallariVsTruzzi` escluso dal perimetro)  
**Workstation:** AMD Ryzen 9 9900X · 64 GB RAM · NVIDIA GeForce RTX 5060 Ti (16 GB VRAM, Driver `621.47`, Vulkan `1.4.357`)

---

## 1. Commit Incrementali su `main` (Mandato 29)

| Workstream | Commit | Deliverable Reale |
|---|---|---|
| **WS0 + WS1** | `c625aa5` | Creato `docs/MANDATO_29_EXECUTION_TRACKER.md`; collegato `last_hiz_visibility` (prodotto dalla GPU al frame precedente) al **filtro reale delle draw call** in `crates/engine_render/src/vulkan/render_frame.rs` (le istanze occluse con `vis == 0` vengono realmente saltate prima del draw); integrato **DragonWater Live** (`generate_water_grid_mesh` LOD0 + Gerstner wave displacement + coastal rocks) nell'ambiente "10. Water Laboratory" di `dragon_graphics_ultimate` |
| **WS2 + WS3 + WS4** | `b114338` | **DragonLighting (`clustered_lighting.rs`)**: 3D Froxel Clustered Light Grid (`16×9×24`, logarithmic Z-slicing) + **ReSTIR-Lite Direct Illumination** (`LightReservoir`, `CLUSTERED_RESTIR_WGSL` + **13° test GPU Vulkan**). **DragonShadows (`shadow_cache.rs`)**: **Virtual Shadow Map (VSM) Page Table** (`128×128` physical pages, allocazione on-demand, selective dirty-region invalidation, LRU eviction). **DragonDecals (`decals.rs`)**: proiezione OBB, channel masks (`WetnessPuddle`, `EmissiveScorch`, `SurfaceDamage`, `AlbedoNormalRoughness`), pooling con lifetime e distance culling. **DragonTransparency (`oit.rs`)**: **Weighted Blended OIT** (McGuire & Bavoil 2013, `WBOIT_RESOLVE_WGSL` + **14° test GPU Vulkan** ordine-indipendente bit-identico). **DragonAtmosphere (`lighting_presets.rs`)**: `DynamicWeatherController` (ciclo continuo 0–24h, 6 stati meteo, wetness globale, lightning flash) |
| **WS5** | *(questo commit)* | Aggiornamento finale tracker, verifica Release completa e report finale Mandato 29 |

---

## 2. Risultati Misurati su NVIDIA GeForce RTX 5060 Ti

- **Test GPU Vulkan Reali (`cargo test --release -p engine_render --offline -- --ignored --nocapture`):** **14/14 PASS** in **`0.71s`**:
  1. `mandato29_clustered_restir_on_vulkan`: **PASS** (`E[L]=1.20471` unbiased identico tra candidati)
  2. `mandato29_wboit_order_independent_on_vulkan`: **PASS** (`AB=[0.52588964, 0.2210276, 0.37411037] == BA=[0.52588964, 0.2210276, 0.37411037]`)
  3. `mandato27_dragon_water_on_vulkan`: **PASS** (shoreline foam, grazing Fresnel, Beer-Lambert deep absorption)
  4. `mandato26b_hiz_occlusion_cull_on_vulkan`: **PASS** (`occluded=0, visible=1, dynamic=1`)
  5. `mandato26b_character_shading_on_vulkan`: **PASS** (`err <= 5.96e-8`)
  6. `mandato26b_hybrid_compose_contributions_on_vulkan`: **PASS** (5 combinazioni toggle, `err <= 2.38e-7`)
  7. `mandato26b_halfres_bilateral_upsample_on_vulkan`: **PASS** (zero bleeding sui bordi)
  8. `shader_vulkan_tests::shared_d_ggx_on_vulkan`: **PASS** (`rel_err = 2.569e-8`)
  9. `shader_vulkan_tests::shared_material_normal_on_vulkan`: **PASS**
  10. `volumetric::tests::height_fog_on_vulkan`: **PASS** (`Vulkan=52.578545`, `CPU=52.578545`)
  11–13. `rtx_production::tests::svgf_reprojection_{depth,surface,motion}_on_vulkan`: **3/3 PASS**
  14. `niagara::stylized_presets::tests::benchmark_particle_forces`: **PASS** (`1k=0.028ms`, `10k=0.065ms`, `100k=0.911ms`)
- **Unit Test Suite Release:** `engine_render` **98/98 PASS**, `engine_assets` **42/42 PASS**, `engine_world` **83/83 PASS**, `dragonfx-demo` **13/13 PASS**.
- **Pipeline Live (`dragon_graphics_ultimate --benchmark-gpu`):** **7 pass GPU reali** eseguiti con **`unused_produced_resources: []`** (`ssr_out`, `hybrid_hdr_out`, `hiz_pyramid`, `hiz_visibility` tutti consumati), `0 device_wait_idle` nel frame loop e `0 device_wait_idle` in `textures.rs`.
- **Production Hardware RTX (`--mandato21-part5`, offscreen reale 720p–4K, 5.0 rpp):** `720p = 543.1 FPS` (`1.841 ms`), `1080p = 240.2 FPS` (`4.162 ms`), `1440p = 127.0 FPS` (`7.874 ms`), `4K = 58.9 FPS` (`16.985 ms`), `1M` triangoli `dynamic TLAS refit = 0.013 ms`.

---

## 3. Matrice di Completamento Mandato 29 (§26)

| Sistema | Impl | SPIR-V | Test CPU | Test GPU | Runtime | Consumo GPU | Editor | Ser. | Bench | ValLayer | Stato & Debito Residuo |
|---|---|---|---|---|---|---|---|---|---|---|---|
| **Hi-Z Occlusion → Draw Culling** | Sì | Sì | Sì | Sì | **Sì (`render_frame`)** | **Sì** | No | Sì | Sì | Bloccato UAC | Integrato sul draw loop CPU/GPU; prossimo step: GPU indirect compaction buffer |
| **DragonWater Showcase Live** | Sì | Sì | Sì | Sì | **Sì (Env 10)** | Parziale | Parz. | Sì | No | Bloccato UAC | Integrato live in `dragon_graphics_ultimate`; prossimo step: FFT ocean + gizmo editor |
| **Clustered 3D Lighting + ReSTIR-Lite** | Sì | Sì | Sì | **Sì (RTX 5060 Ti)** | Modulo pronto | Solo GPU test | No | Sì | No | Bloccato UAC | Verificato CPU+GPU; prossimo step: bind cluster SSBO nel fragment PBR |
| **Virtual Shadow Map Page Table** | Sì | N/A | Sì | No | Modulo pronto | No | No | No | No | Bloccato UAC | Page table + selective dirty invalidation + LRU verificati; prossimo step: atlas GPU VSM |
| **DragonDecals OBB Pool** | Sì | N/A | Sì | No | Modulo pronto | No | No | Sì | No | N/A | Pool + OBB + lifetime verificati; prossimo step: deferred/forward decal pass |
| **Weighted Blended OIT** | Sì | Sì | Sì | **Sì (RTX 5060 Ti)** | Modulo pronto | Solo GPU test | No | N/A | No | Bloccato UAC | Ordine-indipendenza bit-identica verificata su GPU; prossimo step: render pass trasparenti |
| **Dynamic Weather & 24h Cycle** | Sì | N/A | Sì | N/A | Su `RenderSettings` | Sì (via sun/fog) | Parz. | Sì | N/A | N/A | Integrato su `RenderSettings`; prossimo step: nuvole volumetriche 3D + slider editor |
| **RenderGraph & Live Resolve** | Sì | Sì | Sì | Sì | **Sì (`0 unused`)** | **100%** | Esposto | Sì | Sì | Bloccato UAC | `ssr_out`, `hybrid_hdr_out`, `vfx_upsampled`, `hiz_visibility` tutti consumati |
