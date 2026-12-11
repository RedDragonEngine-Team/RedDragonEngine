# MANDATO P01 — Feature Matrix (Before / After)

Status taxonomy:
- `VERIFIED_LIVE`: Real runtime execution verified with end-to-end evidence/demo.
- `VERIFIED_ISOLATED`: Real implementation verified with deterministic unit/integration tests.
- `INTEGRATED_UNVERIFIED`: Connected to editor/runtime but lacking full live verification.
- `PARTIAL`: Core structures exist, missing key capabilities or integration.
- `BLOCKED`: Blocked by external/protected dependency (documented).
- `NOT_IMPLEMENTED`: Not yet implemented.

| WS | Subsystem | Baseline (`d73de96`) | Target P01 Status | Primary Crate(s) |
|---|---|---|---|---|
| WS00 | Engine Audit & Baseline | `PARTIAL` | `VERIFIED_ISOLATED` | `docs/` |
| WS01 | Common Gameplay Infra (Events, Tables, Curves, Pool, Cooldowns) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_core` |
| WS02 | Common Visual Graph Framework (100/1k/10k nodes) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_scripting`, `engine_editor` |
| WS03 | DragonBlueprint Runtime + Compiled VM + Debugger | `PARTIAL` (`vm.rs` unused) | `VERIFIED_LIVE` | `engine_scripting` |
| WS04 | Blueprint Node Library (25 families) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_scripting` |
| WS05 | Blueprint Editor & 12 Executable Examples | `PARTIAL` | `VERIFIED_LIVE` | `engine_scripting`, `engine_editor` |
| WS06 | DragonUI Framework (Layouts, Widgets, Binding, Anim, Input) | `PARTIAL` | `VERIFIED_LIVE` | `engine_ui` |
| WS07 | UI Performance (Retained, Dirty, Virtualization, 100/1k/10k) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_ui` |
| WS08 | UI Designer Integration & Round-trip | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_editor`, `engine_ui` |
| WS09 | DragonUI Preset Library & 12 Themes | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_ui` |
| WS10 | Localization & Accessibility (IT/EN/Non-Latin, RTL, A11y) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_ui` |
| WS11 | DragonAudio Core (Playback, Pooling, Virtualization, Streaming) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_audio` |
| WS12 | Audio Mixer & DSP (Buses, Ducking, EQ/Comp/Reverb/Delay/Chorus) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_audio` |
| WS13 | Spatial Audio & Acoustics (Cones, Occlusion, Reverb Zones, Footsteps) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_audio` |
| WS14 | DragonSoundGraph (Procedural Visual Audio Graph) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_audio`, `engine_scripting` |
| WS15 | Dynamic Music System (States, Stems, Beat/Bar Sync, Stingers) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_audio` |
| WS16 | Audio Preset Library & Studio Demo (32–512 voices bench) | `PARTIAL` | `VERIFIED_LIVE` | `engine_audio` |
| WS17 | Gameplay Ability System (Attributes, Effects, Tags, 10 Ability Types) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS18 | DragonCombat (Combos, Cancel/iFrames, Parry, Hitstop, Lock-on) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS19 | DragonInput (Contexts, Chords, Sequences, Rebinding, Glyphs) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_core` |
| WS20 | DragonInteraction (Conditions, Hold, Multi-step, 16 Presets) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS21 | Inventory & Equipment (Grid/List, Atomic Ops, 10k items) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS22 | Progression & Skill Tree (XP, Respec, Milestones, Factions) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS23 | Economy, Loot & Crafting (Currencies, Shops, Seeded Loot, Recipes) | `NOT_IMPLEMENTED` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS24 | Gameplay Templates (15 reusable genre templates) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS25 | DragonAI Core (BT, HSM, Blackboard, Utility, 16 Behaviors) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS26 | AI Perception & NPC Simulation (Sight/Hearing/Memory/LOD/Schedules) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS27 | Navigation & Pathfinding (`TiledNavMesh` + `TiledNavAgent` + Async/Cache) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_world` |
| WS28 | AI Visual Editor & Live Debugger (50–1,000 NPC bench) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_editor`, `engine_gameplay` |
| WS29 | DragonDialogue (Graph, Choices, Conditions, History, Localization) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS30 | DragonQuest (Graph, 12 Objective Types, Journal, Idempotent Events) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS31 | DragonCamera (11 Modes, Collision Adapter, Shake/Recoil, Blending) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_gameplay`, `engine_core` |
| WS32 | Cinematic Sequencer (Multi-track, Scrub, Skip, State Restore) | `PARTIAL` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS33 | Cinematic Templates (10 executable templates) | `NOT_IMPLEMENTED` | `VERIFIED_LIVE` | `engine_gameplay` |
| WS34 | DragonSave (Atomic Slots, Versioning, Migration, Corruption Recovery) | `PARTIAL` | `VERIFIED_LIVE` | `engine_core`, `engine_gameplay` |
| WS35 | DragonSettings (Centralized Apply/Cancel/Reset/Profiles) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_core` |
| WS36 | Data Authoring & Game Services (Tables, Curves, Tags, Diagnostics) | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_core`, `engine_editor` |
| WS37 | Dragon Creation Studio (End-to-End Playable Project) | `NOT_IMPLEMENTED` | `VERIFIED_LIVE` | `projects/`, `engine_gameplay` |
| WS38 | 7 Specialized Technical Labs / Demos | `NOT_IMPLEMENTED` | `VERIFIED_LIVE` | `crates/*/examples` |
| WS39 | Modular Editor Integration & Save/Reopen Round-trips | `PARTIAL` | `VERIFIED_ISOLATED` | `engine_editor` |
| WS40–41 | Performance Engineering & Quantitative Benchmarks (CSV/JSON) | `NOT_IMPLEMENTED` | `VERIFIED_ISOLATED` | `docs/benchmarks/p01/` |
| WS42–43 | Validation, Edge Cases & Prolonged Stability Soak | `PARTIAL` | `VERIFIED_ISOLATED` | Workspace + Soak runner |
| WS44–46 | Compatibility Audit (`origin/main`), Guides & Handoff | `NOT_IMPLEMENTED` | `VERIFIED_ISOLATED` | `docs/` |
