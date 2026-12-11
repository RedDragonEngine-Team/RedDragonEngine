# Mandato 37 — Handoff

Si lavora su `main` per l'istruzione esplicita all'inizio del mandato. Base effettiva `d73de96`, merge di `mandato-36f` a `db2c3a2`, che include il checkpoint richiesto `12fb4af`. Modifiche e commit locali; nessun push. Asset sorgente `C:\Users\Michele\Desktop\Asset 2`; evidenze e scene con contenuti privati in `D:/Storage/RedDragonEngine-Evidence/mandato37/`.

## Fase A — Dipendenze consolidate

Il formato `.emesh`, il packager, il renderer statico e lo Static Mesh Editor rimangono i punti d'ingresso. `ClusterHierarchy` crea una gerarchia di copertura geometrica esatta, separata dalle LOD di mesh. Il cooker esegue l'ordinamento spaziale solo per primitive statiche opache e non riscrive gli asset. Non cambia le normali dello skinning né abilita il riuso skin su tutti gli asset.

WS00: il kernel legge una sola volta i pesi per vertice e li condivide fra posa attuale e precedente. A 250 Remy, mediana da 67,76 a 76,00 FPS in tre repliche appaiate; le prove di continuità motion/RTX passano. Il commit non abilita la cache sorgente dello skinning di default.

## Fasi B–D — Percorso collegato

Le pagine di indici sono leggibili individualmente; il runtime attuale le riassembla integralmente all'apertura. La selezione gerarchica avviene **sulla CPU** nel normale pass di colore, e riusa i buffer Vulkan e i draw indicizzati esistenti. Non è una selezione GPU e non ha fallback di residency, semplificazione o streaming per pagina.

Prossima dipendenza: rappresentare un cut gerarchico GPU sopra lo stesso metadata, con capacità di output limitata e fallback al draw intero di LOD0. Verificare parità CPU/GPU del cut conservativo prima di aggiungere LOD approssimate o richieste di pagina. Poi connettere lettura asincrona e staging esistenti alla residency, senza sostituire la strada legacy.

## Issue residue

1. **WS05/09 — Cut e draw indiretti:** riprodurre il cut conservativo in compute, generare comandi senza readback obbligatorio e ripiegare sul range intero se l'arena di comandi esaurisce la capacità. Misurare la frammentazione dei draw a piccolo carico prima di scegliere il preset.
2. **WS03/04/12 — Proxy:** semplificare gruppi con bordi bloccati, identificare seam/material pairing ed esporre errore in metri e pixel. Verificare continuità fra livelli e mantenere il fallback per alpha e geometrie sottili.
3. **WS06–08/11 — Residency:** legare indici e dipendenze dei vertici a pagine, proteggere i livelli base, collegare worker, staging, budget e ritiro a fence. Testare teletrasporto, pagina corrotta, memoria insufficiente e rimozione zona.
4. **WS13–18 — Qualifica:** verificare l'authoring e i package da editor/PIE, preparare sequenze ripetibili e aggiungere tracce FPS/percentili e budget simulati. Il soak Raster si è fermato a 24 min senza marker o PNG finale, a causa non identificata. Usare il nuovo diagnostico di interruzione per riprendere la qualifica; separare i risultati su hardware fisico.

## Riproduzione

```powershell
$e = 'D:/Storage/RedDragonEngine-Evidence/mandato37'
$assets = "$HOME/Desktop/Asset 2"
New-Item -ItemType Directory -Force $e | Out-Null
$env:RDE_DDC_DIR = "$e/ddc"
uv run --no-project --offline --python 3.14 python tools/mandato36b/asset_inventory.py `
  --include-gltf --root "Asset2=$assets" --output "$e/inventory-repro.json"
cargo build --locked --release -p engine_cli -p engine_runtime
$p = "$e/rock-repro"
.\target\release\engine-cli.exe dragon-geometry `
  "$assets/desert_western_cluster_rock_medium_05_uldubik_raw.glb" $p --leaf-triangles 128
$env:VK_LAYER_PATH = "$env:LOCALAPPDATA/Temp/opencode/mandato36c/VulkanSDK/Bin"
$env:RDE_VK_VALIDATION = '1'
$env:VK_LAYER_VALIDATE_SYNC = '1'
.\target\release\engine-runtime.exe --capture "$p/capture-view.json" "$e/rock-repro.png" "$p/game.scene.json"
$env:RDE_DRAGON_GEOMETRY = '0'
.\target\release\engine-runtime.exe --capture "$p/capture-view.json" "$e/rock-traditional-repro.png" "$p/game.scene.json"
Remove-Item Env:RDE_DRAGON_GEOMETRY
uv run --no-project --offline --python 3.14 python tools/mandato37/instance_stress.py $p --instances 64 --spacing 8
.\target\release\engine-runtime.exe --capture "$p/capture-view.json" "$e/stress64-repro.png" "$p/game.stress-64.scene.json"
# Soak a camera fissa: estendere il timeout del runner oltre 30 minuti.
$view = Get-Content "$p/capture-view.json" -Raw | ConvertFrom-Json
$view | Add-Member -NotePropertyName soak_seconds -NotePropertyValue 1800
$view | ConvertTo-Json | Set-Content "$e/soak-view-repro.json"
.\target\release\engine-runtime.exe --capture "$e/soak-view-repro.json" "$e/soak-repro.png" `
  "$p/game.stress-64.scene.json" *> "$e/soak-repro.log"
# Richiedere esito zero, riga SOAK con finished=true ed elapsed_s >= 1800, PNG e log Vulkan.
cargo test --locked --workspace -- --test-threads=1
```

[Rapporto](MANDATO_37_TECHNICAL_REPORT.md) · [Architettura](DRAGON_GEOMETRY_ARCHITECTURE.md) · [Formato](DRAGON_GEOMETRY_FORMAT.md) · [Editor](DRAGON_GEOMETRY_EDITOR_GUIDE.md)
