# Mandato 36-C — Handoff

Branch `mandato-36c`, base `6b113e2`. Il [rapporto tecnico](MANDATO_36C_TECHNICAL_REPORT.md) riporta stato per workstream, benchmark, verifica PIE/runtime e limiti. Commit: `1c57102` (compute Raster, PIE, runtime e sincronizzazione resolve), `d5ec4a1` (primo intervento layout Niagara); i successivi checkpoint registrano completamento della correzione Niagara, benchmark ed evidenze.

## Comandi

Da root del repository, usare la directory temporanea già predisposta sulla workstation. `VK_LAYER_PATH` resta limitato alla shell. Rimuovere `RDE_VK_VALIDATION` e `VK_INSTANCE_LAYERS` prima delle misure prestazionali.

```powershell
$e = Join-Path $env:LOCALAPPDATA 'Temp/opencode/mandato36c'
$env:RDE_DDC_DIR = "$e/ddc"
$env:VK_LAYER_PATH = "$e/VulkanSDK/Bin"
$env:RDE_VK_VALIDATION = '1'
$env:VK_LAYER_VALIDATE_SYNC = '1'
cargo build --release --locked -p engine_editor -p engine_runtime -p dragon_graphics_ultimate

# Project fixture senza copie di asset. Copiare il progetto prima di modificarlo in editor.
$p = 'examples/mandato36c/CharacterStudio'
$env:RDE_SKINNING = 'gpu'
.\target\release\engine-editor.exe --project "$p/CharacterStudio.eproj.json"
# In Play-in-Editor, [F8] apre i controlli Auto/CPU/GPU e la telemetria.
.\target\release\engine-runtime.exe --capture "$p/capture-view.json" "$e/studio-new.png" "$p/Saved/main.scene.json"

$env:RED_DRAGON_M36_OUTPUT_ROOT = "$e/captures"
foreach ($mode in 'cpu', 'gpu') {
  $env:RDE_SKINNING = $mode
  .\target\release\dragon_graphics_ultimate.exe --mandato36-skin-aa `
    --asset assets/characters/remy/Remy.glb --animation 'assets/characters/remy/Fast Run.fbx' `
    --tag "repro-remy-$mode"
}

Remove-Item Env:RDE_VK_VALIDATION -ErrorAction SilentlyContinue
$env:RDE_SKIN_BENCH = '{"instances":100,"frames":120,"width":1920,"height":1080}'
foreach ($mode in 'cpu', 'gpu') {
  $env:RDE_SKINNING = $mode
  .\target\release\dragon_graphics_ultimate.exe --mandato36-skin-aa `
    --asset assets/characters/remy/Remy.glb --animation 'assets/characters/remy/Fast Run.fbx' `
    --tag "bench-repro-100-$mode"
}
Remove-Item Env:RDE_SKIN_BENCH

cargo test --locked --workspace -- --test-threads=1
$env:VK_INSTANCE_LAYERS = 'VK_LAYER_KHRONOS_validation'
cargo test --locked -p engine_render --lib -- --ignored --test-threads=1 --nocapture
```

Per replicare la comparazione visiva: compilare `tools/mandato36c/CompareSequences.cs` con il `csc.exe` .NET Framework e riferimento `System.Drawing.dll`; invocare il binario con `CPU_DIR GPU_DIR OUTPUT.csv`. `tools/mandato36c/summarize_skin_bench.py` legge i JSON `bench-*/skin_benchmark.json`.

## Ripresa

1. Integrare la geometria skinnata nelle acceleration structure RTX con refit/updatable BLAS e dipendenza compute→AS build. Misurare GPU e memoria sullo stesso rig in Raster e RTX. Mantenere il fallback CPU esplicito.
2. Estendere il test temporale a dump numerico della velocity, camera cut, spawn/despawn e resize sotto sync validation. Conservare il concetto di posa precedente **submit**, distinto dall'ultimo aggiornamento animazione.
3. Completare workflow di import e asset locali (in particolare `KHR_materials_pbrSpecularGlossiness` e mapping di set UV diversi per i canali) e scene Automotive/Interior/Combat da caricare con editor e runtime.
4. Consolidare pooling dei buffer compute: a 250 personaggi la somma dei buffer è circa 1,64 GiB. Il compute è vantaggioso sul throughput della folla ma usa più tempo GPU e memoria; non passare automaticamente a un default più oneroso senza misure su scene rappresentative.
