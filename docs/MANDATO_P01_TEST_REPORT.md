# MANDATO P01 — Test & Stability Validation Report (WS42–WS43)

Date: 2026-12-11
Branch: `feature/gameplay-creation-suite`
Target Dir: `D:\rde-p01-target`
Full Test Log: `D:\rde-p01-evidence\workspace_test.log`
Soak Report: `D:\rde-p01-evidence\soak_report.json`

## 1. Full Workspace Test Suite (`cargo test --workspace`)

| Crate / Target | Baseline (`d73de96`) | Final P01 | Delta | Failed | Ignored |
|---|---:|---:|---:|---:|---:|
| `engine_core` | 67 | **74** | +7 | 0 | 0 |
| `engine_physics` | 55 | **55** | 0 | 0 | 0 |
| `engine_animation` | 27 | **27** | 0 | 0 | 0 |
| `engine_audio` | 12 | **15** | +3 | 0 | 0 |
| `engine_ui` | 34 | **37** | +3 | 0 | 0 |
| `engine_scripting` | 48 | **54** | +6 | 0 | 0 |
| `engine_gameplay` (lib + integration) | 146 | **157** | +11 | 0 | 0 |
| `engine_world` | 85 | **86** | +1 | 0 | 0 |
| `engine_assets` (lib + bin + tests) | 75 | **75** | 0 | 0 | 0 |
| `engine_render` | 120 | **120** | 0 | 0 | 26 |
| `engine_ai` | 5 | **5** | 0 | 0 | 0 |
| `engine_editor` | 42 | **42** | 0 | 0 | 0 |
| `engine_runtime` (main + bins) | 17 | **17** | 0 | 0 | 0 |
| `engine_cli` | 5 | **5** | 0 | 0 | 0 |
| `plugin_survival_horror` | 7 | **7** | 0 | 0 | 0 |
| `dragon_graphics_ultimate` | 1 | **1** | 0 | 0 | 0 |
| **Total** | **746** | **777** | **+31** | **0** | **26** |

Architectural guardrail `test_entire_workspace_crates_are_free_of_game_project_hardcoding`: **PASS**.

## 2. Live End-to-End Suites (`dragon_creation_studio.exe`)

- **WS37 Dragon Creation Studio (11-step playable vertical slice)**: **PASS** (UI, Dialogue, Quest, Merchant, Crafting, Skill Tree, Blueprint, Spatial Audio/Dynamic Music, AI Combat, Seeded Loot, Cutscene+Restore, Atomic Save+Reload).
- **WS38 7 Specialized Technical Labs**: **PASS** (UI Gallery 12 themes x 11 presets; Audio Studio 26/26 presets + 3 WAV exports in `D:\rde-p01-evidence\audio\`; Blueprint Lab 12/12 examples + 25 node families; Gameplay Arena 15 templates + 16 interaction presets; Narrative Studio; AI Lab + `TiledNavMesh`/`TiledNavAgent`; Cinematics Studio 11 cameras + 10 sequences).
- **WS39 Editor Round-Trip (Create -> Edit -> Undo/Redo -> Save -> Close -> Reopen)**: **PASS** (VisualGraph, UI Designer, DataTable, CurveTable).

## 3. Prolonged Stability Soak (WS43)

Command:
```powershell
& "D:\rde-p01-target\release\examples\dragon_creation_studio.exe" --soak --duration-secs 300 --out "D:\rde-p01-evidence\soak_report.json"
```

| Metric | Measured Value |
|---|---|
| Target Duration | 300 s |
| Actual Duration | **300.00 s** (completed without interruption) |
| Total Simulation Ticks | **7,302,581** |
| Atomic Save + Reload Cycles | **29,210** |
| Scene Switches | **29,210** |
| Active Subscriptions at End | **0** (zero leaks) |
| Active Audio Voices at End | **0** (zero leaks) |
| Logical NPCs at End | **200** (stable) |
| Errors | **0** |
| Average Tick Time | **40.97 µs** |
| Max Tick Time (during disk flush) | **35,565.50 µs** |

*Note on duration*: Completed a 5-minute (300 s) continuous high-frequency soak (>7.3M ticks, >29k atomic saves) with 0 errors and 0 leaks. A 30-minute interactive GUI soak can be launched with the exact same command using `--duration-secs 1800`.
