# Mandato 36-B — Audit iniziale e baseline Michele

Riferimento: `2e6e03d76516b5935debcb001058e67f72b4bd40`. `git fetch origin` riuscito sul repository RedDragonEngine-Team/RedDragonEngine; `HEAD...origin/main` = `0 0`. Branch di lavoro locale: `mandato-36b`. Prima del lavoro erano presenti `Exports/`, `Saved/DragonVault/`, `assets/textures/` e `docs/benchmarks/mandato31/screenshots/screenshots.7z` non tracciati. Nessun `AGENTS.md` nel tree tracciato.

## Workstation e storage

| Voce | Misura |
|---|---|
| OS / CPU / RAM | Windows 10 Pro build 19045; Ryzen 9 9900X, 12 core / 24 thread; 63,56 GiB fisici visibili |
| GPU | RTX 5060 Ti, 16.311 MiB; NVIDIA 621.47, Vulkan 1.4.357 |
| PCIe / BAR | NVIDIA SMI: massimo GPU Gen 5 ×16, campione a riposo Gen 1 ×8; BAR1 totale 16.384 MiB. Non misurato il link sotto carico; BAR1 è la misura disponibile, lo stato firmware ReBAR non è stato interrogato direttamente. |
| Feature Vulkan fisiche | `rayQuery`, `rayTracingPipeline`, `accelerationStructure`, `meshShader`, `sparseBinding`, `sparseResidencyImage2D`, `descriptorIndexing`, `bufferDeviceAddress`, `cooperativeMatrix` = `true`. Presenti `VK_KHR_cooperative_matrix` e `VK_NV_cooperative_matrix`. Questa è una misura del driver, distinta dal percorso abilitato dall'engine. |
| Strumenti | Rust/Cargo 1.100.1 x86_64-pc-windows-msvc, Visual Studio Community 18, CMake, `vulkaninfo`; Cargo ha compilato e linkato Release, WGSL → SPIR-V via Naga. Nessuna `VK_LAYER_KHRONOS_validation` enumerata; `VULKAN_SDK`, `glslc`, `glslangValidator` e Blender non rilevati nell'ambiente. |
| Upscaling | TSR è presente nel codice e nella demo M35; DLSS/DLAA/FSR non verificati localmente come integrazioni eseguibili. |
| Dischi prima dei test | C: 738,5 GiB liberi; D: 643,1 GiB. `target/debug`: 49,33 GiB; `target/release`: 6,78 GiB. Sottodirectory `Saved/DDC`: circa 3,7 GiB, in prevalenza texture. |

Al riferimento `2e6e03d`, i percorsi di cache sono sparsi fra `Saved/DDC` e directory definite dai singoli caller. La modifica M36-B introduce `RDE_DDC_DIR` per il DDC runtime predefinito (bundle, immagini glTF, HDRI, texture Vulkan, shader Raster e cache pipeline), lasciando `Saved/DDC` quando la variabile è assente. `CARGO_TARGET_DIR`, `TEMP`/`TMP` e `RED_DRAGON_M36_OUTPUT_ROOT` configurano rispettivamente Cargo, file temporanei e output del laboratorio M36. La pubblicazione di `.epak`, `.etex`, SPIR-V, cache pipeline e conversioni glTF scrive su un file temporaneo adiacente e poi rinomina. Cache esplicite di progetto, eviction, recupero dopo interruzione elettrica e altri percorsi restano aperti. Nessuna cache è stata svuotata.

## Inventario iniziale

| Root | File GLB | Evidenza strutturale rappresentativa |
|---|---:|---|
| Ambienti | 2 | Un asset da 999.999 triangoli e un edificio da 17.981, conteggiati per primitive uniche. L'uso interno/esterno è inferito dal titolo, da verificare visivamente. |
| Armi | 3 | Prop statici da 63k–143k triangoli. Nessuno skin o animazione nei metadati. |
| Personaggi | 4 | Striker: uno skin da 115 joint; due altri GLB presentano `BLEND` e uno anche `MASK`. La semantica dei materiali trasparenti richiede ispezione visiva. |
| Veicoli | 6 | Kimera: uno skin da 45 joint; quattro veicoli dichiarano materiali `BLEND`. Interni, vetri e parti mobili richiedono verifica. |
| **Totale** | **15** | **450.050.336 byte**, nessun duplicato SHA-256, nessun errore di lettura dei metadati. Zero morph target e zero animazioni dichiarati. |

Il [tool d'inventario](../tools/mandato36b/asset_inventory.py) produce un manifest fuori dalle root sorgenti con alias, percorsi relativi, SHA-256 e struttura GLB. Il tool riporta le URI esterne come dipendenze dichiarate. Le licenze restano sconosciute e la ridistribuzione non è verificata. Il corpus locale non offre clip esterne, rig facciali dimostrati o morph; per questi casi servono fixture distinte.

Complemento: `engine-cli scan-assets` ha classificato 10 GLB `Valid`, 4 `ValidWithWarnings` per parità shader parziale di `KHR_materials_specular`, 1 `Damaged`. Quest'ultimo (`scifi_girl_v.01.glb`) ha un container leggibile ma richiede `KHR_materials_pbrSpecularGlossiness`, rifiutata dal parser attuale. Dopo la correzione lo scanner lo classifica `Incompatible`; il materiale resta non importabile. Texture 4K rilevate nella drawing room e in due prop; nessuna 8K rilevata nei GLB aperti dallo scanner. Il log CLI e il manifest SHA integrano misure diverse: il secondo conta anche la geometria dichiarata dal GLB non supportato. I report integrali restano nell'area locale delle evidenze.

## Baseline ripetibile

| Workload | Riferimento `2e6e03d` | Dopo |
|---|---|---|
| Vulkan Raster AA, 1440×860 | Native/FXAA/TAA, 24 frame dinamici TAA, crop 2×/4×/8×; nessun frame vuoto/corrotto; SSIM medio inter-frame 0,99071 (senza compensazione del movimento) | Cache spostata: cold e warm, entrambi 24 frame senza vuoti/corrotti; Native/FXAA statici identici byte per byte, SSIM medio TAA ancora 0,99071. Frame TAA non tutti byte-identici. |
| Character Raster TAA | Remy + `Fast Run.fbx`: 24/24 capture con 5 draw skinnate e 2 reattive, skinning CPU. Un massimo di 2,14 m sulle scarpe richiede analisi della posa/traslazione radice; la cattura non è un test di qualità anatomica. | Da ripetere dopo modifiche allo skinning |
| Altre fixture animate | `ZombieWalk.glb` non conserva mesh skinnate per questa prova; Striker ha mesh skinnate ma nessuna clip compatibile. | Aperto |
| Interior / Character / Village Raster e RTX Balanced | Matrice M35 ripetuta con copie temporanee dei quattro GLB locali elencati sotto. A 1080p (media GPU Raster / RTX Balanced): interior **0,493 / 2,549 ms**, character **0,578 / 4,122 ms**, exterior **0,615 / 2,871 ms**. Flag contaminato su interior. | Da ripetere su scene identiche a seguito di modifiche al rendering |
| Animazione e skinning CPU | `engine-cli bench-anim`: sintetico, 1.000 personaggi × 24 ossa; pose 1,107 ms, LBS 1,790 ms, DQS 3,954 ms, Two-Bone IK 0,015 ms. | Da ripetere con lo stesso harness alle modifiche CPU |
| Path Tracer Reference | Scena di calibrazione M35, CPU BVH, 512×512: 64 SPP in 4,67 s; 1024 SPP in 53,03 s; 0 NaN e 0 fireflies riportati. | Da ripetere dopo modifiche al path tracer |
| Caricamento scene | Tempi di import e allestimento dai manifest M35: interior 394 ms, exterior 310 ms, character 1.608 ms; singolo run, nessun percentile. | Aperto: misurare cold/warm separatamente |
| Streaming texture / startup editor | Nessuna misura dedicata. | Aperto |
| DragonVault fuori repo | 6 passati, 3 falliti (`101`), a fronte di 9 passati dentro il repo | 13 passati, 0 falliti con discovery corretta; 70 test complessivi `engine_assets` |

Il run AA è su swapchain Vulkan, senza Khronos validation. I tempi di screenshot includono presentazione/cattura e non sono tempi GPU steady-state. Per riprodurre dalla root del repository:

```powershell
$assetRoot = "$HOME/Desktop/Asset"
$evidence = "$env:LOCALAPPDATA/Temp/opencode/mandato36b"
uv run --no-project --offline --python 3.14 python tools/mandato36b/asset_inventory.py `
  --root "Ambienti=$assetRoot/Ambienti" --root "Armi=$assetRoot/Armi" `
  --root "Personaggi=$assetRoot/Personaggi" --root "Veicoli=$assetRoot/Veicoli" `
  --output "$evidence/asset-inventory.json"
cargo build --locked --release -p dragon_graphics_ultimate
$env:RED_DRAGON_M36_OUTPUT_ROOT = "$evidence/captures"
& target/release/dragon_graphics_ultimate.exe --mandato36-aa --tag baseline-raster
& target/release/dragon_graphics_ultimate.exe --mandato36-skin-aa `
  --asset assets/characters/remy/Remy.glb --animation 'assets/characters/remy/Fast Run.fbx' `
  --tag baseline-remy
cargo test --locked -p engine_assets
cargo build --locked --release -p engine_cli
foreach ($category in 'Ambienti', 'Armi', 'Personaggi', 'Veicoli') {
  & target/release/engine-cli.exe scan-assets --dir "$assetRoot/$category" --out "$evidence/scan-$category.json"
}
& target/release/engine-cli.exe bench-anim
```

DDC dopo la modifica: `RDE_DDC_DIR` verso una cartella locale dedicata ha ricevuto 22 `.spv` e una cache pipeline; il runner AA è passato al primo e secondo avvio. Una terza prova con cache pipeline troncata a 3 byte in una nuova cartella di test ha completato il run e ripubblicato una cache valida da 709.659 byte. Log e catture sotto `captures/ddc-m36b-{cold,warm,recovery}` nell'area evidenze. La prova di scrittura atomica in `engine_core` verifica anche che un errore del producer lasci il file precedente integro.

Il runner legacy `--mandato35 postopt` richiede nomi fissi. Il run locale ha usato la seguente mappa di **copie nella directory temporanea**, senza rinominare gli originali. L'exterior è un edificio brutalista e la scena character presenta personaggi statici; i due workload non sono repliche di Village e dell'asset caratteri M35.

| Asset locale | Nome copia legacy | Triangoli unici del modello |
|---|---|---:|
| `Ambienti/the_great_drawing_room.glb` | `modernlivingroom.glb` | 999.999 |
| `Ambienti/brutalist_building.glb` | `Cozy Stone Village House.glb` | 17.981 |
| `Personaggi/character_type_male_police.glb` | `fsb_operator.glb` | 23.507 |
| `Personaggi/sci-fi_soldier__futuristic_combat_trooper.glb` | `base_mesh.glb` | 30.757 |

Per replicare: avviare da una cartella di evidenze dedicata il binario Release del riferimento con `--mandato35 postopt --tag m36b-5060ti-2e6e03d-local --user-assets-dir <directory-copie>`. Per il path tracer, stesso CWD e `--mandato35 pathtracer --user-assets-dir <asset-root>`; l'harness scrive a percorsi fissi `PathTracer` e `VisualComparison`. Il run ha usato il binario pre-modifiche archiviato in `baseline-2e6e03d.exe` con SHA-256 `0BB9C81F3F3C0491E527F507A315A5C0C1B4F2DBA410661356CF64AAE9DFB2DA`.

Per il confronto DragonVault fuori repo: ricavare il binario `engine_assets` da `cargo test --locked -p engine_assets --lib --no-run --message-format=json`, cambiare CWD a una directory temporanea esterna e passare il filtro `dragonvault` direttamente all'eseguibile. I log baseline e post-fix sono rispettivamente `dragonvault-before-outside.log` e `dragonvault-after-outside.log` nella directory locale di evidenze.

La causa comune dei tre fallimenti è che il catalogo base (286 voci) si cercava solo nel CWD o due livelli sopra. Rimanevano 348 voci del pack e 930 procedurali, per 1.278 invece di 1.564. «O(1)» era il messaggio di un'asserzione sulla presenza di `rde.official.vfx.celestial_wave`; il test non misurava la latenza. Il fix aggiunge la ricerca vicino all'eseguibile e il fallback del checkout; round-trip binario, input non validi, scritture ripetute, thumbnail e catalogo reale sono verifiche indipendenti. Il benchmark lookup resta nel CLI DragonVault.
