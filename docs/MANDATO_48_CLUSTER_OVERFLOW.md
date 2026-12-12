# MANDATO 48 — Clustered Lighting Overflow (WS22, WS23 raster)

Pass: `vulkan/clustered_lighting_pass.rs` (`cs_tiled_clustered_lighting`, tile 16×16).

## Diagnosi (misurata)
Il budget fisso di **128 luci/tile** (compattazione in ordine di importanza CPU) causa perdita di luminosità crescente con il numero di luci. `read_cluster_counts` riporta
candidati, selezionati, tile in overflow e picco; scena `19_clustered_*` @720p, raster:
| Luci (uniforme) | Perdita cap 128 | Perdita cap 512 | Costo cap 128 → 512 | Reference zero-drop |
|---:|---:|---:|---|---:|
| 1.024 | 3.3% | 0.0% | 4.5 → 4.8 ms | 8.6 ms |
| 4.096 | 13.4% | 2.9% | 5.7 → 6.9 ms | 23 ms |
| 8.192 | **31.7%** | 5.7% | 5.7 → 8.7 ms | 45 ms |
Concentrate: 1.024 → 3.8% / 0.6%; 4.096 → 5.3% / 2.6%; 8.192 → 4.7% / 3.0% (le luci selezionate per importanza sono già quelle dominanti).

## Soluzione implementata
- **Budget adattivo** `clamp(luci/16, 128, 512)` (multiplo di 16; `adaptive_tile_budget`, testato): ≤2.048 luci invariato (M47), 4.096 → 256, 8.192 → 512.
  Misurato: perdita a 4.096 luci 13.4% → **6.35%** (+0.8 ms); a 8.192 luci 31.7% → **5.7%** (+2.6 ms).
- **Modalità di riferimento** `RDE_TILE_CAP=reference` (`0xFFFF`): ogni pixel valuta tutte le luci caricate (zero-drop), usata per misurare la perdita effettiva. Cap esplicito: `RDE_TILE_CAP=<16..512>`.
- Workgroup `selected` portato a 512 voci (2 KB); VVL pulito (la correzione `clustered_workgroup_layout` copre l'entry).
- Per il percorso **RTX** la strategia scalabile è ReSTIR DI con griglia di luci (`MANDATO_48_RESTIR_DI_REPORT.md`): nessun cap per tile, errore −2–5% fino a 16.384 luci.

## Limiti residui
Raster: oltre 512 luci/tile resta troncamento per importanza (non c'è campionamento stocastico compensato: ReSTIR non è disponibile senza ray tracing). Perdita misurata a 8.192 luci uniformi: 5.7%.
Stato: `LIVE_INTEGRATED` (budget adattivo + reference); `LIVE_PARTIAL` come soluzione di scalabilità raster.
