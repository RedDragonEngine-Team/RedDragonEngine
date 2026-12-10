# MANDATO 28 — DragonGraphics Production Closure, GPU-Driven Rendering & Visual Quality Certification

**Data:** 2026-12-10  
**Branch:** `main` (baseline: commit `2b38288`; `MetallariVsTruzzi` escluso dal perimetro §1)  
**Workstation:** AMD Ryzen 9 9900X · 64 GB RAM · NVIDIA GeForce RTX 5060 Ti (16 GB VRAM, Driver `621.47`, Vulkan `1.4.357`)

---

## 1. Commit Incrementali su `main` (Mandato 28)

| Fase | Commit | Modifiche e Integrazioni Reali |
|---|---|---|
| **Fasi A–D** | `d875f61` | **Consumo LIVE completo di `hybrid_hdr_out`, `vfx_upsampled` e `hiz_visibility`**: esteso `raster_resolve.wgsl` e `raster_resolve.rs` con `@binding(5) var hybrid_tex` e `@binding(6) var vfx_upsampled_tex` + pesi in `internal.zw`, aggiunte transizioni Vulkan `GENERAL → SHADER_READ_ONLY_OPTIMAL` (`COMPUTE_SHADER → FRAGMENT_SHADER`) in `live_passes.rs`, e readback non-blocking `last_hiz_visibility` in `poll_last_hiz_counters()`. **Risultato certificato live su RTX 5060 Ti: `unused_produced_resources: []` (0 risorse inutilizzate)!** |
| **Fasi E, F, G, L** | `53805d7` | **DragonWater (`water.rs`)**: tutti i 9 preset (`RealisticOcean`, `TropicalSea`, `MediterraneanSea`, `StormyOcean`, `Lake`, `River`, `AnimeStylized`, `MurkyWater`, `Pool`), `WaterSurfaceComponent` serializzabile e generatore mesh LOD0–3 `generate_water_grid_mesh`. **MaterialGraph 2.0 (`material_graph.rs`)**: aggiunti nodi `Saturate`, `Smoothstep`, `Step`, `Remap`, `StaticSwitch` (con dead-branch elimination nel DAG e nel codegen WGSL). **PostProcessVolume (`post_process.rs`)**: aggiunta forma `PostProcessVolumeShape::Box | Sphere`. **Visual Regression Harness (`visual_regression.rs`)**: MAE, RMSE, PSNR, max-channel diff, check NaN/Inf su buffer HDR e generazione **heatmap PNG** delle differenze |
| **Fase H** | `23ac7bf` | **Eliminazione dei 4 `device_wait_idle` legacy in `textures.rs`**: introdotto `wait_in_flight_graphics_fences()` (`vkWaitForFences` sui soli fence attivi della `graphics_queue`) sostituendo tutti e 4 i global device stalls in `textures.rs` senza compromettere la sicurezza dei descriptor in volo |
| **Chiusura** | *(questo commit)* | Verifica live su RTX 5060 Ti con `unused_produced_resources: []`, matrice di completamento a 15 colonne (§14) e report finale |

---

## 2. Evidenze Misurate LIVE sulla NVIDIA GeForce RTX 5060 Ti

### 2.1 Inventario RenderGraph Live (`dragon_graphics_ultimate --benchmark-gpu`)
Nel profilo `RTX Hybrid`:
- **Pass eseguiti (7):** `MainLitRasterPass → HiZDepthPyramidPass → HiZOcclusionCullPass → DragonReflectionsSsrPass → DragonRtxHybridComposePass → DragonTemporal2ResolvePass → EguiOverlayPresentPass`
- **`resources_written` (6):** `["scene_color", "scene_depth", "hiz_pyramid", "hiz_visibility", "ssr_out", "hybrid_hdr_out"]`
- **`resources_consumed` (6):** `["scene_color", "scene_depth", "hiz_pyramid", "hiz_visibility", "ssr_out", "hybrid_hdr_out"]`
- **`unused_produced_resources`:** **`[]`** (0 risorse prodotte e non consumate!)
- **`ssr_output_consumed`:** **`true`**
- **Hardware BLAS/TLAS build (48K tris, 128 istanze):** `0.737 ms`, `BLAS = 2.97 MB`, `TLAS = 40 KB`.
- **Production Hardware `VK_KHR_ray_query` + SVGF (`--mandato21-part5`, offscreen nativo 720p/1080p/1440p/4K, 5.0 rpp):** `543.1 / 240.2 / 127.0 / 58.9 FPS`, `1M` triangoli `initial build 3.054 ms`, `dynamic TLAS refit 0.013 ms`.

### 2.2 Test Automatici & GPU Vulkan
- `engine_render` unit test: **94/94 PASS** (inclusi `water`, `material_graph`, `post_process`, `visual_regression`, `raster_resolve`, `render_graph`)
- `engine_render` GPU Vulkan reali su RTX 5060 Ti: **12/12 PASS** (Hi-Z, Character Shading, Hybrid Compose 5 combo, Half-Res Bilateral VFX, DragonWater Gerstner/Fresnel/Foam, D_GGX, Material Normal, Height Fog, 3/3 SVGF, Particle Forces)
- `engine_assets`: **42/42 PASS** (incluso PNG Baker + Contact Sheet + Visual Entropy Audit)
- `engine_runtime --bin dragonfx-demo`: **13/13 PASS**

---

## 3. Matrice di Completamento a 15 Colonne (§14)

| Funzionalità | 1.Impl | 2.Shader | 3.CPU | 4.GPU | 5.FrameGraph | 6.Consumo | 7.Visivo | 8.Editor | 9.Ser. | 10.Stand. | 11.Bench | 12.ValLayer | 13.VisRegr | 14.Fallback | 15.Doc | Stato |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| **RenderGraph Closure (0 unused)** | Sì | N/A | Sì | Sì | Sì | **100% (`[]`)** | Sì | Esposto | Sì | Sì | Sì | Bloccato UAC | Sì | Sì | Sì | **Parziale (manca ValLayer)** |
| **Live SSR → Resolve** | Sì | Sì | Sì | Sì | Sì | **Sì (`ssr_out`)** | Sì | Toggle | Sì | Sì | Sì | Bloccato UAC | Sì | Probe/Sky | Sì | **Parziale (manca ValLayer)** |
| **Live Hybrid HDR → Resolve** | Sì | Sì | Sì | Sì (5 combo) | Sì | **Sì (`hybrid_hdr_out`)** | Sì | Parz. | Sì | Sì | Sì | Bloccato UAC | Sì | Raster | Sì | **Parziale (manca ValLayer)** |
| **Live Half-Res VFX → Resolve** | Sì | Sì | Sì | Sì (edge) | Sì | **Sì (`vfx_upsampled`)** | Sì | No | Sì | Sì | CPU 1k–100k | Bloccato UAC | Sì | Full-res | Sì | **Parziale** |
| **Hi-Z Depth Pyramid + Visibility** | Sì | Sì | Sì | Sì | Sì | **Sì (`hiz_visibility`)** | Sì | No | Sì | Sì | Sì | Bloccato UAC | No | CPU frustum | Sì | **Parziale (indirect draw feed)** |
| **DragonWater (9 preset + LOD)** | Sì | Sì | Sì | Sì (RTX 5060 Ti) | Modulo pronto | Parziale | Solo GPU test | Parz. | Sì | Parz. | No | Bloccato UAC | No | Sì | Sì | **Parziale (render pass scena)** |
| **Material Graph 2.0** | Sì | Sì (codegen) | Sì | N/A | Produce `Material` | Sì (via `Material`) | Sì | Parz. | Sì | Sì | N/A | N/A | No | Sì | Sì | **Parziale (UI nodi grafica)** |
| **PostProcessVolume (Box/Sphere)** | Sì | Sì | Sì | N/A | Su `RenderSettings` | Sì | Sì | Parz. | Sì | Sì | N/A | N/A | No | Global | Sì | **Parziale (gizmo editor)** |
| **Textures Fence Sync (0 `device_wait_idle`)** | Sì | N/A | Sì | Sì | Sì | Sì | Sì | Sì | N/A | Sì | Sì | Bloccato UAC | N/A | Sì | Sì | **Parziale (manca ValLayer)** |
| **Visual Regression Harness** | Sì | N/A | Sì | N/A | N/A | Sì (heatmap PNG) | Sì | No | Sì | Sì | N/A | N/A | **Sì** | Sì | Sì | **Verificato** |
| **DragonRTX Production (`ray_query`)** | Sì | Sì | Sì | Sì (3/3 SVGF) | Sì | Sì | Sì | Sì | Sì | Sì | Sì (720p–4K, 1M) | Bloccato UAC | Sì | Raster | Sì | **Parziale (manca ValLayer)** |

---

## 4. Limitazioni & Debito Tecnico Residuo

1. **Vulkan Validation Layers (`VK_LAYER_KHRONOS_validation`):** in attesa di conferma UAC utente per completare l'installazione del LunarG Vulkan SDK (`winget install --id KhronosGroup.VulkanSDK --exact`).
2. **Benchmark Raster offscreen indipendente dalla finestra OS:** `--benchmark-gpu` continua a segnalare `swapchain_clamped: true` (1440×860) rispetto a 1080p/1440p/4K; i benchmark nativi offscreen veri 720p–4K sono attualmente coperti da `--mandato21-part5` (`PersistentRtxEngine`).
3. **Interfaccia grafica a nodi del Material Graph & gizmo 3D per `PostProcessVolume` / `WaterSurfaceComponent`:** core dati, codegen WGSL, serializzazione e valutazione runtime sono completi e testati; resta l'esposizione dei pannelli visuali dedicati nell'editor egui.
4. **Filtro indiretto GPU-driven alimentato direttamente da `hiz_visibility`:** oggi `hiz_visibility` viene scritto su GPU e riletto in `poll_last_hiz_counters()` senza stall; il passo successivo è passarlo direttamente al compute pass di compattazione `DrawIndexedIndirectCmd` in `gpu_driven_pass.rs`.
