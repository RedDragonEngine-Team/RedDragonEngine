# MANDATO 35 — RTX Memory & Compaction Report (`WS23`, `WS25`, `WS39`)

## 1. Stato di Classificazione
- **BLAS Compaction, Scratch Pooling & Shared Geometry Memory (`WS23`, `WS25`)**: **`GPU_VERIFIED` / `VISUALLY_VERIFIED` / `EDITOR_READY`**
- **Evidenze JSON/CSV**:
  - [`docs/benchmarks/mandato35/RTX/rtx_stress_report.json`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/RTX/rtx_stress_report.json)
  - [`docs/benchmarks/mandato35/RTX/rtx_instance_scaling.csv`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/RTX/rtx_instance_scaling.csv)
  - [`docs/benchmarks/mandato35/RTX/village_shared_blas_rtx_1080p.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/RTX/village_shared_blas_rtx_1080p.png)

---

## 2. Scomposizione Completa della Memoria RTX (`Cozy Stone Village House.glb`, 1080p)

La scena `Cozy Stone Village House.glb` rappresenta lo stress test reale primario richiesto da `WS25`:
- **Entità mesh attive**: `491` (`60` mesh uniche, `39` mesh condivise più volte, rapporto di duplicazione geometrica **`35,25×`**).
- **Triangoli**: `405.611` triangoli unici → **`14.298.476` triangoli istanziati** + `14` luci puntuali `KHR_lights_punctual`.
- **Mappe texture PBR**: `161` texture assegnate → **`161` risolte in VRAM (`0` descriptor overflow)**.

### 2.1 Tabella Prima / Dopo (M34 vs M35 sulla stessa RTX 3060 12 GB)

| Componente Memoria VRAM | Mandato 34 (World-Flattened) | Mandato 35 (Shared Compacted BLAS + TLAS) | Differenza Assoluta | Differenza % |
|---|---:|---:|---:|---:|
| **BLAS non compattate** | ~1.613,50 MiB (1 mega-BLAS) | 21,98 MiB (60 BLAS uniche temporanee) | -1.591,52 MiB | -98,64% |
| **BLAS compattate residenti** | N/A (non compattate) | **10,22 MiB** (`10.716.160 B`, ratio `0,4650`) | -1.603,28 MiB | **-99,37%** |
| **TLAS (`491` istanze hardware)** | inclusa sopra | **0,14 MiB** (`149.888 B`) | — | — |
| **Totale BLAS + TLAS residente** | **1.613,50 MiB** | **10,36 MiB** (`10.866.048 B`) | **-1.603,14 MiB** | **-99,36%** |
| **Buffer attributi triangoli (`MeshTriGpu`)** | ~3.940,00 MiB (duplicato) | **49,51 MiB** (`51.918.208 B`, 128 B/tri unico) | **-3.890,49 MiB** | **-98,74%** |
| **SSBO Istanze + Materiali + Luci** | ~1,20 MiB | **0,07 MiB** (`73.216 B`) | -1,13 MiB | -94,17% |
| **Scratch Buffer Pool riutilizzabile** | allocazioni transitorie per-build | **1,02 MiB** (`1.068.800 B`) | pooled | — |
| **Texture PBR residenti (`161` mappe)** | ~1.490 MiB (128 cap) | **1.818,93 MiB** (`1.907.284.992 B`, tutte 161!) | +328,93 MiB (33 tex non più scartate) | +22,08% |
| **Render Target + Denoiser History (1080p)** | 181,93 MiB | **181,93 MiB** (`190.771.200 B`) | 0,00 MiB | 0,00% |
| **Totale Heap `DEVICE_LOCAL` (`VK_EXT_memory_budget`)** | **7.782,00 MiB** (`8.224 MiB` picco) | **3.222,52 MiB** (`3,15 GiB`) | **-4.559,48 MiB** (`-5.001,5 MiB` vs picco) | **-58,59%** (`-60,82%` vs picco) |

> **Nota di trasparenza ingegneristica (`WS25`)**: Come previsto dal mandato, la memoria attribuibile alla **geometria RTX duplicata (BLAS + TLAS + `MeshTriGpu`)** è scesa da **`~5.553,5 MiB` a `59,87 MiB` (`-98,92%`)**, superando ampiamente l'obiettivo aspirazionale del `-50%`. La VRAM totale riportata dal driver (`3.222,5 MiB`, comunque inferiore di **`4,45 GiB`** rispetto ai `7.782 MiB` di M34) è ora dominata legittimamente dalle **161 texture PBR ad alta risoluzione non compresse (`1.818,9 MiB`)** — ora tutte caricate senza il precedente tetto di 128 descriptor — più il contesto Raster/offscreen (`1.110,9 MiB` in solo Raster) e i render target FP16 del denoiser (`181,9 MiB`). Il cooking BC7/KTX2 e lo streaming virtualizzato delle texture appartengono al perimetro del **Mandato 36**.

---

## 3. Efficienza della Compaction Hardware BLAS (`WS23`)

- **Villaggio (`60` mesh uniche, `405.611` triangoli)**:
  - Dimensione pre-compaction richiesta dal driver: `23.044.224 B` (`21,98 MiB`).
  - Dimensione post-compaction (`CopyAccelerationStructureModeKHR::COMPACT`): `10.716.160 B` (`10,22 MiB`).
  - **Rapporto di compaction**: **`0,4650` (`-53,50%` di risparmio netto sulle BLAS)**, eseguito una tantum al caricamento in **`61,90 ms` CPU totali** per tutte le 60 mesh.
- **Spada (`sword_08.glb`, `1` mesh unica, `3.044` triangoli)**:
  - Pre-compaction: `176.000 B` (`171,9 KiB`) → Post-compaction: `88.064 B` (`86,0 KiB`), **rapporto `0,5004` (`-49,96%`)**.
  - Scalando da **`1` a `10.000` istanze (`30.440.000` triangoli istanziati)**, la memoria BLAS (`86,0 KiB`) e `MeshTriGpu` (`380,5 KiB`) rimangono **rigorosamente costanti $O(1)$**, mentre la sola TLAS cresce linearmente da `2,0 KiB` a `2,88 MiB` (`~301 B/istanza`), mantenendo l'uso complessivo di `VK_EXT_memory_budget` piatto a **`760,27 MiB`**.

---

## 4. Gestione Scratch Memory e Ciclo di Vita (`WS23`, `WS44`)

- **`ScratchBufferPool`**: mantiene un singolo buffer `STORAGE_BUFFER | SHADER_DEVICE_ADDRESS` riutilizzato sia per la costruzione delle BLAS sia per gli aggiornamenti della TLAS, crescendo monotonicamente solo quando una mesh o una TLAS richiede più scratch (`1,02 MiB` sul villaggio; `1,05 MiB` su `10.000` istanze) ed evitando centinaia di `vkAllocateMemory`/`vkFreeMemory` per scena.
- **Rilascio immediato dei buffer di build**: i buffer temporanei `vbuf`/`ibuf` e le BLAS non compattate vengono distrutti subito dopo il completamento sincronizzato con `vkWaitForFences` del batch di compaction, prima ancora del primo dispatch `RayQuery`, eliminando picchi transitori di VRAM.
- **Telemetria live nell'Editor (`WS39`)**: tutti i contatori (`blas_unique_count`, `shared_mesh_count`, `geometry_duplication_ratio`, `blas_uncompacted_bytes`, `blas_compacted_bytes`, `blas_compaction_ratio`, `tlas_bytes`, `scratch_pool_bytes`, `mesh_tri_arena_bytes`, `texture_vram_bytes`, `render_target_vram_bytes`) sono esposti senza simulazioni nel tab **RTX Profiler & Memory** di Dragon Graphics Studio 2.0.
