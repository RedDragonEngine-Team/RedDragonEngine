# Mandato 20 · Rapporto di avanzamento

Prima tranche basata su `c6cc54783c4a8894ab0f2830907143d3a5e4003c`, verificato sul ramo remoto `main` prima delle modifiche. I requisiti del mandato rimangono aperti. La [matrice](MANDATO_20_TRACEABILITY.md) indica lo stato di ciascuno degli 80 requisiti.

## Audit iniziale

| Area | Capacità operative | Limite rilevato |
|---|---|---|
| Graph e runtime | `engine_scripting/src/lib.rs` serializza graph, variabili e sottografi. `runtime.rs` esegue eventi, timer e flussi. | `BlueprintLibrary` indicizza per nome. La gestione completa di istanze, proprietà persistenti e dipendenze resta aperta. |
| Compiler | `BlueprintGraph::compile` controlla riferimenti a funzioni, macro, dispatcher e variabili. `vm.rs` e `rust_nodes/` hanno test separati. | La produzione usa l’interprete JSON. Mancano nella pipeline effettiva controlli completi per tipi, cicli e dipendenze. |
| Host | `engine_editor/src/app/pie_loop.rs` ed `engine_runtime/src/main.rs` chiamano `tick_all`. Standalone carica `game.blueprints.json`. | PIE inoltra eventi di danno, VFX e overlap senza percorso equivalente rilevato in standalone. `engine_editor/src/packager.rs` esporta anche graph con errori di compilazione. |
| Editor | Canvas con pan, zoom, selezione, commenti, reroute, minimappa e palette filtrata per tipo e direzione. Highlight alimentato da `last_executed`. | Copertura completa di Inspector, ricerca per capability, stepping, watch per istanza e heatmap da realizzare o verificare. |
| Reflection e plugin | `engine_core/src/reflection.rs` e MCP `engine.reflection_schema` espongono classi, hook e azioni. Entrambi gli host sincronizzano gli schemi dei plugin. | Il validatore MCP costruisce un registro Blueprint vuoto. Il debugger e il registro estensibile di `blueprint_ext.rs` sono separati dall’esecuzione di produzione. |
| Gameplay e asset | `engine_gameplay` contiene GAS, inventario, interazioni, quest e dialoghi. DragonVault, DragonFX e DragonUI hanno implementazioni native. | Copertura Blueprint ed equivalenza tra host da verificare. Alcune query di `engine_scripting/src/trace.rs` scandiscono il world direttamente anziché usare la fisica nativa. |
| AI e sicurezza | MCP dispone di operazioni di authoring. L’interprete limita la profondità e i passi di singole valutazioni. | Le modifiche live e il trigger possono agire direttamente. Approvazione transazionale, livelli di fiducia e limiti aggregati restano aperti. |

Il formato JSON e il runtime esistente restano il punto di integrazione di questa tranche. Una futura IR comune va valutata a partire dalle semantiche di eventi, controllo di flusso ed effetti collaterali effettivamente supportate. Le due rappresentazioni Rust esistenti richiedono misure e test di equivalenza prima di collegarle alla produzione. La valutazione del linguaggio testuale embedded è ancora aperta.

## Interventi verificati

- **Runtime.** Le scadenze di `Delay` vengono rimosse prima di eseguire le continuazioni. Due delay che scadono insieme possono riattivarsi per il tick successivo. Sostituire il nodo con un tipo diverso annulla la continuazione. I due test in `engine_scripting/src/runtime.rs` invocano `execute_event`, il percorso condiviso dai due host.
- **Compilazione.** `BlueprintGraph::compile` invalida gli indici runtime. Le modifiche ai nodi che lasciano invariato il numero di nodi e link vengono quindi rilevate dall’interprete al prossimo evento.
- **Editor.** Undo e redo ripristinano il graph di origine attraverso i cambi di scheda. Sono incluse le modifiche strutturali ai sottografi e la disposizione automatica. Le regressioni sono in `engine_editor/src/blueprint_editor/mod.rs`.
- **CLI.** `bp-validate-file` compila in memoria il graph principale, le funzioni, le macro e gli event graph con il compilatore esistente. Emette un report JSON versione 1 e termina con errore se uno dei graph riporta `CompileStatus::Error`. Il file sorgente rimane intatto. Il test copre un errore in un sottografo con root valido.
- **Esportazione.** `engine_editor/src/packager.rs` usa lo stesso percorso di compilazione gerarchica della CLI. Se l’inclusione dei Blueprint è attiva, gli errori interrompono l’export prima che venga pulita o creata la destinazione. Il log riporta il percorso del graph con errore. I warning rimangono informativi.

Non è richiesta una migrazione del formato Blueprint per queste modifiche.

## Uso della validazione offline

```powershell
cargo run --offline -p engine_cli --bin engine-cli -- bp-validate-file path/to/graph.json
```

Il comando accetta un singolo `BlueprintGraph` in JSON. Ogni elemento di `graphs` contiene il percorso nel graph e il risultato del compilatore. Un percorso vuoto identifica il graph principale. I warning del compilatore riportano eventuali riparazioni effettuate sulla copia in memoria. Questa verifica copre la compilazione corrente e va integrata con prove di esecuzione per validare i comportamenti di gameplay.

## Verifiche e misure

- `cargo test --offline -p engine_scripting --lib` è passato con 33 test, dai 31 della baseline.
- `cargo test --offline -p engine_cli blueprint_file` è passato.
- La prima esecuzione di `cargo test --offline --workspace` ha registrato 562 test passati, incluse le prime due regressioni dell’editor. Questa esecuzione precede le ultime modifiche alla storia tra asset e all’invalidazione degli indici.
- `cargo test --offline -p engine_editor blueprint_editor::tests` è passato con tutte e tre le regressioni. Il test mirato `recompiling_reindexes_entry_nodes_after_same_size_edits` è passato.
- La suite conclusiva `cargo test --offline --workspace` ha superato 565 test. La regressione di esportazione verifica che un sottografo con errore lasci intatto un pacchetto già presente anche con l’opzione di pulizia attiva.
- `cargo fmt --all -- --check` ha segnalato differenze preesistenti, fra cui `engine_ai/src/agent_tools.rs`. Il diff di questa tranche è stato controllato con `git diff --check`.
- `cargo check --offline -p engine_cli -p engine_editor -p engine_runtime --no-default-features` è passato.
- `cargo clippy --offline --workspace --all-targets` si è fermato su due istanze preesistenti di `clippy::approx_constant` in `engine_world/src/tiled_navmesh.rs`, alle righe 1029 e 1339.
- `cargo build --offline --workspace --release` è passato su uno snapshot intermedio della tranche. Smoke CLI sul prodotto release con exit code 0 per un file valido e 1 per un riferimento a una funzione mancante.
- I [dati esplorativi in JSON](MANDATO_20_BENCHMARK.json) riportano tre esecuzioni di `bench-bp` per ciascuno dei due eseguibili release. L’eseguibile già presente ha provenienza non verificata. Le misure riguardano l’IR tipizzato e le condizioni del confronto rimangono non controllate. L’interprete effettivo, la RAM, le allocazioni, i percentili e la reattività dell’editor rimangono da misurare.

## Eventi DragonFX tra PIE e standalone

Entrambi gli host inoltrano completamento e collisione al percorso comune di `BlueprintLibrary` dopo l’aggiornamento Niagara. Il filtro del completamento usa il tag, quello della collisione usa il nome del sistema. I nodi senza filtro ricevono una notifica per evento. I graph disabilitati vengono saltati. Il percorso mantiene lo stato pubblicato ai graph e il payload del hook Niagara.

La suite del workspace passa con 566 test, compresa la regressione su filtri, consegna singola, payload e graph disabilitati.

Il dispatch nativo condiviso in `engine_render/src/niagara/commands.rs` applica i comandi di `vfx.command`, `niagara.spawn_at_location`, `niagara.set_user_param` e `niagara.surface_impact`. Lo standalone registra i quattro hook prima di `BeginPlay` e consuma la coda nell’ordine di emissione prima dell’aggiornamento Niagara. L’editor mantiene l’ordine della coda di authoring esistente. Il test headless `begin_play_vfx_commands_reach_the_native_runtime_in_order` verifica che un graph con spawn e pausa crei un effetto nativo con posizione, scala e stato attesi.

PIE e standalone usano lo stesso aggiornamento degli attachment prima della simulazione Niagara. Lo standalone risolve i socket del personaggio giocabile dalla posa animata del frame e usa il transform dell’entità quando manca una posa o un socket compatibile. Le matrici globali vengono calcolate solo quando un effetto attivo richiede un socket del rig. Il test headless copre due pose successive e il fallback all’entità.

Editor e standalone caricano i sistemi Niagara nativi salvati in `Content/Particles/*.vfx.json`, usando gli envelope versionati generati dall’editor. Il packager copia la cartella quando è attiva l’inclusione degli asset del progetto. I nodi risolvono il sistema tramite il nome interno. File incompatibili o illeggibili producono un avviso e gli altri effetti restano disponibili. Il test di avvio verifica lo spawn di un sistema presente solo su disco, anche accanto a un file malformato.

Lo spawn accetta anche l’identificatore `asset_id` dell’envelope nativo. Il controller lo risolve prima di applicare il budget e i limiti di istanze, così nome e identificatore condividono la stessa quota. Il salvataggio dall’editor conserva identificatore e percorso originali di un sistema caricato. Il test di avvio usa un ID distinto dal nome interno del sistema.

La risoluzione degli asset dichiarativi del catalogo DragonVault, i socket animati su altri rig e le prove grafiche DragonFX negli host di gioco restano aperti.

La suite del workspace sul codice finale passa con 567 test. Un’esecuzione precedente aveva superato la soglia temporale del benchmark di culling in `engine_world/src/landscape_demos.rs`. Il benchmark è passato al riesame senza modifiche alla vegetazione.

## Controllo visivo del DragonFX Showcase

Lo Showcase distribuiva particelle con una nuvola comune anche su asset con geometrie differenti. Fendente, fascio, sfera e vortice ora usano profili distinti. Il fendente contiene le scintille nella fascia curva, mentre il vortice usa nastri a elica e i pennacchi conici sono rappresentati con particelle. Il launcher verifica la build incrementale prima di avviare l'eseguibile.

Il test geometrico e la cattura Vulkan release sono passati. Le immagini mostrano il [fendente](screenshots/mandato20-dragonfx-slash.png) e il [vortice](screenshots/mandato20-dragonfx-vortex.png) in isolamento. La demo riproduce le catture con `target/release/dragonfx-demo.exe --capture-demo target/mandato20-dragonfx-shapes`. La verifica visiva copre gli effetti segnalati e va estesa al catalogo completo.

### Verifica del catalogo ufficiale

L’inventario contiene 192 VFX, 30 skill con 46 fasi, 40 materiali e 24 moduli. Il test di catalogo controlla i riferimenti di ogni layer e fase. La build Release ha prodotto 278 schermate Vulkan, confrontate con l’elenco atteso senza file mancanti. I moduli sono stati verificati come dipendenze di layer e rimangono esclusi dalla cattura autonoma. Dieci tavole consentono il confronto delle forme nel primo frame di ogni anteprima. [Hero](screenshots/mandato20-dragonfx-catalog-hero.jpg), [skill](screenshots/mandato20-dragonfx-catalog-skills.jpg), [standard](screenshots/mandato20-dragonfx-catalog-standard.jpg).

Lo Showcase riproduce tutte le fasi delle skill nell’ordine dichiarato, usa il colore del materiale di layer dove presente e separa le sagome di fendente orizzontale, verticale, diagonale, incrociato e multiplo. Anelli, cilindri, spline e nubi hanno distribuzioni di particelle dedicate. L’anteprima del materiale mostra il campione sulla sfera senza aggiungere una nuvola generica.

La prima verifica evidenziava scie e teletrasporti simili. Le dieci tavole precedenti documentano quello stato iniziale.

### Direzione, spire e movimento

Il vertex shader normalizzava anche i dati delle particelle, alterando il numero che seleziona il trattamento di fuoco, nastri, fasci e scintille. Il pass Vulkan delle particelle conserva ora modalità, variante e fase e usa un identificatore distinto dal materiale ClearCoat. Lo Showcase disegna il fendente lungo un arco con una testa luminosa e una coda che si assottiglia. Le scintille seguono la stessa trasformazione. I colpi incrociati e multipli partono a intervalli distinti. I due asset Multi-Slash dichiarano la forma Arc anche nei rispettivi file DragonVault.

Tornado di fuoco e vento differiscono per sezione, numero di spire e particelle secondarie. Il vortice d'acqua usa nastri continui che si stringono verso l'alto. Otto scie usano traiettorie distinte. I teletrasporti in ingresso e in uscita hanno flussi opposti. Lo Showcase carica i layer con i rispettivi materiali e budget, applica i profili di qualità e libera le risorse quando termina una fase. Due skill sovrapposte possono avanzare e terminare in modo indipendente. Il manifest include 227 riferimenti a moduli richiesti da layer secondari, prima assenti dalle dipendenze di 178 VFX.

Il pannello Niagara dell'editor usa un simulatore isolato con l'asset attivo, proietta i triangoli dei batch alpha e additivi e permette di ruotare la vista. Playback, avanzamento di un frame e scrubbing usano la durata del sistema. Il test di regressione confronta i vertici prima e dopo un riavvolgimento e verifica l'aggiornamento dopo la disattivazione degli emettitori. Le maschere del riquadro egui approssimano l'aspetto dei frammenti. La scena Vulkan applica gli shader runtime.

Per riprodurre le sequenze, eseguire `target/release/dragonfx-demo.exe --capture-temporal target/dragonfx-temporale` con una directory di destinazione vuota. Si possono aggiungere uno o più ID del catalogo per limitare la cattura. L'indice JSON registra il tempo di ogni campione. Quattro campioni per fase permettono di confrontare direzione e dissolvenza. Rimangono da verificare la fedeltà dei moduli e delle curve di ogni asset, la rifrazione dei materiali e la parità visiva con un progetto esportato.

La verifica temporale comprende 1.112 fotogrammi di 192 VFX, 46 fasi di skill e 40 materiali. [Fendenti](screenshots/mandato20-dragonfx-fendenti.jpg) e [spirali](screenshots/mandato20-dragonfx-spirali.jpg).

## Tranche 2 — Sandbox, Debugger, Profiler, Schema, 100-Blueprint Pack, Playground & Benchmark

Basata su `5d6fb05` (branch `main`). Tutti i sistemi aggiunti operano sul runtime di produzione `engine_scripting::BlueprintGraph` senza duplicazioni né fallback fittizi.

### Interventi implementati e verificati
- **Sandbox, Trust Levels & Budget (§57, §70)** ([sandbox.rs](file:///d:/Storage/Project/Engine/crates/engine_scripting/src/sandbox.rs), [runtime.rs](file:///d:/Storage/Project/Engine/crates/engine_scripting/src/runtime.rs)): integrati `ScriptTrustLevel` (`EngineInternal`, `ProjectAuthor`, `ModSandbox`, `Untrusted`) ed `ExecutionBudget` direttamente in `BlueprintGraph::exec_from_pin`. I limiti di passi (`max_exec_steps`), wall-time (`max_wall_time_us`), mutazione del mondo (`allow_world_mutation`) e dispatch hook (`allow_hooks`) bloccano operazioni non consentite emettendo `SandboxViolation` strutturate.
- **Live Visual Debugger & Per-Node Profiler (§44, §45)** ([sandbox.rs](file:///d:/Storage/Project/Engine/crates/engine_scripting/src/sandbox.rs)): integrati `GraphDebuggerState` (breakpoint per nodo, pausa/ripresa, step singolo, history 64 step) e `GraphRuntimeProfiler` (chiamate, µs totali/max, `hotspots`, `heatmap_intensity`) direttamente nell'esecuzione runtime.
- **Persistenza per istanza & Networking Readiness (§58, §59)** ([lib.rs](file:///d:/Storage/Project/Engine/crates/engine_scripting/src/lib.rs), [sandbox.rs](file:///d:/Storage/Project/Engine/crates/engine_scripting/src/sandbox.rs)): aggiunti flag retrocompatibili `save_game`, `transient`, `read_only`, `ReplicationCondition` e `RpcMode` su `BlueprintVariable`, oltre a `capture_persistent_state()` / `restore_persistent_state()` versionati (`schema_version = 1`).
- **Schema Machine-Readable (§54)** ([schema.rs](file:///d:/Storage/Project/Engine/crates/engine_scripting/src/schema.rs), [BLUEPRINT_SCHEMA_V1.json](BLUEPRINT_SCHEMA_V1.json)): generato via `engine-cli bp-schema` con 21 `PinType`, 91 nodi (pin reali, categorie, flag pure/mutazione/hook) e 4 policy sandbox.
- **Official 100-Blueprint Content Pack (§61, §64)** ([dragonscript_cmd.rs](file:///d:/Storage/Project/Engine/crates/engine_cli/src/dragonscript_cmd.rs), `content/official/blueprints/`): generati e verificati **100/100 Blueprint reali** (`bp-pack-verify` → `compiled_ok: 100`, `executed_ok: 100`, `status: PASS`), inclusi i 7 set Mini-Game di genere (Arena Fighter, Action RPG, Survival Horror, Racing, FPS, Platformer, Puzzle).
- **DragonScript Playground Vulkan 1.3 + Launcher (§62–§65)** ([dragonscript_demo.rs](file:///d:/Storage/Project/Engine/crates/engine_runtime/src/bin/dragonscript_demo.rs), `examples/dragonscript_playground/`, [AVVIA_DRAGONSCRIPT_DEMO.bat](file:///d:/Storage/Project/Engine/AVVIA_DRAGONSCRIPT_DEMO.bat)): applicazione grafica Vulkan 1.3 + egui con 15 Laboratori, 7 Mini-Game, browser dei 100 Blueprint, nodi live con heatmap e breakpoint, editor variabili live, snapshot persistenti, salvataggio varianti e cattura reale su GPU NVIDIA GeForce RTX 5060 Ti:
  - [Playground Interaction Lab](screenshots/mandato20-dragonscript-playground-lab.png)
  - [Playground Ability Lab](screenshots/mandato20-dragonscript-ability-lab.png)
  - [Playground Persistence Lab](screenshots/mandato20-dragonscript-persistence-lab.png)
- **Manuale operativo (§75)**: [DRAGONSCRIPT_MANUAL.md](DRAGONSCRIPT_MANUAL.md).

### Benchmark reali Release (`docs/MANDATO_20_BENCHMARK.json`, `bench-dragonscript`)
- **Runtime scaling**:
  - `10` Blueprint: Tick P50 `0.006 ms` · Event-driven Idle P50 `0.0001 ms`
  - `100` Blueprint: Tick P50 `0.068 ms` · Event-driven Idle P50 `0.0007 ms`
  - `1.000` Blueprint: Tick P50 `0.686 ms` (P95 `0.979 ms`) · Event-driven Idle P50 `0.008 ms` (**85× più veloce** del Tick)
  - `10.000` Blueprint: Tick P50 `19.246 ms` · Event-driven Idle P50 `0.247 ms` (**77× più veloce** del Tick)
- **Graph scaling**: `100` nodi (`0.006 ms` compile), `1.000` nodi (`0.044 ms`), `5.000` nodi (`0.229 ms`), `10.000` nodi (`0.326 ms`, ricerca `0.094 ms`).
- **Native Rust vs Blueprint Interpreter** (`10.000` iterazioni × 3 op, risultato `30000.0` identico): Rust nativo `0.011 ms` vs Interprete Blueprint `6.015 ms`.

## Evidenze ancora aperte (Tranche successive)
- Editor testuale integrato con LSP (§16–§18), collegamento diretto di `trace.rs` a Rapier3D (§22), parità grafica completa PIE/standalone e campagna di esportazione dei 7 mini-game completi restano aperti per le tranche successive.
