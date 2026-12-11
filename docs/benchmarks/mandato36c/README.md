# Evidenze 36-C

Le acquisizioni grezze restano fuori dal repository, in `%LOCALAPPDATA%\Temp\opencode\mandato36c`. Il riepilogo versionato [`skinning.csv`](skinning.csv) proviene da 16 run Raster TAA, ognuno con 48 frame di warm-up e 120 misurati. `frame_gpu_avg_ms` e `compute_gpu_avg_ms` usano timestamp delle submit completate; `wall_*` include attese host/present e `fps_1pct_low` è l'inverso del tempo medio dei due frame più lenti. La VRAM è la misura device-local del renderer/driver; `compute_buffer_bytes` è la somma dei buffer del pass, senza overhead del driver.

| Evidenza locale | Contenuto |
|---|---|
| `baseline/docs/benchmarks/mandato35/m36c-repeat-2e6e03d/` | Matrice Raster/RTX Balanced e screenshot del binario storico replicato. |
| `pathtracer-reference.json` | Hash e nome del PNG 1.024 SPP recuperato da 36-B. |
| `assets.json`, `scan-{Ambienti,Armi,Personaggi,Veicoli}.json` | Manifest e scan read-only della workstation. |
| `captures/remy-{cpu,gpu}-sync-final/` | 24 PNG per backend, motion draw e telemetria per frame. |
| `remy-cpu-gpu-frames.csv` | PSNR RGB, SSIM luma a finestre 8×8 e pixel cambiati. |
| `captures/bench-*/skin_benchmark.json` | Campioni grezzi, tempi CPU/GPU, memoria, estensioni e conteggi. |
| `editor-character/pie-gpu-steady.png` | Viewport PIE con il debugger e la telemetria compute effettiva. |
| `runtime-character/character-studio-gpu.png` | Cattura standalone della scena versionata, senza GUI editor. |
| `workspace-serial.log`, `renderer-opt-in-final.log`, `dragonvault-external.log` | Suite di regressione, probe Vulkan e test esterni. |
| `remy-baseline-sync.log`, `remy-*-sync-final.log`, `editor-pie-final.err.log`, `runtime-character-studio-gpu.log` | Validation: errore sul baseline e log dei run finali. |
