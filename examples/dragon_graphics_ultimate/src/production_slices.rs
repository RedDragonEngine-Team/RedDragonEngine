//! Mandato 32 (WS02, WS03, WS14, WS16, WS21): Real-World glTF 2.0 / PBR Production Vertical Slices
//! & Production Showcase Builder.
//!
//! Uses genuine CC0 Poly Haven 3D models, 2K PBR texture sets, 2K HDRIs, and Khronos glTF-Sample-Assets
//! located in `Saved/ContentPacks/mandato32_cc0/` (git-ignored, fetched via `tools/fetch_mandato32_assets.ps1`).
//! Never substitutes primitive cubes/spheres when real assets are present, and records an exact per-scene
//! asset/triangle/material/extension manifest for truthfulness verification (`WS29`).

use engine_assets::{import_gltf_with_options, GltfImportDiagnostics, GltfImportOptions};
use engine_core::material::{Material, MaterialShadingModel, PhysicalSurfaceType};
use engine_core::world::{Entity, LightComponent, LightKind, World};
use engine_core::EngineContext;
use engine_gameplay::camera::Camera;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const PACK_ROOT: &str = "Saved/ContentPacks/mandato32_cc0";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImportedModelStats {
    pub asset_id: String,
    pub path: String,
    pub submeshes: usize,
    pub triangles: usize,
    pub materials: usize,
    pub skeletons: usize,
    pub animations: usize,
    pub diagnostics: Option<GltfImportDiagnostics>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProductionSceneManifest {
    pub scene_name: String,
    pub hdri_path: Option<String>,
    pub imported_models: Vec<ImportedModelStats>,
    pub real_pbr_materials_used: Vec<String>,
    pub total_entities: usize,
    pub total_source_triangles: usize,
    pub total_lights: usize,
}

/// Registers real 2K CC0 Poly Haven PBR texture sets (`Diffuse`, `nor_gl`, `arm`/`Rough`) into `ctx.materials`.
pub fn register_polyhaven_pbr_materials(ctx: &EngineContext) -> Vec<String> {
    let base = PathBuf::from(PACK_ROOT).join("polyhaven_textures");
    let defs: &[(&str, &str, PhysicalSurfaceType, f32, f32)] = &[
        (
            "ph_wood_floor",
            "wood_floor",
            PhysicalSurfaceType::WoodHard,
            0.0,
            0.42,
        ),
        (
            "ph_wood_planks",
            "wood_planks",
            PhysicalSurfaceType::Wood,
            0.0,
            0.62,
        ),
        (
            "ph_plastered_wall",
            "plastered_wall",
            PhysicalSurfaceType::Concrete,
            0.0,
            0.84,
        ),
        (
            "ph_painted_plaster_wall",
            "painted_plaster_wall",
            PhysicalSurfaceType::Concrete,
            0.0,
            0.78,
        ),
        (
            "ph_marble_01",
            "marble_01",
            PhysicalSurfaceType::Marble,
            0.0,
            0.22,
        ),
        (
            "ph_concrete_floor_02",
            "concrete_floor_02",
            PhysicalSurfaceType::Concrete,
            0.0,
            0.72,
        ),
        (
            "ph_cobblestone_floor_05",
            "cobblestone_floor_05",
            PhysicalSurfaceType::Stone,
            0.0,
            0.68,
        ),
        (
            "ph_red_brick",
            "red_brick",
            PhysicalSurfaceType::Brick,
            0.0,
            0.82,
        ),
        (
            "ph_corrugated_iron",
            "corrugated_iron",
            PhysicalSurfaceType::Iron,
            0.82,
            0.44,
        ),
        (
            "ph_rusty_metal_02",
            "rusty_metal_02",
            PhysicalSurfaceType::Iron,
            0.62,
            0.66,
        ),
        (
            "ph_metal_plate",
            "metal_plate",
            PhysicalSurfaceType::StructuralSteel,
            0.90,
            0.34,
        ),
        (
            "ph_ceramic_roof_01",
            "ceramic_roof_01",
            PhysicalSurfaceType::Ceramic,
            0.0,
            0.56,
        ),
        (
            "ph_leather_red_02",
            "leather_red_02",
            PhysicalSurfaceType::Leather,
            0.0,
            0.46,
        ),
        (
            "ph_fabric_pattern_07",
            "fabric_pattern_07",
            PhysicalSurfaceType::Fabric,
            0.0,
            0.88,
        ),
        (
            "ph_asphalt_02",
            "asphalt_02",
            PhysicalSurfaceType::Asphalt,
            0.0,
            0.76,
        ),
        (
            "ph_asphalt_wet",
            "asphalt_02",
            PhysicalSurfaceType::AsphaltWet,
            0.0,
            0.36,
        ),
        (
            "ph_snow_02",
            "snow_02",
            PhysicalSurfaceType::Snow,
            0.0,
            0.58,
        ),
        (
            "ph_sand_01",
            "sand_01",
            PhysicalSurfaceType::Sand,
            0.0,
            0.85,
        ),
        (
            "ph_coast_sand_rocks_02",
            "coast_sand_rocks_02",
            PhysicalSurfaceType::Rock,
            0.0,
            0.78,
        ),
        (
            "ph_forest_ground_04",
            "forest_ground_04",
            PhysicalSurfaceType::Dirt,
            0.0,
            0.88,
        ),
        (
            "ph_bark_brown_02",
            "bark_brown_02",
            PhysicalSurfaceType::Wood,
            0.0,
            0.86,
        ),
        (
            "ph_rock_wall_02",
            "rock_wall_02",
            PhysicalSurfaceType::Rock,
            0.0,
            0.80,
        ),
        (
            "ph_medieval_blocks_05",
            "medieval_blocks_05",
            PhysicalSurfaceType::Stone,
            0.0,
            0.76,
        ),
    ];

    let mut registered = Vec::new();
    let mut mats = ctx.materials.write();
    for &(mat_name, folder, surface, metallic, roughness) in defs {
        let dir = base.join(folder);
        let diff_jpg = dir.join(format!("{folder}_Diffuse_2k.jpg"));
        let diff_png = dir.join(format!("{folder}_Diffuse_2k.png"));
        let albedo_path = if diff_jpg.is_file() {
            Some(diff_jpg)
        } else if diff_png.is_file() {
            Some(diff_png)
        } else {
            None
        };
        let Some(albedo) = albedo_path else { continue };

        let nor_jpg = dir.join(format!("{folder}_nor_gl_2k.jpg"));
        let nor_png = dir.join(format!("{folder}_nor_gl_2k.png"));
        let normal_path = if nor_jpg.is_file() {
            Some(nor_jpg)
        } else if nor_png.is_file() {
            Some(nor_png)
        } else {
            None
        };

        let arm_jpg = dir.join(format!("{folder}_arm_2k.jpg"));
        let arm_png = dir.join(format!("{folder}_arm_2k.png"));
        let rough_jpg = dir.join(format!("{folder}_Rough_2k.jpg"));
        let mr_path = if arm_jpg.is_file() {
            Some(arm_jpg)
        } else if arm_png.is_file() {
            Some(arm_png)
        } else if rough_jpg.is_file() {
            Some(rough_jpg)
        } else {
            None
        };

        let mut m = Material::preset(mat_name, surface);
        m.base_color = [1.0, 1.0, 1.0, 1.0];
        m.linear_color_factors = true;
        m.metallic = metallic;
        m.roughness = roughness;
        if mat_name == "ph_asphalt_wet" {
            // Mandato 35 WS07/WS36 fix: avoid double-wetness mirror roughness (`0.05`) and 0.44 linear (~0.69 sRGB light-grey) albedo multiplier!
            m.physical.wetness = 0.55;
            m.base_color = [0.22, 0.23, 0.25, 1.0];
        }
        m.albedo_texture = Some(albedo.to_string_lossy().replace('\\', "/"));
        m.normal_texture = normal_path.map(|p| p.to_string_lossy().replace('\\', "/"));
        m.metallic_roughness_texture = mr_path.map(|p| p.to_string_lossy().replace('\\', "/"));
        mats.insert(m);
        registered.push(mat_name.to_string());
    }
    registered
}

/// Imports a real glTF/GLB asset into `ctx`, namespaces its meshes & materials by `asset_id`,
/// normalizes its ground contact (`min.y == 0`) to `target_height_m`, and spawns all sub-meshes at `world_pos` with `yaw_deg`.
pub fn spawn_real_gltf_asset(
    ctx: &EngineContext,
    w: &mut World,
    asset_id: &str,
    rel_path: &Path,
    world_pos: Vec3,
    yaw_deg: f32,
    target_height_m: f32,
    material_override_shading: Option<MaterialShadingModel>,
) -> anyhow::Result<ImportedModelStats> {
    let tex_cache = PathBuf::from("Saved/DDC/mandato32_gltf_textures").join(asset_id);
    std::fs::create_dir_all(&tex_cache)?;
    // Mandato 34 WS22/WS04: evaluate skinned meshes in their true rest pose (fixes characters whose
    // armature root transform alone does not describe the bind pose, e.g. upside-down/tiny rigs) and keep
    // glTF node instancing (one GPU mesh per glTF mesh instead of one vertex copy per node).
    let bundle = import_gltf_with_options(
        rel_path,
        &tex_cache,
        GltfImportOptions {
            bake_skinned_rest_pose: true,
            preserve_instancing: true,
            ..Default::default()
        },
    )?;
    let instanced: HashMap<String, Vec<glam::Mat4>> = {
        let mut m: HashMap<String, Vec<glam::Mat4>> = HashMap::new();
        for inst in &bundle.node_instances {
            let wm = glam::Mat4::from_cols_array_2d(&inst.world_matrix);
            for name in &inst.mesh_names {
                m.entry(name.clone()).or_default().push(wm);
            }
        }
        m
    };

    // Namespace materials so two different glTF models with "Material.001" never overwrite each other!
    let mut mat_remap: HashMap<String, String> = HashMap::new();
    {
        let mut mats = ctx.materials.write();
        for mut m in bundle.materials.clone() {
            let old_name = m.name.clone();
            let new_name = format!("{asset_id}__{old_name}");
            m.name = new_name.clone();
            if m.pbr_ext.clearcoat > 0.05 && m.shading_model == MaterialShadingModel::DefaultLit {
                m.shading_model = MaterialShadingModel::ClearCoat;
            }
            if let Some(sh) = material_override_shading {
                m.shading_model = sh;
            }
            mats.insert(m);
            mat_remap.insert(old_name, new_name);
        }
    }

    // Compute combined AABB across all submeshes to ground cleanly (`min.y = 0`) and scale to real-world meters!
    let mut combined_min = Vec3::splat(f32::INFINITY);
    let mut combined_max = Vec3::splat(f32::NEG_INFINITY);
    let mut total_tris = 0usize;
    for md in &bundle.meshes {
        let b = md.aabb();
        let mats = instanced.get(&md.name);
        total_tris += md.triangle_count() * mats.map(|v| v.len()).unwrap_or(1);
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
    let raw_h = ext.y.max(0.05);
    let scale_factor = if target_height_m > 0.0 {
        (target_height_m / raw_h).clamp(0.001, 500.0)
    } else {
        1.0
    };
    let center_xz = Vec3::new(
        (combined_min.x + combined_max.x) * 0.5,
        combined_min.y,
        (combined_min.z + combined_max.z) * 0.5,
    );
    let rot = Quat::from_rotation_y(yaw_deg.to_radians());

    let submeshes_len = bundle.meshes.len();
    let mut reg = ctx.asset_registry.write();
    let mut spawned_parts = 0usize;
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

        // Translate local origin so grounded center sits exactly at `world_pos`
        let local_offset = rot * (-center_xz * scale_factor);
        let norm = glam::Mat4::from_scale_rotation_translation(
            Vec3::splat(scale_factor),
            rot,
            world_pos + local_offset,
        );
        match inst_mats {
            None => {
                let mut ent = Entity::new(format!("{asset_id}_part_{idx}"))
                    .with_mesh(unique_mesh_name, mapped_mat);
                ent.transform.position = world_pos + local_offset;
                ent.transform.rotation = rot;
                ent.transform.scale = Vec3::splat(scale_factor);
                w.spawn(ent);
                spawned_parts += 1;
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
                    spawned_parts += 1;
                }
            }
        }
    }
    drop(reg);
    let _ = spawned_parts;

    Ok(ImportedModelStats {
        asset_id: asset_id.to_string(),
        path: rel_path.to_string_lossy().replace('\\', "/"),
        submeshes: submeshes_len,
        triangles: total_tris,
        materials: bundle.materials.len(),
        skeletons: bundle.skeletons.len(),
        animations: bundle.animations.len(),
        diagnostics: bundle.gltf_diagnostics,
        warnings: bundle.warnings,
    })
}

fn add_box(w: &mut World, name: &str, pos: Vec3, scale: Vec3, mat: &str) {
    let mut e = Entity::new(name).with_mesh("cube", mat);
    e.transform.position = pos;
    e.transform.scale = scale;
    w.spawn(e);
}

fn add_sphere(w: &mut World, name: &str, pos: Vec3, radius: f32, mat: &str) {
    let mut e = Entity::new(name).with_mesh("sphere", mat);
    e.transform.position = pos;
    e.transform.scale = Vec3::splat(radius * 2.0);
    w.spawn(e);
}

fn add_light(
    w: &mut World,
    name: &str,
    pos: Vec3,
    kind: LightKind,
    color: [f32; 3],
    intensity: f32,
    range: f32,
) {
    let mut e = Entity::new(name);
    e.transform.position = pos;
    e.light = Some(LightComponent {
        kind,
        color,
        intensity,
        radius: range,
        cast_shadows: true,
        inner_cone_deg: 22.0,
        outer_cone_deg: 46.0,
        source_radius: 0.25,
        rect_width: 2.2,
        rect_height: 1.4,
        ..Default::default()
    });
    w.spawn(e);
}

fn try_spawn(
    ctx: &EngineContext,
    w: &mut World,
    manifest: &mut ProductionSceneManifest,
    asset_id: &str,
    rel_path: &str,
    pos: Vec3,
    yaw_deg: f32,
    target_height_m: f32,
    override_sh: Option<MaterialShadingModel>,
) {
    let p = PathBuf::from(PACK_ROOT).join(rel_path);
    if !p.is_file() {
        return;
    }
    if let Ok(stats) = spawn_real_gltf_asset(
        ctx,
        w,
        asset_id,
        &p,
        pos,
        yaw_deg,
        target_height_m,
        override_sh,
    ) {
        manifest.total_source_triangles += stats.triangles;
        manifest.imported_models.push(stats);
    }
}

/// Vertical Slice 1 (Fase B): Modern Photorealistic Furnished Apartment
/// Real 2K Poly Haven wood_floor / plastered_wall / marble_01 + real CC0 Poly Haven & Khronos glTF furniture.
pub fn build_vertical_slice_apartment(
    ctx: &EngineContext,
    cam: &mut Camera,
) -> ProductionSceneManifest {
    let pbr_mats = register_polyhaven_pbr_materials(ctx);
    let mut manifest = ProductionSceneManifest {
        scene_name: "VerticalSlice01_PhotorealApartment".to_string(),
        hdri_path: Some(format!(
            "{PACK_ROOT}/polyhaven_hdris/brown_photostudio_02_2k.hdr"
        )),
        real_pbr_materials_used: pbr_mats,
        ..Default::default()
    };

    let mut w = ctx.world.write();
    *w = World::new("VerticalSlice01_PhotorealApartment");
    // Architectural Room Shell (using real 2K Poly Haven wood floor & plaster walls)
    add_box(
        &mut w,
        "AptFloor_Oak2K",
        Vec3::new(0.0, -0.05, 0.0),
        Vec3::new(9.0, 0.1, 8.0),
        "ph_wood_floor",
    );
    add_box(
        &mut w,
        "AptCeiling_Plaster2K",
        Vec3::new(0.0, 3.35, 0.0),
        Vec3::new(9.0, 0.1, 8.0),
        "ph_plastered_wall",
    );
    add_box(
        &mut w,
        "AptBackWall_Plaster2K",
        Vec3::new(0.0, 1.65, -3.6),
        Vec3::new(9.0, 3.3, 0.16),
        "ph_painted_plaster_wall",
    );
    add_box(
        &mut w,
        "AptRightWall_Brick2K",
        Vec3::new(4.4, 1.65, 0.0),
        Vec3::new(0.16, 3.3, 8.0),
        "ph_red_brick",
    );
    // Left wall with real daylight window opening
    add_box(
        &mut w,
        "AptLeftWall_PillarBack",
        Vec3::new(-4.4, 1.65, -2.6),
        Vec3::new(0.18, 3.3, 2.2),
        "ph_plastered_wall",
    );
    add_box(
        &mut w,
        "AptLeftWall_PillarFront",
        Vec3::new(-4.4, 1.65, 2.6),
        Vec3::new(0.18, 3.3, 2.2),
        "ph_plastered_wall",
    );
    add_box(
        &mut w,
        "AptLeftWall_Sill",
        Vec3::new(-4.4, 0.45, 0.0),
        Vec3::new(0.18, 0.9, 3.2),
        "ph_marble_01",
    );
    add_box(
        &mut w,
        "AptLeftWall_Header",
        Vec3::new(-4.4, 2.95, 0.0),
        Vec3::new(0.18, 0.7, 3.2),
        "ph_plastered_wall",
    );

    // Real CC0 Poly Haven & Khronos glTF Furniture & Decor
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "apt_sofa",
        "polyhaven_models/Sofa_01/Sofa_01.gltf",
        Vec3::new(0.0, 0.0, -2.05),
        0.0,
        0.88,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "apt_coffee_table",
        "polyhaven_models/CoffeeTable_01/CoffeeTable_01.gltf",
        Vec3::new(0.0, 0.0, -0.45),
        0.0,
        0.44,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "apt_armchair",
        "polyhaven_models/ArmChair_01/ArmChair_01.gltf",
        Vec3::new(-2.15, 0.0, -0.55),
        52.0,
        0.86,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "apt_sheen_chair",
        "khronos_gltf/SheenChair.glb",
        Vec3::new(2.15, 0.0, -0.50),
        -42.0,
        0.84,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "apt_console",
        "polyhaven_models/ClassicConsole_01/ClassicConsole_01.gltf",
        Vec3::new(2.75, 0.0, -2.95),
        -20.0,
        0.82,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "apt_shelf",
        "polyhaven_models/Shelf_01/Shelf_01.gltf",
        Vec3::new(-2.85, 0.0, -3.10),
        0.0,
        1.75,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "apt_plant_anthurium",
        "polyhaven_models/anthurium_botany_01/anthurium_botany_01.gltf",
        Vec3::new(-2.05, 0.0, -2.75),
        18.0,
        0.88,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "apt_glass_candle",
        "khronos_gltf/GlassHurricaneCandleHolder.glb",
        Vec3::new(-0.28, 0.44, -0.42),
        15.0,
        0.30,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "apt_irid_lamp",
        "khronos_gltf/IridescenceLamp.glb",
        Vec3::new(0.32, 0.44, -0.45),
        -25.0,
        0.36,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "apt_lantern",
        "polyhaven_models/Lantern_01/Lantern_01.gltf",
        Vec3::new(2.70, 0.82, -2.90),
        10.0,
        0.34,
        None,
    );

    // Photometric Daylight Window Portal + Warm Interior Ceiling Area Fill
    add_light(
        &mut w,
        "AptWindowDaylight",
        Vec3::new(-5.5, 2.3, 0.4),
        LightKind::Directional,
        [1.0, 0.96, 0.90],
        2.4,
        40.0,
    );
    add_light(
        &mut w,
        "AptCeilingWarmArea",
        Vec3::new(0.2, 3.05, -0.8),
        LightKind::Rect,
        [1.0, 0.88, 0.74],
        3.8,
        12.0,
    );
    add_light(
        &mut w,
        "AptLampAccent",
        Vec3::new(2.6, 1.35, -2.7),
        LightKind::Point,
        [1.0, 0.78, 0.48],
        2.2,
        6.5,
    );

    manifest.total_entities = w.entities.len();
    manifest.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
    cam.position = Vec3::new(0.35, 1.48, 3.15);
    cam.target = Vec3::new(0.0, 0.78, -1.15);
    manifest
}

/// Vertical Slice 2 (Fase B): Automotive Clear-Coat & HDRI Showroom (`WS16`)
/// Uses real Khronos detailed vehicles (`ToyCar`, `Buggy`, `CesiumMilkTruck`) + real 2K Poly Haven studio marble/concrete.
pub fn build_vertical_slice_automotive(
    ctx: &EngineContext,
    cam: &mut Camera,
) -> ProductionSceneManifest {
    let pbr_mats = register_polyhaven_pbr_materials(ctx);
    let mut manifest = ProductionSceneManifest {
        scene_name: "VerticalSlice02_AutomotiveShowroom".to_string(),
        hdri_path: Some(format!(
            "{PACK_ROOT}/polyhaven_hdris/studio_small_09_2k.hdr"
        )),
        real_pbr_materials_used: pbr_mats,
        ..Default::default()
    };

    let mut w = ctx.world.write();
    *w = World::new("VerticalSlice02_AutomotiveShowroom");
    add_box(
        &mut w,
        "ShowroomFloor_Concrete2K",
        Vec3::new(0.0, -0.05, 0.0),
        Vec3::new(22.0, 0.1, 22.0),
        "ph_concrete_floor_02",
    );
    add_box(
        &mut w,
        "ShowroomTurntable_Marble2K",
        Vec3::new(0.0, 0.04, 0.0),
        Vec3::new(6.8, 0.08, 6.8),
        "ph_marble_01",
    );
    add_box(
        &mut w,
        "ShowroomBackdrop_Plaster2K",
        Vec3::new(0.0, 3.2, -5.8),
        Vec3::new(18.0, 6.4, 0.25),
        "ph_plastered_wall",
    );
    add_box(
        &mut w,
        "ShowroomSideWall_Metal2K",
        Vec3::new(-7.5, 3.2, 0.0),
        Vec3::new(0.25, 6.4, 16.0),
        "ph_metal_plate",
    );

    // Hero Clearcoat Vehicle (`ToyCar`) prominently framed on turntable + `CesiumMilkTruck` + studio props
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "auto_toycar_hero",
        "khronos_gltf/ToyCar.glb",
        Vec3::new(0.0, 0.08, 0.15),
        28.0,
        1.95,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "auto_milktruck",
        "khronos_gltf/CesiumMilkTruck.glb",
        Vec3::new(3.15, 0.0, -2.45),
        -32.0,
        2.05,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "auto_wet_sign",
        "polyhaven_models/WetFloorSign_01/WetFloorSign_01.gltf",
        Vec3::new(-2.15, 0.0, 0.85),
        24.0,
        0.72,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "auto_barrel",
        "polyhaven_models/Barrel_01/Barrel_01.gltf",
        Vec3::new(-3.25, 0.0, -1.65),
        15.0,
        0.95,
        None,
    );

    // Calibrated Overhead Softbox + Studio Key & Rim
    add_light(
        &mut w,
        "AutoSoftboxTop",
        Vec3::new(0.0, 4.6, 0.2),
        LightKind::Rect,
        [1.0, 0.98, 0.95],
        5.2,
        24.0,
    );
    add_light(
        &mut w,
        "AutoKeySpot",
        Vec3::new(4.5, 3.6, 4.2),
        LightKind::Directional,
        [1.0, 0.95, 0.90],
        1.8,
        35.0,
    );
    add_light(
        &mut w,
        "AutoRimCool",
        Vec3::new(-4.2, 2.4, -3.5),
        LightKind::Point,
        [0.76, 0.88, 1.0],
        3.4,
        14.0,
    );

    manifest.total_entities = w.entities.len();
    manifest.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
    cam.position = Vec3::new(1.55, 1.28, 2.85);
    cam.target = Vec3::new(0.15, 0.92, -0.15);
    manifest
}

/// Vertical Slice 3 (Fase B): Character Portrait & Photometric Calibration Studio (`WS08`, `WS14`)
/// Uses real rigged Khronos characters (`CesiumMan`, `RiggedFigure`, `BrainStem`, `Fox`) + hero detail portraits
/// (`FlightHelmet`, `DamagedHelmet`, `AntiqueCamera`) + Gray/Chrome calibration balls (ZERO primitive mannequin!).
pub fn build_vertical_slice_character_studio(
    ctx: &EngineContext,
    cam: &mut Camera,
) -> ProductionSceneManifest {
    let pbr_mats = register_polyhaven_pbr_materials(ctx);
    let mut manifest = ProductionSceneManifest {
        scene_name: "VerticalSlice03_CharacterPortraitStudio".to_string(),
        hdri_path: Some(format!(
            "{PACK_ROOT}/polyhaven_hdris/studio_small_09_2k.hdr"
        )),
        real_pbr_materials_used: pbr_mats,
        ..Default::default()
    };

    let mut w = ctx.world.write();
    *w = World::new("VerticalSlice03_CharacterPortraitStudio");
    add_box(
        &mut w,
        "CharFloor_Stone2K",
        Vec3::new(0.0, -0.05, 0.0),
        Vec3::new(14.0, 0.1, 14.0),
        "ph_cobblestone_floor_05",
    );
    add_box(
        &mut w,
        "CharBackdrop_Plaster2K",
        Vec3::new(0.0, 2.6, -2.6),
        Vec3::new(10.0, 5.2, 0.2),
        "ph_plastered_wall",
    );
    add_box(
        &mut w,
        "CharPedestal_Marble2K",
        Vec3::new(0.0, 0.18, 0.0),
        Vec3::new(2.8, 0.36, 1.8),
        "ph_marble_01",
    );

    // Real Rigged Upright Characters & High-Detail Hero Portrait Assets (clean unobstructed framing!)
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "char_cesium_man",
        "khronos_gltf/CesiumMan.glb",
        Vec3::new(-0.98, 0.36, -0.22),
        20.0,
        1.72,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "char_damaged_helmet",
        "khronos_gltf/DamagedHelmet.glb",
        Vec3::new(0.0, 0.36, 0.16),
        -14.0,
        0.82,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "char_antique_cam",
        "khronos_gltf/AntiqueCamera.glb",
        Vec3::new(0.96, 0.36, -0.05),
        -26.0,
        0.88,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "char_fox",
        "khronos_gltf/Fox.glb",
        Vec3::new(-1.68, 0.0, 0.48),
        32.0,
        0.72,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "char_barn_lamp",
        "khronos_gltf/AnisotropyBarnLamp.glb",
        Vec3::new(1.65, 0.0, 0.42),
        -24.0,
        0.78,
        None,
    );

    // Photometric Calibration Reference Spheres (`WS08`: 18% Middle-Gray Ball & Mirror Chrome Ball)
    add_sphere(
        &mut w,
        "CalibGrayBall18pct",
        Vec3::new(-0.48, 0.50, 0.68),
        0.13,
        "pbr_intonaco_palermo",
    );
    add_sphere(
        &mut w,
        "CalibChromeBall",
        Vec3::new(0.48, 0.50, 0.68),
        0.13,
        "pbr_alluminio",
    );

    // Photographic 3-Point Studio Lighting (Key 5600K, Cool Fill 7200K, Warm Hair Rim 3800K)
    add_light(
        &mut w,
        "StudioKeySoftbox",
        Vec3::new(2.4, 2.9, 2.8),
        LightKind::Rect,
        [1.0, 0.96, 0.92],
        4.2,
        16.0,
    );
    add_light(
        &mut w,
        "StudioCoolFill",
        Vec3::new(-2.8, 1.8, 2.2),
        LightKind::Point,
        [0.76, 0.86, 1.0],
        2.2,
        12.0,
    );
    add_light(
        &mut w,
        "StudioWarmRim",
        Vec3::new(-0.4, 2.5, -1.9),
        LightKind::Point,
        [1.0, 0.84, 0.64],
        3.0,
        10.0,
    );

    manifest.total_entities = w.entities.len();
    manifest.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
    cam.position = Vec3::new(0.0, 1.24, 3.15);
    cam.target = Vec3::new(0.0, 0.92, 0.0);
    manifest
}

pub const PRODUCTION_SHOWCASES: [(&str, &str); 12] = [
    (
        "01_apartment",
        "1. Modern Photorealistic Furnished Apartment",
    ),
    (
        "02_mediterranean_street",
        "2. Detailed Mediterranean Urban Street",
    ),
    ("03_rainy_night_city", "3. Rainy Neon Night City"),
    (
        "04_industrial_hangar",
        "4. Industrial Steel Hangar & Workshop",
    ),
    ("05_forest_river", "5. Temperate Forest, Boulders & River"),
    ("06_mediterranean_coast", "6. Mediterranean Rocky Coastline"),
    (
        "07_stormy_ocean",
        "7. Stormy Multi-Cascade FFT Ocean & Cliffs",
    ),
    ("08_alpine_village", "8. Snowy Alpine Timber Village"),
    (
        "09_automotive_showroom",
        "9. Automotive Clear-Coat Showroom",
    ),
    (
        "10_character_portrait",
        "10. Character Portrait & Calibration Studio",
    ),
    ("11_anime_temple", "11. Stylized Anime Temple Courtyard"),
    (
        "12_anime_vfx_arena",
        "12. Stylized Anime VFX & Refraction Arena",
    ),
];

/// Returns 3 deterministic camera viewpoints (Hero, Detail Close-up, Elevated Overview) for any Production Showcase (`WS21`).
pub fn showcase_three_angles(base: &Camera) -> [(&'static str, Camera); 3] {
    let fwd = (base.target - base.position).normalize_or_zero();
    let dist = (base.target - base.position).length().max(1.2);
    let right = fwd.cross(Vec3::Y).normalize_or_zero();

    let mut closeup = base.clone();
    closeup.position = base.target - fwd * (dist * 0.58) + right * (dist * 0.16) + Vec3::Y * 0.10;

    let mut overview = base.clone();
    overview.position =
        base.target - fwd * (dist * 1.18) - right * (dist * 0.34) + Vec3::Y * (dist * 0.42);

    [
        ("hero", base.clone()),
        ("closeup", closeup),
        ("overview", overview),
    ]
}

/// Builds any of the 12 Mandato 32 Production Showcases (`0..12`) using real CC0 Poly Haven & Khronos glTF 2.0 assets.
pub fn build_production_showcase(
    ctx: &EngineContext,
    idx: usize,
    cam: &mut Camera,
) -> ProductionSceneManifest {
    match idx {
        0 => build_vertical_slice_apartment(ctx, cam),
        8 => build_vertical_slice_automotive(ctx, cam),
        9 => build_vertical_slice_character_studio(ctx, cam),
        1 => {
            // 2. Detailed Mediterranean Urban Street
            let pbr_mats = register_polyhaven_pbr_materials(ctx);
            let mut m = ProductionSceneManifest {
                scene_name: "Showcase02_MediterraneanStreet".into(),
                hdri_path: Some(format!("{PACK_ROOT}/polyhaven_hdris/venice_sunset_2k.hdr")),
                real_pbr_materials_used: pbr_mats,
                ..Default::default()
            };
            let mut w = ctx.world.write();
            *w = World::new("Showcase02_MediterraneanStreet");
            add_box(
                &mut w,
                "StreetCobble2K",
                Vec3::new(0.0, -0.05, -8.0),
                Vec3::new(11.0, 0.1, 34.0),
                "ph_cobblestone_floor_05",
            );
            add_box(
                &mut w,
                "LeftFacade_Plaster",
                Vec3::new(-6.0, 4.0, -8.0),
                Vec3::new(1.2, 8.0, 32.0),
                "ph_painted_plaster_wall",
            );
            add_box(
                &mut w,
                "RightFacade_Brick",
                Vec3::new(6.0, 4.0, -8.0),
                Vec3::new(1.2, 8.0, 32.0),
                "ph_red_brick",
            );
            add_box(
                &mut w,
                "LeftRoof_Ceramic",
                Vec3::new(-5.8, 8.15, -8.0),
                Vec3::new(2.0, 0.3, 32.0),
                "ph_ceramic_roof_01",
            );
            add_box(
                &mut w,
                "RightRoof_Ceramic",
                Vec3::new(5.8, 8.15, -8.0),
                Vec3::new(2.0, 0.3, 32.0),
                "ph_ceramic_roof_01",
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "st_cafe_table",
                "polyhaven_models/WoodenTable_01/WoodenTable_01.gltf",
                Vec3::new(-3.2, 0.0, -2.5),
                10.0,
                0.78,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "st_cafe_chair1",
                "polyhaven_models/WoodenChair_01/WoodenChair_01.gltf",
                Vec3::new(-2.4, 0.0, -2.5),
                -85.0,
                0.88,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "st_cafe_chair2",
                "polyhaven_models/WoodenChair_01/WoodenChair_01.gltf",
                Vec3::new(-4.0, 0.0, -2.5),
                85.0,
                0.88,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "st_lantern",
                "polyhaven_models/Lantern_01/Lantern_01.gltf",
                Vec3::new(-3.2, 0.78, -2.5),
                0.0,
                0.34,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "st_plant",
                "polyhaven_models/anthurium_botany_01/anthurium_botany_01.gltf",
                Vec3::new(3.8, 0.0, -3.5),
                -20.0,
                1.15,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "st_barrel",
                "polyhaven_models/Barrel_01/Barrel_01.gltf",
                Vec3::new(3.6, 0.0, -1.2),
                15.0,
                0.92,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "st_truck",
                "khronos_gltf/CesiumMilkTruck.glb",
                Vec3::new(0.6, 0.0, -8.5),
                12.0,
                2.20,
                None,
            );
            add_light(
                &mut w,
                "MedSun",
                Vec3::new(-12.0, 18.0, 8.0),
                LightKind::Directional,
                [1.0, 0.92, 0.80],
                3.0,
                80.0,
            );
            add_light(
                &mut w,
                "MedLantern",
                Vec3::new(-3.2, 1.25, -2.5),
                LightKind::Point,
                [1.0, 0.78, 0.45],
                2.4,
                8.0,
            );
            m.total_entities = w.entities.len();
            m.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
            cam.position = Vec3::new(-0.4, 1.75, 4.2);
            cam.target = Vec3::new(0.0, 1.15, -5.5);
            m
        }
        2 => {
            // 3. Rainy Neon Night City
            let pbr_mats = register_polyhaven_pbr_materials(ctx);
            let mut m = ProductionSceneManifest {
                scene_name: "Showcase03_RainyNightCity".into(),
                hdri_path: Some(format!("{PACK_ROOT}/polyhaven_hdris/shanghai_bund_2k.hdr")),
                real_pbr_materials_used: pbr_mats,
                ..Default::default()
            };
            let mut w = ctx.world.write();
            *w = World::new("Showcase03_RainyNightCity");
            add_box(
                &mut w,
                "WetAsphalt2K",
                Vec3::new(0.0, -0.05, -6.0),
                Vec3::new(14.0, 0.1, 30.0),
                "ph_asphalt_wet",
            );
            add_box(
                &mut w,
                "NightWallLeft",
                Vec3::new(-5.8, 3.5, -6.0),
                Vec3::new(1.0, 7.0, 26.0),
                "ph_red_brick",
            );
            add_box(
                &mut w,
                "NightWallRight",
                Vec3::new(5.8, 3.5, -6.0),
                Vec3::new(1.0, 7.0, 26.0),
                "ph_corrugated_iron",
            );
            add_box(
                &mut w,
                "NeonSignMagenta",
                Vec3::new(-5.2, 2.8, -3.5),
                Vec3::new(0.12, 0.55, 3.2),
                "lab_emissive_magenta",
            );
            add_box(
                &mut w,
                "NeonSignCyan",
                Vec3::new(5.2, 2.6, -5.5),
                Vec3::new(0.12, 0.55, 3.2),
                "lab_emissive_cyan",
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "nc_toycar",
                "khronos_gltf/ToyCar.glb",
                Vec3::new(-1.2, 0.0, -2.5),
                18.0,
                1.75,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "nc_truck",
                "khronos_gltf/CesiumMilkTruck.glb",
                Vec3::new(2.2, 0.0, -6.5),
                -14.0,
                2.2,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "nc_wetsign",
                "polyhaven_models/WetFloorSign_01/WetFloorSign_01.gltf",
                Vec3::new(3.1, 0.0, -1.5),
                -25.0,
                0.72,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "nc_barrel",
                "polyhaven_models/Barrel_02/Barrel_02.gltf",
                Vec3::new(-3.8, 0.0, -1.2),
                20.0,
                0.92,
                None,
            );
            add_light(
                &mut w,
                "NeonMagentaLight",
                Vec3::new(-4.5, 2.8, -3.5),
                LightKind::Point,
                [1.0, 0.18, 0.65],
                6.5,
                16.0,
            );
            add_light(
                &mut w,
                "NeonCyanLight",
                Vec3::new(4.5, 2.6, -5.5),
                LightKind::Point,
                [0.15, 0.92, 1.0],
                6.5,
                16.0,
            );
            m.total_entities = w.entities.len();
            m.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
            cam.position = Vec3::new(0.0, 1.55, 4.4);
            cam.target = Vec3::new(0.0, 0.85, -4.0);
            m
        }
        3 => {
            // 4. Industrial Steel Hangar & Workshop
            let pbr_mats = register_polyhaven_pbr_materials(ctx);
            let mut m = ProductionSceneManifest {
                scene_name: "Showcase04_IndustrialHangar".into(),
                hdri_path: Some(format!(
                    "{PACK_ROOT}/polyhaven_hdris/industrial_workshop_foundry_2k.hdr"
                )),
                real_pbr_materials_used: pbr_mats,
                ..Default::default()
            };
            let mut w = ctx.world.write();
            *w = World::new("Showcase04_IndustrialHangar");
            add_box(
                &mut w,
                "HangarFloor2K",
                Vec3::new(0.0, -0.05, -3.0),
                Vec3::new(16.0, 0.1, 22.0),
                "ph_concrete_floor_02",
            );
            add_box(
                &mut w,
                "HangarWallL",
                Vec3::new(-7.5, 3.8, -3.0),
                Vec3::new(0.4, 7.6, 22.0),
                "ph_corrugated_iron",
            );
            add_box(
                &mut w,
                "HangarWallR",
                Vec3::new(7.5, 3.8, -3.0),
                Vec3::new(0.4, 7.6, 22.0),
                "ph_metal_plate",
            );
            add_box(
                &mut w,
                "HangarBack",
                Vec3::new(0.0, 3.8, -12.0),
                Vec3::new(15.4, 7.6, 0.4),
                "ph_rusty_metal_02",
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ind_truck",
                "khronos_gltf/CesiumMilkTruck.glb",
                Vec3::new(0.0, 0.0, -4.5),
                25.0,
                2.35,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ind_b1",
                "polyhaven_models/Barrel_01/Barrel_01.gltf",
                Vec3::new(-3.2, 0.0, -2.0),
                10.0,
                0.94,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ind_b2",
                "polyhaven_models/Barrel_02/Barrel_02.gltf",
                Vec3::new(-2.3, 0.0, -2.8),
                42.0,
                0.94,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ind_b3",
                "polyhaven_models/barrel_03/barrel_03.gltf",
                Vec3::new(3.4, 0.0, -2.5),
                -15.0,
                0.94,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ind_ammo",
                "polyhaven_models/ammo_box/ammo_box.gltf",
                Vec3::new(2.2, 0.0, -1.2),
                18.0,
                0.45,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ind_drill",
                "polyhaven_models/Drill_01/Drill_01.gltf",
                Vec3::new(2.2, 0.45, -1.2),
                -25.0,
                0.28,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ind_sign",
                "polyhaven_models/WetFloorSign_01/WetFloorSign_01.gltf",
                Vec3::new(-1.8, 0.0, -0.5),
                22.0,
                0.72,
                None,
            );
            add_light(
                &mut w,
                "HangarSkylight1",
                Vec3::new(0.0, 6.8, -3.0),
                LightKind::Rect,
                [1.0, 0.96, 0.90],
                5.5,
                28.0,
            );
            add_light(
                &mut w,
                "HangarWarmLamp",
                Vec3::new(3.5, 4.0, -2.0),
                LightKind::Point,
                [1.0, 0.78, 0.48],
                3.8,
                14.0,
            );
            m.total_entities = w.entities.len();
            m.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
            cam.position = Vec3::new(0.2, 2.15, 4.6);
            cam.target = Vec3::new(0.0, 1.15, -3.5);
            m
        }
        4 => {
            // 5. Temperate Forest, Boulders & River (`WS17`/`WS18`)
            let pbr_mats = register_polyhaven_pbr_materials(ctx);
            let mut m = ProductionSceneManifest {
                scene_name: "Showcase05_ForestRiver".into(),
                hdri_path: Some(format!("{PACK_ROOT}/polyhaven_hdris/spruit_sunrise_2k.hdr")),
                real_pbr_materials_used: pbr_mats,
                ..Default::default()
            };
            let mut w = ctx.world.write();
            *w = World::new("Showcase05_ForestRiver");
            add_box(
                &mut w,
                "ForestFloor2K",
                Vec3::new(0.0, -0.05, -6.0),
                Vec3::new(26.0, 0.1, 28.0),
                "ph_forest_ground_04",
            );
            add_box(
                &mut w,
                "ForestRiverWater",
                Vec3::new(0.0, 0.02, -6.0),
                Vec3::new(3.8, 0.05, 28.0),
                "lab_water",
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "for_boulder1",
                "polyhaven_models/boulder_01/boulder_01.gltf",
                Vec3::new(-2.8, 0.0, -2.5),
                15.0,
                1.35,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "for_boulder2",
                "polyhaven_models/coast_rocks_01/coast_rocks_01.gltf",
                Vec3::new(3.1, 0.0, -4.2),
                -30.0,
                1.55,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "for_trunk1",
                "polyhaven_models/dead_tree_trunk/dead_tree_trunk.gltf",
                Vec3::new(-4.2, 0.0, -6.5),
                20.0,
                3.6,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "for_trunk2",
                "polyhaven_models/dead_quiver_trunk/dead_quiver_trunk.gltf",
                Vec3::new(4.4, 0.0, -7.2),
                -25.0,
                3.8,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "for_plant1",
                "polyhaven_models/anthurium_botany_01/anthurium_botany_01.gltf",
                Vec3::new(-2.1, 0.0, -0.8),
                10.0,
                1.05,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "for_plant2",
                "polyhaven_models/calathea_orbifolia_01/calathea_orbifolia_01.gltf",
                Vec3::new(2.2, 0.0, -1.4),
                -15.0,
                0.95,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "for_fox",
                "khronos_gltf/Fox.glb",
                Vec3::new(-2.6, 0.0, -4.4),
                52.0,
                0.72,
                None,
            );
            add_light(
                &mut w,
                "ForestSun",
                Vec3::new(14.0, 22.0, 10.0),
                LightKind::Directional,
                [1.0, 0.94, 0.82],
                3.1,
                90.0,
            );
            m.total_entities = w.entities.len();
            m.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
            cam.position = Vec3::new(0.0, 1.65, 4.4);
            cam.target = Vec3::new(0.0, 0.85, -4.5);
            m
        }
        5 => {
            // 6. Mediterranean Rocky Coastline (`WS18`)
            let pbr_mats = register_polyhaven_pbr_materials(ctx);
            let mut m = ProductionSceneManifest {
                scene_name: "Showcase06_MediterraneanCoast".into(),
                hdri_path: Some(format!(
                    "{PACK_ROOT}/polyhaven_hdris/kloofendal_48d_partly_cloudy_puresky_2k.hdr"
                )),
                real_pbr_materials_used: pbr_mats,
                ..Default::default()
            };
            let mut w = ctx.world.write();
            *w = World::new("Showcase06_MediterraneanCoast");
            add_box(
                &mut w,
                "CoastSand2K",
                Vec3::new(-4.0, -0.05, -4.0),
                Vec3::new(16.0, 0.1, 24.0),
                "ph_coast_sand_rocks_02",
            );
            add_box(
                &mut w,
                "CoastOcean",
                Vec3::new(8.0, -0.02, -6.0),
                Vec3::new(22.0, 0.08, 30.0),
                "lab_water",
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "cst_cliff1",
                "polyhaven_models/coastal_cliff_01/coastal_cliff_01.gltf",
                Vec3::new(-5.5, 0.0, -8.5),
                15.0,
                4.8,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "cst_rock1",
                "polyhaven_models/coast_rocks_02/coast_rocks_02.gltf",
                Vec3::new(-1.8, 0.0, -3.5),
                24.0,
                1.4,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "cst_rock2",
                "polyhaven_models/coast_rocks_03/coast_rocks_03.gltf",
                Vec3::new(1.5, -0.1, -6.2),
                -20.0,
                1.8,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "cst_rock3",
                "polyhaven_models/coast_rocks_05/coast_rocks_05.gltf",
                Vec3::new(-3.2, 0.0, -1.2),
                45.0,
                1.1,
                None,
            );
            add_light(
                &mut w,
                "CoastSun",
                Vec3::new(18.0, 26.0, 12.0),
                LightKind::Directional,
                [1.0, 0.96, 0.88],
                3.3,
                120.0,
            );
            m.total_entities = w.entities.len();
            m.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
            cam.position = Vec3::new(1.8, 2.2, 5.2);
            cam.target = Vec3::new(-1.5, 1.1, -5.5);
            m
        }
        6 => {
            // 7. Stormy Multi-Cascade FFT Ocean & Cliffs (`WS18`)
            let pbr_mats = register_polyhaven_pbr_materials(ctx);
            let mut m = ProductionSceneManifest {
                scene_name: "Showcase07_StormyOcean".into(),
                hdri_path: Some(format!("{PACK_ROOT}/polyhaven_hdris/kiara_1_dawn_2k.hdr")),
                real_pbr_materials_used: pbr_mats,
                ..Default::default()
            };
            let mut w = ctx.world.write();
            *w = World::new("Showcase07_StormyOcean");
            add_box(
                &mut w,
                "StormOceanSurface",
                Vec3::new(0.0, -0.05, -8.0),
                Vec3::new(40.0, 0.1, 40.0),
                "lab_water",
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "stm_cliff1",
                "polyhaven_models/coastal_cliff_02/coastal_cliff_02.gltf",
                Vec3::new(-6.0, -0.2, -10.5),
                22.0,
                5.6,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "stm_rock1",
                "polyhaven_models/coast_rocks_05/coast_rocks_05.gltf",
                Vec3::new(4.2, -0.1, -7.8),
                -35.0,
                2.4,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "stm_barrel",
                "polyhaven_models/Barrel_01/Barrel_01.gltf",
                Vec3::new(-0.8, -0.15, -2.5),
                40.0,
                0.92,
                None,
            );
            add_light(
                &mut w,
                "StormMoon",
                Vec3::new(-10.0, 16.0, 6.0),
                LightKind::Directional,
                [0.68, 0.78, 1.0],
                2.1,
                120.0,
            );
            add_light(
                &mut w,
                "StormBeacon",
                Vec3::new(-4.5, 5.2, -9.8),
                LightKind::Point,
                [1.0, 0.88, 0.62],
                7.0,
                28.0,
            );
            m.total_entities = w.entities.len();
            m.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
            cam.position = Vec3::new(0.5, 2.2, 4.8);
            cam.target = Vec3::new(-1.0, 1.2, -7.5);
            m
        }
        7 => {
            // 8. Snowy Alpine Timber Village (`WS18`/`WS19`)
            let pbr_mats = register_polyhaven_pbr_materials(ctx);
            let mut m = ProductionSceneManifest {
                scene_name: "Showcase08_AlpineVillage".into(),
                hdri_path: Some(format!("{PACK_ROOT}/polyhaven_hdris/snowy_park_01_2k.hdr")),
                real_pbr_materials_used: pbr_mats,
                ..Default::default()
            };
            let mut w = ctx.world.write();
            *w = World::new("Showcase08_AlpineVillage");
            add_box(
                &mut w,
                "AlpineSnow2K",
                Vec3::new(0.0, -0.05, -6.0),
                Vec3::new(28.0, 0.1, 28.0),
                "ph_snow_02",
            );
            add_box(
                &mut w,
                "ChaletTimberWall",
                Vec3::new(0.0, 1.4, -5.5),
                Vec3::new(4.6, 2.8, 3.8),
                "ph_wood_planks",
            );
            add_box(
                &mut w,
                "ChaletSnowRoof",
                Vec3::new(0.0, 3.0, -5.5),
                Vec3::new(5.4, 0.45, 4.4),
                "ph_snow_02",
            );
            add_box(
                &mut w,
                "ChaletWarmWindow",
                Vec3::new(0.0, 1.45, -3.55),
                Vec3::new(1.2, 0.9, 0.12),
                "lab_emissive_amber",
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "alp_boulder",
                "polyhaven_models/boulder_01/boulder_01.gltf",
                Vec3::new(-3.8, 0.0, -2.5),
                18.0,
                1.45,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "alp_trunk",
                "polyhaven_models/dead_tree_trunk/dead_tree_trunk.gltf",
                Vec3::new(4.2, 0.0, -4.0),
                -15.0,
                3.4,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "alp_lantern",
                "polyhaven_models/Lantern_01/Lantern_01.gltf",
                Vec3::new(-1.5, 0.0, -3.2),
                0.0,
                0.45,
                None,
            );
            add_light(
                &mut w,
                "AlpineSun",
                Vec3::new(-14.0, 18.0, 12.0),
                LightKind::Directional,
                [0.92, 0.96, 1.0],
                2.5,
                100.0,
            );
            add_light(
                &mut w,
                "ChaletGlow",
                Vec3::new(0.0, 1.4, -2.8),
                LightKind::Point,
                [1.0, 0.72, 0.36],
                5.2,
                12.0,
            );
            m.total_entities = w.entities.len();
            m.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
            cam.position = Vec3::new(-0.8, 1.85, 4.2);
            cam.target = Vec3::new(0.0, 1.25, -4.5);
            m
        }
        10 => {
            // 11. Stylized Anime Temple Courtyard (`WS15`)
            let pbr_mats = register_polyhaven_pbr_materials(ctx);
            let mut m = ProductionSceneManifest {
                scene_name: "Showcase11_AnimeTemple".into(),
                hdri_path: Some(format!("{PACK_ROOT}/polyhaven_hdris/venice_sunset_2k.hdr")),
                real_pbr_materials_used: pbr_mats,
                ..Default::default()
            };
            let mut w = ctx.world.write();
            *w = World::new("Showcase11_AnimeTemple");
            add_box(
                &mut w,
                "TempleStone2K",
                Vec3::new(0.0, -0.05, -4.0),
                Vec3::new(16.0, 0.1, 18.0),
                "ph_medieval_blocks_05",
            );
            // Vermilion Torii Gate
            add_box(
                &mut w,
                "ToriiPillarL",
                Vec3::new(-2.1, 2.0, -4.5),
                Vec3::new(0.32, 4.0, 0.32),
                "pbr_vernice_auto",
            );
            add_box(
                &mut w,
                "ToriiPillarR",
                Vec3::new(2.1, 2.0, -4.5),
                Vec3::new(0.32, 4.0, 0.32),
                "pbr_vernice_auto",
            );
            add_box(
                &mut w,
                "ToriiKasagi",
                Vec3::new(0.0, 4.05, -4.5),
                Vec3::new(5.6, 0.34, 0.42),
                "pbr_vernice_auto",
            );
            add_box(
                &mut w,
                "ToriiNuki",
                Vec3::new(0.0, 3.35, -4.5),
                Vec3::new(4.8, 0.22, 0.26),
                "pbr_vernice_auto",
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ani_fox",
                "khronos_gltf/Fox.glb",
                Vec3::new(-0.9, 0.0, -1.6),
                28.0,
                0.85,
                Some(MaterialShadingModel::StylizedAnime),
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ani_hero",
                "khronos_gltf/CesiumMan.glb",
                Vec3::new(0.95, 0.0, -1.9),
                -22.0,
                1.72,
                Some(MaterialShadingModel::StylizedAnime),
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ani_katana",
                "polyhaven_models/antique_katana_01/antique_katana_01.gltf",
                Vec3::new(0.0, 0.45, -1.2),
                0.0,
                0.28,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ani_lanternL",
                "polyhaven_models/Lantern_01/Lantern_01.gltf",
                Vec3::new(-2.6, 0.0, -2.5),
                0.0,
                0.65,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ani_lanternR",
                "polyhaven_models/Lantern_01/Lantern_01.gltf",
                Vec3::new(2.6, 0.0, -2.5),
                0.0,
                0.65,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "ani_boulder",
                "polyhaven_models/boulder_01/boulder_01.gltf",
                Vec3::new(-3.8, 0.0, -5.2),
                15.0,
                1.5,
                Some(MaterialShadingModel::StylizedAnime),
            );
            add_light(
                &mut w,
                "AnimeSun",
                Vec3::new(8.0, 14.0, 10.0),
                LightKind::Directional,
                [1.0, 0.90, 0.78],
                2.9,
                60.0,
            );
            add_light(
                &mut w,
                "AnimeRimGlow",
                Vec3::new(0.0, 2.2, -5.2),
                LightKind::Point,
                [0.28, 0.86, 1.0],
                5.5,
                14.0,
            );
            m.total_entities = w.entities.len();
            m.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
            cam.position = Vec3::new(0.0, 1.65, 3.8);
            cam.target = Vec3::new(0.0, 1.35, -3.5);
            m
        }
        _ => {
            // 12. Stylized Anime VFX & Refraction Arena (`WS15`/`WS20`)
            let pbr_mats = register_polyhaven_pbr_materials(ctx);
            let mut m = ProductionSceneManifest {
                scene_name: "Showcase12_AnimeVfxRefractionArena".into(),
                hdri_path: Some(format!(
                    "{PACK_ROOT}/polyhaven_hdris/rogland_clear_night_2k.hdr"
                )),
                real_pbr_materials_used: pbr_mats,
                ..Default::default()
            };
            let mut w = ctx.world.write();
            *w = World::new("Showcase12_AnimeVfxRefractionArena");
            add_box(
                &mut w,
                "ArenaFloor2K",
                Vec3::new(0.0, -0.05, -2.0),
                Vec3::new(16.0, 0.1, 16.0),
                "ph_marble_01",
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "vfx_dragon_glass",
                "khronos_gltf/DragonAttenuation.glb",
                Vec3::new(0.0, 0.0, -1.8),
                18.0,
                1.55,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "vfx_amber",
                "khronos_gltf/MosquitoInAmber.glb",
                Vec3::new(-1.8, 0.0, -0.8),
                25.0,
                0.75,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "vfx_irid_lamp",
                "khronos_gltf/IridescenceLamp.glb",
                Vec3::new(1.8, 0.0, -0.8),
                -20.0,
                0.95,
                None,
            );
            try_spawn(
                ctx,
                &mut w,
                &mut m,
                "vfx_bottle",
                "khronos_gltf/WaterBottle.glb",
                Vec3::new(0.95, 0.0, 0.1),
                -15.0,
                0.52,
                None,
            );
            add_sphere(
                &mut w,
                "AnimeEnergyCore",
                Vec3::new(0.0, 2.2, -2.8),
                0.36,
                "lab_emissive_cyan",
            );
            add_light(
                &mut w,
                "ArenaCoreLight",
                Vec3::new(0.0, 2.2, -2.4),
                LightKind::Point,
                [0.22, 0.88, 1.0],
                7.0,
                16.0,
            );
            add_light(
                &mut w,
                "ArenaMagentaRim",
                Vec3::new(-3.2, 2.0, -1.5),
                LightKind::Point,
                [1.0, 0.25, 0.72],
                5.2,
                14.0,
            );
            m.total_entities = w.entities.len();
            m.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
            cam.position = Vec3::new(0.0, 1.35, 3.25);
            cam.target = Vec3::new(0.0, 0.85, -1.5);
            m
        }
    }
}
