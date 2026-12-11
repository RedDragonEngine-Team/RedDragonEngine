# MANDATO 35 — RTX Production Architecture Report (`WS20`–`WS26`)

## 1. Stato di Classificazione
- **`PersistentRtxEngine` (`WS20`–`WS26`)**: **`GPU_VERIFIED` / `VISUALLY_VERIFIED` / `EDITOR_READY`**
- **Implementazione**: [`crates/engine_render/src/vulkan/rtx_production.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan/rtx_production.rs), integrata nel renderer principale [`crates/engine_render/src/vulkan_renderer.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/vulkan_renderer.rs) e nell'editor [`crates/engine_editor/src/dragon_graphics_studio.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_editor/src/dragon_graphics_studio.rs).

---

## 2. Audit di `PersistentRtxEngine` pre-Mandato 35 (`WS20`)

L'audit approfondito del codice M34 (`commit 30b19c2`) ha individuato cinque colli di bottiglia architetturali reali (non riducibili al semplice aggiornamento dei descriptor):

1. **Geometry Flattening in World-Space (Duplicazione $O(N_{\text{inst}} \cdot T_{\text{mesh}})$)**:
   - Ogni istanza ECS veniva trasformata su CPU moltiplicando tutti i vertici per la matrice `model` e concatenata in un singolo mega-buffer globale + singola mega-BLAS non compattata.
   - Su `Cozy Stone Village House.glb` (`405.611` triangoli unici istanziati su `491` entità = `14.298.476` triangoli istanziati, rapporto di duplicazione `35,25×`), questo generava **`1.613,5 MiB`** di sola memoria BLAS/TLAS e **`~3,94 GiB`** di buffer triangoli duplicati (`7,60–8,03 GiB` di VRAM totale).
2. **Assenza di Compaction Hardware BLAS**:
   - Le BLAS venivano costruite senza `ALLOW_COMPACTION` e senza `CopyAccelerationStructureModeKHR::COMPACT`, sprecando ~50–54% della memoria BVH interna del driver NVIDIA.
3. **Saturazione del Descriptor Array delle Texture (`128` slot)**:
   - `RT_TEXTURE_DESCRIPTOR_COUNT = 128` causava overflow su scene dense come `Cozy Stone Village House.glb` (`161` mappe PBR assegnate → `33` texture scartate silenziosamente con fallback piatto).
4. **Assenza di Aggiornamenti Incrementali Granulari**:
   - Mancava una separazione tra steady-state (`Tier 0`), modifiche materiali/luci (`Tier 2`), movimento di istanze su TLAS (`Tier 3`) e costruzione nuove mesh condivise (`Tier 4`). Inoltre, modifiche dirette a `world.entities.get_mut(&id)` senza bump manuale di `scene_revision` rischiavano di lasciare la cache obsoleta.
5. **Divergenze fisiche e ottiche nello shader `VK_KHR_ray_query`**:
   - La key light direzionale veniva convertita in una `Rect light` cablata sul nome `"Key"`, alterando il falloff rispetto a Raster e Path Tracer; le normal map non venivano trasformate da object-space a world-space tramite `object_to_world`; il vetro dielettrico veniva renderizzato come superficie opaca riflettente priva di raggio rifratto di uscita e assorbimento Beer-Lambert; il resolve HDR usava un operatore `agx_complete` fisso ignorando l'impostazione dinamica `ToneMapperKind`.

---

## 3. Nuova Architettura RTX Production (`WS21`–`WS24`)

```mermaid
flowchart LR
    ECS["ECS World + AssetRegistry + MaterialLibrary"] --> SIG["Decoupled SplitMix64 Signatures (~12 us)"]
    SIG -->|Tier 0: Steady State| RQ["Compute RayQuery Pass"]
    SIG -->|Tier 2: Material / Light Edit| MAT["Upload ProdMatGpu / RtxLightGpu (0.0001 ms AS)"]
    SIG -->|Tier 3: Transform / Instance Mutation| TLAS["Rebuild Hardware Multi-Instance TLAS (0.14-1.69 ms)"]
    SIG -->|Tier 4: New Unique Mesh| BLAS["Build Shared BLAS + Query Compacted Size + Copy COMPACT"]
    BLAS --> ARENA["Shared MeshTriGpu Arena (128 B/tri unique)"]
    ARENA --> TLAS
    MAT --> RQ
    TLAS --> RQ
    RQ --> DEN["Temporal / A-Trous SVGF Denoiser"]
    DEN --> RES["Unified ToneMapper HDR Resolve (ACES / AgX / Filmic / Reinhard / Neutral)"]
```

### 3.1 Cache BLAS Condivise e Compattate (`WS21`, `WS23`)
- **Identità canonica (`MeshBlasKey`)**: ogni mesh unica è indicizzata tramite `(mesh_data_ptr, vertex_count, index_count)` con `Arc<MeshData>` mantenuto vivo (`_pinned_mesh`) per l'intero ciclo di vita dell'entry in cache, impedendo falsi positivi da riciclo di puntatori ABA.
- **Pipeline di costruzione e compaction a due fasi**:
  1. Upload di `vbuf`/`ibuf` temporanei e build con `BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE | ALLOW_COMPACTION` usando `ScratchBufferPool` riutilizzabile (`256 B` alignment).
  2. Query hardware `QueryType::ACCELERATION_STRUCTURE_COMPACTED_SIZE_KHR`, barriera `ACCELERATION_STRUCTURE_WRITE -> ACCELERATION_STRUCTURE_READ`, copia `CopyAccelerationStructureModeKHR::COMPACT` nella BLAS definitiva e distruzione immediata della BLAS non compattata e dei buffer temporanei `vbuf`/`ibuf`.
- **Arena `MeshTriGpu` condivisa (`128 B/tri`)**: memorizza posizioni, normali, UV e tangenti MikkTSpace **una sola volta per mesh unica**, referenziata tramite `tri_offset` nel buffer `RtxInstanceGpu`.

### 3.2 TLAS Hardware Multi-Istanza (`WS22`)
- Ogni entità visibile genera un `VkAccelerationStructureInstanceKHR` (64 byte) con matrice affine `3×4` row-major, `instance_custom_index` indicizzato su `RtxInstanceGpu`, `mask = 0xFF`, `FORCE_OPAQUE` per istanze opache (massima velocità hardware RT Core) vs `FORCE_NO_OPAQUE` per materiali `AlphaMask`, `Translucent` o `transmission > 0.01`, e `TRIANGLE_FACING_CULL_DISABLE` per superfici `double_sided` o con determinante negativo (scala negativa dispari).
- In `PROD_RT_WGSL`, `rayQueryGetIntersectionObjectToWorldKHR` trasforma con precisione vertici, normali geometriche, tangenti e derivate parziali UV (`dp1`, `dp2`) per il calcolo analitico del mip level anisotropo e del normal mapping in world-space.

### 3.3 Sincronizzazione Incrementale a 4 Tier (`WS24`)
- Tre firme `splitmix64` FNV-1a indipendenti dall'ordine dell'`HashMap` ECS vengono calcolate direttamente sui componenti vivi:
  - **`Tier0_SteadyState`**: nessun cambiamento geometrico o materiale (solo movimento camera/frame jitter) → `0,000096 ms` GPU AS cost.
  - **`Tier2_MaterialOnly`**: modifica di parametri PBR o luci puntuali → aggiornamento del solo SSBO materiali/luci senza toccare né BLAS né TLAS (`0,000096 ms` GPU AS cost).
  - **`Tier3_TlasOnlyUpdate`**: traslazione/rotazione/scala di un'entità (anche tramite mutazione diretta `world.entities.get_mut(&id)`), inserimento o rimozione di istanze di mesh già note → rebuild della sola TLAS (`0,232 ms` su 10.000 istanze; `1,687 ms` al primo popolamento di 10.000 istanze).
  - **`Tier4_SharedBlasBuild`**: comparsa di una nuova mesh unica → costruzione e compaction della sola nuova BLAS + append nell'arena `MeshTriGpu` + rebuild TLAS.

### 3.4 Capacità Texture `1024` Slot e Parità Ottica (`WS07`, `WS12`, `WS16`, `WS17`)
- `RT_TEXTURE_DESCRIPTOR_COUNT` innalzato da `128` a **`1024`** (`RT_HDRI_TEXTURE_SLOT = 1023`), azzerando l'overflow su tutte le scene testate (`161/161` texture risolte nel villaggio).
- Supporto completo a 64 luci canoniche `RtxLightGpu` (direzionali, point, spot, area) con attenuazione fotometrica identica al Raster e al Path Tracer.
- Vetro dielettrico a doppia interfaccia con legge di Snell ingresso/uscita, riflessione interna totale (TIR), assorbimento volumetrico Beer-Lambert $\exp(-\sigma_a \cdot d)$, trasmissione sottile single-sided, blending `Translucent` e ombre trasparenti colorate single-query.

---

## 4. Verifica Empirica su RTX 3060 12 GB (`docs/benchmarks/mandato35/RTX/rtx_stress_report.json`)

| Scena / Workload | Istanze TLAS | BLAS Uniche | Triangoli Unici → Istanziati | BLAS+TLAS VRAM | Compaction Ratio | GPU Frame Time (1080p) | VRAM Totale (`DEVICE_LOCAL`) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `sword_08` × 1 | 1 | 1 | 3.044 → 3.044 (`1×`) | 88,0 KiB | 50,0% (`-50,0%`) | 23,58 ms | 760,3 MiB |
| `sword_08` × 10 | 10 | 1 | 3.044 → 30.440 (`10×`) | 89,6 KiB | 50,0% (`-50,0%`) | 22,32 ms | 760,3 MiB |
| `sword_08` × 100 | 100 | 1 | 3.044 → 304.400 (`100×`) | 117,8 KiB | 50,0% (`-50,0%`) | 13,30 ms | 760,3 MiB |
| `sword_08` × 1.000 | 1.000 | 1 | 3.044 → 3.044.000 (`1.000×`) | 382,4 KiB | 50,0% (`-50,0%`) | 39,44 ms | 760,3 MiB |
| `sword_08` × 10.000 | 10.000 | 1 | 3.044 → 30.440.000 (`10.000×`) | 3,03 MiB | 50,0% (`-50,0%`) | 34,39 ms | 760,3 MiB |
| `Cozy Stone Village House.glb` (M34) | 1 (flattened) | 1 (flattened) | 14.298.476 baked | 1.613,5 MiB | N/A (100%) | 20,04 ms (49,9 FPS) | 7.782,0 MiB (8.224 picco) |
| **`Cozy Stone Village House.glb` (M35)** | **491** | **60** | **405.611 → 14.298.476 (`35,25×`)** | **10,36 MiB (`-99,36%`)** | **46,5% (`-53,5%`)** | **16,63 ms (`60,15 FPS`, `+20,5%`)** | **3.222,5 MiB (`-58,59%`)** |
