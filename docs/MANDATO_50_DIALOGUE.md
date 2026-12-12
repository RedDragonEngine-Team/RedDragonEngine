# MANDATO 50 — DRAGONDIALOGUE ARCHITECTURE (`WS30–WS33, WS35`)

## 1. Consolidamento `DialogueTree` + `DialogueGraph`
`engine_gameplay::dialogue_graph` è ora l'unica implementazione runtime e authoring dei dialoghi. `DialogueTree` e `DialogueRunner` (`engine_gameplay::dialogue`) sono stati migrati a un adapter lossless (`DialogueTree::to_dialogue_graph`) che compila ed esegue direttamente su `DialogueSessionManager` + `CompiledDialogue`.

## 2. 26 Tipi di Nodo Canonici (`WS30`)
`DialogueNodeKind` supporta tutti i 26 nodi richiesti: `Start`, `End`, `Line`, `PlayerChoice` (con timer opzionale e default choice su timeout), `Condition`, `ConditionalBranch`, `Switch`, `RandomBranch`, `Sequence`, `EmitEvent`, `Action`, `Delay`, `Jump`, `Subgraph`, `WaitForEvent`, `SetVariable`, `ModifyRelationship`, `StartQuest`, `CompleteObjective`, `GiveItem`, `OpenShop`, `StartCombat`, `PlayAnimation`, `PlayAudio`, `ChangeCamera` e `CinematicSequence`.

## 3. Condizioni Composte su 18 Domini (`WS31`)
`DialogueCompoundCondition` valuta alberi annidati `And` / `Or` / `Not` con tutti gli 8 operatori (`Equals`, `NotEquals`, `Greater`, `Less`, `GreaterOrEqual`, `LessOrEqual`, `Contains`, `HasTag`) su 18 domini gameplay: livello giocatore, inventario, equipaggiamento, stato quest, progresso obiettivi, reputazione fazione, fazione giocatore, relazione NPC, dialoghi ascoltati, ora del giorno, meteo, distanza da posizione, `WorldState`, abilità sbloccate, statistiche, valute, flag narrativi ed eventi visti.

## 4. Presentazione UI, Cinematics & Controllo Selettivo Input (`WS32`, `WS33`)
- **7 Template UI**: `Anime`, `SimpleConversation`, `Cinematic`, `MerchantShop`, `Radio`, `Phone`, `AmbientGameplay` (world-space speech bubble / sottotitoli non bloccanti).
- **Direttive Cinematografiche**: `DialogueRuntimeDirective` coordina `CameraShot` (`ShotReverseShot`, `CloseUp`, `OverTheShoulder`, `TwoShot`, `WideEstablish`), `LookAtSpeaker`, `PlayAnimation` (espressioni facciali + gesture), `PlayAudio`, `StartQuest`, `CompleteObjective`, `ModifyInventory`, `OpenShop` e `StartCombat`.
- **Blocco Input Selettivo**: `DialogueControlPolicy::BlockCombatAndMovement` attiva `DragonInputContext::Dialogue` nelle conversazioni modali, mentre `NonBlockingAmbient` lascia attivi movimento e combattimento durante i dialoghi ambientali.

## 5. Persistenza Narrativa Canonica (`WS35`)
`DialogueSessionManager::{save_to_persistence, load_from_persistence}` serializza `NarrativeMemory` (variabili, relazioni, reputazioni, dialoghi ascoltati, scelte effettuate, transcript history e checkpoint `MidConversationSavePolicy::CheckpointAtLastSafeNode`) direttamente in `engine_core::persistence::PersistenceManager` senza introdurre sistemi di salvataggio duplicati.
