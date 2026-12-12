# MANDATO 48 — ReSTIR DI Report (Checkpoint M48-C, WS16–WS20, WS23)

Moduli: `crates/engine_render/src/restir_di.rs` (config, alias table, light grid, telemetria, test), `vulkan/restir_di.wgsl`
(3 entry compute: `cs_restir_temporal`, `cs_restir_spatial`, `cs_restir_reference`), integrazione in
`vulkan/rtx_production.rs` (`PersistentRtxEngine`). API runtime: `VulkanRenderer::{set_restir_di_config, restir_di_config, restir_di_telemetry}`;
env di sviluppo: `RDE_RESTIR_DI=off|restir|reference`, `RDE_RESTIR_CANDIDATES`, `RDE_RESTIR_SPATIAL_TAPS`, `RDE_RESTIR_NO_GRID|NO_TEMPORAL|NO_VISIBILITY|UNIFORM`.

## WS16 — Audit del ReSTIR-Lite M47 (`clustered_lighting.rs`)
- `LightReservoir` (update, combine, `unbiased_weight`, `clamp_history_m`, `validate_visibility`) è **corretto**: i test M48
  verificano che lo stimatore RIS riproduca in aspettativa la somma esatta (`ris_estimator_matches_brute_force_sum_in_expectation`, errore <3%),
  il cap di M temporale e lo zeroing per visibilità.
- `CLUSTERED_RESTIR_WGSL` era un giocattolo a 2 luci alimentato da CPU, mai dispatchato → `GPU_IMPLEMENTED_NOT_CONNECTED` confermato.
  Non è stata creata una seconda matematica dei reservoir: la GPU riusa le stesse regole (RIS + W = Σw/(M·p̂), cap M, zeroing).

## Architettura realmente eseguita nel frame RTX (WS17)
Le prime **64 luci** restano esatte in `cs_prod_rt` (qualità M47 invariata). Ogni luce oltre le 64 — che il percorso RTX M47 **scartava in silenzio** —
è la "coda" ReSTIR (fino a 16.384). Pipeline per pixel (due dispatch dopo l'SVGF):
1. Candidati: M=8 dalla **cella della griglia di luci** del pixel (lista completa delle luci che la raggiungono, CSR, ≤262k celle/2M indici),
   fallback alias-table per potenza. 2. Target `p̂` = luminanza della BRDF completa non ombreggiata (diffuso·albedo + GGX).
3. RIS (peso `p̂/pdf_src`). 4. Visibilità del campione scelto (ray query, vetro/translucenti non bloccano).
5. Riuso temporale: riproiezione con `prev_view_proj`, scarto per entità/range/normale (stessa policy della history SVGF), cap M=20, `p̂` rivalutato con la luce corrente
   (luci spostate/spente non lasciano ghosting).  6. Riuso spaziale: 3 vicini entro 10 px, scarto per profondità (5%) e normale (cos>0.9), `p̂` rivalutato nel pixel.
7. Visibilità finale + shading (diffuso + speculare GGX) sommato al buffer **denoisato**; reservoir finale in history ping-pong.
8. Modalità **Reference** (brute force con shadow ray su tutte le luci della coda) per la misura dell'errore.
Confronto immediato Tradizionale / ReSTIR / Reference via `RestirDiMode` (runtime) — il "percorso ibrido" è la modalità `Restir` stessa (64 esatte + coda ReSTIR).

## Bias e correzioni trovate con misure (non per supposizione)
| Passo | Bias HDR lineare @1024 luci | Causa |
|---|---|---|
| Prima implementazione | −25% | l'SVGF (clamp `mean±2.2σ` + clipping della history) tagliava i campioni rari e pesanti |
| Target con BRDF completa | −25% (nessun cambio) | non era la causa principale |
| Pre-denoiser (misura diretta) | **−1.2%** | stimatore ReSTIR quasi non distorto; il resto era il denoiser |
| **Segnali separati (WS29)**: ReSTIR sommato dopo l'SVGF, mai nella sua history | **+0.4%** | |
| + griglia di luci come sorgente candidati | **−1.9%**, relRMSE 3.33→1.48 | più candidati utili (q 1.7% → ~50%) |
Bias residuo documentato: riuso spaziale in forma "biased" (nessun MIS sui pdf dei vicini), mitigato da rigetto geometrico; vetro non tinge l'ombra delle luci di coda.

## WS23 — Stress test (RTX 3060, 1280×720, scena `19_clustered_*`, GI High, 1 ripetizione per punto)
Perdita = luminanza persa rispetto a **Reference** (HDR lineare, post-denoise); "Off" = coda scartata (M47).
| Luci reg. | Coda | Off: bias HDR | **ReSTIR: bias HDR** | RMSE LDR Off → ReSTIR | GPU p50 Off → ReSTIR | Pass ReSTIR | GPU Reference |
|---:|---:|---:|---:|---|---|---:|---:|
| 32 | 0 | −0.4% | −0.4% | — | 4.78 → 4.80 ms | 0 | — |
| 256 | 192 | −70.4% | **−2.9%** | 0.181 → 0.054 | 6.96 → 7.55 | 0.72 ms | 11.5 ms |
| 1.024 | 960 | −94.8% | **−1.9%** | 0.281 → 0.058 | 6.61 → 7.49 | 0.74 ms | 29 ms |
| 2.048 | 1.984 | −98.1% | **−3.3%** | 0.330 → 0.074 | 6.82 → 7.54 | 0.77 ms | 53 ms |
| 4.096 | 4.032 | −98.6% | **−2.9%** | 0.357 → 0.078 | 6.65 → 7.36 | 0.82 ms | 103 ms |
| 8.192 | 8.128 | −99.3% | **−3.4%** | 0.414 → 0.085 | 6.92 → 7.97 | 1.52 ms | 202 ms |
| 16.384 | 16.320 | −99.6% | **−2.8%** | 0.454 → 0.086 | 64.5 → 69.2 | 5–13 ms | 410 ms |
Distribuzione **concentrata** (luci in 5.4×4.2 m): 1.024 → Off −94.4% / ReSTIR −2.9%; 4.096 → −98.3% / −4.6%; 16.384 → −99.7% / −3.4%.

Distinzione richiesta (WS23): registrate (`tail+64`), caricate (`tail_lights_uploaded`), campionate per pixel (8 candidati; 1.0 raggio/px mediamente),
contributi effettivi (`pixels_shaded`), scartati in modalità tradizionale (`tail_lights_dropped_traditional` = intera coda).
**Supporto dichiarato**: sostenibile fino a **8.192** luci (+1.5 ms a 720p). A 16.384 il pass funziona ma costa 5–13 ms e il *frame di base* è
già a 64 ms (anche con ReSTIR spento): non lo dichiaro supportato — vedi limiti.

## Verifica Vulkan (WS53 parziale)
VVL `[0,0,0]` su: ReSTIR 1.024, Reference 256, concentrato 4.096, calibrazione emissiva, notte urbana (1.036 luci di coda, ReSTIR attivo).

## Debug view live (WS47)
`RestirReservoirWeight (34)`, `RestirReservoirAge (35)`, `RestirSelectedLight (36)`, `ClusterOccupancy (37, occupazione reale della griglia)`:
verificate con screenshot (`m48c_verify/dbg_*`). `ReservoirAge` e `SelectedLight` usano dati reali del reservoir.

## Limiti / lavoro residuo
- Rumore residuo visibile (campioni radi): serve un denoiser dedicato al segnale ReSTIR → M48-E.
- Costo CPU del frame ≥ 8.192 luci (traversata ECS luci) e outlier GPU di base a 16.384 (64 ms senza ReSTIR): WS42.
- Le luci di coda non partecipano alla GI a sonde (solo le 64 esatte e i proxy emissivi forti).
- Stato: `LIVE_INTEGRATED` (RTX); `LIVE_PARTIAL` per qualità (rumore). Non `PRODUCTION_VALIDATED` (gate 5, 6, 10, 11, 12 incompleti).
