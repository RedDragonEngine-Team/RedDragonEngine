# Mandato 36-D — Handoff

Branch `mandato-36d`, base `b086006` (36-C), precedente baseline `6b113e2`. Il remote verificato punta a RedDragonEngine-Team/RedDragonEngine; al fetch iniziale, `origin/main` era dieci commit dietro. Nessun push. Per la revisione corrente usare `git rev-parse HEAD`.

- **WS00:** hardware, validation, reference path tracer e artefatti di 36-B/36-C recuperati. Replica da una build Release di `b086006`: 1 CPU/GPU, 50 GPU e 250 CPU/GPU a 1080p TAA, 180 frame dopo warm-up. Log e raw sotto `%LOCALAPPDATA%\Temp\opencode\mandato36d`.
- **WS01:** `crates/engine_render/src/vulkan/{screenshot,raster_resolve,render_frame}.rs`, shader motion/resolve e `examples/dragon_graphics_ultimate/src/motion_validation.rs`. Readback diagnostico del buffer motion reale: 11 casi passati, errore NDC massimo ~`6,05e-5`, nessun errore Vulkan riportato. Camera-only usa la riproiezione di profondità (il buffer oggetto resta vuoto); il caso combinato misura il contributo della camera sui campioni con geometria mobile. I casi morph, cambio LOD e resize fisico non sono ancora coperti. Il flag per le discontinuità locali invalida l'history TAA di spawn/teleport invece di riusare la posizione stale.
- **WS02 — audit:** RTX Production costruisce BLAS statiche compatte da buffer temporanei e usa un'arena separata `MeshTriGpu` di attributi triangolari. Una BLAS rifittata senza aggiornare quell'arena darebbe hit su una geometria e shading su un'altra. Serve un percorso coordinato per input BDA, `ALLOW_UPDATE`, aggiornamento attributi/TLAS, scratch e lifetime. Non abilitare GPU skinning in RTX finché i due percorsi non consumano la stessa posa.

Prossimo intervento concreto: ridurre il buffer della posa precedente alle sole posizioni (12 byte/vertice), mantenendo la stride completa per la posa corrente e per il fallback CPU. Ripetere motion numerico e benchmark da 250.

```powershell
$e = "$env:LOCALAPPDATA/Temp/opencode/mandato36d"
$env:RDE_DDC_DIR = "$e/ddc"
$env:RED_DRAGON_M36_OUTPUT_ROOT = "$e/captures"
$env:VK_LAYER_PATH = "$env:LOCALAPPDATA/Temp/opencode/mandato36c/VulkanSDK/Bin"
$env:RDE_VK_VALIDATION = '1'
$env:VK_LAYER_VALIDATE_SYNC = '1'
cargo build --locked --release -p dragon_graphics_ultimate
.\target\release\dragon_graphics_ultimate.exe --mandato36d-motion motion-repro
```
