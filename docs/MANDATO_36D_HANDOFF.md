# Mandato 36-D — Handoff

Branch `mandato-36d`, base `b086006` (36-C), precedente baseline `6b113e2`. Il remote verificato punta a RedDragonEngine-Team/RedDragonEngine; al fetch iniziale, `origin/main` era dieci commit dietro. Nessun push. Per la revisione corrente usare `git rev-parse HEAD`.

- **WS00:** hardware, validation, reference path tracer e artefatti di 36-B/36-C recuperati. Replica da una build Release di `b086006`: 1 CPU/GPU, 50 GPU e 250 CPU/GPU a 1080p TAA, 180 frame dopo warm-up. Log e raw sotto `%LOCALAPPDATA%\Temp\opencode\mandato36d`.
- **WS01:** `crates/engine_render/src/vulkan/{screenshot,raster_resolve,render_frame}.rs`, shader motion/resolve e `examples/dragon_graphics_ultimate/src/motion_validation.rs`. Readback diagnostico del buffer motion reale: 11 casi passati, errore NDC massimo ~`6,05e-5`, nessun errore Vulkan riportato. Camera-only usa la riproiezione di profondità (il buffer oggetto resta vuoto); il caso combinato misura il contributo della camera sui campioni con geometria mobile. I casi morph, cambio LOD e resize fisico non sono ancora coperti. Il flag per le discontinuità locali invalida l'history TAA di spawn/teleport invece di riusare la posizione stale.
- **WS02 — audit:** RTX Production costruisce BLAS statiche compatte da buffer temporanei e usa un'arena separata `MeshTriGpu` di attributi triangolari. Una BLAS rifittata senza aggiornare quell'arena darebbe hit su una geometria e shading su un'altra. Serve un percorso coordinato per input BDA, `ALLOW_UPDATE`, aggiornamento attributi/TLAS, scratch e lifetime. Non abilitare GPU skinning in RTX finché i due percorsi non consumano la stessa posa.

- **WS04:** la posa precedente usa solo posizioni FP32 e i quattro joint compatti occupano quattro byte totali (i pesi restano FP32). L'ABI Raster CPU resta invariata. Undici casi motion passati anche dopo il packing. Tre confronti accoppiati a 250 personaggi: `1.759.896.000 → 1.116.126.000` byte nei buffer compute; mediana delle medie FPS `58,68 → 73,97`.
- **WS05:** selezione Auto con soglie di 40.000/28.000 vertici e 12 frame stabili. Questa è una prima politica di backend, non Animation LOD o pose sharing.
- **WS06–WS08:** conversione spec/gloss nel normale importer GLB; 17 mesh e 12 materiali del personaggio locale verificati. Resolve TAA separa history/overlay, e tracing RTX ignora i frammenti BLEND invisibili. Le catture 1080p RTX dello stesso modello mostrano la rimozione del piano ad alpha zero.
- **WS10–WS11:** `stage-model` prepara progetti statici e scene standalone native. Dragon Graphics Studio espone motion/rejection reali del Raster resolve.

Commit di codice: `a240daa` motion, `779f505` packing/Auto/diagnostica, `b8b63ff` import spec/gloss, `3a27123` copertura alpha RTX, `62b118c` progetti/scene statiche. Per i checkpoint successivi: `git log --oneline b086006..HEAD`. Vedere il [rapporto](MANDATO_36D_TECHNICAL_REPORT.md) e l'[indice evidenze](benchmarks/mandato36d/README.md).

Prossimo intervento RTX: mantenere output pose e indici in buffer con device address/usage AS solo su dispositivi compatibili; costruire una BLAS dinamica separata dalla cache delle BLAS statiche; aggiornare sullo stesso `cmd` sia BLAS sia arena degli attributi RTX, con readback diagnostico su una triangolazione animata. Procedere in parallelo con importazione/materiali quando l'integrazione RTX non è ancora sicura.

Prossimo intervento memoria: distinguere i tre slot allocabili dai due normalmente attivi; allocare la history solo quando serve e proteggere resize/cambio pacing con le fence prima di ridurre gli slot. Il packing attuale mantiene tutti gli slot per garantire il cambio di modalità.

```powershell
$e = "$env:LOCALAPPDATA/Temp/opencode/mandato36d"
$env:RDE_DDC_DIR = "$e/ddc"
$env:RED_DRAGON_M36_OUTPUT_ROOT = "$e/captures"
$env:VK_LAYER_PATH = "$env:LOCALAPPDATA/Temp/opencode/mandato36c/VulkanSDK/Bin"
$env:RDE_VK_VALIDATION = '1'
$env:VK_LAYER_VALIDATE_SYNC = '1'
cargo build --locked --release -p dragon_graphics_ultimate
.\target\release\dragon_graphics_ultimate.exe --mandato36d-motion motion-repro

# Test con Khronos; l'eseguibile asset va lanciato da fuori repo per DragonVault.
cargo test --locked --workspace -- --test-threads=1
$env:VK_INSTANCE_LAYERS = 'VK_LAYER_KHRONOS_validation'
cargo test --locked -p engine_render --lib -- --ignored --test-threads=1 --nocapture
Remove-Item Env:VK_INSTANCE_LAYERS,Env:RDE_VK_VALIDATION,Env:VK_LAYER_VALIDATE_SYNC -ErrorAction SilentlyContinue

# Benchmark principale (ripetere con tag diversi; ripetere sul binario archiviato per baseline).
$env:RDE_SKINNING = 'gpu'
$env:RDE_SKIN_BENCH = '{"instances":250,"frames":180,"width":1920,"height":1080}'
.\target\release\dragon_graphics_ultimate.exe --mandato36-skin-aa `
  --asset assets/characters/remy/Remy.glb --animation 'assets/characters/remy/Fast Run.fbx' `
  --tag bench-250-1920x1080-gpu-repro
Remove-Item Env:RDE_SKIN_BENCH

# Progetto nativo da sorgente privata in sola lettura; usare sempre una destinazione nuova.
$stage = "$e/Interior-repro"
.\target\release\engine-cli.exe stage-model "$HOME/Desktop/Asset/Ambienti/the_great_drawing_room.glb" --out $stage --interior
.\target\release\engine-runtime.exe --capture "$stage/capture-view.json" "$e/Interior-repro.png" "$stage/game.scene.json"
# Aprire il file .eproj.json in $stage con engine-editor --project.
```
