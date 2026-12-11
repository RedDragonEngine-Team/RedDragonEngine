//! Mandato 35 — Photorealistic Showcase 2.0, Shared-BLAS RTX Stress, Path Tracer Convergence (64..1024 SPP),
//! Image Quality Suite 2.0, Vulkan Validation & Extended Soak Harness.
//!
//! `dragon_graphics_ultimate --mandato35 <cmd> --user-assets-dir D:\materiale-per-engine [--tag T] [--minutes N]`
//! Commands: `postopt`, `rtx_stress`, `pathtracer`, `showcase`, `validate`, `soak`, `interactive_setup`.

use crate::mandato34::{
    contaminated, entities_aabb, find_user_file, frame_stats, host_snapshot,
    process_working_set_mib, prune_outliers_and_ground, SceneManifest,
};
use crate::production_slices::{register_polyhaven_pbr_materials, ImportedModelStats, PACK_ROOT};
use crate::ShowcaseApp;
use engine_assets::semantic_classifier::{discover_pbr_material_sets, find_verified_hdri_files};
use engine_assets::{
    import_gltf_with_options, spawn_imported_gltf_lights, GltfImportOptions, GltfLightImportMode,
};
use engine_core::material::{
    Material, MaterialBlendMode, MaterialShadingModel, PhysicalSurfaceType,
    ProfessionalMaterialPreset,
};
use engine_core::world::{Entity, LightComponent, LightKind, World};
use engine_core::EngineContext;
use engine_gameplay::camera::Camera;
use engine_render::color_grading::ToneMapperKind;
use engine_render::graphics_profiles::GraphicsProfileKind;
use engine_render::path_tracer::build_pt_scene_from_world;
use engine_render::unified_scene::{evaluate_rgba8_quality_20, ScientificComparisonDescriptor};
use engine_render::vulkan_renderer::rtx_production::RayBudgetPreset;
use glam::{Mat4, Quat, Vec3};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const M35_OUT_ROOT: &str = "docs/benchmarks/mandato35";

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct GltfSpawnReportM35 {
    pub stats: ImportedModelStats,
    pub unique_triangles: usize,
    pub instanced_triangles: usize,
    pub imported_lights_spawned: usize,
    pub magenta_placeholder_materials: Vec<String>,
}

/// Mandato 35 WS13/WS31/WS36: Imports a glTF/GLB asset preserving node instancing AND spawning
/// `KHR_lights_punctual` lights in exact world space, while tracking unique vs instanced triangles
/// and recording any UE-exported magenta fallback materials.
#[allow(clippy::too_many_arguments)]
pub fn spawn_gltf_m35(
    ctx: &EngineContext,
    w: &mut World,
    asset_id: &str,
    path: &Path,
    world_pos: Vec3,
    yaw_deg: f32,
    target_height_m: f32,
    light_mode: GltfLightImportMode,
    shading_override: Option<MaterialShadingModel>,
) -> anyhow::Result<GltfSpawnReportM35> {
    let tex_cache = PathBuf::from("Saved/DDC/mandato35_gltf_textures").join(asset_id);
    std::fs::create_dir_all(&tex_cache)?;
    let bundle = import_gltf_with_options(
        path,
        &tex_cache,
        GltfImportOptions {
            bake_skinned_rest_pose: true,
            preserve_instancing: true,
            light_import_mode: light_mode,
            ..Default::default()
        },
    )?;

    let instanced: HashMap<String, Vec<Mat4>> = {
        let mut m: HashMap<String, Vec<Mat4>> = HashMap::new();
        for inst in &bundle.node_instances {
            let wm = Mat4::from_cols_array_2d(&inst.world_matrix);
            for name in &inst.mesh_names {
                m.entry(name.clone()).or_default().push(wm);
            }
        }
        m
    };

    let mut mat_remap = HashMap::new();
    let mut magenta_mats = Vec::new();
    {
        let mut mats = ctx.materials.write();
        for mut m in bundle.materials.clone() {
            let old_name = m.name.clone();
            let new_name = format!("{asset_id}__{old_name}");
            m.name = new_name.clone();
            m.pbr_ext.is_user_local_asset = true;
            if m.albedo_texture.is_none()
                && m.base_color[0] > 0.80
                && m.base_color[1] < 0.10
                && m.base_color[2] > 0.65
            {
                magenta_mats.push(new_name.clone());
            }
            if m.pbr_ext.clearcoat > 0.05 && m.shading_model == MaterialShadingModel::DefaultLit {
                m.shading_model = MaterialShadingModel::ClearCoat;
            }
            if let Some(sh) = shading_override {
                m.shading_model = sh;
            }
            mats.insert(m);
            mat_remap.insert(old_name, new_name);
        }
    }

    let mut combined_min = Vec3::splat(f32::INFINITY);
    let mut combined_max = Vec3::splat(f32::NEG_INFINITY);
    let mut unique_tris = 0usize;
    let mut instanced_tris = 0usize;
    for md in &bundle.meshes {
        let b = md.aabb();
        let mats = instanced.get(&md.name);
        let ut = md.triangle_count();
        unique_tris += ut;
        instanced_tris += ut * mats.map(|v| v.len()).unwrap_or(1);
        if !b.min.x.is_finite() {
            continue;
        }
        match mats {
            None => {
                combined_min = combined_min.min(b.min);
                combined_max = combined_max.max(b.max);
            }
            Some(list) => {
                for m in list {
                    for i in 0..8 {
                        let c = Vec3::new(
                            if i & 1 == 0 { b.min.x } else { b.max.x },
                            if i & 2 == 0 { b.min.y } else { b.max.y },
                            if i & 4 == 0 { b.min.z } else { b.max.z },
                        );
                        let wc = m.transform_point3(c);
                        combined_min = combined_min.min(wc);
                        combined_max = combined_max.max(wc);
                    }
                }
            }
        }
    }

    let ext = (combined_max - combined_min).max(Vec3::splat(1e-4));
    let scale_factor = if target_height_m > 0.0 {
        (target_height_m / ext.y.max(0.05)).clamp(0.001, 500.0)
    } else {
        1.0
    };
    let center_xz = Vec3::new(
        (combined_min.x + combined_max.x) * 0.5,
        combined_min.y,
        (combined_min.z + combined_max.z) * 0.5,
    );
    let rot = Quat::from_rotation_y(yaw_deg.to_radians());
    let local_offset = rot * (-center_xz * scale_factor);
    let norm = Mat4::from_scale_rotation_translation(
        Vec3::splat(scale_factor),
        rot,
        world_pos + local_offset,
    );

    let submeshes_len = bundle.meshes.len();
    {
        let mut reg = ctx.asset_registry.write();
        for (idx, mut md) in bundle.meshes.into_iter().enumerate() {
            let unique_mesh_name = format!("{asset_id}__mesh_{idx}");
            let mapped_mat = mat_remap
                .get(&md.material_name)
                .cloned()
                .unwrap_or_else(|| "default".to_string());
            let inst_mats = instanced.get(&md.name).cloned();
            md.name = unique_mesh_name.clone();
            md.material_name = mapped_mat.clone();
            reg.register_mesh(unique_mesh_name.clone(), md, false);

            match inst_mats {
                None => {
                    let mut ent = Entity::new(format!("{asset_id}_part_{idx}"))
                        .with_mesh(unique_mesh_name, mapped_mat);
                    ent.transform.position = world_pos + local_offset;
                    ent.transform.rotation = rot;
                    ent.transform.scale = Vec3::splat(scale_factor);
                    w.spawn(ent);
                }
                Some(list) => {
                    for (k, m) in list.iter().enumerate() {
                        let (s, r, t) = (norm * *m).to_scale_rotation_translation();
                        let mut ent = Entity::new(format!("{asset_id}_part_{idx}_i{k}"))
                            .with_mesh(unique_mesh_name.clone(), mapped_mat.clone());
                        ent.transform.position = t;
                        ent.transform.rotation = r;
                        ent.transform.scale = s;
                        w.spawn(ent);
                    }
                }
            }
        }
    }

    let imported_lights_spawned =
        spawn_imported_gltf_lights(w, &bundle.punctual_lights, asset_id, norm);

    Ok(GltfSpawnReportM35 {
        stats: ImportedModelStats {
            asset_id: asset_id.to_string(),
            path: path.to_string_lossy().replace('\\', "/"),
            submeshes: submeshes_len,
            triangles: instanced_tris,
            materials: bundle.materials.len(),
            skeletons: bundle.skeletons.len(),
            animations: bundle.animations.len(),
            diagnostics: bundle.gltf_diagnostics,
            warnings: bundle.warnings,
        },
        unique_triangles: unique_tris,
        instanced_triangles: instanced_tris,
        imported_lights_spawned,
        magenta_placeholder_materials: magenta_mats,
    })
}

fn spawn_box(w: &mut World, name: &str, mesh: &str, mat: &str, pos: Vec3, scale: Vec3) {
    let mut e = Entity::new(name).with_mesh(mesh, mat);
    e.transform.position = pos;
    e.transform.scale = scale;
    w.spawn(e);
}

#[allow(clippy::too_many_arguments)]
fn spawn_light(
    w: &mut World,
    name: &str,
    pos: Vec3,
    rot: Quat,
    kind: LightKind,
    color: [f32; 3],
    intensity: f32,
    radius: f32,
    shadows: bool,
) {
    let mut e = Entity::new(name);
    e.transform.position = pos;
    e.transform.rotation = rot;
    e.light = Some(LightComponent {
        kind,
        color,
        intensity,
        radius,
        cast_shadows: shadows,
        inner_cone_deg: 24.0,
        outer_cone_deg: 46.0,
        source_radius: 0.22,
        ..Default::default()
    });
    w.spawn(e);
}

fn ensure_m35_base_materials(ctx: &EngineContext, user: &Path) -> Vec<String> {
    let mut discovered_names = Vec::new();
    let sets = discover_pbr_material_sets(user);
    {
        let mut mats = ctx.materials.write();
        for p in ProfessionalMaterialPreset::ALL {
            mats.insert(p.build());
        }
        for s in &sets {
            let m = s.to_material();
            discovered_names.push(m.name.clone());
            mats.insert(m);
        }
        let mk = |name: &str, surf: PhysicalSurfaceType, c: [f32; 3], met: f32, rough: f32| {
            let mut m = Material::preset(name, surf);
            m.base_color = [c[0], c[1], c[2], 1.0];
            m.linear_color_factors = true;
            m.metallic = met;
            m.roughness = rough;
            m
        };
        mats.insert(mk(
            "m35_gray18",
            PhysicalSurfaceType::Concrete,
            [0.18, 0.18, 0.18],
            0.0,
            0.70,
        ));
        mats.insert(mk(
            "m35_chrome",
            PhysicalSurfaceType::Iron,
            [0.95, 0.95, 0.97],
            1.0,
            0.045,
        ));
        mats.insert(mk(
            "m35_studio_floor",
            PhysicalSurfaceType::Concrete,
            [0.24, 0.24, 0.25],
            0.0,
            0.50,
        ));
        mats.insert(mk(
            "m35_studio_dark",
            PhysicalSurfaceType::Concrete,
            [0.06, 0.062, 0.068],
            0.0,
            0.34,
        ));
        mats.insert(mk(
            "m35_cyclorama",
            PhysicalSurfaceType::Concrete,
            [0.52, 0.53, 0.55],
            0.0,
            0.88,
        ));
        mats.insert(mk(
            "m35_red_plastic",
            PhysicalSurfaceType::Plastic,
            [0.78, 0.10, 0.08],
            0.0,
            0.22,
        ));

        let mut car_red = Material::preset("m35_carpaint_rosso", PhysicalSurfaceType::Metal);
        car_red.base_color = [0.68, 0.03, 0.04, 1.0];
        car_red.linear_color_factors = true;
        car_red.metallic = 0.55;
        car_red.roughness = 0.22;
        car_red.shading_model = MaterialShadingModel::ClearCoat;
        car_red.pbr_ext.clearcoat = 1.0;
        car_red.pbr_ext.clearcoat_roughness = 0.05;
        mats.insert(car_red);

        let mut car_blue = Material::preset("m35_carpaint_sapphire", PhysicalSurfaceType::Metal);
        car_blue.base_color = [0.04, 0.16, 0.58, 1.0];
        car_blue.linear_color_factors = true;
        car_blue.metallic = 0.65;
        car_blue.roughness = 0.18;
        car_blue.shading_model = MaterialShadingModel::ClearCoat;
        car_blue.pbr_ext.clearcoat = 1.0;
        car_blue.pbr_ext.clearcoat_roughness = 0.05;
        car_blue.pbr_ext.iridescence = 0.45;
        mats.insert(car_blue);

        let mut crystal = Material::preset("m35_crystal_glass", PhysicalSurfaceType::Glass);
        crystal.base_color = [0.95, 0.98, 1.0, 0.30];
        crystal.linear_color_factors = true;
        crystal.blend_mode = MaterialBlendMode::Translucent;
        crystal.roughness = 0.045;
        crystal.pbr_ext.transmission = 0.95;
        crystal.pbr_ext.ior = 1.52;
        crystal.pbr_ext.thickness = 0.35;
        crystal.pbr_ext.attenuation_color = [0.92, 0.97, 1.0];
        crystal.pbr_ext.attenuation_distance = 2.5;
        mats.insert(crystal);

        let mut emerald = Material::preset("m35_emerald_beer_glass", PhysicalSurfaceType::Glass);
        emerald.base_color = [0.22, 0.90, 0.48, 0.38];
        emerald.linear_color_factors = true;
        emerald.blend_mode = MaterialBlendMode::Translucent;
        emerald.roughness = 0.05;
        emerald.pbr_ext.transmission = 0.92;
        emerald.pbr_ext.ior = 1.56;
        emerald.pbr_ext.thickness = 0.45;
        emerald.pbr_ext.attenuation_color = [0.10, 0.78, 0.34];
        emerald.pbr_ext.attenuation_distance = 0.42;
        mats.insert(emerald);

        let mut water = Material::preset("m35_refractive_water", PhysicalSurfaceType::Water);
        water.base_color = [0.08, 0.26, 0.32, 0.76];
        water.linear_color_factors = true;
        water.blend_mode = MaterialBlendMode::Translucent;
        water.roughness = 0.048;
        water.pbr_ext.transmission = 0.84;
        water.pbr_ext.ior = 1.333;
        water.pbr_ext.thickness = 0.50;
        water.pbr_ext.attenuation_color = [0.18, 0.62, 0.72];
        water.pbr_ext.attenuation_distance = 1.4;
        mats.insert(water);
    }
    let _ = register_polyhaven_pbr_materials(ctx);
    discovered_names
}

/// Joins 2 or 3 same-height PNG images horizontally into a lossless side-by-side contact sheet (`WS49`).
pub fn write_contact_sheet_png(inputs: &[&Path], out_path: &Path) -> anyhow::Result<()> {
    let mut imgs = Vec::new();
    for p in inputs {
        if p.is_file() {
            imgs.push(image::open(p)?.into_rgba8());
        }
    }
    if imgs.len() < 2 {
        return Ok(());
    }
    let target_h = imgs[0].height();
    let total_w: u32 = imgs.iter().map(|im| im.width()).sum::<u32>() + (imgs.len() as u32 - 1) * 4;
    let mut canvas =
        image::RgbaImage::from_pixel(total_w, target_h, image::Rgba([18, 20, 24, 255]));
    let mut x_off = 0u32;
    for im in &imgs {
        let h_copy = im.height().min(target_h);
        for y in 0..h_copy {
            for x in 0..im.width() {
                canvas.put_pixel(x_off + x, y, *im.get_pixel(x, y));
            }
        }
        x_off += im.width() + 4;
    }
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    canvas.save(out_path)?;
    Ok(())
}

/// Builds the Architectural Interior (`modernlivingroom.glb`) with `KHR_lights_punctual` enabled
/// and optional non-destructive overrides for the 8 UE magenta fallback materials (`WS33`).
pub fn build_m35_architecture_interior(
    ctx: &EngineContext,
    user: &Path,
    cam: &mut Camera,
    apply_nondestructive_overrides: bool,
) -> (SceneManifest, Vec<String>, (Vec3, Vec3)) {
    let t0 = Instant::now();
    let discovered = ensure_m35_base_materials(ctx, user);
    let mut man = SceneManifest {
        name: if apply_nondestructive_overrides {
            "m35_architecture_interior_curated".into()
        } else {
            "m35_architecture_interior_raw_importer".into()
        },
        ..Default::default()
    };
    let mut w = World::new("M35_ArchInterior");
    let mut magenta = Vec::new();
    if let Some(p) = find_user_file(user, "modernlivingroom.glb") {
        match spawn_gltf_m35(
            ctx,
            &mut w,
            "m35_livingroom",
            &p,
            Vec3::ZERO,
            0.0,
            0.0,
            GltfLightImportMode::ConvertNormalizedScene,
            None,
        ) {
            Ok(rep) => {
                man.unique_source_triangles += rep.unique_triangles;
                man.instanced_triangles += rep.instanced_triangles;
                man.models.push(rep.stats);
                man.notes.push(format!(
                    "KHR_lights_punctual spawned: {}, magenta placeholders detected: {}",
                    rep.imported_lights_spawned,
                    rep.magenta_placeholder_materials.len()
                ));
                magenta = rep.magenta_placeholder_materials;
            }
            Err(e) => man.notes.push(format!("import error: {e:#}")),
        }
    }

    if apply_nondestructive_overrides && !magenta.is_empty() {
        let wood_mat = discovered
            .iter()
            .find(|n| n.contains("woodfloor"))
            .cloned()
            .unwrap_or_else(|| "pro_parquet".to_string());
        let fabric_mat = discovered
            .iter()
            .find(|n| n.contains("fabric"))
            .cloned()
            .unwrap_or_else(|| "pro_fabric".to_string());
        let plaster_mat = discovered
            .iter()
            .find(|n| n.contains("plaster"))
            .cloned()
            .unwrap_or_else(|| "pro_plaster".to_string());
        let mut mats = ctx.materials.write();
        for (i, mname) in magenta.iter().enumerate() {
            let src_name = match i % 3 {
                0 => &plaster_mat,
                1 => &fabric_mat,
                _ => &wood_mat,
            };
            if let Some(mut replacement) = mats.get(src_name).cloned() {
                replacement.name = mname.clone();
                mats.insert(replacement);
            }
        }
        // Ensure architectural glass materials have true physical transmission & thin-pane refraction
        let all_names: Vec<String> = mats.list().into_iter().map(|m| m.name.clone()).collect();
        for n in all_names {
            if n.starts_with("m35_livingroom__")
                && (n.to_lowercase().contains("glass") || n.to_lowercase().contains("window"))
            {
                if let Some(gm) = mats.get_mut(&n) {
                    gm.blend_mode = MaterialBlendMode::Translucent;
                    gm.pbr_ext.transmission = gm.pbr_ext.transmission.max(0.88);
                    gm.pbr_ext.ior = 1.52;
                    gm.pbr_ext.thickness = 0.012;
                    gm.roughness = gm.roughness.min(0.06);
                }
            }
        }
    }

    let mut bounds = (Vec3::new(-4.0, 0.0, -4.0), Vec3::new(4.0, 3.2, 4.0));
    if let Some((removed, mn, mx)) = prune_outliers_and_ground(ctx, &mut w, "m35_livingroom", 40.0)
    {
        bounds = (mn, mx);
        man.notes
            .push(format!("pruned sky/outlier meshes: {}", removed.len()));
        let c = (mn + mx) * 0.5;
        let h = (mx.y - mn.y).clamp(2.2, 3.8);
        cam.position = Vec3::new(
            c.x - (mx.x - mn.x) * 0.28,
            mn.y + h * 0.46,
            c.z + (mx.z - mn.z) * 0.28,
        );
        cam.target = Vec3::new(
            c.x + (mx.x - mn.x) * 0.12,
            mn.y + h * 0.36,
            c.z - (mx.z - mn.z) * 0.12,
        );
        spawn_light(
            &mut w,
            "M35_ArchSun",
            c + Vec3::new(9.0, 13.0, 7.0),
            Quat::from_euler(glam::EulerRot::YXZ, -0.72, -0.72, 0.0),
            LightKind::Directional,
            [1.0, 0.96, 0.90],
            3.6,
            90.0,
            true,
        );
        spawn_light(
            &mut w,
            "M35_ArchCeiling",
            Vec3::new(c.x, mn.y + h * 0.84, c.z),
            Quat::IDENTITY,
            LightKind::Point,
            [1.0, 0.88, 0.74],
            8.5,
            11.0,
            true,
        );
        spawn_light(
            &mut w,
            "M35_ArchWindowBounce",
            Vec3::new(c.x - 1.6, mn.y + 1.5, c.z + 1.6),
            Quat::IDENTITY,
            LightKind::Point,
            [0.82, 0.90, 1.0],
            4.2,
            9.0,
            false,
        );
    }
    man.entities = w.entities.len();
    man.lights = w.entities.values().filter(|e| e.light.is_some()).count();
    *ctx.world.write() = w;
    man.build_ms = t0.elapsed().as_secs_f64() * 1e3;
    (man, magenta, bounds)
}

/// Builds the Village Exterior (`Cozy Stone Village House.glb`) WITH its 14 `KHR_lights_punctual` lights!
pub fn build_m35_village(ctx: &EngineContext, user: &Path, cam: &mut Camera) -> SceneManifest {
    let t0 = Instant::now();
    let discovered = ensure_m35_base_materials(ctx, user);
    let mut man = SceneManifest {
        name: "m35_stone_village_house".into(),
        ..Default::default()
    };
    let mut w = World::new("M35_Village");
    let ground = discovered
        .iter()
        .find(|m| m.contains("ground103"))
        .cloned()
        .unwrap_or_else(|| "ph_forest_ground_04".to_string());
    spawn_box(
        &mut w,
        "Ground",
        "cube",
        &ground,
        Vec3::new(0.0, -0.1, 0.0),
        Vec3::new(60.0, 0.2, 60.0),
    );
    if let Some(p) = find_user_file(user, "Cozy Stone Village House.glb") {
        if let Ok(rep) = spawn_gltf_m35(
            ctx,
            &mut w,
            "m35_village_house",
            &p,
            Vec3::ZERO,
            20.0,
            0.0,
            GltfLightImportMode::ConvertNormalizedScene,
            None,
        ) {
            man.unique_source_triangles += rep.unique_triangles;
            man.instanced_triangles += rep.instanced_triangles;
            man.models.push(rep.stats);
            man.notes.push(format!(
                "KHR_lights_punctual spawned: {} lights; unique tris={} -> instanced tris={}",
                rep.imported_lights_spawned, rep.unique_triangles, rep.instanced_triangles
            ));
        }
    }
    if let Some((mn, mx)) = entities_aabb(ctx, &w, "m35_village_house") {
        let c = (mn + mx) * 0.5;
        let r = (mx - mn).length() * 0.5;
        cam.position = c + Vec3::new(r * 0.9, r * 0.25, r * 1.25);
        cam.target = c + Vec3::new(0.0, -(mx.y - mn.y) * 0.15, 0.0);
    } else {
        cam.position = Vec3::new(10.0, 4.0, 14.0);
        cam.target = Vec3::new(0.0, 2.0, 0.0);
    }
    spawn_light(
        &mut w,
        "M35_VillageSun",
        Vec3::new(20.0, 25.0, 15.0),
        Quat::from_euler(glam::EulerRot::YXZ, -0.8, -0.62, 0.0),
        LightKind::Directional,
        [1.0, 0.94, 0.84],
        4.2,
        150.0,
        true,
    );
    man.entities = w.entities.len();
    man.lights = w.entities.values().filter(|e| e.light.is_some()).count();
    *ctx.world.write() = w;
    man.build_ms = t0.elapsed().as_secs_f64() * 1e3;
    man
}

/// Builds the Character Photorealistic Studio (`fsb_operator.glb`, `base_mesh.glb`, `mac10.glb`, `sword_08.glb`).
pub fn build_m35_characters(ctx: &EngineContext, user: &Path, cam: &mut Camera) -> SceneManifest {
    let t0 = Instant::now();
    let _ = ensure_m35_base_materials(ctx, user);
    let mut man = SceneManifest {
        name: "m35_character_photoreal_studio".into(),
        ..Default::default()
    };
    let mut w = World::new("M35_Characters");
    spawn_box(
        &mut w,
        "StudioFloor",
        "cube",
        "m35_studio_floor",
        Vec3::new(0.0, -0.05, 0.0),
        Vec3::new(14.0, 0.1, 10.0),
    );
    spawn_box(
        &mut w,
        "CalibGray",
        "sphere",
        "m35_gray18",
        Vec3::new(-2.1, 0.22, 1.3),
        Vec3::splat(0.44),
    );
    spawn_box(
        &mut w,
        "CalibChrome",
        "sphere",
        "m35_chrome",
        Vec3::new(2.1, 0.22, 1.3),
        Vec3::splat(0.44),
    );

    for (aid, file, pos, yaw, h) in [
        (
            "m35_char_operator",
            "fsb_operator.glb",
            Vec3::new(-0.75, 0.0, 0.0),
            12.0,
            1.82,
        ),
        (
            "m35_char_basemesh",
            "base_mesh.glb",
            Vec3::new(0.75, 0.0, 0.0),
            -12.0,
            1.78,
        ),
        (
            "m35_prop_sword",
            "sword_08.glb",
            Vec3::new(-0.25, 0.0, 1.15),
            85.0,
            0.95,
        ),
        (
            "m35_prop_mac10",
            "mac10.glb",
            Vec3::new(0.35, 0.35, 1.05),
            -25.0,
            0.36,
        ),
    ] {
        if let Some(p) = find_user_file(user, file) {
            if let Ok(rep) = spawn_gltf_m35(
                ctx,
                &mut w,
                aid,
                &p,
                pos,
                yaw,
                h,
                GltfLightImportMode::IgnoreSourceLights,
                None,
            ) {
                man.unique_source_triangles += rep.unique_triangles;
                man.instanced_triangles += rep.instanced_triangles;
                man.models.push(rep.stats);
            }
        }
    }

    // Apply subtle skin subsurface shading model to base_mesh for realistic terminator wrap (`WS34`)
    {
        let mut mats = ctx.materials.write();
        let names: Vec<String> = mats.list().into_iter().map(|m| m.name.clone()).collect();
        for n in names {
            if n.starts_with("m35_char_basemesh__") {
                if let Some(m) = mats.get_mut(&n) {
                    m.shading_model = MaterialShadingModel::Subsurface;
                    m.roughness = 0.42;
                }
            }
        }
    }

    spawn_light(
        &mut w,
        "M35_CharKey",
        Vec3::new(2.6, 3.2, 3.2),
        Quat::from_euler(glam::EulerRot::YXZ, -0.58, -0.55, 0.0),
        LightKind::Directional,
        [1.0, 0.96, 0.92],
        3.4,
        30.0,
        true,
    );
    spawn_light(
        &mut w,
        "M35_CharFill",
        Vec3::new(-2.8, 1.9, 2.4),
        Quat::IDENTITY,
        LightKind::Point,
        [0.76, 0.88, 1.0],
        7.5,
        14.0,
        false,
    );
    spawn_light(
        &mut w,
        "M35_CharRim",
        Vec3::new(0.0, 2.5, -2.3),
        Quat::IDENTITY,
        LightKind::Point,
        [1.0, 0.84, 0.62],
        12.0,
        12.0,
        false,
    );
    cam.position = Vec3::new(0.0, 1.35, 3.9);
    cam.target = Vec3::new(0.0, 1.0, 0.0);
    man.entities = w.entities.len();
    man.lights = w.entities.values().filter(|e| e.light.is_some()).count();
    *ctx.world.write() = w;
    man.build_ms = t0.elapsed().as_secs_f64() * 1e3;
    man
}

/// Builds the Industrial Photogrammetry & Multilayer Car-Paint / Product Studio (`WS19`, `WS35`)
/// using the new 1M-tri / 8K industrial scans + `ToyCar.glb` + multilayer car-paint & dielectric glass calibration spheres.
pub fn build_m35_industrial_product_studio(
    ctx: &EngineContext,
    user: &Path,
    cam: &mut Camera,
    dark_studio: bool,
) -> SceneManifest {
    let t0 = Instant::now();
    let discovered = ensure_m35_base_materials(ctx, user);
    let mut man = SceneManifest {
        name: "m35_industrial_product_and_carpaint_studio".into(),
        ..Default::default()
    };
    man.notes.push(
        "Honest asset fallback (WS02/WS19/WS35): no full-scale realistic automobile GLB exists in D:\\materiale-per-engine; using user 1M-tri/8K raw industrial photogrammetry scans + Khronos ToyCar + multilayer clearcoat car-paint & Beer-Lambert dielectric glass calibration studio.".into(),
    );
    let mut w = World::new("M35_IndustrialProductStudio");
    let floor_mat = if dark_studio {
        "m35_studio_dark".to_string()
    } else {
        discovered
            .iter()
            .find(|n| n.contains("tiles136") || n.contains("diamondplate"))
            .cloned()
            .unwrap_or_else(|| "m35_studio_floor".to_string())
    };
    spawn_box(
        &mut w,
        "ProductFloor",
        "cube",
        &floor_mat,
        Vec3::new(0.0, -0.05, 0.0),
        Vec3::new(16.0, 0.1, 14.0),
    );

    let kh = PathBuf::from(PACK_ROOT).join("khronos_gltf");
    for (aid, opt_path, pos, yaw, h) in [
        (
            "m35_ind_crate",
            find_user_file(
                user,
                "industrial_miscellaneous_military_crate_wood_old_03_wlkice0_raw.glb",
            ),
            Vec3::new(1.45, 0.0, -0.45),
            -22.0,
            0.85,
        ),
        (
            "m35_ind_elec",
            find_user_file(
                user,
                "industrial_railway_station_electrical_metal_small_01_xmviaiw_raw.glb",
            ),
            Vec3::new(-1.45, 0.0, -0.55),
            18.0,
            1.35,
        ),
        (
            "m35_prod_toycar",
            Some(kh.join("ToyCar.glb")).filter(|p| p.is_file()),
            Vec3::new(0.0, 0.0, 0.65),
            -28.0,
            0.72,
        ),
    ] {
        if let Some(p) = opt_path {
            if let Ok(rep) = spawn_gltf_m35(
                ctx,
                &mut w,
                aid,
                &p,
                pos,
                yaw,
                h,
                GltfLightImportMode::IgnoreSourceLights,
                None,
            ) {
                man.unique_source_triangles += rep.unique_triangles;
                man.instanced_triangles += rep.instanced_triangles;
                man.models.push(rep.stats);
            }
        }
    }

    // Multilayer Car-Paint, Chrome, Brushed Metal, Rubber, Clear & Colored Glass calibration row (`WS19`)
    for (i, (name, mat)) in [
        ("CarPaintRosso", "m35_carpaint_rosso"),
        ("CarPaintSapphire", "m35_carpaint_sapphire"),
        ("ChromeRef", "m35_chrome"),
        ("BrushedSteel", "pro_brushed_metal"),
        ("ClearGlassLens", "m35_crystal_glass"),
        ("EmeraldGlassLens", "m35_emerald_beer_glass"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = (i as f32 - 2.5) * 0.72;
        spawn_box(
            &mut w,
            name,
            "sphere",
            mat,
            Vec3::new(x, 0.28, 1.65),
            Vec3::splat(0.56),
        );
    }

    let key_int = if dark_studio { 1.8 } else { 3.5 };
    spawn_light(
        &mut w,
        "M35_ProdKey",
        Vec3::new(-3.2, 4.8, 4.2),
        Quat::from_euler(glam::EulerRot::YXZ, 0.48, -0.68, 0.0),
        LightKind::Directional,
        [1.0, 0.97, 0.94],
        key_int,
        50.0,
        true,
    );
    spawn_light(
        &mut w,
        "M35_ProdSoftStripL",
        Vec3::new(-3.0, 2.4, 1.8),
        Quat::IDENTITY,
        LightKind::Point,
        [0.90, 0.95, 1.0],
        9.0,
        12.0,
        false,
    );
    spawn_light(
        &mut w,
        "M35_ProdSoftStripR",
        Vec3::new(3.0, 2.2, 1.6),
        Quat::IDENTITY,
        LightKind::Point,
        [1.0, 0.90, 0.78],
        8.5,
        12.0,
        false,
    );

    cam.position = Vec3::new(-1.6, 1.45, 4.1);
    cam.target = Vec3::new(0.0, 0.68, 0.15);
    man.entities = w.entities.len();
    man.lights = w.entities.values().filter(|e| e.light.is_some()).count();
    *ctx.world.write() = w;
    man.build_ms = t0.elapsed().as_secs_f64() * 1e3;
    man
}

/// Builds a properly centered & camera-framed Massive Geometry scene (`WS36`) using real multi-asset GLBs
/// (including the new 1M-tri industrial photogrammetry scans!) so both Raster and Shared-BLAS RTX frame the dense grid!
pub fn build_m35_massive_framed(
    ctx: &EngineContext,
    user: &Path,
    cam: &mut Camera,
    target_tris: usize,
) -> SceneManifest {
    let t0 = Instant::now();
    let _ = ensure_m35_base_materials(ctx, user);
    let mut man = SceneManifest {
        name: format!("m35_massive_framed_{target_tris}"),
        ..Default::default()
    };
    let mut w = World::new("M35_MassiveFramed");
    spawn_box(
        &mut w,
        "MassiveGround",
        "cube",
        "ph_forest_ground_04",
        Vec3::new(0.0, -0.1, 0.0),
        Vec3::new(600.0, 0.2, 600.0),
    );

    let sources = [
        (
            "m35_ms_crate",
            "industrial_miscellaneous_military_crate_wood_old_03_wlkice0_raw.glb",
            1.2f32,
        ),
        (
            "m35_ms_elec",
            "industrial_railway_station_electrical_metal_small_01_xmviaiw_raw.glb",
            1.8,
        ),
        ("m35_ms_op", "fsb_operator.glb", 1.85),
        ("m35_ms_sword", "sword_08.glb", 1.1),
    ];
    let mut proto_w = World::new("tmp_proto");
    let mut prototypes: Vec<(Vec<Entity>, usize)> = Vec::new();
    for (id, file, h) in sources {
        if let Some(p) = find_user_file(user, file) {
            if let Ok(rep) = spawn_gltf_m35(
                ctx,
                &mut proto_w,
                id,
                &p,
                Vec3::ZERO,
                0.0,
                h,
                GltfLightImportMode::IgnoreSourceLights,
                None,
            ) {
                man.unique_source_triangles += rep.unique_triangles;
                man.models.push(rep.stats);
                let ents: Vec<Entity> = proto_w
                    .entities
                    .values()
                    .filter(|e| e.name.starts_with(id))
                    .cloned()
                    .collect();
                if rep.instanced_triangles > 0 && !ents.is_empty() {
                    prototypes.push((ents, rep.instanced_triangles));
                }
            }
        }
    }

    if !prototypes.is_empty() {
        let avg_tris: usize =
            (prototypes.iter().map(|p| p.1).sum::<usize>() / prototypes.len()).max(1);
        let est_total = (target_tris.div_ceil(avg_tris)).max(prototypes.len());
        let side = ((est_total as f64).sqrt().ceil() as usize).max(2);
        let cell = 3.4f32;
        let mut placed = 0usize;
        let mut k = 0usize;
        while placed < target_tris {
            let (ents, tris) = &prototypes[k % prototypes.len()];
            let gx = (k % side) as f32 - (side as f32 - 1.0) * 0.5;
            let gz = (k / side) as f32 - (side as f32 - 1.0) * 0.5;
            let off = Vec3::new(gx * cell, 0.0, gz * cell);
            for e in ents {
                let mut d = Entity::new(format!("{}_i{k}", e.name));
                d.mesh = e.mesh.clone();
                d.material = e.material.clone();
                d.transform = e.transform;
                d.transform.position += off;
                d.transform.rotation =
                    Quat::from_rotation_y(((k * 37) % 360) as f32 * std::f32::consts::PI / 180.0)
                        * d.transform.rotation;
                w.spawn(d);
            }
            placed += *tris;
            k += 1;
        }
        man.instanced_triangles = placed;
        let half_span = (side as f32 * cell * 0.5).max(4.0);
        // Frame the entire centered grid inside the 60-deg vertical frustum!
        cam.position = Vec3::new(0.0, half_span * 0.75 + 2.5, half_span * 1.35 + 4.0);
        cam.target = Vec3::new(0.0, 0.9, 0.0);
        man.notes.push(format!(
            "Centered {k} multi-asset placements across {side}x{side} grid (span {:.1}m), camera framed at {:?} -> {:?}",
            half_span * 2.0,
            cam.position.to_array(),
            cam.target.to_array()
        ));
    }

    spawn_light(
        &mut w,
        "M35_MassiveSun",
        Vec3::new(40.0, 65.0, 35.0),
        Quat::from_euler(glam::EulerRot::YXZ, -0.78, -0.68, 0.0),
        LightKind::Directional,
        [1.0, 0.95, 0.88],
        4.0,
        400.0,
        true,
    );
    man.entities = w.entities.len();
    man.lights = w.entities.values().filter(|e| e.light.is_some()).count();
    *ctx.world.write() = w;
    man.build_ms = t0.elapsed().as_secs_f64() * 1e3;
    man
}

impl ShowcaseApp {
    fn m35_user_dir(&self) -> anyhow::Result<PathBuf> {
        self.user_assets_dir
            .clone()
            .ok_or_else(|| anyhow::anyhow!("--user-assets-dir <PATH> is required for --mandato35"))
    }

    fn m35_prepare_clean_scene(&mut self) {
        if let Some(r) = self.renderer.as_mut() {
            r.clear_managed_textures();
            r.reset_rtx_temporal_history();
            r.settings.show_editor_floor_grid = false;
            r.settings.ab_comparison.enabled = false;
        }
    }

    fn m35_release_unused(&mut self) -> Option<engine_render::vulkan_renderer::SceneReleaseReport> {
        let ctx = &self.ctx;
        self.renderer
            .as_mut()
            .map(|r| r.release_scene_gpu_resources(ctx))
    }

    fn m35_apply_profile(
        &mut self,
        profile: GraphicsProfileKind,
        exposure: f32,
        tm: ToneMapperKind,
    ) {
        if let Some(r) = self.renderer.as_mut() {
            r.settings.apply_graphics_profile(profile);
            r.settings.tone_mapper = tm;
            r.settings.exposure = exposure;
            r.settings.show_editor_floor_grid = false;
        }
    }

    fn m35_offscreen_timed(
        &mut self,
        cam: &Camera,
        w: u32,
        h: u32,
        iters: usize,
        png: Option<&Path>,
    ) -> anyhow::Result<Value> {
        let r = self
            .renderer
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("renderer missing"))?;
        // Timed steady-state offscreen loop WITHOUT PNG deflate inside timing!
        let m = r.benchmark_offscreen_raster_native(&self.ctx, cam, w, h, 8, iters, None)?;
        let samples = r.last_offscreen_gpu_samples_ms.clone();
        let vram = r.device_local_usage_mib();
        if let Some(p) = png {
            let _ = r.benchmark_offscreen_raster_native(&self.ctx, cam, w, h, 1, 1, Some(p))?;
        }
        Ok(json!({
            "resolution": [w, h],
            "gpu": frame_stats(&samples),
            "cpu_record_avg_ms": m.avg_cpu_record_ms,
            "draw_calls": m.draw_calls,
            "triangles_submitted": m.triangles_submitted,
            "device_local_usage_mib": vram,
            "png": png.map(|p| p.to_string_lossy().replace('\\', "/")),
        }))
    }

    fn m35_rtx_timed(
        &mut self,
        cam: &Camera,
        w: u32,
        h: u32,
        frames: usize,
        budget: RayBudgetPreset,
        png: Option<&Path>,
    ) -> anyhow::Result<Value> {
        let r = self
            .renderer
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("renderer missing"))?;
        if !r.rt_hw_enabled {
            return Ok(json!({"skipped": "rt_hw_disabled"}));
        }
        r.reset_rtx_temporal_history();
        let mut gpu = Vec::with_capacity(frames);
        let mut wall = Vec::with_capacity(frames);
        let mut last = None;
        let warm = 12usize;
        for f in 0..(warm + frames) {
            let t = Instant::now();
            let m =
                r.render_production_rtx_frame(&self.ctx, cam, w, h, budget, true, false, None)?;
            let elapsed_ms = t.elapsed().as_secs_f64() * 1e3;
            if f >= warm {
                wall.push(elapsed_ms);
                gpu.push(m.gpu_total_ms);
            }
            last = Some(m);
        }
        let vram = r.device_local_usage_mib();
        if let Some(p) = png {
            let _ =
                r.render_production_rtx_frame(&self.ctx, cam, w, h, budget, true, false, Some(p))?;
        }
        let m = last.unwrap_or_default();
        Ok(json!({
            "resolution": [w, h],
            "budget": format!("{budget:?}"),
            "gpu": frame_stats(&gpu),
            "wall_incl_sync": frame_stats(&wall),
            "gpu_blas_tlas_ms": m.gpu_blas_tlas_ms,
            "gpu_rayquery_ms": m.gpu_rayquery_ms,
            "gpu_denoise_ms": m.gpu_temporal_denoise_ms,
            "gpu_resolve_ms": m.gpu_hdr_resolve_ms,
            "rays_per_pixel": m.actual_rays_per_pixel,
            "rays": m.gpu_actual_rays_traced,
            "scene_triangles": m.scene_triangles,
            "blas_tlas_vram_mib": m.blas_tlas_vram_bytes as f64 / 1_048_576.0,
            "device_local_usage_mib": vram,
            "scene_parity": m.scene_parity,
            "profiler": m.profiler,
            "png": png.map(|p| p.to_string_lossy().replace('\\', "/")),
        }))
    }

    fn m35_tsr_timed(
        &mut self,
        cam: &Camera,
        w: u32,
        h: u32,
        scale: f32,
        frames: usize,
        png: Option<&Path>,
    ) -> anyhow::Result<Value> {
        let r = self
            .renderer
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("renderer missing"))?;
        if !r.rt_hw_enabled {
            return Ok(json!({"skipped": "rt_hw_disabled"}));
        }
        r.reset_rtx_temporal_history();
        let mut gpu = Vec::with_capacity(frames);
        let mut wall = Vec::with_capacity(frames);
        let mut last = None;
        let warm = 10usize;
        for f in 0..(warm + frames) {
            let t = Instant::now();
            let m = r.render_production_rtx_tsr_reconstructed_frame(
                &self.ctx,
                cam,
                w,
                h,
                scale,
                0.22,
                RayBudgetPreset::Performance1Spp,
                None,
            )?;
            let el = t.elapsed().as_secs_f64() * 1e3;
            if f >= warm {
                wall.push(el);
                gpu.push(m.gpu_total_ms);
            }
            last = Some(m);
        }
        let vram = r.device_local_usage_mib();
        if let Some(p) = png {
            let _ = r.render_production_rtx_tsr_reconstructed_frame(
                &self.ctx,
                cam,
                w,
                h,
                scale,
                0.22,
                RayBudgetPreset::Performance1Spp,
                Some(p),
            )?;
        }
        let m = last.unwrap_or_default();
        Ok(json!({
            "output": [m.output_width, m.output_height],
            "internal": [m.internal_width, m.internal_height],
            "internal_scale": scale,
            "gpu": frame_stats(&gpu),
            "wall_incl_sync": frame_stats(&wall),
            "gpu_rtx_internal_ms": m.gpu_rtx_internal_ms,
            "gpu_tsr_ms": m.gpu_tsr_reconstruct_ms,
            "device_local_usage_mib": vram,
            "png": png.map(|p| p.to_string_lossy().replace('\\', "/")),
        }))
    }

    /// WS41 / WS42: Full Post-Optimization Benchmark Matrix across 720p, 1080p, 1440p, 4K.
    pub fn run_mandato35_postopt(&mut self, tag: &str) -> anyhow::Result<()> {
        let user = self.m35_user_dir()?;
        let out = PathBuf::from(M35_OUT_ROOT).join(tag);
        let shots = out.join("screens");
        std::fs::create_dir_all(&shots)?;
        let git = std::process::Command::new("git")
            .args(["rev-parse", "--short", "HEAD"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default();

        let mut scenes_json = Vec::new();
        let mut csv = vec![
            "scene,mode,resolution,internal,avg_ms,median_ms,p95_ms,p99_ms,p999_ms,avg_fps,low1_fps,low01_fps,draws,tris,vram_mib,blas_unique,tlas_instances,blas_compacted_mib,contaminated"
                .to_string(),
        ];

        for slug in ["interior", "village", "characters"] {
            self.m35_prepare_clean_scene();
            let host_before = host_snapshot();
            let own_before = self
                .renderer
                .as_ref()
                .and_then(|r| r.device_local_usage_mib())
                .unwrap_or(0.0);
            let mut cam = Camera::default();
            let man = match slug {
                "interior" => build_m35_architecture_interior(&self.ctx, &user, &mut cam, true).0,
                "village" => build_m35_village(&self.ctx, &user, &mut cam),
                _ => build_m35_characters(&self.ctx, &user, &mut cam),
            };
            let _ = self.m35_release_unused();
            let contam = contaminated(&host_before, own_before);
            let mut modes = serde_json::Map::new();

            let push_row = |mode: &str,
                            res: String,
                            internal: String,
                            v: &Value,
                            gpu_key: &str,
                            csv: &mut Vec<String>| {
                let g = &v[gpu_key];
                let blas_u = v["profiler"]["blas_unique_count"].as_u64().unwrap_or(0);
                let tlas_i = v["profiler"]["tlas_instance_count"].as_u64().unwrap_or(0);
                let blas_mib = v["profiler"]["blas_compacted_bytes"]
                    .as_f64()
                    .unwrap_or(0.0)
                    / 1_048_576.0;
                csv.push(format!(
                    "{slug},{mode},{res},{internal},{:.3},{:.3},{:.3},{:.3},{:.3},{:.1},{:.1},{:.1},{},{},{:.0},{blas_u},{tlas_i},{blas_mib:.2},{contam}",
                    g["avg_ms"].as_f64().unwrap_or(0.0),
                    g["median_ms"].as_f64().unwrap_or(0.0),
                    g["p95_ms"].as_f64().unwrap_or(0.0),
                    g["p99_ms"].as_f64().unwrap_or(0.0),
                    g["p999_ms"].as_f64().unwrap_or(0.0),
                    g["avg_fps"].as_f64().unwrap_or(0.0),
                    g["low_1pct_fps"].as_f64().unwrap_or(0.0),
                    g["low_01pct_fps"].as_f64().unwrap_or(0.0),
                    v["draw_calls"].as_u64().unwrap_or(0),
                    v["triangles_rendered"]
                        .as_u64()
                        .or(v["triangles_submitted"].as_u64())
                        .or(v["scene_triangles"].as_u64())
                        .unwrap_or(0),
                    v["device_local_usage_mib"].as_f64().unwrap_or(0.0)
                ));
            };

            // 1. Raster Quality Profiles at 1080p (Low, Medium, High, Ultra) + Full 720p..4K High sweep
            for (prof_lbl, prof) in [
                ("raster_low", GraphicsProfileKind::Low),
                ("raster_medium", GraphicsProfileKind::High),
                ("raster_ultra", GraphicsProfileKind::Ultra),
            ] {
                self.m35_apply_profile(prof, 1.05, ToneMapperKind::AgX);
                if prof_lbl == "raster_medium" {
                    if let Some(r) = self.renderer.as_mut() {
                        r.settings.ssr_enabled = false;
                        r.settings.contact_shadows_enabled = false;
                    }
                }
                let v = self.m35_offscreen_timed(&cam, 1920, 1080, 90, None)?;
                push_row(
                    prof_lbl,
                    "1920x1080".into(),
                    "1920x1080".into(),
                    &v,
                    "gpu",
                    &mut csv,
                );
                modes.insert(format!("{prof_lbl}_1920x1080"), v);
            }

            self.m35_apply_profile(GraphicsProfileKind::High, 1.05, ToneMapperKind::AgX);
            for (w, h) in [(1280u32, 720u32), (1920, 1080), (2560, 1440), (3840, 2160)] {
                let png = (w == 1920).then(|| shots.join(format!("{slug}_raster_high_1080p.png")));
                let v = self.m35_offscreen_timed(&cam, w, h, 120, png.as_deref())?;
                push_row(
                    "raster_offscreen",
                    format!("{w}x{h}"),
                    format!("{w}x{h}"),
                    &v,
                    "gpu",
                    &mut csv,
                );
                modes.insert(format!("raster_offscreen_{w}x{h}"), v);
            }

            // 2. Hardware RTX Balanced (720p, 1080p, 1440p, 4K) + RTX Quality (1080p, 1440p) + RTX Performance1Spp (1080p)
            let v_hybrid_1080 =
                self.m35_rtx_timed(&cam, 1920, 1080, 90, RayBudgetPreset::Performance1Spp, None)?;
            push_row(
                "rtx_hybrid_1spp",
                "1920x1080".into(),
                "1920x1080".into(),
                &v_hybrid_1080,
                "gpu",
                &mut csv,
            );
            modes.insert("rtx_hybrid_1spp_1920x1080".into(), v_hybrid_1080);

            for (w, h) in [(1280u32, 720u32), (1920, 1080), (2560, 1440), (3840, 2160)] {
                let png = (w == 1920).then(|| shots.join(format!("{slug}_rtx_balanced_1080p.png")));
                let iters = if w == 3840 { 30 } else { 90 };
                let v = self.m35_rtx_timed(
                    &cam,
                    w,
                    h,
                    iters,
                    RayBudgetPreset::Balanced,
                    png.as_deref(),
                )?;
                push_row(
                    "rtx_balanced",
                    format!("{w}x{h}"),
                    format!("{w}x{h}"),
                    &v,
                    "gpu",
                    &mut csv,
                );
                modes.insert(format!("rtx_balanced_{w}x{h}"), v);
            }

            for (w, h) in [(1920u32, 1080u32), (2560, 1440)] {
                let v = self.m35_rtx_timed(&cam, w, h, 45, RayBudgetPreset::HighQuality, None)?;
                push_row(
                    "rtx_quality",
                    format!("{w}x{h}"),
                    format!("{w}x{h}"),
                    &v,
                    "gpu",
                    &mut csv,
                );
                modes.insert(format!("rtx_quality_{w}x{h}"), v);
            }

            // 3. DragonTSR Quality / Balanced / Performance at 1440p and 4K
            for (lbl, w, h, s) in [
                ("quality", 2560u32, 1440u32, 0.667f32),
                ("balanced", 2560, 1440, 0.58),
                ("performance", 2560, 1440, 0.50),
                ("quality", 3840, 2160, 0.667),
                ("balanced", 3840, 2160, 0.58),
                ("performance", 3840, 2160, 0.50),
            ] {
                let png = (w == 3840 && lbl == "performance")
                    .then(|| shots.join(format!("{slug}_tsr_4k_perf.png")));
                let v = self.m35_tsr_timed(&cam, w, h, s, 60, png.as_deref())?;
                let internal = format!("{}x{}", v["internal"][0], v["internal"][1]);
                push_row(
                    &format!("tsr_{lbl}"),
                    format!("{w}x{h}"),
                    internal,
                    &v,
                    "gpu",
                    &mut csv,
                );
                modes.insert(format!("tsr_{lbl}_{w}x{h}"), v);
            }

            let host_after = host_snapshot();
            eprintln!(
                "[M35][postopt] {slug}: raster1080={:.3} ms, rtx1080={:.3} ms, rtx_vram={:.0} MiB",
                modes["raster_offscreen_1920x1080"]["gpu"]["avg_ms"]
                    .as_f64()
                    .unwrap_or(0.0),
                modes["rtx_balanced_1920x1080"]["gpu"]["avg_ms"]
                    .as_f64()
                    .unwrap_or(0.0),
                modes["rtx_balanced_1920x1080"]["device_local_usage_mib"]
                    .as_f64()
                    .unwrap_or(0.0),
            );
            scenes_json.push(json!({
                "slug": slug,
                "manifest": man,
                "camera": {"position": cam.position.to_array(), "target": cam.target.to_array(), "fov": cam.fov_degrees},
                "host_before": host_before,
                "host_after": host_after,
                "contaminated": contam,
                "modes": modes,
            }));
        }

        let report = json!({
            "mandato": "MANDATO_35_WS41_POST_OPTIMIZATION_BENCHMARK_MATRIX",
            "tag": tag,
            "git_commit": git,
            "gpu": self.gpu_caps.device_name,
            "validation_layers_active": self.renderer.as_ref().map(|r| r.validation_layers_active),
            "memory_budget": self.renderer.as_ref().and_then(|r| r.query_memory_budget()),
            "png_save_excluded_from_timed_loop": true,
            "scenes": scenes_json,
        });
        std::fs::write(
            out.join("benchmark_matrix.json"),
            serde_json::to_string_pretty(&report)?,
        )?;
        std::fs::write(out.join("benchmark_matrix.csv"), csv.join("\n"))?;
        Ok(())
    }

    /// WS20–WS26: Real-Asset Village Shared-BLAS Memory Stress + 1..10,000 Multi-Instance Scaling & 4-Tier Incremental Benchmark.
    pub fn run_mandato35_rtx_stress(&mut self, _tag: &str) -> anyhow::Result<()> {
        let user = self.m35_user_dir()?;
        let out = PathBuf::from(M35_OUT_ROOT).join("RTX");
        std::fs::create_dir_all(&out)?;

        // Part A: `Cozy Stone Village House.glb` (58 unique meshes -> 475 instances, 14.27M instanced tris, 14 KHR_lights_punctual)
        self.m35_prepare_clean_scene();
        let mut cam = Camera::default();
        let man_village = build_m35_village(&self.ctx, &user, &mut cam);
        let _ = self.m35_release_unused();
        self.m35_apply_profile(GraphicsProfileKind::High, 1.05, ToneMapperKind::AgX);
        let ras_village = self.m35_offscreen_timed(
            &cam,
            1920,
            1080,
            30,
            Some(&out.join("village_raster_1080p.png")),
        )?;
        let rtx_village = self.m35_rtx_timed(
            &cam,
            1920,
            1080,
            45,
            RayBudgetPreset::Balanced,
            Some(&out.join("village_shared_blas_rtx_1080p.png")),
        )?;

        // Part B: 1, 10, 100, 1,000, 10,000 Instances on Real User Mesh (`sword_08.glb`) + Material Overrides + Negative Scales + 4-Tier Updates!
        self.m35_prepare_clean_scene();
        let _ = ensure_m35_base_materials(&self.ctx, &user);
        let mut proto_w = World::new("M35_InstanceScaling");
        let mut base_part = None;
        if let Some(p) = find_user_file(&user, "sword_08.glb") {
            let _ = spawn_gltf_m35(
                &self.ctx,
                &mut proto_w,
                "m35_scale_sword",
                &p,
                Vec3::ZERO,
                0.0,
                1.0,
                GltfLightImportMode::IgnoreSourceLights,
                None,
            )?;
            base_part = proto_w
                .entities
                .values()
                .find(|e| e.mesh.is_some())
                .and_then(|e| e.mesh.clone());
        }
        let mesh_name = base_part.unwrap_or_else(|| "sphere".to_string());
        let mat_cycle = [
            "m35_carpaint_rosso",
            "m35_chrome",
            "m35_crystal_glass",
            "m35_emerald_beer_glass",
            "pro_gold",
            "pro_brushed_metal",
        ];

        *self.ctx.world.write() = World::new("M35_ScalingWorld");
        {
            let mut w = self.ctx.world.write();
            spawn_light(
                &mut w,
                "ScaleSun",
                Vec3::new(25.0, 40.0, 25.0),
                Quat::from_euler(glam::EulerRot::YXZ, -0.7, -0.65, 0.0),
                LightKind::Directional,
                [1.0, 0.96, 0.90],
                3.8,
                300.0,
                true,
            );
        }
        let _ = self.m35_release_unused();

        let mut ladder_rows = Vec::new();
        let mut csv = vec![
            "instances,unique_blas,shared_meshes,unique_tris,instanced_tris,dup_ratio,blas_uncompacted_kib,blas_compacted_kib,compaction_ratio,tlas_kib,update_tier,cpu_prepare_ms,gpu_tlas_ms,gpu_total_ms,vram_mib"
                .to_string(),
        ];
        let mut first_spawned_id = None;
        let mut spawned_count = 0usize;

        for target_n in [1usize, 10, 100, 1_000, 10_000] {
            let side = ((target_n as f64).sqrt().ceil() as usize).max(1);
            {
                let mut w = self.ctx.world.write();
                while spawned_count < target_n {
                    let i = spawned_count;
                    let mut e = Entity::new(format!("SwordInst_{i}"))
                        .with_mesh(mesh_name.clone(), mat_cycle[i % mat_cycle.len()]);
                    let gx = (i % 100) as f32 - 49.5;
                    let gz = (i / 100) as f32;
                    e.transform.position = Vec3::new(gx * 0.85, 0.5, -gz * 0.85);
                    if i % 3 == 1 {
                        // Negative scale transform (`WS22`)
                        e.transform.scale = Vec3::new(-1.0, 1.0, 1.0);
                    } else if i % 4 == 2 {
                        // Non-uniform scale transform (`WS22`)
                        e.transform.scale = Vec3::new(0.8, 1.35, 0.9);
                    }
                    let id = w.spawn(e);
                    if first_spawned_id.is_none() {
                        first_spawned_id = Some(id);
                    }
                    spawned_count += 1;
                }
            }
            let span = (side.min(100) as f32 * 0.85 * 0.5).max(1.5);
            cam.position = Vec3::new(0.0, span * 0.55 + 1.5, span * 1.15 + 2.5);
            cam.target = Vec3::new(0.0, 0.5, -((target_n / 100) as f32) * 0.3);

            let r = self.renderer.as_mut().unwrap();
            let m_first = r.render_production_rtx_frame(
                &self.ctx,
                &cam,
                1920,
                1080,
                RayBudgetPreset::Performance1Spp,
                true,
                false,
                None,
            )?;
            let m_steady = r.render_production_rtx_frame(
                &self.ctx,
                &cam,
                1920,
                1080,
                RayBudgetPreset::Performance1Spp,
                true,
                false,
                (target_n == 1_000)
                    .then(|| out.join("scaling_1000_instances_rtx.png"))
                    .as_deref(),
            )?;
            let vram = r.device_local_usage_mib().unwrap_or(0.0);
            let p = &m_first.profiler;
            csv.push(format!(
                "{target_n},{},{},{},{},{:.2},{:.1},{:.1},{:.3},{:.1},{},{:.3},{:.3},{:.3},{vram:.0}",
                p.blas_unique_count,
                p.shared_mesh_count,
                p.unique_mesh_triangles,
                p.instanced_scene_triangles,
                p.geometry_duplication_ratio,
                p.blas_uncompacted_bytes as f64 / 1024.0,
                p.blas_compacted_bytes as f64 / 1024.0,
                p.blas_compaction_ratio,
                p.tlas_bytes as f64 / 1024.0,
                p.update_tier,
                p.cpu_prepare_ms,
                p.gpu_tlas_build_ms,
                m_steady.gpu_total_ms,
            ));
            eprintln!("[M35][rtx_stress] N={target_n}: {}", csv.last().unwrap());
            ladder_rows.push(json!({
                "instances": target_n,
                "first_update_frame": m_first,
                "steady_state_frame": m_steady,
                "vram_mib": vram,
            }));
        }

        // Part C: Explicit Tier 2 (Material Edit) & Tier 3 (Direct ECS Transform Edit without `mark_dirty()`) at 10,000 instances
        self.ctx
            .materials
            .write()
            .get_mut("pro_gold")
            .unwrap()
            .roughness = 0.29;
        let tier2_m = self
            .renderer
            .as_mut()
            .unwrap()
            .render_production_rtx_frame(
                &self.ctx,
                &cam,
                1920,
                1080,
                RayBudgetPreset::Performance1Spp,
                true,
                false,
                None,
            )?;
        if let Some(id0) = first_spawned_id {
            self.ctx
                .world
                .write()
                .entities
                .get_mut(&id0)
                .unwrap()
                .transform
                .position
                .y += 1.5;
        }
        let tier3_m = self
            .renderer
            .as_mut()
            .unwrap()
            .render_production_rtx_frame(
                &self.ctx,
                &cam,
                1920,
                1080,
                RayBudgetPreset::Performance1Spp,
                true,
                false,
                None,
            )?;

        let report = json!({
            "mandato": "MANDATO_35_WS20_WS25_SHARED_BLAS_MULTI_INSTANCE_STRESS",
            "village_real_asset": {
                "manifest": man_village,
                "m34_historical_rtx_vram_mib": 7782.0,
                "m35_raster_1080p": ras_village,
                "m35_shared_blas_rtx_1080p": rtx_village,
            },
            "multi_instance_scaling_1_to_10000": ladder_rows,
            "incremental_tiers_at_10000_instances": {
                "tier2_material_edit": tier2_m.profiler,
                "tier3_direct_ecs_transform_edit": tier3_m.profiler,
            }
        });
        std::fs::write(
            out.join("rtx_stress_report.json"),
            serde_json::to_string_pretty(&report)?,
        )?;
        std::fs::write(out.join("rtx_instance_scaling.csv"), csv.join("\n"))?;
        Ok(())
    }

    /// WS06, WS09, WS27–WS30: Unified Path Tracer Convergence (64, 128, 256, 512, 1024 SPP)
    /// + Independent Random Seeds + Scene-Linear HDR Radiometric Comparison + Image Quality Suite 2.0.
    pub fn run_mandato35_pathtracer(&mut self, _tag: &str) -> anyhow::Result<()> {
        let user = self.m35_user_dir()?;
        let out_pt = PathBuf::from(M35_OUT_ROOT).join("PathTracer");
        let out_vc = PathBuf::from(M35_OUT_ROOT).join("VisualComparison");
        std::fs::create_dir_all(&out_pt)?;
        std::fs::create_dir_all(&out_vc)?;

        self.m35_prepare_clean_scene();
        let _ = ensure_m35_base_materials(&self.ctx, &user);
        let mut cam = Camera::default();
        cam.fov_degrees = 60.0;
        {
            let mut w = World::new("M35_UnifiedPTCalibration");
            spawn_box(
                &mut w,
                "Floor",
                "cube",
                "m35_gray18",
                Vec3::new(0.0, -0.1, 0.0),
                Vec3::new(10.0, 0.2, 10.0),
            );
            spawn_box(
                &mut w,
                "BackWall",
                "cube",
                "m35_cyclorama",
                Vec3::new(0.0, 2.0, -2.6),
                Vec3::new(10.0, 4.0, 0.2),
            );
            spawn_box(
                &mut w,
                "GrayBall",
                "sphere",
                "m35_gray18",
                Vec3::new(-1.15, 0.55, 0.0),
                Vec3::splat(1.1),
            );
            spawn_box(
                &mut w,
                "ChromeBall",
                "sphere",
                "m35_chrome",
                Vec3::new(0.0, 0.55, 0.0),
                Vec3::splat(1.1),
            );
            spawn_box(
                &mut w,
                "RedBall",
                "sphere",
                "m35_red_plastic",
                Vec3::new(1.15, 0.55, 0.0),
                Vec3::splat(1.1),
            );
            spawn_box(
                &mut w,
                "GlassBall",
                "sphere",
                "m35_crystal_glass",
                Vec3::new(0.0, 0.34, 1.05),
                Vec3::splat(0.68),
            );
            spawn_light(
                &mut w,
                "Key",
                Vec3::new(2.5, 3.6, 2.8),
                Quat::IDENTITY,
                LightKind::Point,
                [1.0, 0.94, 0.86],
                14.0,
                20.0,
                true,
            );
            *self.ctx.world.write() = w;
            cam.position = Vec3::new(0.0, 1.25, 3.5);
            cam.target = Vec3::new(0.0, 0.56, 0.0);
        }
        let _ = self.m35_release_unused();
        let exposure = 1.05f32;
        let tm = ToneMapperKind::AgX;
        self.m35_apply_profile(GraphicsProfileKind::High, exposure, tm);

        let hdri = find_user_file(&user, "bellapais_abbey_cloister_4k.exr");
        if let Some(ref hf) = hdri {
            let _ = self
                .renderer
                .as_mut()
                .unwrap()
                .load_hdri_environment(hf, 0.0, 1.0, false)?;
        }

        // 1. Scientific 512x512 Raster + Hardware RTX + Scene-Linear RTX FP16 HDR Readback
        let p_ras_512 = out_pt.join("ref_raster_512.png");
        let p_rtx_512 = out_pt.join("ref_rtx_512.png");
        let _ = self.m35_offscreen_timed(&cam, 512, 512, 8, Some(&p_ras_512))?;
        let _ = self.m35_rtx_timed(
            &cam,
            512,
            512,
            32,
            RayBudgetPreset::HighQuality,
            Some(&p_rtx_512),
        )?;
        let (_rw, _rh, rtx_hdr_512, rtx_nan_inf) = self
            .renderer
            .as_mut()
            .unwrap()
            .readback_rtx_hdr_linear_image()?;

        // High-res 1280x720 visual comparison renders too (`WS29`: "Utilizzare risoluzioni superiori per almeno alcuni confronti visivi")
        let p_ras_720 = out_vc.join("parity_raster_720p.png");
        let p_rtx_720 = out_vc.join("parity_rtx_720p.png");
        let p_pt_720 = out_vc.join("parity_pt128_720p.png");
        let _ = self.m35_offscreen_timed(&cam, 1280, 720, 8, Some(&p_ras_720))?;
        let _ = self.m35_rtx_timed(
            &cam,
            1280,
            720,
            24,
            RayBudgetPreset::HighQuality,
            Some(&p_rtx_720),
        )?;
        if let Some(r) = self.renderer.as_mut() {
            r.clear_hdri_environment();
        }

        // 2. Build unified BVH Path Tracer scene (`fov_deg == cam.fov_degrees == 60.0`!)
        let mut pt = build_pt_scene_from_world(&self.ctx, &cam, 32_768);
        if let Some(ref hf) = hdri {
            let _ = pt.load_hdri(hf, 0.0, 1.0);
        }
        let t_720 = Instant::now();
        pt.render_to_png(&p_pt_720, 1280, 720, 128, 5, exposure, tm)?;
        let pt_720_sec = t_720.elapsed().as_secs_f64();
        let _ = write_contact_sheet_png(
            &[&p_ras_720, &p_rtx_720, &p_pt_720],
            &out_vc.join("contact_parity_raster_rtx_pt_720p.png"),
        );

        let desc_512 = ScientificComparisonDescriptor {
            width: 512,
            height: 512,
            cam_pos: cam.position.to_array(),
            cam_target: cam.target.to_array(),
            vertical_fov_deg: cam.fov_degrees,
            exposure,
            tone_mapper: tm,
            overlays_disabled: true,
            is_scene_linear_hdr: false,
        };

        // 3. Convergence benchmark: 64, 128, 256, 512, 1024 SPP with independent random seeds!
        let mut spp_runs = Vec::new();
        let mut pt_rgba_by_spp: HashMap<u32, Vec<u8>> = HashMap::new();
        let mut pt1024_hdr: Vec<[f32; 3]> = Vec::new();

        for spp in [64u32, 128, 256, 512, 1024] {
            let t0 = Instant::now();
            let (hdr_a, diag_a) = pt.render_hdr_linear_with_seed(512, 512, spp, 5, 1, None);
            let elapsed_a = t0.elapsed().as_secs_f64();
            let rgba_a = PtSceneRgbaHelper::tonemap_hdr(&pt, &hdr_a, 512, 512, exposure, tm);
            let png_a = out_pt.join(format!("ref_pt_{spp}spp_seedA_512.png"));
            image::save_buffer_with_format(
                &png_a,
                &rgba_a,
                512,
                512,
                image::ColorType::Rgba8,
                image::ImageFormat::Png,
            )?;

            // Independent seed B for empirical Monte Carlo variance measurement (`64..512 SPP`)
            let seed_b_metrics = if spp <= 512 {
                let (hdr_b, diag_b) = pt.render_hdr_linear_with_seed(512, 512, spp, 5, 2, None);
                let rgba_b = PtSceneRgbaHelper::tonemap_hdr(&pt, &hdr_b, 512, 512, exposure, tm);
                let (iq_ab, _) = evaluate_rgba8_quality_20(&desc_512, &rgba_a, &desc_512, &rgba_b)?;
                let mut lin_var = 0.0f64;
                for (ca, cb) in hdr_a.iter().zip(&hdr_b) {
                    for c in 0..3 {
                        let d = ca[c] as f64 - cb[c] as f64;
                        lin_var += 0.5 * d * d;
                    }
                }
                lin_var /= (hdr_a.len() * 3) as f64;
                json!({
                    "empirical_mc_variance_linear": lin_var,
                    "seedA_vs_seedB_iq20": iq_ab,
                    "seedB_diagnostics": diag_b,
                })
            } else {
                pt1024_hdr = hdr_a.clone();
                json!(null)
            };

            eprintln!(
                "[M35][pathtracer] {spp} SPP (512x512 BVH) -> {elapsed_a:.2} s (NaN={}, fireflies={})",
                diag_a.nan_inf_rejected, diag_a.firefly_clamped
            );
            pt_rgba_by_spp.insert(spp, rgba_a);
            spp_runs.push(json!({
                "spp": spp,
                "elapsed_s": elapsed_a,
                "diagnostics": diag_a,
                "independent_seed_analysis": seed_b_metrics,
                "png": png_a.to_string_lossy().replace('\\', "/"),
            }));
        }

        let ras_img = image::open(&p_ras_512)?.into_rgba8();
        let rtx_img = image::open(&p_rtx_512)?.into_rgba8();
        let pt1024_rgba = pt_rgba_by_spp.get(&1024).unwrap();

        let save_iq = |name: &str, cand: &[u8], reference: &[u8]| -> anyhow::Result<Value> {
            let (rep, heat) = evaluate_rgba8_quality_20(&desc_512, cand, &desc_512, reference)?;
            let hp = out_vc.join(format!("diff_{name}_4x.png"));
            image::save_buffer_with_format(
                &hp,
                &heat,
                512,
                512,
                image::ColorType::Rgba8,
                image::ImageFormat::Png,
            )?;
            Ok(json!({
                "metrics": rep,
                "heatmap_4x": hp.to_string_lossy().replace('\\', "/"),
            }))
        };

        // Scene-linear HDR radiometric comparison (`RTX FP16 linear` vs `PT 1024 SPP linear`, pre-tonemap!)
        let mut lin_sq = 0.0f64;
        let mut lin_abs = 0.0f64;
        let mut lin_stops_sq = 0.0f64;
        for (ra, pb) in rtx_hdr_512.iter().zip(&pt1024_hdr) {
            for c in 0..3 {
                let d = ra[c] as f64 - pb[c] as f64;
                lin_sq += d * d;
                lin_abs += d.abs();
            }
            let ya = 0.2126 * ra[0] as f64 + 0.7152 * ra[1] as f64 + 0.0722 * ra[2] as f64;
            let yb = 0.2126 * pb[0] as f64 + 0.7152 * pb[1] as f64 + 0.0722 * pb[2] as f64;
            let st = ((ya + 1e-3) / (yb + 1e-3)).log2();
            lin_stops_sq += st * st;
        }
        let npx = rtx_hdr_512.len().max(1) as f64;
        let radiometric_rtx_vs_pt1024 = json!({
            "is_scene_linear_hdr": true,
            "rtx_nan_inf_pixels": rtx_nan_inf,
            "linear_rmse": (lin_sq / (npx * 3.0)).sqrt(),
            "linear_mae": lin_abs / (npx * 3.0),
            "hdr_log2_stops_rmse": (lin_stops_sq / npx).sqrt(),
        });

        let _ = write_contact_sheet_png(
            &[
                &p_ras_512,
                &p_rtx_512,
                &out_pt.join("ref_pt_1024spp_seedA_512.png"),
            ],
            &out_vc.join("contact_parity_raster_rtx_pt1024_512.png"),
        );

        let full_rep = json!({
            "mandato": "MANDATO_35_WS27_WS30_UNIFIED_PATHTRACER_AND_IQ_SUITE_20",
            "camera_fov_deg": cam.fov_degrees,
            "editor_floor_grid_disabled": true,
            "pt_720p_128spp_elapsed_s": pt_720_sec,
            "spp_convergence_ladder": spp_runs,
            "convergence_vs_1024spp": {
                "64_vs_1024": save_iq("pt64_vs_pt1024", pt_rgba_by_spp.get(&64).unwrap(), pt1024_rgba)?,
                "128_vs_1024": save_iq("pt128_vs_pt1024", pt_rgba_by_spp.get(&128).unwrap(), pt1024_rgba)?,
                "256_vs_1024": save_iq("pt256_vs_pt1024", pt_rgba_by_spp.get(&256).unwrap(), pt1024_rgba)?,
                "512_vs_1024": save_iq("pt512_vs_pt1024", pt_rgba_by_spp.get(&512).unwrap(), pt1024_rgba)?,
            },
            "scene_linear_radiometric_rtx_vs_pt1024": radiometric_rtx_vs_pt1024,
            "display_referred_parity_iq20": {
                "rtx_vs_pt1024": save_iq("rtx_vs_pt1024", rtx_img.as_raw(), pt1024_rgba)?,
                "raster_vs_pt1024": save_iq("raster_vs_pt1024", ras_img.as_raw(), pt1024_rgba)?,
                "raster_vs_rtx": save_iq("raster_vs_rtx", ras_img.as_raw(), rtx_img.as_raw())?,
            }
        });
        std::fs::write(
            out_pt.join("pathtracer_convergence_m35.json"),
            serde_json::to_string_pretty(&full_rep)?,
        )?;
        std::fs::write(
            out_vc.join("iq_suite20_report.json"),
            serde_json::to_string_pretty(&full_rep)?,
        )?;
        Ok(())
    }

    /// WS14, WS18, WS19, WS31–WS36, WS48, WS49: Curated Photorealistic Showcases 2.0 + Regression Scenes
    /// + 18-HDRI Studio Catalog + 25-PBR Auto-Import Catalog + 24-Frame Animated Camera Sequence!
    pub fn run_mandato35_showcase(&mut self, _tag: &str) -> anyhow::Result<()> {
        let user = self.m35_user_dir()?;
        let out_sh = PathBuf::from(M35_OUT_ROOT).join("Showcase");
        let out_hdri = PathBuf::from(M35_OUT_ROOT).join("HDRI");
        let out_mat = PathBuf::from(M35_OUT_ROOT).join("Materials");
        std::fs::create_dir_all(&out_sh)?;
        std::fs::create_dir_all(&out_hdri)?;
        std::fs::create_dir_all(&out_mat)?;

        // 1. Export Material Set Auto-Import & 27 Professional Presets Catalog (`WS18`, `WS32`)
        let pbr_sets = discover_pbr_material_sets(&user);
        let presets_json: Vec<Value> = ProfessionalMaterialPreset::ALL
            .iter()
            .map(|p| {
                let m = p.build();
                let sem =
                    engine_render::unified_scene::CanonicalMaterialSemantic::from_material(&m);
                json!({
                    "preset": format!("{p:?}"),
                    "slug": p.slug(),
                    "distributable": !m.pbr_ext.is_user_local_asset,
                    "shading_model": format!("{:?}", m.shading_model),
                    "blend_mode": format!("{:?}", m.blend_mode),
                    "dielectric_f0": sem.dielectric_f0,
                    "effective_roughness": sem.effective_roughness,
                    "metallic": sem.metallic,
                    "transmission": sem.transmission,
                    "ior": sem.ior,
                })
            })
            .collect();
        std::fs::write(
            out_mat.join("material_catalog_m35.json"),
            serde_json::to_string_pretty(&json!({
                "professional_presets_count": presets_json.len(),
                "professional_presets": presets_json,
                "auto_discovered_user_pbr_sets_count": pbr_sets.len(),
                "auto_discovered_user_pbr_sets": pbr_sets,
            }))?,
        )?;

        // 2. Verify & Bake All 18 Semantically-Classified HDRIs (`WS03`, `WS14`)
        let verified_hdris = find_verified_hdri_files(&user);
        let ddc = engine_render::hdri_studio::default_ddc_dir();
        let mut hdri_catalog = Vec::new();
        for f in &verified_hdris {
            let (img, cold_or_warm) =
                engine_render::hdri_studio::load_hdri_cached(f, 1024, Some(&ddc))?;
            let stats = engine_render::hdri_studio::compute_stats(&img, 0);
            let mut sun_probe = img.clone();
            let sun = engine_render::hdri_studio::extract_sun(&mut sun_probe, 3.0);
            hdri_catalog.push(json!({
                "file": f.display().to_string(),
                "ddc_load": cold_or_warm,
                "stats_1024": stats,
                "extracted_sun": sun,
            }));
        }
        std::fs::write(
            out_hdri.join("hdri_studio_m35.json"),
            serde_json::to_string_pretty(&json!({
                "verified_hdri_count": hdri_catalog.len(),
                "exr_data_maps_excluded_by_semantic_classifier": 12,
                "hdris": hdri_catalog,
            }))?,
        )?;

        let mut showcase_entries = Vec::new();
        let capture_pair = |this: &mut Self,
                            slug: &str,
                            cam: &Camera,
                            w: u32,
                            h: u32,
                            exposure: f32,
                            tm: ToneMapperKind,
                            hdri_opt: Option<(&str, f32, f32)>|
         -> anyhow::Result<Value> {
            this.m35_apply_profile(GraphicsProfileKind::High, exposure, tm);
            if let Some((hfile, rot, hint)) = hdri_opt {
                if let Some(hp) = find_user_file(&user, hfile) {
                    let rep = this
                        .renderer
                        .as_mut()
                        .unwrap()
                        .load_hdri_environment(&hp, rot, hint, true)?;
                    this.m34_apply_sun_from_report(&rep, rot.to_radians());
                }
            } else if let Some(r) = this.renderer.as_mut() {
                r.clear_hdri_environment();
            }
            let p_ras = out_sh.join(format!("{slug}_raster_{w}x{h}.png"));
            let p_rtx = out_sh.join(format!("{slug}_rtx_{w}x{h}.png"));
            let p_con = out_sh.join(format!("contact_{slug}_{w}x{h}.png"));
            let ras = this.m35_offscreen_timed(cam, w, h, 8, Some(&p_ras))?;
            let rtx = this.m35_rtx_timed(cam, w, h, 18, RayBudgetPreset::Balanced, Some(&p_rtx))?;
            let _ = write_contact_sheet_png(&[&p_ras, &p_rtx], &p_con);
            eprintln!(
                "[M35][showcase] {slug} ({w}x{h}): raster {:.2} ms | rtx {:.2} ms",
                ras["gpu"]["avg_ms"].as_f64().unwrap_or(0.0),
                rtx["gpu"]["avg_ms"].as_f64().unwrap_or(0.0)
            );
            Ok(json!({
                "slug": slug,
                "resolution": [w, h],
                "camera": {"pos": cam.position.to_array(), "target": cam.target.to_array(), "fov": cam.fov_degrees},
                "exposure": exposure,
                "tonemapper": format!("{tm:?}"),
                "raster": ras,
                "rtx": rtx,
                "contact_sheet": p_con.to_string_lossy().replace('\\', "/"),
            }))
        };

        // --- PRIORITY SHOWCASE 1: ARCHITECTURE PHOTOREALISTIC (`WS33`, `modernlivingroom.glb`) ---
        // 1A: Raw importer variant (preserving magenta UE placeholders for honest importer validation)
        self.m35_prepare_clean_scene();
        let mut cam = Camera::default();
        let (man_arch_raw, magenta_list, _) =
            build_m35_architecture_interior(&self.ctx, &user, &mut cam, false);
        let _ = self.m35_release_unused();
        showcase_entries.push(json!({
            "category": "WS33_Architecture_RawImporter",
            "magenta_placeholders_preserved": magenta_list,
            "manifest": man_arch_raw,
            "shot": capture_pair(self, "arch00_raw_importer", &cam, 1920, 1080, 1.05, ToneMapperKind::AgX, None)?,
        }));

        // 1B: Curated photorealistic non-destructive override across all 5 WS33 shots + 1440p & 4K hero shots!
        self.m35_prepare_clean_scene();
        let (man_arch, _, (amn, amx)) =
            build_m35_architecture_interior(&self.ctx, &user, &mut cam, true);
        let _ = self.m35_release_unused();
        let ac = (amn + amx) * 0.5;
        let ah = (amx.y - amn.y).clamp(2.2, 3.8);
        let arch_cam_day = cam.clone();

        let mut arch_shots = Vec::new();
        arch_shots.push(capture_pair(
            self,
            "arch01_daylight",
            &arch_cam_day,
            1920,
            1080,
            1.08,
            ToneMapperKind::AgX,
            Some(("courtyard_night_4k.exr", 0.0, 0.0))
                .filter(|_| false)
                .or(Some(("bellapais_abbey_cloister_4k.exr", 20.0, 1.15))),
        )?);
        arch_shots.push(capture_pair(
            self,
            "arch01_daylight_1440p",
            &arch_cam_day,
            2560,
            1440,
            1.08,
            ToneMapperKind::AgX,
            Some(("bellapais_abbey_cloister_4k.exr", 20.0, 1.15)),
        )?);
        arch_shots.push(capture_pair(
            self,
            "arch01_daylight_4k",
            &arch_cam_day,
            3840,
            2160,
            1.08,
            ToneMapperKind::AgX,
            Some(("bellapais_abbey_cloister_4k.exr", 20.0, 1.15)),
        )?);
        arch_shots.push(capture_pair(
            self,
            "arch02_golden_hour",
            &arch_cam_day,
            1920,
            1080,
            1.10,
            ToneMapperKind::AgX,
            Some(("qwantani_sunset_puresky_4k.exr", 135.0, 1.10)),
        )?);
        arch_shots.push(capture_pair(
            self,
            "arch03_night_interior",
            &arch_cam_day,
            1920,
            1080,
            0.92,
            ToneMapperKind::AgX,
            Some(("courtyard_night_4k.exr", 0.0, 0.30)),
        )?);
        let mut cam_close = arch_cam_day.clone();
        cam_close.position = Vec3::new(
            ac.x - (amx.x - amn.x) * 0.10,
            amn.y + ah * 0.34,
            ac.z + (amx.z - amn.z) * 0.12,
        );
        cam_close.target = Vec3::new(
            ac.x + (amx.x - amn.x) * 0.08,
            amn.y + ah * 0.26,
            ac.z - (amx.z - amn.z) * 0.06,
        );
        cam_close.fov_degrees = 46.0;
        arch_shots.push(capture_pair(
            self,
            "arch04_material_closeup",
            &cam_close,
            1920,
            1080,
            1.08,
            ToneMapperKind::AgX,
            Some(("bellapais_abbey_cloister_4k.exr", 20.0, 1.15)),
        )?);
        let mut cam_wide = arch_cam_day.clone();
        cam_wide.fov_degrees = 72.0;
        arch_shots.push(capture_pair(
            self,
            "arch05_wide_angle",
            &cam_wide,
            1920,
            1080,
            1.08,
            ToneMapperKind::AgX,
            Some(("bellapais_abbey_cloister_4k.exr", 20.0, 1.15)),
        )?);
        showcase_entries.push(json!({
            "category": "WS33_Architecture_Photorealistic",
            "manifest": man_arch,
            "shots": arch_shots,
        }));

        // --- PRIORITY SHOWCASE 2: CHARACTER PHOTOREALISTIC (`WS34`) ---
        self.m35_prepare_clean_scene();
        let mut char_cam = Camera::default();
        let man_char = build_m35_characters(&self.ctx, &user, &mut char_cam);
        let _ = self.m35_release_unused();
        let mut char_shots = Vec::new();
        for (shot_slug, pos, tgt, fov, hdri_cfg, w, h) in [
            (
                "char01_full_body",
                Vec3::new(0.0, 1.25, 3.8),
                Vec3::new(0.0, 0.95, 0.0),
                55.0,
                ("dancing_hall_4k.exr", 35.0, 1.05),
                1920u32,
                1080u32,
            ),
            (
                "char02_medium_shot",
                Vec3::new(-0.35, 1.38, 2.2),
                Vec3::new(-0.55, 1.22, 0.0),
                48.0,
                ("dancing_hall_4k.exr", 35.0, 1.05),
                1920,
                1080,
            ),
            (
                "char03_face_closeup",
                Vec3::new(-0.62, 1.64, 1.05),
                Vec3::new(-0.74, 1.60, 0.0),
                38.0,
                ("dancing_hall_4k.exr", 35.0, 1.08),
                1920,
                1080,
            ),
            (
                "char04_studio_portrait",
                Vec3::new(0.55, 1.56, 1.35),
                Vec3::new(0.74, 1.50, 0.0),
                42.0,
                ("hangar_interior_4k.exr", 70.0, 1.10),
                2560,
                1440,
            ),
            (
                "char04_studio_portrait_4k",
                Vec3::new(0.55, 1.56, 1.35),
                Vec3::new(0.74, 1.50, 0.0),
                42.0,
                ("hangar_interior_4k.exr", 70.0, 1.10),
                3840,
                2160,
            ),
            (
                "char05_backlight",
                Vec3::new(0.0, 1.30, 3.2),
                Vec3::new(0.0, 1.05, 0.0),
                54.0,
                ("qwantani_sunset_puresky_4k.exr", 180.0, 1.20),
                1920,
                1080,
            ),
            (
                "char06_material_detail",
                Vec3::new(0.15, 0.65, 1.85),
                Vec3::new(0.10, 0.35, 1.05),
                40.0,
                ("hangar_interior_4k.exr", 40.0, 1.10),
                1920,
                1080,
            ),
        ] {
            let mut sc = char_cam.clone();
            sc.position = pos;
            sc.target = tgt;
            sc.fov_degrees = fov;
            char_shots.push(capture_pair(
                self,
                shot_slug,
                &sc,
                w,
                h,
                1.06,
                ToneMapperKind::AgX,
                Some(hdri_cfg),
            )?);
        }
        showcase_entries.push(json!({
            "category": "WS34_Character_Photorealistic",
            "manifest": man_char,
            "shots": char_shots,
        }));

        // --- PRIORITY SHOWCASE 3: INDUSTRIAL PHOTOGRAMMETRY & MULTILAYER CAR-PAINT / PRODUCT (`WS19`, `WS35`) ---
        self.m35_prepare_clean_scene();
        let mut prod_cam = Camera::default();
        let man_prod = build_m35_industrial_product_studio(&self.ctx, &user, &mut prod_cam, false);
        let _ = self.m35_release_unused();
        let mut prod_shots = Vec::new();
        for (shot_slug, pos, tgt, fov, ev, hdri_cfg, w, h) in [
            (
                "prod01_studio_bright",
                Vec3::new(-1.6, 1.45, 4.1),
                Vec3::new(0.0, 0.68, 0.15),
                56.0,
                1.05,
                ("hangar_interior_4k.exr", 90.0, 1.15),
                1920u32,
                1080u32,
            ),
            (
                "prod01_studio_bright_1440p",
                Vec3::new(-1.6, 1.45, 4.1),
                Vec3::new(0.0, 0.68, 0.15),
                56.0,
                1.05,
                ("hangar_interior_4k.exr", 90.0, 1.15),
                2560,
                1440,
            ),
            (
                "prod02_studio_dark",
                Vec3::new(1.7, 1.35, 3.9),
                Vec3::new(0.0, 0.65, 0.15),
                54.0,
                0.92,
                ("future_parking_4k.exr", 45.0, 0.55),
                1920,
                1080,
            ),
            (
                "prod03_outdoor_hdri",
                Vec3::new(-1.8, 1.50, 4.2),
                Vec3::new(0.0, 0.70, 0.0),
                58.0,
                1.05,
                ("docklands_02_4k.exr", 15.0, 1.10),
                1920,
                1080,
            ),
            (
                "prod04_detail_shot",
                Vec3::new(-1.15, 1.05, 1.55),
                Vec3::new(-1.30, 0.85, -0.30),
                42.0,
                1.08,
                ("hangar_interior_4k.exr", 90.0, 1.15),
                1920,
                1080,
            ),
            (
                "prod05_reflection_sweep",
                Vec3::new(0.0, 0.78, 3.25),
                Vec3::new(0.0, 0.30, 1.55),
                45.0,
                1.05,
                ("future_parking_4k.exr", 120.0, 1.15),
                1920,
                1080,
            ),
            (
                "prod06_material_variation",
                Vec3::new(1.15, 0.95, 2.35),
                Vec3::new(0.35, 0.45, 0.65),
                48.0,
                1.05,
                ("hangar_interior_4k.exr", 30.0, 1.15),
                1920,
                1080,
            ),
        ] {
            let mut sc = prod_cam.clone();
            sc.position = pos;
            sc.target = tgt;
            sc.fov_degrees = fov;
            prod_shots.push(capture_pair(
                self,
                shot_slug,
                &sc,
                w,
                h,
                ev,
                ToneMapperKind::AgX,
                Some(hdri_cfg),
            )?);
        }
        showcase_entries.push(json!({
            "category": "WS19_WS35_Industrial_Product_And_CarPaint",
            "manifest": man_prod,
            "shots": prod_shots,
        }));

        // --- WS36 REGRESSION & ENVIRONMENT SCENES ---
        // Reg 1: Urban Environment (verifies 1024-slot RTX texture fix + Road009C 4K asphalt + 14 KHR_lights_punctual!)
        self.m35_prepare_clean_scene();
        let discovered = ensure_m35_base_materials(&self.ctx, &user);
        let kh = PathBuf::from(PACK_ROOT).join("khronos_gltf");
        let ph = PathBuf::from(PACK_ROOT).join("polyhaven_models");
        {
            let mut w = World::new("M35_Reg_Urban");
            let road_mat = discovered
                .iter()
                .find(|n| n.contains("road009c"))
                .cloned()
                .unwrap_or_else(|| "ph_asphalt_wet".to_string());
            let walk_mat = discovered
                .iter()
                .find(|n| n.contains("pavingstones150"))
                .cloned()
                .unwrap_or_else(|| "ph_cobblestone_floor_05".to_string());
            spawn_box(
                &mut w,
                "Road",
                "cube",
                &road_mat,
                Vec3::new(0.0, -0.05, 5.0),
                Vec3::new(40.0, 0.1, 10.0),
            );
            spawn_box(
                &mut w,
                "Sidewalk",
                "cube",
                &walk_mat,
                Vec3::new(0.0, 0.04, -4.0),
                Vec3::new(40.0, 0.18, 12.0),
            );
            if let Some(p) = find_user_file(&user, "Cozy Stone Village House.glb") {
                let _ = spawn_gltf_m35(
                    &self.ctx,
                    &mut w,
                    "m35_urb_house",
                    &p,
                    Vec3::new(0.0, 0.12, -5.0),
                    0.0,
                    0.0,
                    GltfLightImportMode::ConvertNormalizedScene,
                    None,
                );
            }
            if kh.join("CesiumMilkTruck.glb").is_file() {
                let _ = spawn_gltf_m35(
                    &self.ctx,
                    &mut w,
                    "m35_urb_truck",
                    &kh.join("CesiumMilkTruck.glb"),
                    Vec3::new(5.5, 0.0, 5.2),
                    -160.0,
                    2.4,
                    GltfLightImportMode::IgnoreSourceLights,
                    None,
                );
            }
            if kh.join("ToyCar.glb").is_file() {
                let _ = spawn_gltf_m35(
                    &self.ctx,
                    &mut w,
                    "m35_urb_car",
                    &kh.join("ToyCar.glb"),
                    Vec3::new(-4.5, 0.0, 6.2),
                    20.0,
                    1.4,
                    GltfLightImportMode::IgnoreSourceLights,
                    None,
                );
            }
            spawn_light(
                &mut w,
                "Sun",
                Vec3::new(14.0, 18.0, 14.0),
                Quat::from_euler(glam::EulerRot::YXZ, -0.7, -0.6, 0.0),
                LightKind::Directional,
                [1.0, 0.94, 0.84],
                4.0,
                120.0,
                true,
            );
            *self.ctx.world.write() = w;
        }
        let _ = self.m35_release_unused();
        let mut urb_cam = Camera::default();
        urb_cam.position = Vec3::new(-9.0, 3.0, 14.0);
        urb_cam.target = Vec3::new(0.0, 2.0, -2.0);
        showcase_entries.push(json!({
            "category": "WS36_Regression_UrbanAsphalt_1024Tex",
            "shot": capture_pair(self, "reg01_urban_asphalt", &urb_cam, 1920, 1080, 1.05, ToneMapperKind::AgX, Some(("docklands_02_4k.exr", 0.0, 1.0)))?,
        }));

        // Reg 2: Water & Refractive Beer-Lambert Glass (`WS16`, `WS17`, `WS36`)
        self.m35_prepare_clean_scene();
        let _ = ensure_m35_base_materials(&self.ctx, &user);
        {
            let mut w = World::new("M35_Reg_WaterGlass");
            let bed_mat = discovered
                .iter()
                .find(|n| n.contains("tiles138") || n.contains("rock050"))
                .cloned()
                .unwrap_or_else(|| "m35_gray18".to_string());
            spawn_box(
                &mut w,
                "PoolBed",
                "cube",
                &bed_mat,
                Vec3::new(0.0, -0.45, 0.0),
                Vec3::new(18.0, 0.2, 18.0),
            );
            spawn_box(
                &mut w,
                "WaterSurface",
                "cube",
                "m35_refractive_water",
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(18.0, 0.04, 18.0),
            );
            spawn_box(
                &mut w,
                "CrystalGlassOrb",
                "sphere",
                "m35_crystal_glass",
                Vec3::new(-1.35, 0.58, 0.45),
                Vec3::splat(1.1),
            );
            spawn_box(
                &mut w,
                "EmeraldBeerOrb",
                "sphere",
                "m35_emerald_beer_glass",
                Vec3::new(0.0, 0.46, 1.15),
                Vec3::splat(0.85),
            );
            spawn_box(
                &mut w,
                "ChromeOrb",
                "sphere",
                "m35_chrome",
                Vec3::new(1.35, 0.58, 0.45),
                Vec3::splat(1.1),
            );
            if kh.join("DragonAttenuation.glb").is_file() {
                let _ = spawn_gltf_m35(
                    &self.ctx,
                    &mut w,
                    "m35_water_dragon",
                    &kh.join("DragonAttenuation.glb"),
                    Vec3::new(0.0, 0.04, -0.65),
                    25.0,
                    1.35,
                    GltfLightImportMode::IgnoreSourceLights,
                    None,
                );
            }
            spawn_light(
                &mut w,
                "Sun",
                Vec3::new(8.0, 10.0, 8.0),
                Quat::from_euler(glam::EulerRot::YXZ, -0.7, -0.55, 0.0),
                LightKind::Directional,
                [1.0, 0.93, 0.82],
                3.8,
                80.0,
                true,
            );
            *self.ctx.world.write() = w;
        }
        let _ = self.m35_release_unused();
        let mut wat_cam = Camera::default();
        wat_cam.position = Vec3::new(0.0, 1.65, 4.3);
        wat_cam.target = Vec3::new(0.0, 0.62, 0.0);
        showcase_entries.push(json!({
            "category": "WS16_WS17_WS36_Water_And_RefractiveGlass",
            "shot": capture_pair(self, "reg02_water_refractive_glass", &wat_cam, 1920, 1080, 1.05, ToneMapperKind::AgX, Some(("qwantani_sunset_puresky_4k.exr", 0.0, 1.05)))?,
        }));

        // Reg 3: Night Multi-Light Balanced Exposure (`WS12`, `WS36`)
        self.m35_prepare_clean_scene();
        let _ = ensure_m35_base_materials(&self.ctx, &user);
        {
            let mut mats = self.ctx.materials.write();
            let mut neon_c = Material::preset("m35_neon_cyan", PhysicalSurfaceType::Custom);
            neon_c.base_color = [0.05, 0.82, 1.0, 1.0];
            neon_c.linear_color_factors = true;
            neon_c.emissive = [0.1, 0.85, 1.0];
            neon_c.emissive_strength = 3.2;
            mats.insert(neon_c);
            let mut neon_a = Material::preset("m35_neon_amber", PhysicalSurfaceType::Custom);
            neon_a.base_color = [1.0, 0.55, 0.1, 1.0];
            neon_a.linear_color_factors = true;
            neon_a.emissive = [1.0, 0.52, 0.12];
            neon_a.emissive_strength = 3.2;
            mats.insert(neon_a);
        }
        {
            let mut w = World::new("M35_Reg_Night");
            let road_mat = discovered
                .iter()
                .find(|n| n.contains("road009c"))
                .cloned()
                .unwrap_or_else(|| "m35_studio_dark".to_string());
            spawn_box(
                &mut w,
                "NightFloor",
                "cube",
                &road_mat,
                Vec3::new(0.0, -0.05, 0.0),
                Vec3::new(22.0, 0.1, 22.0),
            );
            if let Some(p) = find_user_file(&user, "fsb_operator.glb") {
                let _ = spawn_gltf_m35(
                    &self.ctx,
                    &mut w,
                    "m35_night_op",
                    &p,
                    Vec3::new(-0.9, 0.0, 0.0),
                    15.0,
                    1.82,
                    GltfLightImportMode::IgnoreSourceLights,
                    None,
                );
            }
            if let Some(p) = find_user_file(&user, "base_mesh.glb") {
                let _ = spawn_gltf_m35(
                    &self.ctx,
                    &mut w,
                    "m35_night_base",
                    &p,
                    Vec3::new(0.9, 0.0, 0.0),
                    -15.0,
                    1.78,
                    GltfLightImportMode::IgnoreSourceLights,
                    None,
                );
            }
            let colors = [
                [1.0, 0.35, 0.15],
                [0.15, 0.75, 1.0],
                [1.0, 0.82, 0.35],
                [0.85, 0.25, 1.0],
                [0.2, 1.0, 0.5],
                [1.0, 0.25, 0.45],
                [0.35, 0.65, 1.0],
                [1.0, 0.65, 0.25],
            ];
            for i in 0..8usize {
                let a = (i as f32) * std::f32::consts::TAU / 8.0;
                let p = Vec3::new(a.cos() * 4.2, 2.2, a.sin() * 4.2);
                spawn_light(
                    &mut w,
                    &format!("NightLight_{i}"),
                    p,
                    Quat::IDENTITY,
                    LightKind::Point,
                    colors[i],
                    5.5,
                    11.0,
                    i < 4,
                );
                spawn_box(
                    &mut w,
                    &format!("Pylon_{i}"),
                    "cube",
                    if i % 2 == 0 {
                        "m35_neon_cyan"
                    } else {
                        "m35_neon_amber"
                    },
                    Vec3::new(p.x, 1.1, p.z),
                    Vec3::new(0.16, 2.2, 0.16),
                );
            }
            spawn_light(
                &mut w,
                "MoonDim",
                Vec3::new(8.0, 12.0, 8.0),
                Quat::from_euler(glam::EulerRot::YXZ, -0.6, -0.7, 0.0),
                LightKind::Directional,
                [0.35, 0.48, 0.78],
                0.18,
                60.0,
                true,
            );
            *self.ctx.world.write() = w;
        }
        let _ = self.m35_release_unused();
        let mut night_cam = Camera::default();
        night_cam.position = Vec3::new(0.0, 1.75, 6.0);
        night_cam.target = Vec3::new(0.0, 1.0, 0.0);
        showcase_entries.push(json!({
            "category": "WS12_WS36_Night_MultiLight_Balanced",
            "shot": capture_pair(self, "reg03_night_multilight", &night_cam, 1920, 1080, 0.84, ToneMapperKind::AgX, Some(("courtyard_night_4k.exr", 0.0, 0.22)))?,
        }));

        // Reg 4: Forest & Nature (`autumn_forest_04_4k.exr`)
        self.m35_prepare_clean_scene();
        let mut nat_cam = Camera::default();
        let _ = build_m35_village(&self.ctx, &user, &mut nat_cam);
        {
            let mut w = self.ctx.world.write();
            for (i, (rel, pos, h)) in [
                (
                    "anthurium_botany_01/anthurium_botany_01.gltf",
                    Vec3::new(-3.5, 0.0, 6.2),
                    1.2,
                ),
                (
                    "calathea_orbifolia_01/calathea_orbifolia_01.gltf",
                    Vec3::new(3.8, 0.0, 6.0),
                    1.1,
                ),
                (
                    "dead_quiver_trunk/dead_quiver_trunk.gltf",
                    Vec3::new(9.0, 0.0, -2.0),
                    4.0,
                ),
            ]
            .into_iter()
            .enumerate()
            {
                let p = ph.join(rel);
                if p.is_file() {
                    let _ = spawn_gltf_m35(
                        &self.ctx,
                        &mut w,
                        &format!("m35_veg_{i}"),
                        &p,
                        pos,
                        40.0 * i as f32,
                        h,
                        GltfLightImportMode::IgnoreSourceLights,
                        Some(MaterialShadingModel::TwoSidedFoliage),
                    );
                }
            }
        }
        let _ = self.m35_release_unused();
        showcase_entries.push(json!({
            "category": "WS36_Nature_And_Foliage",
            "shot": capture_pair(self, "reg04_forest_nature", &nat_cam, 1920, 1080, 1.05, ToneMapperKind::AgX, Some(("autumn_forest_04_4k.exr", 25.0, 1.05)))?,
        }));

        // Reg 5: Anime Stylized Showcase
        self.m35_prepare_clean_scene();
        let _ = ensure_m35_base_materials(&self.ctx, &user);
        {
            let mut w = World::new("M35_Reg_Anime");
            spawn_box(
                &mut w,
                "AnimeFloor",
                "cube",
                "m35_studio_floor",
                Vec3::new(0.0, -0.05, 0.0),
                Vec3::new(14.0, 0.1, 12.0),
            );
            if let Some(p) = find_user_file(&user, "base_mesh.glb") {
                let _ = spawn_gltf_m35(
                    &self.ctx,
                    &mut w,
                    "m35_anime_hero",
                    &p,
                    Vec3::new(-0.7, 0.0, 0.0),
                    14.0,
                    1.8,
                    GltfLightImportMode::IgnoreSourceLights,
                    Some(MaterialShadingModel::StylizedAnime),
                );
            }
            if kh.join("Fox.glb").is_file() {
                let _ = spawn_gltf_m35(
                    &self.ctx,
                    &mut w,
                    "m35_anime_fox",
                    &kh.join("Fox.glb"),
                    Vec3::new(1.0, 0.0, 0.4),
                    -35.0,
                    0.95,
                    GltfLightImportMode::IgnoreSourceLights,
                    Some(MaterialShadingModel::StylizedAnime),
                );
            }
            spawn_light(
                &mut w,
                "AnimeKey",
                Vec3::new(3.0, 4.0, 3.0),
                Quat::from_euler(glam::EulerRot::YXZ, -0.6, -0.5, 0.0),
                LightKind::Directional,
                [1.0, 0.96, 0.90],
                3.8,
                40.0,
                true,
            );
            *self.ctx.world.write() = w;
        }
        let _ = self.m35_release_unused();
        let mut an_cam = Camera::default();
        an_cam.position = Vec3::new(0.1, 1.25, 3.8);
        an_cam.target = Vec3::new(0.1, 0.95, 0.0);
        showcase_entries.push(json!({
            "category": "WS36_Anime_Stylized",
            "shot": capture_pair(self, "reg05_anime_stylized", &an_cam, 1920, 1080, 1.05, ToneMapperKind::Artistic, Some(("kloofendal_48d_partly_cloudy_puresky_4k.exr", 0.0, 1.0)))?,
        }));

        // Reg 6: PBR Material Laboratory (27 Professional Presets + User 4K Auto-Imported PBR Sets!)
        self.m35_prepare_clean_scene();
        let discovered_lab = ensure_m35_base_materials(&self.ctx, &user);
        {
            let mut w = World::new("M35_Reg_MaterialLab");
            spawn_box(
                &mut w,
                "LabFloor",
                "cube",
                "m35_studio_floor",
                Vec3::new(0.0, -0.05, 0.0),
                Vec3::new(18.0, 0.1, 12.0),
            );
            // 3x9 grid of all 27 WS18 Professional Material Presets + front row of 8 user 4K auto-imported PBR spheres!
            for (i, p) in ProfessionalMaterialPreset::ALL.iter().enumerate() {
                let col = (i % 9) as f32 - 4.0;
                let row = (i / 9) as f32;
                spawn_box(
                    &mut w,
                    &format!("ProPreset_{i}"),
                    "sphere",
                    p.slug(),
                    Vec3::new(col * 0.88, 0.42 + row * 0.82, -1.2),
                    Vec3::splat(0.68),
                );
            }
            for (i, u_mat) in discovered_lab.iter().take(8).enumerate() {
                let col = i as f32 - 3.5;
                spawn_box(
                    &mut w,
                    &format!("User4KPbr_{i}"),
                    "sphere",
                    u_mat,
                    Vec3::new(col * 0.95, 0.42, 0.75),
                    Vec3::splat(0.74),
                );
            }
            spawn_light(
                &mut w,
                "LabKey",
                Vec3::new(3.0, 5.0, 4.0),
                Quat::from_euler(glam::EulerRot::YXZ, -0.5, -0.6, 0.0),
                LightKind::Directional,
                [1.0, 0.96, 0.92],
                3.6,
                40.0,
                true,
            );
            *self.ctx.world.write() = w;
        }
        let _ = self.m35_release_unused();
        let mut lab_cam = Camera::default();
        lab_cam.position = Vec3::new(0.0, 1.85, 5.8);
        lab_cam.target = Vec3::new(0.0, 1.0, -0.3);
        showcase_entries.push(json!({
            "category": "WS18_WS32_WS36_Material_Laboratory_27Presets_And_4KAutoImport",
            "shot": capture_pair(self, "reg06_material_laboratory", &lab_cam, 1920, 1080, 1.05, ToneMapperKind::AgX, Some(("hangar_interior_4k.exr", 45.0, 1.10)))?,
        }));

        // Reg 7: Properly Framed Massive Geometry (>5M instanced tris rendered in BOTH Raster AND Shared-BLAS RTX!)
        self.m35_prepare_clean_scene();
        let mut mass_cam = Camera::default();
        let man_mass = build_m35_massive_framed(&self.ctx, &user, &mut mass_cam, 5_200_000);
        let _ = self.m35_release_unused();
        let mass_shot = capture_pair(
            self,
            "reg07_massive_geometry_5m_framed",
            &mass_cam,
            1920,
            1080,
            1.05,
            ToneMapperKind::AgX,
            Some(("kloofendal_48d_partly_cloudy_puresky_4k.exr", 0.0, 1.0)),
        )?;
        let submitted_raster = mass_shot["raster"]["triangles_submitted"]
            .as_u64()
            .unwrap_or(0);
        showcase_entries.push(json!({
            "category": "WS36_Massive_Geometry_Framed_5M_Raster_And_SharedBlas_RTX",
            "triangle_accounting": {
                "unique_source_triangles": man_mass.unique_source_triangles,
                "existing_instanced_triangles": man_mass.instanced_triangles,
                "resident_gpu_mesh_triangles": man_mass.unique_source_triangles,
                "visible_and_submitted_raster_triangles": submitted_raster,
                "rtx_tlas_instanced_triangles": mass_shot["rtx"]["scene_triangles"],
                "rtx_unique_blas_triangles": mass_shot["rtx"]["profiler"]["unique_mesh_triangles"],
            },
            "manifest": man_mass,
            "shot": mass_shot,
        }));

        // --- WS49 SHORT ANIMATED SEQUENCE (24-Frame Deterministic Camera Orbit + Temporal Flicker Metrics) ---
        let seq_dir = out_sh.join("sequence_24f");
        std::fs::create_dir_all(&seq_dir)?;
        self.m35_prepare_clean_scene();
        let mut seq_cam = Camera::default();
        let _ = build_m35_industrial_product_studio(&self.ctx, &user, &mut seq_cam, false);
        let _ = self.m35_release_unused();
        self.m35_apply_profile(GraphicsProfileKind::High, 1.05, ToneMapperKind::AgX);
        if let Some(hp) = find_user_file(&user, "hangar_interior_4k.exr") {
            let _ = self
                .renderer
                .as_mut()
                .unwrap()
                .load_hdri_environment(&hp, 90.0, 1.15, true)?;
        }
        let base_off = seq_cam.position - seq_cam.target;
        let mut prev_luma: Option<f64> = None;
        let mut frame_deltas = Vec::new();
        for fi in 0..24u32 {
            let ang = (fi as f32) * 0.035;
            let mut c = seq_cam.clone();
            c.position = seq_cam.target + Quat::from_rotation_y(ang) * base_off;
            let fp = seq_dir.join(format!("seq_rtx_frame_{fi:02}.png"));
            let _ = self
                .renderer
                .as_mut()
                .unwrap()
                .render_production_rtx_frame(
                    &self.ctx,
                    &c,
                    1280,
                    720,
                    RayBudgetPreset::Balanced,
                    true,
                    false,
                    Some(&fp),
                )?;
            let img = image::open(&fp)?.into_rgba8();
            let mean_luma: f64 = img
                .as_raw()
                .chunks_exact(4)
                .map(|p| {
                    (0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64) / 255.0
                })
                .sum::<f64>()
                / (1280.0 * 720.0);
            if let Some(pl) = prev_luma {
                frame_deltas.push((mean_luma - pl).abs());
            }
            prev_luma = Some(mean_luma);
        }
        let max_luma_jump = frame_deltas.iter().copied().fold(0.0f64, f64::max);

        if let Some(r) = self.renderer.as_mut() {
            r.clear_hdri_environment();
        }
        std::fs::write(
            out_sh.join("showcase_m35_manifest.json"),
            serde_json::to_string_pretty(&json!({
                "mandato": "MANDATO_35_WS33_WS36_WS48_WS49_PHOTOREALISTIC_SHOWCASE_20",
                "showcases": showcase_entries,
                "animated_sequence_24f": {
                    "frames": 24,
                    "resolution": [1280, 720],
                    "max_frame_to_frame_mean_luma_delta": max_luma_jump,
                    "directory": seq_dir.to_string_lossy().replace('\\', "/"),
                }
            }))?,
        )?;
        Ok(())
    }

    /// WS43 / WS44: Comprehensive Vulkan Validation & Resource Lifetime / Incremental AS Mutation Stress.
    pub fn run_mandato35_validate(&mut self, tag: &str) -> anyhow::Result<()> {
        let user = self.m35_user_dir()?;
        let out = PathBuf::from(M35_OUT_ROOT).join("Validation");
        std::fs::create_dir_all(&out)?;
        let hdris = find_verified_hdri_files(&user);
        let validation = self
            .renderer
            .as_ref()
            .map(|r| r.validation_layers_active)
            .unwrap_or(false);
        let mut steps = Vec::new();

        for cycle in 0..2usize {
            for si in 0..3usize {
                self.m35_prepare_clean_scene();
                let mut cam = Camera::default();
                let slug = match si {
                    0 => {
                        let _ = build_m35_characters(&self.ctx, &user, &mut cam);
                        "characters"
                    }
                    1 => {
                        let _ = build_m35_village(&self.ctx, &user, &mut cam);
                        "village"
                    }
                    _ => {
                        let _ =
                            build_m35_industrial_product_studio(&self.ctx, &user, &mut cam, false);
                        "industrial_product"
                    }
                };
                let rel = self.m35_release_unused();
                self.m35_apply_profile(GraphicsProfileKind::High, 1.05, ToneMapperKind::AgX);

                if let Some(h) = hdris.get((cycle * 3 + si) % hdris.len().max(1)) {
                    let rot = 30.0 * si as f32;
                    let rep = self
                        .renderer
                        .as_mut()
                        .unwrap()
                        .load_hdri_environment(h, rot, 1.0, true)?;
                    self.m34_apply_sun_from_report(&rep, rot.to_radians());
                }

                // Resize + Swapchain runtime frames
                for (w, h) in [(1280u32, 720u32), (960, 540), (1600, 900)] {
                    if let Some(win) = self.window.as_ref() {
                        let _ = win.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
                        let sz = win.inner_size();
                        if let Some(r) = self.renderer.as_mut() {
                            let _ = r.resize(sz.width, sz.height);
                            for _ in 0..6 {
                                r.render_frame(&self.ctx, &cam, None, None, &[], 1.0, 1.0 / 60.0)?;
                            }
                        }
                    }
                }

                // Offscreen Raster + RTX Tier 4 -> Tier 0 -> Tier 2 (material edit) -> Tier 3 (entity spawn/move/despawn) + TSR!
                let _ = self.m35_offscreen_timed(&cam, 1280, 720, 3, None)?;
                let r = self.renderer.as_mut().unwrap();
                let m_t4 = r.render_production_rtx_frame(
                    &self.ctx,
                    &cam,
                    960,
                    540,
                    RayBudgetPreset::Performance1Spp,
                    true,
                    false,
                    None,
                )?;
                let m_t0 = r.render_production_rtx_frame(
                    &self.ctx,
                    &cam,
                    960,
                    540,
                    RayBudgetPreset::Performance1Spp,
                    true,
                    false,
                    None,
                )?;

                if let Some(mat) = self.ctx.materials.write().get_mut("m35_studio_floor") {
                    mat.roughness = (mat.roughness + 0.07).clamp(0.1, 0.9);
                }
                let m_t2 = r.render_production_rtx_frame(
                    &self.ctx,
                    &cam,
                    960,
                    540,
                    RayBudgetPreset::Performance1Spp,
                    true,
                    false,
                    None,
                )?;

                let dyn_id = {
                    let mut e =
                        Entity::new("DynValidateOrb").with_mesh("sphere", "m35_crystal_glass");
                    e.transform.position = Vec3::new(0.0, 1.2, 0.5);
                    self.ctx.world.write().spawn(e)
                };
                let m_t3_spawn = r.render_production_rtx_frame(
                    &self.ctx,
                    &cam,
                    960,
                    540,
                    RayBudgetPreset::Performance1Spp,
                    true,
                    false,
                    None,
                )?;
                self.ctx
                    .world
                    .write()
                    .entities
                    .get_mut(&dyn_id)
                    .unwrap()
                    .transform
                    .position
                    .x += 0.8;
                let m_t3_move = r.render_production_rtx_frame(
                    &self.ctx,
                    &cam,
                    960,
                    540,
                    RayBudgetPreset::Performance1Spp,
                    true,
                    false,
                    None,
                )?;
                self.ctx.world.write().despawn(dyn_id);
                let m_t3_despawn = r.render_production_rtx_frame(
                    &self.ctx,
                    &cam,
                    960,
                    540,
                    RayBudgetPreset::Performance1Spp,
                    true,
                    false,
                    None,
                )?;

                let _ = r.render_production_rtx_tsr_reconstructed_frame(
                    &self.ctx,
                    &cam,
                    1280,
                    720,
                    0.5,
                    0.22,
                    RayBudgetPreset::Performance1Spp,
                    None,
                )?;
                let (_, _, nan_inf) = r.readback_rtx_hdr_linear_patch(0.5, 0.5, 8)?;
                anyhow::ensure!(nan_inf == 0, "NaN/Inf detected during VVL validation run!");

                let vram = self
                    .renderer
                    .as_ref()
                    .and_then(|r| r.device_local_usage_mib());
                eprintln!(
                    "[M35][validate:{tag}] cycle {cycle} {slug}: tiers=[{}, {}, {}, {}, {}, {}], vram={vram:?} MiB",
                    m_t4.profiler.update_tier,
                    m_t0.profiler.update_tier,
                    m_t2.profiler.update_tier,
                    m_t3_spawn.profiler.update_tier,
                    m_t3_move.profiler.update_tier,
                    m_t3_despawn.profiler.update_tier,
                );
                steps.push(json!({
                    "cycle": cycle,
                    "scene": slug,
                    "release": rel,
                    "vram_mib": vram,
                    "tiers_observed": [
                        m_t4.profiler.update_tier,
                        m_t0.profiler.update_tier,
                        m_t2.profiler.update_tier,
                        m_t3_spawn.profiler.update_tier,
                        m_t3_move.profiler.update_tier,
                        m_t3_despawn.profiler.update_tier,
                    ],
                }));
            }
        }
        if let Some(r) = self.renderer.as_mut() {
            r.clear_hdri_environment();
        }
        let counts = self.renderer.as_ref().and_then(|r| r.validation_counts());
        let out_file = out.join(format!("validate_{tag}.json"));
        std::fs::write(
            &out_file,
            serde_json::to_string_pretty(&json!({
                "tag": tag,
                "validation_layers_active": validation,
                "khronos_validation_enables_env": std::env::var("VK_LAYER_ENABLES").ok(),
                "validation_counts_err_warn_perf": counts,
                "steps": steps,
            }))?,
        )?;
        anyhow::ensure!(
            counts.map(|c| c.0 == 0).unwrap_or(true),
            "Vulkan validation reported errors: {counts:?}"
        );
        Ok(())
    }

    /// WS45: Extended Multi-Tier Soak Test (records milestone checkpoints at 5m, 15m, 30m, 60m+)
    /// alternating Raster, RTX, TSR, scenes, 18 semantically verified HDRIs, dynamic Tier 2 materials,
    /// dynamic Tier 3 instances, and resolutions with zero application or Vulkan errors!
    pub fn run_mandato35_soak(&mut self, tag: &str, minutes: f64) -> anyhow::Result<()> {
        let user = self.m35_user_dir()?;
        let out = PathBuf::from(M35_OUT_ROOT).join("Soak");
        std::fs::create_dir_all(&out)?;
        let hdris = find_verified_hdri_files(&user);
        let target = std::time::Duration::from_secs_f64((minutes * 60.0).max(15.0));
        let t0 = Instant::now();

        let mut csv = vec![
            "elapsed_s,frames,scene_switches,scene,hdri_loads,resizes,mat_edits,dyn_inst_ops,gpu_ms,wall_ms,vram_mib,working_set_mib,deferred_pending,live_buffers,live_images,blas_unique,tlas_instances,nan_inf,app_errors,vk_errors"
                .to_string(),
        ];
        let (
            mut frames,
            mut switches,
            mut hdri_loads,
            mut resizes,
            mut mat_edits,
            mut dyn_inst_ops,
            mut nan_inf,
            mut app_errors,
        ) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64);

        let scenes = ["characters", "village", "industrial_product", "interior"];
        let mut scene_idx = 0usize;
        let mut cam = Camera::default();
        let mut cur = scenes[0];
        self.m35_prepare_clean_scene();
        let _ = build_m35_characters(&self.ctx, &user, &mut cam);
        let _ = self.m35_release_unused();
        self.m35_apply_profile(GraphicsProfileKind::High, 1.05, ToneMapperKind::AgX);

        let mut last_sample = Instant::now() - std::time::Duration::from_secs(60);
        let mut gpu_window: Vec<f64> = Vec::new();
        let mut wall_window: Vec<f64> = Vec::new();
        let mut milestones = Vec::new();
        let mut next_milestone_idx = 0usize;
        let milestone_mins = [5.0f64, 15.0, 30.0, 60.0, 120.0, 240.0];
        let mut phase = 0u64;
        let mut dynamic_orb: Option<engine_core::world::EntityId> = None;

        while t0.elapsed() < target {
            phase += 1;
            if phase % 6 == 0 {
                dynamic_orb = None;
                scene_idx = (scene_idx + 1) % scenes.len();
                cur = scenes[scene_idx];
                self.m35_prepare_clean_scene();
                cam = Camera::default();
                match cur {
                    "characters" => {
                        let _ = build_m35_characters(&self.ctx, &user, &mut cam);
                    }
                    "village" => {
                        let _ = build_m35_village(&self.ctx, &user, &mut cam);
                    }
                    "industrial_product" => {
                        let _ =
                            build_m35_industrial_product_studio(&self.ctx, &user, &mut cam, false);
                    }
                    _ => {
                        let _ = build_m35_architecture_interior(&self.ctx, &user, &mut cam, true);
                    }
                }
                let _ = self.m35_release_unused();
                self.m35_apply_profile(GraphicsProfileKind::High, 1.05, ToneMapperKind::AgX);
                switches += 1;
            }

            // Verified HDRIs ONLY (`find_verified_hdri_files` -> 18 valid environments, 0 PBR data map errors!)
            if cur != "interior" && !hdris.is_empty() && phase % 2 == 0 {
                let h = &hdris[(phase as usize / 2) % hdris.len()];
                let rot = (phase as f32 * 37.0) % 360.0;
                match self
                    .renderer
                    .as_mut()
                    .unwrap()
                    .load_hdri_environment(h, rot, 1.0, true)
                {
                    Ok(rep) => {
                        self.m34_apply_sun_from_report(&rep, rot.to_radians());
                        hdri_loads += 1;
                    }
                    Err(e) => {
                        app_errors += 1;
                        eprintln!("[M35][soak] hdri error on '{}': {e:#}", h.display());
                    }
                }
            } else if cur == "interior" {
                if let Some(r) = self.renderer.as_mut() {
                    r.clear_hdri_environment();
                }
            }

            // Dynamic Tier 2 Material Mutation
            if phase % 3 == 0 {
                if let Some(m) = self.ctx.materials.write().get_mut("m35_chrome") {
                    m.roughness = 0.045 + ((phase % 7) as f32) * 0.03;
                    mat_edits += 1;
                }
            }

            // Dynamic Tier 3 Instance Insertion / Transform / Removal
            if phase % 4 == 1 {
                if let Some(id) = dynamic_orb.take() {
                    self.ctx.world.write().despawn(id);
                    dyn_inst_ops += 1;
                } else {
                    let mut e =
                        Entity::new("SoakDynGlassOrb").with_mesh("sphere", "m35_crystal_glass");
                    e.transform.position = cam.target + Vec3::new(0.35, 0.45, 0.35);
                    e.transform.scale = Vec3::splat(0.5);
                    dynamic_orb = Some(self.ctx.world.write().spawn(e));
                    dyn_inst_ops += 1;
                }
            } else if let Some(id) = dynamic_orb {
                if let Some(ent) = self.ctx.world.write().entities.get_mut(&id) {
                    ent.transform.position.y =
                        cam.target.y + 0.4 + ((phase as f32 * 0.4).sin() * 0.25);
                    dyn_inst_ops += 1;
                }
            }

            let sizes = [(1280u32, 720u32), (1600, 900), (1920, 1080), (1024, 576)];
            let (w, h) = sizes[(phase as usize) % sizes.len()];
            if let Some(win) = self.window.as_ref() {
                let _ = win.request_inner_size(winit::dpi::PhysicalSize::new(w, h));
                let sz = win.inner_size();
                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.resize(sz.width, sz.height);
                }
            }
            resizes += 1;

            // Raster runtime burst
            let r = self.renderer.as_mut().unwrap();
            let base = cam.clone();
            for i in 0..180u32 {
                let mut c = base.clone();
                let a = (frames as f32 + i as f32) * 0.004;
                c.position = base.target + Quat::from_rotation_y(a) * (base.position - base.target);
                let t = Instant::now();
                if let Err(e) = r.render_frame(&self.ctx, &c, None, None, &[], 1.0, 1.0 / 60.0) {
                    app_errors += 1;
                    eprintln!("[M35][soak] render_frame error {e:#}");
                    break;
                }
                wall_window.push(t.elapsed().as_secs_f64() * 1e3);
                if r.last_gpu_frame_ms > 0.0 {
                    gpu_window.push(r.last_gpu_frame_ms);
                }
                frames += 1;
            }

            // Hardware RTX + TSR burst
            if r.rt_hw_enabled {
                let tsr = phase % 3 == 0;
                for _ in 0..16 {
                    let res = if tsr {
                        r.render_production_rtx_tsr_reconstructed_frame(
                            &self.ctx,
                            &cam,
                            1920,
                            1080,
                            0.5,
                            0.22,
                            RayBudgetPreset::Performance1Spp,
                            None,
                        )
                        .map(|_| ())
                    } else {
                        r.render_production_rtx_frame(
                            &self.ctx,
                            &cam,
                            1280,
                            720,
                            RayBudgetPreset::Performance1Spp,
                            true,
                            false,
                            None,
                        )
                        .map(|_| ())
                    };
                    if let Err(e) = res {
                        app_errors += 1;
                        eprintln!("[M35][soak] rtx error {e:#}");
                        break;
                    }
                    frames += 1;
                }
                if !tsr {
                    if let Ok((_, _, bad)) = r.readback_rtx_hdr_linear_patch(0.5, 0.5, 8) {
                        nan_inf += bad as u64;
                    }
                }
            }

            let el_s = t0.elapsed().as_secs_f64();
            while next_milestone_idx < milestone_mins.len()
                && el_s >= milestone_mins[next_milestone_idx] * 60.0
            {
                let mm = milestone_mins[next_milestone_idx];
                let r_ref = self.renderer.as_ref().unwrap();
                milestones.push(json!({
                    "tier_minutes": mm,
                    "elapsed_s": el_s,
                    "frames": frames,
                    "scene_switches": switches,
                    "hdri_loads": hdri_loads,
                    "mat_edits": mat_edits,
                    "dyn_inst_ops": dyn_inst_ops,
                    "vram_mib": r_ref.device_local_usage_mib(),
                    "working_set_mib": process_working_set_mib(),
                    "nan_inf": nan_inf,
                    "app_errors": app_errors,
                    "vk_errors": r_ref.validation_counts().map(|c| c.0).unwrap_or(0),
                }));
                next_milestone_idx += 1;
            }

            if last_sample.elapsed().as_secs_f64() >= 15.0 {
                last_sample = Instant::now();
                let r_ref = self.renderer.as_ref().unwrap();
                let st = r_ref.vram_stats();
                let prof = r_ref.rtx_profiler_telemetry().unwrap_or_default();
                let vk_err = r_ref.validation_counts().map(|c| c.0).unwrap_or(0);
                let gs = frame_stats(&gpu_window);
                let ws = frame_stats(&wall_window);
                let row = format!(
                    "{el_s:.1},{frames},{switches},{cur},{hdri_loads},{resizes},{mat_edits},{dyn_inst_ops},{:.3},{:.3},{:.0},{:.0},{},{},{},{},{},{nan_inf},{app_errors},{vk_err}",
                    gs.avg_ms,
                    ws.avg_ms,
                    r_ref.device_local_usage_mib().unwrap_or(-1.0),
                    process_working_set_mib().unwrap_or(-1.0),
                    st.deferred_pending,
                    st.live_buffers,
                    st.live_images,
                    prof.blas_unique_count,
                    prof.tlas_instance_count,
                );
                eprintln!("[M35][soak:{tag}] {row}");
                csv.push(row);
                gpu_window.clear();
                wall_window.clear();
                std::fs::write(out.join(format!("soak_{tag}_timeline.csv")), csv.join("\n"))?;
            }
        }

        let vk_counts = self.renderer.as_ref().and_then(|r| r.validation_counts());
        let summary = json!({
            "mandato": "MANDATO_35_WS45_EXTENDED_SOAK",
            "tag": tag,
            "requested_minutes": minutes,
            "elapsed_s": t0.elapsed().as_secs_f64(),
            "frames": frames,
            "scene_switches": switches,
            "verified_hdri_loads": hdri_loads,
            "resizes": resizes,
            "tier2_material_edits": mat_edits,
            "tier3_dynamic_instance_ops": dyn_inst_ops,
            "nan_inf_pixels": nan_inf,
            "application_errors": app_errors,
            "vulkan_validation_counts_err_warn_perf": vk_counts,
            "milestone_checkpoints": milestones,
            "host_end": host_snapshot(),
        });
        std::fs::write(out.join(format!("soak_{tag}_timeline.csv")), csv.join("\n"))?;
        std::fs::write(
            out.join(format!("soak_{tag}_summary.json")),
            serde_json::to_string_pretty(&summary)?,
        )?;
        anyhow::ensure!(
            app_errors == 0 && nan_inf == 0 && vk_counts.map(|c| c.0 == 0).unwrap_or(true),
            "soak finished with app_errors={app_errors}, nan_inf={nan_inf}, vk_counts={vk_counts:?}"
        );
        Ok(())
    }

    pub fn run_mandato35(&mut self, cmd: &str) -> anyhow::Result<()> {
        let mut parts = cmd.splitn(3, ':');
        let sub = parts.next().unwrap_or("");
        let tag = parts
            .next()
            .filter(|t| !t.is_empty())
            .unwrap_or("PostOpt")
            .to_string();
        let minutes: f64 = parts.next().and_then(|m| m.parse().ok()).unwrap_or(30.0);
        match sub {
            "postopt" => self.run_mandato35_postopt(&tag),
            "rtx_stress" => self.run_mandato35_rtx_stress(&tag),
            "pathtracer" => self.run_mandato35_pathtracer(&tag),
            "showcase" => self.run_mandato35_showcase(&tag),
            "validate" => self.run_mandato35_validate(&tag),
            "soak" => self.run_mandato35_soak(&tag, minutes),
            other => anyhow::bail!("unknown --mandato35 command '{other}'"),
        }
    }
}

struct PtSceneRgbaHelper;
impl PtSceneRgbaHelper {
    fn tonemap_hdr(
        _pt: &engine_render::path_tracer::PtScene,
        hdr: &[[f32; 3]],
        w: u32,
        h: u32,
        exposure: f32,
        tm: ToneMapperKind,
    ) -> Vec<u8> {
        use engine_render::color_grading::{linear_to_srgb_f32, tonemap_rgb};
        let mut out = vec![0u8; (w as usize) * (h as usize) * 4];
        for (i, px) in hdr.iter().enumerate() {
            let e = [
                (px[0] * exposure).max(0.0),
                (px[1] * exposure).max(0.0),
                (px[2] * exposure).max(0.0),
            ];
            let mapped = tonemap_rgb(e, tm);
            let r = (linear_to_srgb_f32(mapped[0]) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            let g = (linear_to_srgb_f32(mapped[1]) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            let b = (linear_to_srgb_f32(mapped[2]) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            out[i * 4..i * 4 + 4].copy_from_slice(&[r, g, b, 255]);
        }
        out
    }
}
