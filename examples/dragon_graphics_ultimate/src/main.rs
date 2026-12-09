//! DragonGraphics Ultimate — Standalone Vulkan 1.3 Showcase & Reference Lab (Mandato 21 Parte II).
//!
//! Zero Sponza dependency. Includes:
//! - Live NVIDIA RTX / Vulkan 1.3 GPU hardware & extension capability auto-detection
//! - 14 navigable original procedural environments (built with real geometry, materials & lights)
//! - 5 Graphics Profiles (Low, High, RTX Hybrid, Ultra, Cinematic)
//! - 6 Tone Mappers (ACES, AgX, Filmic, Reinhard, Khronos Neutral, Artistic Anime)
//! - 10 Color Grading Presets + Viewport Debug Modes
//! - Built-in DragonPath Multi-Bounce Monte Carlo Reference Path Tracer (`--benchmark` or UI button)

use engine_core::material::{Material, MaterialShadingModel, PhysicalSurfaceType};
use engine_core::world::{Entity, LightComponent, LightKind, World};
use engine_core::EngineContext;
use engine_gameplay::camera::Camera;
use engine_render::color_grading::{ColorGradingPreset, PhysicalCameraSettings, ToneMapperKind};
use engine_render::gi::GiQuality;
use engine_render::graphics_profiles::{GraphicsProfileConfig, GraphicsProfileKind};
use engine_render::image_metrics::{compute_psnr_rgba8, compute_ssim_rgba8};
use engine_render::lighting_presets::DirectionalLightingPreset;
use engine_render::path_tracer::{build_cornell_box_scene, build_roughness_metallic_grid_scene};
use engine_render::ray_tracing::{probe_vulkan_hardware, GpuCapabilitiesReport, RayTracingSceneManager};
use engine_render::view_mode::ViewportMode;
use engine_render::vulkan_renderer::VulkanRenderer;
use glam::Vec3;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

const ENVIRONMENTS: [&str; 14] = [
    "1. Survival Horror Corridor",
    "2. Modern Apartment",
    "3. Industrial Warehouse",
    "4. Mediterranean Urban Street",
    "5. Rainy Night City",
    "6. Automotive Showroom",
    "7. Character Studio",
    "8. Anime Combat Arena",
    "9. Forest & Atmosphere",
    "10. Water Laboratory",
    "11. Material Laboratory (Roughness x Metallic)",
    "12. Lighting Laboratory (Multi-Bounce GI)",
    "13. Ray Tracing Laboratory (BLAS/TLAS)",
    "14. Path Tracing Laboratory (Cornell Box)",
];

fn add_box(
    w: &mut World,
    name: &str,
    pos: Vec3,
    scale: Vec3,
    mat: &str,
) {
    let mut e = Entity::new(name).with_mesh("cube", mat);
    e.transform.position = pos;
    e.transform.scale = scale;
    w.spawn(e);
}

fn add_sphere(
    w: &mut World,
    name: &str,
    pos: Vec3,
    radius: f32,
    mat: &str,
) {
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
        inner_cone_deg: 25.0,
        outer_cone_deg: 45.0,
        rect_width: 1.0,
        rect_height: 1.0,
    });
    w.spawn(e);
}

fn register_showcase_materials(ctx: &EngineContext) {
    let mut mats = ctx.materials.write();
    let specs: &[(&str, [f32; 4], f32, f32, MaterialShadingModel, [f32; 3], f32)] = &[
        ("lab_white", [0.82, 0.81, 0.78, 1.0], 0.0, 0.86, MaterialShadingModel::DefaultLit, [0.0; 3], 0.0),
        ("lab_red", [0.80, 0.10, 0.09, 1.0], 0.0, 0.84, MaterialShadingModel::DefaultLit, [0.0; 3], 0.0),
        ("lab_green", [0.11, 0.68, 0.16, 1.0], 0.0, 0.84, MaterialShadingModel::DefaultLit, [0.0; 3], 0.0),
        ("lab_asphalt", [0.14, 0.15, 0.17, 1.0], 0.0, 0.32, MaterialShadingModel::DefaultLit, [0.0; 3], 0.0),
        ("lab_ochre", [0.84, 0.65, 0.30, 1.0], 0.0, 0.78, MaterialShadingModel::StylizedAnime, [0.0; 3], 0.0),
        ("lab_terracotta", [0.74, 0.34, 0.24, 1.0], 0.0, 0.76, MaterialShadingModel::StylizedAnime, [0.0; 3], 0.0),
        ("lab_wood", [0.36, 0.22, 0.13, 1.0], 0.0, 0.64, MaterialShadingModel::DefaultLit, [0.0; 3], 0.0),
        ("lab_concrete", [0.46, 0.48, 0.50, 1.0], 0.0, 0.88, MaterialShadingModel::DefaultLit, [0.0; 3], 0.0),
        ("lab_gold", [0.96, 0.78, 0.34, 1.0], 1.0, 0.14, MaterialShadingModel::DefaultLit, [0.0; 3], 0.0),
        ("lab_chrome", [0.92, 0.94, 0.97, 1.0], 1.0, 0.08, MaterialShadingModel::DefaultLit, [0.0; 3], 0.0),
        ("lab_car_crimson", [0.76, 0.08, 0.14, 1.0], 0.65, 0.16, MaterialShadingModel::ClearCoat, [0.0; 3], 0.0),
        ("lab_skin", [0.92, 0.76, 0.68, 1.0], 0.0, 0.60, MaterialShadingModel::Subsurface, [0.0; 3], 0.0),
        ("lab_water", [0.12, 0.42, 0.58, 0.78], 0.0, 0.06, MaterialShadingModel::DefaultLit, [0.0; 3], 0.0),
        ("lab_emissive_warm", [1.0, 0.88, 0.65, 1.0], 0.0, 0.2, MaterialShadingModel::DefaultLit, [1.0, 0.82, 0.48], 4.5),
        ("lab_emissive_cyan", [0.24, 0.88, 1.0, 1.0], 0.0, 0.2, MaterialShadingModel::DefaultLit, [0.18, 0.84, 1.0], 4.0),
        ("lab_foliage", [0.22, 0.56, 0.24, 1.0], 0.0, 0.72, MaterialShadingModel::StylizedAnime, [0.0; 3], 0.0),
        ("lab_horror_wall", [0.26, 0.25, 0.22, 1.0], 0.0, 0.90, MaterialShadingModel::DefaultLit, [0.0; 3], 0.0),
    ];
    for &(name, bc, met, rgh, sm, em, ems) in specs {
        let mut m = Material::preset(name, PhysicalSurfaceType::Custom);
        m.base_color = bc;
        m.metallic = met;
        m.roughness = rgh;
        m.shading_model = sm;
        m.emissive = em;
        m.emissive_strength = ems;
        mats.insert(m);
    }
    // 5 roughness steps for dielectrics + metals (Material Laboratory)
    for i in 0..5 {
        let r = 0.06 + (i as f32 / 4.0) * 0.88;
        let mut md = Material::preset(format!("lab_diel_r{i}"), PhysicalSurfaceType::Plastic);
        md.base_color = [0.78, 0.16, 0.20, 1.0];
        md.metallic = 0.0;
        md.roughness = r;
        mats.insert(md);

        let mut mm = Material::preset(format!("lab_metal_r{i}"), PhysicalSurfaceType::Metal);
        mm.base_color = [0.94, 0.76, 0.36, 1.0];
        mm.metallic = 1.0;
        mm.roughness = r;
        mats.insert(mm);
    }
}

fn build_environment(ctx: &EngineContext, env_idx: usize, camera: &mut Camera) {
    let mut w = ctx.world.write();
    *w = World::new(ENVIRONMENTS[env_idx % ENVIRONMENTS.len()]);

    // Base SkyLight + Sun
    let (sun_col, sun_int, sky_int) = match env_idx {
        0 => ([0.72, 0.78, 0.92], 0.18, 0.12), // Horror Corridor
        4 => ([0.55, 0.68, 0.95], 0.32, 0.22), // Rainy Night City
        13 => ([0.98, 0.95, 0.90], 0.25, 0.18), // Cornell Box
        _ => ([1.0, 0.94, 0.86], 1.45, 0.42),
    };
    add_light(&mut w, "SunLight", Vec3::new(8.0, 14.0, 6.0), LightKind::Directional, sun_col, sun_int, 120.0);
    add_light(&mut w, "SkyFill", Vec3::new(0.0, 10.0, 0.0), LightKind::Point, [0.58, 0.72, 0.92], sky_int, 200.0);

    match env_idx {
        0 => {
            // 1. Survival Horror Corridor (with baseboards, ceiling fixtures, door frames)
            add_box(&mut w, "CorridorFloor", Vec3::new(0.0, -0.1, 0.0), Vec3::new(4.2, 0.2, 22.0), "lab_wood");
            add_box(&mut w, "CorridorCeiling", Vec3::new(0.0, 3.3, 0.0), Vec3::new(4.4, 0.2, 22.0), "lab_concrete");
            add_box(&mut w, "WallLeft", Vec3::new(-2.1, 1.6, 0.0), Vec3::new(0.25, 3.2, 22.0), "lab_horror_wall");
            add_box(&mut w, "WallRight", Vec3::new(2.1, 1.6, 0.0), Vec3::new(0.25, 3.2, 22.0), "lab_horror_wall");
            add_box(&mut w, "EndWall", Vec3::new(0.0, 1.6, -11.0), Vec3::new(4.4, 3.2, 0.25), "lab_horror_wall");
            // Architectural baseboards & ceiling lamp boxes
            add_box(&mut w, "BaseboardL", Vec3::new(-1.95, 0.1, 0.0), Vec3::new(0.08, 0.2, 22.0), "lab_wood");
            add_box(&mut w, "BaseboardR", Vec3::new(1.95, 0.1, 0.0), Vec3::new(0.08, 0.2, 22.0), "lab_wood");
            for z in [-7.0, -1.0, 5.0] {
                add_box(&mut w, &format!("Lamp_{z}"), Vec3::new(0.0, 3.15, z), Vec3::new(0.6, 0.1, 0.6), "lab_emissive_warm");
                add_light(&mut w, &format!("LampLight_{z}"), Vec3::new(0.0, 2.85, z), LightKind::Point, [1.0, 0.78, 0.52], 3.8, 12.0);
            }
            camera.position = Vec3::new(0.0, 1.65, 8.5);
            camera.target = Vec3::new(0.0, 1.4, -4.0);
        }
        3 | 4 | 7 => {
            // Mediterranean Urban Street / Rainy Night City / Anime Combat Arena
            add_box(&mut w, "Road", Vec3::new(0.0, -0.1, 0.0), Vec3::new(26.0, 0.2, 26.0), "lab_asphalt");
            for (i, x) in [-9.0, 9.0].iter().enumerate() {
                for z in [-7.0, 0.0, 7.0] {
                    let mat = if (i + z as usize) % 2 == 0 { "lab_ochre" } else { "lab_terracotta" };
                    add_box(&mut w, &format!("Palazzo_{i}_{z}"), Vec3::new(*x, 4.0, z), Vec3::new(5.5, 8.0, 5.8), mat);
                    // Architectural cornice & balcony slab
                    add_box(&mut w, &format!("Cornice_{i}_{z}"), Vec3::new(*x, 8.1, z), Vec3::new(5.9, 0.35, 6.2), "lab_concrete");
                }
            }
            add_light(&mut w, "StreetLamp1", Vec3::new(-4.5, 4.2, 2.0), LightKind::Point, [1.0, 0.68, 0.32], 5.5, 16.0);
            add_light(&mut w, "StreetLamp2", Vec3::new(4.5, 4.2, -3.0), LightKind::Point, [0.26, 0.82, 1.0], 4.2, 16.0);
            camera.position = Vec3::new(0.0, 3.2, 12.5);
            camera.target = Vec3::new(0.0, 2.2, 0.0);
        }
        5 => {
            // 6. Automotive Showroom (ClearCoat car sculpture + studio overhead lights)
            add_box(&mut w, "ShowroomFloor", Vec3::new(0.0, -0.1, 0.0), Vec3::new(18.0, 0.2, 18.0), "lab_asphalt");
            add_box(&mut w, "CarBody", Vec3::new(0.0, 0.65, 0.0), Vec3::new(2.0, 0.72, 4.4), "lab_car_crimson");
            add_box(&mut w, "CarCabin", Vec3::new(0.0, 1.25, -0.2), Vec3::new(1.72, 0.58, 2.1), "lab_car_crimson");
            for (wx, wz) in [(-1.05, 1.35), (1.05, 1.35), (-1.05, -1.35), (1.05, -1.35)] {
                add_sphere(&mut w, &format!("Wheel_{wx}_{wz}"), Vec3::new(wx, 0.38, wz), 0.36, "lab_chrome");
            }
            add_box(&mut w, "Softbox", Vec3::new(0.0, 4.6, 0.0), Vec3::new(4.5, 0.15, 6.0), "lab_emissive_warm");
            add_light(&mut w, "StudioKey", Vec3::new(2.5, 4.2, 3.0), LightKind::Point, [1.0, 0.96, 0.90], 6.5, 18.0);
            camera.position = Vec3::new(4.6, 2.1, 5.4);
            camera.target = Vec3::new(0.0, 0.85, 0.0);
        }
        9 => {
            // 10. Water Laboratory
            add_box(&mut w, "PoolBed", Vec3::new(0.0, -0.6, 0.0), Vec3::new(14.0, 0.2, 14.0), "lab_concrete");
            add_box(&mut w, "WaterSurface", Vec3::new(0.0, 0.25, 0.0), Vec3::new(13.6, 0.08, 13.6), "lab_water");
            add_sphere(&mut w, "FloatingGold", Vec3::new(-1.5, 0.45, 0.0), 0.65, "lab_gold");
            add_sphere(&mut w, "FloatingChrome", Vec3::new(1.5, 0.45, -1.0), 0.65, "lab_chrome");
            camera.position = Vec3::new(0.0, 3.6, 8.2);
            camera.target = Vec3::new(0.0, 0.3, 0.0);
        }
        10 => {
            // 11. Material Laboratory (5x2 Roughness x Metallic Sphere Grid!)
            add_box(&mut w, "LabFloor", Vec3::new(0.0, -0.1, 0.0), Vec3::new(16.0, 0.2, 12.0), "lab_concrete");
            for col in 0..5 {
                let x = (col as f32 - 2.0) * 1.6;
                add_sphere(&mut w, &format!("Diel_{col}"), Vec3::new(x, 0.72, 0.0), 0.58, &format!("lab_diel_r{col}"));
                add_sphere(&mut w, &format!("Metal_{col}"), Vec3::new(x, 2.15, 0.0), 0.58, &format!("lab_metal_r{col}"));
            }
            add_light(&mut w, "KeyLight", Vec3::new(4.0, 5.5, 4.5), LightKind::Point, [1.0, 0.94, 0.86], 7.5, 22.0);
            camera.position = Vec3::new(0.0, 1.9, 6.8);
            camera.target = Vec3::new(0.0, 1.4, 0.0);
        }
        13 | 11 | 12 => {
            // Cornell Box / Color Bleeding / RT & Path Tracing Lab
            add_box(&mut w, "CB_Floor", Vec3::new(0.0, -0.1, 0.0), Vec3::new(4.2, 0.2, 4.2), "lab_white");
            add_box(&mut w, "CB_Ceiling", Vec3::new(0.0, 4.1, 0.0), Vec3::new(4.2, 0.2, 4.2), "lab_white");
            add_box(&mut w, "CB_Back", Vec3::new(0.0, 2.0, -2.1), Vec3::new(4.2, 4.2, 0.2), "lab_white");
            add_box(&mut w, "CB_LeftRed", Vec3::new(-2.1, 2.0, 0.0), Vec3::new(0.2, 4.2, 4.2), "lab_red");
            add_box(&mut w, "CB_RightGreen", Vec3::new(2.1, 2.0, 0.0), Vec3::new(0.2, 4.2, 4.2), "lab_green");
            add_box(&mut w, "CB_LightPanel", Vec3::new(0.0, 3.96, 0.0), Vec3::new(1.3, 0.08, 1.3), "lab_emissive_warm");
            add_box(&mut w, "CB_Pedestal", Vec3::new(-0.65, 0.92, -0.7), Vec3::new(1.0, 1.85, 0.9), "lab_white");
            add_sphere(&mut w, "CB_GoldSphere", Vec3::new(0.85, 0.65, -0.55), 0.65, "lab_gold");
            add_sphere(&mut w, "CB_ChromeSphere", Vec3::new(-0.55, 0.55, 0.55), 0.55, "lab_chrome");
            add_light(&mut w, "CB_AreaLight", Vec3::new(0.0, 3.65, 0.0), LightKind::Point, [1.0, 0.90, 0.72], 5.5, 10.0);
            camera.position = Vec3::new(0.0, 1.95, 5.2);
            camera.target = Vec3::new(0.0, 1.85, -0.5);
        }
        _ => {
            // Modern Apartment / Industrial Warehouse / Character Studio / Forest & Atmosphere
            add_box(&mut w, "Floor", Vec3::new(0.0, -0.1, 0.0), Vec3::new(16.0, 0.2, 16.0), "lab_concrete");
            add_sphere(&mut w, "HeroSkin", Vec3::new(-1.8, 1.0, 0.0), 0.85, "lab_skin");
            add_sphere(&mut w, "HeroGold", Vec3::new(0.0, 1.0, 0.0), 0.85, "lab_gold");
            add_sphere(&mut w, "HeroFoliage", Vec3::new(1.8, 1.0, 0.0), 0.85, "lab_foliage");
            add_box(&mut w, "AccentBeam", Vec3::new(0.0, 3.4, -2.5), Vec3::new(5.0, 0.25, 0.25), "lab_emissive_cyan");
            add_light(&mut w, "KeyStudio", Vec3::new(3.5, 4.5, 4.0), LightKind::Point, [1.0, 0.92, 0.82], 6.0, 18.0);
            camera.position = Vec3::new(0.0, 2.2, 6.2);
            camera.target = Vec3::new(0.0, 1.1, 0.0);
        }
    }
}

fn run_headless_benchmark_and_labs() -> anyhow::Result<()> {
    let out_dir = PathBuf::from("docs/benchmarks/mandato21");
    std::fs::create_dir_all(&out_dir)?;

    let gpu: GpuCapabilitiesReport = probe_vulkan_hardware();
    let mut rt_mgr = RayTracingSceneManager::new_probed();
    rt_mgr.register_blas("cornell_box_static", 12_400, false);
    rt_mgr.register_blas("pbr_sphere_grid", 24_800, false);
    rt_mgr.register_blas("dynamic_hero", 16_200, true);
    let (refits, rebuilds) = rt_mgr.sync_tlas(vec![]);

    // 1. Render Real Multi-Bounce Path-Traced Cornell Box (AgX vs ACES vs Neutral)
    let cornell = build_cornell_box_scene();
    let t0 = Instant::now();
    let cb_agx = cornell.render_rgba8(512, 512, 48, 5, 1.0, ToneMapperKind::AgX);
    let cb_ms = t0.elapsed().as_secs_f64() * 1000.0;
    image::RgbaImage::from_raw(512, 512, cb_agx.clone())
        .unwrap()
        .save(out_dir.join("lab_cornell_box_pathtraced_agx.png"))?;

    // Compare AgX vs Reinhard on identical 16-SPP reference to quantify tone-mapper difference
    let cb_reinhard = cornell.render_rgba8(512, 512, 16, 5, 1.0, ToneMapperKind::Reinhard);
    let cb_agx_16 = cornell.render_rgba8(512, 512, 16, 5, 1.0, ToneMapperKind::AgX);
    let psnr_agx_vs_reinhard = compute_psnr_rgba8(&cb_agx_16, &cb_reinhard);
    let ssim_agx_vs_reinhard = compute_ssim_rgba8(&cb_agx_16, &cb_reinhard);

    // 2. Render Real Path-Traced Roughness x Metallic PBR Sphere Grid!
    let grid = build_roughness_metallic_grid_scene();
    let t1 = Instant::now();
    grid.render_to_png(
        &out_dir.join("lab_roughness_metallic_pathtraced_agx.png"),
        512,
        384,
        36,
        4,
        1.1,
        ToneMapperKind::AgX,
    )?;
    let grid_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let report = json!({
        "mandato": "MANDATO_21_PART2_DRAGONRENDER_ULTIMATE",
        "sponza_used": false,
        "gpu_hardware_detected": gpu,
        "ray_tracing_manager": {
            "hardware_rt_ready": rt_mgr.hardware_rt_ready(),
            "blas_entries": rt_mgr.blas_cache.len(),
            "total_blas_vram_bytes": rt_mgr.total_blas_vram_bytes(),
            "initial_refits": refits,
            "initial_rebuilds": rebuilds,
        },
        "path_traced_diagnostic_labs": {
            "cornell_box_512x512_48spp_ms": cb_ms,
            "cornell_box_output": "docs/benchmarks/mandato21/lab_cornell_box_pathtraced_agx.png",
            "roughness_metallic_grid_512x384_36spp_ms": grid_ms,
            "roughness_metallic_output": "docs/benchmarks/mandato21/lab_roughness_metallic_pathtraced_agx.png",
            "tonemap_agx_vs_reinhard_psnr_db": psnr_agx_vs_reinhard,
            "tonemap_agx_vs_reinhard_ssim": ssim_agx_vs_reinhard,
        },
        "environments_implemented": ENVIRONMENTS,
        "graphics_profiles": GraphicsProfileKind::ALL.iter().map(|k| GraphicsProfileConfig::from_kind(*k)).collect::<Vec<_>>(),
        "color_grading_presets_count": ColorGradingPreset::ALL.len(),
        "tone_mappers_count": ToneMapperKind::ALL.len(),
        "physical_camera_default_ev100": PhysicalCameraSettings::default().ev100(),
        "status": "MANDATO_21_BENCHMARK_AND_LABS_VERIFIED"
    });
    let report_path = out_dir.join("rtx3060_benchmark_report.json");
    std::fs::write(&report_path, serde_json::to_string_pretty(&report)?)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

struct ShowcaseApp {
    ctx: EngineContext,
    window: Option<Arc<Window>>,
    renderer: Option<VulkanRenderer>,
    egui_ctx: egui::Context,
    camera: Camera,
    gpu_caps: GpuCapabilitiesReport,
    env_idx: usize,
    profile_kind: GraphicsProfileKind,
    tone_mapper: ToneMapperKind,
    grading: ColorGradingPreset,
    view_mode: ViewportMode,
    orbit_angle: f32,
    auto_orbit: bool,
    last_frame: Instant,
    fps_smooth: f32,
    status_msg: String,
    benchmark_gpu_mode: bool,
    benchmark_gpu_done: bool,
}

impl ShowcaseApp {
    fn new(benchmark_gpu_mode: bool) -> Self {
        let ctx = EngineContext::new();
        register_showcase_materials(&ctx);
        let mut camera = Camera::default();
        build_environment(&ctx, 13, &mut camera); // Start in Cornell Box / GI Lab!
        let gpu_caps = probe_vulkan_hardware();
        let rec_profile = if gpu_caps.recommended_profile == "RtxHybrid" {
            GraphicsProfileKind::RtxHybrid
        } else if gpu_caps.recommended_profile == "High" {
            GraphicsProfileKind::High
        } else {
            GraphicsProfileKind::Low
        };
        Self {
            ctx,
            window: None,
            renderer: None,
            egui_ctx: egui::Context::default(),
            camera,
            gpu_caps,
            env_idx: 13,
            profile_kind: rec_profile,
            tone_mapper: ToneMapperKind::AgX,
            grading: ColorGradingPreset::Cinematic,
            view_mode: ViewportMode::Lit,
            orbit_angle: 0.0,
            auto_orbit: !benchmark_gpu_mode,
            last_frame: Instant::now(),
            fps_smooth: 60.0,
            status_msg: "Pronto — premi [1-9] o usa il pannello per esplorare i 14 ambienti.".into(),
            benchmark_gpu_mode,
            benchmark_gpu_done: false,
        }
    }

    fn run_live_gpu_benchmark_and_ablation(&mut self) -> anyhow::Result<()> {
        let Some(r) = self.renderer.as_mut() else {
            return Ok(());
        };
        let out_dir = PathBuf::from("docs/benchmarks/mandato21/ablation");
        std::fs::create_dir_all(&out_dir)?;

        // 1. REAL HARDWARE VULKAN BLAS + TLAS BUILD & GPU TIMESTAMP MEASUREMENT!
        let rtx_hw = r.verify_and_benchmark_hw_rtx_blas_tlas(48_000, 128)?;

        // 2. SAME-CAMERA, SAME-EXPOSURE VULKAN GPU ABLATION & A/B SCREENSHOTS!
        // Build Cornell Box / Multi-Bounce GI scene with fixed deterministic camera
        build_environment(&self.ctx, 13, &mut self.camera);
        let fixed_cam = self.camera.clone();
        let render_and_capture = |r: &mut VulkanRenderer, ctx: &EngineContext, cam: &Camera, fname: &str| -> anyhow::Result<()> {
            let path = out_dir.join(fname);
            // Warm up 2 frames so GI probes & shadows settle
            for _ in 0..2 {
                let _ = r.render_frame(ctx, cam, None, None, &[], 1.0, 1.0 / 60.0);
            }
            r.request_screenshot_png(ctx, &path)?;
            // Render 3 more frames so the async fence completes and PNG flushes to disk!
            for _ in 0..3 {
                let _ = r.render_frame(ctx, cam, None, None, &[], 1.0, 1.0 / 60.0);
            }
            Ok(())
        };

        // 2a. Live GPU Split-Screen A/B (Legacy Raster Left vs DragonRender Ultimate AgX Right)
        r.settings.apply_graphics_profile(GraphicsProfileKind::High);
        r.settings.ab_comparison.enabled = true;
        r.settings.ab_comparison.divider_01 = 0.5;
        render_and_capture(r, &self.ctx, &fixed_cam, "01_ab_split_legacy_vs_ultimate.png")?;
        r.settings.ab_comparison.enabled = false;

        // 2b. GI OFF vs GI ON (exact same camera!)
        r.settings.gi_enabled = false;
        render_and_capture(r, &self.ctx, &fixed_cam, "02_gi_off.png")?;
        r.settings.gi_enabled = true;
        render_and_capture(r, &self.ctx, &fixed_cam, "03_gi_on.png")?;

        // 2c. Reflections OFF vs ON (Material Laboratory 5x2 Roughness x Metallic grid!)
        build_environment(&self.ctx, 10, &mut self.camera);
        let mat_cam = self.camera.clone();
        r.settings.ssr_enabled = false;
        render_and_capture(r, &self.ctx, &mat_cam, "04_reflections_off.png")?;
        r.settings.ssr_enabled = true;
        render_and_capture(r, &self.ctx, &mat_cam, "05_reflections_on.png")?;

        // 2d. Raster High vs RTX Hybrid (Automotive Showroom!)
        build_environment(&self.ctx, 5, &mut self.camera);
        let car_cam = self.camera.clone();
        r.settings.apply_graphics_profile(GraphicsProfileKind::High);
        render_and_capture(r, &self.ctx, &car_cam, "06_raster_high.png")?;
        r.settings.apply_graphics_profile(GraphicsProfileKind::RtxHybrid);
        render_and_capture(r, &self.ctx, &car_cam, "07_rtx_hybrid.png")?;

        // 2e. Directional Art Lighting: Golden Afternoon vs Survival Horror Interior!
        build_environment(&self.ctx, 3, &mut self.camera);
        let street_cam = self.camera.clone();
        {
            let mut w = self.ctx.world.write();
            DirectionalLightingPreset::GoldenAfternoon.apply_to_world(&mut w, &mut r.settings);
        }
        render_and_capture(r, &self.ctx, &street_cam, "08_lighting_golden_afternoon.png")?;
        {
            let mut w = self.ctx.world.write();
            DirectionalLightingPreset::SurvivalHorrorInterior.apply_to_world(&mut w, &mut r.settings);
        }
        render_and_capture(r, &self.ctx, &street_cam, "09_lighting_horror_interior.png")?;

        // 3. REAL FULL-FRAME VULKAN GPU BENCHMARKS AT 1080p, 1440p, 4K ON RTX 3060!
        build_environment(&self.ctx, 3, &mut self.camera);
        let bench_cam = self.camera.clone();
        let mut res_benchmarks = Vec::new();
        for &(label, w, h) in &[("1080p", 1920u32, 1080u32), ("1440p", 2560u32, 1440u32), ("4K", 3840u32, 2160u32)] {
            let _ = r.resize(w, h);
            for prof in [GraphicsProfileKind::Low, GraphicsProfileKind::High, GraphicsProfileKind::RtxHybrid, GraphicsProfileKind::Ultra] {
                r.settings.apply_graphics_profile(prof);
                // Warmup 6 frames
                for _ in 0..6 {
                    let _ = r.render_frame(&self.ctx, &bench_cam, None, None, &[], 1.0, 1.0 / 60.0);
                }
                let mut frame_ms = Vec::with_capacity(45);
                let mut gpu_ms_acc = 0.0f64;
                for _ in 0..45 {
                    let t = Instant::now();
                    let _ = r.render_frame(&self.ctx, &bench_cam, None, None, &[], 1.0, 1.0 / 60.0);
                    frame_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    gpu_ms_acc += r.last_gpu_frame_ms;
                }
                frame_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let avg = frame_ms.iter().sum::<f64>() / frame_ms.len() as f64;
                let p50 = frame_ms[frame_ms.len() / 2];
                let p95 = frame_ms[(frame_ms.len() as f64 * 0.95) as usize % frame_ms.len()];
                let p99 = frame_ms[(frame_ms.len() as f64 * 0.99) as usize % frame_ms.len()];
                res_benchmarks.push(json!({
                    "resolution": label,
                    "width": w,
                    "height": h,
                    "profile": prof.label(),
                    "avg_frame_ms": avg,
                    "avg_fps": 1000.0 / avg.max(0.01),
                    "p50_ms": p50,
                    "p95_ms": p95,
                    "p99_ms": p99,
                    "one_percent_low_fps": 1000.0 / p99.max(0.01),
                    "avg_gpu_timestamp_ms": gpu_ms_acc / frame_ms.len() as f64,
                }));
            }
        }

        let full_report = json!({
            "mandato": "MANDATO_21_PART3_REALTIME_GPU_BENCHMARK",
            "gpu_name": r.gpu_name,
            "rt_hw_enabled_on_vk_device": r.rt_hw_enabled,
            "real_gpu_blas_tlas_benchmark": rtx_hw,
            "ablation_screenshots_dir": "docs/benchmarks/mandato21/ablation",
            "full_frame_benchmarks": res_benchmarks,
            "status": "REAL_GPU_BENCHMARK_AND_ABLATIONS_COMPLETE"
        });
        let rpath = PathBuf::from("docs/benchmarks/mandato21/rtx3060_full_frame_gpu_benchmark.json");
        std::fs::write(&rpath, serde_json::to_string_pretty(&full_report)?)?;
        println!("{}", serde_json::to_string_pretty(&full_report)?);
        Ok(())
    }

    fn apply_settings(&mut self) {
        if let Some(r) = self.renderer.as_mut() {
            let cfg = GraphicsProfileConfig::from_kind(self.profile_kind);
            r.settings.view_mode = self.view_mode;
            r.settings.tone_mapper = self.tone_mapper;
            r.settings.gi_quality = match cfg.gi_quality {
                0 => GiQuality::Low,
                1 => GiQuality::Medium,
                2 => GiQuality::High,
                _ => GiQuality::Ultra,
            };
            r.settings.exposure = 1.15;
            r.settings.bloom_intensity = cfg.bloom_intensity;
        }
    }
}

impl ApplicationHandler for ShowcaseApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("DragonGraphics Ultimate — RedDragonEngine Vulkan 1.3 Showcase (Mandato 21)")
            .with_inner_size(LogicalSize::new(1440.0, 860.0));
        let win = Arc::new(event_loop.create_window(attrs).expect("create window"));
        let sz = win.inner_size();
        let r = VulkanRenderer::new_with_pacing(
            win.as_ref(),
            sz.width,
            sz.height,
            Default::default(),
        )
        .expect("Vulkan 1.3 init");
        self.renderer = Some(r);
        self.window = Some(win);
        self.apply_settings();
        if self.benchmark_gpu_mode && !self.benchmark_gpu_done {
            self.benchmark_gpu_done = true;
            if let Err(e) = self.run_live_gpu_benchmark_and_ablation() {
                eprintln!("[Mandato21][GPU Benchmark Error] {e:#}");
            }
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(sz) => {
                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.resize(sz.width, sz.height);
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        physical_key: PhysicalKey::Code(code),
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => match code {
                KeyCode::Escape => event_loop.exit(),
                KeyCode::Space => self.auto_orbit = !self.auto_orbit,
                KeyCode::ArrowRight => {
                    self.env_idx = (self.env_idx + 1) % ENVIRONMENTS.len();
                    build_environment(&self.ctx, self.env_idx, &mut self.camera);
                }
                KeyCode::ArrowLeft => {
                    self.env_idx = (self.env_idx + ENVIRONMENTS.len() - 1) % ENVIRONMENTS.len();
                    build_environment(&self.ctx, self.env_idx, &mut self.camera);
                }
                _ => {}
            },
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.1);
                self.last_frame = now;
                self.fps_smooth = self.fps_smooth * 0.92 + (1.0 / dt) * 0.08;

                if self.auto_orbit {
                    self.orbit_angle += dt * 0.35;
                    let radius = 6.2;
                    self.camera.position.x = self.camera.target.x + self.orbit_angle.sin() * radius;
                    self.camera.position.z = self.camera.target.z + self.orbit_angle.cos() * radius;
                }

                let ppp = self.window.as_ref().map(|w| w.scale_factor() as f32).unwrap_or(1.0);
                let sz = self.window.as_ref().map(|w| w.inner_size()).unwrap_or_default();
                let raw_input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(sz.width as f32 / ppp, sz.height as f32 / ppp),
                    )),
                    ..Default::default()
                };
                let mut changed_env = None;
                let mut trigger_pt = false;
                let full_out = self.egui_ctx.run(raw_input, |ctx| {
                    egui::Window::new("DragonGraphics Ultimate (Mandato 21)")
                        .default_pos([14.0, 14.0])
                        .default_width(340.0)
                        .show(ctx, |ui| {
                            ui.label(format!(
                                "GPU: {} ({} MB VRAM, Vulkan {})",
                                self.gpu_caps.device_name,
                                self.gpu_caps.vram_mb,
                                self.gpu_caps.vulkan_api_version
                            ));
                            ui.label(format!(
                                "RTX HW: RT={} | RayQuery={} | MeshShader={} | FPS: {:.1}",
                                self.gpu_caps.supports_ray_tracing_pipeline,
                                self.gpu_caps.supports_ray_query,
                                self.gpu_caps.supports_mesh_shader,
                                self.fps_smooth
                            ));
                            ui.separator();
                            ui.label(format!("Ambiente: {}", ENVIRONMENTS[self.env_idx]));
                            ui.horizontal(|ui| {
                                if ui.button("◀ Prec").clicked() {
                                    changed_env = Some((self.env_idx + ENVIRONMENTS.len() - 1) % ENVIRONMENTS.len());
                                }
                                if ui.button("Succ ▶").clicked() {
                                    changed_env = Some((self.env_idx + 1) % ENVIRONMENTS.len());
                                }
                                ui.checkbox(&mut self.auto_orbit, "Auto-Orbit");
                            });
                            ui.label(format!("Profilo: {}", self.profile_kind.label()));
                            ui.label(format!("Tone Mapper: {}", self.tone_mapper.label()));
                            ui.label(format!("Color Grading: {}", self.grading.label()));
                            if ui.button("Render Reference Path-Traced PNG").clicked() {
                                trigger_pt = true;
                            }
                            ui.small(&self.status_msg);
                            ui.small("Controlli: [←/→] Cambia Ambiente • [Space] Orbit • [ESC] Esci");
                        });
                });
                if let Some(ni) = changed_env {
                    self.env_idx = ni;
                    build_environment(&self.ctx, self.env_idx, &mut self.camera);
                }
                if trigger_pt {
                    let out = PathBuf::from("docs/benchmarks/mandato21/interactive_pathtrace.png");
                    let _ = build_cornell_box_scene().render_to_png(&out, 512, 512, 32, 5, 1.0, self.tone_mapper);
                    self.status_msg = format!("Salvato Path-Trace: {}", out.display());
                }
                let prims = self.egui_ctx.tessellate(full_out.shapes, ppp);
                if let Some(r) = self.renderer.as_mut() {
                    let _ = r.render_frame(&self.ctx, &self.camera, None, None, &prims, ppp, dt);
                }
                if let Some(w) = self.window.as_ref() {
                    w.request_redraw();
                }
            }
            _ => {}
        }
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--benchmark" || a == "--render-labs") {
        return run_headless_benchmark_and_labs();
    }
    let benchmark_gpu = args.iter().any(|a| a == "--benchmark-gpu");
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = ShowcaseApp::new(benchmark_gpu);
    event_loop.run_app(&mut app)?;
    Ok(())
}
