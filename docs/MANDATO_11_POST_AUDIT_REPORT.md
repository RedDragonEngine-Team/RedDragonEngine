# MANDATO 11 — Post-Audit Consolidation & Performance Engineering Report

**Repository:** `RedDragonEngine` (`main`)
**Baseline Commit:** `bf4027e`
**Date:** `2026-12-09`
**Author:** `Marco Costanza <kmarco.costanza@gmail.com>`

---

## 1. P0 — Hardware Environment & Baseline Capture

Captured on the target laptop (fresh GitHub checkout, no external game project content folders such as `MetallariVsTruzzi/Content/Data` present locally):

| Parameter | Value |
|---|---|
| OS | Windows |
| CPU | 11th Gen Intel(R) Core(TM) i5-1145G7 @ 2.60GHz (4 cores / 8 logical processors) |
| RAM | 15.73 GB |
| GPU | Intel(R) Iris(R) Xe Graphics (Driver `32.0.101.7088`, ~2.0 GB reported adapter RAM) |
| Display | 1920x1080 @ 60 Hz |
| Toolchain | `rustc 1.100.1 (20ddd0171 2026-11-25)` / `cargo 1.100.1` |
| Build Profile | `release` (CLI benchmarks), `test` (workspace unit/integration suites) |

Raw baseline and post-optimization JSON artifacts are stored in:
- `docs/benchmarks/mandato11_baseline/` (`environment.json`, `arch_before.json`, `gameplay_before.json`, `render_before.json`, `validate_render_before.json`)
- `docs/benchmarks/mandato11_after/` (`arch_after.json`, `gameplay_after.json`, `render_after.json`, `validate_render_after.json`)

*Note:* `validate-gameplay` requires external on-disk project files (`Content/Data/items.json`, `abilities.json`), which are absent on this fresh laptop checkout; all engine-level gameplay unit & integration tests (125 unit + 5 integration) run self-contained.

---

## 2. Verified Audit: Confirmed vs. Disproved Issues

### Confirmed Issues (Fixed)
1. **P1 — Unconditional `PresentModeKHR::FIFO`**: `vulkan_helpers/mod.rs:135` hardcoded `FIFO`, never calling `get_physical_device_surface_present_modes()`. `engine_runtime/src/main.rs:87` had `#[allow(dead_code)] vsync: bool`, ignoring packager settings.
2. **P2 — Strictly 1 Frame-in-Flight**: `VulkanRenderer` owned 1 `command_buffer`, 1 `in_flight` fence, 1 `image_available`/`render_finished` semaphore, single in-place `scene_ubo`/`skin_ubo`, and single dynamic UI/particle `GrowableGpuBuffer`s. `queue_present` silently discarded `ERROR_OUT_OF_DATE_KHR` / `SUBOPTIMAL_KHR`.
3. **P3 — Misplaced Profiler `begin_frame()` & Missing Standalone Integration**: `pie_loop.rs:2276` called `begin_frame()` 1,986 lines into `step_pie_and_simulation()`, discarding all prior simulation scopes and misreporting frame time. `engine_runtime` never called `begin_frame()`/`end_frame()`, causing unbounded scope accumulation.
4. **P4 — Duplicated Simulation Loops & Unused `SystemScheduler`**: `pie_loop.rs` and `engine_runtime/src/main.rs` duplicated `process_impact_vfx_events()` and `process_fracture_events()` line-for-line, while `SystemScheduler` in `engine_core::ecs` had zero runtime/editor callers.
5. **P5 — Game-Specific Hardcoding**: Found hardcoded `"truzzo"`, `"remy"`, `"zombie"`, `"guitar"` filters in `action_rpg_pie.rs`, `"Samurai Edge"` HUD/toast strings in `engine_runtime`, and Palermo-only `GeoOrigin` constructor in `geo_lidar.rs`.
6. **P6 — Mandatory Plugin Dependencies**: `engine_runtime/Cargo.toml` and `engine_cli/Cargo.toml` unconditionally linked `plugin_prerendered_bg` and `plugin_survival_horror`.
7. **P7 — Unwired GPU-Driven Modules**: `gpu_driven.rs`, `meshlets.rs`, `render_graph.rs`, and `virtual_texture.rs` were CLI-benchmark-only (L2), while `shadow_cache.rs` was live in `VulkanRenderer` (L5).
8. **P8 — Runtime GPU Stalls**: `ensure_mesh_uploaded()` caused 2 `queue_wait_idle()` stalls per static mesh; `upload_ui_texture()` executed both `device_wait_idle()` and `queue_wait_idle()` on every dirty egui texture/font glyph.
9. **P9 — 10k Entity Spawn Regression (34.36 ms on i5-1145G7)**: `World::default()` initialized `accel.built = true`, forcing eager secondary-index maintenance across 5 unreserved `HashMap`s + 2 `String` clones per entity on every `spawn()`, plus redundant `contains_key` and double handle allocation in `spawn_with_handle()`.
10. **P10 — Dual Mesh Store Duplication & Aliasing Bug**: `register_mesh_shared()` deep-cloned `MeshData` into both `AssetRegistry` and legacy `ctx.meshes`; `VulkanRenderer` ignored `AssetRegistry`; `AssetRegistry::register_mesh()` unmapped deduplicated sibling aliases when replacing a name.
11. **P11 — Bare-Handed Kick == Punch Bug**: `advanced_combat.rs:852-856` routed `ComboInputKind::KickOrSpecial` into wildcard `_ => &graph.entry_light`, returning `"mvt_jab_sx"` for both punch and kick, while `validate_gameplay.rs` never asserted `kick_node != punch_node`.
12. **P12 — Editor Idle Spin & Per-Frame Allocations**: Unconditional `ControlFlow::Poll` + `request_redraw()`, 3D VFX rebuilds on hidden 2D tabs, 6.25 Hz idle JSON undo serialization, and per-frame `to_lowercase()` allocations in Outliner sort.

### Disproved / Clarified
- **No hardcoded 60 FPS software cap**: Neither Editor nor Runtime imposed a software 60 FPS cap (`fps_cap` defaulted to `0`). The 60 Hz cap was strictly caused by hardcoded `vk::PresentModeKHR::FIFO`.
- **`shadow_cache.rs` IS live**: Unlike `gpu_driven.rs`/`meshlets.rs`/`render_graph.rs`/`virtual_texture.rs`, `ShadowAtlasCache` is actively wired into `VulkanRenderer::render_frame`.

---

## 3. Architecture Before vs. After & Migrated Modules

| Area | Before (`bf4027e`) | After (Mandato 11) |
|---|---|---|
| **Presentation & Pacing (P1)** | Hardcoded `FIFO`; `vsync` dead in runtime; `PowerMode::MaxPerformance` capped at 240; coarse `thread::sleep` | Shared `FramePacingConfig` + `PresentModePreference` (`Auto`/`FIFO`/`FIFO_RELAXED`/`MAILBOX`/`IMMEDIATE`), surface mode query with driver fallback diagnostics, hybrid sleep+spin `pace_frame_limiter`, `0` = true Unlimited, wired across Packager, Runtime, Editor & PIE |
| **Vulkan Multi-Frame (P2)** | 1 cmd buffer, 1 fence, 1 present semaphore, static UBO | Configurable `1..=3` `FrameContext` ring (`MAX_FRAMES_IN_FLIGHT = 3`), `UNIFORM_BUFFER_DYNAMIC` for `scene_ubo` & `skin_ubo` (zero material descriptor duplication), per-swapchain-image `render_finished_sems` & `images_in_flight`, per-slot timestamp queries, `OUT_OF_DATE`/`SUBOPTIMAL` recovery |
| **Profiler (P3)** | `begin_frame()` called mid-PIE; absent in `engine_runtime`; `String` allocs per scope | `begin_frame()` at top of `RedrawRequested` in both Editor & Runtime; zero-alloc `Cow<'static, str>` scopes; explicit `sim_dt_ms`, `cpu_active_ms`, `gpu_wait_ms`, `fence_wait_ms`, `acquire_wait_ms`, `present_wait_ms`, `frame_limiter_sleep_ms`; configurable Flight Recorder |
| **Unified Runtime (P4)** | Duplicated impact VFX & fracture loops; `SystemScheduler` unused | Shared `engine_gameplay::session::GameSession` owning `SystemScheduler` + `DebrisBudgetManager` + unified `drain_impact_vfx` & `process_fracture_events`, used by both PIE and Standalone Runtime (-173 duplicated lines) |
| **Decoupling & Optional Plugins (P5/P6)** | Mandatory plugin deps; hardcoded `"truzzo"`/`"Samurai Edge"`/Palermo-only `GeoOrigin` | Tag-based minimap filtering, generic `GeoOrigin::from_lat_lon`, generic runtime sidearm HUD; `plugin_prerendered_bg` & `plugin_survival_horror` optional Cargo features in `engine_runtime` & `engine_cli` + `--no-default-features` packager isolation |
| **Scene Cache & Async Uploads (P7/P8)** | Per-mesh 2x `queue_wait_idle`, per-UI-texture `device_wait_idle` + `queue_wait_idle` | `RenderSceneCache` (numeric `MeshId`/`MaterialId`, live `GpuInstanceRecord` export), `AsyncUploadScheduler` (budgeted & cancellable), fenced single-submit VB+IB upload (`create_device_local_buffer_pair_fenced`), deferred `UiTexture` retirement |
| **ECS & Asset Store (P9/P10)** | Eager `WorldAccel` on every `spawn()`; dual RAM copy; alias eviction bug | Lazy `WorldAccel` (`accel.built = false`) + `spawn_batch()`; `register_mesh_authoritative()` + `get_mesh_shared()` + alias-safe `AssetRegistry::register_mesh()`; `VulkanRenderer` reads `AssetRegistry` first |
| **Gameplay & Editor (P11/P12)** | Kick aliased punch; 100% idle busy-poll; idle JSON undo; Outliner `String` allocs | `ComboGraphAsset::resolve_entry_node()` + `entry_kick` + validation assert; idle `ControlFlow::WaitUntil(50ms)` vs uncapped PIE `Poll`; hidden-tab VFX skip; input-gated undo; zero-alloc Outliner sort |

---

## 4. Comparative Release Benchmarks (Before vs. After — Same Hardware)

| Benchmark Metric (`--release`, i5-1145G7) | Baseline (`bf4027e`) | After (Mandato 11) | Delta |
|---|---:|---:|---:|
| `ecs_world_10k.spawn_10k_ms` | `34.36 ms` | **`17.64 ms`** | **-48.7% (1.95x faster)** |
| `ecs_world_10k.world_matrix_10k_120f_avg_ms` | `0.851 ms` | **`0.604 ms`** | **-29.0%** |
| `ecs_world_10k.world_matrix_10k_120f_p99_ms` | `7.430 ms` | **`1.263 ms`** | **-83.0%** |
| `ecs_world_10k.find_by_tag_200_ms` (250k matches) | `21.04 ms` | **`15.52 ms`** | **-26.2%** |
| `ecs_world_10k.undo_delta_32_on_5k_ms` | `0.069 ms` | **`0.046 ms`** | **-33.7%** |
| `profiler_overhead.per_frame_us` (25 scopes/frame) | `7.04 µs` | **`5.12 µs`** | **-27.3%** |
| `blueprint_runtime.ticks_2000_total_ms` | `8.55 ms` | **`6.90 ms`** | **-19.2%** |
| `gameplay.attribute_tick_1000_actors_x60_frames_ms` | `152.15 ms` | **`42.87 ms`** | **-71.8%** |
| `gameplay.combat_and_gas_500v500_x60_frames_ms` | `11.72 ms` | **`5.89 ms`** | **-49.8%** |
| `gameplay.interaction_spatial_10k_x1000_ms` | `5.95 ms` | **`1.98 ms`** | **-66.7%** |
| `render.total_benchmark_ms` (CPU) | `21.19 ms` | **`10.36 ms`** | **-51.1%** |
| `validate_render.total_validation_ms` (11 SPIR-V) | `25.48 ms` | **`2.47 ms`** | **ALL PASSED** |

*(Note: `find_by_name_1k_ms` includes the one-time lazy `WorldAccel::rebuild_full()` cost on first query after 10k spawns: `13.15 ms` first-query batch vs `0.75 ms` pre-built; total `spawn + name_query + tag_query` dropped from `56.15 ms` to `46.31 ms` while pure spawn/streaming workloads improved nearly 2x.)*

---

## 5. P13 — Verified Feature Maturity Matrix (L0–L6)

| Subsystem | Maturity | Benchmark Scope | Evidence / Status |
|---|---|---|---|
| ECS World, Lazy Accel, Typed Columns & UndoDelta | **L6** | CPU + Stress | `bench-arch` 10k entities, 42/42 `engine_core` tests |
| Vulkan 1.3 Multi-Frame (`FrameContext` 1..3), Dynamic UBO & PresentMode | **L5** | Live Vulkan | Compiles & tested; dynamic `FIFO`/`MAILBOX`/`IMMEDIATE`/`FIFO_RELAXED` |
| Shadow Atlas Cache (`shadow_cache.rs`) | **L5** | Live Vulkan | Active in `render_frame.rs`, skips unchanged depth passes |
| Profiler, Wait Breakdown & Flight Recorder | **L6** | Live + Bench | Active in Editor, PIE & Standalone; 5.12 µs/frame overhead |
| Unified `GameSession` + `SystemScheduler` | **L5** | PIE + Runtime | Shared fracture, impact VFX & scheduler parity verified |
| Optional Plugin Cargo Features (`engine_runtime`, `engine_cli`, Packager) | **L5** | Compile + Package | `--no-default-features` verified clean on runtime & CLI |
| Async Upload Scheduler & Fenced Batched Uploads | **L4** | Live + Unit | Zero `device_wait_idle` on UI textures; single fenced VB+IB upload |
| `RenderSceneCache` (Numeric IDs + `GpuInstanceRecord` Export) | **L4** | Live + Unit | Populated per frame in `render_frame.rs` |
| GPU-Driven Compute Cull / Indirect Draw (`gpu_driven.rs`) | **L2** | CPU + SPIR-V | Shader compiles to SPIR-V & CPU bench passes; live `vkCmdDrawIndexedIndirect` pending |
| Virtual Geometry Meshlets (`meshlets.rs`) | **L2** | CPU Bench | Cone culling benchmarked; GPU meshlet draw pass pending |
| Render Graph (`render_graph.rs`) & Virtual Texturing (`virtual_texture.rs`) | **L2** | CPU Bench | Compiler/aliasing/LRU verified in CLI; live Vulkan pass wiring pending |
| GPU Skinning (`gpu_skinning.rs`) | **L3** | Vulkan UBO | Dynamic `skin_ubo` bound at binding 8; characters still default to CPU skinning path |
| Gameplay Framework (GAS, Combat, Kick/Punch, Vehicles, Locomotion) | **L6** | Unit + Stress | 125/125 unit + 5/5 integration tests; kick/punch bug fixed |

---

## 6. Residual Limitations & Next Incremental Steps

1. **External Game Projects Not Present Locally:** `MetallariVsTruzzi` `Content/Data` assets were not present on this laptop, so live scene profiling of that specific game could not be recorded here.
2. **Legacy `ctx.meshes.write()` Callers:** 57 legacy write sites remain across importers/demos for backwards compatibility while `VulkanRenderer` now resolves `AssetRegistry` first; migrate remaining callers progressively to `register_mesh_authoritative()`.
3. **Live GPU Indirect Draw & Compute Culling:** `RenderSceneCache::gpu_instances` now exports `GpuInstanceRecord` every frame; the next step is wiring a Vulkan compute dispatch + `vkCmdDrawIndexedIndirect` pass on top of it.
4. **Editor `engine_editor` Optional Plugins:** `engine_runtime` and `engine_cli` now compile cleanly with `--no-default-features`; migrating `EditorApp`'s concrete plugin UI panels to trait-based editor extension hooks will enable `--no-default-features` on `engine_editor` as well.
