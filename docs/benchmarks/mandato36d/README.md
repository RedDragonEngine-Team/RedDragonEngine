# Evidenze Mandato 36-D

Raw e immagini restano in `%LOCALAPPDATA%\Temp\opencode\mandato36d`. I due eseguibili locali `baseline-b086006.exe` e `packed-skinning.exe` permettono di riprodurre la comparazione sullo stesso PC.

| Percorso locale | Evidenza |
|---|---|
| `baseline/bench-*/skin_benchmark.json` | Replica di 36-C e tre esecuzioni GPU per 1/250 personaggi, 48 frame warm-up e 180 campioni. |
| `packed/bench-*/skin_benchmark.json` | Tre ripetizioni accoppiate dopo packing; stessi asset, viewport 1080p e Raster TAA. |
| `baseline-summary.csv`, `packed-summary.csv` | FPS e 1% low, p50/p95/p99, animazione, skinning, render, RAM/VRAM, draw e vertici. |
| `auto/bench-*/skin_benchmark.json` | Selezione adattiva a 1 e 10 personaggi. |
| `stress/bench-250-1920x1080-gpu-stress/skin_benchmark.json` | Run da 3600 frame GPU full quality con 250 personaggi. |
| `captures/motion-ecs-final/` | JSON numerico, frame `.rgba16f`, anteprime motion, heatmap dell'errore e due screenshot delle viste live; include despawn/respawn ECS. |
| `captures/remy-{baseline,final}/`, `remy-frame-comparison.csv` | Sequenze TAA consecutive di Remy e confronto immagine prima/dopo. |
| `assets.json`, `scan-*.json`, `scifi-validate-final.json` | SHA-256, inventario e validazione import della workstation. |
| `bind-{striker,kimera}-{source,repair}.json` | Verifica delle matrici originali e riparate in memoria per le due fixture riggate. |
| `material-preview/docs/benchmarks/mandato35/{spec-gloss-final,spec-gloss-rtx-alpha}/screens/` | Catture Raster/RTX 1080p dell'asset locale appena compatibile e correzione della superficie ad alpha zero. |
| `stage-*`, `editor-{Automotive,Interior,SciFi}.png` | Progetti/cooked asset, catture standalone e viewport editor delle scene statiche; nessun asset privato nel repository. |
| `workspace-final.log`, `renderer-opt-in-final.log`, `dragonvault-external.log` | Suite seriale, test opt-in con layer attiva, ripetizione da directory esterna. |
| `final-metadata/bench-present-mode/skin_benchmark.json` | Verifica present mode negoziato e assenza di risoluzione dinamica nel controllo finale. |

Il [CSV compatto](skinning-repeats.csv) riporta le 12 ripetizioni GPU usate per il confronto. I valori VRAM `buffer_bytes` sommano le dimensioni logiche dei buffer compute, senza frammentazione, memoria di driver o geometria sorgente condivisa; `device_local_mib` è la misura del renderer/driver.
