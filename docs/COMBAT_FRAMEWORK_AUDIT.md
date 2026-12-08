# Advanced Modular Combat Framework — audit in corso

Stato aggiornato sul branch `modifiche-marco`. Questo documento registra i risultati verificati del mandato; non rappresenta una dichiarazione di completamento. Le priorità seguono prima il gameplay effettivo, poi la separazione architetturale e gli strumenti.

## Modifiche verificate in questo checkpoint

- L’input mouse catturato in PIE aggiorna anche lo stato del pulsante melee; il test verifica press, release e riarmo dell’edge.
- Il rilevamento melee interpola base e punta dell’arma tra pose successive con campionamento adattivo, così la collisione copre anche l’arco del fusto durante la rotazione.
- I filtri collisione usano i ruoli generici `CharacterRoot` e `CharacterVisual`; la migrazione dei tag legacy avviene al caricamento del progetto.
- La mesh e il muzzle procedurali della pistola sono nel plugin `plugin_survival_horror`, non in `engine_core`.
- Il default del PIE non nomina più `Remy_Player`: il personaggio controllato viene risolto tramite il tag `Player`.
- Le abilità sono temporizzate: costi e cooldown partono al cast, il danno viene valutato una sola volta nella finestra attiva e il cast resta occupato durante il recupero. Stun, attacco, schivata, difesa e reazione che blocca il movimento impediscono il cast senza consumare risorse.
- Le hit delle abilità passano da `DamagePipeline` prima di aggiornare HP e reazione del rig nemico.
- Gli NPC possiedono un `CombatController`; le richieste AI avviano il grafo unarmed condiviso, le hit rispettano la finestra attiva e il budget anti-hit dello swing. Stagger/knockdown interrompono l’attacco del giocatore e ne bloccano movimento e nuovi attacchi fino al get-up.

## Lacune prioritarie ancora aperte

1. **Hit detection limitata agli zombie.** Il loop PIE costruisce le hurtbox solo da `zombie_enemies` e applica il danno attraverso `ZombieEnemyRig`; altri personaggi e oggetti non partecipano alla stessa risoluzione.
2. **Abilità ancora solo parzialmente data-driven.** Le finestre temporali sono applicate, ma `animation_tag`, reazione, VFX/audio per materiale e combo successive non sono ancora interamente guidati dall’asset; il bersaglio viene ancora valutato sulle posizioni dei candidati durante una singola valutazione della finestra.
3. **NPC solo parzialmente unificati.** Gli NPC avanzano il controller e usano il grafo unarmed condiviso per timing e anti-hit, ma l’AI continua a comandare il vecchio trigger d’attacco, l’animazione rimane `ZombieAttack` e la hitbox NPC usa un controllo semplificato di gittata/direzione, non lo sweep sulle ossa/socket.
4. **Damage pipeline collegata solo alle abilità.** Il melee del giocatore e il danno NPC usano ancora percorsi diretti verso il rig/player; resistenze e modificatori modulari non governano tutte le modalità.
5. **Impatto melee e distruzione ambientale separati.** Lo sweep non interroga collider/prop damageable e non produce eventi d’impulso o frattura per gli oggetti.
6. **Knockdown senza recupero runtime completo.** La fase di reazione non è ancora collegata a un get-up osservabile o a un ragdoll fisico del personaggio.
7. **Composizione ancora legata all’Editor e a contenuti globali.** Il runtime dipende dal plugin survival horror; `engine_runtime` importa anche UI dell’Editor tramite path. Il rig e varie animazioni del protagonista sono risolti dalla root del workspace.
8. **Combo asset del progetto assenti.** In mancanza di `combo_unarmed.json` e `combo_weapon.json`, il gioco usa preset compilati nel codice.

## Verifiche eseguite

- `cargo check -p engine_runtime`: passato; `engine_editor` è stato compilato e testato nel passaggio completo.
- Test mirati per mesh pistola, ruoli collisione, input LMB, traiettoria salto, blocchi di cast e confini architetturali: passati.
- `cargo test -p engine_gameplay -p engine_animation -p engine_physics -p engine_editor -p plugin_survival_horror -p engine_core`: tutti passati (81, 14, 51, 24, 3 e 31 test unitari; 204 totali).
- `git diff --check`: passato.
- `cargo fmt --all -- --check`: non pulito sul workspace; segnala numerose differenze di formattazione preesistenti in file non coinvolti. Non è stato applicato un formatter globale.
- Controllo della sessione aperta dall’utente (2026-12-08): la command line di `target/release/engine-editor.exe` punta a `Projects/MetallariVsTruzzi/MetallariVsTruzzi.eproj`, quindi il progetto caricato è quello corretto. La finestra ha titolo generico `EngineProject`; non ho evidenza che PIE sia avviato. L’eseguibile Release in uso è precedente alle modifiche del checkpoint (build aggiornata presente in `target/debug/engine-editor.exe`, timestamp 2026-12-08 14:50:56). La sessione corretta sul progetto non equivale quindi a una verifica della build aggiornata o del gameplay.
- Le prove unitarie non attestano la resa delle animazioni, la presa della chitarra o la soddisfazione del combattimento.
- Avvio successivo della build Debug con `--project` e percorso esplicito del manifesto. Il log conferma il caricamento di MetallariVsTruzzi e l'inizializzazione Vulkan. Dopo `engine.pie_control`, lo screenshot locale `%TEMP%/mvt-pie-check.png` mostra la scena `Palermo_LaNoce_VerticalSlice` in PIE con il protagonista, gli NPC, l'HUD e il prompt di raccolta. Questa cattura verifica l'avvio e la visualizzazione del livello. Le sequenze di input e le prove di accettazione restano da eseguire.

## Prossimi passi

### Riproduzione P0 del salto in MetallariVsTruzzi

Tre pressioni brevi di Spazio nella scena Palermo_LaNoce_VerticalSlice, campionando la Y di Remy_Player via bridge locale. La prima build ha pubblicato un minimo di -0,612 m. Dopo aver limitato la compensazione dei piedi agli stati di locomozione e disattivato lo snap per ogni spostamento ascendente, la build ricompilata ha pubblicato un minimo di -0,369 m e un massimo di +0,004 m su 65 campioni. Il difetto rimane riproducibile. La trasformazione pubblicata comprende la compensazione visiva, quindi per isolare il guasto occorre misurare separatamente altezza e velocità del controller, risposta della capsula e stato della clip.

1. Collegare le abilità temporizzate a clip, reazioni, notifiche, VFX/audio e transizioni combo definiti dagli asset.
2. Introdurre un contratto damageable generico usato da personaggi e oggetti, estendendo `DamagePipeline` a melee e colpi NPC.
3. Collegare le hit NPC ai socket animati, al target provider e alle difese del giocatore, rimuovendo il trigger d’attacco duplicato.
4. Portare combo e riferimenti rig/animazioni nel contenuto del progetto; ridurre le dipendenze obbligatorie del runtime dall’Editor e dal plugin horror.
5. Collegare gli impatti melee a fisica/distruzione, poi usare `Projects/MetallariVsTruzzi` come progetto obbligatorio per ogni prova di accettazione: avviare la build aggiornata, riprodurre gli scenari di combattimento e verificare visivamente il percorso completo. I test unitari restano supporto, non sostituiscono queste prove nel gioco.
