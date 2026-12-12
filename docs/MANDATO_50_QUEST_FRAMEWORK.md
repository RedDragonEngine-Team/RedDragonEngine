# MANDATO 50 — DRAGONQUEST & WORLD STATE FRAMEWORK (`WS50–WS53`, `WS55–WS56`)

## 1. Architettura Canonica `DragonQuest` (`crates/engine_gameplay/src/dragon_quest.rs`)
`DragonQuestRuntime` unifica l'esecuzione delle missioni nell'engine, sostituendo le liste piatte lineari con un grafo narrativo serializzabile (`QuestGraphAsset`, `.quest.json`) dotato di adapter lossless `Quest::to_quest_graph` per la piena retrocompatibilità con i progetti precedenti.

- **12 Categorie (`QuestCategory`)**: `MainQuest`, `SideQuest`, `OptionalQuest`, `RepeatableQuest`, `TimedQuest`, `HiddenQuest`, `DynamicQuest`, `BranchingQuest`, `MultiStageQuest`, `WorldEvent`, `TutorialObjective`, `AchievementObjective`.
- **9+ Stati (`CanonicalQuestState`)**: `Locked`, `Available`, `Accepted`, `Active`, `Suspended`, `Completed`, `Failed`, `Abandoned`, `Rewarded` + `Custom(String)`.
- **25 Obiettivi Canonici (`CanonicalObjectiveKind`)**: `TalkToNpc`, `ReachLocation`, `EnterArea`, `CollectItem`, `EquipItem`, `UseItem`, `DefeatEnemy`, `DefeatGroup`, `ProtectNpc`, `EscortNpc`, `Survive`, `Interact`, `Examine`, `ActivateSwitch`, `OpenDoor`, `DeliverItem`, `BuyItem`, `SellItem`, `UseAbility`, `PerformCombo`, `DriveVehicle`, `ReachReputation`, `CompleteQuest`, `WaitForEvent`, `Custom`.

## 2. Costrutti di Grafo, Rami Alternativi `Race` e Convergenza (`WS52`)
Il grafo missione supporta 18 tipologie di nodo (`QuestGraphNodeKind`):
- `Start`, `Objective`, `OptionalObjective`, `Sequence`, `Parallel`, `Branch`, `Condition`, `AndGate`, `OrGate`, **`Race`** (percorsi alternativi concorrenti dove il primo ramo completato registra il vincitore in `WorldStateStore` sotto `quest.<id>.race_<node>` e converge nella tappa successiva senza lasciare obiettivi orfani), `Timer`, `EventListener`, `Checkpoint`, `Reward`, `Subquest`, `Subgraph`, `Success`, `Failure`.
- Validato sia nella missione principale **`quest_battaglia_della_noce.quest.json`** (percorso armato con recupero chitarra Explorer nella sala prove vs percorso a mani nude) sia nella missione secondaria **`quest_soundcheck_politeama_ws79.quest.json`** (recupero plettro vs sconfitta del Truzzo Cassa).

## 3. Ricompense Transazionali Idempotenti (`WS53`)
- Tutte le 14 varianti di `QuestRewardSpec` (`Experience`, `Currency`, `Item`, `Ability`, `UnlockDoor`, `UnlockShop`, `WorldStateFlag`, `ReputationDelta`, ecc.) sono associate a un `transaction_id` univoco nel nodo `Reward`.
- `DragonQuestRuntime::granted_reward_transactions: HashSet<String>` viene serializzato in `PersistenceManager` (`__dragon_quest_runtime_v1`) e in `UnifiedM50SavePayload`, garantendo che né il completamento simultaneo di rami convergenti né il salvataggio/caricamento possano mai duplicare XP, valuta o oggetti.

## 4. `WorldStateStore` e Mutazioni Dinamiche del Mondo (`WS55`, `WS56`)
- **`WorldStateStore`**: archivio chiave-valore tipizzato (`Bool`, `Int`, `Float`, `String`) con variabili persistenti e transienti su scope globale, entità, quartiere, missione e giocatore.
- **`WorldMutationRule`**: regole reattive data-driven (`Content/Data/world_mutations.json`) che valutano `DialogueCompoundCondition` e applicano `WorldReactionDirective` (`SetShopOpen`, `RelocateNpc`, `SetFactionAttitude`, `SetDoorLocked`, `SetQuestAvailable`, `SpawnEnemyGroup`, `OverrideNpcDialogue`), mutando dinamicamente Piazza Noce dopo la sconfitta del Capo Truzzo.
