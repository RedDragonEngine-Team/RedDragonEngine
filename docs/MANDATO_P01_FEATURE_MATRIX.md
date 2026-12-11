# MANDATO P01 — Feature Matrix (Before / After Final Verification)

Taxonomy:
- `VERIFIED_LIVE`: End-to-end runtime execution verified in `dragon_creation_studio.exe` + workspace tests.
- `VERIFIED_ISOLATED`: Verified with deterministic unit/integration tests and benchmarks.
- `INTEGRATED_UNVERIFIED`: Connected without live run.
- `PARTIAL` / `BLOCKED` / `NOT_IMPLEMENTED`.

| WS | Subsystem | Baseline (`d73de96`) | Final P01 Status | Evidence |
|---|---|---|---|---|
| WS00 | Engine Audit & Baseline | `PARTIAL` | `VERIFIED_ISOLATED` | `MANDATO_P01_BASELINE.md`, `MANDATO_P01_ARCHITECTURE.md` |
| WS01 | Common Gameplay Infra | `PARTIAL` | `VERIFIED_LIVE` | `engine_core` (74 tests) + Studio + Soak |
| WS02 | Common Visual Graph Framework | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_scripting::visual_graph` + 10k-node bench |
| WS03 | DragonBlueprint Runtime + VM + Debugger | `PARTIAL` | `VERIFIED_LIVE` | `engine_scripting::blueprint_suite` (54 tests) + Studio |
| WS04 | Blueprint Node Library (25 families) | `PARTIAL` | `VERIFIED_ISOLATED` | `BlueprintNodeRegistry` (25/25 families tested) |
| WS05 | Blueprint Editor & 12 Executable Examples | `PARTIAL` | `VERIFIED_LIVE` | 12/12 examples executed in Studio & Lab 3 |
| WS06 | DragonUI Framework & Live Binding | `PARTIAL` | `VERIFIED_LIVE` | `engine_ui::dragon_ui_suite` (37 tests) + Studio + Soak |
| WS07 | UI Performance (Retained, Virtualization, 10k) | `PARTIAL` | `VERIFIED_ISOLATED` | 100/1k/10k bench CSV (`1.70 µs` virtualized scroll) |
| WS08 | UI Designer Round-Trip & Responsive Presets | `PARTIAL` | `VERIFIED_ISOLATED` | `UiDesignerDocument` + WS39 round-trip check |
| WS09 | DragonUI Preset Library & 12 Themes | `PARTIAL` | `VERIFIED_LIVE` | 12 themes x 11 presets in Lab 1 |
| WS10 | Localization (IT/EN/JA/AR-RTL) & A11y | `PARTIAL` | `VERIFIED_ISOLATED` | `DragonLocalizationSuite` & `DragonAccessibilityProfile` |
| WS11 | DragonAudio Core & Voice Virtualization | `PARTIAL` | `VERIFIED_LIVE` | `DragonAudioVoiceManager` (32–512 bench + Soak) |
| WS12 | Audio Mixer & RT-Safe DSP | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_audio` (15 tests, limiter/smoother/denormal) |
| WS13 | Spatial Audio, Cones & Occlusion Adapter | `PARTIAL` | `VERIFIED_ISOLATED` | `DirectionalCone`, `PhysicsOcclusionAdapter`, `acoustics.rs` |
| WS14 | DragonSoundGraph (MetaSound DAG) | `PARTIAL` | `VERIFIED_ISOLATED` | `metasound/` + `visual_graph` DAG cycle rules |
| WS15 | Dynamic Music System (Quartz + Stems) | `PARTIAL` | `VERIFIED_LIVE` | `DynamicMusicController` in Studio + Soak |
| WS16 | 26 Audio Presets & Studio WAV Export | `PARTIAL` | `VERIFIED_LIVE` | 26/26 presets + 3 WAV files in `D:\rde-p01-evidence\audio\` |
| WS17 | Gameplay Ability System | `PARTIAL` | `VERIFIED_LIVE` | `gas.rs`, `universal_gas.rs`, `engine_gameplay` (157 tests) |
| WS18 | DragonCombat | `PARTIAL` | `VERIFIED_LIVE` | `advanced_combat.rs`, `unified_combat.rs` |
| WS19 | DragonInput (Enhanced Input) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_core::enhanced_input` (4 tests) |
| WS20 | DragonInteraction (16 Presets) | `PARTIAL` | `VERIFIED_LIVE` | `UniversalInteractable` 16/16 presets in Lab 4 |
| WS21 | Inventory & Equipment (Atomic Ops) | `PARTIAL` | `VERIFIED_LIVE` | `ItemStackBag` 2,000-item bench + Studio |
| WS22 | Progression & Skill Tree + Respec | `PARTIAL` | `VERIFIED_LIVE` | `DragonSkillTree` in Studio + tests |
| WS23 | Economy, Loot & Crafting | `NOT_IMPLEMENTED` | `VERIFIED_LIVE` | `economy.rs` (Wallet, Shop, Seeded Loot, Craft/Dismantle) |
| WS24 | 15 Gameplay Templates | `PARTIAL` | `VERIFIED_LIVE` | `GameplayActorTemplate` 15/15 in Lab 4 |
| WS25 | DragonAI Core (16 Behaviors) | `PARTIAL` | `VERIFIED_LIVE` | `ai_framework.rs`, `enemy_ai/`, `dragon_narrative_ai.rs` |
| WS26 | AI Perception & Simulation LOD (1,000 NPC) | `PARTIAL` | `VERIFIED_LIVE` | 50–1,000 NPC bench (`10.80 µs`) + Soak |
| WS27 | Navigation (`TiledNavMesh` + `TiledNavAgent`) | `PARTIAL` | `VERIFIED_LIVE` | `engine_world::nav_agent_tiled` (86 tests) + Lab 6 |
| WS28 | AI Visual Editor & Live Debugger Telemetry | `PARTIAL` | `VERIFIED_ISOLATED` | `NpcDebugSnapshot` + `behavior_tree_editor.rs` |
| WS29 | DragonDialogue (Conditions, Portraits, History) | `PARTIAL` | `VERIFIED_LIVE` | `DragonDialogueSession` in Studio + Lab 5 |
| WS30 | DragonQuest (12 Objectives, Idempotent Events) | `PARTIAL` | `VERIFIED_LIVE` | `DragonQuestJournal` in Studio + 1k-event bench |
| WS31 | DragonCamera (11 Modes + Collision Adapter) | `PARTIAL` | `VERIFIED_LIVE` | `DragonCameraState` 11/11 modes in Lab 7 |
| WS32 | Cinematic Sequencer (Skip + State Restore) | `PARTIAL` | `VERIFIED_LIVE` | `DragonSequencerPlayer` in Studio + Lab 7 |
| WS33 | 10 Cinematic Templates | `NOT_IMPLEMENTED` | `VERIFIED_LIVE` | `CinematicTemplateKind` 10/10 in Lab 7 + bench |
| WS34 | DragonSave (Atomic + `.bak` Recovery + v1→v2) | `PARTIAL` | `VERIFIED_LIVE` | `DragonSaveManager` in Studio + 29,210 soak saves |
| WS35 | DragonSettings (Apply/Cancel/Reset/Profiles) | `PARTIAL` | `VERIFIED_LIVE` | `DragonSettingsManager` in Studio + tests |
| WS36 | Data Authoring & Missing Ref Diagnostics | `PARTIAL` | `VERIFIED_ISOLATED` | `validate_gameplay_references`, `DataTable`, `CurveTable` |
| WS37 | Dragon Creation Studio (11-Step Project) | `NOT_IMPLEMENTED` | `VERIFIED_LIVE` | `projects/DragonCreationStudio/` + `--studio` PASS |
| WS38 | 7 Specialized Technical Labs | `NOT_IMPLEMENTED` | `VERIFIED_LIVE` | `--labs` 7/7 PASS |
| WS39 | Modular Editor Integration & Round-Trips | `PARTIAL` | `VERIFIED_ISOLATED` | `--editor-roundtrip` PASS (zero edits to `main.rs`) |
| WS40–41 | Performance Engineering & 29 Benchmarks | `NOT_IMPLEMENTED` | `VERIFIED_ISOLATED` | `docs/benchmarks/p01/benchmarks.{csv,json}` |
| WS42–43 | Workspace Validation (777 tests) & 300s Soak | `PARTIAL` | `VERIFIED_LIVE` | `MANDATO_P01_TEST_REPORT.md` + `soak_report.json` |
| WS44–46 | Compatibility Audit, 9 Guides & Handoff | `NOT_IMPLEMENTED` | `VERIFIED_ISOLATED` | All 8 reports + 9 guides in `docs/` |
