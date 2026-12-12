# M48 · Registro delle prove

La cartella delle evidenze è D:/rde-m48-evidence. Il codice di misura è in tools/m48. La release di riferimento è identificata in pi_after/run.json dal commit 9dee405087c1ad0a60c9f45b51ab1d884f88e338 e dallo SHA-256 56286e8f4eeff7dea49f170e95ee7d13e433168560b09be83dd79d3b9d44b412. Alcuni campi nei results.json del vecchio esempio riportano ancora M47 e il commit 77d87de. Per la tracciabilità prevalgono run.json e l’hash del file.

| Prova | Evidenza | Risultato |
|---|---|---|
| cargo test --workspace --no-fail-fast dopo Studio | pi_workspace.log | 818 superati, 0 falliti, 31 ignorati |
| Binario test engine_render con --ignored --test-threads=1 | pi_gpu.log | 31 superati, compreso un benchmark CPU e 30 prove Vulkan |
| Compilazione editor debug | pi_editor_build.log | Riuscita |
| Validation Layers raster e RTX | pi_vvl_raster e pi_vvl_rtx | Tre scene per percorso a 720p, 32 frame, contatori [0,0,0] per scena |
| Confronto indipendente della stessa build | pi_signal_normal e pi_signal_repeat | Immagini non identiche. RMSE RGB 0,02883 Cornell, 0,00637 stanze, 0,04634 vetro |
| GI dinamica | pi_tests.log, pi_fixed2_tests.log, pi_workspace.log | Il primo tentativo non supera lo spegnimento, le suite successive superano il test con la soglia originale |
| Sequenza temporale | pi_signal_motion | 600 frame a 320 × 180 |
| Stress e risoluzioni | pi_scale.json | Singola esecuzione per caso, copertura limitata |
| Living Room | pi_bench.json e pi_living_di.json | Tre processi per percorso, percentili e 1% low |

## Riproduzione

Dalla radice del worktree, impostare CARGO_TARGET_DIR su D:/rde-m42-target e compilare con cargo build --release -p engine_cli --example dragon_graphics_production_showcase. Per usare i wrapper Python occorre NumPy. Le funzioni di acquisizione rifiutano di sovrascrivere una cartella esistente. Per un’altra campagna scegliere una radice separata e conservare def_base per i confronti storici. Il riferimento storico include le modifiche locali precedenti al checkpoint D.

energy.py accetta compare, gallery, validation e bench. bench_stats.py elabora i tempi salvati. living_di.py verifica la coda delle luci. scale.py, signals.py ed extended.py acquisiscono le prove supplementari. reports.py genera gli allegati numerici e gallery.py registra l’indice HTML con percorsi relativi alle immagini preesistenti. Per il soak tracciato usare soak.ps1 e check_soak.py. Il test alterna tre scene ogni 180 secondi, profili e dimensioni interne ogni 30 secondi. Il ciclo è limitato a circa 15 FPS e non misura il throughput di gioco. La RAM rilevata è quella del processo, la VRAM letta da nvidia-smi include l’intero dispositivo. La compilazione dell’editor si è sovrapposta alla parte iniziale del soak.

## Test non dimostrati

La suite non certifica la copertura di tutte le 14 scene in ogni modalità. Mancano confronti analitici completi in unità SI, un secondo renderer indipendente, una campagna di leak sotto l’1%, deformazioni e test per singolo controllo dell’interfaccia. Le verifiche matematiche esistenti non sostituiscono questi test. La gallery separa confronti quantitativi dalle immagini d’archivio.


## Verifica finale su main (361c2f1)
- cargo test --workspace: **819 passed, 0 failed, 31 ignored** (engine_render: 159 passed, 0 failed, 31 ignored).

