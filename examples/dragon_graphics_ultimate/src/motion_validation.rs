//! Live diagnostic of the Raster motion attachment, against a CPU triangle reference.

use super::ShowcaseApp;
use anyhow::{ensure, Context, Result};
use engine_core::camera::Camera;
use engine_core::mesh::{MeshData, MorphTargetDelta, SkinWeight, Vertex};
use engine_core::world::{Entity, World};
use engine_render::view_mode::{RasterAa, RasterTemporalDebug, ViewportMode};
use engine_render::vulkan_renderer::SkinningMode;
use glam::{Mat4, Vec2, Vec3, Vec4};
use serde_json::json;

const POINTS: [Vec3; 3] = [
    Vec3::new(-1.5, -0.9, 0.1),
    Vec3::new(1.5, -0.85, -0.4),
    Vec3::new(0.0, 1.55, 0.6),
];
const MORPH_DELTA: [Vec3; 3] = [
    Vec3::new(0.13, 0.0, 0.04),
    Vec3::new(0.0, -0.05, -0.08),
    Vec3::new(0.27, 0.12, 0.09),
];

#[derive(Clone, Copy)]
enum Expect {
    Clear,
    Velocity,
    LocalCut,
    GlobalCut,
}

#[derive(Clone)]
struct Frame {
    name: &'static str,
    camera: Camera,
    bones: [Vec3; 3],
    model: Vec3,
    visible: bool,
    scale: f32,
    backend: SkinningMode,
    frame_slots: u32,
    morph: f32,
    expect: Expect,
}

fn halton(mut index: usize, base: usize) -> f32 {
    let mut divisor = 1.0;
    let mut result = 0.0;
    while index > 0 {
        divisor *= base as f32;
        result += (index % base) as f32 / divisor;
        index /= base;
    }
    result
}

fn clip_triangle(frame: &Frame, step: usize, extent: [u32; 2], aspect: f32) -> [Vec4; 3] {
    let index = step % 8 + 1;
    let jitter = Vec2::new(
        (2.0 * halton(index, 2) - 1.0) / extent[0] as f32,
        (2.0 * halton(index, 3) - 1.0) / extent[1] as f32,
    );
    let projection = frame.camera.projection_matrix_vulkan(aspect) * frame.camera.view_matrix();
    std::array::from_fn(|i| {
        let mut clip = projection
            * (POINTS[i] + MORPH_DELTA[i] * frame.morph + frame.bones[i] + frame.model).extend(1.0);
        clip.x += jitter.x * clip.w;
        clip.y += jitter.y * clip.w;
        clip
    })
}

fn verify_capture(
    output: &std::path::Path,
    frame: &Frame,
    previous: &Frame,
    step: usize,
    aspect: f32,
) -> Result<serde_json::Value> {
    let bytes = std::fs::read(output.join(format!("{}.rgba16f", frame.name)))?;
    ensure!(bytes.len() >= 8, "incomplete motion dump");
    let extent = [
        u32::from_le_bytes(bytes[0..4].try_into()?),
        u32::from_le_bytes(bytes[4..8].try_into()?),
    ];
    let [width, height] = extent;
    ensure!(
        bytes.len() == 8 + width as usize * height as usize * 8,
        "invalid motion dump size"
    );
    let current = clip_triangle(frame, step, extent, aspect);
    let old = clip_triangle(previous, step - 1, extent, aspect);
    let ndc = current.map(|q| q.truncate().truncate() / q.w);
    let area = (ndc[1] - ndc[0]).perp_dot(ndc[2] - ndc[0]);
    ensure!(area.abs() > 1e-5, "degenerate reference triangle");
    let mut velocity = image::RgbImage::new(width, height);
    let mut heat = image::RgbImage::new(width, height);
    let mut tested = 0;
    let mut opaque = 0;
    let mut rejected = 0;
    let mut worst_velocity = 0.0f32;
    let mut worst_depth = 0.0f32;
    for (i, pixel) in bytes[8..].chunks_exact(8).enumerate() {
        let actual: [f32; 4] = std::array::from_fn(|j| {
            half::f16::from_bits(u16::from_le_bytes([pixel[2 * j], pixel[2 * j + 1]])).to_f32()
        });
        ensure!(
            actual.into_iter().all(f32::is_finite),
            "non-finite motion attachment"
        );
        opaque += usize::from(actual[3] == 1.0);
        rejected += usize::from(actual[3] == 3.0);
        let x = i as u32 % width;
        let y = i as u32 / width;
        let p =
            2.0 * Vec2::new(
                (x as f32 + 0.5) / width as f32,
                (y as f32 + 0.5) / height as f32,
            ) - Vec2::ONE;
        if actual[3] == 1.0 {
            velocity.put_pixel(
                x,
                y,
                image::Rgb([
                    (128.0 + actual[0] * 512.0).clamp(0.0, 255.0) as u8,
                    (128.0 + actual[1] * 512.0).clamp(0.0, 255.0) as u8,
                    64,
                ]),
            );
        } else if actual[3] == 3.0 {
            velocity.put_pixel(x, y, image::Rgb([255, 191, 0]));
        }
        let b = (p - ndc[0]).perp_dot(ndc[2] - ndc[0]) / area;
        let c = (ndc[1] - ndc[0]).perp_dot(p - ndc[0]) / area;
        let a = 1.0 - b - c;
        // Only interior pixels, away from rasterization rules on triangle edges.
        if a.min(b).min(c) < 0.08 || !frame.visible {
            continue;
        }
        tested += 1;
        match frame.expect {
            Expect::Velocity => {
                ensure!(
                    actual[3] == 1.0,
                    "{}: missing velocity at ({x},{y})",
                    frame.name
                );
                let weights = Vec3::new(a / current[0].w, b / current[1].w, c / current[2].w);
                let q = old[0] * weights.x + old[1] * weights.y + old[2] * weights.z;
                let expected = q.truncate() / q.w;
                let delta = expected.truncate() - p;
                let error = (Vec2::from_array([actual[0], actual[1]]) - delta)
                    .abs()
                    .max_element();
                worst_velocity = worst_velocity.max(error);
                worst_depth = worst_depth.max((actual[2] - (1.0 - expected.z)).abs());
                heat.put_pixel(
                    x,
                    y,
                    image::Rgb([(error * 1_000_000.0).min(255.0) as u8, 32, 0]),
                );
            }
            Expect::LocalCut => ensure!(
                actual == [0.0, 0.0, 0.0, 3.0],
                "{}: invalid local cut",
                frame.name
            ),
            Expect::Clear | Expect::GlobalCut => {
                ensure!(actual == [0.0; 4], "{}: unexpected motion", frame.name)
            }
        }
    }
    if frame.visible {
        ensure!(
            tested > 100,
            "{}: insufficient interior samples",
            frame.name
        );
    }
    if matches!(frame.expect, Expect::Clear | Expect::GlobalCut) {
        ensure!(
            opaque == 0 && rejected == 0,
            "{}: unexpected flagged pixels",
            frame.name
        );
    }
    ensure!(
        worst_velocity <= 0.0005 && worst_depth <= 0.00005,
        "{}: motion reference mismatch (NDC {worst_velocity:.6}, depth {worst_depth:.6})",
        frame.name
    );
    velocity.save(output.join(format!("{}-velocity.png", frame.name)))?;
    heat.save(output.join(format!("{}-error.png", frame.name)))?;
    Ok(json!({
        "case": frame.name, "extent": extent, "interior_samples": tested,
        "velocity_pixels": opaque, "rejected_pixels": rejected,
        "max_ndc_error": worst_velocity, "max_depth_error": worst_depth,
    }))
}

pub(super) fn run(app: &mut ShowcaseApp, tag: &str) -> Result<()> {
    let output = crate::mandato36::unique_output_dir(tag)?;
    let mut mesh = MeshData::new(
        "motion_validation_triangle",
        POINTS
            .iter()
            .map(|p| Vertex {
                position: p.to_array(),
                normal: [0.0, 0.0, 1.0],
                uv: [0.0; 2],
                color: [1.0; 4],
            })
            .collect(),
        vec![0, 1, 2],
    );
    mesh.skin_weights = (0..3)
        .map(|i| SkinWeight {
            joints: [i, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        })
        .collect();
    mesh.morph_targets.push(MorphTargetDelta {
        name: "motion shape".into(),
        position_deltas: MORPH_DELTA.map(|delta| delta.to_array()).to_vec(),
        normal_deltas: Vec::new(),
        tangent_deltas: Vec::new(),
    });
    app.ctx
        .asset_registry
        .write()
        .register_mesh(mesh.name.clone(), mesh.clone(), false);
    let mut world = World::default();
    let id = world.spawn(Entity::new("Motion reference").with_mesh(&mesh.name, "default"));
    *app.ctx.world.write() = world;
    let renderer = app
        .renderer
        .as_mut()
        .context("motion validation requires Vulkan")?;
    renderer.skinning_mode = SkinningMode::Gpu;
    renderer.settings.raster_aa = RasterAa::Taa;
    renderer.settings.view_mode = ViewportMode::Unlit;
    renderer.settings.raster_target_fps = 0;
    renderer.settings.raster_detail.draw_distance = 0.0;
    renderer.settings.show_editor_floor_grid = false;
    renderer.settings.ssr_enabled = false;
    let camera = Camera {
        position: Vec3::new(0.0, 0.0, 5.0),
        target: Vec3::ZERO,
        fov_degrees: 66.0,
        ..Default::default()
    };
    let initial = Frame {
        name: "warm",
        camera,
        bones: [Vec3::ZERO; 3],
        model: Vec3::ZERO,
        visible: true,
        scale: 1.0,
        backend: SkinningMode::Gpu,
        frame_slots: 2,
        morph: 0.0,
        expect: Expect::Clear,
    };
    let held = Frame {
        name: "held",
        ..initial.clone()
    };
    let camera_only = Frame {
        name: "camera_only",
        camera: Camera {
            position: Vec3::new(0.15, 0.05, 5.0),
            ..held.camera.clone()
        },
        ..held.clone()
    };
    let rigid = Frame {
        name: "entity",
        model: Vec3::new(0.17, -0.08, 0.12),
        expect: Expect::Velocity,
        ..camera_only.clone()
    };
    let bone = Frame {
        name: "bone",
        bones: [Vec3::X * -0.08, Vec3::Y * 0.17, Vec3::Z * 0.15],
        ..rigid.clone()
    };
    let mixed = Frame {
        name: "combined",
        camera: Camera {
            position: Vec3::new(0.35, -0.12, 5.25),
            ..bone.camera.clone()
        },
        model: Vec3::new(0.11, 0.02, -0.07),
        bones: [Vec3::Y * 0.09, Vec3::ZERO, Vec3::Z * -0.15],
        ..bone.clone()
    };
    let mixed_held = Frame {
        name: "combined_held",
        expect: Expect::Clear,
        ..mixed.clone()
    };
    let teleport = Frame {
        name: "teleport",
        model: Vec3::new(3.4, 0.0, 0.0),
        expect: Expect::LocalCut,
        ..mixed_held.clone()
    };
    let camera_cut = Frame {
        name: "camera_cut",
        camera: Camera {
            position: Vec3::new(4.0, 0.0, 5.0),
            target: teleport.model,
            ..teleport.camera.clone()
        },
        expect: Expect::GlobalCut,
        ..teleport.clone()
    };
    let despawn = Frame {
        name: "despawn",
        visible: false,
        expect: Expect::Clear,
        ..camera_cut.clone()
    };
    let spawn = Frame {
        name: "respawn",
        visible: true,
        model: camera_cut.model - Vec3::X * 0.4,
        expect: Expect::LocalCut,
        ..despawn.clone()
    };
    let resize = Frame {
        name: "internal_resize",
        scale: 0.75,
        expect: Expect::GlobalCut,
        ..spawn.clone()
    };
    let morph = Frame {
        name: "morph",
        morph: 0.65,
        expect: Expect::Velocity,
        ..resize.clone()
    };
    let cpu = Frame {
        name: "gpu_to_cpu",
        backend: SkinningMode::Cpu,
        expect: Expect::LocalCut,
        ..morph.clone()
    };
    let gpu = Frame {
        name: "cpu_to_gpu",
        backend: SkinningMode::Gpu,
        ..cpu.clone()
    };
    let three_slots = Frame {
        name: "pacing_expand",
        frame_slots: 3,
        expect: Expect::Clear,
        ..gpu.clone()
    };
    let two_slots = Frame {
        name: "pacing_shrink",
        frame_slots: 2,
        ..three_slots.clone()
    };
    let frames = [
        initial,
        held,
        camera_only,
        rigid,
        bone,
        mixed,
        mixed_held,
        teleport,
        camera_cut,
        despawn,
        spawn,
        resize,
        morph,
        cpu,
        gpu,
        three_slots,
        two_slots,
    ];

    let (width, height) = renderer.swapchain_extent();
    let aspect = width as f32 / height as f32;
    let mut observations = Vec::new();
    let mut removed = None;
    for (step, frame) in frames.iter().enumerate() {
        {
            let mut world = app.ctx.world.write();
            if frame.visible {
                if let Some(entity) = removed.take() {
                    world.spawn(entity);
                }
                world
                    .get_mut(id)
                    .context("probe entity missing")?
                    .transform
                    .position = frame.model;
            } else {
                removed = world.despawn(id);
                ensure!(removed.is_some(), "probe despawn did not remove an entity");
            }
        }
        renderer.settings.render_scale = frame.scale;
        renderer.skinning_mode = frame.backend;
        if renderer.active_frames_in_flight() != frame.frame_slots as usize {
            renderer.set_frame_pacing(engine_core::perf_budget::FramePacingConfig {
                frames_in_flight: frame.frame_slots,
                ..Default::default()
            })?;
        }
        if step > 0 {
            let matrices = frame.bones.map(Mat4::from_translation);
            ensure!(
                renderer.queue_skin_pose_with_morphs(&mesh.name, &mesh, &matrices, &[frame.morph]),
                "probe mesh missing from Vulkan cache"
            );
            renderer.request_raster_motion_dump(
                &app.ctx,
                &output.join(format!("{}.rgba16f", frame.name)),
            )?;
        }
        renderer.render_frame(&app.ctx, &frame.camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        if step > 0 {
            renderer.flush_frame_captures()?;
            ensure!(
                renderer.compute_skinning_stats().meshes
                    == usize::from(frame.backend == SkinningMode::Gpu),
                "probe did not use the requested skinning backend"
            );
            if matches!(frame.expect, Expect::GlobalCut) {
                ensure!(
                    !renderer.raster_resolve_stats().history_used,
                    "{} kept invalid history",
                    frame.name
                );
            }
            observations.push(verify_capture(
                &output,
                frame,
                &frames[step - 1],
                step,
                aspect,
            )?);
        }
    }
    let last = frames.last().unwrap();
    let right = app
        .ctx
        .world
        .write()
        .spawn(Entity::new("Shared pose, independent motion").with_mesh(&mesh.name, "default"));
    let before =
        [Vec3::new(-1.8, 0.0, 0.0), Vec3::new(1.8, 0.0, 0.0)].map(|offset| last.model + offset);
    let after =
        [Vec3::new(-1.65, 0.05, 0.0), Vec3::new(1.7, -0.1, 0.0)].map(|offset| last.model + offset);
    for (change, positions) in [before, after].into_iter().enumerate() {
        {
            let mut world = app.ctx.world.write();
            for (entity, position) in [id, right].into_iter().zip(positions) {
                world
                    .get_mut(entity)
                    .context("Missing shared pose instance")?
                    .transform
                    .position = position;
            }
        }
        let bones = [Vec3::Y * 0.06 * change as f32; 3];
        ensure!(renderer.queue_skin_pose_with_morphs(
            &mesh.name,
            &mesh,
            &bones.map(Mat4::from_translation),
            &[last.morph],
        ));
        if change == 1 {
            renderer.request_raster_motion_dump(&app.ctx, &output.join("shared_left.rgba16f"))?;
        }
        renderer.render_frame(&app.ctx, &last.camera, None, None, &[], 1.0, 1.0 / 60.0)?;
    }
    renderer.flush_frame_captures()?;
    let stats = renderer.compute_skinning_stats();
    ensure!(
        stats.meshes == 1 && stats.dispatches == 1,
        "Shared pose should use one deformation, got {} meshes and {} dispatches",
        stats.meshes,
        stats.dispatches
    );
    std::fs::copy(
        output.join("shared_left.rgba16f"),
        output.join("shared_right.rgba16f"),
    )?;
    for (i, name) in ["shared_left", "shared_right"].into_iter().enumerate() {
        let previous = Frame {
            model: before[i],
            bones: [Vec3::ZERO; 3],
            ..last.clone()
        };
        let current = Frame {
            name,
            model: after[i],
            bones: [Vec3::Y * 0.06; 3],
            expect: Expect::Velocity,
            ..last.clone()
        };
        observations.push(verify_capture(
            &output,
            &current,
            &previous,
            frames.len() + 1,
            aspect,
        )?);
    }
    let window = app
        .window
        .as_ref()
        .context("Motion probe has no live window")?;
    let old_swapchain = renderer.swapchain_extent();
    let requested = winit::dpi::PhysicalSize::new(old_swapchain.0 + 80, old_swapchain.1 + 60);
    let size = window
        .request_inner_size(requested)
        .unwrap_or_else(|| window.inner_size());
    renderer.resize(size.width, size.height)?;
    let new_swapchain = renderer.swapchain_extent();
    ensure!(
        old_swapchain != new_swapchain,
        "Physical swapchain resize was not applied"
    );
    let resized = Frame {
        name: "swapchain_resize",
        model: after[0],
        bones: [Vec3::Y * 0.06; 3],
        expect: Expect::GlobalCut,
        ..last.clone()
    };
    renderer.request_raster_motion_dump(&app.ctx, &output.join("swapchain_resize.rgba16f"))?;
    renderer.render_frame(&app.ctx, &resized.camera, None, None, &[], 1.0, 1.0 / 60.0)?;
    renderer.flush_frame_captures()?;
    ensure!(
        !renderer.raster_resolve_stats().history_used,
        "Physical resize kept stale temporal history"
    );
    observations.push(verify_capture(
        &output,
        &resized,
        &resized,
        frames.len() + 2,
        new_swapchain.0 as f32 / new_swapchain.1 as f32,
    )?);
    renderer.settings.render_scale = 1.0;
    renderer.settings.raster_temporal_debug = RasterTemporalDebug::MotionVectors;
    renderer.render_frame(&app.ctx, &resized.camera, None, None, &[], 1.0, 1.0 / 60.0)?;
    let camera_shift = Vec3::new(0.065, 0.025, 0.0);
    let camera_move = Frame {
        name: "camera_only_resolve",
        camera: Camera {
            position: resized.camera.position + camera_shift,
            target: resized.camera.target + camera_shift,
            ..resized.camera.clone()
        },
        scale: 1.0,
        ..resized.clone()
    };
    let camera_motion_path = output.join("camera-only-resolve.png");
    renderer.request_screenshot_png(&app.ctx, &camera_motion_path)?;
    renderer.render_frame(
        &app.ctx,
        &camera_move.camera,
        None,
        None,
        &[],
        1.0,
        1.0 / 60.0,
    )?;
    renderer.flush_frame_captures()?;
    ensure!(
        renderer.raster_resolve_stats().history_used,
        "Camera-only resolve has no previous frame"
    );
    let image = image::open(camera_motion_path)?.to_rgb8();
    let extent = [image.width(), image.height()];
    let aspect = extent[0] as f32 / extent[1] as f32;
    // A physical swapchain rebuild restarts the resolve sequence. The resized
    // frame was sample 0; the native warm frame and camera move use 1 and 2.
    let step = 2;
    let clips = clip_triangle(&camera_move, step, extent, aspect);
    let old_clips = clip_triangle(&resized, step - 1, extent, aspect);
    let ndc = clips.map(|clip| clip.truncate().truncate() / clip.w);
    let area = (ndc[1] - ndc[0]).perp_dot(ndc[2] - ndc[0]);
    let extent = Vec2::new(extent[0] as f32, extent[1] as f32);
    let mut interior = 0;
    let mut max_velocity_error = 0.0f32;
    let mut max_velocity = 0.0f32;
    for (x, y, pixel) in image.enumerate_pixels() {
        let current = 2.0 * Vec2::new(x as f32 + 0.5, y as f32 + 0.5) / extent - Vec2::ONE;
        let b = (current - ndc[0]).perp_dot(ndc[2] - ndc[0]) / area;
        let c = (ndc[1] - ndc[0]).perp_dot(current - ndc[0]) / area;
        let a = 1.0 - b - c;
        if a.min(b).min(c) < 0.15 {
            continue;
        }
        let old = old_clips[0] * (a / clips[0].w)
            + old_clips[1] * (b / clips[1].w)
            + old_clips[2] * (c / clips[2].w);
        let expected = (old.truncate().truncate() / old.w - current) * 0.5 * extent;
        let measured =
            (Vec2::new(f32::from(pixel[0]), f32::from(pixel[1])) / 255.0 - Vec2::splat(0.5)) * 32.0;
        max_velocity_error = max_velocity_error.max((expected - measured).abs().max_element());
        max_velocity = max_velocity.max(expected.abs().max_element());
        interior += 1;
    }
    ensure!(interior > 100 && max_velocity > 1.0 && max_velocity_error < 0.45,
        "Camera reprojection disagrees with CPU geometry: {interior} pixels, velocity {max_velocity:.3}px, max error {max_velocity_error:.3}px");
    observations.push(json!({"case": camera_move.name, "interior_samples": interior, "max_pixel_error": max_velocity_error}));
    for (mode, name, shift) in [
        (
            RasterTemporalDebug::MotionVectors,
            "viewport-motion.png",
            0.35,
        ),
        (
            RasterTemporalDebug::HistoryRejection,
            "viewport-rejection.png",
            0.0,
        ),
    ] {
        renderer.settings.raster_temporal_debug = mode;
        ensure!(
            renderer.queue_skin_pose(
                &mesh.name,
                &mesh,
                &[Mat4::from_translation(Vec3::X * shift); 3]
            ),
            "probe mesh missing from Vulkan cache"
        );
        let path = output.join(name);
        renderer.request_screenshot_png(&app.ctx, &path)?;
        renderer.render_frame(&app.ctx, &last.camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        renderer.flush_frame_captures()?;
        ensure!(path.is_file(), "missing live debug view: {name}");
    }
    std::fs::write(
        output.join("motion-validation.json"),
        serde_json::to_vec_pretty(&json!({
            "gpu": renderer.gpu_name, "validation": renderer.validation_counts(),
            "absolute_ndc_tolerance": 0.0005, "absolute_depth_tolerance": 0.00005,
            "cases": observations,
        }))?,
    )?;
    println!(
        "Verified {}/{} live motion cases in {}",
        observations.len(),
        frames.len() + 3,
        output.display()
    );
    Ok(())
}
