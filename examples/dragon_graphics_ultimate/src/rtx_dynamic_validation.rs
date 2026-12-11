//! Numerical validation of the normal viewport RTX path.
use super::ShowcaseApp;
use anyhow::{ensure, Context, Result};
use engine_core::camera::Camera;
use engine_core::material::{Material, MaterialShadingModel, PhysicalSurfaceType};
use engine_core::mesh::{MeshData, MorphTargetDelta, SkinWeight, Vertex};
use engine_core::world::{Entity, World};
use engine_render::vulkan_renderer::{rtx_production::RtxProductionMode, SkinningMode};
use glam::{Mat4, Vec3};
use serde_json::json;

// Deliberately not coplanar with the initial deformation or uniform in normal/color.
const POSITIONS: [Vec3; 3] = [
    Vec3::new(-1.2, -0.85, 0.0),
    Vec3::new(1.2, -0.75, -0.15),
    Vec3::new(0.0, 1.25, 0.1),
];
const COLORS: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

fn reference(
    vertices: &[Vertex],
    translation: Vec3,
    origin: Vec3,
    direction: Vec3,
) -> (Vec3, Vec3, Vec3) {
    let positions =
        std::array::from_fn::<_, 3, _>(|i| Vec3::from_array(vertices[i].position) + translation);
    let e1 = positions[1] - positions[0];
    let e2 = positions[2] - positions[0];
    // Ray/triangle barycentrics, independent of the renderer's intersection data.
    let p = direction.cross(e2);
    let inv_det = 1.0 / e1.dot(p);
    let t = origin - positions[0];
    let b = t.dot(p) * inv_det;
    let q = t.cross(e1);
    let c = direction.dot(q) * inv_det;
    let hit = origin + direction * (e2.dot(q) * inv_det);
    let a = 1.0 - b - c;
    assert!(
        a.min(b).min(c) > 0.03,
        "validation pixel outside triangle interior"
    );
    let normals = std::array::from_fn::<_, 3, _>(|i| Vec3::from_array(vertices[i].normal));
    let normal = (a * normals[0] + b * normals[1] + c * normals[2]).normalize();
    (hit, normal, a * COLORS[0] + b * COLORS[1] + c * COLORS[2])
}

pub(super) fn run(app: &mut ShowcaseApp, tag: &str) -> Result<()> {
    let output = crate::mandato36::unique_output_dir(tag)?;
    let mut material = Material::preset("dynamic_rtx_barycentrics", PhysicalSurfaceType::Custom);
    material.base_color = [1.0; 4];
    material.linear_color_factors = true;
    material.shading_model = MaterialShadingModel::Unlit;
    app.ctx.materials.write().insert(material);
    let mut mesh = MeshData::new(
        "dynamic_rtx_triangle",
        POSITIONS
            .iter()
            .enumerate()
            .map(|(i, position)| Vertex {
                position: position.to_array(),
                normal: Vec3::new(0.14 * (i as f32 - 1.0), 0.06 * i as f32, 1.0)
                    .normalize()
                    .to_array(),
                color: COLORS[i].extend(1.0).to_array(),
                uv: [0.2 * i as f32, 0.3 * i as f32],
            })
            .collect(),
        vec![0, 1, 2],
    );
    mesh.skin_weights = (0..3)
        .map(|joint| SkinWeight {
            joints: [joint, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        })
        .collect();
    mesh.morph_targets = vec![
        MorphTargetDelta {
            name: "spread".into(),
            position_deltas: vec![[-0.16, 0.02, 0.05], [0.11, -0.08, -0.12], [0.02, 0.15, 0.2]],
            normal_deltas: vec![[0.05, 0.07, 0.0]; 3],
        },
        MorphTargetDelta {
            name: "curl".into(),
            position_deltas: vec![[0.08, 0.1, 0.11], [0.0, -0.06, 0.1], [0.12, -0.08, 0.0]],
            normal_deltas: vec![[-0.11, -0.08, 0.0]; 3],
        },
    ];
    app.ctx
        .asset_registry
        .write()
        .register_mesh(mesh.name.clone(), mesh.clone(), false);
    let mut world = World::default();
    let entity = world.spawn(
        Entity::new("Dynamic RTX numerical reference")
            .with_mesh(&mesh.name, "dynamic_rtx_barycentrics"),
    );
    *app.ctx.world.write() = world;
    let camera = Camera {
        position: Vec3::new(0.0, 0.0, 5.0),
        target: Vec3::ZERO,
        fov_degrees: 55.0,
        ..Default::default()
    };
    let renderer = app
        .renderer
        .as_mut()
        .context("Vulkan renderer unavailable")?;
    renderer.skinning_mode = SkinningMode::Gpu;
    renderer.settings.rtx_production_mode = RtxProductionMode::Raster;
    renderer.settings.show_editor_floor_grid = false;
    renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
    renderer.settings.rtx_production_mode = RtxProductionMode::HybridRtxRealtime;
    ensure!(
        renderer.uses_rtx_dynamic_geometry(),
        "Dynamic RTX requires ray query support and RDE_RTX_DYNAMIC_GEOMETRY=1"
    );
    let (width, height) = renderer.swapchain_extent();
    let (x, y) = (width / 2, height / 2);
    let tan_half = (camera.fov_degrees.to_radians() * 0.5).tan();
    let direction = Vec3::new(
        (2.0 * (x as f32 + 0.5) / width as f32 - 1.0) * tan_half * width as f32 / height as f32,
        (1.0 - 2.0 * (y as f32 + 0.5) / height as f32) * tan_half,
        -1.0,
    )
    .normalize();
    let mut samples = Vec::new();
    let mut pose = [Mat4::IDENTITY; 3];
    let mut reference_vertices = mesh.vertices.clone();
    for step in 0..5 {
        if step >= 3 {
            renderer.set_frame_pacing(engine_core::perf_budget::FramePacingConfig {
                frames_in_flight: if step == 3 { 3 } else { 2 },
                ..Default::default()
            })?;
        }
        let translation = if step >= 2 {
            Vec3::new(0.18, 0.07, -0.08)
        } else {
            Vec3::ZERO
        };
        let angle = 0.23 + step.min(2) as f32 * 0.33;
        let morphs = [0.35 + step.min(2) as f32 * 0.2, -0.3];
        pose[0] = Mat4::from_scale_rotation_translation(
            Vec3::new(0.71, 1.22, 1.38),
            glam::Quat::from_rotation_y(angle),
            Vec3::new(0.08, 0.08, angle),
        );
        pose[1] = Mat4::from_rotation_x(-angle * 0.55);
        let pivot = POSITIONS[2];
        pose[2] = Mat4::from_translation(pivot + Vec3::new(0.02, -0.07, -angle * 0.35))
            * Mat4::from_scale(Vec3::new(-0.9, 1.15, 0.8))
            * Mat4::from_translation(-pivot);
        app.ctx
            .world
            .write()
            .get_mut(entity)
            .context("Missing RTX entity")?
            .transform
            .position = translation;
        ensure!(
            renderer.queue_skin_pose_with_morphs(&mesh.name, &mesh, &pose, &morphs),
            "Could not queue RTX pose"
        );
        let capture = output.join(format!("pose-{step}.png"));
        renderer.request_screenshot_png(&app.ctx, &capture)?;
        renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        renderer.flush_frame_captures()?;
        let metrics = renderer
            .last_rtx_production_metrics()
            .context("No RTX metrics for submitted frame")?
            .clone();
        ensure!(
            metrics.dynamic_blas_builds == u32::from(step == 0)
                && metrics.dynamic_blas_refits == u32::from(step != 0),
            "Expected one build then reuse/refit, got {metrics:?}"
        );
        let hit = renderer
            .readback_rtx_hit(x, y)?
            .context("Ray missed the deformed triangle")?;
        engine_animation::skin_morphed_vertices_into(
            &mesh,
            &pose,
            &morphs,
            &mut reference_vertices,
        );
        let (position, normal, barycentrics) =
            reference(&reference_vertices, translation, camera.position, direction);
        let error = [
            (Vec3::from_array(hit.position) - position)
                .abs()
                .max_element(),
            (Vec3::from_array(hit.normal) - normal).abs().max_element(),
            (Vec3::from_array(hit.radiance) - barycentrics)
                .abs()
                .max_element(),
        ];
        ensure!(
            error[0] <= 1e-4 && error[1] <= 1e-4 && error[2] <= 0.001,
            "Unmatched RTX hit/shading at pose {step}: {error:?}, sample {hit:?}"
        );
        samples.push(json!({
            "pose": step, "morph_weights": morphs, "frame_slots": renderer.active_frames_in_flight(), "metrics": metrics, "hit": hit,
            "max_component_error": {"hit_m": error[0], "normal": error[1], "unlit_barycentric_color": error[2]}
        }));
    }

    renderer.skinning_mode = engine_render::vulkan_renderer::SkinningMode::Cpu;
    ensure!(renderer.queue_skin_pose_with_morphs(&mesh.name, &mesh, &pose, &[0.75, -0.3]));
    let capture = output.join("cpu-fallback.png");
    renderer.request_screenshot_png(&app.ctx, &capture)?;
    renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
    renderer.flush_frame_captures()?;
    let fallback = renderer
        .viewport_rtx_fallback()
        .context("CPU pose did not switch the viewport to Raster")?
        .to_owned();
    renderer.skinning_mode = engine_render::vulkan_renderer::SkinningMode::Gpu;
    ensure!(renderer.queue_skin_pose_with_morphs(&mesh.name, &mesh, &pose, &[0.75, -0.3]));
    renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
    ensure!(
        renderer.viewport_rtx_fallback().is_none(),
        "GPU pose did not resume RTX"
    );
    ensure!(
        renderer.readback_rtx_hit(x, y)?.is_some(),
        "RTX missed after resuming from Raster"
    );

    app.ctx
        .world
        .write()
        .despawn(entity)
        .context("Cannot despawn RTX entity")?;
    renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
    ensure!(
        renderer.readback_rtx_hit(x, y)?.is_none(),
        "Despawn left stale RTX geometry"
    );
    let validation = renderer.validation_counts();
    ensure!(
        validation.is_none_or(|(errors, _, _)| errors == 0),
        "Vulkan validation errors: {validation:?}"
    );
    std::fs::write(
        output.join("dynamic-rtx-validation.json"),
        serde_json::to_vec_pretty(&json!({
            "gpu": renderer.gpu_name, "viewport": [width, height], "pixel": [x, y],
            "validation": validation, "despawn": "miss", "samples": samples,
            "cpu_fallback": fallback, "gpu_resume": "hit"
        }))?,
    )?;
    println!(
        "Verified dynamic RTX hits, shading and despawn in {}",
        output.display()
    );
    Ok(())
}
