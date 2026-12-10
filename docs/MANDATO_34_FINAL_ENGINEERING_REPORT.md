# Mandato 34 — Final Engineering Report (WS41, WS42)

- **Engine**: RedDragonEngine (`c:\Users\Marco\RedDragonEngine`, branch `main`)
- **Hardware Rilevato**: NVIDIA GeForce RTX 3060 **12 GB** (`0x2504`, driver `610.88`, Vulkan `1.4.341`, 11.08 GiB `DEVICE_LOCAL` OS budget, no ReBAR 214 MiB BAR, PCIe Gen3 x16), Intel Core i7-8700K (6C/12T), 32 GB DDR4-2667, Rust `1.100.1`
- **Directory Asset Utente**: `D:\materiale-per-engine` (rigorosamente in **SOLA LETTURA**, 11 asset `USER_LOCAL / LICENSE_UNKNOWN` inventariati)
- **Vincoli Rispettati**: `MetallariVsTruzzi` escluso al 100%; **zero `git push`** (solo commit locali atomici); nessun bypass UAC; nessuna terminazione di applicazioni utente.

---

## 1. Sintesi delle Implementazioni Reali del Mandato 34

1. **HDRI Studio & OpenEXR Production Pipeline (`WS21`, `PRODUCTION_VERIFIED`)**:
   - Abilitato decoder OpenEXR nativo (`image` `exr` feature / `exr 1.74.3`).
   - Creati `crates/engine_render/src/hdri_studio.rs`, `crates/engine_render/src/vulkan/env_ibl.rs`, `hdri_env.wgsl`, `tonemap.wgsl`: solid-angle downsample `<1e-5`, prefiltraggio GGX 6-mip su Rayon, SH9, importance sampler 2D, cache DDC persistente (`Saved/DDC/hdri/`, 970–3892 ms cold → 2.9–37.6 ms warm) con validazione anticorruzione (WS42).
   - Cablato live sia nel renderer Raster (`SCENE_WGSL` + `SKY_WGSL`, binding 12/13) che in `PersistentRtxEngine` e nell'Editor `DragonGraphicsStudio`, testato su tutti i 6 EXR 4K reali.
2. **Stabilità Vulkan, Lifetime Risorse & `VK_EXT_memory_budget` (`WS25`, `WS26`, `WS27`, `GPU_VERIFIED`)**:
   - Abilitati `VK_EXT_memory_budget` (`query_memory_budget`, `device_local_usage_mib`), 6 tier adattivi `VramBudgetProfile` (`4/6/8/12/16/16+ GB`, ≥15% OS headroom) e messenger `VK_EXT_debug_utils` reale.
   - Risolti 3 leak VRAM reali nei cambi scena (`mesh_cache`, `extra_pbr_textures`, RTX `texture_images`), i 3 warning `clearValueCount` sul shadow pass, lo use-after-free di `pre_plate_cache` (WS42) e lo svuotamento immediato `drain_deferred(u64::MAX)` in `release_scene_gpu_resources()`.
   - Verificati **0 errori, 0 warning, 0 performance notice** sotto `VK_LAYER_KHRONOS_validation` `1.4.370` + `VK_LAYER_VALIDATE_SYNC=1`.
3. **glTF 2.0 Importer & Rigging (`WS22`, `GPU_VERIFIED`)**:
   - Introdotto `GltfImportOptions { bake_skinned_rest_pose, preserve_instancing }` + `node_instances` in `crates/engine_assets/src/lib.rs`: taglia la memoria GPU di `Cozy Stone Village House.glb` da ~700 MB a **46.9 MB**, risolve il rest-pose skinning di `fsb_operator.glb` e protegge i rig collassati (`base_mesh.glb`) con guardia dedicata, parsing live di `KHR_materials_unlit` e trasformazione delle tangenti esplicite (WS42).
4. **DragonMaterial PBR Live in Raster & Shadow Bias (`WS07`, `WS13`, `WS18`, `VISUALLY_VERIFIED`)**:
   - Cablati live in `SCENE_WGSL` i BRDF prima inattivi: `Anisotropy` (`sm=7`), `Charlie Sheen` (`sm=8`), `Thin-Film Iridescence` (`sm=9`), `Refractive Transmission` (`sm=10`), `TwoSidedFoliage` (`sm=11`), `Pearl ClearCoat+Iridescence` (`sm=12`) con shadow casting esteso, slope-adaptive normal-offset bias, guardia `NaN` su `normalize(l+v)` e conservazione dell'energia (WS42).
5. **RTX Performance Engineering (`WS11`, `WS28`, `GPU_VERIFIED`)**:
   - Cache O(1) `cached_scene_key` (+ `w.invalidate_caches()` in `EngineCommand` da WS42) e `descriptors_dirty` (da 24 a 6 `vkUpdateDescriptorSets` a regime).
6. **Editor `DragonGraphicsStudio` Live (`WS29`, `WS30`, `WS31`, `EDITOR_READY`)**:
   - Sync bidirezionale (`pull_from_renderer` + `sync_with_renderer`, zero clobber e telemetria valida al frame 1), 20 `ViewportMode` debug views, A/B split, Adaptive FPS, 6 ToneMapper (`ToneMapperKind::ALL`), HDRI loader/sliders e barra VRAM reale `VK_EXT_memory_budget`.
7. **10 Vertical Slice Showcase, Path Tracer Reference & Soak Test 15 min (`WS32`–`WS37`)**:
   - Tutte e 10 le vertical slice 1080p renderizzate (Raster + RTX) e ispezionate visivamente.
   - Path Tracer 64/128/256 SPP + suite PSNR/SSIM/RMSE/heatmap 4× (`Raster vs RTX: 20.31 dB / SSIM 0.8840`; `RTX vs PT256: 14.08 dB` vs `Raster vs PT256: 12.32 dB`).
   - Soak test cronometrato **15.2 minuti** (`76,440` frame, `49` cambi scena, `294` resize, `0` errori Vulkan, `0` NaN/Inf, `0` drift su `live_buffers`/`live_images`).

---

## 2. Revisione Indipendente Multi-Agente (`WS42`)

Eseguita tramite **2 subagenti `research` indipendenti in sandbox read-only**:
- **Reviewer #1 — Vulkan & Shader**: individuati **1 CRITICAL** (UAF `pre_plate_cache` depth views distrutte da `extra_pbr_textures`), **4 HIGH** (`cached_scene_key` bypassato da mutazioni `EngineCommand`, `drain_deferred` mancante in `release_scene_gpu_resources`, energy conservation `is_transmissive`, `NaN` hazard `normalize(l+v)` quando `l == -v`), **3 MEDIUM** (aniso tangent/G_smith, sheen/clearcoat/foliage energy & shadow self-bias, `read_ddc` OOM/overflow), **2 LOW**.
- **Reviewer #2 — Pipeline, Editor & Truthfulness**: confermata **zero inflazione di stato** e **zero percentuali arbitrarie UE5** nei report; individuati **6 HIGH** (`KHR_materials_unlit` non parsato, tangenti/guardia empty in `bake_skinned_rest_pose`, clobber one-way + lag frame-1 in `DragonGraphicsStudio`, 3 widget mancanti + label `RTX 5060 Ti` in Tab 10, `build_massive` griglia 3.2 km e ordine asset, `run_mandato34_validate` senza `ensure!` su errori VVL) e **4 MEDIUM/LOW**.

**Risoluzione**: tutti i finding **CRITICAL** (1/1) e **HIGH** (10/10) più il **MEDIUM** `read_ddc` overflow e le inesattezze minori dei nomi file sono stati corretti nel codice e verificati con `691/691` test automatici verdi (`667` workspace + `24` GPU `--ignored`).

---

## 3. Distanze Tecnologiche Residue e Prossimi Interventi (Ordinati per Impatto)

1. **TLAS Multi-Istanza con BLAS condivisi in `PersistentRtxEngine` + BLAS Compaction**: oggi le istanze RTX vengono appiattite in `ProdTriGpu` (~5.2 GB su `village` 14.3M tris); passare a BLAS per-mesh + TLAS instancing ridurrà la VRAM RTX fino a ~8× su scene istanziate.
2. **DragonGeometry Meshlet DAG + Hi-Z Occlusion Compaction (`WS02`) & Visibility Buffer (`WS03`)**: completare il cablaggio nel renderer principale per scalare oltre 50M triangoli visibili con draw call O(1) via `vkCmdDrawMeshTasksEXT` (supportato dalla RTX 3060) + fallback compute/indirect.
3. **Dynamic GI (DDGI Probe Volumes, `WS09`) e ReSTIR DI/GI (`WS10`)**: promuovere da `SCAFFOLD_ONLY` a pass live nel renderer Raster/Hybrid per GI multi-bounce dinamica in interni chiusi (dove oggi `interior` RTX costa 63 ms a 1080p per 17.2 rays/px).
4. **Dragon Virtual Texturing (`WS05`) + Runtime BC7/KTX2 Cooking (`WS06`)**: cablare `sparseResidencyImage2D` (rilevata hardware sulla RTX 3060) + feedback pass + LRU page cache per texture 4K/8K.
5. **DragonTSR nel Viewport Editor (`WS15`) & Denoiser Multi-Componente (`WS12`)**: portare DragonTSR dall'harness al viewport interattivo dell'editor e separare i canali di denoising (diffuse GI, specular, shadows, AO).
6. **Soak Test Estesi (`30m / 60m / 4h / 8h`) & Deferred Destruction Timeline Semaphores (`WS25`, `WS37`)**: sostituire `device_wait_idle()` nei cambi scena con timeline semaphores non-bloccanti ed eseguire i tier di soak di lunga durata.
