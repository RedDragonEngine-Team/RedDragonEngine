# MANDATO 48 — Emissive Mesh Lighting (WS21)

Implementazione: `restir_di::emissive_proxy` + blocco "emissive mesh lighting" in `rtx_production.rs`; filtro anti doppio conteggio in WGSL
(`emissive_nee_filter`, `probe_emissive_filter`, flag `dims_flags.w & 1024`).

## Cosa fa (RTX)
- Ogni entità attiva con materiale emissivo (luminanza lineare ≥ 0.5) e mesh nota diventa un **proxy di luce area** calcolato dall'AABB mondiale reale della mesh:
  - **piatto** (estensione minima ≤ 25% della intermedia: insegne, schermi, pannelli, finestre) → luce **Rect bifacciale** con `I = L·A_faccia`: riproduce l'irradianza esatta in campo lontano (test: errore <5% a 3 e 6 m contro integrale numerico dell'area);
  - **volumetrico** (lampade, neon, lampadine) → luce **sfera isotropa** con `I = L·A/4`, perché `A/4` è l'area proiettata media di un corpo convesso (Cauchy; test Monte Carlo <2%).
  Pesatura per area e potenza: l'intensità cresce linearmente con L e con A (test), e l'importanza entra nel campionamento della coda (alias/griglia).
- I 16 proxy più forti occupano slot **esatti** (quindi illuminano anche i punti di hit delle sonde GI → bounce emissivo corretto); gli altri entrano nella coda ReSTIR (fino a 4.096 proxy).
- Proxy **solo diffuso** (flag luce 8): i riflessi speculari degli emettitori restano affidati ai raggi di riflessione, evitando il doppio picco speculare.

## Doppio conteggio
Con i proxy attivi la prima emissione vista dai raggi di campionamento diffuso (GI per-pixel e raggi delle sonde) viene rimossa; la vista diretta dell'emettitore, le riflessioni e la rifrazione la conservano.
Misura (scena `25_emissive_calibration`, solo geometria emissiva, luminanza media HDR lineare):
| Configurazione | Luminanza media | vs GI-only (M47) |
|---|---:|---:|
| GI-only (M47, proxy off) | 0.08532 | 1.000× |
| Proxy **senza** filtro (doppio conteggio) | 0.09672 | 1.134× |
| Proxy + filtro (M48) | 0.08833 | **1.035×** |
Il filtro rimuove ~10 punti percentuali di energia contata due volte; il +3.5% residuo è la differenza tra illuminazione diretta con ombre (proxy) e irradianza di sonda non ombreggiata (M47).
**Convalida fisica completa contro il Path Tracer**: prevista in M48-D (scena Emissive Mesh del suite WS27).

## Limiti
Solo RTX (il raster non campiona emissivi). Proxy basati su AABB (emettitori ruotati approssimati dal loro AABB); campionamento a livello di singolo triangolo non implementato (alias table per **entità/proxy**, non per triangolo); vetro non tinge le ombre. Materiali emissivi animati: seguono i valori correnti ogni frame (la firma delle luci invalida la history).
Stato: `LIVE_INTEGRATED` (RTX), non `PRODUCTION_VALIDATED`.
