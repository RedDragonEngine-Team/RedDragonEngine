# Mandato 34 — Memory Management, VRAM Budgets & Geometry Streaming Report (WS04, WS27)

- **Hardware**: NVIDIA GeForce RTX 3060 12 GB (`11.08 GiB` `DEVICE_LOCAL` OS budget via `VK_EXT_memory_budget`, no ReBAR — 214 MiB BAR, PCIe Gen3 x16)
- **Status**: `GPU_VERIFIED` (Memory Budgeting & VRAM Tier Profiles + Leak Elimination); `PARTIAL` (True asynchronous GPU page-streaming for geometry/textures)

## 1. `VK_EXT_memory_budget` e Profili VRAM Adattivi (WS27)

In `crates/engine_render/src/vulkan_renderer.rs` sono stati implementati e coperti da unit test (`m34_vram_tier_tests`):
- Query reale hardware `query_memory_budget()` e `device_local_usage_mib()` tramite `VK_EXT_memory_budget` (misura l'uso reale del processo sull'heap `DEVICE_LOCAL`, inclusi driver/BLAS/texture fuori dai contatori interni).
- `VramBudgetProfile::from_device_local_bytes(budget_bytes)` con **6 tier espliciti** e riserva obbligatoria **≥15% (min 512 MiB)** di margine per il sistema operativo / WDDM compositor:

| Tier VRAM | Budget Rilevato | Engine Ceiling (≤85%) | Texture Pool (45%) | Geometry Pool (20%) | RTX Accel Pool (25%) | Max Tex Dim | 4K Consigliato |
|---|---:|---:|---:|---:|---:|---:|---|
| `Tier4Gb` | ≤4.5 GiB | ~3.4 GiB | ~1.5 GiB | ~0.7 GiB | ~0.9 GiB | 1024 | No |
| `Tier6Gb` | ≤6.5 GiB | ~5.1 GiB | ~2.3 GiB | ~1.0 GiB | ~1.3 GiB | 2048 | No |
| `Tier8Gb` | ≤9.0 GiB | ~6.8 GiB | ~3.1 GiB | ~1.4 GiB | ~1.7 GiB | 2048 | No |
| **`Tier12Gb` (RTX 3060)** | **11.08 GiB** | **~9.4 GiB** | **~4.2 GiB** | **~1.9 GiB** | **~2.4 GiB** | **4096** | **Sì** |
| `Tier16Gb` | ≤17.0 GiB | ~13.6 GiB | ~6.1 GiB | ~2.7 GiB | ~3.4 GiB | 4096 | Sì |
| `Tier16PlusGb` | >17.0 GiB | ≥19.5 GiB | ≥8.8 GiB | ≥3.9 GiB | ≥4.9 GiB | 8192 | Sì |

- **Esposizione Live in Editor**: `DragonGraphicsStudio` mostra in tempo reale nella barra superiore e in Tab 10 il consumo `VK_EXT_memory_budget` rispetto al `engine_ceiling_mib` della GPU attiva.

## 2. Impatto Misurato sull'Occupazione VRAM (Baseline → Post-Opt)

1. **Preservazione instancing glTF (`GltfImportOptions::preserve_instancing`)**: riduce la memoria mesh GPU di `Cozy Stone Village House.glb` da ~700 MB (copie duplicate per nodo) a **46.9 MB** (`405,599` tris unici, `14,270,408` tris istanziati).
2. **Eliminazione 3 leak VRAM nei cambi scena (`release_scene_gpu_resources` + `drain_deferred`)**:
   - `village` Raster VRAM: `3834 MiB → 1695 MiB` (**−55.8%**)
   - `characters` Raster VRAM: `9240 MiB → 1944 MiB` (**−79.0%**)
   - `characters` RTX VRAM: `5038 MiB → 3918 MiB` (**−22.2%**)
   - Fix WS42 aggiuntivo: `release_scene_gpu_resources()` invoca ora `self.mem_mgr.drain_deferred(&self.device, u64::MAX)` dopo `device_wait_idle()` per restituire immediatamente a `gpu-allocator` i buffer VB/IB e le immagini BCn evictate prima del caricamento della scena successiva.

## 3. Scala Geometria Reale 100K → 50M Triangoli (WS04)

Nel run `scale_rtx3060` (`docs/benchmarks/mandato34/scale_rtx3060/geometry_scale.csv`) l'engine ha istanziato con successo asset reali di `D:\materiale-per-engine` fino a **50,804,256 triangoli istanziati** (`16,934,752` triangoli sorgenti unici, `1704` draw call, `3253 MiB` VRAM, `0.301 ms` GPU / `2.059 ms` wall) senza OOM su RTX 3060 12 GB.
- **Nota di onestà (individuata da WS42 e corretta in `mandato34.rs`)**: nel primo run `scale_rtx3060` i gradini `100K..10M` avevano tutti `14.3M` triangoli perché `sources[0]` era `Cozy Stone Village House.glb` e la sky-sphere non potata di `modernlivingroom.glb` allargava la griglia causando frustum culling (`tris_rendered` basso). `build_massive` è stato corretto per ordinare gli asset dal più leggero al più pesante e potare la sky-sphere (vedi run di verifica `scale_rtx3060_v2` post-soak).

## 4. Limiti Residui
- `VK_EXT_memory_budget` è attivo e monitorato, ma l'eviction automatica proattiva intra-frame di singole texture/pagine in base alla pressione VRAM (streaming LRU GPU-driven) è ancora `PARTIAL` (l'eviction reale avviene oggi sui cambi scena e via DDC cache).
