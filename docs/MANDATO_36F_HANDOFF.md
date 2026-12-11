# Mandato 36-F — Handoff

Branch locale `mandato-36f`, base verificata `d553eb8` di `mandato-36e`. Nessun push. Asset originali e MetallariVsTruzzi esclusi. Evidenze persistenti: `D:/Storage/RedDragonEngine-Evidence/mandato36f/`; riferimento precedente in `mandato36e/`.

## Fasi A–B — Primo checkpoint

- Le normali skinnate in CPU e GPU usano l'inversa trasposta della parte lineare della posa LBS. La verifica live legge lo shading RTX con deformazione scheletrica, due morph, scala non uniforme e una matrice con determinante negativo. Le tangenti per vertice e le delta tangent glTF restano aperte.
- Nel viewport, una posa CPU o una posa attiva con RTX dinamico disattivato passa esplicitamente a Raster. Il motivo è visibile nel debugger personaggi, nel log e nella cattura standalone. Il test live passa da RTX a CPU/Raster e torna a GPU/RTX; l'esperimento resta opt-in e non usa history RTX deformata.
- Riferimenti: `captures/rtx-normal-fallback/dynamic-rtx-validation.json`, `captures/motion/motion-validation.json` e i corrispondenti log Vulkan.

### WS00 — Baseline replicate

I binari archiviati `1a5fd58` e `d553eb8` sono stati confrontati alternando tre run a 250; tre run aggiuntivi 36-E a 500. CSV esterno `baseline.csv`: mediane 74,55 / 74,17 FPS a 250 e 36,94 FPS a 500 (36-E). A 250 il run 36-E più lento registra 68,09 FPS, con più tempo CPU nella coda posa (1,190 ms) e nella registrazione (2,878 ms) degli altri due run, mentre lo skinning GPU resta a 5,226 ms. Non attribuire il divario storico al morph. Refit/rebuild replicati a 0,1654/0,9694 ms (mediane delle medie).

### WS02 — Track glTF

I pesi sono associati al nodo e alle primitive importate, e non vengono ricampionati a 24 Hz come i track ossei. Il probe live mostra al punto medio `[0,1]` STEP, `[0.5,0.5]` LINEAR e `[1,0]` CUBICSPLINE su entrambi i backend. La fixture originale generata da `tools/mandato36f/morph_fixture.py` contiene anche un default del nodo diverso da quello della mesh, importato e preservato nel formato cooked. Mancano livelli/additivi, editor facciale e consumo shader delle tangent morph authorate.

### WS03–WS04 — RTX

Timestamp disaggregati per skinning/morph (kernel unico), gather, BLAS dinamica, TLAS e ray query. I contatori distinguono build/refit; il tempo BLAS è ancora aggregato se coesistono nello stesso frame. Nelle prove specchio e ombra la posa A→B→A muove una mesh fuori frustum; il caso GI misura la sola luce indiretta sul ricevitore. La motion history RTX rimane disattivata nel percorso dinamico; manca la riproiezione baricentrica con identità stabile.

### Fase C — Animation LOD e sharing

`CharacterAnimLodCache::begin_visual_frame` usa distanza con isteresi e stride configurabile; il runtime lo applica nella sola valutazione visiva degli NPC. Il clock, l'aggro e l'attacco continuano a tickare. In laboratorio sono disponibili `lod_strides` e `phase_buckets` in `RDE_SKIN_BENCH`; i bucket limitano realmente le mesh deformate riutilizzandole tra entità con trasformazioni distinte. Non è una pose cache generale: non condivide animazioni eterogenee e non usa insieme LOD e coorti. Non sono presenti interpolazione delle pose tenute, skeleton LOD o suballocazione Vulkan.

`RDE_SKIN_SOURCE_SHARING=1` abilita il riuso degli input immutabili anche per pose differenti (pesi/indici palette e delta morph position/normal); il confronto di byte protegge dalle collisioni hash. In `captures/source-sharing-validated/` ci sono 343 binding riusati su 350 mesh attive a 50 personaggi, con Khronos Core/Sync. Non confondere il conteggio dei byte logici attivi con la residency del driver.

### Fase D — Progetto e strumenti

`crowd_sandbox.py` crea `CombatCrowd.eproj.json`, `Saved/main.scene.json` e `Saved/game.config.json` fuori dal repository. Avviare dalla root per risolvere gli asset già presenti. Standalone: `F6` cambia la densità fra i livelli authorati nella configurazione; `WASD`, `Tab`/`I`, `F` e `R` usano il loop Survival Horror esistente. `RDE_RUNTIME_ANIMATION_LOD=1` imposta gli stride 1/2/4/8; in alternativa impostare `animation_lod_strides` nel config. RTX resta opt-in. Acquisizioni a 10 e 50 attivi in Raster/RTX completate. In editor usare `--project <path>/CombatCrowd.eproj.json` e F8 per telemetria; la prova interattiva editor/PIE è un task residuo.

### Fase E — Riproduzione

I benchmark principali e il confronto RTX sono archiviati nei [CSV](benchmarks/mandato36f/README.md). Il full quality senza riuso input rimane in regressione; l'opzione `RDE_SKIN_SOURCE_SHARING=1` misura 89,32/43,73 FPS a 250/500 piena qualità. I soak si sono interrotti a 28:55 e 13:59 senza riepilogo finale; non soddisfano il requisito dei 30 minuti. Per riprendere WS12, acquisire il motivo di uscita del processo oltre al codice di ritorno, e verificare sia la durata sia il JSON finale prima di qualificare il run.

Eseguire i comandi dalla root. Scegliere nuovi tag per non sovrascrivere le evidenze.

```powershell
$e = 'D:/Storage/RedDragonEngine-Evidence/mandato36f'
$env:RDE_DDC_DIR = "$e/ddc"
$env:RED_DRAGON_M36_OUTPUT_ROOT = "$e/captures"
$env:VK_LAYER_PATH = "$env:LOCALAPPDATA/Temp/opencode/mandato36c/VulkanSDK/Bin"
$env:RDE_VK_VALIDATION = '1'
$env:VK_LAYER_VALIDATE_SYNC = '1'
$env:RDE_SKINNING = 'gpu'
cargo build --locked --release -p dragon_graphics_ultimate -p engine_runtime
$show = '.\target\release\dragon_graphics_ultimate.exe'
$game = '.\target\release\engine-runtime.exe'
$env:RDE_RTX_DYNAMIC_GEOMETRY = '1'
& $show --mandato36e-dynamic-rtx rtx-repro
& $show --mandato36d-motion motion-repro

uv run --no-project --offline --python 3.14 python tools/mandato36f/morph_fixture.py "$e/fixture-repro" --runtime-project
$env:RDE_SKIN_PROBE_RTX = '1'
& $show --mandato36-skin-aa --asset "$e/fixture-repro/morph.gltf" --tag gltf-morph-repro
Remove-Item Env:RDE_SKIN_PROBE_RTX

uv run --no-project --offline --python 3.14 python tools/mandato36f/crowd_sandbox.py "$e/CombatCrowd-repro" --capacity 50 --active 10
$p = "$e/CombatCrowd-repro"
$env:RDE_RUNTIME_RTX = '1'
$env:RDE_RUNTIME_ANIMATION_LOD = '1'
& $game --capture "$p/capture-view.json" "$e/sandbox-repro.png" "$p/Saved/main.scene.json"
Remove-Item Env:RDE_RUNTIME_RTX,Env:RDE_RTX_DYNAMIC_GEOMETRY

# Ripetere separatamente tre volte per variante, senza validation:
Remove-Item Env:RDE_VK_VALIDATION,Env:VK_LAYER_VALIDATE_SYNC
$env:RED_DRAGON_M36_OUTPUT_ROOT = "$e/crowd-repro"
$env:RDE_SKIN_BENCH = '{"instances":500,"frames":180,"width":1920,"height":1080,"phase_buckets":12}'
& $show --mandato36-skin-aa --asset assets/characters/remy/Remy.glb --animation 'assets/characters/remy/Fast Run.fbx' --tag bench-500-cohorts-r1
# Confronto: togliere phase_buckets per il full quality oppure sostituirlo con "lod_strides":[1,2,4,8].
uv run --no-project --offline --python 3.14 python tools/mandato36f/summarize.py crowd "$e/crowd-repro" "$e/crowd-repro.csv"

# Soak studio Raster: 30 minuti dopo warm-up, alternanza backend e slot ogni 5 minuti.
$env:RDE_VK_VALIDATION = '1'
$env:VK_LAYER_VALIDATE_SYNC = '1'
$env:RDE_SKIN_BENCH = '{"instances":50,"frames":180,"width":1920,"height":1080,"soak_seconds":1800}'
& $show --mandato36-skin-aa --asset assets/characters/remy/Remy.glb --animation 'assets/characters/remy/Fast Run.fbx' --tag raster-soak-repro
if ($LASTEXITCODE) { throw "Il processo del soak è terminato con codice $LASTEXITCODE" }
uv run --no-project --offline --python 3.14 python tools/mandato36f/summarize.py soak "$e/crowd-repro/raster-soak-repro" "$e/soak-repro.json"
if ($LASTEXITCODE) { throw "Riepilogo soak non disponibile" }
$soak = Get-Content "$e/soak-repro.json" -Raw | ConvertFrom-Json
if (!$soak.completed -or $soak.measured_elapsed_s -lt 1800) { throw "Soak incompleto" }
Remove-Item Env:RDE_SKIN_BENCH

cargo test --locked --workspace -- --test-threads=1
$env:VK_INSTANCE_LAYERS = 'VK_LAYER_KHRONOS_validation'
cargo test --locked -p engine_render --lib -- --ignored --test-threads=1 --nocapture
$assetTests = cargo test --locked -p engine_assets --lib --no-run --message-format=json |
  ForEach-Object {
    if ($_ -match '"executable"\s*:\s*"') {
      $artifact = $_ | ConvertFrom-Json
      if ($artifact.target.name -eq 'engine_assets' -and $artifact.profile.test) { $artifact.executable }
    }
  }
Push-Location $e
try { & $assetTests dragonvault } finally { Pop-Location }
git log --oneline d553eb8..HEAD
```

[Rapporto tecnico](MANDATO_36F_TECHNICAL_REPORT.md) · [Indice](benchmarks/mandato36f/README.md) · [Issue residue](MANDATO_36_SERIES_SUMMARY.md#issue-residue).

### Commit di codice

- `bef66b6`: normali affini e fallback RTX coerente.
- `2206673`: import e sampling esatto dei track glTF.
- `22be614`: timestamp RTX separati e prove secondarie live.
- `904585c`: morph standalone, Animation LOD, coorti, sandbox e soak.
- `0422792`: secondo set di influenze, input compute condivisi, motion e normal mapping verificati.
- `8d20a06`: default morph, delta coerenti con l'import, output `.emesh` e slider preview PIE collegati.
- `c3f92ec`: riferimento camera-only nel resolve, pausa/step della preview e configurazione crowd nell'export.
