# MANDATO 43 — REDDRAGONENGINE: Final Technical Report
## Advanced Light Transport, Neural Reconstruction & Ultimate Image Quality

**Data:** 12 dicembre 2026  
**Branch:** `feature/mandato-43-advanced-light-transport` (worktree isolato `D:\RedDragonEngine-M42`, base M42 tip `e940c38`)  
**Hardware Certificato:** NVIDIA GeForce RTX 3060 12 GB (Vulkan 1.4.341, Driver 610.88, Timestamp `1 ns`) · Intel Core i7-8700K · 32 GB DDR4  
**Directory Evidenze:** `D:\rde-m43-evidence`

---

## 1. Sintesi Esecutiva dei Risultati Raggiunti

Il Mandato 43 ha chiuso integralmente le criticità rimaste aperte dal Mandato 42 e introdotto un salto architetturale e visivo misurato su **15 scene di validazione e produzione**, **5 ripetizioni alternate in `--release`**, **due sequenze temporali da 600 frame**, **confronto multi-SPP con Blender 4.3 Cycles** e **validazione Khronos Vulkan Validation Layers con zero errori (`Some((0, 0, 0))`)**:

1. **Continuità Lineare HDR Cross-Backend & GBuffer 5-MRT Compatto (`-25%` Banda/VRAM)**:
   - Preservazione radiometrica `[0.18, 1.0, 4.0, 16.0, 64.0, 256.0]` dimostrata con dump OpenEXR **prima e dopo il resolve/TAA** (`.exr` e `.post.exr`), in **RTX Hybrid** e nel **Path Tracer (`64..512 SPP`)** con `0` NaN/Inf e un'unica trasformazione display finale (`AgX`).
   - Impronta dei 5 MRT ridotta da `32 B/px` (`63.3 MiB` @ 1080p) a **`24 B/px` (`47.5 MiB` @ 1080p, `-25%`)** tramite `A2B10G10R10_UNORM_PACK32` e `B10G11R11_UFLOAT_PACK32`, bloccando inoltre la corruzione GBuffer da parte dei materiali traslucidi (`color_write_mask = empty()` sugli MRT `1..4`).

2. **Vera Global Illumination Dinamica Fuori Schermo con Occlusione Porte/Pareti (`WS02`)**:
   - Superata la limitazione puramente screen-space di `local_bounce` con un volume dinamico di **8 probe 3D world-space** (costruito dall'intera scena indipendentemente dal frustum camera, con isteresi temporale `0.75`) accoppiato a **4 occlusori AABB dinamici** testati per pixel via intersezione esatta segmento-slab di Kay-Kajiya (`eval_world_dynamic_gi`).
   - **Cornell Box con sorgente dietro la camera**: incremento luma **`+25.57` MAD** (`84.4%` pixel illuminati indirettamente) e color bleeding rosso/verde verificato in EXR lineare.
   - **Due stanze comunicanti con sorgente fuori schermo**: a **porta chiusa** nessun light leak (`luma = 36.75`); a **porta aperta** il rimbalzo indiretto illumina la stanza osservata (**`luma = 57.24`, `+55.8%`**).

3. **Integrazione Realtime Persistente Intel XeSS-SR v3.0.2 (`libxess.dll` ABI `2.0.2`) nella Viewport (`WS06`)**:
   - Trasformato il singolo probe statico M42 in un upscaler Vulkan 1.3 per-frame persistente (`XessProductionUpscaler`) con `xessGetInputResolution` dinamico, jitter Halton a 32 fasi `[jx, -jy]`, compute shader GPU di velocity dilatata `3×3` ad alta risoluzione (`RG16F`), reset su camera cut e output diretto nella viewport e nei PNG.
   - A `1920×1080` sul soggiorno da `2.44M` triangoli (5 repliche `--release`):
     - **Nativo 1080p M43**: `10.565 ms` GPU (`94.65 FPS` GPU / `77.81` wall FPS)
     - **XeSS Ultra Quality (`1280×720 -> 1080p`)**: **`8.035 ms` GPU (`124.46 FPS` GPU, `+31.5%` / `100.28` wall FPS)**
     - **XeSS Quality (`1130×636 -> 1080p`, fallito in M42, ora attivo!)**: **`6.562 ms` GPU (`152.39 FPS` GPU, `+61.0%` / `115.93` wall FPS)**

4. **Stabilità Temporale Sotto Soglia (`MAD = 0.306 < 0.35`) & Correzione Camera Cut Frame 360 (`WS09`)**:
   - Sulla stessa sequenza di 600 frame del soggiorno a `1920×1080`, la MAD statica scende da `1.722` (iniziale) e `0.710` (M42) a **`0.306`** (`0.279` nella finestra a esposizione ridotta, **`-57.0%` rispetto a M42**), **aumentando** al contempo la nitidezza spaziale dei bordi (`horiz_grad` `2.758 -> 3.108`, `+12.7%`, zero blur!).
   - Il camera cut al **frame 360** viene ora intercettato esattamente (`history_used = false` sia in `DragonTemporal` sia in `XeSS-SR`).

5. **Ombre Attive PCSS (`shadow_pass = true`), Vetri Fisici (`+93%` Leggibilità) e Path Tracer `100.0%` Energ-Conserving**:
   - Certificata la scena dedicata `13_active_shadows_pcss` con `shadow_pass = true` su ogni frame (`shadow_atlas_ms = 0.121 ms`, rotazione IGN sull'8-tap PCSS blocker search, sbarre da `4.5 cm` e sfere di contatto).
   - Eliminata la velatura grigia della finestra `window_surface_57` (`+93.0%` gradiente orizzontale e `+112.8%` dinamica tonale sul crop `480×320`) e validati 3 strati di vetro sovrapposti (`14_layered_glass_optics`).
   - Azzerata la perdita del 6–7% sul metallo ruvido nel Path Tracer tramite campionamento **Heitz 2018 GGX VNDF + rimbalzo multi-scattering inter-faccetta**: tutte le 18 patch del forno bianco misurano **`1.00000`** da `64` a `512 SPP` (`< 0.07%` da Blender 4.3 Cycles).

---

## 2. Riepilogo Benchmark `--release` (Mediana di 5 Ripetizioni Alternate @ `1920×1080` + Multi-Res)

| Configurazione (`01_modern_living_room`, `2.44M` tris, salvo nota) | Risoluzione Interna -> Output | GPU `p50` (`ms`) | GPU `p99` (`ms`) | GPU FPS (`1000/p50`) | Wall FPS | Dettaglio Pass Principali (`ms`) |
|---|---|---:|---:|---:|---:|---|
| **M43 Full DragonTemporal (1080p)** | `1920×1080 -> 1920×1080` | **`10.565`** | `11.136` | **`94.65`** | `77.81` | Opaque `6.254` · Trans `2.716` · HiZ/SSR/GI/TAA `1.341` |
| **M43 Live Intel XeSS-SR Ultra Quality (`104`)** | `1280×720 -> 1920×1080` | **`8.035`** | `8.489` | **`124.46`** | `100.28` | Opaque `3.397` · Trans `1.609` · XeSS+Vel `1.544` |
| **M43 Live Intel XeSS-SR Quality (`103`)** | `1130×636 -> 1920×1080` | **`6.562`** | `6.985` | **`152.39`** | `115.93` | Opaque `2.237` · Trans `1.425` · XeSS+Vel `1.531` |
| **M43 Base TAA (No GI Bounce / No SSR)** | `1920×1080 -> 1920×1080` | **`8.459`** | `9.095` | **`118.22`** | `95.45` | Opaque `5.266` · Trans `2.202` · Resolve TAA `0.780` |
| **M43 Active Shadows PCSS (`13_active_shadows_pcss`)** | `1920×1080 -> 1920×1080` | **`3.449`** | `14.229` | **`289.92`** | `182.39` | **`shadow_atlas = 0.121`** (`shadow_pass = true` 100%) |
| **M43 RTX Hybrid Hardware RayQuery (1080p)** | `1920×1080 -> 1920×1080` | **`29.194`** | `29.599` | **`34.25`** | `29.51` | Opaque `6.300` · **`rtx_rayquery = 19.569`** *(strumentato!)* |
| **M43 Native `720p`** | `1280×720` | **`5.801`** | `6.176` | **`172.39`** | `131.77` | Resolve/SSR/TAA `0.711` |
| **M43 Native `1440p` (QHD)** | `2560×1440` | **`17.299`** | `17.525` | **`57.81`** | `47.59` | Resolve/SSR/TAA `2.351` |
| **M43 Native `4K` (UHD)** | `3840×2160` | **`38.512`** | `38.930` | **`25.97`** | `22.75` | Resolve/SSR/TAA `6.346` |

---

## 3. Indice Completo dei 18 Deliverable Obbligatori (`docs/`)

1. [MANDATO_43_REPORT.md](MANDATO_43_REPORT.md) — Report finale complessivo.
2. [MANDATO_43_M42_CLOSURE.md](MANDATO_43_M42_CLOSURE.md) — Chiusura e audit forense del checkpoint M42 `e940c38`.
3. [MANDATO_43_HDR_VALIDATION.md](MANDATO_43_HDR_VALIDATION.md) — Validazione EXR pre/post-resolve cross-backend e GBuffer 5-MRT a `24 B/px`.
4. [MANDATO_43_GLOBAL_ILLUMINATION.md](MANDATO_43_GLOBAL_ILLUMINATION.md) — GI dinamica fuori schermo 3D + occlusione porta chiusa/aperta.
5. [MANDATO_43_SHADOW_VALIDATION.md](MANDATO_43_SHADOW_VALIDATION.md) — Certificazione ombre attive (`shadow_pass = true`) e PCSS IGN.
6. [MANDATO_43_REFLECTION_VALIDATION.md](MANDATO_43_REFLECTION_VALIDATION.md) — Riflessi ibridi ray-cone, GTSO e vetri fisici (`+93%` leggibilità).
7. [MANDATO_43_SDK_INTEGRATION.md](MANDATO_43_SDK_INTEGRATION.md) — Intel XeSS-SR v3.0.2 live persistente e stato onesto DLSS/NRD/FSR.
8. [MANDATO_43_TEMPORAL_QUALITY.md](MANDATO_43_TEMPORAL_QUALITY.md) — Stabilità temporale su 600 frame (`MAD = 0.306 < 0.35`) e fix camera cut f360.
9. [MANDATO_43_MATERIAL_VALIDATION.md](MANDATO_43_MATERIAL_VALIDATION.md) — Materiali stratificati, metalli colorati radenti, crop nativi e personaggi PBR/Anime.
10. [MANDATO_43_REFERENCE_COMPARISON.md](MANDATO_43_REFERENCE_COMPARISON.md) — Path Tracer Heitz VNDF (`1.00000` su metallo ruvido) e convergenza `64..512 SPP` vs Cycles 4.3.
11. [MANDATO_43_TECHNOLOGY_RESEARCH.md](MANDATO_43_TECHNOLOGY_RESEARCH.md) — Ricerca scientifica e industriale con matrice impatto/costo.
12. [MANDATO_43_GPU_BENCHMARKS.json](MANDATO_43_GPU_BENCHMARKS.json) — Dati grezzi e mediane delle 5 ripetizioni `--release` + multi-risoluzione.
13. [MANDATO_43_PASS_TIMINGS.json](MANDATO_43_PASS_TIMINGS.json) — Tempi GPU hardware `vk::QueryType::TIMESTAMP` per pass (inclusi XeSS e RTX Hybrid).
14. [MANDATO_43_VISUAL_COMPARISONS.md](MANDATO_43_VISUAL_COMPARISONS.md) — Confronti visivi affiancati, mappe differenza `×4` e crop `480×320`.
15. [MANDATO_43_STABILITY_REPORT.md](MANDATO_43_STABILITY_REPORT.md) — Validazione Khronos VVL `Some((0, 0, 0))` e `743/743` test superati.
16. [MANDATO_43_FEATURE_MATRIX.md](MANDATO_43_FEATURE_MATRIX.md) — Matrice rigorosa dello stato di produzione M38–M43.
17. [MANDATO_43_REMAINING_LIMITATIONS.md](MANDATO_43_REMAINING_LIMITATIONS.md) — Limitazioni residue documentate con trasparenza.
18. [INTEGRATION_PENDING.md](INTEGRATION_PENDING.md) — Confini di protezione del lavoro di Marco e note di integrazione futura.
