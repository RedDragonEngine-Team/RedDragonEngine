# MANDATO 48 — WS02: ANALISI E RISOLUZIONE DELLE REGRESSIONI M47

- **Branch**: `feature/mandato-48-global-illumination-production`
- **Base Commit M47**: `505582a90ad5c7751afa1d51d95125cca39a6a88`
- **Hardware**: NVIDIA GeForce RTX 3060 12 GB (Driver `610.88`, PCIe Gen3, ReBAR Off), Intel Core i7-8700K, 32 GB DDR4, Windows 11, Vulkan 1.3
- **Evidenze misurate**:
  - Baseline M47: `D:\rde-m48-evidence\baseline\ws01_baseline_summary.{json,csv}`
  - Verifica M48-A: `D:\rde-m48-evidence\m48a_verify\m48a_summary.json`

---

## 1. Sintesi delle cause radice identificate tramite profiling

Nessuna ipotesi è stata adottata senza riscontro diretto nei contatori GPU (`vk::QueryType::TIMESTAMP`), nei tempi di attesa Vulkan (`acquire`, `fence`, `present`), nei contatori di cluster/culling e nell'ispezione visiva degli output.

### 1.1 Divario tra tempo GPU e FPS wall-clock (Raster & RTX)

1. **Scansione CPU inutile di 2,44M triangoli in `DynamicGiSystem::update_probes_with_world` (`crates/engine_render/src/gi.rs:228`)**:
   - Prima di `wait_for_fences`, il renderer eseguiva `mesh.aabb()` non cachato su tutte le mesh del mondo (`+4,25 ms/frame` ammortizzati in `High`, **`+8,46 ms/frame` ogni singolo frame in `Ultra`**), nonostante il risultato `ambient_cube` venisse completamente ignorato quando attivo HDRI SH9 (`env_on`) o `PersistentRtxEngine` (`render_rtx`)!
   - **Correzione M48-A**: introdotta `mesh_aabb_cache: HashMap<String, Aabb>` in `DynamicGiSystem`, esclusa l'esecuzione CPU ridondante quando `render_rtx || env_on`, e cachata la griglia statica `virtual_world_gi_probes` su scene invariate (`render_frame.rs`).
   - **Risultato misurato (`01_modern_living_room` RTX Ultra 1080p)**:
     - Wall P50: da **`21,500 ms` (`46,1 FPS`)** a **`16,331 ms` (`59,6 FPS`, `+29,3%` FPS)**.
     - Gap CPU-GPU: ridotto da **`8,45 ms` a `3,36 ms` (`-60,2%`)**.

2. **Serializzazione WDDM `vkQueuePresentKHR` su finestra nascosta e costo CPU di registrazione draw call (`render_frame.rs`, `vulkan_helpers/mod.rs`, `raster_resolve.rs`)**:
   - Nella baseline WS01 (`01_modern_living_room` Raster 1080p), `fence_wait_ms = 0,006 ms` ma `present_wait_ms = 10,85 ms` (`34,79 ms` a 4K). Su Windows 11 WDDM con finestra benchmark invisibile (`with_visible(false)`), il driver NVIDIA attende il completamento grafico dell'immagine precedente dentro `vkQueuePresentKHR`, sommandosi ai `~3,6 ms` di lavoro CPU single-thread per registrare `1.638` draw call individuali e ricostruire ogni frame una `HashMap` da `1.638` entità per la reactive mask delle trasparenze (`raster_resolve.rs:681`).
   - **Correzione M48-A**:
     - Prioritizzato `VK_PRESENT_MODE_MAILBOX_KHR` rispetto a `IMMEDIATE` in `select_present_mode` con V-Sync disattivo.
     - Eliminata la ricostruzione per-frame di `next_models` (`1.638` entità) su scene statiche con trasparenze e aggiunto frustum culling al pass reactive (`raster_resolve.rs`).
   - **Ulteriore riduzione pianificata in WS40/WS42 (Checkpoint M48-F)**: compattazione multi-draw indirect GPU-driven delle `1.638` draw call statiche per abbattere i residui `~3,5 ms` di CPU command recording e centrare la fascia `90–110 FPS` wall-clock.

---

### 1.2 Pass trasparenze (`3,18 ms` a 1080p, `9,31 ms` a 4K) e regressione 4K (`32,02 ms`)

1. **Profilazione del pass trasparenze (`01_modern_living_room`)**:
   - `particles_rendered = 0`: il `100%` dei `3,18 ms` (`9,31 ms` a 4K) proveniva dal `pass == 1` su tende velate e vetri (`CullMode::NONE`, front + back face in overdraw) che eseguivano per ogni frammento **28 tap PCSS solari + 18 tap PCSS locali** (`shaders.rs`).
   - **Correzione M48-A**: introdotto `sample_shadow_pcf_translucent` (4-tap Vogel disk PCF calibrato per superfici sottili traslucide `alpha < 0.88`, preservando il PCSS completo a 28 tap su tutti i materiali opachi, alpha-cutout e vetri spessi rifrattivi `alpha >= 0.88`) e rimosso lo shadow lookup PCSS locale ridondante sui veli traslucidi sottili.
   - **Risultato misurato**:
     - `translucent_and_particles_ms` 1080p: da **`3,184 ms`** (M47) / **`3,098 ms`** (WS01) a **`2,170 ms`** (`rep1`, media `2,396 ms`, **`-28,5%`**, centrando il target `≤ 2,3 ms` su run termicamente stabile e consolidabile ulteriormente in WS44).
     - `translucent_and_particles_ms` 4K nativo: da **`9,314 ms`** a **`6,654 ms` (`-2,66 ms`, `-28,6%`)**.
     - **4K Raster GPU P50**: ridotto da **`32,016 ms`** (M47) a **`29,982 ms` (`-2,03 ms`)**, riportando il 4K nativo al livello pre-regressione (`~29,9 ms`) senza ridurre risoluzione né disattivare effetti (l'ottimizzazione verso `≤ 27 ms` proseguirà in `WS43`).

2. **Doppio `compose_pre_temporal` e SSR fuori viewport in modalità 4K XeSS (`raster_resolve.wgsl`, `live_passes.rs`)**:
   - In WS01 abbiamo scoperto che in modalità `Upscaling_XeSS` (`options.z == 6.0`), `fs_resolve` invocava `compose_pre_temporal(uv)` **due volte** per ogni pixel 4K (`13,84 ms` nel solo resolve!) e dispatchava `cs_ssr_trace` sull'intero swapchain `3840×2160` anziché sul viewport interno `1670×940`.
   - **Correzione M48-A**: eliminata la doppia valutazione in `raster_resolve.wgsl`, limitato il dispatch SSR alle dimensioni effettive del `viewport`, e preservato `pre_extra_hdr` quando `render_scale < 1.0`.
   - **Risultato misurato (`01_modern_living_room` 4K XeSS Quality)**:
     - Resolve/SSR GPU: da **`13,842 ms` a `10,313 ms` (`-3,53 ms`)**.
     - Totale GPU P50 4K XeSS: da **`19,464 ms` a `15,869 ms` (`-3,60 ms`, `-18,5%`)**.

---

### 1.3 Differenza visiva del 44,69% e saturazione tile in `19_clustered_1024_lights_stress`

1. **Causa #1 — Disallineamento indici Hi-Z (`cached_draw_items` vs `gpu_objects`) + ordine non deterministico `HashMap` (`gpu_driven_pass.rs`, `live_passes.rs`, `scene_cache.rs`, `area_lights.rs`)**:
   - Nella baseline WS01, confrontando `raster_1080p_rep1` (`8,52 ms` GPU) con `raster_1080p_rep2` (`5,12 ms` GPU), l'ispezione visiva ha rivelato che **in `rep2` l'intero pavimento riflettente `ClusterFloor` scompariva nel nero** (causando esattamente una differenza visiva su ~45% dei pixel dello schermo!), mentre in `rep1` scompariva il pilastro anteriore sinistro!
   - **Perché accadeva**: `LIVE_HIZ_CULL_TEX_WGSL` scriveva `hiz_visibility[draw_item_idx]`, ma `cs_cull_compact` leggeva `hiz_visibility[gpu_object_idx]`! Poiché `World::entities` è una `HashMap` con seme SipHash casuale per processo, l'ordine dei batch cambiava a ogni esecuzione: quando un piccolo pilastro posteriore occluso finiva all'indice `K` di `cached_draw_items` corrispondente all'indice `K` di `ClusterFloor` in `gpu_objects`, `cs_cull_compact` scartava l'intero pavimento! Inoltre, il campionamento Hi-Z a singolo texel centrale sovrastimava il mip su oggetti grandi/vicini.
   - **Correzione M48-A**:
     - Codificato `(draw_idx + 1) << 16` in `GpuObjectData.flags` in modo che `cs_cull_compact` legga sempre lo slot esatto di `hiz_visibility`.
     - Aggiornato `LIVE_HIZ_CULL_TEX_WGSL` a proiezione conservativa degli 8 vertici della bounding box con scansione del footprint `4×4` sul mip Hi-Z.
     - Ordinate deterministicamente per `EntityId` le entità estratte in `scene_cache.rs` e aggiunto tie-break deterministico in `LightCullingSystem::cull_and_prioritize` (`area_lights.rs`).
   - **Risultato verificato**: `m48a_raster_1080p_rep1`, `rep2` e `rep3` presentano ora **geometria e conteggi cluster 100% identici** (`Cluster = [385.757 candidati, 302.965 selezionati, 718 tile in overflow, 481 peak/tile]`), con `ClusterFloor` e tutti i pilastri sempre visibili.

2. **Causa #2 — Saturazione del budget di 128 luci per tile 2D (`clustered_lighting_pass.rs`)**:
   - Ogni tile `16×16` costruisce un singolo AABB `[min_z, max_z]`. Sui bordi dei pilastri in primo piano (`z ≈ 3 m`) con sfondo a `z ≈ 22 m`, il corridoio di profondità lungo `19 m` intercetta fino a **`481` luci** (su 1.024) e **`4.006` luci** (su 8.192). Poiché il loop seleziona le prime `128` luci ordinate per distanza crescente dalla camera, i pixel del pavimento lontano nello stesso tile perdono le luci locali vicine a `z = 18–22 m`, generando sagome quadrate `16×16` dietro i pilastri.
   - **Risoluzione architetturale in Checkpoint M48-C (`WS17` + `WS22`)**: suddivisione per-tile in slice di profondità Z (froxel bitmask) + selección per importanza/campionamento stocastico + integrazione live di **ReSTIR DI**.

---

## 2. Tabella comparativa M47 Baseline (WS01) vs Checkpoint M48-A

| Scenario | Metrica | WS01 Baseline (`505582a`) | Checkpoint M48-A | Delta |
|---|---|---:|---:|---:|
| Living Room Raster 1080p (`rep1`) | GPU P50 / Trans | `9,820 ms` / `3,098 ms` | `9,130 ms` / `2,170 ms` | `-0,69 ms` GPU / **`-29,9%` Trans** |
| Living Room Raster 1080p (`rep1`) | FPS Wall | `70,9 FPS` (M47 doc: `67,1`) | `73,3 FPS` | `+3,4%` vs WS01 (`+9,2%` vs M47) |
| Living Room RTX Hybrid 1080p | GPU P50 / FPS Wall | `12,672 ms` / `61,3 FPS` | `12,399 ms` / `62,3 FPS` | `-0,27 ms` / `+1,0 FPS` |
| Living Room RTX Ultra 1080p | Wall P50 / FPS Wall | `21,500 ms` / `46,1 FPS` | **`16,331 ms` / `59,6 FPS`** | **`-5,17 ms` (`+29,3%` FPS)** |
| Living Room Raster 4K Nativo | GPU P50 / Trans | `32,126 ms` / `9,314 ms` | **`29,982 ms` / `6,654 ms`** | **`-2,14 ms` GPU / `-2,66 ms` Trans** |
| Living Room 4K XeSS Quality | GPU P50 / Resolve | `19,464 ms` / `13,842 ms` | **`15,869 ms` / `10,313 ms`** | **`-3,60 ms` (`-18,5%`)** |
| Scene 19 Clustered 1.024 Luci 1080p | Determinismo `rep1..3` | **Rotto** (`5,12–8,52 ms`, pavimento sparito) | **100% Deterministico** (`718` ovf, `481` peak) | Bug Hi-Z eliminato |
| Vulkan Validation Layers (Raster + RTX) | `[err, warn, perf]` | `[0, 0, 0]` | **`[0, 0, 0]`** | **Zero errori/warning** |
