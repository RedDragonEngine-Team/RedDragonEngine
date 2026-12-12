# Audit del rendering | Dal contenuto al pixel

## Regressioni e falsi positivi individuati

1. Il soggiorno M41 appariva quasi nero. Il GLB contiene una sfera ambientale con estremi intorno a ±1000. Inquadrare l'AABB complessiva posizionava la camera fuori dall'interno. La baseline originale è conservata in baseline. La variante controlled usa lo stesso renderer M41 con CineCameraActor0, trasformazioni di nodo e due riempimenti. Solo questa seconda coppia è utile per il confronto del renderer.
2. Una texture di storia floating point da sola non preservava la radiometria. Lo shader applicava già la curva di uscita prima di scrivere nel target del formato swapchain. In M42 la selezione delle pipeline è legata al render pass compatibile.
3. Il vecchio riflesso sommava nuovamente luce già presente. I dati della superficie ora separano la componente ambientale da sostituire. I risultati restano limitati alle superfici visibili.
4. Le misure basate sul reciproco dei millisecondi GPU sovrastimavano il ritmo dell'applicazione. Le due serie restano separate. Un timestamp quasi nullo su un pass disattivo misura l'intervallo fra marker.
5. Con un EXR reale l'inizializzazione anticipata del backend RTX ha provocato un access violation 0xc0000005 in nvoglv64. Tracce preEnergy.log e traceEnv.log. L'upload differito in env_ibl.rs evita quel percorso in raster. La localizzazione del problema non stabilisce la causa nel driver.

## Percorso verificato

In crates/engine_render/src/vulkan, render_frame.rs sceglie la risoluzione interna, prepara uniform e pipeline, registra il pass di scena, i pass compute e la ricostruzione. raster_resolve.rs possiede target, descrittori e ping-pong. shaders.rs alimenta le superfici. live_passes.rs e reflections.rs collegano la traccia SSR. raster_resolve.wgsl ricostruisce, compone e trasforma l'uscita. screenshot.rs copia la scena su richiesta. Il livello UI segue il resolve.

La firma del frame rappresenta i pass dichiarati. Non certifica tutte le dipendenze, i formati fisici o le scritture. Le risorse MRT sono create dal backend. Verificare sempre anche i flag di esecuzione, i timestamp, le ablazioni e i buffer esportati. Lo zero negli oggetti visibili può dipendere dagli slot indiretti. I percorsi legacy, offscreen e RTX richiedono controlli distinti.

## Riproduzione minima

In PowerShell dal worktree, con asset disponibili su D e variabili di scena pulite, scegliere una cartella nuova per ogni prova. Gli indici delle scene partono da zero.

```powershell
$env:CARGO_TARGET_DIR='D:\rde-m42-target'
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:RDE_OUTPUT='D:\rde-m42-evidence\repeat01'
$env:RDE_SCENES='0'
$env:RDE_WIDTH='1920'
$env:RDE_FRAMES='120'
$env:RDE_EXR='1'
cargo run --locked -p engine_cli --example dragon_graphics_production_showcase -- --baseline
```

Per le varianti impostare separatamente RDE_NO_SSR, RDE_NO_BOUNCE, RDE_RTX, RDE_LOOKDEV. Anche il valore 0 abilita i flag controllati per presenza. Rimuoverli per disattivarli. RDE_SEQUENCE=600 registra RGBA contigui. RDE_SCENES=7,8 e RDE_REFERENCE=1 selezionano i test radiometrici. RDE_SOAK_SECONDS=1800 seleziona il ciclo lungo. L'opzione legacy --extended non fa parte delle prove riportate.
