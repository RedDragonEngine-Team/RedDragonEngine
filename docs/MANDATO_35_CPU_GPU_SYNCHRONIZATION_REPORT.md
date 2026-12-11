# MANDATO 35 — CPU/GPU Synchronization & Frame Overhead Report (`WS26`)

## 1. Stato di Classificazione
- **Riduzione Overhead CPU, Firme Incrementali e Separazione Sincronizzazione (`WS26`)**: **`GPU_VERIFIED` / `LIVE_INTEGRATED`**
- **File principali**:
  - [`crates/engine_render/src/vulkan/rtx_production.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/rtx_production.rs)
  - [`crates/engine_render/src/vulkan/render_frame.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/render_frame.rs)
  - [`crates/engine_render/src/vulkan_renderer.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan_renderer.rs)

---

## 2. Analisi dei Percorsi Submit, Fence e Readback

Nel Mandato 35 la pipeline CPU/GPU è stata profilata e separata esplicitamente nelle seguenti fasi misurabili:

1. **CPU Scene Signature & Tier Classification (`cpu_prepare_ms`)**:
   - Invece di ricostruire o clonare buffer geometrici ogni frame, `PersistentRtxEngine` esegue una scansione leggera read-only dell'ECS (`splitmix64` FNV-1a order-independent) che distingue `Tier0_SteadyState`, `Tier2_MaterialOnly`, `Tier3_TlasOnlyUpdate` e `Tier4_SharedBlasBuild`.
   - **Costo misurato su Intel Core i7-8700K**:
     - `1` istanza steady-state: **`0,154 ms`**
     - `491` istanze (`Cozy Stone Village House.glb`, 14,3M triangoli istanziati) steady-state: **`0,596 ms`**
     - `1.000` istanze steady-state: **`0,494 ms`**
     - `10.000` istanze steady-state: **`4,254 ms`** (`16,39 ms` in caso di rebuild completo delle `10.000` matrici TLAS `Tier3`).
2. **Assenza di `device_wait_idle()` nel Frame Loop Ordinario**:
   - Né il frame loop Raster (`MAX_FRAMES_IN_FLIGHT = 2` con coppie di semafori + `in_flight_fences` per-frame e `RetiredFrameResources` ritirate solo dopo completamento effettivo della fence del frame slot) né il dispatch `PersistentRtxEngine::render_frame` invocano `device_wait_idle()` durante il rendering ordinario, il movimento camera, le modifiche materiali o gli aggiornamenti TLAS.
   - La sincronizzazione del pass RTX avviene tramite una `vk::Fence` dedicata (`exec_fence`) e barriere esplicite `vk::MemoryBarrier` / `vk::ImageMemoryBarrier` tra TLAS build (`ACCELERATION_STRUCTURE_BUILD_KHR`), Compute RayQuery, Compute Temporal Denoiser e Compute HDR Resolve, con `4` query hardware `VK_QUERY_TYPE_TIMESTAMP` lette a fine fence.
   - `device_wait_idle()` è confinato esclusivamente alle operazioni distruttive fuori dal frame loop: `Drop` finale del renderer, resize/ricreazione della swapchain o pulizia esplicita al cambio completo di scena.
3. **Eliminazione dei Readback Sincroni Pesanti e Separazione dell'Encoding PNG**:
   - Nel frame loop realtime e durante i loop di benchmark (`mandato34.rs`, `mandato35.rs`), non viene eseguito alcun readback immagine né alcuna compressione PNG: i `30–45` frame misurati eseguono esclusivamente il submit GPU e la misura dei timestamp hardware + wall time. L'acquisizione dello screenshot PNG lossless avviene **una sola volta fuori dal ciclo cronometrato**, eliminando l'inquinamento da `40–90 ms` di deflate CPU sul wall frame time.
   - I contatori atomici telemetrici del pass RTX (`actual_rays_traced`, `rejected_alpha_candidates`, `texture_samples`) risiedono in un piccolo buffer `HOST_VISIBLE | HOST_COHERENT` di `16 byte` letto in `O(1)` dopo il completamento della `exec_fence` senza staging copy.

---

## 3. Metriche CPU vs GPU vs Wall su RTX 3060 + i7-8700K

Dal report verificato [`docs/benchmarks/mandato35/RTX/rtx_stress_report.json`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/RTX/rtx_stress_report.json) su `Cozy Stone Village House.glb` (`1920×1080`, `491` entità, `14,30M` triangoli):

| Percorso | CPU Record / Prepare | GPU Timestamp Medio | GPU P99 | Wall Frame Medio (incl. sync) | FPS GPU / FPS Wall | Stutter Frames |
|---|---:|---:|---:|---:|---:|---:|
| **Raster 1080p** (`492` draw call) | **0,454 ms** | **8,991 ms** | 9,567 ms | ~9,45 ms | **111,22 FPS** | **0** |
| **Shared-BLAS RTX 1080p Balanced** (`10,43M` raggi/frame) | **0,596 ms** | **16,626 ms** | 17,269 ms | **17,526 ms** | **60,15 / 57,06 FPS** | **0** |

L'overhead totale tra esecuzione GPU pura (`16,626 ms`) e wall-clock completo comprensivo di scansione firme ECS su 506 entità, preparazione descriptor/UBO, `vkQueueSubmit`, `vkWaitForFences` e lettura timestamp (`17,526 ms`) è pari a soli **`0,900 ms` (`5,1%`)**, confermando l'assenza di stalli patologici o allocazioni ripetitive per-frame.

---

## 4. Limiti Attuali e Predisposizione per Mandato 36

- In modalità offscreen/benchmark, `PersistentRtxEngine` attende la propria `exec_fence` a fine dispatch per fornire immediatamente telemetria deterministica (`RtxFrameStats`) e sincronizzare l'immagine risolta con il pass di presentazione.
- Lo streaming asincrono multi-coda (`Transfer` / `Compute` queue dedicata con `VK_KHR_timeline_semaphore` e `VK_KHR_synchronization2` per upload non bloccante di pagine geometriche e tile di Virtual Texturing) è già rilevato dall'inspector hardware (`timeline_semaphore = true`, `synchronization2 = true` sulla RTX 3060) ed è pianificato per il **Mandato 36**.
