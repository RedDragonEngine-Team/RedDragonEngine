# MANDATO 50 — DRAGONQUEST & WORLD STATE SYSTEM (`WS50–WS53, WS55–WS56`)

## 1. Consolidamento Canonico & 25 Tipi di Obiettivo (`WS50`, `WS51`)
`DragonQuestRuntime` (`crates/engine_gameplay/src/dragon_quest.rs`) unifica il sistema missioni dell'engine (con adapter lossless `Quest::to_quest_graph` in `engine_gameplay::quest`):
- **12 Categorie**: `MainQuest`, `SideQuest`, `OptionalQuest`, `RepeatableQuest`, `TimedQuest`, `HiddenQuest`, `DynamicQuest`, `BranchingQuest`, `MultiStageQuest`, `WorldEvent`, `TutorialObjective`, `AchievementObjective`.
- **9+ Stati**: `Locked`, `Available`, `Accepted`, `Active`, `Suspended`, `Completed`, `Failed`, `Abandoned`, `Rewarded` + `Custom(String)`.
- **25 Obiettivi Canonici (`CanonicalObjectiveKind`)**: `TalkToNpc`, `ReachLocation`, `EnterArea`, `CollectItem`, `EquipItem`, `UseItem`, `DefeatEnemy`, `DefeatGroup`, `ProtectNpc`, `EscortNpc`, `Survive`, `Interact`, `Examine`, `ActivateSwitch`, `OpenDoor`, `DeliverItem`, `BuyItem`, `SellItem`, `UseAbility`, `PerformCombo`, `DriveVehicle`, `ReachReputation`, `CompleteQuest`, `WaitForEvent` e `Custom`.

## 2. Grafo Missione Ramificato & Convergente (`WS52`, `WS53`)
- **18 Costrutti di Grafo**: `Start`, `Objective`, `OptionalObjective`, `Sequence`, `Parallel`, `Branch`, `Condition`, `AndGate`, `OrGate`, `Race` (es. recupera l'arma OPPURE combatti a mani nude -> il primo percorso completato registra il ramo scelto in `WorldStateStore` e converge nella fase finale!), `Timer`, `EventListener`, `Checkpoint`, `Reward`, `Subquest`, `Subgraph`, `Success` e `Failure`.
- **Ricompense Transazionali Idempotenti**: tutte le 14 varianti `QuestRewardSpec` sono protette da `granted_reward_transactions: HashSet<String>` persistente, impedendo qualsiasi doppia assegnazione anche in caso di eventi ripetuti, convergenza di rami o reload.

## 3. `WorldStateStore` & Mutazioni Dinamiche del Mondo (`WS55`, `WS56`)
- **`WorldStateStore`**: variabili tipizzate (`NarrativeValue`) persistenti e transienti su scope globale, entità, area/quartiere, quest e giocatore, più `gameplay_tags`.
- **`WorldMutationRule`**: regole dichiarative `Condition -> Vec<WorldReactionDirective>` che aprono negozi (`SetShopOpen`), spostano NPC (`RelocateNpc`), modificano l'ostilità delle fazioni (`SetFactionAttitude`), sbloccano porte (`SetDoorLocked`), attivano missioni (`SetQuestAvailable`), generano gruppi nemici (`SpawnEnemyGroup`) e sostituiscono i dialoghi NPC (`OverrideNpcDialogue`).
- **Integrazione `DragonUI`**: `QuestUiViewModel` alimenta direttamente `QuestJournal`, `QuestTracker`, marker mappa/minimappa e notifiche toast.
