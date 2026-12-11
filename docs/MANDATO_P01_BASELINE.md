# MANDATO P01 — Baseline & Environment Record

Date: 2026-12-11
Worktree: `C:\Users\Marco\RedDragonEngine-Gameplay`
Branch: `feature/gameplay-creation-suite`
Base Remote Commit (`origin/main`): `d73de962b9a97da0c2ffcc2c56e51a1dc5f6e13c` (`Merge mandato-36f into main`)
Primary Repository (untouched): `C:\Users\Marco\RedDragonEngine` (on `main`)
Remote: `origin = https://github.com/RedDragonEngine-Team/RedDragonEngine.git`

## 1. Workstation & Storage Verification

| Item | Verified Value |
|---|---|
| CPU | Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz (6 cores / 12 logical processors) |
| RAM | 31.96 GB |
| GPU | NVIDIA GeForce RTX 3060 (12 GB) |
| OS | Windows |
| Drive `C:` | Used 926.09 GB / **Free 4.44 GB** (CRITICAL: no Cargo target or heavy caches on `C:`) |
| Drive `D:` | Used 188.49 GB / **Free 277.27 GB** (Used for `CARGO_TARGET_DIR=D:\rde-p01-target` and `D:\rde-p01-evidence`) |
| Drive `E:` | Used 864.05 GB / **Free 1,930.46 GB** |
| Local Asset Directory | `D:\materiale-per-engine` (present: `3d`, `Animazioni fab`, `HDRIs`, `modelli 3d avanzati fab`, `Texture`, `Texture PBR`) |
| Toolchain | `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, `git 2.51.1.windows.1` |

## 2. Pre-existing Untracked Files on Primary Worktree (`C:\Users\Marco\RedDragonEngine`)

Left completely untouched on `main`:
- `Saved/DragonVault/`
- `docs/benchmarks/mandato36/AntiAliasing/*` (9 directories)
- `docs/docs-35-mandato.zip`

## 3. Baseline Workspace Test Suite (`d73de96`)

Command: `cargo test --workspace` (exit code `0`)

| Crate / Target | Passed | Failed | Ignored |
|---|---:|---:|---:|
| `engine_core` | 67 | 0 | 0 |
| `engine_physics` | 55 | 0 | 0 |
| `engine_animation` | 27 | 0 | 0 |
| `engine_audio` | 12 | 0 | 0 |
| `engine_ui` | 34 | 0 | 0 |
| `engine_scripting` | 48 | 0 | 0 |
| `engine_gameplay` (lib + integration) | 146 | 0 | 0 |
| `engine_world` | 85 | 0 | 0 |
| `engine_assets` (lib + bin + tests) | 75 | 0 | 0 |
| `engine_render` | 120 | 0 | 26 |
| `engine_ai` | 5 | 0 | 0 |
| `engine_editor` | 42 | 0 | 0 |
| `engine_runtime` (main + bins) | 17 | 0 | 0 |
| `engine_cli` | 5 | 0 | 0 |
| `plugin_survival_horror` | 7 | 0 | 0 |
| `dragon_graphics_ultimate` | 1 | 0 | 0 |
| **Total** | **746** | **0** | **26** |

## 4. High-Conflict Boundary Map (Michele's Parallel Work on `main`)

Protected areas — **DO NOT MODIFY** (use adapters/traits/public APIs only):
- `crates/engine_render/**` (Vulkan renderer, RenderGraph, GPU-driven, RTX, compute skinning, shaders, textures, screenshot, Niagara)
- `crates/engine_assets/**` (glTF/FBX importer, cooked assets, DragonVault DDC)
- `crates/engine_animation/**` (skeletal skinning, morphs, LOD scheduler)
- `crates/engine_runtime/src/main.rs`
- `examples/dragon_graphics_ultimate/**`
- `crates/engine_editor/src/character_debug.rs`, `app/pie_loop.rs`, `app/windows.rs`, `dragon_graphics_studio.rs`
- `crates/engine_core/src/mesh.rs`, `material.rs`, `storage.rs`
- `Cargo.toml` / `Cargo.lock` (keep untouched unless strictly necessary; reuse existing `[workspace.dependencies]`)
- `MetallariVsTruzzi` (strictly excluded from scope)

## 5. Build & Evidence Policy

- Every `cargo` command in `C:\Users\Marco\RedDragonEngine-Gameplay` MUST set `$env:CARGO_TARGET_DIR = "D:\rde-p01-target"`.
- Heavy benchmark CSVs, soak logs, and large evidence artifacts are stored in `D:\rde-p01-evidence` with concise summaries and reproducible commands committed in `docs/`.
