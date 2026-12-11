//! Numerical validation of the normal viewport RTX path.
use super::ShowcaseApp;
use anyhow::{ensure, Context, Result};
use engine_core::camera::Camera;
use engine_core::material::{Material, MaterialShadingModel, PhysicalSurfaceType};
use engine_core::mesh::{MeshData, MorphTargetDelta, SkinWeight, Vertex};
use engine_core::world::{Entity, World};
use engine_render::view_mode::{RasterAa, ViewportMode};
use engine_render::vulkan_renderer::{
    rtx_production::{RayBudgetPreset, RtxProductionMode},
    SkinningMode, VulkanRenderer,
};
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

pub(super) fn run_static_light_history(app: &mut ShowcaseApp, tag: &str) -> Result<()> {
    use engine_core::world::LightComponent;
    let output = crate::mandato36::unique_output_dir(tag)?;
    let mut material = Material::preset("history_gray", PhysicalSurfaceType::Custom);
    material.base_color = [0.18, 0.18, 0.18, 1.0];
    material.linear_color_factors = true;
    material.roughness = 1.0;
    material.metallic = 0.0;
    app.ctx.materials.write().insert(material);
    let mut world = World::new("Static RTX lighting history");
    let mut receiver = Entity::new("Gray card").with_mesh("cube", "history_gray");
    receiver.transform.scale = Vec3::new(3.0, 2.0, 0.1);
    world.spawn(receiver);
    let mut light =
        Entity::new("History test point").with_light(LightComponent::point([1.0; 3], 3.0, 10.0));
    light.transform.position = Vec3::new(0.0, 0.0, 2.0);
    let light_id = world.spawn(light);
    *app.ctx.world.write() = world;
    let camera = Camera {
        position: Vec3::new(0.0, 0.0, 4.0),
        target: Vec3::ZERO,
        fov_degrees: 42.0,
        ..Default::default()
    };
    let renderer = app
        .renderer
        .as_mut()
        .context("Vulkan renderer unavailable")?;
    renderer.settings.rtx_production_mode = RtxProductionMode::HybridRtxRealtime;
    ensure!(
        renderer.rt_hw_enabled && !renderer.uses_rtx_dynamic_geometry(),
        "Static history test requires hardware ray query and dynamic RTX disabled"
    );
    renderer.settings.rtx_ray_budget = RayBudgetPreset::Balanced;
    renderer.settings.rtx_temporal_denoise = true;
    renderer.settings.gi_enabled = false;
    renderer.settings.gi_intensity = 0.0;
    renderer.settings.sun_intensity = 0.0;
    renderer.settings.contact_shadows_enabled = false;
    let mut measurements = Vec::new();
    let mut lit = 0.0f32;
    for (step, intensity) in [3.0, 3.0, 3.0, 0.0, 0.0, 3.0].into_iter().enumerate() {
        app.ctx
            .world
            .write()
            .get_mut(light_id)
            .context("Missing point light")?
            .light
            .as_mut()
            .context("Missing light component")?
            .intensity = intensity;
        let path = output.join(format!("history-{step}.png"));
        renderer.request_screenshot_png(&app.ctx, &path)?;
        renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        renderer.flush_frame_captures()?;
        let metrics = renderer
            .last_rtx_production_metrics()
            .context("Missing RTX metrics")?
            .clone();
        ensure!(
            metrics.temporal_reset_for_lighting == matches!(step, 0 | 3 | 5),
            "Incorrect lighting history transition at step {step}: {metrics:?}"
        );
        let (w, h, hdr, non_finite) = renderer.readback_rtx_hdr_linear_image()?;
        ensure!(
            non_finite == 0 && w >= 16 && h >= 16,
            "Invalid linear HDR capture"
        );
        let mut sum = 0.0;
        for y in h / 2 - 4..h / 2 + 4 {
            for x in w / 2 - 4..w / 2 + 4 {
                sum += hdr[(y * w + x) as usize][0];
            }
        }
        let mean_red = sum / 64.0;
        if step == 2 {
            lit = mean_red;
            ensure!(lit > 0.01, "Gray card received no direct light");
        }
        if step == 3 {
            ensure!(
                mean_red < lit * 0.01,
                "Old radiance persisted after removing light"
            );
        }
        measurements.push(json!({"step": step, "intensity": intensity, "frame_index": metrics.frame_index,
            "lighting_reset": metrics.temporal_reset_for_lighting, "center_8x8_linear_red": mean_red}));
    }
    let validation = renderer.validation_counts();
    ensure!(
        validation.is_none_or(|(errors, _, _)| errors == 0),
        "Vulkan errors: {validation:?}"
    );
    std::fs::write(
        output.join("static-light-history.json"),
        serde_json::to_vec_pretty(&json!({
            "validation": validation, "samples": measurements,
        }))?,
    )?;
    Ok(())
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
                uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]][i],
            })
            .collect(),
        vec![0, 1, 2],
    );
    mesh.skin_weights = (0..3)
        .map(|joint| SkinWeight {
            joints: [joint, 0, 0, 0],
            weights: [0.65, 0.0, 0.0, 0.0],
        })
        .collect();
    mesh.secondary_skin_weights = vec![
        SkinWeight {
            joints: [270, 0, 0, 0],
            weights: [0.35, 0.0, 0.0, 0.0],
        };
        3
    ];
    mesh.morph_targets = vec![
        MorphTargetDelta {
            name: "spread".into(),
            position_deltas: vec![[-0.16, 0.02, 0.05], [0.11, -0.08, -0.12], [0.02, 0.15, 0.2]],
            normal_deltas: vec![[0.05, 0.07, 0.0]; 3],
            tangent_deltas: Vec::new(),
        },
        MorphTargetDelta {
            name: "curl".into(),
            position_deltas: vec![[0.08, 0.1, 0.11], [0.0, -0.06, 0.1], [0.12, -0.08, 0.0]],
            normal_deltas: vec![[-0.11, -0.08, 0.0]; 3],
            tangent_deltas: Vec::new(),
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
    let mut pose = [Mat4::IDENTITY; 271];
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
        pose[270] = Mat4::from_rotation_z(angle * 0.4)
            * Mat4::from_translation(Vec3::new(0.05, -0.09, 0.12));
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
    let map_rgb = [193u8, 160, 236];
    let normal_map = output.join("constant-normal.png");
    image::RgbaImage::from_pixel(8, 8, image::Rgba([map_rgb[0], map_rgb[1], map_rgb[2], 255]))
        .save(&normal_map)?;
    let mut mapped_material = Material::preset("dynamic_rtx_mapped", PhysicalSurfaceType::Custom);
    mapped_material.normal_texture = Some(normal_map.to_string_lossy().into_owned());
    app.ctx.materials.write().insert(mapped_material);
    let mapped_entity = app.ctx.world.write().spawn(
        Entity::new("Posed normal-map receiver").with_mesh(&mesh.name, "dynamic_rtx_mapped"),
    );
    let aa = renderer.settings.raster_aa;
    let view_mode = renderer.settings.view_mode;
    renderer.settings.raster_aa = RasterAa::Native;
    renderer.settings.view_mode = ViewportMode::Normals;
    let mut normal_map_results = Vec::new();
    for (step, morphs) in [[0.2, -0.2], [0.75, -0.3]].into_iter().enumerate() {
        engine_animation::skin_morphed_vertices_into(
            &mesh,
            &pose,
            &morphs,
            &mut reference_vertices,
        );
        let (_, n, _) = reference(&reference_vertices, Vec3::ZERO, camera.position, direction);
        let p = |index: usize| Vec3::from_array(reference_vertices[index].position);
        let du = p(1) - p(0);
        let dv = p(2) - p(0);
        let t = (du - n * n.dot(du)).normalize();
        let b = n.cross(t);
        let handedness = b.dot(dv).signum();
        let map_normal =
            Vec3::from_array(map_rgb.map(|value| 2.0 * f32::from(value) / 255.0 - 1.0));
        let expected =
            (t * map_normal.x + b * handedness * map_normal.y + n * map_normal.z).normalize();
        renderer.settings.rtx_production_mode = RtxProductionMode::Raster;
        ensure!(renderer.queue_skin_pose_with_morphs(&mesh.name, &mesh, &pose, &morphs));
        let raster_path = output.join(format!("normal-map-raster-{step}.png"));
        renderer.request_screenshot_png(&app.ctx, &raster_path)?;
        renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        renderer.flush_frame_captures()?;
        let raster_pixels = image::open(&raster_path)?.to_rgb8();
        let raster = Vec3::from_array(
            raster_pixels
                .get_pixel(x, y)
                .0
                .map(|value| 2.0 * f32::from(value) / 255.0 - 1.0),
        );
        renderer.settings.rtx_production_mode = RtxProductionMode::HybridRtxRealtime;
        renderer.settings.view_mode = view_mode;
        let rtx_path = output.join(format!("normal-map-rtx-{step}.png"));
        renderer.request_screenshot_png(&app.ctx, &rtx_path)?;
        renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        renderer.flush_frame_captures()?;
        let rtx = Vec3::from_array(
            renderer
                .readback_rtx_hit(x, y)?
                .context("Missing normal-mapped hit")?
                .normal,
        );
        let raster_error = (raster - expected).abs().max_element();
        let rtx_error = (rtx - expected).abs().max_element();
        ensure!(raster_error < 0.035 && rtx_error < 0.025,
            "Live material normal mismatch: Raster {raster:?} ({raster_error}), RTX {rtx:?} ({rtx_error}), reference {expected:?}");
        normal_map_results.push(
            json!({"expected": expected.to_array(), "raster": raster.to_array(),
            "rtx": rtx.to_array(), "raster_error": raster_error, "rtx_error": rtx_error}),
        );
        renderer.settings.view_mode = ViewportMode::Normals;
    }
    renderer.settings.raster_aa = aa;
    renderer.settings.view_mode = view_mode;
    app.ctx.world.write().despawn(mapped_entity);
    let effects = off_camera_effects(&app.ctx, renderer, &camera, &mesh, &output, x, y)?;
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
            "secondary_joint": 270,
            "deformed_uv_normal_maps": normal_map_results,
            "cpu_fallback": fallback, "gpu_resume": "hit", "off_camera_effects": effects
        }))?,
    )?;
    println!(
        "Verified dynamic RTX hits, shading and despawn in {}",
        output.display()
    );
    Ok(())
}

fn off_camera_effects(
    ctx: &engine_core::EngineContext,
    renderer: &mut VulkanRenderer,
    camera: &Camera,
    mesh: &MeshData,
    output: &std::path::Path,
    x: u32,
    y: u32,
) -> Result<serde_json::Value> {
    let mut mirror_material = Material::preset("dynamic_rtx_mirror", PhysicalSurfaceType::Metal);
    mirror_material.base_color = [1.0; 4];
    mirror_material.metallic = 1.0;
    mirror_material.roughness = 0.02;
    ctx.materials.write().insert(mirror_material);
    let mut mirror_mesh = mesh.clone();
    mirror_mesh.name = "dynamic_rtx_mirror_surface".into();
    mirror_mesh.skin_weights.clear();
    mirror_mesh.secondary_skin_weights.clear();
    mirror_mesh.morph_targets.clear();
    for vertex in &mut mirror_mesh.vertices {
        vertex.position[2] = 0.0;
        vertex.normal = Vec3::Z.to_array();
        vertex.color = [1.0; 4];
    }
    let mirror_key = mirror_mesh.name.clone();
    ctx.asset_registry
        .write()
        .register_mesh(mirror_key.clone(), mirror_mesh, false);

    let mut mirror = Entity::new("Mirror receiver").with_mesh(mirror_key, "dynamic_rtx_mirror");
    mirror.transform.rotation = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_4);
    // The center ray reflects along +X. At the caster's depth the horizontal
    // frustum ends at about x=4.3m, before the caster at x≈6m.
    let mut caster = Entity::new("Off-camera animated reflector")
        .with_mesh(&mesh.name, "dynamic_rtx_barycentrics");
    caster.transform.position.x = 6.0;
    caster.transform.rotation = glam::Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    let caster_id = {
        let mut world = ctx.world.write();
        world.spawn(mirror);
        world.spawn(caster)
    };
    renderer.settings.rtx_ray_budget = RayBudgetPreset::Balanced;
    let offsets = [(0, 0), (-6, 0), (6, 0), (0, -6), (0, 6)];
    let mut effects = serde_json::Map::new();
    for effect in ["reflection", "shadow", "gi"] {
        if effect != "reflection" {
            let mut diffuse = Material::preset("dynamic_rtx_mirror", PhysicalSurfaceType::Custom);
            diffuse.base_color = [0.8, 0.8, 0.8, 1.0];
            diffuse.metallic = 0.0;
            diffuse.roughness = 0.95;
            ctx.materials.write().insert(diffuse);
            renderer.settings.sun_direction = Vec3::X;
            renderer.settings.sun_intensity = 6.0;
        }
        if effect == "gi" {
            let mut emitter =
                Material::preset("dynamic_rtx_barycentrics", PhysicalSurfaceType::Custom);
            emitter.shading_model = MaterialShadingModel::Unlit;
            emitter.emissive = [1.0, 0.01, 0.01];
            emitter.emissive_strength = 12.0;
            ctx.materials.write().insert(emitter);
            ctx.world
                .write()
                .get_mut(caster_id)
                .context("Missing GI emitter")?
                .transform
                .scale = Vec3::new(3.0, 5.0, 1.0);
            renderer.settings.sun_intensity = 0.0;
            renderer.settings.ssr_enabled = false;
            renderer.settings.rt_enabled = false;
            renderer.settings.contact_shadows_enabled = false;
            renderer.settings.gi_enabled = true;
            renderer.settings.gi_intensity = 1.0;
            renderer.settings.rtx_ray_budget = RayBudgetPreset::HighQuality;
        }
        let mut samples = Vec::new();
        for (name, height) in [("in", 0.0), ("out", 3.0), ("return", 0.0)] {
            let pose = [Mat4::from_translation(Vec3::Y * height); 271];
            ensure!(renderer.queue_skin_pose_with_morphs(&mesh.name, mesh, &pose, &[0.4, -0.1]));
            let mut region = Vec::new();
            for frame in 0..if effect == "gi" { 12 } else { 1 } {
                if frame == 0 {
                    let path = output.join(format!("{effect}-{name}.png"));
                    renderer.request_screenshot_png(ctx, &path)?;
                }
                renderer.render_frame(ctx, camera, None, None, &[], 1.0, 1.0 / 60.0)?;
                renderer.flush_frame_captures()?;
                for (dx, dy) in offsets {
                    let sample = renderer
                        .readback_rtx_hit(x.wrapping_add_signed(dx), y.wrapping_add_signed(dy))?
                        .context("Primary ray missed receiver")?;
                    ensure!(
                        sample.position[0].abs() < 0.1,
                        "Primary ray did not hit receiver plane"
                    );
                    region.push(sample.radiance);
                }
            }
            samples.push(region);
        }
        let difference = |a: usize, b: usize| {
            samples[a]
                .iter()
                .zip(&samples[b])
                .map(|(&a, &b)| {
                    (Vec3::from_array(a) - Vec3::from_array(b))
                        .abs()
                        .max_element()
                })
                .sum::<f32>()
                / samples[a].len() as f32
        };
        let posed_delta = difference(0, 1);
        let repeat_delta = difference(0, 2);
        if effect != "gi" {
            ensure!(posed_delta > 0.04 && repeat_delta < posed_delta * 0.25,
             "{effect} did not follow the off-camera pose: delta {posed_delta}, repeat {repeat_delta}, samples {samples:?}");
        }
        if effect == "shadow" {
            let luminance = |region: &[[f32; 3]]| {
                region
                    .iter()
                    .map(|&rgb| Vec3::from_array(rgb).dot(Vec3::new(0.2126, 0.7152, 0.0722)))
                    .sum::<f32>()
                    / region.len() as f32
            };
            ensure!(
                luminance(&samples[1]) > luminance(&samples[0]) + 0.03,
                "The receiver did not brighten when skeletal motion moved the shadow away"
            );
        }
        if effect == "gi" {
            let red_bias = |region: &[[f32; 3]]| {
                region
                    .iter()
                    .map(|rgb| rgb[0] - (rgb[1] + rgb[2]) * 0.5)
                    .sum::<f32>()
                    / region.len() as f32
            };
            let red_in = red_bias(&samples[0]);
            let red_out = red_bias(&samples[1]);
            let red_return = red_bias(&samples[2]);
            ensure!(red_in.min(red_return) > red_out + 0.02,
                "Indirect irradiance did not follow skeletal motion: red bias {red_in} → {red_out} → {red_return}");
            effects.insert("gi_red_bias".into(), json!([red_in, red_out, red_return]));
        }
        effects.insert(effect.into(), json!({"radiance_regions": samples, "posed_mean_max_delta": posed_delta, "repeat_mean_max_delta": repeat_delta}));
    }
    Ok(effects.into())
}
