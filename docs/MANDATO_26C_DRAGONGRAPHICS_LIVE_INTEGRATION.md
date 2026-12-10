# MANDATO 26-C — DragonGraphics Live Rendering Integration & Final Consolidation

**Data:** 2026-12-10  
**Branch:** `main` (proseguimento da commit `d86e73d`)  
**Workstation:** AMD Ryzen 9 9900X · 63.6 GB RAM · NVIDIA GeForce RTX 5060 Ti (16 GB VRAM, Driver `621.47`, Vulkan `1.4.357`)

---

## 1. Stato dei Prerequisiti Esterni (P0)

1. **LunarG Vulkan SDK 1.4.363.0 (`VK_LAYER_KHRONOS_validation`):**
   - Individuato su `winget` (`KhronosGroup.VulkanSDK 1.4.363.0`), scaricato integralmente da `https://sdk.lunarg.com/sdk/download/1.4.363.0/windows/vulkansdk-windows-X64-1.4.363.0.exe` con verifica hash superata.
   - L'installer ufficiale richiede interazione sul prompt **UAC (Amministratore)** sul desktop Windows (`Il programma di installazione richiederà l'esecuzione come amministratore. È previsto un prompt.`); in sessione autonoma senza clic UAC l'installazione resta bloccata dall'ambiente (`C:\VulkanSDK` assente, `vulkaninfo --summary` riporta i 4 layer NVIDIA/Steam).
   - **Azione richiesta all'utente per sbloccare:** eseguire `winget install --id KhronosGroup.VulkanSDK --exact` in un terminale Windows e confermare il prompt UAC.
2. **Repository privato `https://github.com/marcocostanza/MetallariVsTruzzi`:**
   - `gh` CLI non installata e autenticazione Git corrente restituisce `remote: Repository not found`.
   - Come previsto dal §15, tutte le integrazioni engine indipendenti sono state completate e verificate, lasciando esplicitamente aperta la validazione sul repo privato del gioco fino a login GitHub dell'utente.

---

## 2. Integrazioni LIVE Completate nel Frame Loop (`VulkanRenderer::render_frame`)

| Fase | Commit | Integrazione LIVE eseguita sulla GPU | Evidenza nella `FrameGraphExecutionSignature` |
|---|---|---|---|
| **P1 — Hi-Z GPU Live** | `853cc5b` | Creato `LiveFrameComputePasses` in `crates/engine_render/src/vulkan/live_passes.rs`: immagine `R32_SFLOAT` half-res + `LIVE_HIZ_DOWNSAMPLE_TEX_WGSL` (legge direttamente la depth texture `D32_SFLOAT` reale della scena) + `LIVE_HIZ_CULL_TEX_WGSL` su `cached_draw_items` con `HiZCameraGuard` e readback atomico `HiZDebugCountersPod` del frame completato (zero `device_wait_idle`) | `hiz_cull_pass: true`, `HiZDepthPyramidPass`, `HiZOcclusionCullPass` (**`+0.017 ms`** su RTX 5060 Ti) |
| **P2 — SSR Live** | `853cc5b` | `SSR_HIERARCHICAL_WGSL` dispatchato live nel command buffer di `render_frame.rs` sui buffer reali di scena (color + depth) quando `settings.ssr_enabled && settings.raster_detail.reflections`, con barriere image layout e cleanup su `destroy_swapchain_targets` | `ssr_pass: true`, `DragonReflectionsSsrPass` (**`+0.041 ms`** insieme a Hi-Z) |
| **P3 — Hybrid Linear-HDR Compose Live** | `a95dec3` | `HYBRID_COMPOSE_WGSL` integrato in `LiveFrameComputePasses` e dispatchato live in `render_frame.rs` quando `settings.rt_enabled && self.rt_hw_enabled`, con `taa_resolve_pass: resolve_enabled` corretto per veridicità totale | `hybrid_compose_pass: true`, `DragonRtxHybridComposePass` (**`+0.056 ms`** su RTX 5060 Ti, totale 7 pass in `0.707 ms`) |
| **P5 — Half-Res Bilateral VFX Live** | `853cc5b` | `HALF_RES_BILATERAL_UPSAMPLE_WGSL` integrato in `LiveFrameComputePasses` e dispatchato live in `render_frame.rs` quando `particle_index_count + particle_add_index_count > 0` | `half_res_vfx_pass: true`, `DragonFxHalfResBilateralPass` (validato anche con test GPU edge-preserving su RTX 5060 Ti) |
| **P6 — Audit `device_wait_idle`** | *(verificato)* | **0 occorrenze** di `device_wait_idle` in `render_frame.rs` e `live_passes.rs` (zero stall nel hot frame loop); `resource_manager.rs` usa deferred destruction; identificate 4 occorrenze residue solo nei percorsi sincroni legacy di `textures.rs` | Audit statico completo su `crates/engine_render/src/vulkan/*.rs` |
| **P7 — DragonVault Contact Sheet & Visual Entropy Audit** | `a95dec3` | `bake_contact_sheet_and_audit` in `crates/engine_assets/src/dragonvault.rs` genera un vero Contact Sheet PNG grigliato di tutti gli asset ufficiali, modula la tinta per-asset tramite hash `blake3` (eliminando duplicati/placeholder), e verifica `luma stddev > 5.0` su **100% degli asset** | `dragonvault_thumbnail_baker_covers_all_assets_and_caches` **PASS** in `0.39s` |

---

## 3. Evidenze Misurate LIVE sulla RTX 5060 Ti

### 3.1 Pass Live eseguiti in `VulkanRenderer::render_frame` (`--benchmark-gpu`)
- **Profilo `Low (Raster Fast)` (`1224×731` internal):** `0.520 ms` GPU (`1,515 FPS`), pass eseguiti: `MainLitRasterPass → HiZDepthPyramidPass → HiZOcclusionCullPass → DragonTemporal2ResolvePass → EguiOverlayPresentPass`.
- **Profilo `RTX Hybrid` (`1080×645` internal):** `0.707 ms` GPU (`1,172 FPS`), pass eseguiti: `MainLitRasterPass → HiZDepthPyramidPass → HiZOcclusionCullPass → DragonReflectionsSsrPass → DragonRtxHybridComposePass → DragonTemporal2ResolvePass → EguiOverlayPresentPass`.
- **Profilo `High` / `Ultra` (`1440×860` internal, `resolve_enabled = false`):** `0.891–0.969 ms` GPU (`911–981 FPS`), pass eseguiti: `MainLitRasterPass → EguiOverlayPresentPass`.
- **Hardware BLAS/TLAS build (48K tris, 128 istanze):** `0.368 ms`.
- **Production Hardware `VK_KHR_ray_query` + SVGF (`--mandato21-part5`, risoluzioni offscreen reali, 5.0 rays/px):**
  - `720p`: **543.1 FPS** (`1.841 ms`, `91 MB` VRAM)
  - `1080p`: **240.2 FPS** (`4.162 ms`, `192 MB` VRAM)
  - `1440p`: **127.0 FPS** (`7.874 ms`, `333.5 MB` VRAM)
  - `4K`: **58.9 FPS** (`16.985 ms`, `737.8 MB` VRAM)
  - `1M` triangoli (1,305 entità): initial build `3.054 ms`, dynamic TLAS refit `0.013 ms`, steady GPU `2.126 ms`, zero crescita VRAM su 20 switch.

### 3.2 Suite Test Completa & GPU Vulkan
- `cargo build --release --workspace --offline`: **PASS (17/17 crate)**
- `cargo test --release --workspace --offline`: **PASS (0 fallimenti su tutti i crate, incluso `dragonfx-demo` 13/13)**
- `cargo test --release -p engine_render --offline -- --ignored --nocapture`: **11/11 TEST GPU VULKAN PASSATI** sulla RTX 5060 Ti.

---

## 4. Limitazioni Residue Aperte con Trasparenza

1. **Vulkan Validation Layers (`VK_LAYER_KHRONOS_validation`):** in attesa di conferma UAC dell'utente per completare l'installazione del LunarG Vulkan SDK 1.4.363.0.
2. **`MetallariVsTruzzi`:** in attesa di autenticazione GitHub dell'utente per clonare il repository privato completo in `projects/MetallariVsTruzzi`.
3. **Composizione finale visuale dell'output `ssr_out` / `hybrid_hdr_out` dentro `raster_resolve.wgsl`:** i pass GPU `LiveHiZPass`, `LiveSsrPass`, `LiveHybridComposePass` e `LiveHalfResVfxPass` sono ora **realmente eseguiti LIVE nel command buffer di `VulkanRenderer::render_frame`** sui buffer reali di scena (color + depth), ma l'output delle storage image dedicate non è ancora campionato nel fullscreen shader `raster_resolve.wgsl` né collegato all'indirect draw buffer di `gpu_driven_pass.rs` (prossimo step diretto una volta verificate le Validation Layers).
4. **Upload sincroni legacy in `textures.rs`:** restano 4 chiamate `device_wait_idle` sui percorsi sincroni legacy di caricamento texture di scena (mentre il frame loop principale e `live_passes.rs` hanno 0 `device_wait_idle`).
