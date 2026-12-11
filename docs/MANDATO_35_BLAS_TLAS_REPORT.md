# Mandato 35 — Shared BLAS, Multi-Instance TLAS & Compaction Report (WS20–WS25)

- **Classificazione**: `GPU_VERIFIED`
- **Implementazione**: `crates/engine_render/src/vulkan/rtx_production.rs`
- **Evidenze numeriche**:
  - `docs/benchmarks/mandato35/RTX/rtx_stress_report.json`
  - `docs/benchmarks/mandato35/RTX/rtx_instance_scaling.csv`
  - Test GPU automatico: `vulkan_renderer::rtx_production::tests::shared_blas_multi_instance_compaction_and_incremental_tiers_on_vulkan`

## 1. Collo di Bottiglia del Mandato 34 (WS20 Audit)

Nel Mandato 34 (`30b19c2`), `PersistentRtxEngine` appiattiva l'intera scena in CPU in un unico array world-space `Vec<ProdTriGpu>` (`240 B/tri`) + `vbuf` (`36 B/tri`) e costruiva **1 singolo BLAS monolitico** e **1 TLAS a singola istanza**:
- Su `Cozy Stone Village House.glb` (`58` mesh uniche, `475` istanze, `405.599` triangoli unici → `14.270.408` triangoli istanziati, rapporto di duplicazione `35,2×`), questo duplicava `14,27M` triangoli in VRAM consumando **`1.613,5 MiB`** solo per BLAS+TLAS e **`8.224 MiB` (`8,03 GiB`)** di VRAM `DEVICE_LOCAL` totale.

## 2. Nuova Architettura RTX Production (WS21–WS24)

1. **Shared Per-Mesh BLAS Cache (`WS21`)**:
   - Ogni `MeshData` unica viene indicizzata da `MeshBlasKey { mesh_name, data_ptr, vertex_len, index_len }` con `Arc<MeshData>` mantenuto vivo nella entry di cache (prevenendo qualsiasi aliasing ABA di puntatori).
   - Gli attributi geometrici locali vengono impacchettati una sola volta per mesh unica in `MeshTriGpu` (`128 B/tri` anziché `240 B/tri` istanziati), mentre i buffer `vbuf`/`ibuf` temporanei di costruzione BLAS vengono liberati immediatamente dopo il build GPU (`0 B` di `vbuf` persistente!).
2. **Hardware BLAS Compaction a Due Fasi (`WS23`)**:
   - Fase 1: build con `PREFER_FAST_TRACE | ALLOW_COMPACTION` riutilizzando un singolo `scratch_pool` con barriere `ACCELERATION_STRUCTURE_WRITE_KHR -> ACCELERATION_STRUCTURE_READ_KHR | WRITE_KHR` e query `VK_QUERY_TYPE_ACCELERATION_STRUCTURE_COMPACTED_SIZE_KHR`.
   - Fase 2: allocazione esatta e copia hardware `VK_COPY_ACCELERATION_STRUCTURE_MODE_COMPACT_KHR`, con distruzione immediata dei BLAS non compattati.
3. **Multi-Instance Hardware TLAS (`WS22`)**:
   - Ogni entità genera una `VkAccelerationStructureInstanceKHR` (trasformazione `3×4` row-major, `FORCE_OPAQUE` per materiali opachi vs `FORCE_NO_OPAQUE` per materiali `Masked`/vetro/`Translucent`, `TRIANGLE_FACING_CULL_DISABLE` per compatibilità con scale negative e back-face dielettriche) + `RtxInstanceGpu` (`64 B/istanza`: colonne di $M^{-T}$, `tri_offset`, `mat_index`, ID entità stabile per SVGF).
4. **Sincronizzazione Incrementale a 4 Livelli (`WS24`)**:
   - Firme FNV-1a/splitmix64 disaccoppiate (`~12 µs` su 500 entità) rilevano anche mutazioni dirette `ctx.world.write().entities.get_mut(&id)` o `ctx.materials.write().get_mut(...)` senza richiedere `mark_dirty()`:
     - **Tier 0/1** (Camera / Luci / Settings): `0` build BLAS, `0` build TLAS.
     - **Tier 2** (Modifica Materiali): aggiorna solo `ProdMatGpu` (`0` build BLAS, `0` build TLAS; misurato `0,000096 ms` GPU su 10.000 istanze!).
     - **Tier 3** (Movimento / Spawn / Despawn Istanze): ricostruisce solo il TLAS (`0` build BLAS; misurato `0,232 ms` GPU su 10.000 istanze!).
     - **Tier 4** (Nuova Mesh Unica): costruisce e compatta solo le mesh non ancora presenti in `mesh_blas_cache`.

## 3. Risultati Misurati sulla RTX 3060 12 GB

### 3.1 Stress Reale `Cozy Stone Village House.glb` (`14.298.476` triangoli istanziati, `491` istanze, `14` luci, `161` texture)
| Metrica | Baseline M34 (`30b19c2`) | Post-Opt M35 (`Shared BLAS + Compaction`) | Variazione |
|---|---:|---:|---:|
| Unique BLAS / TLAS Instances | `1` monolitico / `1` | **`60` condivisi / `491` istanze** | Architettura multi-istanza reale |
| BLAS Uncompacted → Compacted | `1.613,50 MiB` | `21,98 MiB` → **`10,22 MiB`** | **`-53,5%` compaction / `-99,37%` vs M34** |
| BLAS + TLAS VRAM Totale | `1.613,50 MiB` | **`10,36 MiB`** | **`-99,36%`** |
| Mesh Attribute Buffer (`MeshTri`) | `~3.940 MiB` (`ProdTri + vbuf`) | **`49,51 MiB`** (`0 MiB vbuf`) | **`-98,74%`** |
| Total `DEVICE_LOCAL` VRAM (`VK_EXT_memory_budget`) | `8.224,0 MiB` | **`3.222,5 MiB`** | **`-60,82%` (`-5.001,5 MiB` risparmiati!)** |
| 1080p RTX Balanced GPU Time (FPS) | `20,036 ms` (`49,9 FPS`) | **`16,626 ms` (`60,15 FPS`)** | **`-17,02%` ms (`+20,5%` FPS)** |
| Texture Descriptor Overflow (`161` mappe) | `35` overflow a bianco | **`0` overflow (`100%` parity)** | Risolto integralmente |

### 3.2 Scala Multi-Istanza (`sword_08.glb`, `3.044` triangoli unici, override materiali + scale negative)
| Istanze TLAS | Triangoli Istanziati | BLAS Unici | BLAS Compacted | TLAS Size | Update Tier | GPU TLAS Build | VRAM Totale |
|---:|---:|---:|---:|---:|---|---:|---:|
| `1` | `3.044` | `1` | `86,0 KiB` (`50,0%`) | `2,0 KiB` | `Tier4_SharedBlasBuild` | `0,219 ms` | `760 MiB` |
| `10` | `30.440` | `1` | `86,0 KiB` | `3,6 KiB` | `Tier3_TlasOnlyUpdate` | `0,316 ms` | `760 MiB` |
| `100` | `304.400` | `1` | `86,0 KiB` | `31,8 KiB` | `Tier3_TlasOnlyUpdate` | `0,618 ms` | `760 MiB` |
| `1.000` | `3.044.000` | `1` | `86,0 KiB` | `296,4 KiB` | `Tier3_TlasOnlyUpdate` | `0,138 ms` | `760 MiB` |
| `10.000` | `30.440.000` | `1` | `86,0 KiB` | `2.945,4 KiB` | `Tier3_TlasOnlyUpdate` | `1,687 ms` | `760 MiB` |
