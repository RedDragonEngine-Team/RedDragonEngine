# MANDATO 50 — DRAGONNPC FRAMEWORK (`WS36–WS38, WS40–WS42`)

## 1. Architettura Data-Driven Canonica (`WS36`)
`DragonNpcRuntime` (`crates/engine_gameplay/src/dragon_npc.rs`) unifica `DecisionAsset` (`ai_framework`), `Blackboard` + `CombatCoordinator` (`enemy_ai`) e `FactionRegistry` (`factions_progression`) in un singolo runtime NPC 100% agnostico dal gioco:
- **`NpcDefinition` (`.npc.json`)**: identificatore persistente, nome, descrizione, ritratto, modello/skeleton, mappa animazioni, `faction_id` puramente data-driven, ruolo (`Friendly`, `Neutral`, `Hostile`, `Merchant`, `QuestGiver`, `Companion`, `Boss`, `Ambient`), statistiche, inventario, equipaggiamento, abilità, `dialogue_id`, `shop_id`, `quest_ids`, Behavior Tree, patrol route, relazioni iniziali e configurazione spawn/streaming.
- **Compatibilità Bundle Esistenti**: `import_archetype_bundle_json` importa senza perdita i bundle archetipi di progetto esistenti.

## 2. 21 Comportamenti Canonici & Percezione Spaziale (`WS37`, `WS38`)
- **`CanonicalNpcBehavior` (21 stati)**: `Idle`, `Wander`, `Patrol`, `Guard`, `Follow`, `Talk`, `Work`, `Sit`, `Investigate`, `Alert`, `Chase`, `Attack`, `Defend`, `Dodge`, `Retreat`, `Flee`, `ReturnHome`, `HitReaction`, `Stagger`, `Knockdown` e `Dead` con priorità esplicite, cooldown e interruzioni fisiche/combattimento.
- **Spatial Hash Perception `O(neighbors)`**: partizionamento spaziale su griglia 3D (nessun controllo `O(N²)` tra tutte le coppie), cono visivo FOV, udito (`SoundStimulusEvent`), prossimità, damage awareness, Line-of-Sight 3D reale tramite `DragonPhysicsWorld::raycast_closest`, memoria `last_known_target_pos`, sospetto `[0..1]`, propagazione allerta agli alleati vicini e `threat_score`.

## 3. Fazioni Dinamiche, Reputazione Locale & Streaming Persistente (`WS40`, `WS42`)
- **`SocialFactionMatrix`**: combina la matrice fazioni data-driven (`Content/Data/factions.json` — zero fazioni hardcoded nell'engine), reputazione globale, reputazione locale per quartiere (`district_reputation`) e relazioni individuali su 5 assi (`affinity`, `trust`, `fear`, `rivalry`, `aggressiveness`).
- **4-Tier AI/Animation LOD & Streaming Lossless**: `L0FullCombat60Hz` (`FullSkeletonIk`), `L1Near15Hz` (`SimplifiedPose`), `L2Mid2Hz` (`RootMotionOnly`), `L3Offscreen0_5Hz` (`FrozenPose`). Lo scaricamento/ricaricamento (`update_streaming`) salva e ripristina integralmente `PersistentNpcRecord` (salute, posizione, flag narrativi, relazioni e override dialogo/fazione) riciclando gli slot tramite pooling.
- **Visual NPC Editor (`WS41`)**: integrato come `EditorTab::NpcAndTargetingEditor` (`crates/engine_editor/src/npc_targeting_editor.rs`) per creare, configurare, disegnare patrol route su `TiledNavMesh`, simulare e salvare `.npc.json` senza modificare codice Rust.
