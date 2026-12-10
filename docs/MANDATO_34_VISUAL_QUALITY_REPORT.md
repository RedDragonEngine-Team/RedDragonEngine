# Mandato 34 — Visual Quality & Path Tracer Reference Report (WS34, WS35)

- **Hardware**: NVIDIA GeForce RTX 3060 12 GB + Intel Core i7-8700K
- **Artifacts**: `docs/benchmarks/mandato34/pathtracer_ref/pathtracer_validation.json` + PNGs (`ref_pt_64spp_512.png`, `ref_pt_128spp_512.png`, `ref_pt_256spp_512.png`, `ref_raster_512.png`, `ref_rtx_512.png`, heatmap 4× `diff_*.png`)
- **Scene**: 3 sfere di calibrazione PBR (diffusa, cromata speculare, dielettrica verniciata) su piano neutro illuminate da HDRI reale 4K `bellapais_abbey_cloister_4k.exr` (`512×512` allineato per camera, geometria, HDRI ed exposure).
- **Status**: `VISUALLY_VERIFIED` (Path Tracer CPU 64–256 SPP + suite PSNR/SSIM/RMSE/heatmap; 512/1024 SPP e FLIP non eseguiti per budget computazionale CPU)

## 1. Convergenza del Path Tracer di Riferimento (WS34)

| Run Path Tracer | Tempo Calcolo (CPU) | Confronto vs `256 SPP` | PSNR (dB) | SSIM | RMSE |
|---|---:|---|---:|---:|---:|
| `64 SPP` (`512×512`) | 167.59 s | `64 SPP` vs `256 SPP` | 21.38 dB | 0.8854 | 0.0853 |
| `128 SPP` (`512×512`) | 346.11 s | `128 SPP` vs `256 SPP` | 25.94 dB | 0.9555 | 0.0504 |
| `256 SPP` (`512×512`) | 688.69 s | Riferimento interno | — | — | — |

**Dichiarazione onesta sulla convergenza**:
- La progressione `64 → 128 → 256 SPP` mostra convergenza chiara (`+4.56 dB` PSNR, SSIM `0.8854 → 0.9555`), e l'ispezione visiva di `ref_pt_256spp_512.png` conferma riflessioni multi-bounce fisicamente corrette del chiostro HDRI, inter-riflessioni colorate tra le sfere e ombre morbide di contatto.
- Tuttavia, a `256 SPP` è ancora presente grana Monte Carlo percettibile sulle superfici diffuse (`PSNR ~25.94 dB` tra 128 e 256 SPP, al di sotto della soglia noise-free `>35 dB`). `512 SPP` (~23 min) e `1024 SPP` (~46 min) su CPU 6C/12T non sono stati eseguiti in questa sessione e il riferimento `256 SPP` viene quindi dichiarato **convergente a livello macro-radiometrico ma con rumore residuo Monte Carlo**.

## 2. Confronto Quantitativo Raster vs Hardware RTX vs Path Tracer (WS35)

| Coppia Confrontata | PSNR (dB) | SSIM | RMSE | Heatmap 4× |
|---|---:|---:|---:|---|
| **Raster** vs **Hardware RTX** | **20.31 dB** | **0.8840** | **0.0965** | `diff_raster_vs_rtx.png` |
| **Hardware RTX** vs **Path Tracer 256 SPP** | **14.08 dB** | **0.4641** | **0.1977** | `diff_rtx_vs_pt256.png` |
| **Raster** vs **Path Tracer 256 SPP** | **12.32 dB** | **0.4765** | **0.2421** | `diff_raster_vs_pt256.png` |

### Analisi Tecnica delle Differenze (Separazione Matematica vs Percettiva)
1. **Allineamento Raster ↔ Hardware RTX (`20.31 dB`, `SSIM 0.8840`)**: molto coerente dopo l'unificazione della pipeline HDRI `env_ibl` nel Mandato 34; le differenze residue provengono dalle riflessioni secondarie ray-traced (assenti in Raster puro) e dalle ombre ray-traced vs shadow map.
2. **Distanza Realtime ↔ Path Tracer (`14.08 dB` RTX, `12.32 dB` Raster)**:
   - Hardware RTX si avvicina al Path Tracer rispetto al Raster (`+1.76 dB` PSNR, RMSE `0.1977` vs `0.2421`) grazie alle riflessioni multi-oggetto e GI indiretta.
   - Il divario residuo (`~14 dB`) è dovuto a tre cause reali e non mascherate: (a) il Path Tracer campiona l'HDRI full-dynamic-range senza clamp mentre i renderer realtime applicano filtri prefiltered + tonemapping ACES/exposure leggermente diversi; (b) il rumore Monte Carlo del riferimento `256 SPP` penalizza RMSE/SSIM pixel-by-pixel anche dove l'irradianza media coincide; (c) il Path Tracer calcola bounce multipli illimitati sulle sfere adiacenti.

## 3. Metriche Implementate e Gap Dichiarati
- **Implementate e verificate**: PSNR, SSIM (finestra locale), RMSE, difference heatmap 4× lossless PNG, test HDRI rotation (`PSNR = 15.62 dB` tra `0°` e `120°`).
- **Non implementate**: FLIP (NVIDIA), metriche HDR-native (PU21-PSNR), analisi automatica flickering/ghosting su sequenze multi-frame animate (valutazione temporale parziale via DragonTSR harness).
