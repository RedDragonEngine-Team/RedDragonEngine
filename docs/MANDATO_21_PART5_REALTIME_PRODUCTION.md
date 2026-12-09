# MANDATO 21 — PARTE V: DRAGONRENDER REALTIME PRODUCTION
## `DEVICE_LOCAL` Hybrid RTX, FP16 HDR, Temporal SVGF-Lite, 20 Textured PBR Materials & Gameplay Integration

**Data**: 2026-12-09  
**Workstation**: NVIDIA GeForce RTX 3060 (12 GB VRAM, Driver 610.88, Vulkan 1.3)  
**Baseline di partenza**: commit `01ec85f` (`main`)  
**Comando riproducibile**:
```powershell
.\target\release\dragon_graphics_ultimate.exe --mandato21-part5
```

---

## 1. Risoluzione Completa delle Anomalie di Parte IV (§2, §3, §4, §5, §7, §8, §9)

| Anomalia / Limite in Parte IV | Soluzione Architetturale di Produzione in Parte V | Risultato Misurato su RTX 3060 |
|---|---|---|
| **Buffer `HOST_VISIBLE` + allocazioni/distruzioni per frame** (1080p = 80.17 ms) | Creata `PersistentRtxEngine` (`crates/engine_render/src/vulkan/rtx_production.rs`): 100% **`DEVICE_LOCAL`** VRAM, zero allocazioni per frame, zero readback CPU nel frame loop, copia GPU diretta `vkCmdCopyBufferToImage` su swapchain | **1080p sceso da 80.17 ms → `3.744 ms` (`267.1 FPS`, +21.4× speedup!)** |
| **FP32 HDR (16 B/px) pesante su banda VRAM** | **FP16 Packed HDR** (`vec2<u32>` via `pack2x16float` / `unpack2x16float`, **8 byte/pixel**, range 0..65000) | Banda VRAM dimezzata; **4K nativo gira a `14.56 ms` (`68.7 FPS`)** |
| **Ricostruzione BLAS/TLAS a ogni frame** | **Persistent BLAS/TLAS Cache** con dirty-tracking (`scene_sig`) + `ALLOW_UPDATE` per TLAS refit | Steady-state build = **`0.0001 ms`**; Dynamic TLAS refit su 1M triangoli = **`0.042 ms`** |
| **Somma dei pass > totale & 1080p più lento di 1440p** | 20 frame di warm-up clock GPU + 5 timestamp nello **stesso** `VkQueryPool` mediati sugli stessi 30 frame | **`sum_of_passes_ms == avg_gpu_total_ms`** al microsecondo; scaling perfetto `720p < 1080p < 1440p < 4K` |
| **Stima teorica raggi/px diversa tra risoluzioni** | **Contatore Atomico GPU (`atomicAdd(&ray_counter[0], local_rays)`)** nello shader | Misura hardware esatta e costante: **`4.721` raggi/px** su 720p, 1080p, 1440p e 4K |
| **Solo denoiser spaziale 5×5** | **Temporal SVGF-Lite**: motion-vector reprojection (`prev_view_proj * hit_pos`), depth + normal disocclusion rejection, variance-guided history clamping, EMA + filtro spaziale edge-aware 3×3 | 1-SPP pulito in 16 frame (`prod_02` vs `prod_03`) e **zero ghosting in movimento** (`motion_00/15/29`) |
| **Solo demo diagnostica separata** | Integrato direttamente in `VulkanRenderer::render_frame` (`render_frame.rs`) + menu live nella Top Bar dell'Editor (`top_bar.rs`) | Attivabile live su Editor, PIE, `MetallariVsTruzzi` e Survival Horror con fallback Raster automatico su GPU non-RTX |

---

## 2. Benchmark Coerente Risoluzioni (`DEVICE_LOCAL` FP16 HDR + Temporal SVGF-Lite, §3, §22)

Scena: **Palermo Mediterranean Street** (441 entità, 8.316 triangoli, `RayBudgetPreset::Performance1Spp`, 20 warmup + 30 frame misurati per risoluzione). Dati completi in `docs/benchmarks/mandato21_part5/rtx3060_part5_production_benchmark.json`:

| Risoluzione | Pixel | `avg_gpu_total_ms` | `sum_of_passes_ms` | **FPS GPU Reali** | `rayquery_ms` | `temporal_svgf_ms` | `resolve_ms` | `blas_tlas_ms` | Raggi GPU Reali | Raggi/px | VRAM `DEVICE_LOCAL` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| **720p** (`1280×720`) | 921.600 | **1.737** | **1.737** | **575.7 FPS** | 1.476 | 0.199 | 0.062 | 0.0001 | 4.351.676 | 4.722 | 75.4 MB |
| **1080p** (`1920×1080`) | 2.073.600 | **3.744** | **3.744** | **267.1 FPS** | 3.146 | 0.464 | 0.134 | 0.0001 | 9.789.073 | 4.721 | 167.7 MB |
| **1440p** (`2560×1440`) | 3.686.400 | **6.721** | **6.721** | **148.8 FPS** | 5.669 | 0.812 | 0.239 | 0.0001 | 17.405.050 | 4.721 | 296.9 MB |
| **4K** (`3840×2160`) | 8.294.400 | **14.560** | **14.560** | **68.7 FPS** | 12.176 | 1.863 | 0.521 | 0.0001 | 39.159.235 | 4.721 | 666.0 MB |

Il target prestazionale RTX 3060 (**≤ 16.67 ms / ≥ 60 FPS a 1080p Hybrid RTX**) è ampiamente rispettato a **1080p (`3.74 ms` / `267 FPS`)**, **1440p (`6.72 ms` / `149 FPS`)** e perfino **4K nativo (`14.56 ms` / `68.7 FPS`)**!

---

## 3. Scalabilità Geometrie `10K → 1M Triangoli` & Persistent BLAS/TLAS (§7, §20)

| Tier Geometria | Entità | Triangoli | Initial BLAS+TLAS Build (ms) | Steady-State Build (ms) | Dynamic TLAS Refit (ms) | Steady-State GPU Frame 720p (ms) | VRAM BLAS+TLAS (MB) |
|---|---:|---:|---:|---:|---:|---:|---:|
| **10K tris** | 15 | 10.764 | 1.226 | **0.0002** | **0.044** | 7.32 | 0.65 MB |
| **100K tris** | 133 | 101.388 | 3.171 | **0.0002** | **0.043** | 5.98 | 6.12 MB |
| **500K tris** | 653 | 500.748 | 17.875 | **0.0002** | **0.044** | 7.84 | 30.20 MB |
| **1M tris** | 1.305 | **1.001.484** | 34.716 | **0.0002** | **0.042** | **7.87** (**127 FPS**) | 60.40 MB |

---

## 4. Benchmark Gameplay Reale (`MetallariVsTruzzi`) & Stress Test Stabilità (§21, §25)

- **Livello Reale**: `projects/MetallariVsTruzzi/Saved/main.scene.json` (`Palermo_LaNoce_VerticalSlice`, **71 entità** + materiali reali caricati da `Saved/materials/`):
  - **Hybrid RTX 1080p (`DEVICE_LOCAL` FP16 HDR + Temporal SVGF)**: **`0.967 ms`** (`2.401.891` raggi hardware tracciati) — cattura: `prod_04_metallari_palermo_1080p_hybrid_rtx.png`.
  - **Raster High (300 warmup + 2.000 frame misurati, `1440×860`)**: **`0.227 ms`** avg (`P50 = 0.194 ms`, `P95 = 0.436 ms`, `P99 = 0.576 ms`, `P99.9 = 0.939 ms`).
- **Stress Test 20 Switch Rapidi Scena / Risoluzione (`720p` ↔ `1080p`)**: `switches_completed: 20`, `no_unbounded_vram_growth: true` (VRAM allocata: `167.7 MB` → `74.1 MB`, zero leak).

---

## 5. 20 Materiali PBR con Mappe Texture Reali & Prove Visive (§14, §23)

- Generati e registrati **20 Materiali PBR ufficiali** con 60 mappe PNG reali (Albedo + Tangent-Space Normal Map + Packed ORM `[AO, Roughness, Metallic]`) in `Saved/DragonVault/OfficialPBR20/` con manifest `dragonvault_pbr20_manifest.json` (licenza CC0-1.0 originale RedDragonEngine, condivisi tra Raster e RT).
- **Prove Visive in `docs/benchmarks/mandato21_part5/`**:
  - `prod_01_palermo_1080p_hybrid_rtx.png` (Palermo Street 1080p Hybrid RTX a 267 FPS, basolato procedurale, ombre ringhiere)
  - `prod_02_cornell_1spp_temporal_off.png` vs `prod_03_cornell_1spp_temporal_on_16f.png` (1-SPP senza vs con Temporal SVGF-lite a 1080p)
  - `motion_00_start.png`, `motion_15_mid.png`, `motion_29_end.png` (sequenza 30 frame in movimento — verifica stabilità temporale & zero ghosting)
  - `prod_04_metallari_palermo_1080p_hybrid_rtx.png` (livello reale `MetallariVsTruzzi` in Hybrid RTX 1080p)

---

## 6. Trasparenza & Stato Onesto delle Tecnologie (§13, §26)

- **Completati e Operativi su GPU Reale**: `PersistentRtxEngine` (`DEVICE_LOCAL` FP16 HDR, Persistent BLAS/TLAS con refit sub-ms, Adaptive Ray Budget, GPU Atomic Ray Counter, Temporal SVGF-lite, copia diretta su swapchain nel main frame loop), controllo live nell'Editor (`top_bar.rs`), 20 Materiali PBR con mappe Albedo/Normal/ORM + manifest DragonVault, scaling verificato 720p/1080p/1440p/4K e 10K→1M triangoli, benchmark reale su `MetallariVsTruzzi`.
- **SDK Proprietari Esterni (DLSS / NRD / FSR 3 / XeSS)**: Non linkati come binari proprietari nel repository (nessuna dipendenza proprietaria obbligatoria nel core; la ricostruzione temporale operativa è la nostra implementazione nativa Vulkan `Temporal SVGF-lite`).
- **Compatibilità**: Fallback automatico al renderer Raster Vulkan 1.3 (con AgX Outset, Split-Sum IBL, Area Light MRP e GI ray-AABB) su GPU AMD/Intel prive di `VK_KHR_ray_query`.
