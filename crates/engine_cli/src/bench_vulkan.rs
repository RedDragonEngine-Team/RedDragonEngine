//! Real End-to-End Live Vulkan 1.3 GPU FPS & Frame-Pacing Benchmark (`engine-cli bench-vulkan`, Mandato 11B §12).
//!
//! Creates a real native Windows `winit` window and live `VulkanRenderer` on the host GPU,
//! executing actual Vulkan render passes, compute frustum culling, `vkCmdDrawIndexedIndirect`,
//! GPU hardware timestamp queries, and real swapchain presentation across:
//! - V-Sync ON (`FIFO`) vs V-Sync OFF Unlimited (`IMMEDIATE`/`MAILBOX`) vs Custom Cap (120 FPS)
//! - 1 vs 2 vs 3 Frames-in-Flight
//! - Traditional `vkCmdDrawIndexed` vs Live GPU-Driven Compute Cull + `vkCmdDrawIndexedIndirect`
//! - Minimal scene vs 1,000-instance 3D scene

use anyhow::Result;
use engine_core::camera::Camera;
use engine_core::perf_budget::{
    analyze_frame_pacing, pace_frame_limiter, FramePacingConfig, PresentModePreference,
};
use engine_core::world::{Entity, Transform};
use engine_core::EngineContext;
use engine_render::vulkan_helpers::present_mode_name;
use engine_render::vulkan_renderer::VulkanRenderer;
use glam::Vec3;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

struct ScenarioSpec {
    name: &'static str,
    entity_count: usize,
    /// Percentage of entities mutated per frame via `World::set_transform` (0 = static, 1 = 1%, 10 = 10%, Mandato 11E §24).
    dirty_percent: usize,
    pacing: FramePacingConfig,
    gpu_driven_indirect: bool,
    warmup_frames: usize,
    measure_frames: usize,
}

fn populate_scene(ctx: &EngineContext, entity_count: usize, urban_synthetic: bool) {
    // Register additional procedural mesh variants so benchmarks test diverse geometries, not just 1 mesh (Mandato 11C §2)
    if !ctx.contains_mesh("proc_pillar") {
        ctx.insert_mesh(
            "proc_pillar",
            engine_core::mesh::MeshData::sphere(0.65, 16, 24),
        );
    }
    if !ctx.contains_mesh("proc_spire") {
        ctx.insert_mesh(
            "proc_spire",
            engine_core::mesh::MeshData::plane(2.4, 2.4, 6),
        );
    }
    if !ctx.contains_mesh("proc_block") {
        ctx.insert_mesh("proc_block", engine_core::mesh::MeshData::cube(1.8));
    }

    let mut w = ctx.world.write();
    w.entities.clear();
    w.invalidate_caches();
    w.spawn(
        Entity::new("Floor")
            .with_mesh("plane", "default")
            .with_transform(Transform::from_xyz(0.0, -0.5, 0.0)),
    );
    let side = (entity_count as f32).sqrt().ceil().max(1.0) as usize;
    let meshes = ["cube", "sphere", "proc_pillar", "proc_spire", "proc_block"];
    let mats = ["metal", "wood", "rock", "glass", "default"];
    let mut batch = Vec::with_capacity(entity_count);
    for i in 0..entity_count {
        let gx = (i % side) as f32 - (side as f32 * 0.5);
        let gz = (i / side) as f32 - (side as f32 * 0.5);
        let mesh = meshes[i % meshes.len()];
        let mat = mats[(i / 3) % mats.len()];
        let mut tf = if urban_synthetic {
            // Representative synthetic urban grid: streets, varied building heights, balconies/props, vehicles
            let street_gap_x = ((i % side) / 4) as f32 * 4.5;
            let street_gap_z = ((i / side) / 4) as f32 * 4.5;
            let h = 1.0 + ((i * 7) % 12) as f32 * 0.7;
            Transform {
                position: Vec3::new(gx * 3.2 + street_gap_x, h * 0.5, gz * 3.2 + street_gap_z),
                rotation: glam::Quat::IDENTITY,
                scale: Vec3::new(1.0 + (i % 3) as f32 * 0.4, h, 1.0 + (i % 2) as f32 * 0.4),
            }
        } else {
            Transform::from_xyz(gx * 2.2, 0.5 + (i % 5) as f32 * 0.3, gz * 2.2)
        };
        if i % 97 == 0 {
            // Mix in very large & very small objects for culling parity validation (Mandato 11C §4)
            tf.scale = if i % 2 == 0 {
                Vec3::splat(4.5)
            } else {
                Vec3::splat(0.15)
            };
        }
        batch.push(
            Entity::new(format!("Inst_{i}"))
                .with_mesh(mesh, mat)
                .with_transform(tf),
        );
    }
    w.spawn_batch(batch);
    w.prepare_indexes();
}

struct VulkanBenchRunner {
    out_path: Option<std::path::PathBuf>,
    report: Option<Value>,
    validation_smoke: bool,
}

impl ApplicationHandler for VulkanBenchRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Hidden 1280x720 window (never pops up or steals focus while keeping full Vulkan swapchain extent!)
        let attrs = Window::default_attributes()
            .with_title("RedDragonEngine — Live Vulkan 1.3 GPU Benchmark")
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_visible(false);
        let win = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("create benchmark window"),
        );
        let sz = win.inner_size();

        let initial_pacing = FramePacingConfig {
            vsync: false,
            present_mode: PresentModePreference::Auto,
            fps_cap: 0,
            low_latency: false,
            background_throttling: false,
            background_fps_cap: 0,
            frames_in_flight: 2,
        };
        let mut renderer = VulkanRenderer::new_with_pacing(
            win.as_ref(),
            sz.width.max(1),
            sz.height.max(1),
            initial_pacing,
        )
        .expect("Failed to initialize live VulkanRenderer for bench-vulkan");

        let gpu_name = renderer.gpu_name.clone();
        let supported_modes: Vec<String> = renderer
            .supported_present_modes
            .iter()
            .map(|&m| present_mode_name(m).to_string())
            .collect();
        let mdi_supported = renderer
            .gpu_driven_pass
            .as_ref()
            .map(|p| p.multi_draw_indirect_supported)
            .unwrap_or(false);

        let ctx = EngineContext::new();
        ctx.logger.set_stdout(false);
        let mut camera = Camera::default();
        camera.position = Vec3::new(0.0, 18.0, 32.0);
        camera.target = Vec3::new(0.0, 0.0, 0.0);

        let make_pacing =
            |vsync: bool, mode: PresentModePreference, fps_cap: u32, low_lat: bool, fif: u32| {
                FramePacingConfig {
                    vsync,
                    present_mode: mode,
                    fps_cap,
                    low_latency: low_lat,
                    background_throttling: false,
                    background_fps_cap: 0,
                    frames_in_flight: fif,
                }
            };
        let mut scenarios = vec![
            ScenarioSpec {
                name: "minimal_vsync_fifo_2fif",
                entity_count: 16,
                dirty_percent: 0,
                pacing: make_pacing(true, PresentModePreference::Fifo, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 10,
                measure_frames: 60,
            },
            ScenarioSpec {
                name: "minimal_unlimited_2fif",
                entity_count: 16,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 15,
                measure_frames: 120,
            },
            ScenarioSpec {
                name: "minimal_custom_cap_120fps_2fif",
                entity_count: 16,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 120, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 10,
                measure_frames: 90,
            },
            ScenarioSpec {
                name: "scene_1000_traditional_cpu_cull_2fif",
                entity_count: 1000,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: false,
                warmup_frames: 15,
                measure_frames: 120,
            },
            ScenarioSpec {
                name: "scene_1000_gpu_driven_indirect_2fif",
                entity_count: 1000,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 15,
                measure_frames: 120,
            },
            ScenarioSpec {
                name: "scene_1000_gpu_driven_1fif",
                entity_count: 1000,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, true, 1),
                gpu_driven_indirect: true,
                warmup_frames: 15,
                measure_frames: 120,
            },
            ScenarioSpec {
                name: "scene_1000_gpu_driven_3fif",
                entity_count: 1000,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 3),
                gpu_driven_indirect: true,
                warmup_frames: 15,
                measure_frames: 120,
            },
            ScenarioSpec {
                name: "scale_5000_static_gpu_driven_2fif",
                entity_count: 5_000,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 8,
                measure_frames: 60,
            },
            ScenarioSpec {
                name: "scale_10000_static_gpu_driven_2fif",
                entity_count: 10_000,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 8,
                measure_frames: 60,
            },
            ScenarioSpec {
                name: "dynamic_10000_1pct_dirty_gpu_driven",
                entity_count: 10_000,
                dirty_percent: 1,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 6,
                measure_frames: 45,
            },
            ScenarioSpec {
                name: "dynamic_10000_10pct_dirty_gpu_driven",
                entity_count: 10_000,
                dirty_percent: 10,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 6,
                measure_frames: 45,
            },
            ScenarioSpec {
                name: "scale_25000_static_gpu_driven_2fif",
                entity_count: 25_000,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 6,
                measure_frames: 45,
            },
            ScenarioSpec {
                name: "scale_50000_static_gpu_driven_2fif",
                entity_count: 50_000,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 5,
                measure_frames: 30,
            },
            ScenarioSpec {
                name: "scale_100000_static_gpu_driven_2fif",
                entity_count: 100_000,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 5,
                measure_frames: 30,
            },
            ScenarioSpec {
                name: "synthetic_urban_2500_traditional",
                entity_count: 2_500,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: false,
                warmup_frames: 8,
                measure_frames: 60,
            },
            ScenarioSpec {
                name: "synthetic_urban_2500_gpu_driven",
                entity_count: 2_500,
                dirty_percent: 0,
                pacing: make_pacing(false, PresentModePreference::Auto, 0, false, 2),
                gpu_driven_indirect: true,
                warmup_frames: 8,
                measure_frames: 60,
            },
        ];
        if self.validation_smoke {
            scenarios.retain(|scenario| {
                matches!(
                    scenario.name,
                    "minimal_vsync_fifo_2fif"
                        | "scene_1000_traditional_cpu_cull_2fif"
                        | "scene_1000_gpu_driven_1fif"
                        | "scene_1000_gpu_driven_3fif"
                        | "dynamic_10000_1pct_dirty_gpu_driven"
                )
            });
            for scenario in &mut scenarios {
                scenario.warmup_frames = 4;
                scenario.measure_frames = 8;
            }
        }

        let mut results = Vec::new();
        let mut last_scene_key: (usize, bool) = (usize::MAX, false);
        let mut scene_entity_ids: Vec<engine_core::world::EntityId> = Vec::new();

        for spec in &scenarios {
            let is_urban = spec.name.starts_with("synthetic_urban_");
            if (spec.entity_count, is_urban) != last_scene_key {
                populate_scene(&ctx, spec.entity_count, is_urban);
                scene_entity_ids = ctx.world.read().entities.keys().copied().collect();
                last_scene_key = (spec.entity_count, is_urban);
            }
            renderer
                .set_frame_pacing(spec.pacing.clone())
                .expect("configure Vulkan frame pacing");
            renderer.gpu_driven_indirect_enabled = spec.gpu_driven_indirect;
            renderer.render_path_mode = if spec.gpu_driven_indirect {
                engine_render::vulkan_renderer::gpu_driven_pass::RenderPathMode::GpuDrivenInstanced
            } else {
                engine_render::vulkan_renderer::gpu_driven_pass::RenderPathMode::TraditionalCpu
            };

            let total_frames = spec.warmup_frames + spec.measure_frames;
            let mut frame_times_ms = Vec::with_capacity(spec.measure_frames);
            let mut gpu_times_ms = Vec::with_capacity(spec.measure_frames);
            let mut fence_waits_ms = Vec::with_capacity(spec.measure_frames);
            let mut acquire_waits_ms = Vec::with_capacity(spec.measure_frames);
            let mut present_waits_ms = Vec::with_capacity(spec.measure_frames);
            let mut limiter_sleeps_ms = Vec::with_capacity(spec.measure_frames);
            let mut world_extracts_ms = Vec::with_capacity(spec.measure_frames);
            let mut batch_updates_ms = Vec::with_capacity(spec.measure_frames);
            let mut shadow_preps_ms = Vec::with_capacity(spec.measure_frames);
            let mut last_draw_calls = 0u32;

            let mut wall_start = Instant::now();
            for f in 0..total_frames {
                if f == spec.warmup_frames {
                    wall_start = Instant::now();
                }
                if spec.dirty_percent > 0 && !scene_entity_ids.is_empty() {
                    let count_to_move = ((spec.entity_count * spec.dirty_percent) / 100)
                        .max(1)
                        .min(scene_entity_ids.len());
                    let mut w = ctx.world.write();
                    for i in 0..count_to_move {
                        let eid = scene_entity_ids[i];
                        if let Some(mut tf) = w.get(eid).map(|e| e.transform) {
                            tf.position.y = 0.5 + ((f + i) as f32 * 0.1).sin() * 0.4;
                            w.set_transform(eid, tf);
                        }
                    }
                }
                let f_t0 = Instant::now();
                let angle = (f as f32) * 0.02;
                camera.position = Vec3::new(angle.sin() * 28.0, 16.0, angle.cos() * 28.0);
                ctx.profiler.begin_frame();
                ctx.profiler.set_sim_dt_ms(16.666);
                renderer
                    .render_frame(&ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)
                    .expect("render Vulkan benchmark frame");
                let sleep_ms = pace_frame_limiter(f_t0, spec.pacing.effective_fps_cap(true));
                ctx.profiler.set_frame_limiter_sleep_ms(sleep_ms);
                let fm = ctx.profiler.end_frame();
                if f >= spec.warmup_frames {
                    frame_times_ms.push(fm.total_frame_ms as f32);
                    gpu_times_ms.push(fm.gpu_frame_ms);
                    fence_waits_ms.push(fm.fence_wait_ms);
                    acquire_waits_ms.push(fm.acquire_wait_ms);
                    present_waits_ms.push(fm.present_wait_ms);
                    limiter_sleeps_ms.push(fm.frame_limiter_sleep_ms);
                    world_extracts_ms.push(renderer.scene_cache.last_world_extract_ms);
                    batch_updates_ms.push(renderer.scene_cache.last_batch_update_ms);
                    shadow_preps_ms.push(renderer.scene_cache.last_shadow_prep_ms);
                    last_draw_calls = fm.draw_calls;
                }
            }
            let wall_secs = wall_start.elapsed().as_secs_f64().max(1e-6);
            let avg_fps = (spec.measure_frames as f64) / wall_secs;
            let pacing_rep = analyze_frame_pacing(&frame_times_ms);
            let avg_of = |v: &[f64]| {
                if v.is_empty() {
                    0.0
                } else {
                    v.iter().sum::<f64>() / v.len() as f64
                }
            };
            let gdp_stats = renderer.gpu_driven_pass.as_ref().map(|p| {
                json!({
                    "dispatched_instances": p.last_dispatched_instances,
                    "gpu_visible_instances": p.last_gpu_visible_instances,
                    "cpu_visible_instances": p.last_cpu_visible_instances,
                    "culling_parity_delta": p.last_culling_parity_delta,
                    "batch_count": p.last_batch_count,
                    "vulkan_draw_calls": p.last_vulkan_draw_calls,
                    "indirect_cmds": p.last_indirect_cmds,
                    "instance_capacity": p.instance_capacity,
                    "indirect_cmd_capacity": p.indirect_cmd_capacity,
                    "buffer_resizes": p.buffer_resizes,
                    "buffer_shrinks": p.buffer_shrinks,
                    "state_binds": p.last_state_binds,
                    "ssbo_uploads_skipped_static": p.ssbo_uploads_skipped_static,
                    "partial_ssbo_updates": p.partial_ssbo_updates,
                    "full_ssbo_uploads": p.full_ssbo_uploads,
                    "last_frame_upload_bytes": p.last_frame_upload_bytes,
                    "total_dispatches": p.total_dispatches,
                    "total_indirect_draws": p.total_indirect_draws,
                })
            });

            results.push(json!({
                "scenario": spec.name,
                "dirty_percent": spec.dirty_percent,
                "synthetic_urban_representative": is_urban,
                "entity_count": spec.entity_count,
                "gpu_driven_indirect": spec.gpu_driven_indirect,
                "frames_in_flight": renderer.active_frames_in_flight(),
                "active_present_mode": renderer.present_mode_label(),
                "present_mode_limitation": renderer.present_mode_limitation,
                "measured_frames": spec.measure_frames,
                "avg_fps": avg_fps,
                "frame_avg_ms": pacing_rep.avg_ms,
                "frame_p50_ms": pacing_rep.p50_ms,
                "frame_p95_ms": pacing_rep.p95_ms,
                "frame_p99_ms": pacing_rep.p99_ms,
                "one_percent_low_fps": pacing_rep.one_percent_low_fps,
                "gpu_timestamp_avg_ms": avg_of(&gpu_times_ms),
                "world_extract_avg_ms": avg_of(&world_extracts_ms),
                "batch_update_avg_ms": avg_of(&batch_updates_ms),
                "shadow_prep_avg_ms": avg_of(&shadow_preps_ms),
                "scene_cache": {
                    "full_rebuilds": renderer.scene_cache.full_rebuilds,
                    "incremental_updates": renderer.scene_cache.incremental_updates,
                    "static_cache_hits": renderer.scene_cache.static_cache_hits,
                    "last_dirty_entities": renderer.scene_cache.last_dirty_entities,
                },
                "fence_wait_avg_ms": avg_of(&fence_waits_ms),
                "acquire_wait_avg_ms": avg_of(&acquire_waits_ms),
                "present_wait_avg_ms": avg_of(&present_waits_ms),
                "limiter_sleep_avg_ms": avg_of(&limiter_sleeps_ms),
                "draw_calls": last_draw_calls,
                "render_graph_passes": renderer.last_render_graph_passes,
                "render_graph_compilations": renderer.render_graph_compilations,
                "gpu_driven": gdp_stats,
                "staging_ring_async_submits": renderer.staging_ring.total_async_submits,
                "staging_ring_backpressure_waits": renderer.staging_ring.backpressure_waits,
                "vram_stats": {
                    "allocated_mb": renderer.vram_stats().allocated_bytes as f64 / (1024.0 * 1024.0),
                    "device_local_mb": renderer.vram_stats().device_local_bytes as f64 / (1024.0 * 1024.0),
                }
            }));
        }

        // Mandato 11C §8: Live VulkanStagingRing Streaming Stress Test (24 unique meshes + 1 oversized >16 MiB mesh!)
        let stress_t0 = Instant::now();
        let submits_before = renderer.staging_ring.total_async_submits;
        let bytes_before = renderer.staging_ring.total_bytes_staged;
        let bp_before = renderer.staging_ring.backpressure_waits;
        let chunked_before = renderer.staging_ring.oversized_chunked_submits;
        {
            let mut w = ctx.world.write();
            w.entities.clear();
            w.invalidate_caches();
            for m_idx in 0..24 {
                let mname = format!("stream_mesh_{m_idx}");
                // High-subdivision unique spheres (~500 KB each) to saturate the 16 MiB ring!
                let mesh = engine_core::mesh::MeshData::sphere(1.0 + m_idx as f32 * 0.05, 48, 64);
                ctx.insert_mesh(mname.clone(), mesh);
                w.spawn(
                    Entity::new(format!("StreamEnt_{m_idx}"))
                        .with_mesh(mname, "metal")
                        .with_transform(Transform::from_xyz(
                            (m_idx % 6) as f32 * 3.0,
                            1.0,
                            (m_idx / 6) as f32 * 3.0,
                        )),
                );
            }
            // Oversized mesh (>16 MiB vertex+index payload!) to exercise chunked ring fallback!
            let oversized = engine_core::mesh::MeshData::plane(40.0, 40.0, 420);
            ctx.insert_mesh("stream_oversized_20mb", oversized);
            w.spawn(
                Entity::new("OversizedTerrainTile")
                    .with_mesh("stream_oversized_20mb", "rock")
                    .with_transform(Transform::from_xyz(0.0, -2.0, 0.0)),
            );
            w.prepare_indexes();
        }
        renderer
            .render_frame(&ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)
            .expect("render Vulkan staging stress frame");
        let stress_ms = stress_t0.elapsed().as_secs_f64() * 1000.0;
        let bytes_staged = renderer
            .staging_ring
            .total_bytes_staged
            .saturating_sub(bytes_before);
        let mb_staged = bytes_staged as f64 / (1024.0 * 1024.0);
        let throughput_mb_s = if stress_ms > 0.0 {
            mb_staged / (stress_ms / 1000.0)
        } else {
            0.0
        };
        let staging_stress = json!({
            "unique_meshes_streamed": 25,
            "includes_oversized_gt_16mb": true,
            "async_submits": renderer.staging_ring.total_async_submits.saturating_sub(submits_before),
            "oversized_chunked_submits": renderer.staging_ring.oversized_chunked_submits.saturating_sub(chunked_before),
            "backpressure_waits": renderer.staging_ring.backpressure_waits.saturating_sub(bp_before),
            "bytes_staged_mb": mb_staged,
            "peak_in_flight_mb": renderer.staging_ring.peak_in_flight_bytes as f64 / (1024.0 * 1024.0),
            "total_time_ms": stress_ms,
            "throughput_mb_s": throughput_mb_s,
        });

        let screenshot_validation = self.validation_smoke.then(|| {
            let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default().as_nanos();
            let path = std::env::temp_dir().join(format!(
                "red-dragon-vulkan-screenshot-{}-{nonce}.png", std::process::id(),
            ));
            let expected = (renderer.extent.width, renderer.extent.height);
            renderer.request_screenshot_png(&ctx, &path).expect("queue screenshot from an acquired frame");
            assert!(!path.exists(), "PNG must wait for a rendered frame");
            for _ in 0..(2 * renderer.active_frames_in_flight() + 3) {
                renderer.render_frame(&ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)
                    .expect("render frame for screenshot validation");
                if path.is_file() {
                    break;
                }
            }
            let png_bytes = std::fs::metadata(&path).map(|metadata| metadata.len());
            let decoded = image::open(&path);
            let _ = std::fs::remove_file(&path);
            let png_bytes = png_bytes.expect("frame screenshot was not written");
            let image = decoded.expect("decode frame screenshot PNG").to_rgba8();
            assert_eq!(image.dimensions(), expected);
            let first = *image.get_pixel(0, 0);
            assert!(image.pixels().any(|pixel| *pixel != first), "frame screenshot is uniform");
            json!({ "saved": true, "width": expected.0, "height": expected.1, "png_bytes": png_bytes })
        });
        let mut report = json!({
            "benchmark": "live_vulkan_1_3_gpu_11e_persistent_incremental_scene",
            "gpu_name": gpu_name,
            "resolution": format!("{}x{}", renderer.extent.width, renderer.extent.height),
            "supported_present_modes": supported_modes,
            "multi_draw_indirect_supported": mdi_supported,
            "draw_indirect_first_instance_supported": renderer.gpu_driven_pass.as_ref().map(|p| p.draw_indirect_first_instance_supported).unwrap_or(false),
            "validation_layers_active": renderer.validation_layers_active,
            "validation_smoke": self.validation_smoke,
            "render_graph_total_compilations": renderer.render_graph_compilations,
            "staging_ring_stress_test": staging_stress,
            "scenarios": results,
        });
        if let Some(screenshot) = screenshot_validation {
            report["screenshot"] = screenshot;
        }

        let pretty = serde_json::to_string_pretty(&report).unwrap_or_default();
        println!("{}", pretty);
        if let Some(ref p) = self.out_path {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(p, &pretty);
        }
        self.report = Some(report);
        event_loop.exit();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            event_loop.exit();
        }
    }
}

pub fn run_vulkan_live_benchmark(out_path: Option<&Path>, validation_smoke: bool) -> Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = VulkanBenchRunner {
        out_path: out_path.map(|p| p.to_path_buf()),
        report: None,
        validation_smoke,
    };
    event_loop.run_app(&mut app)?;
    anyhow::ensure!(
        app.report.is_some(),
        "Vulkan benchmark exited before rendering"
    );
    Ok(())
}
