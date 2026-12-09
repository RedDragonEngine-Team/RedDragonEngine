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
use engine_core::perf_budget::{analyze_frame_pacing, pace_frame_limiter, FramePacingConfig, PresentModePreference};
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
    pacing: FramePacingConfig,
    gpu_driven_indirect: bool,
    warmup_frames: usize,
    measure_frames: usize,
}

fn populate_scene(ctx: &EngineContext, entity_count: usize) {
    let mut w = ctx.world.write();
    w.entities.clear();
    w.invalidate_caches();
    w.spawn(
        Entity::new("Floor")
            .with_mesh("plane", "default")
            .with_transform(Transform::from_xyz(0.0, -0.5, 0.0)),
    );
    let side = (entity_count as f32).sqrt().ceil().max(1.0) as usize;
    let mut batch = Vec::with_capacity(entity_count);
    for i in 0..entity_count {
        let gx = (i % side) as f32 - (side as f32 * 0.5);
        let gz = (i / side) as f32 - (side as f32 * 0.5);
        let mesh = if i % 3 == 0 { "sphere" } else { "cube" };
        let mat = match i % 4 {
            0 => "metal",
            1 => "wood",
            2 => "rock",
            _ => "default",
        };
        batch.push(
            Entity::new(format!("Inst_{i}"))
                .with_mesh(mesh, mat)
                .with_transform(Transform::from_xyz(gx * 2.2, 0.5 + (i % 5) as f32 * 0.3, gz * 2.2)),
        );
    }
    w.spawn_batch(batch);
    w.prepare_indexes();
}

struct VulkanBenchRunner {
    out_path: Option<std::path::PathBuf>,
    report: Option<Value>,
}

impl ApplicationHandler for VulkanBenchRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attrs = Window::default_attributes()
            .with_title("RedDragonEngine — Live Vulkan 1.3 GPU Benchmark")
            .with_inner_size(LogicalSize::new(1280.0, 720.0))
            .with_visible(true);
        let win = Arc::new(event_loop.create_window(attrs).expect("create benchmark window"));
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

        let scenarios = vec![
            ScenarioSpec {
                name: "minimal_vsync_fifo_2fif",
                entity_count: 16,
                pacing: FramePacingConfig {
                    vsync: true,
                    present_mode: PresentModePreference::Fifo,
                    fps_cap: 0,
                    low_latency: false,
                    background_throttling: false,
                    background_fps_cap: 0,
                    frames_in_flight: 2,
                },
                gpu_driven_indirect: true,
                warmup_frames: 10,
                measure_frames: 60,
            },
            ScenarioSpec {
                name: "minimal_unlimited_2fif",
                entity_count: 16,
                pacing: FramePacingConfig {
                    vsync: false,
                    present_mode: PresentModePreference::Auto,
                    fps_cap: 0,
                    low_latency: false,
                    background_throttling: false,
                    background_fps_cap: 0,
                    frames_in_flight: 2,
                },
                gpu_driven_indirect: true,
                warmup_frames: 15,
                measure_frames: 120,
            },
            ScenarioSpec {
                name: "minimal_custom_cap_120fps_2fif",
                entity_count: 16,
                pacing: FramePacingConfig {
                    vsync: false,
                    present_mode: PresentModePreference::Auto,
                    fps_cap: 120,
                    low_latency: false,
                    background_throttling: false,
                    background_fps_cap: 0,
                    frames_in_flight: 2,
                },
                gpu_driven_indirect: true,
                warmup_frames: 10,
                measure_frames: 90,
            },
            ScenarioSpec {
                name: "scene_1000_traditional_cpu_cull_2fif",
                entity_count: 1000,
                pacing: FramePacingConfig {
                    vsync: false,
                    present_mode: PresentModePreference::Auto,
                    fps_cap: 0,
                    low_latency: false,
                    background_throttling: false,
                    background_fps_cap: 0,
                    frames_in_flight: 2,
                },
                gpu_driven_indirect: false,
                warmup_frames: 15,
                measure_frames: 120,
            },
            ScenarioSpec {
                name: "scene_1000_gpu_driven_indirect_2fif",
                entity_count: 1000,
                pacing: FramePacingConfig {
                    vsync: false,
                    present_mode: PresentModePreference::Auto,
                    fps_cap: 0,
                    low_latency: false,
                    background_throttling: false,
                    background_fps_cap: 0,
                    frames_in_flight: 2,
                },
                gpu_driven_indirect: true,
                warmup_frames: 15,
                measure_frames: 120,
            },
            ScenarioSpec {
                name: "scene_1000_gpu_driven_1fif",
                entity_count: 1000,
                pacing: FramePacingConfig {
                    vsync: false,
                    present_mode: PresentModePreference::Auto,
                    fps_cap: 0,
                    low_latency: true,
                    background_throttling: false,
                    background_fps_cap: 0,
                    frames_in_flight: 1,
                },
                gpu_driven_indirect: true,
                warmup_frames: 15,
                measure_frames: 120,
            },
            ScenarioSpec {
                name: "scene_1000_gpu_driven_3fif",
                entity_count: 1000,
                pacing: FramePacingConfig {
                    vsync: false,
                    present_mode: PresentModePreference::Auto,
                    fps_cap: 0,
                    low_latency: false,
                    background_throttling: false,
                    background_fps_cap: 0,
                    frames_in_flight: 3,
                },
                gpu_driven_indirect: true,
                warmup_frames: 15,
                measure_frames: 120,
            },
        ];

        let mut results = Vec::new();
        let mut last_entity_count = usize::MAX;

        for spec in &scenarios {
            if spec.entity_count != last_entity_count {
                populate_scene(&ctx, spec.entity_count);
                last_entity_count = spec.entity_count;
            }
            let _ = renderer.set_frame_pacing(spec.pacing.clone());
            renderer.gpu_driven_indirect_enabled = spec.gpu_driven_indirect;

            let total_frames = spec.warmup_frames + spec.measure_frames;
            let mut frame_times_ms = Vec::with_capacity(spec.measure_frames);
            let mut gpu_times_ms = Vec::with_capacity(spec.measure_frames);
            let mut fence_waits_ms = Vec::with_capacity(spec.measure_frames);
            let mut acquire_waits_ms = Vec::with_capacity(spec.measure_frames);
            let mut present_waits_ms = Vec::with_capacity(spec.measure_frames);
            let mut limiter_sleeps_ms = Vec::with_capacity(spec.measure_frames);
            let mut last_draw_calls = 0u32;

            let mut wall_start = Instant::now();
            for f in 0..total_frames {
                if f == spec.warmup_frames {
                    wall_start = Instant::now();
                }
                let f_t0 = Instant::now();
                let angle = (f as f32) * 0.02;
                camera.position = Vec3::new(angle.sin() * 28.0, 16.0, angle.cos() * 28.0);
                ctx.profiler.begin_frame();
                ctx.profiler.set_sim_dt_ms(16.666);
                let _ = renderer.render_frame(&ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0);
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
                    last_draw_calls = fm.draw_calls;
                }
            }
            let wall_secs = wall_start.elapsed().as_secs_f64().max(1e-6);
            let avg_fps = (spec.measure_frames as f64) / wall_secs;
            let pacing_rep = analyze_frame_pacing(&frame_times_ms);
            let avg_of = |v: &[f64]| if v.is_empty() { 0.0 } else { v.iter().sum::<f64>() / v.len() as f64 };
            let gdp_stats = renderer.gpu_driven_pass.as_ref().map(|p| {
                json!({
                    "dispatched_instances": p.last_dispatched_instances,
                    "gpu_visible_instances": p.last_gpu_visible_instances,
                    "total_dispatches": p.total_dispatches,
                    "total_indirect_draws": p.total_indirect_draws,
                })
            });

            results.push(json!({
                "scenario": spec.name,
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
                "fence_wait_avg_ms": avg_of(&fence_waits_ms),
                "acquire_wait_avg_ms": avg_of(&acquire_waits_ms),
                "present_wait_avg_ms": avg_of(&present_waits_ms),
                "limiter_sleep_avg_ms": avg_of(&limiter_sleeps_ms),
                "draw_calls": last_draw_calls,
                "render_graph_passes": renderer.last_render_graph_passes,
                "gpu_driven": gdp_stats,
                "staging_ring_async_submits": renderer.staging_ring.total_async_submits,
                "staging_ring_backpressure_waits": renderer.staging_ring.backpressure_waits,
                "vram_stats": {
                    "allocated_mb": renderer.vram_stats().allocated_bytes as f64 / (1024.0 * 1024.0),
                    "device_local_mb": renderer.vram_stats().device_local_bytes as f64 / (1024.0 * 1024.0),
                }
            }));
        }

        let report = json!({
            "benchmark": "live_vulkan_1_3_gpu_fps",
            "gpu_name": gpu_name,
            "resolution": format!("{}x{}", renderer.extent.width, renderer.extent.height),
            "supported_present_modes": supported_modes,
            "multi_draw_indirect_supported": mdi_supported,
            "scenarios": results,
        });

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

pub fn run_vulkan_live_benchmark(out_path: Option<&Path>) -> Result<()> {
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = VulkanBenchRunner {
        out_path: out_path.map(|p| p.to_path_buf()),
        report: None,
    };
    event_loop.run_app(&mut app)?;
    Ok(())
}
