# MANDATO P01 — Compatibility & Integration Audit (`origin/main`) (WS44)

Date: 2026-12-11
Development Branch: `feature/gameplay-creation-suite`
Worktree: `C:\Users\Marco\RedDragonEngine-Gameplay`
Baseline Commit: `d73de962b9a97da0c2ffcc2c56e51a1dc5f6e13c`
Latest `origin/main` HEAD (after `git fetch origin`): `d73de962b9a97da0c2ffcc2c56e51a1dc5f6e13c` (0 commits ahead of baseline)
Primary Worktree (`C:\Users\Marco\RedDragonEngine`): **Untouched** on `main`

## 1. Conflict Matrix

| File / Area | Change Type | Conflict Class | Risk | Reason & Future Merge Strategy |
|---|---|---|---|---|
| `crates/engine_render/**` | Untouched | **Nessun conflitto** | None | Protected Michele boundary |
| `crates/engine_assets/**` | Untouched | **Nessun conflitto** | None | Protected Michele boundary |
| `crates/engine_animation/**` | Untouched | **Nessun conflitto** | None | Protected Michele boundary |
| `crates/engine_runtime/**` | Untouched | **Nessun conflitto** | None | Protected Michele boundary |
| `Cargo.toml` / `Cargo.lock` | Untouched | **Nessun conflitto** | None | Zero new external crate dependencies |
| `crates/engine_core/src/events.rs` | Additive extension | **Nessun conflitto** (low textual risk) | Low | Backwards-compatible `subscribe_topic`, `publish_deferred`, `publish_broadcast`, recursion guard |
| `crates/engine_core/src/lib.rs` | `+1 line` (`pub mod gameplay_infra;`) | **Nessun conflitto** (trivial textual) | Very Low | Standard `pub mod` export |
| `crates/engine_scripting/src/lib.rs` | `+2 lines` (`pub mod blueprint_suite; visual_graph;`) | **Nessun conflitto** | Very Low | Standard `pub mod` exports |
| `crates/engine_ui/src/lib.rs` | `+1 line` (`pub mod dragon_ui_suite;`) | **Nessun conflitto** | Very Low | Standard `pub mod` export |
| `crates/engine_audio/src/lib.rs` | `+1 line` (`pub mod dragon_audio_suite;`) | **Nessun conflitto** | Very Low | Standard `pub mod` export |
| `crates/engine_gameplay/src/lib.rs` | `+5 lines` (`pub mod ...;`) | **Nessun conflitto** | Very Low | Standard `pub mod` exports |
| `crates/engine_world/src/lib.rs` | `+1 line` (`pub mod nav_agent_tiled;`) | **Nessun conflitto** | Very Low | Standard `pub mod` export |
| All new `*_suite.rs`, `economy.rs`, `gameplay_templates.rs`, `nav_agent_tiled.rs`, `examples/dragon_creation_studio.rs`, `projects/DragonCreationStudio/`, `docs/*` | New files only | **Nessun conflitto** | None | Strictly additive |

## 2. Future Integrations to Coordinate with Michele

1. **UI Draw Primitive Extensions**: `RetainedUiEngine` emits standard `UiRect`/batch metrics using existing `UiDrawCommand` contracts. Any future GPU-accelerated SDF/blur/nine-slice shader primitives should be coordinated on top of `engine_render`'s UI pass.
2. **Camera & Sequencer Graphics Hooks**: `DragonCameraState` and `DragonSequencerPlayer` emit transform/camera-cut/VFX cues through traits/events without altering Vulkan TAA projection or motion vectors.
3. **Physics / Acoustic Occlusion**: `PhysicsOcclusionAdapter` and `CameraCollisionAdapter` are decoupled traits ready to bind to Rapier/DragonGeometry raycasts once geometry streaming stabilizes.
4. **Editor Docking Registration**: All P01 authoring documents (`VisualGraphDocument`, `UiDesignerDocument`, `DataTable`, `CurveTable`) are verified via round-trip tests and ready to mount into `engine_editor` dock tabs without touching `main.rs` or `pie_loop.rs`.

## 3. Recommended Merge Procedure (When Authorized)

1. Run `git fetch origin` in a temporary integration worktree branched from `origin/main`.
2. Run `git merge --no-ff feature/gameplay-creation-suite`.
3. Verify `cargo test --workspace` with `CARGO_TARGET_DIR=D:\rde-p01-target`.
4. Only after explicit authorization, fast-forward or PR-merge into `main`.
