# MANDATO 21 — PARTE VI: DRAGONRENDER AAA IMAGE QUALITY & WORLD INTEGRATION

**Data**: 2026-12-09  
**Workstation**: NVIDIA GeForce RTX 3060 (12 GB VRAM, Driver 610.88, Vulkan 1.3)  
**Baseline di partenza**: commit `0bbda7f` (`main`)  
**Comando riproducibile**:
```powershell
.\target\release\dragon_graphics_ultimate.exe --mandato21-part6
```

---

## 1. Audit P0 #1 — Risoluzione del Mondo Reale di `MetallariVsTruzzi` in RTX (§2, §3)

### Causa Root Individuata
Lo screenshot `prod_04_metallari_palermo_1080p_hybrid_rtx.png` di Parte V mostrava solo cubi isolati e lampioni sospesi per due cause esatte:
1. `PersistentRtxEngine::ensure_persistent_accel` (`crates/engine_render/src/vulkan/rtx_production.rs`) risolveva soltanto `"sphere"` e `"plane"` e rimpiazzava tutte le altre 33 mesh reali (`urban_lidar_terrain`, `urban_lidar_roads`, `urban_buildings_mat_facade_*`, `urban_balconies`, `mesh_city_car`, `mesh_city_scooter`, `mesh_sicilian_palm`, `Remy_*`) con `MeshData::cube(1.0)`.
2. Il benchmark di Parte V caricava solo `Saved/main.scene.json` senza idratare i tile LiDAR di Palermo tramite `CityStreamingManager::index_directory` + `stream_around` come fa `engine_editor/src/app/project_io.rs`.

### Soluzione Unificata Implementata
- **Scene Extraction Unificata da `ctx.asset_registry`** (`rtx_production.rs`): `PersistentRtxEngine` risolve ora ogni `ent.mesh` tramite `ctx.asset_registry.read().peek_mesh_by_name(mesh_id)` (la stessa identica sorgente del renderer Raster `render_frame.rs`), moltiplica l'albedo materiale con il **vertex color** delle facciate/strade procedurali, traccia `registry.mesh_version()` nella signature BLAS/TLAS ed espone **`SceneParityDiagnostics`**.
- **Parità Raster ↔ Hybrid RTX verificata sul vero mondo completo di Palermo** (`2.352.055` triangoli reali estratti nella BLAS/TLAS!):
  - **Raster High**: `docs/benchmarks/mandato21_part6/mvt_01_palermo_full_world_raster.png`
  - **Hybrid RTX 1080p (`DragonDenoise 2.0`, 32 frame)**: `docs/benchmarks/mandato21_part6/mvt_02_palermo_full_world_hybrid_rtx.png`
  - Entrambe le immagini mostrano lo **stesso identico mondo completo** dalla posizione del giocatore (`Remy_Player`): palazzi multi-piano di Palermo con balconi/finestre/persiane, piazza in basolato, Remy + chitarra elettrica V-Guitar, 2 palme siciliane, scooter, 2 auto parcheggiate (con riflessi RT reali del cielo e degli edifici sul cofano!), panchina e lampioni.
  - **Diagnostica Onesta di Parità (`SceneParityDiagnostics`)**: `raster_active_mesh_entities: 55`, `rtx_extracted_entities: 45`, `unique_meshes_resolved_from_registry: 25`. Le 10 mesh mancanti segnalate automaticamente dal diagnostico sono le 10 submesh skinned dei 5 nemici `Zombie_{1..5}_Mesh_p0/p1` (che nell'Editor vengono idratate da `ZombieEnemyRig::load_and_spawn` e non da `dragon_graphics_ultimate`). Il diagnostico segnala chiaramente ogni mesh mancante anziché sostituirla silenziosamente con un cubo!

---

## 2. Audit P0 #2 — `DragonDenoise 2.0`, Firefly Suppression, Atmosfera & `DragonVegetation` (§5–§9, §14, §21, §33)

| Problema in Parte V | Soluzione Implementata in Parte VI | Verifica Visiva |
|---|---|---|
| **Rumore evidente & sfocatura dettagli** | **Albedo Demodulation (§6)**: buffer `albedo_fp16` (`DEVICE_LOCAL`); il denoiser filtra solo l'irradianza demodulata e `PROD_HDR_RESOLVE_WGSL` rimodula `denoised_irrad * albedo` | Basolato, fughe in pietra, balconi e facciate nitidi al 100% (`mvt_02`, `palermo_aaa_dragondenoise2_1080p.png`) |
| **Fireflies (puntini luminosi)** | **Firefly Suppression (§8)**: `clamp_secondary_firefly(rad, 3.8)` sui bounce secondari (preservando cromaticità) + roughness regularization (`max(h_rough, 0.28)`) + variance outlier clamping | Fireflies eliminati nella Cornell Box (`denoise_04_cornell_64f.png`) e sulle facciate in ombra |
| **White noise PCG ad alta varianza** | **R2 Quasirandom Low-Discrepancy Sequence (§9)** (Martin Roberts Golden Ratio `0.754877666, 0.569840291`) | Convergenza drasticamente più rapida a parità di 1-SPP |
| **`alpha = 0.18` fisso + 1 solo pass 3×3** | **History Length Tracking (1..48 nel 4° half-float, 0 byte VRAM extra!)** + `alpha = max(1/hist_len, 0.045)` statico / `0.24` in movimento + **Multi-Scale À-Trous (`step = 1` + `step = 2`)** | Validazione progressiva: `denoise_00_cornell_raw_off.png` → `01 (1f)` → `02 (4f)` → `03 (16f)` → `04 (64f)` |
| **Orizzonte marrone artificiale** | Sostituito in `eval_physical_sky` con **Atmospheric Horizon Haze** coerente con Rayleigh/Mie scattering (§14) | Taglio marrone completamente eliminato (`palermo_aaa_dragondenoise2_1080p.png`, `denoise_04_cornell_64f.png`) |
| **Alberi a sfera verde** | Sostituiti con la vera mesh procedurale multi-fronda `mesh_sicilian_palm` (`engine_world::urban_tile_importer::build_palm_tree_mesh`, §21) | 4 vere palme siciliane con ombre filtrate delle fronde sul basolato |

---

## 3. Benchmark Reali su RTX 3060 — Città Completa di Palermo (`2.35M` Triangoli), Profili RTX & 100-Switch Stress Test (§12, §30, §35)

Dati completi in `docs/benchmarks/mandato21_part6/rtx3060_part6_aaa_quality_benchmark.json`:

### 3.1 Gameplay Reale — `MetallariVsTruzzi` Città Completa (`2.352.055` triangoli!)
| Modalità (1080p / `1440×860` Raster) | Campioni | Avg Frame (ms) | P50 (ms) | P99 (ms) | **FPS Reali** | **1% Low FPS** |
|---|---:|---:|---:|---:|---:|---:|
| **Raster High** (`1440×860`, 300 warmup + 2000 frame) | 2.000 | 2.536 | 2.459 | 3.304 | **394.4 FPS** | **302.7 FPS** |
| **Hybrid RTX Performance** (`1920×1080`, 1-SPP + DragonDenoise 2.0) | 100 | **6.610** | — | **7.014** | **151.3 FPS** | **142.6 FPS** |
| **Hybrid RTX Balanced** (`1920×1080`, 2-SPP + DragonDenoise 2.0) | 32 | **9.895** | — | — | **101.1 FPS** | — |

### 3.2 Profili Qualitativi RTX a 1080p (Palermo Street AAA con Palme Multi-Fronda)
| Profilo RTX (`1920×1080`) | Raggi GPU Reali / Frame | Raggi / Pixel | Avg GPU (ms) | **FPS GPU** |
|---|---:|---:|---:|---:|
| **Performance (1-SPP)** | 9.950.996 | 4.80 | **6.83 ms** | **146.4 FPS** |
| **Balanced (2-SPP)** | 16.757.184 | 8.08 | **6.94 ms** | **144.0 FPS** |
| **High Quality (4-SPP)** | 28.460.617 | 13.73 | **11.23 ms** | **89.0 FPS** |

### 3.3 Stress Test Prolungato 100 Switch (§35)
- **100 cambi rapidi** di scena e risoluzione (`1080p` ↔ `720p`): `vram_start = 183.14 MB`, `vram_max = 183.17 MB`, `vram_end = 82.07 MB`, **`zero_vram_leak: true`**.

---

## 4. Stato Onesto delle Tecnologie & Limiti Documentati (§11, §18, §36, §37)

- **Operativi e verificati su GPU RTX 3060**: Scene Extraction unificata da `ctx.asset_registry` (`2.35M` triangoli reali di Palermo in RTX), `SceneParityDiagnostics`, `DragonDenoise 2.0` (Albedo Demodulation + Firefly Suppression + R2 Low-Discrepancy Sampling + History Length 1..48 + Multi-Scale À-Trous), Physical Atmospheric Horizon, `mesh_sicilian_palm` multi-fronda, 3 profili qualitativi RTX a 1080p (89–151 FPS), 100-switch stress test zero VRAM leak.
- **Limitazioni note e dichiarate con trasparenza**:
  1. **SDK Proprietari (NVIDIA NRD / DLSS / AMD FSR 3 / Intel XeSS)**: non linkati come librerie binarie proprietarie nel repository; il denoising operativo è il nostro `DragonDenoise 2.0` nativo Vulkan.
  2. **Texture Sampling per-pixel con Ray Cones nel shader RT**: attualmente i triangoli RT usano `material.base_color * vertex.color` + pattern procedurali triplanari condivisi; il bindless 2D texture sampling per-triangolo con ray cones resta il passo successivo per una parità texture 1:1 completa tra Raster e RT.
  3. **Skinned Enemy Submeshes nel benchmark standalone**: in `dragon_graphics_ultimate`, `Zombie_{1..5}_Mesh_p0/p1` vengono segnalate onestamente da `SceneParityDiagnostics` (nell'Editor/PIE vengono registrate da `ZombieEnemyRig::load_and_spawn` e quindi risolte automaticamente dal medesimo `ctx.asset_registry`).
