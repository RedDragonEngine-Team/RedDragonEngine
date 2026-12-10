# MANDATO 29 — Persistent Execution Tracker (Stato Finale)

**Baseline:** commit `ad76ed5` (`main`) · **Workstation:** AMD Ryzen 9 9900X · 64 GB RAM · NVIDIA RTX 5060 Ti 16 GB · Vulkan 1.4.357  
**Scope:** Esclusivamente RedDragonEngine (`MetallariVsTruzzi` escluso). Nessun `git push` senza autorizzazione.

| Workstream | Macro-Area | Commit | Stato Reale | Evidenze Verificate |
|---|---|---|---|---|
| **WS0** | Tracker Persistente | `c625aa5` → finale | **Completato** | `docs/MANDATO_29_EXECUTION_TRACKER.md` |
| **WS1a** | Chiusura Hi-Z → Real Draw Filtering | `c625aa5` | **Integrato** | `render_frame.rs` salta realmente le istanze occluse (`vis == 0`) lette da `last_hiz_visibility` |
| **WS1c** | DragonWater Live nello Showcase | `c625aa5` | **Integrato** | Ambiente `9` ("10. Water Laboratory") in `dragon_graphics_ultimate` renderizza mesh Gerstner LOD0 reale |
| **WS2** | DragonLighting Clustered 3D + ReSTIR-Lite | `b114338` | **Verificato (CPU+GPU)** | `clustered_lighting.rs` (`16×9×24` froxel + ReSTIR-Lite) + test GPU RTX 5060 Ti `E[L]=1.20471` |
| **WS3** | DragonShadows VSM Page Table + DragonDecals | `b114338` | **Verificato** | `VirtualShadowMapPageTable` (`128×128`, dirty invalidation, LRU) + `DragonDecalPool` (OBB, pooling, lifetime) |
| **WS4** | DragonTransparency WBOIT + Dynamic Weather | `b114338` | **Verificato (CPU+GPU)** | `oit.rs` GPU readback `AB == BA` bit-identico + `DynamicWeatherController` (ciclo 24h + 6 stati meteo) |
| **WS5** | Validazione Finale & Report | *(commit finale)* | **Completato** | 98/98 unit `engine_render`, 14/14 GPU Vulkan RTX 5060 Ti, 42/42 `engine_assets`, 13/13 `dragonfx-demo`, report `MANDATO_29_REDDRAGONENGINE_NEXT_GENERATION_GRAPHICS.md` |
| **Esterno** | Vulkan Validation Layers (`VK_LAYER_KHRONOS_validation`) | N/A | **Bloccato UAC** | In attesa di conferma UAC utente per LunarG Vulkan SDK (`winget install --id KhronosGroup.VulkanSDK --exact`) |
