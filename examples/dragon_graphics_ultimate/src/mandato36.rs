//! Mandato 36 live raster anti-aliasing calibration and temporal capture.

use crate::ShowcaseApp;
use anyhow::{bail, Context, Result};
use engine_animation::apply_cpu_skinning_vertices;
use engine_assets::{import_gltf_with_options, GltfImportOptions};
use engine_core::material::{Material, MaterialBlendMode, PhysicalSurfaceType};
use engine_core::world::{Entity, LightComponent, LightKind, World};
use engine_core::EngineContext;
use engine_render::image_metrics::{compute_psnr_rgba8, compute_ssim_rgba8};
use engine_render::view_mode::RasterAa;
use engine_render::vulkan_renderer::VulkanRenderer;
use glam::{Quat, Vec3};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const OUT_ROOT: &str = "docs/benchmarks/mandato36/AntiAliasing";
const TEMPORAL_FRAMES: usize = 24;
const STATIC_WARMUP_FRAMES: usize = 12;

#[derive(Clone, Copy, serde::Deserialize)]
pub(super) struct SkinBenchmark {
    pub instances: usize,
    pub frames: usize,
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub soak_seconds: u64,
    /// Optional visual update strides for the four Animation LOD tiers.
    #[serde(default)]
    pub lod_strides: Option<[u32; 4]>,
    /// Identical meshes in a cohort use one current/previous deformation.
    #[serde(default)]
    pub phase_buckets: Option<usize>,
}

pub(super) fn skin_benchmark() -> Result<Option<SkinBenchmark>> {
    let Some(raw) = std::env::var_os("RDE_SKIN_BENCH") else {
        return Ok(None);
    };
    let raw = raw.to_str().context("RDE_SKIN_BENCH must be UTF-8 JSON")?;
    let config: SkinBenchmark = serde_json::from_str(raw).context("parse RDE_SKIN_BENCH")?;
    anyhow::ensure!(
        (1..=1000).contains(&config.instances)
            && (60..=3600).contains(&config.frames)
            && (640..=3840).contains(&config.width)
            && (360..=2160).contains(&config.height)
            && config.soak_seconds <= 7200
            && config
                .lod_strides
                .is_none_or(|strides| strides[0] == 1
                    && strides.iter().all(|stride| (1..=32).contains(stride)))
            && config
                .phase_buckets
                .is_none_or(|buckets| (1..=config.instances).contains(&buckets)
                    && config.lod_strides.is_none()),
        "Invalid skin benchmark instances, frames or extent"
    );
    Ok(Some(config))
}

fn scene_box(world: &mut World, name: &str, position: Vec3, scale: Vec3, material: &str) {
    let mut entity = Entity::new(name).with_mesh("cube", material);
    entity.transform.position = position;
    entity.transform.scale = scale;
    world.spawn(entity);
}

fn build_edge_scene(app: &mut ShowcaseApp) -> engine_core::camera::Camera {
    crate::register_showcase_materials(&app.ctx);
    let mut glass = Material::preset("m36_lab_translucent_glass", PhysicalSurfaceType::Custom);
    glass.base_color = [0.12, 0.62, 0.82, 1.0];
    glass.opacity = 0.28;
    glass.metallic = 0.0;
    glass.roughness = 0.12;
    glass.blend_mode = MaterialBlendMode::Translucent;
    app.ctx.materials.write().insert(glass);
    let mut world = World::default();
    scene_box(
        &mut world,
        "M36_ground",
        Vec3::new(0.0, -0.08, 0.0),
        Vec3::new(14.0, 0.16, 13.0),
        "lab_asphalt",
    );
    scene_box(
        &mut world,
        "M36_translucent_grid_panel",
        Vec3::new(4.0, 1.05, 0.25),
        Vec3::new(0.82, 1.75, 0.045),
        "m36_lab_translucent_glass",
    );

    // Thin repeated bars and wires expose geometric and sub-pixel aliasing.
    for i in 0..43 {
        let z = -4.1 + i as f32 * 0.195;
        scene_box(
            &mut world,
            &format!("M36_fence_bar_{i}"),
            Vec3::new(-1.35, 1.0, z),
            Vec3::new(0.035, 2.0, 0.035),
            "lab_concrete",
        );
    }
    for (i, y) in [0.18, 1.78].into_iter().enumerate() {
        scene_box(
            &mut world,
            &format!("M36_fence_rail_{i}"),
            Vec3::new(-1.35, y, 0.0),
            Vec3::new(0.09, 0.09, 8.5),
            "lab_chrome",
        );
    }
    for i in 0..9 {
        let x = -4.6 + i as f32 * 0.23;
        let mut cable =
            Entity::new(format!("M36_diagonal_cable_{i}")).with_mesh("cube", "lab_gold");
        cable.transform.position = Vec3::new(x, 1.1 + i as f32 * 0.025, -0.4);
        cable.transform.scale = Vec3::new(0.025, 0.025, 7.5);
        cable.transform.rotation = Quat::from_rotation_x(0.25) * Quat::from_rotation_z(0.12);
        world.spawn(cable);
    }
    for i in 0..13 {
        let mut diagonal =
            Entity::new(format!("M36_diagonal_slat_{i}")).with_mesh("cube", "lab_white");
        diagonal.transform.position = Vec3::new(
            2.4 + (i % 5) as f32 * 0.45,
            0.85,
            -3.2 + (i / 5) as f32 * 2.2,
        );
        diagonal.transform.scale = Vec3::new(0.05, 0.05, 2.4);
        diagonal.transform.rotation = Quat::from_rotation_y(0.72) * Quat::from_rotation_z(0.48);
        world.spawn(diagonal);
    }

    for (i, (name, radius, material)) in [
        ("chrome", 0.48, "lab_chrome"),
        ("gold", 0.37, "lab_gold"),
        ("crimson", 0.43, "lab_car_crimson"),
    ]
    .into_iter()
    .enumerate()
    {
        crate::add_sphere(
            &mut world,
            &format!("M36_metal_sphere_{name}"),
            Vec3::new(-4.2 + i as f32 * 1.0, radius, 2.2),
            radius,
            material,
        );
    }

    let mut moving = Entity::new("M36_moving_sphere").with_mesh("sphere", "lab_green");
    moving.transform.position = Vec3::new(1.0, 0.62, 0.1);
    moving.transform.scale = Vec3::splat(0.62);
    world.spawn(moving);

    crate::add_light(
        &mut world,
        "M36_sun",
        Vec3::new(2.0, 8.0, 4.0),
        engine_core::world::LightKind::Directional,
        [1.0, 0.94, 0.84],
        3.2,
        100.0,
    );
    *app.ctx.world.write() = world;
    let mut camera = engine_core::camera::Camera::default();
    camera.name = "M36_AA_Calibration".into();
    camera.position = Vec3::new(8.7, 5.2, 10.8);
    camera.target = Vec3::new(0.1, 0.85, 0.0);
    camera.fov_degrees = 54.0;
    camera.far = 100.0;
    camera
}

pub(super) fn unique_output_dir(tag: &str) -> Result<PathBuf> {
    let clean: String = tag
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    anyhow::ensure!(!clean.is_empty(), "Run tag must contain a safe character");
    let output_root = std::env::var_os("RED_DRAGON_M36_OUTPUT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(OUT_ROOT));
    let output = output_root.join(clean);
    anyhow::ensure!(
        !output.exists(),
        "Refusing to overwrite existing AA evidence directory {}",
        output.display()
    );
    std::fs::create_dir_all(&output)?;
    Ok(output)
}

fn capture_live(
    renderer: &mut VulkanRenderer,
    ctx: &EngineContext,
    camera: &engine_core::camera::Camera,
    path: &Path,
) -> Result<(
    image::RgbaImage,
    u32,
    f64,
    engine_render::view_mode::RasterResolveStats,
)> {
    anyhow::ensure!(
        !path.exists(),
        "Refusing to overwrite capture {}",
        path.display()
    );
    let started = Instant::now();
    renderer.request_screenshot_png(ctx, path)?;
    let mut frames = 0;
    let mut resolve_stats = engine_render::view_mode::RasterResolveStats::default();
    for _ in 0..60 {
        renderer.render_frame(ctx, camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        frames += 1;
        let frame_stats = renderer.raster_resolve_stats();
        resolve_stats.history_used |= frame_stats.history_used;
        resolve_stats.moving_draws = resolve_stats.moving_draws.max(frame_stats.moving_draws);
        resolve_stats.skinned_draws = resolve_stats.skinned_draws.max(frame_stats.skinned_draws);
        resolve_stats.translucent_items = resolve_stats
            .translucent_items
            .max(frame_stats.translucent_items);
        resolve_stats.reactive_draws = resolve_stats.reactive_draws.max(frame_stats.reactive_draws);
        if path.is_file() {
            let image = image::open(path)
                .with_context(|| format!("Opening rendered capture {}", path.display()))?
                .into_rgba8();
            return Ok((
                image,
                frames,
                started.elapsed().as_secs_f64() * 1000.0,
                resolve_stats,
            ));
        }
    }
    bail!(
        "Raster screenshot did not complete within 60 frames: {}",
        path.display()
    )
}

fn luminance(image: &image::RgbaImage, x: u32, y: u32) -> f32 {
    let pixel = image.get_pixel(x, y).0;
    0.2126 * pixel[0] as f32 + 0.7152 * pixel[1] as f32 + 0.0722 * pixel[2] as f32
}

fn strongest_edge(image: &image::RgbaImage) -> (u32, u32, f32) {
    let mut best = (image.width() / 2, image.height() / 2, 0.0f32);
    let x_range = image.width() / 5..image.width() * 4 / 5;
    let y_range = image.height() / 8..image.height() * 7 / 8;
    for y in y_range.clone() {
        for x in x_range.clone() {
            let edge = (luminance(image, x + 1, y) - luminance(image, x - 1, y)).abs()
                + (luminance(image, x, y + 1) - luminance(image, x, y - 1)).abs();
            if edge > best.2 {
                best = (x, y, edge);
            }
        }
    }
    best
}

fn write_edge_crops(
    images: &[image::RgbaImage],
    names: &[&str],
    directory: &Path,
) -> Result<serde_json::Value> {
    anyhow::ensure!(images.len() == names.len() && !images.is_empty());
    let image = &images[2];
    let (x, y, gradient) = strongest_edge(image);
    let crop_side = 128u32.min(image.width()).min(image.height());
    let left = x
        .saturating_sub(crop_side / 2)
        .min(image.width() - crop_side);
    let top = y
        .saturating_sub(crop_side / 2)
        .min(image.height() - crop_side);
    let mut paths = serde_json::Map::new();
    for (name, image) in names.iter().zip(images) {
        let source = image::imageops::crop_imm(image, left, top, crop_side, crop_side).to_image();
        for zoom in [2u32, 4, 8] {
            let expanded = image::imageops::resize(
                &source,
                crop_side * zoom,
                crop_side * zoom,
                image::imageops::FilterType::Nearest,
            );
            let path = directory.join(format!("{name}_edge_crop_{zoom}x.png"));
            expanded.save(&path)?;
            paths.insert(
                format!("{name}_{zoom}x"),
                json!(path.to_string_lossy().replace('\\', "/")),
            );
        }
    }
    let crop_extent = crop_side * 4;
    let mut sheet = image::RgbaImage::new(crop_extent * images.len() as u32, crop_extent);
    for (index, image) in images.iter().enumerate() {
        let source = image::imageops::crop_imm(image, left, top, crop_side, crop_side).to_image();
        let expanded = image::imageops::resize(
            &source,
            crop_extent,
            crop_extent,
            image::imageops::FilterType::Nearest,
        );
        image::imageops::replace(&mut sheet, &expanded, index as i64 * crop_extent as i64, 0);
    }
    let sheet_path = directory.join("native_fxaa_taa_edge_crop_4x_contact_sheet.png");
    sheet.save(&sheet_path)?;
    Ok(json!({
        "source_capture": "taa_static.png; identical crop applied to native and fxaa",
        "source_crop_xywh": [left, top, crop_side, crop_side],
        "strongest_edge_gradient_luma_0_255": gradient,
        "zoom_nearest": paths,
        "shared_4x_contact_sheet": sheet_path.to_string_lossy().replace('\\', "/"),
    }))
}

fn set_mode(renderer: &mut VulkanRenderer, mode: RasterAa) {
    renderer.settings.raster_aa = mode;
    renderer.settings.render_scale = 1.0;
    renderer.settings.temporal_sharpen = 0.0;
    renderer.settings.show_editor_floor_grid = false;
}

pub fn run_aa(app: &mut ShowcaseApp, tag: Option<&str>) -> Result<()> {
    let tag = tag.map(str::to_owned).unwrap_or_else(|| {
        format!(
            "run_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |time| time.as_secs())
        )
    });
    let output = unique_output_dir(&tag)?;
    let mut camera = build_edge_scene(app);
    let renderer = app
        .renderer
        .as_mut()
        .context("Vulkan renderer is not initialized")?;
    renderer.settings.view_mode = engine_render::view_mode::ViewportMode::Lit;
    renderer.settings.tone_mapper = engine_render::color_grading::ToneMapperKind::AgX;
    renderer.settings.exposure = 1.0;
    renderer.settings.show_editor_floor_grid = false;

    let mut captures = serde_json::Map::new();
    let mut images = Vec::new();
    for (name, mode) in [
        ("native", RasterAa::Native),
        ("fxaa", RasterAa::Fxaa),
        ("taa", RasterAa::Taa),
    ] {
        set_mode(renderer, mode);
        let warmup = if mode == RasterAa::Taa {
            STATIC_WARMUP_FRAMES
        } else {
            2
        };
        for _ in 0..warmup {
            renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
        }
        let path = output.join(format!("{name}_static.png"));
        let (image, rendered_frames, elapsed_ms, resolve_stats) =
            capture_live(renderer, &app.ctx, &camera, &path)?;
        captures.insert(
            name.into(),
            json!({
                "path": path.to_string_lossy().replace('\\', "/"),
                "extent": [image.width(), image.height()],
                "warmup_frames": warmup,
                "capture_frames": rendered_frames,
                "capture_wall_ms": elapsed_ms,
                "raster_resolve_stats": resolve_stats,
            }),
        );
        images.push(image);
    }

    let native = images[0].as_raw();
    let fxaa = images[1].as_raw();
    let taa = images[2].as_raw();
    let edge_crop = write_edge_crops(&images, &["native", "fxaa", "taa"], &output)?;
    let mut contact_sheet = image::RgbaImage::new(images[0].width() * 3, images[0].height());
    for (index, image) in images.iter().enumerate() {
        image::imageops::replace(
            &mut contact_sheet,
            image,
            (index as i64) * image.width() as i64,
            0,
        );
    }
    let contact_path = output.join("native_fxaa_taa_contact_sheet.png");
    contact_sheet.save(&contact_path)?;

    set_mode(renderer, RasterAa::Taa);
    let mut temporal_sequence = Vec::with_capacity(TEMPORAL_FRAMES);
    let mut temporal_capture_frames = Vec::with_capacity(TEMPORAL_FRAMES);
    let mut temporal_resolve_stats = Vec::with_capacity(TEMPORAL_FRAMES);
    let camera_offset = camera.position - camera.target;
    for frame in 0..TEMPORAL_FRAMES {
        let t = frame as f32 / (TEMPORAL_FRAMES - 1) as f32;
        let angle = t * 0.24;
        camera.position = camera.target + Quat::from_rotation_y(angle) * camera_offset;
        let moving_id = app
            .ctx
            .world
            .read()
            .entities
            .values()
            .find(|entity| entity.name == "M36_moving_sphere")
            .map(|entity| entity.id);
        if let Some(moving_id) = moving_id {
            if let Some(entity) = app.ctx.world.write().get_mut(moving_id) {
                entity.transform.position.x = 1.0 + (angle * 5.0).sin() * 0.32;
            }
        }
        let path = output.join(format!("taa_motion_{frame:02}.png"));
        let (image, frame_count, _, resolve_stats) =
            capture_live(renderer, &app.ctx, &camera, &path)?;
        temporal_sequence.push(image.into_raw());
        temporal_capture_frames.push(frame_count);
        temporal_resolve_stats.push(resolve_stats);
    }
    let temporal = engine_render::visual_regression::analyze_temporal_motion_sequence(
        &temporal_sequence,
        images[0].width(),
        images[0].height(),
    )?;

    let report = json!({
        "mandato": "36",
        "run_tag": tag,
        "renderer": "live Vulkan swapchain raster path",
        "gpu": renderer.gpu_name,
        "validation_layers_active": renderer.validation_layers_active,
        "description": "Thin repeated fence bars, diagonal cables/slats, metal spheres, ground contact, and a moving sphere. TAA motion sequence changes both camera and object position.",
        "aa_captures": captures,
        "same_view_metrics": {
            "native_vs_fxaa": {
                "psnr_db": compute_psnr_rgba8(native, fxaa),
                "ssim": compute_ssim_rgba8(native, fxaa),
            },
            "native_vs_taa": {
                "psnr_db": compute_psnr_rgba8(native, taa),
                "ssim": compute_ssim_rgba8(native, taa),
            },
            "fxaa_vs_taa": {
                "psnr_db": compute_psnr_rgba8(fxaa, taa),
                "ssim": compute_ssim_rgba8(fxaa, taa),
            },
        },
        "temporal": {
            "metrics": temporal,
            "requested_frames": TEMPORAL_FRAMES,
            "rendered_frames_per_capture": temporal_capture_frames,
            "raster_resolve_stats_per_capture": temporal_resolve_stats,
            "camera_orbit_total_radians": 0.24,
            "moving_sphere_x_amplitude_m": 0.32,
            "sequence_directory": output.to_string_lossy().replace('\\', "/"),
            "interpretation_limit": "Inter-frame SSIM/MAE include real camera and object motion; these metrics identify instability but are not motion-compensated image-quality scores.",
        },
        "edge_crop": edge_crop,
        "contact_sheet": contact_path.to_string_lossy().replace('\\', "/"),
        "scene_settings": {
            "tone_mapper": "AgX",
            "exposure": 1.0,
            "render_scale": 1.0,
            "temporal_sharpen": 0.0,
        },
    });
    let report_path = output.join("anti_aliasing_capture_report.json");
    std::fs::write(&report_path, serde_json::to_vec_pretty(&report)?)?;
    println!("Mandato 36 live AA evidence: {}", report_path.display());
    Ok(())
}

/// Runs a real imported skinned mesh through CPU pose evaluation and the live Vulkan TAA path.
pub fn run_skin_aa(
    app: &mut ShowcaseApp,
    asset: &Path,
    tag: &str,
    external_fbx_animation: Option<&Path>,
) -> Result<()> {
    anyhow::ensure!(
        asset.is_file(),
        "glTF/GLB asset does not exist: {}",
        asset.display()
    );
    let output = unique_output_dir(tag)?;
    let texture_cache = std::env::var_os("RED_DRAGON_M36_TEXTURE_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("RedDragonEngine-M36-gltf-images"));
    let mut bundle = import_gltf_with_options(asset, &texture_cache, GltfImportOptions::default())
        .with_context(|| format!("Importing real character asset {}", asset.display()))?;
    let mut fbx_retarget_diagnostics = Vec::new();
    let mut fbx_clip_per_skeleton = vec![None; bundle.skeletons.len()];
    if let Some(fbx_path) = external_fbx_animation {
        anyhow::ensure!(
            fbx_path.is_file(),
            "FBX animation does not exist: {}",
            fbx_path.display()
        );
        for skeleton_index in 0..bundle.skeletons.len() {
            let (target_skeleton, clip, report) =
                engine_assets::fbx_binary_anim::import_binary_fbx_animation(
                    fbx_path,
                    None,
                    Some(&bundle.skeletons[skeleton_index]),
                )
                .with_context(|| {
                    format!(
                        "Retargeting {} onto skeleton {}",
                        fbx_path.display(),
                        bundle.skeletons[skeleton_index].name
                    )
                })?;
            anyhow::ensure!(
                target_skeleton.bones.len() == bundle.skeletons[skeleton_index].bones.len()
                    && report.retargeted_tracks > 0,
                "FBX animation did not map onto skeleton {}",
                bundle.skeletons[skeleton_index].name
            );
            let clip_index = bundle.animations.len();
            fbx_retarget_diagnostics.push(json!({
                "target_skeleton": bundle.skeletons[skeleton_index].name,
                "source_bones": report.bone_count,
                "source_tracks": report.animated_tracks,
                "retargeted_tracks": report.retargeted_tracks,
                "duration_s": clip.duration,
            }));
            bundle.animations.push(clip);
            bundle.animation_skeleton_bindings.push(skeleton_index);
            fbx_clip_per_skeleton[skeleton_index] = Some(clip_index);
        }
        anyhow::ensure!(
            fbx_clip_per_skeleton.iter().any(Option::is_some),
            "FBX animation mapped to no imported skeleton"
        );
    }
    anyhow::ensure!(
        bundle.animation_skeleton_bindings.len() == bundle.animations.len(),
        "Importer did not preserve clip-to-skeleton bindings"
    );
    let mut best_clip_per_skeleton = vec![None; bundle.skeletons.len()];
    for (clip_index, (&skeleton_index, clip)) in bundle
        .animation_skeleton_bindings
        .iter()
        .zip(&bundle.animations)
        .enumerate()
    {
        if clip.tracks.is_empty() || skeleton_index >= best_clip_per_skeleton.len() {
            continue;
        }
        let current = best_clip_per_skeleton[skeleton_index];
        if current.is_none_or(|current: usize| {
            clip.tracks.len() > bundle.animations[current].tracks.len()
        }) {
            best_clip_per_skeleton[skeleton_index] = Some(clip_index);
        }
    }
    for (skeleton_index, clip_index) in fbx_clip_per_skeleton.iter().enumerate() {
        if let Some(clip_index) = clip_index {
            best_clip_per_skeleton[skeleton_index] = Some(*clip_index);
        }
    }
    let mut parts = Vec::new();
    for mesh in bundle
        .meshes
        .iter()
        .filter(|mesh| !mesh.skin_weights.is_empty())
    {
        let Some(&skeleton_index) = bundle.mesh_skeleton_bindings.get(&mesh.name) else {
            continue;
        };
        anyhow::ensure!(skeleton_index < bundle.skeletons.len());
        let key = format!("m36_skin_probe_{}_{}", std::process::id(), parts.len());
        parts.push((
            mesh,
            skeleton_index,
            best_clip_per_skeleton[skeleton_index],
            key,
        ));
    }
    anyhow::ensure!(!parts.is_empty(), "Asset has no retained skinned meshes");
    anyhow::ensure!(
        parts.iter().any(|(_, _, clip, _)| clip.is_some()),
        "Asset has no supported animation clip for its skinned meshes"
    );
    let benchmark = skin_benchmark()?;
    let rtx_probe = std::env::var("RDE_SKIN_PROBE_RTX").unwrap_or_default();
    let use_rtx = matches!(rtx_probe.as_str(), "1" | "static" | "unlit" | "balanced");
    let dynamic_rtx = use_rtx && rtx_probe != "static";
    anyhow::ensure!(
        !use_rtx || benchmark.is_none(),
        "Use the Raster benchmark without RDE_SKIN_PROBE_RTX"
    );
    let parts_per_instance = parts.len();
    let instances = benchmark.map_or(1, |config| config.instances);
    let phase_buckets = benchmark.and_then(|config| config.phase_buckets);
    let deformation_groups = phase_buckets.unwrap_or(instances);
    for instance in 1..deformation_groups {
        for i in 0..parts_per_instance {
            let (mesh, skeleton, clip, _) = parts[i];
            parts.push((
                mesh,
                skeleton,
                clip,
                format!("m36_skin_instance_{instance}_{i}"),
            ));
        }
    }
    {
        let mut registry = app.ctx.asset_registry.write();
        for (mesh, _, _, key) in &parts {
            let mut render_mesh = (*mesh).clone();
            render_mesh.name = key.clone();
            registry.register_mesh(key.clone(), render_mesh, false);
        }
    }

    let imported_material_names: std::collections::HashSet<_> = bundle
        .materials
        .iter()
        .map(|material| material.name.clone())
        .collect();
    {
        let mut materials = app.ctx.materials.write();
        for material in &bundle.materials {
            let mut material = material.clone();
            if rtx_probe == "unlit" {
                material.shading_model = engine_core::material::MaterialShadingModel::Unlit;
            }
            materials.insert(material);
        }
        if parts
            .iter()
            .any(|(mesh, _, _, _)| !imported_material_names.contains(&mesh.material_name))
        {
            let mut fallback =
                Material::preset("m36_skin_probe_material", PhysicalSurfaceType::Custom);
            fallback.base_color = [0.72, 0.38, 0.24, 1.0];
            fallback.metallic = 0.0;
            fallback.roughness = 0.62;
            materials.insert(fallback);
        }
    }

    let mut min = Vec3::splat(f32::INFINITY);
    let mut max = Vec3::splat(f32::NEG_INFINITY);
    for (mesh, _, _, _) in &parts {
        let bounds = mesh.aabb();
        min = min.min(bounds.min);
        max = max.max(bounds.max);
    }
    let center = (min + max) * 0.5;
    let extent = max - min;
    let columns = (instances as f32).sqrt().ceil() as usize;
    let rows = instances.div_ceil(columns);
    let spacing = (extent.x.max(extent.z) * 1.8).max(1.8);
    let grid_width = columns.saturating_sub(1) as f32 * spacing;
    let grid_depth = rows.saturating_sub(1) as f32 * spacing;
    let placement_position = |index: usize| {
        Vec3::new(
            (index % columns) as f32 * spacing - grid_width * 0.5,
            0.0,
            (index / columns) as f32 * spacing - grid_depth * 0.5,
        )
    };

    let mut world = World::default();
    for index in 0..instances * parts_per_instance {
        let placement = index / parts_per_instance;
        let group = placement % deformation_groups;
        let (mesh, _, _, key) = &parts[group * parts_per_instance + index % parts_per_instance];
        let material_name = if imported_material_names.contains(&mesh.material_name) {
            mesh.material_name.as_str()
        } else {
            "m36_skin_probe_material"
        };
        let mut entity = Entity::new(format!("M36_animated_character_part_{index}"))
            .with_mesh(key.clone(), material_name);
        entity.transform.position = placement_position(placement);
        world.spawn(entity);
    }
    let mut floor_material = Material::preset("m36_character_floor", PhysicalSurfaceType::Custom);
    floor_material.base_color = [0.24, 0.27, 0.31, 1.0];
    floor_material.metallic = 0.0;
    floor_material.roughness = 0.86;
    app.ctx.materials.write().insert(floor_material);
    let floor_thickness = 0.08;
    let mut floor =
        Entity::new("M36_character_contact_floor").with_mesh("cube", "m36_character_floor");
    floor.transform.position = Vec3::new(center.x, min.y - floor_thickness * 0.5, center.z);
    floor.transform.scale = Vec3::new(
        (extent.x * 2.2 + grid_width).max(4.0),
        floor_thickness,
        (extent.z * 2.2 + grid_depth).max(4.0),
    );
    world.spawn(floor);
    let mut sun = LightComponent::default();
    sun.kind = LightKind::Directional;
    sun.color = [1.0, 0.93, 0.82];
    sun.intensity = 4.0;
    let mut light_entity = Entity::new("M36_character_key_light").with_light(sun);
    light_entity.transform.rotation = Quat::from_rotation_x(-0.75) * Quat::from_rotation_y(0.55);
    world.spawn(light_entity);
    *app.ctx.world.write() = world;

    let radius = (extent + Vec3::new(grid_width, 0.0, grid_depth))
        .length()
        .max(0.25)
        * 0.65;
    let mut camera = engine_core::camera::Camera::default();
    camera.name = "M36_Real_Skinned_Character".into();
    camera.target = center;
    camera.position = center + Vec3::new(radius * 1.7, radius * 0.62, radius * 2.8);
    camera.fov_degrees = 42.0;
    camera.near = 0.02;
    camera.far = radius * 30.0;

    let renderer = app
        .renderer
        .as_mut()
        .context("Vulkan renderer is not initialized")?;
    renderer.settings.view_mode = engine_render::view_mode::ViewportMode::Lit;
    renderer.settings.tone_mapper = engine_render::color_grading::ToneMapperKind::AgX;
    renderer.settings.exposure = 1.0;
    renderer.settings.show_editor_floor_grid = false;
    set_mode(renderer, RasterAa::Taa);
    let max_clip_duration = parts
        .iter()
        .filter_map(|(_, _, clip_index, _)| clip_index.map(|index| &bundle.animations[index]))
        .map(|clip| clip.duration)
        .fold(0.0f32, f32::max);
    let mut max_displacement_by_part = vec![0.0f32; parts.len()];
    let mut clip_names = std::collections::BTreeSet::new();
    let mut max_skinned_draws = 0u32;
    let mut max_compute_meshes = 0usize;
    let mut compute_frames = 0usize;
    renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
    if use_rtx {
        use engine_render::vulkan_renderer::rtx_production::{RayBudgetPreset, RtxProductionMode};
        renderer.settings.rtx_production_mode = RtxProductionMode::HybridRtxRealtime;
        renderer.settings.rtx_ray_budget = if rtx_probe == "balanced" {
            RayBudgetPreset::Balanced
        } else {
            RayBudgetPreset::Performance1Spp
        };
        renderer.settings.rt_enabled = true;
        anyhow::ensure!(
            !dynamic_rtx || renderer.uses_rtx_dynamic_geometry(),
            "RTX probe requires RDE_RTX_DYNAMIC_GEOMETRY=1 on a compatible device"
        );
    }

    if let Some(config) = benchmark {
        use engine_animation::lod_scheduler::{AnimLodConfig, CharacterAnimLodCache};
        const WARMUP: usize = 48;
        let host_before = crate::mandato34::host_snapshot();
        let mut samples = Vec::with_capacity(config.frames);
        let mut poses = vec![Vec::new(); bundle.skeletons.len()];
        let mut matrices = vec![Vec::new(); bundle.skeletons.len()];
        let mut final_stats = renderer.compute_skinning_stats();
        let mut frame = 0;
        let mut measured_start = None;
        let mut soak_log = (config.soak_seconds != 0)
            .then(|| std::fs::File::create(output.join("soak.ndjson")))
            .transpose()?;
        let initial_backend = renderer.skinning_mode;
        let mut last_interval = None;
        let lod_config = AnimLodConfig::default();
        let mut lod_caches = config.lod_strides.map(|strides| {
            let caches = (0..instances)
                .map(|index| {
                    CharacterAnimLodCache::new(&bundle.skeletons[parts[0].1], index as u32)
                })
                .collect::<Vec<_>>();
            (strides, caches)
        });
        loop {
            if frame == WARMUP {
                measured_start = Some(Instant::now());
            }
            let elapsed = measured_start.map_or(0.0, |start| start.elapsed().as_secs_f64());
            if frame >= WARMUP + config.frames && elapsed >= config.soak_seconds as f64 {
                break;
            }
            if soak_log.is_some() && frame >= WARMUP {
                let interval = elapsed as u64 / 300;
                if last_interval != Some(interval) {
                    use engine_render::vulkan_renderer::SkinningMode;
                    renderer.skinning_mode = if interval % 2 == 0 {
                        initial_backend
                    } else {
                        SkinningMode::Cpu
                    };
                    renderer.set_frame_pacing(engine_core::perf_budget::FramePacingConfig {
                        frames_in_flight: if interval % 2 == 0 { 2 } else { 3 },
                        ..Default::default()
                    })?;
                    last_interval = Some(interval);
                }
            }
            let frame_start = Instant::now();
            let mut animation_ms = 0.0;
            let mut skin_queue_ms = 0.0;
            let mut evaluated_characters = 0;
            let mut lod_distribution = [0usize; 4];
            for (index, character) in parts.chunks(parts_per_instance).enumerate() {
                if let Some((strides, caches)) = &mut lod_caches {
                    let cache = &mut caches[index];
                    let evaluate = cache.begin_visual_frame(
                        &lod_config,
                        camera.position.distance(placement_position(index)),
                        *strides,
                        false,
                        frame == 0,
                    );
                    lod_distribution[cache.tier as usize] += 1;
                    if !evaluate {
                        continue;
                    }
                }
                evaluated_characters += 1;
                let started = Instant::now();
                let phase = phase_buckets
                    .map_or(index as f32 * 0.13, |buckets| index as f32 / buckets as f32);
                let progress = (frame as f32 / 24.0 + phase).fract();
                for (skeleton_index, rig) in bundle.skeletons.iter().enumerate() {
                    let pose = &mut poses[skeleton_index];
                    if let Some(clip) = best_clip_per_skeleton[skeleton_index] {
                        let clip = &bundle.animations[clip];
                        clip.sample_pose_into(clip.duration * progress, rig, pose);
                    } else {
                        pose.clear();
                        pose.extend(rig.bones.iter().map(|bone| bone.local_bind_pose));
                    }
                    matrices[skeleton_index] = rig.compute_skin_matrices(pose);
                }
                animation_ms += started.elapsed().as_secs_f64() * 1000.0;
                let started = Instant::now();
                for (mesh, rig, _, key) in character {
                    anyhow::ensure!(
                        renderer.queue_skin_pose(key, mesh, &matrices[*rig]),
                        "missing benchmark mesh {key}"
                    );
                }
                skin_queue_ms += started.elapsed().as_secs_f64() * 1000.0;
            }
            renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
            final_stats = renderer.compute_skinning_stats();
            if frame >= WARMUP && (soak_log.is_none() || (frame - WARMUP) % 120 == 0) {
                samples.push(json!({
                    "frame_wall_ms": frame_start.elapsed().as_secs_f64() * 1000.0,
                    "animation_cpu_ms": animation_ms,
                    "queue_skin_cpu_ms": skin_queue_ms,
                    "compute_record_cpu_ms": final_stats.record_cpu_ms,
                    "completed_frame_gpu_ms": renderer.last_gpu_frame_ms,
                    "completed_skin_gpu_ms": renderer.last_compute_skinning_gpu_ms,
                    "draw_calls": renderer.last_frame_signature.draw_calls,
                    "triangles": renderer.last_frame_signature.triangles,
                    "compute_dispatches": final_stats.dispatches,
                    "dispatched_vertices": final_stats.dispatched_vertices,
                    "evaluated_pose_groups": evaluated_characters,
                    "lod_distribution": lod_distribution,
                }));
                if let Some(log) = &mut soak_log {
                    use std::io::Write;
                    let row = json!({
                        "frame": frame, "elapsed_s": elapsed, "backend": renderer.skinning_mode.label(),
                        "slots": renderer.active_frames_in_flight(), "metrics": samples.last(),
                        "compute_bytes": final_stats.buffer_bytes,
                        "device_local_mib": renderer.device_local_usage_mib(),
                        "host": crate::mandato34::host_snapshot(),
                        "validation": renderer.validation_counts(),
                    });
                    writeln!(log, "{row}")?;
                    log.flush()?;
                }
            }
            frame += 1;
        }
        if renderer.skinning_mode == engine_render::vulkan_renderer::SkinningMode::Gpu {
            anyhow::ensure!(
                final_stats.meshes == parts.len(),
                "GPU benchmark fell back on some meshes"
            );
        }
        std::fs::write(
            output.join("skin_benchmark.json"),
            serde_json::to_vec_pretty(&json!({
                "backend": renderer.skinning_mode.label(),
                "gpu": renderer.gpu_name,
                "instances": instances,
                "parts": parts.len(),
                "animated_vertices": parts[..parts_per_instance].iter().map(|(mesh, _, _, _)| mesh.vertices.len()).sum::<usize>() * instances,
                "deformation_groups": deformation_groups,
                "phase_buckets": phase_buckets,
                "skeleton_bones_per_character": bundle.skeletons.iter().map(|rig| rig.bones.len()).sum::<usize>(),
                "active_gpu_meshes": final_stats.meshes,
                "compute_buffer_bytes": final_stats.buffer_bytes,
                "shared_source_bindings": final_stats.shared_source_bindings,
                "extent": renderer.swapchain_extent(),
                "internal_extent": renderer.last_frame_signature.internal_render_extent,
                "present_mode": renderer.present_mode_label(),
                "raster_aa": renderer.settings.raster_aa,
                "dynamic_resolution_target_fps": renderer.settings.raster_target_fps,
                "profile": renderer.last_frame_signature.profile_label,
                "memory_budget": renderer.query_memory_budget(),
                "device_local_usage_mib": renderer.device_local_usage_mib(),
                "host_before": host_before,
                "host_after": crate::mandato34::host_snapshot(),
                "warmup": WARMUP,
                "lod_strides": config.lod_strides,
                "measured_frames": frame - WARMUP,
                "measured_elapsed_s": measured_start.map(|start| start.elapsed().as_secs_f64()),
                "samples": samples,
            }))?,
        )?;
        return Ok(());
    }

    let frame_count = 24usize;
    let mut captures = Vec::with_capacity(frame_count);
    let mut morph_weights = Vec::new();
    for frame in 0..frame_count {
        let progress = frame as f32 / frame_count as f32;
        let mut sampled_morphs = std::collections::BTreeMap::new();
        for (part_index, (mesh, skeleton_index, clip_index, key)) in parts.iter().enumerate() {
            let skeleton = &bundle.skeletons[*skeleton_index];
            let mut pose: Vec<_> = skeleton
                .bones
                .iter()
                .map(|bone| bone.local_bind_pose)
                .collect();
            morph_weights.clear();
            morph_weights.extend_from_slice(&mesh.default_morph_weights);
            if let Some(clip_index) = clip_index {
                let clip = &bundle.animations[*clip_index];
                let time = clip.duration * progress;
                clip.sample_pose_into(time, skeleton, &mut pose);
                clip_names.insert(clip.name.clone());
                let tracks = bundle.morph_animations.get(&clip.name).or_else(|| {
                    let suffix = format!("@{}", skeleton.name);
                    bundle
                        .morph_animations
                        .get(clip.name.strip_suffix(&suffix)?)
                });
                if let Some(track) = tracks.and_then(|tracks| tracks.get(&mesh.name)) {
                    track.sample_into(time, &mut morph_weights);
                    sampled_morphs.insert(mesh.name.as_str(), morph_weights.clone());
                }
            }
            let matrices = skeleton.compute_skin_matrices(&pose);
            let vertices = if morph_weights.is_empty() {
                apply_cpu_skinning_vertices(mesh, &matrices)
            } else {
                let mut vertices = mesh.vertices.clone();
                engine_animation::skin_morphed_vertices_into(
                    mesh,
                    &matrices,
                    &morph_weights,
                    &mut vertices,
                );
                vertices
            };
            for (bind, animated) in mesh.vertices.iter().zip(&vertices) {
                max_displacement_by_part[part_index] = max_displacement_by_part[part_index].max(
                    (Vec3::from_array(bind.position) - Vec3::from_array(animated.position))
                        .length(),
                );
            }
            anyhow::ensure!(
                renderer.queue_skin_pose_with_morphs(key, mesh, &matrices, &morph_weights),
                "could not queue {key}"
            );
        }
        let t = max_clip_duration * progress;
        let path = output.join(format!("taa_skin_motion_{frame:02}.png"));
        renderer.request_screenshot_png(&app.ctx, &path)?;
        let mut rendered = 0;
        let mut capture_skinned_draws = 0u32;
        let mut capture_translucent_items = 0u32;
        let mut capture_reactive_draws = 0u32;
        let mut render_skin_stats = Vec::new();
        for _ in 0..60 {
            renderer.render_frame(&app.ctx, &camera, None, None, &[], 1.0, 1.0 / 60.0)?;
            rendered += 1;
            let stats = renderer.raster_resolve_stats();
            capture_skinned_draws = capture_skinned_draws.max(stats.skinned_draws);
            capture_translucent_items = capture_translucent_items.max(stats.translucent_items);
            capture_reactive_draws = capture_reactive_draws.max(stats.reactive_draws);
            let compute = renderer.compute_skinning_stats();
            let rtx_metrics = renderer
                .last_rtx_production_metrics()
                .filter(|_| dynamic_rtx);
            let used_compute = rtx_metrics.map_or(compute.meshes, |m| {
                (m.dynamic_blas_builds + m.dynamic_blas_refits) as usize
            });
            max_compute_meshes = max_compute_meshes.max(used_compute);
            compute_frames += usize::from(used_compute > 0);
            render_skin_stats.push(json!({
                "gpu_meshes": used_compute,
                "gpu_vertices": compute.vertices,
                "gpu_dispatches": compute.dispatches,
                "gpu_palette_matrices": compute.palette_matrices,
                "compute_buffer_bytes": compute.buffer_bytes,
                "compute_record_cpu_ms": compute.record_cpu_ms,
                "completed_compute_gpu_ms": renderer.last_compute_skinning_gpu_ms,
                "deformation_motion_draws": stats.skinned_draws,
                "rtx": rtx_metrics,
            }));
            if path.is_file() {
                break;
            }
        }
        anyhow::ensure!(
            path.is_file(),
            "Vulkan capture did not complete: {}",
            path.display()
        );
        max_skinned_draws = max_skinned_draws.max(capture_skinned_draws);
        captures.push(json!({
            "frame": frame,
            "clip_time_s": t,
            "rendered_frames": rendered,
            "morph_weights": sampled_morphs,
            "path": path.to_string_lossy().replace('\\', "/"),
            "max_skinned_draws_during_capture": capture_skinned_draws,
            "max_translucent_items_during_capture": capture_translucent_items,
            "max_reactive_draws_during_capture": capture_reactive_draws,
            "render_skin_stats": render_skin_stats,
        }));
    }
    anyhow::ensure!(
        use_rtx || max_skinned_draws > 0,
        "Raster resolve reported no skinned draws"
    );
    if rtx_probe != "static"
        && renderer.skinning_mode == engine_render::vulkan_renderer::SkinningMode::Gpu
    {
        anyhow::ensure!(
            max_compute_meshes == parts.len(),
            "GPU probe requested: only {max_compute_meshes}/{} parts used Vulkan compute",
            parts.len()
        );
    }
    let max_vertex_displacement_m = max_displacement_by_part
        .iter()
        .copied()
        .fold(0.0f32, f32::max);
    anyhow::ensure!(
        max_vertex_displacement_m > 0.001,
        "Selected animation produced no measurable vertex deformation"
    );
    let report = json!({
        "mandato": "36",
        "renderer": if use_rtx { "live Vulkan Hybrid RTX" } else { "live Vulkan raster TAA" },
        "swapchain_extent": renderer.swapchain_extent(),
        "rtx_budget": use_rtx.then_some(renderer.settings.rtx_ray_budget),
        "imported_tangent_morph_targets": bundle.meshes.iter().flat_map(|mesh| &mesh.morph_targets)
            .filter(|target| !target.tangent_deltas.is_empty()).map(|target| &target.name).collect::<Vec<_>>(),
        "default_morph_weights": bundle.meshes.iter().filter(|mesh| !mesh.default_morph_weights.is_empty())
            .map(|mesh| (mesh.name.as_str(), mesh.default_morph_weights.as_slice()))
            .collect::<std::collections::BTreeMap<_, _>>(),
        "rtx_probe": rtx_probe,
        "asset": asset.to_string_lossy(),
        "external_fbx_animation": external_fbx_animation.map(|path| path.to_string_lossy()),
        "fbx_retargeting": fbx_retarget_diagnostics,
        "skinned_parts": parts.iter().enumerate().map(|(index, (mesh, skeleton_index, clip_index, _))| json!({
            "mesh": mesh.name,
            "vertices": mesh.vertices.len(),
            "skeleton": bundle.skeletons[*skeleton_index].name,
            "skeleton_bones": bundle.skeletons[*skeleton_index].bones.len(),
            "material": mesh.material_name,
            "material_blend_mode": bundle.materials.iter()
                .find(|material| material.name == mesh.material_name)
                .map(|material| format!("{:?}", material.blend_mode))
                .unwrap_or_else(|| "Fallback".into()),
            "clip": clip_index.map(|index| bundle.animations[index].name.as_str()),
            "max_vertex_displacement_m": max_displacement_by_part[index],
        })).collect::<Vec<_>>(),
        "animation_clips": clip_names,
        "animation_duration_s": max_clip_duration,
        "skin_bind_pose_meshes_repaired": bundle.gltf_diagnostics.as_ref()
            .map(|diagnostics| diagnostics.skin_bind_pose_meshes_repaired)
            .unwrap_or_default(),
        "max_vertex_displacement_m": max_vertex_displacement_m,
        "max_skinned_draws": max_skinned_draws,
        "requested_skinning": renderer.skinning_mode.label(),
        "max_compute_meshes": max_compute_meshes,
        "submitted_frames_with_compute_skinning": compute_frames,
        "captures": captures,
        "interpretation_limit": "Displacement is measured from the CPU reference. GPU counters record the live compute path; raster motion counters report draw participation, not per-pixel velocity error.",
    });
    std::fs::write(
        output.join("skin_aa_report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("Mandato 36 real skinned TAA evidence: {}", output.display());
    Ok(())
}
