# DragonLighting — Riferimento e qualità

## Studio di calibrazione, `VERIFIED_LIVE` per il replay

Riprodotto lo studio esistente del Mandato 35 a 512×512 con cartoncino grigio, cromo, dielettrico colorato e vetro, una luce puntuale e camera fissa. Il confronto riutilizza Raster, ray query RTX e il path tracer CPU già presenti. Non è una qualifica dell'interno arredato, di HDRI privati o di geometrie animate.

| CPU path tracing | Tempo campione | PSNR vs 1.024 SPP | SSIM vs 1.024 SPP |
|---:|---:|---:|---:|
| 64 SPP | 2,60 s | 35,95 dB | 0,91930 |
| 128 SPP | 5,02 s | 37,79 dB | 0,94432 |
| 256 SPP | 10,21 s | 39,39 dB | 0,96184 |
| 512 SPP | 20,43 s | 42,04 dB | 0,98003 |
| 1.024 SPP | 41,17 s | — | — |

La crescente concordanza indica convergenza verso il campione da 1.024 SPP, che mostra ancora punti ad alta energia. Il confronto HDR RTX con quel campione ha **0,991 stop RMSE di luminanza** e zero pixel non finiti. Il confronto globale display-referred dà **18,30 dB Raster** e **18,52 dB RTX** rispetto al path tracing: questi valori non dimostrano parità.

Nella contact sheet si vede perché: il cromo Raster non riflette gli oggetti vicini come il cromo RTX, e la sfera di vetro Raster non mostra la stessa rifrazione. Anche intensità, penombra e ombra del vetro differiscono fra integratori. Il path tracer CPU è un riferimento per questo studio controllato, non un ground truth universale dei materiali o delle unità fotometriche del runtime.

Report, PNG, heatmap e contact sheets: `D:/Storage/RedDragonEngine-Evidence/mandato38/path-reference/docs/benchmarks/mandato35/`. Riferimento a 720p/128 SPP disponibile per il confronto visivo. I tempi sono di una campagna CPU, non FPS né mediane di tre run.

## Riproduzione

Eseguire il runner da una directory di evidenze esterna: il comando 35 usa percorsi di output relativi.

```powershell
$exe = (Resolve-Path 'target/release/dragon_graphics_ultimate.exe').Path
$p = 'D:/Storage/RedDragonEngine-Evidence/mandato38/path-reference-repro'
New-Item -ItemType Directory -Force $p,"$p/fixture-assets" | Out-Null
Push-Location $p
try { & $exe --mandato35 pathtracer --user-assets-dir "$p/fixture-assets" }
finally { Pop-Location }
```
