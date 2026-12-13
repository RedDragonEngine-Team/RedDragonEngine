# M52-BIS | Controlli di integrità

Eseguire da PowerShell nella radice del motore. I programmi di analisi scrivono
solo negli output specificati. Il manifest delle prove vive nel progetto.
Servono Python con NumPy e imageio-ffmpeg, Blender per il confronto indipendente
e il pacchetto Python blake3 per l'inventario della build.

```powershell
$game = 'projects/MetallariVsTruzzi'
$matrix = "$game/Tests/m52bis_motion.json"
$out = 'D:/rde-m52bis-evidence'
$models = (Get-Content $matrix -Raw | ConvertFrom-Json).models |
    ForEach-Object { Join-Path "$game/Tests" $_ }
python tools/m52bis/audit_skin.py --out "$out/skin_global.json" $models
& 'C:/Program Files/Blender Foundation/Blender 5.3/blender.exe' --background --factory-startup --python-exit-code 1 --python tools/m52bis/blender_rest.py -- $matrix "$out/blender.json"
foreach ($passes in 0,2,5) {
    $env:RDE_AUDIT_SMOOTH_PASSES = "$passes"
    cargo run --release -p engine_assets --example inspect_motion -- $matrix "$out/smooth$passes.json"
    if ($LASTEXITCODE) { throw 'Importazione fallita' }
    python "$game/Tests/check_m52bis_motion.py" "$out/smooth$passes.json"
    if ($LASTEXITCODE) { throw 'Regressione' }
}
Remove-Item Env:RDE_AUDIT_SMOOTH_PASSES
```

Per ciascuna clip il campo peak_edges_lbs_dqs riporta il massimo per posa
su 25 campioni equispaziati. Il conteggio considera ogni lato di triangolo
lungo almeno 0,1 mm nella mesh a riposo e fuori dal rapporto 0,35–2,35
dopo lo skinning. Un lato condiviso può comparire più volte. La misura
comprende compressione e allungamento e precede la correzione IK in gioco.
Il confronto dei pesi usa lo stesso insieme di campioni per le tre varianti.

Per una verifica video eseguire capture.py indicando la directory della
standalone, la directory di output, un nome nuovo, la sequenza di comandi e
--frames. Le riprese usano un passo di 1/30 s e registrano ogni fotogramma.
Il comando compare.py riceve due MP4 e il percorso di un nuovo MP4. Richiede
i file di log, inquadratura e input con gli stessi nomi base delle riprese.
Prima metà dello schermo per M52, seconda per la nuova build. La sequenza
normale è seguita dalla stessa scena a un quarto della velocità.

## Ispezione delle pose della standalone

Aggiungere --trace a capture.py. Il runtime scrive una riga MOTION per
fotogramma nel log. Eseguire python tools/m52bis/inspect_capture.py
sul percorso del video MP4 ottenuto e aprire il file HTML adiacente.
Tenere il filmato e il lettore nella stessa directory. Il file contacts.json
riporta il massimo spostamento orizzontale dalla prima posizione di ogni
intervallo di blocco. Gli intervalli terminano anche quando il vincolo
cambia o lo stato viene sostituito. Le fasi prive di blocco non sono
misurate e non equivalgono a scivolamento zero. La proiezione usa 1920 × 1080.
