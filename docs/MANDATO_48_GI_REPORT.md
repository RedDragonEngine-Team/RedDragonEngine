# MANDATO 48 — GI Report (Checkpoint M48-B, WS05–WS15)

Modulo: `crates/engine_render/src/dragon_gi.rs`, `vulkan/rtx_production.rs` (`PROBE_RT_WGSL`, `PROD_DGI_APPLY_WGSL`).

## Stato per tecnologia
| WS | Tecnologia | Stato | Evidenza |
|---|---|---|---|
| 05 | DDGI: irradiance, momenti di distanza, 8-corner trilinear, Chebyshev 6° grado, `min_hit`, normal/view bias, isteresi, confidence | LIVE_INTEGRATED | A/B GPU consumer, test `ws05_*` |
| 06 | Probe relocation GPU (backface/clearance) | LIVE_INTEGRATED | Reloc>0 in tutte le scene, `MANDATO_48_PROBE_RELOCATION.md` |
| 07 | Classificazione a 6 stati | LIVE_INTEGRATED | SavedRays misurati (fino a ~11k raggi/frame) |
| 08 | Clipmap Near/Mid/Far toroidali | LIVE_INTEGRATED | scena 23, `MANDATO_48_CLIPMAP_REPORT.md` |
| 09 | Multi-volume OBB con priorità/blending | LIVE_INTEGRATED | Vols=3..6 |
| 10 | Scheduler adattivo con deadband ±12% | LIVE_PARTIAL | Sched=96 stabile; budget in ms non ancora validato su sequenze lunghe |
| 11 | Multi-bounce energy-conserving via Radiance Cache | LIVE_INTEGRATED | |
| 12 | Anti light-leak | LIVE_INTEGRATED | sotto |
| 13 | Invalidazione locale (dirty AABB) | LIVE_PARTIAL | scena 24; frame-to-stable non ancora misurati |
| 14 | Radiance Cache condivisa | LIVE_INTEGRATED | `MANDATO_48_RADIANCE_CACHE.md` |
| 15 | Fallback non-RTX (CPU irradiance volume) | LIVE_PARTIAL | 82–115 FPS raster fallback; qualitativamente inferiore a RTX |

Nessuna tecnologia è marcata PRODUCTION_VALIDATED: mancano soak finale, confronto con ground truth e gate WS56.

## Misura quantitativa del light leaking (WS12), scena `22_gi_light_leakage_laboratory`
Metrica: luminanza decodificata media stanza buia / stanza illuminata (RTX, 1080p, 45 frame).

| Configurazione | Leak |
|---|---|
| M47 / pre-fix (primo run M48-B, ombre secondarie assenti) | 19,6–20,5% |
| Fix GI (relocation, Chebyshev, clamp bias, hit-plane RC) ma ombre secondarie assenti | 15,5–15,7% |
| M48-B finale (ombre secondarie sempre attive) | **0,0008%** |
| "Naive" (anti-leak GI disattivato, ombre secondarie attive) | 3,30% |

Cause individuate (profiling, non ipotesi):
1. Luce diretta secondaria non occlusa con GI checkerboard (`secondary_shadows=false`): causa dominante (~15 punti percentuali).
2. Salto di 0,52 m dell'offset RC di riflessione attraverso il muro da 16 cm.
3. Clipmap Far da 14 m con bias normale 2,8 m che scavalcava il muro.
4. Normalizzazione `acc/w_sum` che amplificava pesi residui 1e-4.
5. Sky fill non occluso con sole a zero.

Onestà: il baseline "naive" a 3,30% non è il vecchio M47; il confronto M47 è nella riga 20,5%.

## Consumer A/B (DragonGI + RC ON vs OFF, luminanza media)
- Modern Living Room: 0,4384 → 0,4637 (+5,76%)
- Cornell offscreen GI: 0,2933 → 0,3204 (+9,25%)

## Validazione Vulkan
VVL `[0,0,0]` su RTX e Raster (scene 01, 22, 23, 24).

## Costo / limiti noti
- Ombre secondarie sempre attive: soggiorno RTX Hybrid ~16 → ~19,4 ms (run singolo, rumoroso). Da ottimizzare in M48-F (WS40/WS42), senza rimuovere le ombre.
- Il run è una singola ripetizione per scena: i benchmark con ≥3 ripetizioni sono in M48-F.
