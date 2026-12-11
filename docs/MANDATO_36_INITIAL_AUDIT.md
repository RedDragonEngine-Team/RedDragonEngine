# Mandato 36 — Initial Audit

## Repository

- Repository: `RedDragonEngine-Team/RedDragonEngine`.
- Branch: `main`.
- `HEAD` and `origin/main` at audit: `1381a9e1238d794292d32f3ec57a60376253e79f`, the M35 final commit specified by the mandate.
- Recent history includes M35 unified rendering, RTX, editor, Vulkan validation and soak-test work. No reset, clean, or history rewrite was used.
- Initial untracked user/project data: `Saved/DragonVault/` and `docs/docs-35-mandato.zip`. They are excluded from M36 commits.
- No `AGENTS.md` was found in the repository file listing.
- `Metallari vs Truzzi` remains excluded.

## Hardware and local capacity

| Resource | Observed value | Capture context |
|---|---:|---|
| CPU | Intel Core i7-8700K, 6 cores / 12 logical processors | Windows WMI |
| RAM | 31.96 GiB visible, 18.76 GiB free | Windows WMI at audit |
| GPU | NVIDIA GeForce RTX 3060, 12,288 MiB dedicated | `nvidia-smi`; 1,581 MiB in use by desktop/apps at capture |
| NVIDIA driver | 610.88 | `nvidia-smi` and Vulkan device summary |
| Vulkan loader/device API | 1.4.341 | `vulkaninfo --summary` |
| Rust | `rustc 1.100.1 (20ddd0171 2026-11-25)` | local toolchain |
| C: free | 10.80 GiB of 930.53 GiB | `Get-Volume`; keep an eye on build output |
| D: free | 283.77 GiB of 465.76 GiB | `Get-Volume`; source assets are on this drive |
| E: free | 1,949.82 GiB of 2,794.51 GiB | `Get-Volume` |

`vulkaninfo` reported a registry warning for the OBS layer. This audit did not establish the per-device availability of every optional ray-tracing, mesh-shader, sparse-residency, or upscaler feature; those capabilities must be queried before a feature depends on them. DLSS/FSR availability is not inferred from the GPU model.

## Existing architecture reviewed

- The workspace already has separate `engine_animation`, `engine_assets`, `engine_render`, `engine_runtime` and `engine_editor` crates.
- Rendering includes a Vulkan raster resolve path with FXAA/TAA, motion-vector rendering for changed meshes, a CPU path tracer, RTX production rendering, meshlet/virtual-texture foundations and M35 image-quality tooling.
- Animation includes skeletons, CPU skinning, retargeting, IK, runtime graphs, root motion and LOD scheduling.
- Asset interchange already includes mesh diagnostics/repair and basic skeleton hierarchy warnings. The skeleton warnings missed duplicate names, full ancestry cycles, and non-finite transforms; these are now reported.
- A native Binary FBX skeleton/animation parser existed, but `import_fbx` did not use it as a fallback when Blender conversion failed. The importer now exposes animation-only results with a warning that geometry/materials are absent.
- The system has Blender 5.3 installed. A real conversion during the FBX smoke test exposed that converted GLB output had been placed beside the source asset. The conversion destination is now the system temp directory and importer-owned output is cleaned after import.

## M35 reports consulted

`MANDATO_35_REMAINING_TECHNICAL_GAPS.md`, `MANDATO_35_EXECUTION_TRACKER.md`, `MANDATO_35_USER_ASSET_INVENTORY.md`, `MANDATO_35_IMPORTER_REPORT.md`, `MANDATO_35_IMAGE_QUALITY_REPORT.md`, `MANDATO_35_PERFORMANCE_BENCHMARKS.md`, `MANDATO_35_VULKAN_VALIDATION_REPORT.md`, `MANDATO_35_TEST_REPORT.md`, and `MANDATO_35_FINAL_ENGINEERING_REPORT.md`.

M35 documents 737 passing tests and hardware results. They are historical baselines; M36 has not yet repeated the full workspace/GPU suite or the M35 benchmark matrix.

M36's first workspace debug-profile run completed with 715 passed, 0 failed, and 25 ignored tests. The ignored tests are Vulkan GPU tests and are not represented as executed. The targeted `engine_assets` run passed 53 tests. `cargo fmt --all -- --check`, `git diff --check`, and targeted Clippy completed; Clippy retains existing warnings in shared/core/assets code, and the workspace test reports the three existing `dead_code` warnings in `engine_editor::dragon_graphics_studio` noted by M35.
