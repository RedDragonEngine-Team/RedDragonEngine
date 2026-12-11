# Mandato 36-E — Handoff

Branch locale `mandato-36e`, base `1a5fd58f72e6c4f4143c3cc35ee983464c72aff5`. Nessun push. Lo stato effettivo è `git log --oneline 1a5fd58..HEAD`; i quattro gruppi di file locali non tracciati sono già presenti alla base.

Evidenze persistenti workstation: `D:/Storage/RedDragonEngine-Evidence/mandato36e/`, fuori dal repository. `36d-reference/` conserva CSV, inventario, log, motion dump e il run 3600 frame di 36-D. Il binario `baseline-1a5fd58.exe` è compilato prima delle modifiche. La replica 1080p Raster TAA (48 warm-up, 180 campioni, Remy GPU) ha registrato 1.489,59 FPS a una istanza e 76,11 FPS a 250, con `1.116.126.000` byte compute e `2.145,9 MiB` device-local a 250.

## Fase A: integrazione verificabile

- `crates/engine_render/src/vulkan/{compute_skinning,rtx_production,rtx_dynamic_geometry,render_frame}.rs`: il viewport RTX sperimentale registra la stessa deformazione GPU in un comando RTX che precede la lettura Raster; copia posizioni e normali della posa nell'arena `MeshTriGpu`, riusa le UV/colore immutabili, esegue build/refit `ALLOW_UPDATE` e aggiornamento TLAS prima della ray query.
- BDA/usage AS dei vertici attivi solo se `RDE_RTX_DYNAMIC_GEOMETRY=1` e la normale capability detection RTX è positiva. Statici ancora compattati. Il denoising temporale RTX è disabilitato nel percorso con skinning sperimentale: la history deformata RTX non è ancora collegata.
- `examples/dragon_graphics_ultimate/src/rtx_dynamic_validation.rs`: il test percorre il normale `render_frame`, poi legge hit world, normale shading e radiance unlit (colori baricentrici), con riferimento analitico indipendente. Triangolo multijoint, refit, moto entità/scheletro e despawn verificati. La prima implementazione con scratch sovrapposto perdeva il dispositivo su Remy; la replica con intervalli disgiunti completa 24 acquisizioni RTX Balanced 1080p (sette BLAS) senza errori Khronos/sync.

## Fasi B–D: avanzamento

- `raster_resolve.rs` e `motion_validation.rs`: 15 casi live, inclusi `GPU → CPU`, `CPU → GPU` e due cambi della profondità del ring. Le transizioni backend invalidano la history locale; l'ultima posa non viene trattata come una motion fisicamente valida al cambio backend.
- `compute_skinning.rs` / `vulkan_renderer.rs`: risorse GPU per i soli slot attivi; espansione e shrink dopo idle/fence, con rollback in caso di allocazione fallita in espansione. A 250 personaggi e 1080p, byte logici `1.116.126.000 → 779.849.000` e device-local `2.145,9 → 1.715,5 MiB`.
- Standalone: `RDE_RUNTIME_RTX=1` sceglie Hybrid RTX Balanced su hardware compatibile. Con `RDE_RTX_DYNAMIC_GEOMETRY=1`, il normale progetto Character Studio su Remy mostra sette refit, con zero errori Vulkan nel log `standalone-rtx.log`. In editor il debugger F8 espone build/refit effettivi quando il percorso sperimentale è attivo.
- `d619f64`: morph position/normal GPU prima del LBS via pesi espliciti, consumati da Raster/motion e RTX. Verificati due target attivi, cambi di posa e pacing sul triangolo, e motion del morph nel buffer Raster. Il binario finale passa 16 casi motion. Con il payload, il benchmark finale a 250 misura `779.961.000` byte e 73,20 FPS mediani su tre repliche; a 500 misura 36,56 FPS full quality. Handedness/tangenti GPU, track morph glTF/facciale, Animation LOD/pose sharing e Combat/Crowd restano aperti.

Commit di codice: `2814c4f` geometria/refit/ring/probe, `d619f64` morph GPU e motion. [Rapporto tecnico](MANDATO_36E_TECHNICAL_REPORT.md) e [indice evidenze](benchmarks/mandato36e/README.md).

Prossimi task: collegare la base tangente deformata al consumo normal-map in Raster e RTX; verificare un riflesso secondario e un'occlusione fuori camera con mesh mai visibile nel Raster. Poi collegare i track morph e LOD/sharing per rig e clip compatibili.

```powershell
$e = 'D:/Storage/RedDragonEngine-Evidence/mandato36e'
$env:RDE_DDC_DIR = "$e/ddc"
$env:RED_DRAGON_M36_OUTPUT_ROOT = "$e/captures"
$env:VK_LAYER_PATH = "$env:LOCALAPPDATA/Temp/opencode/mandato36c/VulkanSDK/Bin"
$env:RDE_VK_VALIDATION = '1'
$env:VK_LAYER_VALIDATE_SYNC = '1'
$env:RDE_RTX_DYNAMIC_GEOMETRY = '1'
cargo build --locked --release -p dragon_graphics_ultimate
.\target\release\dragon_graphics_ultimate.exe --mandato36e-dynamic-rtx rtx-repro
$env:RDE_SKIN_PROBE_RTX = 'balanced'
.\target\release\dragon_graphics_ultimate.exe --mandato36-skin-aa `
  --asset assets/characters/remy/Remy.glb --animation 'assets/characters/remy/Fast Run.fbx' `
  --tag remy-balanced-repro
Remove-Item Env:RDE_SKIN_PROBE_RTX

$env:RDE_RUNTIME_RTX = '1'
$p = 'examples/mandato36c/CharacterStudio'
cargo build --locked --release -p engine_runtime
.\target\release\engine-runtime.exe --capture "$p/capture-view.json" "$e/standalone-repro.png" "$p/Saved/main.scene.json"
```
