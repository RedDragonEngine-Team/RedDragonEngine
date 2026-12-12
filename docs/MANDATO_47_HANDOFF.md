# Consegna parziale e isolamento

Branch feature/mandato-47-unified-light-transport su D:\RedDragonEngine-M42. La catena verificata è cd0dcb7 → 78d4f47 → 77d87de. Il nome del precedente branch non risultava nei riferimenti locali. Partenza da detached HEAD pulito. Nessun merge, push o reset.

## Riproduzione

Usare PowerShell nel worktree grafico con CARGO_TARGET_DIR impostata a D:\rde-m42-target. Compilare con cargo build --release -p engine_cli --example dragon_graphics_production_showcase. Impostare RDE_OUTPUT a una cartella nuova in D:\rde-m47-evidence, RDE_FRAMES=60 e RDE_SCENES=0,1,2,16,18,19,20. Gli indici partono da zero, la scena 02 corrisponde a 2 e la 03 a 1. Avviare D:\rde-m42-target\release\examples\dragon_graphics_production_showcase.exe.

Varianti indipendenti tramite presenza di RDE_RTX, RDE_HALF_GI, RDE_VSM, RDE_FULL_DISPERSION e valori RDE_GI_QUALITY=Ultra, RDE_LIGHT_COUNT=8192, RDE_ABBE=56. Rimuovere i flag fra le campagne. Per la validazione impostare VK_LAYER_PATH a D:\rde-m42-evidence\vvl e RDE_VK_VALIDATION=1. Per i tempi senza validazione rimuovere entrambe. I due script tools/mandato47_*.py accettano la radice delle evidenze e i nomi delle campagne.

## Integrazione futura

Confrontare prima render_frame.rs e la firma del grafo con le modifiche parallele. Tenere insieme gli aggiornamenti di SceneUniforms Rust e WGSL. Verificare i consumatori dei dati serializzati e delle strutture pubbliche inizializzate con letterali. Il campo updated_probe_count ha default serde. Il parametro OpticalAbbe sfrutta un nodo scalare del grafo materiali. Il controllo VSM è di sessione. Coordinare le modifiche a Dragon Graphics Studio con Michele. Nessun nuovo SDK nel repository.

## Indice delle prove

La galleria locale INDICE_M47.html offre un confronto A/B. Rigenerarla con python tools/mandato47_gallery.py D:\rde-m47-evidence. Nessuna copia dei PNG è inclusa in Git. Le prove clusterN e cityN sono in debug con layer attive, le prove final_* in release senza layer. Le cartelle lightsN contengono tentativi esclusi con errore di validazione. Non usarle come dati di accettazione.
