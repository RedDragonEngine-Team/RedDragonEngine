//! Mandato 33 Fase C (WS05, WS21): 5 Curated Real-Asset Vertical Slices & Real 3D Model
//! Thumbnail Generator using User Local 3D Assets (`--user-assets-dir`) + CC0 Poly Haven/Khronos Pack.
//!
//! Strictly read-only on `user_assets_dir` — never hardcodes user filesystem paths and never
//! modifies, moves, or overwrites original user files.

use crate::production_slices::{
    register_polyhaven_pbr_materials, spawn_real_gltf_asset, ImportedModelStats,
    ProductionSceneManifest, PACK_ROOT,
};
use engine_assets::import_manager::AssetDirectoryInventory;
use engine_core::material::{Material, MaterialShadingModel, PhysicalSurfaceType};
use engine_core::world::{Entity, LightComponent, LightKind, World};
use engine_core::EngineContext;
use engine_gameplay::camera::Camera;
use glam::{Quat, Vec3};
use std::path::{Path, PathBuf};

fn spawn_box(w: &mut World, name: &str, mesh: &str, mat: &str, pos: Vec3, rot: Quat, scale: Vec3) {
    let mut e = Entity::new(name).with_mesh(mesh, mat);
    e.transform.position = pos;
    e.transform.rotation = rot;
    e.transform.scale = scale;
    w.spawn(e);
}

fn add_light(
    w: &mut World,
    name: &str,
    pos: Vec3,
    rot: Quat,
    kind: LightKind,
    color: [f32; 3],
    intensity: f32,
    radius: f32,
    cast_shadows: bool,
) {
    let mut e = Entity::new(name);
    e.transform.position = pos;
    e.transform.rotation = rot;
    e.light = Some(LightComponent {
        kind,
        color,
        intensity,
        radius,
        cast_shadows,
        inner_cone_deg: 24.0,
        outer_cone_deg: 46.0,
        source_radius: 0.25,
        ..Default::default()
    });
    w.spawn(e);
}

fn ensure_base_meshes_and_calibration(ctx: &EngineContext) {
    let mut mats = ctx.materials.write();
    let mut gray = Material::preset("m33_calib_gray18", PhysicalSurfaceType::Concrete);
    gray.base_color = [0.18, 0.18, 0.18, 1.0];
    gray.linear_color_factors = true;
    gray.metallic = 0.0;
    gray.roughness = 0.72;
    mats.insert(gray);

    let mut chrome = Material::preset("m33_calib_chrome", PhysicalSurfaceType::Iron);
    chrome.base_color = [0.95, 0.96, 0.98, 1.0];
    chrome.linear_color_factors = true;
    chrome.metallic = 1.0;
    chrome.roughness = 0.04;
    mats.insert(chrome);

    let mut glass = Material::preset("m33_clear_glass", PhysicalSurfaceType::Glass);
    glass.base_color = [0.92, 0.97, 1.0, 1.0];
    glass.linear_color_factors = true;
    glass.metallic = 0.0;
    glass.roughness = 0.03;
    glass.pbr_ext.transmission = 0.94;
    glass.pbr_ext.ior = 1.52;
    mats.insert(glass);

    let mut water = Material::preset("m33_forest_stream_water", PhysicalSurfaceType::Water);
    water.base_color = [0.10, 0.30, 0.34, 1.0];
    water.linear_color_factors = true;
    water.metallic = 0.0;
    water.roughness = 0.06;
    water.pbr_ext.transmission = 0.72;
    water.pbr_ext.ior = 1.333;
    mats.insert(water);

    let mut studio_wall = Material::preset("m33_studio_cyclorama", PhysicalSurfaceType::Concrete);
    studio_wall.base_color = [0.16, 0.18, 0.22, 1.0];
    studio_wall.linear_color_factors = true;
    studio_wall.metallic = 0.0;
    studio_wall.roughness = 0.85;
    mats.insert(studio_wall);
}

/// Resolves a user `.glb` file by filename inside `user_assets_dir`, or finds an extracted
/// `.glb` inside `Saved/DDC/user_zip_extract/` for zip-packaged assets like `hospital_waiting_bench_glb.zip`.
pub fn resolve_user_glb(user_assets_dir: &Path, file_name: &str) -> Option<PathBuf> {
    let direct = user_assets_dir.join(file_name);
    if direct.is_file() {
        return Some(direct);
    }
    let extract_root = Path::new("Saved/DDC/user_zip_extract");
    if extract_root.is_dir() {
        let mut stack = vec![extract_root.to_path_buf()];
        let target_lower = file_name.to_lowercase();
        while let Some(dir) = stack.pop() {
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for entry in rd.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if name.to_lowercase() == target_lower {
                            return Some(p);
                        }
                    }
                }
            }
        }
    }
    None
}

fn try_spawn(
    ctx: &EngineContext,
    w: &mut World,
    manifest: &mut ProductionSceneManifest,
    asset_id: &str,
    path: Option<PathBuf>,
    pos: Vec3,
    yaw_deg: f32,
    target_height_m: f32,
    shading: Option<MaterialShadingModel>,
) {
    let Some(p) = path else {
        return;
    };
    if !p.is_file() {
        return;
    }
    match spawn_real_gltf_asset(ctx, w, asset_id, &p, pos, yaw_deg, target_height_m, shading) {
        Ok(st) => {
            manifest.total_source_triangles += st.triangles;
            manifest.imported_models.push(st);
        }
        Err(e) => {
            manifest.imported_models.push(ImportedModelStats {
                asset_id: asset_id.to_string(),
                path: p.display().to_string(),
                warnings: vec![format!("import failed: {e}")],
                ..Default::default()
            });
        }
    }
}

fn finalize_manifest(w: &World, manifest: &mut ProductionSceneManifest) {
    manifest.total_entities = w.entities.len();
    manifest.total_lights = w.entities.values().filter(|e| e.light.is_some()).count();
}

/// Slice 1: Urban Realistic Environment (User Hospital Bench + Khronos Truck/Car + Poly Haven Brick/Cobblestone)
pub fn build_slice_01_urban_realistic(
    ctx: &EngineContext,
    user_assets_dir: &Path,
    cam: &mut Camera,
) -> ProductionSceneManifest {
    let mut manifest = ProductionSceneManifest {
        scene_name: "01_urban_realistic".to_string(),
        hdri_path: Some(format!(
            "{PACK_ROOT}/polyhaven_hdris/kloofendal_48d_partly_cloudy_puresky_2k.hdr"
        )),
        ..Default::default()
    };
    ensure_base_meshes_and_calibration(ctx);
    manifest.real_pbr_materials_used = register_polyhaven_pbr_materials(ctx);

    let mut w = World::new("M33_Slice01_UrbanRealistic");
    spawn_box(
        &mut w,
        "AsphaltRoad",
        "cube",
        "ph_asphalt_wet",
        Vec3::new(0.0, -0.05, 0.0),
        Quat::IDENTITY,
        Vec3::new(22.0, 0.1, 8.0),
    );
    spawn_box(
        &mut w,
        "SidewalkNorth",
        "cube",
        "ph_cobblestone_floor_05",
        Vec3::new(0.0, 0.04, -5.8),
        Quat::IDENTITY,
        Vec3::new(22.0, 0.18, 4.0),
    );
    spawn_box(
        &mut w,
        "SidewalkSouth",
        "cube",
        "ph_cobblestone_floor_05",
        Vec3::new(0.0, 0.04, 5.8),
        Quat::IDENTITY,
        Vec3::new(22.0, 0.18, 4.0),
    );
    spawn_box(
        &mut w,
        "FacadeLeft",
        "cube",
        "ph_red_brick",
        Vec3::new(-4.8, 3.4, -7.8),
        Quat::IDENTITY,
        Vec3::new(7.5, 6.8, 0.6),
    );
    spawn_box(
        &mut w,
        "FacadeRight",
        "cube",
        "ph_painted_plaster_wall",
        Vec3::new(3.8, 3.6, -7.8),
        Quat::IDENTITY,
        Vec3::new(8.0, 7.2, 0.6),
    );
    spawn_box(
        &mut w,
        "FacadeEnd",
        "cube",
        "ph_plastered_wall",
        Vec3::new(-10.2, 3.2, -1.0),
        Quat::IDENTITY,
        Vec3::new(0.6, 6.4, 15.0),
    );

    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_urban_bench",
        resolve_user_glb(user_assets_dir, "Hospital_Waiting_Bench.glb"),
        Vec3::new(-1.8, 0.13, -4.8),
        18.0,
        0.85,
        None,
    );
    let khronos = PathBuf::from(PACK_ROOT).join("khronos_gltf");
    let ph = PathBuf::from(PACK_ROOT).join("polyhaven_models");
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_urban_truck",
        Some(khronos.join("CesiumMilkTruck.glb")),
        Vec3::new(2.4, 0.0, -0.8),
        -155.0,
        2.35,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_urban_car",
        Some(khronos.join("ToyCar.glb")),
        Vec3::new(-2.8, 0.0, 1.1),
        24.0,
        1.35,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_urban_lantern",
        Some(ph.join("Lantern_01/Lantern_01.gltf")),
        Vec3::new(-3.8, 0.13, -4.2),
        10.0,
        1.2,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_urban_plant",
        Some(ph.join("anthurium_botany_01/anthurium_botany_01.gltf")),
        Vec3::new(0.6, 0.13, -5.0),
        0.0,
        0.95,
        None,
    );

    add_light(
        &mut w,
        "Sun",
        Vec3::new(10.0, 14.0, 9.0),
        Quat::from_euler(glam::EulerRot::YXZ, -0.65, -0.58, 0.0),
        LightKind::Directional,
        [1.0, 0.94, 0.84],
        4.4,
        80.0,
        true,
    );
    add_light(
        &mut w,
        "StreetLampFill",
        Vec3::new(-3.4, 2.8, -3.8),
        Quat::IDENTITY,
        LightKind::Point,
        [1.0, 0.78, 0.52],
        14.0,
        12.0,
        false,
    );
    add_light(
        &mut w,
        "SkyBounce",
        Vec3::new(2.5, 5.0, 4.5),
        Quat::IDENTITY,
        LightKind::Point,
        [0.68, 0.82, 1.0],
        10.0,
        20.0,
        false,
    );

    finalize_manifest(&w, &mut manifest);
    *ctx.world.write() = w;
    cam.position = Vec3::new(-4.8, 1.9, 5.2);
    cam.target = Vec3::new(0.2, 1.05, -2.0);
    manifest
}

/// Slice 2: Furnished Apartment (Poly Haven Furniture + User Custom Sneakers + Glass Refraction)
pub fn build_slice_02_furnished_apartment(
    ctx: &EngineContext,
    user_assets_dir: &Path,
    cam: &mut Camera,
) -> ProductionSceneManifest {
    let mut manifest = ProductionSceneManifest {
        scene_name: "02_furnished_apartment".to_string(),
        hdri_path: Some(format!(
            "{PACK_ROOT}/polyhaven_hdris/modern_buildings_2_2k.hdr"
        )),
        ..Default::default()
    };
    ensure_base_meshes_and_calibration(ctx);
    manifest.real_pbr_materials_used = register_polyhaven_pbr_materials(ctx);

    let mut w = World::new("M33_Slice02_FurnishedApartment");
    spawn_box(
        &mut w,
        "WoodFloor",
        "cube",
        "ph_wood_floor",
        Vec3::new(0.0, -0.05, 0.0),
        Quat::IDENTITY,
        Vec3::new(8.4, 0.1, 7.6),
    );
    spawn_box(
        &mut w,
        "Ceiling",
        "cube",
        "ph_plastered_wall",
        Vec3::new(0.0, 3.35, 0.0),
        Quat::IDENTITY,
        Vec3::new(8.4, 0.1, 7.6),
    );
    spawn_box(
        &mut w,
        "BackWall",
        "cube",
        "ph_painted_plaster_wall",
        Vec3::new(0.0, 1.65, -3.7),
        Quat::IDENTITY,
        Vec3::new(8.4, 3.4, 0.16),
    );
    spawn_box(
        &mut w,
        "LeftWall",
        "cube",
        "ph_plastered_wall",
        Vec3::new(-4.1, 1.65, 0.0),
        Quat::IDENTITY,
        Vec3::new(0.16, 3.4, 7.6),
    );
    spawn_box(
        &mut w,
        "RightWall",
        "cube",
        "ph_red_brick",
        Vec3::new(4.1, 1.65, 0.0),
        Quat::IDENTITY,
        Vec3::new(0.16, 3.4, 7.6),
    );
    spawn_box(
        &mut w,
        "GlassOrb",
        "sphere",
        "m33_clear_glass",
        Vec3::new(0.28, 0.62, 0.25),
        Quat::IDENTITY,
        Vec3::splat(0.24),
    );

    let ph = PathBuf::from(PACK_ROOT).join("polyhaven_models");
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_apt_sofa",
        Some(ph.join("Sofa_01/Sofa_01.gltf")),
        Vec3::new(0.0, 0.0, -2.35),
        0.0,
        0.92,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_apt_armchair",
        Some(ph.join("ArmChair_01/ArmChair_01.gltf")),
        Vec3::new(-2.15, 0.0, -1.1),
        36.0,
        0.90,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_apt_coffee_table",
        Some(ph.join("CoffeeTable_01/CoffeeTable_01.gltf")),
        Vec3::new(0.0, 0.0, 0.25),
        0.0,
        0.48,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_apt_console",
        Some(ph.join("ClassicConsole_01/ClassicConsole_01.gltf")),
        Vec3::new(2.35, 0.0, -1.8),
        -32.0,
        0.85,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_apt_plant",
        Some(ph.join("anthurium_botany_01/anthurium_botany_01.gltf")),
        Vec3::new(-3.0, 0.0, -2.6),
        0.0,
        1.15,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_apt_lantern",
        Some(ph.join("Lantern_01/Lantern_01.gltf")),
        Vec3::new(-0.35, 0.48, 0.22),
        18.0,
        0.34,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_apt_sneakers",
        resolve_user_glb(user_assets_dir, "sm_custom_sneakers_lod0.glb"),
        Vec3::new(-0.85, 0.0, 1.05),
        35.0,
        0.22,
        None,
    );

    add_light(
        &mut w,
        "WindowSun",
        Vec3::new(-3.2, 2.5, 2.2),
        Quat::from_euler(glam::EulerRot::YXZ, 0.55, -0.45, 0.0),
        LightKind::Directional,
        [1.0, 0.95, 0.88],
        3.4,
        30.0,
        true,
    );
    add_light(
        &mut w,
        "WarmPendant",
        Vec3::new(0.0, 2.8, -0.6),
        Quat::IDENTITY,
        LightKind::Point,
        [1.0, 0.84, 0.64],
        16.0,
        12.0,
        true,
    );
    add_light(
        &mut w,
        "CornerAccent",
        Vec3::new(2.8, 2.1, -2.5),
        Quat::IDENTITY,
        LightKind::Point,
        [0.82, 0.90, 1.0],
        9.0,
        10.0,
        false,
    );

    finalize_manifest(&w, &mut manifest);
    *ctx.world.write() = w;
    cam.position = Vec3::new(0.45, 1.42, 3.15);
    cam.target = Vec3::new(-0.15, 0.78, -1.2);
    manifest
}

/// Slice 3: Automotive & Sci-Fi Showroom (User Sci-Fi Turret + User AK47 + Khronos ClearCoat ToyCar & DamagedHelmet)
pub fn build_slice_03_automotive_scifi_showroom(
    ctx: &EngineContext,
    user_assets_dir: &Path,
    cam: &mut Camera,
) -> ProductionSceneManifest {
    let mut manifest = ProductionSceneManifest {
        scene_name: "03_automotive_scifi_showroom".to_string(),
        hdri_path: Some(format!(
            "{PACK_ROOT}/polyhaven_hdris/studio_small_08_2k.hdr"
        )),
        ..Default::default()
    };
    ensure_base_meshes_and_calibration(ctx);
    manifest.real_pbr_materials_used = register_polyhaven_pbr_materials(ctx);

    let mut w = World::new("M33_Slice03_AutomotiveSciFiShowroom");
    spawn_box(
        &mut w,
        "MarbleFloor",
        "cube",
        "ph_marble_01",
        Vec3::new(0.0, -0.05, 0.0),
        Quat::IDENTITY,
        Vec3::new(14.0, 0.1, 12.0),
    );
    spawn_box(
        &mut w,
        "ShowroomWall",
        "cube",
        "ph_concrete_floor_02",
        Vec3::new(0.0, 2.6, -4.8),
        Quat::IDENTITY,
        Vec3::new(14.0, 5.2, 0.2),
    );
    spawn_box(
        &mut w,
        "WeaponPedestal",
        "cube",
        "ph_metal_plate",
        Vec3::new(-2.15, 0.42, 0.6),
        Quat::IDENTITY,
        Vec3::new(1.3, 0.84, 0.65),
    );
    spawn_box(
        &mut w,
        "CalibGray",
        "sphere",
        "m33_calib_gray18",
        Vec3::new(2.9, 0.28, 1.3),
        Quat::IDENTITY,
        Vec3::splat(0.56),
    );
    spawn_box(
        &mut w,
        "CalibChrome",
        "sphere",
        "m33_calib_chrome",
        Vec3::new(3.55, 0.28, 1.3),
        Quat::IDENTITY,
        Vec3::splat(0.56),
    );

    let khronos = PathBuf::from(PACK_ROOT).join("khronos_gltf");
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_show_toycar",
        Some(khronos.join("ToyCar.glb")),
        Vec3::new(0.0, 0.0, 0.4),
        -34.0,
        1.38,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_show_helmet",
        Some(khronos.join("DamagedHelmet.glb")),
        Vec3::new(2.3, 0.85, -1.2),
        -22.0,
        0.68,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_show_turret",
        resolve_user_glb(user_assets_dir, "sci_fi_turret.glb"),
        Vec3::new(2.1, 0.0, -1.8),
        -38.0,
        2.05,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_show_ak47",
        resolve_user_glb(user_assets_dir, "ak47fbx.glb"),
        Vec3::new(-2.15, 0.86, 0.6),
        12.0,
        0.36,
        None,
    );

    add_light(
        &mut w,
        "SoftboxKey",
        Vec3::new(-2.8, 4.2, 3.6),
        Quat::from_euler(glam::EulerRot::YXZ, 0.45, -0.72, 0.0),
        LightKind::Directional,
        [1.0, 0.98, 0.95],
        3.6,
        40.0,
        true,
    );
    add_light(
        &mut w,
        "RimCool",
        Vec3::new(3.4, 3.2, -3.0),
        Quat::IDENTITY,
        LightKind::Point,
        [0.68, 0.84, 1.0],
        24.0,
        18.0,
        false,
    );
    add_light(
        &mut w,
        "WarmFill",
        Vec3::new(-3.2, 2.4, 2.2),
        Quat::IDENTITY,
        LightKind::Point,
        [1.0, 0.88, 0.74],
        16.0,
        14.0,
        false,
    );

    finalize_manifest(&w, &mut manifest);
    *ctx.world.write() = w;
    cam.position = Vec3::new(-1.8, 1.65, 4.6);
    cam.target = Vec3::new(0.25, 0.85, -0.35);
    manifest
}

/// Slice 4: Natural Forest & Cottage (User 859K-tri Wooden Cottage + User 71K-tri Beech Tree + Poly Haven Rocks + Water)
pub fn build_slice_04_forest_cottage_nature(
    ctx: &EngineContext,
    user_assets_dir: &Path,
    cam: &mut Camera,
) -> ProductionSceneManifest {
    let mut manifest = ProductionSceneManifest {
        scene_name: "04_forest_cottage_nature".to_string(),
        hdri_path: Some(format!("{PACK_ROOT}/polyhaven_hdris/spruit_sunrise_2k.hdr")),
        ..Default::default()
    };
    ensure_base_meshes_and_calibration(ctx);
    manifest.real_pbr_materials_used = register_polyhaven_pbr_materials(ctx);

    let mut w = World::new("M33_Slice04_ForestCottageNature");
    spawn_box(
        &mut w,
        "ForestGround",
        "cube",
        "ph_forest_ground_04",
        Vec3::new(0.0, -0.1, 0.0),
        Quat::IDENTITY,
        Vec3::new(36.0, 0.2, 36.0),
    );
    spawn_box(
        &mut w,
        "ForestStream",
        "cube",
        "m33_forest_stream_water",
        Vec3::new(0.0, 0.015, 5.2),
        Quat::IDENTITY,
        Vec3::new(26.0, 0.03, 3.2),
    );

    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_nature_cottage",
        resolve_user_glb(
            user_assets_dir,
            "realistic_wooden_cottage_garden_house_3d_model.glb",
        ),
        Vec3::new(-1.2, 0.0, -3.5),
        14.0,
        4.4,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_nature_beech_tree",
        resolve_user_glb(user_assets_dir, "Realistic Beech Tree 3D Vegetation.glb"),
        Vec3::new(5.4, 0.0, -2.4),
        -25.0,
        8.2,
        None,
    );
    let ph = PathBuf::from(PACK_ROOT).join("polyhaven_models");
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_nature_rock1",
        Some(ph.join("boulder_01/boulder_01.gltf")),
        Vec3::new(-4.4, 0.0, 2.9),
        20.0,
        1.15,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_nature_rock2",
        Some(ph.join("coast_rocks_01/coast_rocks_01.gltf")),
        Vec3::new(3.6, 0.0, 3.1),
        -42.0,
        0.92,
        None,
    );

    add_light(
        &mut w,
        "GoldenSun",
        Vec3::new(14.0, 11.0, 12.0),
        Quat::from_euler(glam::EulerRot::YXZ, -0.78, -0.44, 0.0),
        LightKind::Directional,
        [1.0, 0.89, 0.74],
        4.8,
        120.0,
        true,
    );
    add_light(
        &mut w,
        "CottagePorchWarm",
        Vec3::new(-1.0, 2.2, -0.5),
        Quat::IDENTITY,
        LightKind::Point,
        [1.0, 0.76, 0.44],
        18.0,
        14.0,
        false,
    );

    finalize_manifest(&w, &mut manifest);
    *ctx.world.write() = w;
    cam.position = Vec3::new(0.8, 2.5, 11.2);
    cam.target = Vec3::new(0.6, 2.1, -2.5);
    manifest
}

/// Slice 5: Character & Hero Studio (User Realistic Man + User Cyborg w/ Thermal Katana + User Ancient Hero + Calibration Spheres)
pub fn build_slice_05_character_hero_studio(
    ctx: &EngineContext,
    user_assets_dir: &Path,
    cam: &mut Camera,
) -> ProductionSceneManifest {
    let mut manifest = ProductionSceneManifest {
        scene_name: "05_character_hero_studio".to_string(),
        hdri_path: Some(format!(
            "{PACK_ROOT}/polyhaven_hdris/studio_small_09_2k.hdr"
        )),
        ..Default::default()
    };
    ensure_base_meshes_and_calibration(ctx);
    manifest.real_pbr_materials_used = register_polyhaven_pbr_materials(ctx);

    let mut w = World::new("M33_Slice05_CharacterHeroStudio");
    spawn_box(
        &mut w,
        "StudioFloor",
        "cube",
        "ph_concrete_floor_02",
        Vec3::new(0.0, -0.05, 0.0),
        Quat::IDENTITY,
        Vec3::new(12.0, 0.1, 10.0),
    );
    spawn_box(
        &mut w,
        "CycloramaWall",
        "cube",
        "m33_studio_cyclorama",
        Vec3::new(0.0, 2.6, -3.2),
        Quat::IDENTITY,
        Vec3::new(12.0, 5.2, 0.2),
    );
    spawn_box(
        &mut w,
        "CalibGray",
        "sphere",
        "m33_calib_gray18",
        Vec3::new(-2.1, 0.20, 1.35),
        Quat::IDENTITY,
        Vec3::splat(0.40),
    );
    spawn_box(
        &mut w,
        "CalibChrome",
        "sphere",
        "m33_calib_chrome",
        Vec3::new(2.1, 0.20, 1.35),
        Quat::IDENTITY,
        Vec3::splat(0.40),
    );

    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_char_realistic_man",
        resolve_user_glb(
            user_assets_dir,
            "realistic_man_base_mesh_rigged_and_ready_free.glb",
        ),
        Vec3::new(-1.35, 0.0, 0.0),
        16.0,
        1.82,
        Some(MaterialShadingModel::Subsurface),
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_char_cyborg_katana",
        resolve_user_glb(user_assets_dir, "cyborg_with_thermal_katana.glb"),
        Vec3::new(0.0, 0.0, -0.25),
        0.0,
        1.92,
        None,
    );
    try_spawn(
        ctx,
        &mut w,
        &mut manifest,
        "m33_char_ancient_hero",
        resolve_user_glb(user_assets_dir, "free_game_character_ancient.glb"),
        Vec3::new(1.45, 0.0, 0.05),
        -18.0,
        1.85,
        None,
    );
    // `free_game_character_ancient.glb` was authored Z-up in Blender without node root_transform;
    // stand its sub-meshes upright (+90 deg around X) and scale cleanly to ~1.85m height.
    for e in w.entities.values_mut() {
        if e.name.starts_with("m33_char_ancient_hero") {
            e.transform.rotation = Quat::from_rotation_y(-18.0_f32.to_radians())
                * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
            e.transform.scale = Vec3::splat(0.62);
            e.transform.position = Vec3::new(1.45, 0.02, 0.05);
        }
    }

    add_light(
        &mut w,
        "StudioKey",
        Vec3::new(2.6, 3.0, 3.2),
        Quat::from_euler(glam::EulerRot::YXZ, -0.58, -0.52, 0.0),
        LightKind::Directional,
        [1.0, 0.96, 0.91],
        3.8,
        30.0,
        true,
    );
    add_light(
        &mut w,
        "CoolFill",
        Vec3::new(-3.2, 2.0, 2.4),
        Quat::IDENTITY,
        LightKind::Point,
        [0.70, 0.84, 1.0],
        14.0,
        14.0,
        false,
    );
    add_light(
        &mut w,
        "WarmRim",
        Vec3::new(0.2, 2.6, -2.4),
        Quat::IDENTITY,
        LightKind::Point,
        [1.0, 0.80, 0.56],
        22.0,
        12.0,
        false,
    );

    finalize_manifest(&w, &mut manifest);
    *ctx.world.write() = w;
    cam.position = Vec3::new(0.0, 1.38, 3.85);
    cam.target = Vec3::new(0.0, 1.05, -0.1);
    manifest
}

/// Mandato 33 WS05: Builds an isolated neutral turntable studio scene for a single real 3D model
/// so the GPU can render a genuine `256x256` thumbnail PNG into `Saved/DDC/thumbnails/<slug>_<hash12>.png`.
pub fn build_single_model_thumbnail_scene(
    ctx: &EngineContext,
    asset_id: &str,
    model_path: &Path,
    cam: &mut Camera,
) -> anyhow::Result<ImportedModelStats> {
    ensure_base_meshes_and_calibration(ctx);
    let mut w = World::new("M33_ThumbStudio");
    spawn_box(
        &mut w,
        "ThumbFloor",
        "cube",
        "m33_studio_cyclorama",
        Vec3::new(0.0, -0.05, 0.0),
        Quat::IDENTITY,
        Vec3::new(6.0, 0.1, 6.0),
    );
    let stats = spawn_real_gltf_asset(
        ctx,
        &mut w,
        asset_id,
        model_path,
        Vec3::ZERO,
        22.0,
        1.6,
        None,
    )?;
    add_light(
        &mut w,
        "ThumbKey",
        Vec3::new(2.2, 3.2, 2.8),
        Quat::from_euler(glam::EulerRot::YXZ, -0.5, -0.6, 0.0),
        LightKind::Directional,
        [1.0, 0.97, 0.93],
        4.0,
        20.0,
        true,
    );
    add_light(
        &mut w,
        "ThumbRim",
        Vec3::new(-2.0, 2.0, -2.0),
        Quat::IDENTITY,
        LightKind::Point,
        [0.72, 0.86, 1.0],
        14.0,
        12.0,
        false,
    );
    *ctx.world.write() = w;
    cam.position = Vec3::new(0.0, 1.15, 2.65);
    cam.target = Vec3::new(0.0, 0.78, 0.0);
    Ok(stats)
}

/// Helper returning `(slug, thumb_filename, resolved_glb_path)` for all valid user assets in `inventory`.
pub fn collect_thumbnail_targets(
    user_assets_dir: &Path,
    inventory: &AssetDirectoryInventory,
) -> Vec<(String, String, PathBuf)> {
    let mut out = Vec::new();
    for asset in &inventory.assets {
        let stem = Path::new(&asset.file_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("asset");
        let slug: String = stem
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let slug = slug.trim_matches('_').to_string();
        let short_hash: String = asset.blake3_hash.chars().take(12).collect();
        let thumb_name = format!("{}_{}.png", slug, short_hash);
        let resolved = if asset.file_name.to_lowercase().ends_with(".zip") {
            asset
                .dependencies
                .iter()
                .find_map(|d| d.strip_prefix("extracted_cache:"))
                .map(PathBuf::from)
                .filter(|p| p.is_file())
        } else {
            resolve_user_glb(user_assets_dir, &asset.file_name)
        };
        if let Some(p) = resolved {
            out.push((slug, thumb_name, p));
        }
    }
    out
}
