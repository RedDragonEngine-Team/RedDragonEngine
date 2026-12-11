# MANDATO 35 — Image Quality Validation Suite 2.0 Report (`WS30`)

## 1. Stato di Classificazione
- **Image Quality Validation Suite 2.0 (`evaluate_rgba8_quality_20` + Radiometric HDR + Alignment Gate) (`WS30`)**: **`PRODUCTION_VERIFIED` / `VISUALLY_VERIFIED` / `EDITOR_READY`**
- **File principali**:
  - [`crates/engine_render/src/unified_scene.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/unified_scene.rs)
  - [`crates/engine_editor/src/dragon_graphics_studio.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_editor/src/dragon_graphics_studio.rs)
  - [`examples/dragon_graphics_ultimate/src/mandato35.rs`](file:///c:/Users/Marco/RedDragonEngine/examples/dragon_graphics_ultimate/src/mandato35.rs)
- **Report JSON & Heatmap**:
  - [`docs/benchmarks/mandato35/VisualComparison/iq_suite20_report.json`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/VisualComparison/iq_suite20_report.json)
  - [`docs/benchmarks/mandato35/VisualComparison/contact_parity_raster_rtx_pt1024_512.png`](file:///c:/Users/Marco/RedDragonEngine/docs/benchmarks/mandato35/VisualComparison/contact_parity_raster_rtx_pt1024_512.png)

---

## 2. Metriche e Controlli Preliminari Implementati (`WS30`)

La suite automatizzata `ImageQualityReport20` in [`unified_scene.rs`](file:///c:/Users/Marco/RedDragonEngine/crates/engine_render/src/unified_scene.rs) implementa:

1. **Gate Obbligatorio di Allineamento Preliminare (`validate_scientific_alignment`)**:
   - Verifica identità di dimensioni `(width, height)`, aspect ratio, vettori `camera_pos` e `camera_target`, `fov_deg`, `exposure`, `tonemapper`, `color_space` e **assenza di overlay/griglia (`has_overlays == false`)**. Qualsiasi violazione fa fallire esplicitamente il confronto (`Result::Err`), impedendo la pubblicazione di metriche su immagini disallineate.
2. **Metriche Display-Referred & Percettive**:
   - **PSNR (dB)**, **RMSE**, **MAE** normalizzati in $[0, 1]$.
   - **SSIM** strutturale a finestre $8\times 8$ sulla luminanza Rec.709.
   - **HDR-aware Log2 Exposure Stops RMSE**: $\sqrt{\frac{1}{N}\sum \left(\log_2 \frac{Y_A + \epsilon}{Y_B + \epsilon}\right)^2}$, sensibile agli errori di esposizione e gamma doppia.
   - **Mean Luminance Error** ($| \bar{Y}_A - \bar{Y}_B |$) per diagnosticare perdita o guadagno sistematico di energia.
   - **Silhouette / Foreground Gradient IoU**: misura la sovrapposizione strutturale dei bordi geometrici degli oggetti rispetto allo sfondo.
   - **Difference Heatmap `4×` ( Viridis/ Inferno-like thermal ramp )**: esportata automaticamente in PNG lossless per ogni coppia confrontata (`diff_raster_vs_rtx_4x.png`, `diff_rtx_vs_pt1024_4x.png`, `diff_raster_vs_pt1024_4x.png`, `diff_pt512_vs_pt1024_4x.png`).
3. **Metriche Radiometriche Scene-Linear Pre-Tonemap (`WS09`, `WS27`)**:
   - Confronta direttamente il buffer `FP16` scene-linear di Hardware RTX (`readback_rtx_hdr_linear_image`) con il buffer `f32` scene-linear di CPU Path Tracer (`1024 SPP`), rilevando `rtx_nan_inf_pixels`, `linear_mae`, `linear_rmse` e `hdr_log2_stops_rmse`.
4. **Confronto Buffer Ausiliari & Sequenza Temporale Elementare**:
   - Il `VisualComparisonLab` nell'editor consente di confrontare anche le debug view di **Depth**, **Normals** e **Material ID** a camera bloccata; la suite `showcase` registra inoltre una **sequenza temporale continua di 24 frame** verificando l'assenza di flickering catastrofico o salti di luminanza inter-frame (`max_frame_to_frame_luma_delta`).

---

## 3. Risultati Quantitativi Verificati (`M35_UnifiedPTCalibration`, 4 Sfere di Calibrazione, `FOV 60°`, Griglia Disattivata)

| Confronto (`512×512`, `alignment_valid = true`) | Luminanza Media A vs B | Errore Luminanza Globale | MAE | RMSE | PSNR (dB) | SSIM | Log2 Stops RMSE |
|---|---:|---:|---:|---:|---:|---:|---:|
| **PT 512 SPP vs PT 1024 SPP** *(convergenza ref)* | 0,7496 vs 0,7504 | **0,0007** (`0,09%`) | 0,0096 | 0,0152 | **36,34 dB** | **0,9186** | **0,071 stops** |
| **Raster vs Hardware RTX** *(display AgX)* | 0,7853 vs 0,7741 | **0,0112** (`1,43%`) | 0,0557 | 0,0846 | **21,45 dB** | 0,5763 | 0,664 stops |
| **Hardware RTX vs PT 1024 SPP** *(display AgX)* | 0,7741 vs 0,7504 | **0,0237** (`3,16%`) | 0,0573 | 0,0868 | **21,23 dB** | 0,5412 | 0,719 stops |
| **Raster vs PT 1024 SPP** *(display AgX)* | 0,7853 vs 0,7504 | **0,0350** (`4,66%`) | 0,0691 | 0,0904 | **20,88 dB** | **0,7896** | **0,481 stops** |
| **RTX vs PT 1024 SPP (Scene-Linear HDR Pre-Tonemap)** | `0` NaN/Inf | — | **0,3654** | 10,253 *(highlights speculari solari)* | — | — | **0,723 stops** |

### Interpretazione Onesta delle Differenze Matematiche vs Percettive
- **Bilanciamento energetico globale eccellente**: la luminanza media dell'intera scena coincide entro **`1,4%` tra Raster e RTX** ed entro **`3,2%–4,7%` rispetto al Path Tracer 1024 SPP**, confermando la parità fotometrica delle luci, dell'esposizione e del tonemapper `AgX`.
- **Dove si concentrano le differenze localizzate nelle heatmap**:
  1. Sulle sfere cromate (`roughness = 0.03`) e di vetro (`IOR = 1.52`), dove RTX e Path Tracer mostrano le inter-riflessioni reali delle sfere adiacenti e la rifrazione geometrica della scena retrostante, mentre il Raster mostra legittimamente l'approssimazione IBL prefiltrata (priva di inter-riflessioni oggetto-oggetto).
  2. Sul bordo delle ombre proiettate sul piano, dove il Raster usa PCF su Cascaded Shadow Map mentre RTX e Path Tracer calcolano penombre ray-traced + ombre trasparenti colorate sotto le sfere di vetro.
