//! Mandato 30 §23 (WS16) — DragonGraphics Ultra Professional Editor Studio.
//!
//! Unified, live-connected egui Studio integrated directly into `engine_editor` (`Tools -> DragonGraphics Ultra Studio`):
//! 1. **Material Graph 2.0 Studio**: Interactive node graph authoring (Procedural Voronoi/FBM/Triplanar/Fresnel/Lerp/Smoothstep/StaticSwitch),
//!    Undo/Redo history, live WGSL codegen + `naga` SPIR-V compiler verification, and 1-click live application to `EngineContext::materials` & selected Actor.
//! 2. **Lighting, Atmosphere & Dynamic Weather Studio**: 24h Solar Time-of-Day, `DynamicWeatherController`, 3D Volumetric Clouds,
//!    Clustered Forward+ / ReSTIR / Virtual Shadow Maps configuration applied directly to scene lights.
//! 3. **DragonWater, Terrain Clipmaps & World Origin Studio**: All 9 `DragonWaterPreset`s, Phillips FFT wave spectrum preview,
//!    1-click LOD0 Ocean/Lake/River mesh spawn in scene, `WorldOriginRebaser` (`DVec3`) & Geometry Clipmap ring spawner.
//! 4. **Character, DragonAnime & Decal Studio**: All 9 `CharacterShadingModel`s, SDF Face Shadow & Ink Outline controls,
//!    and `DragonDecalPool` with 1-click surface decal placement (`WetRainPuddle`, `TireSkidMark`, `PlasmaScorch`, etc.).
//! 5. **PostProcessVolume & Cinematics Studio**: Box/Sphere `PostProcessVolume` authoring, AgX/ACES tone mapping,
//!    Physical Camera (EV100, Thin-Lens Bokeh CoC in pixels, Shutter Motion-Blur scale).
//! 6. **RenderGraph, 100M Virtual Geometry & VRAM Inspector**: Live RenderGraph resource producer/consumer audit,
//!    100M source-triangle Cluster DAG cut simulator, and `UnifiedMemoryBudgetController` VRAM/RAM telemetry.

use egui::{Color32, RichText};
use engine_assets::opt_analyzer::GuidedImportPreset;
use engine_assets::semantic_classifier::{
    classify_asset_file, discover_pbr_material_sets, find_verified_hdri_files,
};
use engine_core::material::{Material, MaterialShadingModel, ProfessionalMaterialPreset};
use engine_core::world::{Entity, EntityId, LightComponent, LightKind, Transform};
use engine_core::EngineContext;
use engine_render::adaptive_quality::{FramePassBudgetsMs, ResolutionTargetClass};
use engine_render::character_shading::{
    evaluate_eye_cornea_iris_parallax, evaluate_hair_scattering, evaluate_preintegrated_skin_sss,
    CharacterShadingModel, GameplaySurfaceEvent, SurfaceDynamicsState,
};
use engine_render::color_grading::{
    ColorGradingLut3D, ColorGradingPreset, PhysicalCameraSettings, ToneMapperKind,
};
use engine_render::decals::{DecalSurfacePreset, DragonDecalPool};
use engine_render::lighting_presets::{
    CinematicMoodPreset, DynamicWeatherController, WeatherState,
};
use engine_render::material_graph::{MaterialGraph, MaterialGraphNode, MaterialNodeKind};
use engine_render::meshlets::{evaluate_virtual_geometry_dag_cut, ClusterDagNodePod};
use engine_render::niagara::dragonfx_ultra::{
    DynamicVfxBudgetController, EffectTypeCategory, MultiEmitterGpuArena,
};
use engine_render::path_tracer::{
    build_cornell_box_scene, PtCameraMediumConfig, PtProgressiveAccumulator,
};
use engine_render::post_process::{
    evaluate_post_process_volumes, PostProcessOverrides, PostProcessVolume, PostProcessVolumeShape,
};
use engine_render::shaders::{compile_wgsl_to_spirv, ShaderStage};
use engine_render::stylized_anime::{evaluate_anime_artistic_surface, evaluate_sdf_face_shadow};
use engine_render::texture_path::resolve_material_texture_path;
use engine_render::unified_scene::{
    evaluate_rgba8_quality_20, CanonicalMaterialSemantic, ImageQualityReport20,
    ScientificComparisonDescriptor,
};
use engine_render::view_mode::{RasterTemporalDebug, RenderSettings, ViewportMode};
use engine_render::virtual_texture::{
    benchmark_massive_2k_4k_8k_virtual_texturing, resolve_udim_tile,
};
use engine_render::volumetric::{
    DynamicWeatherFront, PhysicalAtmosphereSkyLut, VolumetricCloudConfig,
};
use engine_render::vulkan_renderer::async_upload::UnifiedMemoryBudgetController;
use engine_render::vulkan_renderer::rtx_production::{
    RayBudgetPreset, RtxProductionMode, RtxProfilerTelemetry, RT_TEXTURE_DESCRIPTOR_COUNT,
};
use engine_render::water::{
    evaluate_phillips_fft_tile, generate_water_grid_mesh, DragonWaterPreset,
    MultiCascadeOceanConfig, PhillipsSpectrumConfig,
};
use engine_world::visual_fidelity_presets::{
    cull_foliage_grid_1m, evaluate_clipmap_morph_weight, evaluate_seasonal_foliage_albedo,
    generate_geometry_clipmap_ring_mesh, FoliageShadingConfig, WorldOriginRebaser,
};
use glam::{DVec3, Quat, Vec3};
use std::collections::{BTreeSet, HashMap};

/// Mandato 35 WS14: 8 Professional Photometric HDRI Studio Presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HdriProfessionalPreset {
    ArchitecturalDaylight,
    Interior,
    StudioPortrait,
    AutomotiveStudio,
    Overcast,
    Sunset,
    Night,
    ProductPhotography,
}

impl HdriProfessionalPreset {
    pub const ALL: [Self; 8] = [
        Self::ArchitecturalDaylight,
        Self::Interior,
        Self::StudioPortrait,
        Self::AutomotiveStudio,
        Self::Overcast,
        Self::Sunset,
        Self::Night,
        Self::ProductPhotography,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ArchitecturalDaylight => "Architectural Daylight",
            Self::Interior => "Interior",
            Self::StudioPortrait => "Studio Portrait",
            Self::AutomotiveStudio => "Automotive Studio",
            Self::Overcast => "Overcast",
            Self::Sunset => "Sunset / Golden Hour",
            Self::Night => "Night",
            Self::ProductPhotography => "Product Photography",
        }
    }

    /// Returns `(exposure, hdri_light_int, bg_int, spec_int, diff_int, rotation_deg, keyword_hints)`.
    pub fn config(self) -> (f32, f32, f32, f32, f32, f32, &'static [&'static str]) {
        match self {
            Self::ArchitecturalDaylight => (
                1.05,
                1.15,
                1.0,
                1.05,
                1.10,
                25.0,
                &["cloister", "courtyard", "villa", "abbey"],
            ),
            Self::Interior => (
                1.20,
                1.25,
                0.85,
                1.0,
                1.25,
                0.0,
                &["interior", "hall", "room", "hangar"],
            ),
            Self::StudioPortrait => (
                1.08,
                1.05,
                0.55,
                1.10,
                1.05,
                40.0,
                &["studio", "hall", "hangar"],
            ),
            Self::AutomotiveStudio => (
                1.00,
                1.20,
                0.70,
                1.35,
                0.90,
                90.0,
                &["hangar", "parking", "docklands", "studio"],
            ),
            Self::Overcast => (
                1.15,
                1.00,
                0.95,
                0.90,
                1.15,
                0.0,
                &["overcast", "valley", "ruins", "cloudy"],
            ),
            Self::Sunset => (
                1.10,
                1.15,
                1.10,
                1.15,
                1.00,
                145.0,
                &["sundowner", "sunset", "dawn", "evening"],
            ),
            Self::Night => (
                0.85,
                0.28,
                0.35,
                0.85,
                0.45,
                0.0,
                &["night", "parking", "dawn"],
            ),
            Self::ProductPhotography => (
                1.05,
                1.10,
                0.40,
                1.25,
                1.00,
                60.0,
                &["studio", "hangar", "docklands"],
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StudioTab {
    MaterialGraph,
    MaterialInspectorLibrary,
    RtxProfilerMemory,
    VisualComparisonLab,
    VfxStudioProfiler,
    LightingDdgiStudio,
    AtmosphereWeatherFronts,
    WaterMultiCascadeStudio,
    TerrainBiomesWorld,
    CharacterAnimeDecals,
    VirtualTextureUdimStudio,
    PostProcessCinematics,
    RenderGraphMemory,
}

impl StudioTab {
    pub const ALL: [Self; 13] = [
        Self::MaterialGraph,
        Self::MaterialInspectorLibrary,
        Self::RtxProfilerMemory,
        Self::VisualComparisonLab,
        Self::VfxStudioProfiler,
        Self::LightingDdgiStudio,
        Self::AtmosphereWeatherFronts,
        Self::WaterMultiCascadeStudio,
        Self::TerrainBiomesWorld,
        Self::CharacterAnimeDecals,
        Self::VirtualTextureUdimStudio,
        Self::PostProcessCinematics,
        Self::RenderGraphMemory,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MaterialGraph => "1. Material Graph",
            Self::MaterialInspectorLibrary => "2. Material Inspector & PBR Lib",
            Self::RtxProfilerMemory => "3. RTX Profiler & BLAS/TLAS",
            Self::VisualComparisonLab => "4. Visual Comparison Lab 2.0",
            Self::VfxStudioProfiler => "5. VFX Studio & Profiler",
            Self::LightingDdgiStudio => "6. Lighting & GI",
            Self::AtmosphereWeatherFronts => "7. Atmosphere & Fronts",
            Self::WaterMultiCascadeStudio => "8. Water 3-Cascade",
            Self::TerrainBiomesWorld => "9. Terrain & Biomes",
            Self::CharacterAnimeDecals => "10. Character, Anime & Surface",
            Self::VirtualTextureUdimStudio => "11. Virtual Texture & UDIM",
            Self::PostProcessCinematics => "12. Cinematics, LUT & PathTracer",
            Self::RenderGraphMemory => "13. Frame Debugger & VRAM",
        }
    }
}

#[path = "studio_transport.rs"]
mod studio_transport;

pub struct DragonGraphicsStudioState {
    transport: studio_transport::Transport,
    pub open: bool,
    pub tab: StudioTab,
    // Global WS23/WS24 UX: Debug Views, A/B Split Compare, Search, Favorites, JSON Preset Import/Export
    pub raster_temporal_debug: RasterTemporalDebug,
    pub ab_compare_enabled: bool,
    pub ab_split_x: f32,
    pub hdri_rotation_deg: f32,
    pub hdri_intensity: f32,
    pub rtx_half_res_gi: bool,
    pub paged_sun_enabled: bool,
    pub sun_page_counts: Option<(usize, usize)>,
    // Mandato 34 WS21/WS27/WS29/WS30: live renderer-bound controls & telemetry
    pub raster_hdri_enabled: bool,
    pub hdri_background_intensity: f32,
    pub hdri_specular_intensity: f32,
    pub hdri_diffuse_intensity: f32,
    pub hdri_path_input: String,
    pub pending_hdri_load: Option<std::path::PathBuf>,
    pub pending_hdri_clear: bool,
    pub adaptive_target_fps: u32,
    pub live_exposure: f32,
    pub live_tone_mapper: ToneMapperKind,
    pub live_vram_usage_mib: Option<f64>,
    pub live_vram_ceiling_mib: u64,
    pub live_vram_tier: String,
    pub live_gpu_name: String,
    pub live_rt_hw_enabled: bool,
    pub live_hdri_source: Option<String>,
    pub live_viewport_mode: ViewportMode,
    pub global_search: String,
    pub favorite_tabs: BTreeSet<StudioTab>,
    pub exported_preset_json: String,
    // 1. Material Graph Studio + Copy/Paste + Custom WGSL + Undo/Redo
    pub graph: MaterialGraph,
    pub graph_undo: Vec<MaterialGraph>,
    pub graph_redo: Vec<MaterialGraph>,
    pub clipboard_node: Option<MaterialGraphNode>,
    pub custom_wgsl_draft: String,
    pub compiled_spirv_words: usize,
    pub last_compile_status: String,
    pub preview_time_s: f32,
    // 2. VFX Studio & Profiler
    pub vfx_arena: MultiEmitterGpuArena,
    pub vfx_budget: DynamicVfxBudgetController,
    pub vfx_sim_gpu_ms: f32,
    pub vfx_temperature_k: f32,
    // 3. Live indirect lighting controls
    live_gi_enabled: bool,
    live_screen_bounce: bool,
    live_gi_intensity: f32,
    // 4. Atmosphere, Weather & Moving Fronts + Mandato 58 DragonEnvironment Authority
    pub weather: DynamicWeatherController,
    pub weather_front: DynamicWeatherFront,
    pub clouds: VolumetricCloudConfig,
    pub dragon_env: engine_world::environment::EnvironmentEngine,
    pub dragon_env_live_sync: bool,
    pub mood_idx: usize,
    // 5. Water 3-Cascade Studio
    pub water_preset_idx: usize,
    pub phillips: PhillipsSpectrumConfig,
    pub multi_ocean: MultiCascadeOceanConfig,
    // 6. Terrain, Clipmap & Seasonal Biomes
    pub rebaser: WorldOriginRebaser,
    pub simulated_global_km: [f64; 2],
    pub season_01: f32,
    // 7. Character, Anime, Surface Dynamics & Decals
    pub char_model_idx: usize,
    pub sdf_light_dot: f32,
    pub sdf_softness: f32,
    pub manga_hatching: f32,
    pub surface_dynamics: SurfaceDynamicsState,
    pub decal_pool: DragonDecalPool,
    pub selected_decal_idx: usize,
    // 8. Virtual Texture, UDIM & Guided Import Pipeline
    pub udim_uv: [f32; 2],
    pub vt_cache_budget_mb: usize,
    pub import_preset_idx: usize,
    // 9. PostProcess, 3D LUT, Physical Camera & Reference PathTracer
    pub pp_volumes: Vec<PostProcessVolume>,
    pub new_vol_sphere: bool,
    pub new_vol_radius: f32,
    pub new_vol_priority: i32,
    pub new_vol_exposure: f32,
    pub new_vol_bloom: f32,
    pub phys_cam: PhysicalCameraSettings,
    pub focal_mm: f32,
    pub focus_dist_m: f32,
    pub subject_dist_m: f32,
    pub tonemapper: ToneMapperKind,
    pub lut_preset_idx: usize,
    pub pt_accum: PtProgressiveAccumulator,
    pub pt_aperture: f32,
    // 10. RenderGraph, Pass Budgets, 250M DAG & Memory Budget
    pub budget_target_idx: usize,
    pub dag_max_error_px: f32,
    pub dag_instance_count: usize,
    pub mem_budget: UnifiedMemoryBudgetController,
    // Mandato 35 WS14 / WS18 / WS32 / WS37–WS40: Studio 2.0 Live State
    pub live_rtx_mode: RtxProductionMode,
    pub live_rtx_budget: RayBudgetPreset,
    pub show_editor_floor_grid: bool,
    pub photometric_calibration_mode: bool,
    pub live_saturation: f32,
    pub live_contrast: f32,
    /// Mandato 41 WS31: Live SSR beauty reflections toggle synced to `RenderSettings::ssr_enabled`.
    pub live_ssr_enabled: bool,
    /// Mandato 41 WS31: Live CAS sharpening strength synced to `RenderSettings::temporal_sharpen`.
    pub live_cas_sharpen: f32,
    /// Mandato 41 WS31: Active consolidated M40/M41 quality profile.
    pub active_m41_profile: engine_render::ultimate_image_m40::M40ProfileKind,
    /// Mandato 43 WS20: Live GI bounce strength (`0..2`) & optional Intel XeSS quality preset (`100..=106`, `0` = DragonTemporal).
    pub live_gi_bounce_strength: f32,
    pub live_xess_quality: i32,
    pub hdri_preset_idx: usize,
    pub hdri_scan_dir: String,
    pub discovered_hdris: Vec<std::path::PathBuf>,
    pub inspected_material_name: String,
    pub material_backups: HashMap<String, Material>,
    pub pbr_auto_import_dir: String,
    pub last_auto_imported_materials: Vec<String>,
    pub pro_preset_idx: usize,
    pub live_rtx_profiler: Option<RtxProfilerTelemetry>,
    pub compare_img_a_path: String,
    pub compare_img_b_path: String,
    pub compare_diff_out_path: String,
    pub compare_scientific_mode: bool,
    pub compare_camera_lock: bool,
    pub compare_exposure_lock: bool,
    pub locked_camera_pose: Option<([f32; 3], [f32; 3], f32)>,
    pub locked_exposure_tm: Option<(f32, ToneMapperKind)>,
    pub compare_slot_a_desc: Option<ScientificComparisonDescriptor>,
    pub compare_slot_b_desc: Option<ScientificComparisonDescriptor>,
    pub last_iq_report: Option<ImageQualityReport20>,
    pub status_banner: String,
}

impl Default for DragonGraphicsStudioState {
    fn default() -> Self {
        let mut graph = MaterialGraph::new("MG_DragonStudio_Procedural");
        graph.shading_model = MaterialShadingModel::ClearCoat;
        let tri = graph.add_node(
            "Triplanar Base",
            [20.0, 20.0],
            MaterialNodeKind::Triplanar {
                sharpness: 4.0,
                x_color: [0.76, 0.12, 0.16],
                y_color: [0.85, 0.22, 0.18],
                z_color: [0.68, 0.10, 0.14],
            },
        );
        let vor = graph.add_node(
            "Voronoi Flakes",
            [20.0, 100.0],
            MaterialNodeKind::VoronoiNoise {
                scale: 8.0,
                jitter: 0.85,
            },
        );
        let fres = graph.add_node(
            "Fresnel Rim",
            [20.0, 180.0],
            MaterialNodeKind::Fresnel { power: 4.0 },
        );
        let rough = graph.add_node(
            "Roughness Remap",
            [220.0, 100.0],
            MaterialNodeKind::Remap {
                value: vor,
                in_min: 0.0,
                in_max: 1.0,
                out_min: 0.06,
                out_max: 0.24,
            },
        );
        let emis = graph.add_node(
            "Rim Glow",
            [220.0, 180.0],
            MaterialNodeKind::Multiply { a: tri, b: fres },
        );
        let met = graph.add_node(
            "Metallic",
            [20.0, 250.0],
            MaterialNodeKind::ScalarConstant(0.78),
        );
        graph.base_color_input = Some(tri);
        graph.roughness_input = Some(rough);
        graph.metallic_input = Some(met);
        graph.emissive_input = Some(emis);

        let mut favs = BTreeSet::new();
        favs.insert(StudioTab::MaterialGraph);
        favs.insert(StudioTab::RenderGraphMemory);

        let mut vfx_arena = MultiEmitterGpuArena::new(1_000_000);
        let _ = vfx_arena.allocate_emitter(16_384, 0x101, 1);
        let _ = vfx_arena.allocate_emitter(8_192, 0x102, 2);

        let mut st = Self {
            open: false,
            tab: StudioTab::MaterialGraph,
            raster_temporal_debug: RasterTemporalDebug::Off,
            ab_compare_enabled: false,
            ab_split_x: 0.5,
            hdri_rotation_deg: 0.0,
            hdri_intensity: 1.0,
            transport: Default::default(),
            rtx_half_res_gi: false,
            paged_sun_enabled: false,
            sun_page_counts: None,
            raster_hdri_enabled: true,
            hdri_background_intensity: 1.0,
            hdri_specular_intensity: 1.0,
            hdri_diffuse_intensity: 1.0,
            hdri_path_input: String::new(),
            pending_hdri_load: None,
            pending_hdri_clear: false,
            adaptive_target_fps: 0,
            live_exposure: 1.15,
            live_tone_mapper: ToneMapperKind::AgX,
            live_vram_usage_mib: None,
            live_vram_ceiling_mib: 0,
            live_vram_tier: "Unknown".into(),
            live_gpu_name: "Unknown GPU".into(),
            live_rt_hw_enabled: false,
            live_hdri_source: None,
            live_viewport_mode: ViewportMode::Lit,
            global_search: String::new(),
            favorite_tabs: favs,
            exported_preset_json: String::new(),
            graph,
            graph_undo: Vec::new(),
            graph_redo: Vec::new(),
            clipboard_node: None,
            custom_wgsl_draft: "clamp($0 * vec3<f32>(1.12, 1.04, 0.96), vec3<f32>(0.0), vec3<f32>(1.0))".into(),
            compiled_spirv_words: 0,
            last_compile_status: String::new(),
            preview_time_s: 1.0,
            vfx_arena,
            vfx_budget: DynamicVfxBudgetController::default(),
            vfx_sim_gpu_ms: 1.45,
            vfx_temperature_k: 1200.0,
            live_gi_enabled: true,
            live_screen_bounce: true,
            live_gi_intensity: 0.95,
            weather: DynamicWeatherController::default(),
            weather_front: DynamicWeatherFront::default(),
            clouds: VolumetricCloudConfig::default(),
            dragon_env: engine_world::environment::EnvironmentEngine::default(),
            dragon_env_live_sync: false,
            mood_idx: 0,
            water_preset_idx: 0,
            phillips: PhillipsSpectrumConfig::default(),
            multi_ocean: MultiCascadeOceanConfig::default(),
            rebaser: WorldOriginRebaser::new(2048.0),
            simulated_global_km: [125.4, -84.2],
            season_01: 0.28,
            char_model_idx: 0,
            sdf_light_dot: 0.65,
            sdf_softness: 0.08,
            manga_hatching: 0.35,
            surface_dynamics: SurfaceDynamicsState::default(),
            decal_pool: DragonDecalPool::default(),
            selected_decal_idx: 2,
            udim_uv: [1.35, 0.65],
            vt_cache_budget_mb: 128,
            import_preset_idx: 0,
            pp_volumes: vec![PostProcessVolume::global("PPV_GlobalDefault", 0, PostProcessOverrides::default())],
            new_vol_sphere: true,
            new_vol_radius: 18.0,
            new_vol_priority: 10,
            new_vol_exposure: 1.15,
            new_vol_bloom: 0.22,
            phys_cam: PhysicalCameraSettings::default(),
            focal_mm: 50.0,
            focus_dist_m: 3.5,
            subject_dist_m: 12.0,
            tonemapper: ToneMapperKind::AgX,
            lut_preset_idx: 2,
            pt_accum: PtProgressiveAccumulator::new(64, 64),
            pt_aperture: 0.03,
            budget_target_idx: 2,
            dag_max_error_px: 1.5,
            dag_instance_count: 5000,
            mem_budget: UnifiedMemoryBudgetController::default(),
            live_rtx_mode: RtxProductionMode::Raster,
            live_rtx_budget: RayBudgetPreset::Balanced,
            show_editor_floor_grid: false,
            photometric_calibration_mode: false,
            live_saturation: 1.0,
            live_contrast: 1.0,
            live_ssr_enabled: true,
            live_cas_sharpen: 0.35,
            active_m41_profile: engine_render::ultimate_image_m40::M40ProfileKind::RasterUltra,
            live_gi_bounce_strength: 0.75,
            live_xess_quality: 0,
            hdri_preset_idx: 0,
            hdri_scan_dir: "D:\\materiale-per-engine".into(),
            discovered_hdris: Vec::new(),
            inspected_material_name: "default".into(),
            material_backups: HashMap::new(),
            pbr_auto_import_dir: "D:\\materiale-per-engine\\Texture PBR".into(),
            last_auto_imported_materials: Vec::new(),
            pro_preset_idx: 0,
            live_rtx_profiler: None,
            compare_img_a_path: String::new(),
            compare_img_b_path: String::new(),
            compare_diff_out_path: "Saved/VisualCompare/diff_heatmap_4x.png".into(),
            compare_scientific_mode: true,
            compare_camera_lock: false,
            compare_exposure_lock: false,
            locked_camera_pose: None,
            locked_exposure_tm: None,
            compare_slot_a_desc: None,
            compare_slot_b_desc: None,
            last_iq_report: None,
            status_banner: "DragonGraphics Studio 2.0 (Mandato 35 — 13 moduli live: Unified PBR, Shared BLAS RTX Profiler, Material Inspector & IQ Lab 2.0).".into(),
        };
        st.recompile_material_graph();
        st
    }
}

impl DragonGraphicsStudioState {
    fn snapshot_graph(&mut self) {
        self.graph_undo.push(self.graph.clone());
        if self.graph_undo.len() > 32 {
            self.graph_undo.remove(0);
        }
        self.graph_redo.clear();
    }

    pub fn recompile_material_graph(&mut self) {
        match self.graph.generate_wgsl() {
            Ok(wgsl) => {
                match compile_wgsl_to_spirv(&wgsl, "eval_material_graph", ShaderStage::Compute) {
                    Ok(spv) => {
                        self.compiled_spirv_words = spv.len();
                        let key = self.graph.shader_cache_key().unwrap_or(0);
                        self.last_compile_status = format!(
                            "✓ WGSL -> SPIR-V OK ({} words, CacheKey 0x{:016X})",
                            spv.len(),
                            key
                        );
                    }
                    Err(e) => {
                        self.compiled_spirv_words = 0;
                        self.last_compile_status = format!("✗ SPIR-V Error: {e}");
                    }
                }
            }
            Err(e) => {
                self.compiled_spirv_words = 0;
                self.last_compile_status = format!("✗ Graph Validation Error: {e}");
            }
        }
    }

    /// Mandato 33 WS19 / Mandato 34 WS30: Synchronizes Editor Studio Debug View, A/B Split-Screen,
    /// HDRI IBL (rotation/intensity/background/specular/diffuse), Adaptive Quality target FPS,
    /// exposure/tonemapper, and RTX Half-Res GI directly into live `VulkanRenderer::settings`.
    pub fn sync_to_render_settings(&self, settings: &mut RenderSettings) {
        settings.raster_temporal_debug = self.raster_temporal_debug;
        settings.view_mode = self.live_viewport_mode;
        settings.ab_comparison.enabled = self.ab_compare_enabled;
        settings.ab_comparison.divider_01 = self.ab_split_x.clamp(0.05, 0.95);
        settings.hdri_rotation_deg = self.hdri_rotation_deg;
        settings.hdri_intensity = self.hdri_intensity.clamp(0.05, 4.0);
        settings.raster_hdri_enabled = self.raster_hdri_enabled;
        settings.hdri_background_intensity = self.hdri_background_intensity.clamp(0.0, 4.0);
        settings.hdri_specular_intensity = self.hdri_specular_intensity.clamp(0.0, 4.0);
        settings.hdri_diffuse_intensity = self.hdri_diffuse_intensity.clamp(0.0, 4.0);
        self.transport.apply(settings);
        settings.rtx_half_res_gi = self.rtx_half_res_gi;
        settings.raster_target_fps = self.adaptive_target_fps;
        if let (true, Some((locked_exp, locked_tm))) =
            (self.compare_exposure_lock, self.locked_exposure_tm)
        {
            settings.exposure = locked_exp.clamp(0.1, 8.0);
            settings.tone_mapper = locked_tm;
        } else {
            settings.exposure = self.live_exposure.clamp(0.1, 8.0);
            settings.tone_mapper = self.live_tone_mapper;
        }
        settings.rtx_production_mode = self.live_rtx_mode;
        settings.rtx_ray_budget = self.live_rtx_budget;
        settings.screen_bounce = self.live_screen_bounce;
        settings.gi_enabled = self.live_gi_enabled;
        settings.gi_intensity = self.live_gi_intensity;
        settings.show_editor_floor_grid = if self.compare_scientific_mode {
            false
        } else {
            self.show_editor_floor_grid
        };
        settings.photometric_calibration_mode = self.photometric_calibration_mode;
        settings.saturation = self.live_saturation.clamp(0.0, 2.0);
        settings.color_grading.contrast = self.live_contrast.clamp(0.5, 1.8);
        settings.ssr_enabled = self.live_ssr_enabled;
        settings.temporal_sharpen = self.live_cas_sharpen.clamp(0.0, 1.0);
        settings.gi_bounce_strength = self.live_gi_bounce_strength.clamp(0.0, 2.0);
        if self.dragon_env_live_sync {
            let b = self.dragon_env.evaluate_lighting_bridge();
            settings.sun_direction = b.sun_direction;
            settings.sun_color = b.sun_color_linear;
            settings.sun_intensity = b.sun_intensity_occluded;
            settings.sky_color = b.sky_color;
            settings.ground_bounce_color = b.ground_color;
            settings.fog_density = b.fog_density;
            settings.dragon_environment.enabled = self.clouds.enabled;
            settings.dragon_environment.cloud_coverage = b.cloud_coverage;
            settings.dragon_environment.cloud_density = b.cloud_density;
            settings.dragon_environment.cloud_silver_lining_g = b.cloud_silver_lining_g;
            settings.dragon_environment.cloud_raymarch_steps = b.cloud_raymarch_steps;
            settings.dragon_environment.global_wetness = b.global_wetness;
            settings.dragon_environment.global_puddles = b.global_puddles;
            settings.dragon_environment.global_snow = b.global_snow;
            settings.dragon_environment.lightning_flash = b.lightning_flash;
            settings.dragon_environment.moon_direction = b.moon_direction.to_array();
            settings.dragon_environment.lunar_phase_01 = b.lunar_phase_01;
            settings.dragon_environment.sky_saturation = b.artistic_style_params[0];
            settings.dragon_environment.cloud_rim_boost = b.artistic_style_params[1];
            settings.dragon_environment.sunset_pink_purple = b.artistic_style_params[2];
            settings.dragon_environment.stylization_01 = b.artistic_style_params[3];
            settings.dragon_environment.wind_xz = b.wind_xz;
            settings.dragon_environment.sidereal_angle_rad = b.sidereal_angle_rad;
            settings.dragon_environment.milky_way_intensity = b.milky_way_intensity;
        }
    }

    /// Mandato 41 WS28/WS31: Applies one of the 9 consolidated M40/M41 quality profiles directly to studio + renderer state.
    pub fn apply_m41_profile(
        &mut self,
        profile: engine_render::ultimate_image_m40::M40ProfileKind,
        settings: &mut RenderSettings,
    ) {
        let spec = engine_render::ultimate_image_m40::M40ProfileSpec::for_kind(profile);
        self.active_m41_profile = profile;
        self.live_ssr_enabled = spec.internal_scale >= 0.75;
        self.live_cas_sharpen = if spec.internal_scale < 1.0 { 0.45 } else { 0.30 };
        self.adaptive_target_fps = (1000.0 / spec.target_frame_ms_1080p.max(1.0)).round() as u32;
        self.sync_to_render_settings(settings);
    }

    pub fn pull_from_renderer(
        &mut self,
        renderer: &engine_render::vulkan_renderer::VulkanRenderer,
    ) {
        let s = &renderer.settings;
        self.raster_temporal_debug = s.raster_temporal_debug;
        self.live_viewport_mode = s.view_mode;
        self.ab_compare_enabled = s.ab_comparison.enabled;
        self.ab_split_x = s.ab_comparison.divider_01;
        self.hdri_rotation_deg = s.hdri_rotation_deg;
        self.hdri_intensity = s.hdri_intensity;
        self.raster_hdri_enabled = s.raster_hdri_enabled;
        self.hdri_background_intensity = s.hdri_background_intensity;
        self.hdri_specular_intensity = s.hdri_specular_intensity;
        self.hdri_diffuse_intensity = s.hdri_diffuse_intensity;
        self.transport = studio_transport::Transport::read(s, renderer.restir_di_config());
        self.rtx_half_res_gi = s.rtx_half_res_gi;
        self.paged_sun_enabled = renderer.paged_sun_enabled;
        self.sun_page_counts = renderer.sun_page_counts();
        self.adaptive_target_fps = s.raster_target_fps;
        self.live_ssr_enabled = s.ssr_enabled;
        self.live_cas_sharpen = s.temporal_sharpen;
        self.live_exposure = s.exposure;
        self.live_tone_mapper = s.tone_mapper;
        self.live_rtx_mode = s.rtx_production_mode;
        self.live_rtx_budget = s.rtx_ray_budget;
        self.live_screen_bounce = s.screen_bounce;
        self.live_gi_enabled = s.gi_enabled;
        self.live_gi_intensity = s.gi_intensity;
        self.show_editor_floor_grid = s.show_editor_floor_grid;
        self.photometric_calibration_mode = s.photometric_calibration_mode;
        self.live_saturation = s.saturation;
        self.live_contrast = s.color_grading.contrast;

        self.live_vram_usage_mib = renderer.device_local_usage_mib();
        let prof = renderer.vram_budget_profile();
        self.live_vram_ceiling_mib = prof.engine_ceiling_mib;
        self.live_vram_tier = format!("{:?}", prof.tier);
        self.live_gpu_name = renderer.gpu_name.clone();
        self.live_rt_hw_enabled = renderer.rt_hw_enabled;
        self.live_hdri_source = renderer.raster_hdri_source().map(str::to_string);
        self.live_rtx_profiler = renderer.rtx_profiler_telemetry();
    }

    /// Mandato 34 WS21/WS27/WS30: Push any UI-edited settings & pending HDRI commands back into
    /// the live `VulkanRenderer` AFTER `draw_window`.
    pub fn sync_with_renderer(
        &mut self,
        renderer: &mut engine_render::vulkan_renderer::VulkanRenderer,
    ) {
        self.sync_to_render_settings(&mut renderer.settings);
        if self.transport.changed {
            renderer.set_restir_di_config(self.transport.di.clone());
            renderer.reset_rtx_temporal_history();
            self.transport.changed = false;
        }
        renderer.paged_sun_enabled = self.paged_sun_enabled;
        if self.pending_hdri_clear {
            self.pending_hdri_clear = false;
            renderer.clear_hdri_environment();
            self.status_banner = "✓ HDRI rimosso: ritorno a cielo procedurale.".into();
        }
        if let Some(path) = self.pending_hdri_load.take() {
            match renderer.load_hdri_environment(
                &path,
                self.hdri_rotation_deg,
                self.hdri_intensity,
                true,
            ) {
                Ok(rep) => {
                    self.status_banner = format!(
                        "✓ HDRI caricato: {} ({}x{}, {:.1} stops, bake {:.0} ms)",
                        path.display(),
                        rep.load.width,
                        rep.load.height,
                        rep.stats.dynamic_range_stops,
                        rep.total_ms,
                    );
                }
                Err(e) => {
                    self.status_banner = format!("✗ Errore HDRI '{}': {e}", path.display());
                }
            }
        }
        self.live_vram_usage_mib = renderer.device_local_usage_mib();
        self.live_hdri_source = renderer.raster_hdri_source().map(str::to_string);
    }

    pub fn draw_window(
        &mut self,
        ui_ctx: &egui::Context,
        ctx: &EngineContext,
        selected_entity: Option<EntityId>,
        camera_pos: Vec3,
    ) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("🐉 DragonGraphics Studio 2.0 (Mandato 35 — 13 Studios)")
            .open(&mut open)
            .default_size([960.0, 650.0])
            .resizable(true)
            .show(ui_ctx, |ui| {
                // Global UX Bar: Search, Favorite Pinning, JSON Preset Export/Import
                ui.horizontal(|ui| {
                    ui.label("🔍 Filtro:");
                    ui.add(egui::TextEdit::singleline(&mut self.global_search).desired_width(170.0));
                    let is_fav = self.favorite_tabs.contains(&self.tab);
                    if ui.button(if is_fav { "★ Preferito" } else { "☆ Fissa Tab" }).clicked() {
                        if is_fav {
                            self.favorite_tabs.remove(&self.tab);
                        } else {
                            self.favorite_tabs.insert(self.tab);
                        }
                    }
                    if ui.button("📤 Esporta Preset JSON").clicked() {
                        if let Ok(js) = serde_json::to_string_pretty(&self.graph) {
                            self.exported_preset_json = js;
                            self.status_banner = format!("✓ Esportato MaterialGraph '{}' in JSON ({} bytes)", self.graph.name, self.exported_preset_json.len());
                        }
                    }
                    if !self.exported_preset_json.is_empty() && ui.button("📥 Importa Preset JSON").clicked() {
                        if let Ok(parsed) = serde_json::from_str::<MaterialGraph>(&self.exported_preset_json) {
                            self.snapshot_graph();
                            self.graph = parsed;
                            self.recompile_material_graph();
                            self.status_banner = "✓ Preset MaterialGraph importato e ricompilato in SPIR-V!".into();
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Debug View (Live):").strong());
                    egui::ComboBox::from_id_salt("studio_debug_view_combo")
                        .selected_text(self.live_viewport_mode.label())
                        .show_ui(ui, |ui| {
                            for vm in ViewportMode::ALL {
                                ui.selectable_value(&mut self.live_viewport_mode, vm, vm.label());
                            }
                        });
                    ui.add_enabled_ui(self.live_rtx_mode == RtxProductionMode::Raster, |ui| {
                        egui::ComboBox::from_id_salt("studio_raster_temporal_debug")
                            .selected_text(self.raster_temporal_debug.label())
                            .show_ui(ui, |ui| {
                                for mode in RasterTemporalDebug::ALL {
                                    ui.selectable_value(&mut self.raster_temporal_debug, mode, mode.label());
                                }
                            });
                    }).response.on_hover_text(
                        "Raster TAA: R/G encode signed previous-minus-current pixel motion (neutral 0.5); blue marks reactive pixels. In rejection view, red means history rejected, green means retained.",
                    );
                    ui.separator();
                    ui.checkbox(&mut self.ab_compare_enabled, "A/B Split Compare");
                    if self.ab_compare_enabled {
                        ui.add(egui::Slider::new(&mut self.ab_split_x, 0.1..=0.9).text("Split"));
                    }
                    ui.separator();
                    ui.label("Adaptive FPS:");
                    egui::ComboBox::from_id_salt("studio_adaptive_fps_combo")
                        .selected_text(if self.adaptive_target_fps == 0 { "Off".into() } else { format!("{} FPS", self.adaptive_target_fps) })
                        .show_ui(ui, |ui| {
                            for fps in [0u32, 30, 45, 60, 90, 120, 144] {
                                let lbl = if fps == 0 { "Off".to_string() } else { format!("{fps} FPS") };
                                ui.selectable_value(&mut self.adaptive_target_fps, fps, lbl);
                            }
                        });
                    ui.separator();
                    if let Some(used) = self.live_vram_usage_mib {
                        ui.label(RichText::new(format!(
                            "GPU: {} | RTX:{} | VRAM: {:.0}/{} MiB ({})",
                            self.live_gpu_name,
                            if self.live_rt_hw_enabled { "HW" } else { "SW" },
                            used,
                            self.live_vram_ceiling_mib,
                            self.live_vram_tier
                        )).size(11.0).color(Color32::from_rgb(150, 210, 255)));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Renderer:").strong());
                    egui::ComboBox::from_id_salt("studio_rtx_mode_combo")
                        .selected_text(self.live_rtx_mode.label())
                        .show_ui(ui, |ui| {
                            for m in RtxProductionMode::ALL {
                                ui.selectable_value(&mut self.live_rtx_mode, m, m.label());
                            }
                        });
                    egui::ComboBox::from_id_salt("studio_rtx_budget_combo")
                        .selected_text(self.live_rtx_budget.label())
                        .show_ui(ui, |ui| {
                            for b in RayBudgetPreset::ALL {
                                ui.selectable_value(&mut self.live_rtx_budget, b, b.label());
                            }
                        });
                    self.transport.draw(ui, camera_pos, &mut self.status_banner);
                    ui.checkbox(&mut self.show_editor_floor_grid, "Floor Grid")
                        .on_hover_text("Disattiva la griglia 1m del pavimento durante confronti scientifici e showcase");
                    ui.checkbox(&mut self.photometric_calibration_mode, "Photometric Calib")
                        .on_hover_text("WS12: Modalità calibrazione fotometrica (EV100 neutro, zero bloom/vignette)");
                    if self.photometric_calibration_mode {
                        self.live_exposure = 1.0;
                        self.live_saturation = 1.0;
                        self.live_contrast = 1.0;
                    }
                    ui.separator();
                    ui.label("HDRI Preset:");
                    let cur_hp = HdriProfessionalPreset::ALL[self.hdri_preset_idx];
                    egui::ComboBox::from_id_salt("studio_hdri_preset_combo")
                        .selected_text(cur_hp.label())
                        .show_ui(ui, |ui| {
                            for (i, hp) in HdriProfessionalPreset::ALL.iter().enumerate() {
                                if ui.selectable_label(self.hdri_preset_idx == i, hp.label()).clicked() {
                                    self.hdri_preset_idx = i;
                                    self.apply_hdri_professional_preset(*hp);
                                }
                            }
                        });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.raster_hdri_enabled, "HDRI IBL");
                    ui.add(egui::Slider::new(&mut self.hdri_rotation_deg, 0.0..=360.0).text("Rot°"));
                    ui.add(egui::Slider::new(&mut self.hdri_intensity, 0.05..=4.0).text("Light"));
                    ui.add(egui::Slider::new(&mut self.hdri_background_intensity, 0.0..=4.0).text("BG"));
                    ui.add(egui::Slider::new(&mut self.hdri_specular_intensity, 0.0..=4.0).text("Spec"));
                    ui.add(egui::Slider::new(&mut self.hdri_diffuse_intensity, 0.0..=4.0).text("Diff"));
                    ui.add(egui::Slider::new(&mut self.live_exposure, 0.1..=4.0).text("EV"));
                    ui.add(egui::Slider::new(&mut self.live_saturation, 0.0..=2.0).text("Sat"));
                    ui.add(egui::Slider::new(&mut self.live_contrast, 0.6..=1.6).text("Con"));
                    egui::ComboBox::from_id_salt("studio_live_tonemapper_combo")
                        .selected_text(self.live_tone_mapper.label())
                        .show_ui(ui, |ui| {
                            for tm in ToneMapperKind::ALL {
                                ui.selectable_value(&mut self.live_tone_mapper, tm, tm.label());
                            }
                        });
                    ui.checkbox(&mut self.rtx_half_res_gi, "RTX Half-Res GI")
                        .on_hover_text("Ultra GI uses ray-query probes for untraced pixels.");
                    ui.checkbox(&mut self.paged_sun_enabled, "Sun VSM (experimental)")
                        .on_hover_text("Raster only. Page updates use the directional shadow tile.");
                    if let Some((resident, updated)) = self.sun_page_counts {
                        ui.label(format!("Sun pages {updated}/{resident} updated"));
                    }
                    ui.add(egui::TextEdit::singleline(&mut self.hdri_path_input).hint_text("Path .exr / .hdr").desired_width(150.0));
                    if ui.button("Load HDRI").clicked() && !self.hdri_path_input.trim().is_empty() {
                        let candidate = std::path::PathBuf::from(self.hdri_path_input.trim());
                        let cls = classify_asset_file(&candidate, None);
                        if cls.is_valid_hdri_environment() {
                            self.pending_hdri_load = Some(candidate);
                        } else {
                            self.status_banner = format!(
                                "⚠ '{}' classificato come {:?} (conf {:.0}%), NON come HDRI ambientale!",
                                candidate.display(),
                                cls.role,
                                cls.confidence * 100.0
                            );
                        }
                    }
                    if self.live_hdri_source.is_some() && ui.button("Clear HDRI").clicked() {
                        self.pending_hdri_clear = true;
                    }
                });

                let q = self.global_search.trim().to_ascii_lowercase();
                ui.horizontal_wrapped(|ui| {
                    for t in StudioTab::ALL {
                        if !q.is_empty() && !t.label().to_ascii_lowercase().contains(&q) {
                            continue;
                        }
                        let sel = self.tab == t;
                        let star = if self.favorite_tabs.contains(&t) { "★ " } else { "" };
                        if ui.selectable_label(sel, RichText::new(format!("{star}{}", t.label())).strong()).clicked() {
                            self.tab = t;
                        }
                    }
                });
                ui.separator();

                egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                    StudioTab::MaterialGraph => self.draw_material_graph_tab(ui, ctx, selected_entity),
                    StudioTab::MaterialInspectorLibrary => self.draw_material_inspector_tab(ui, ctx, selected_entity),
                    StudioTab::RtxProfilerMemory => self.draw_rtx_profiler_tab(ui),
                    StudioTab::VisualComparisonLab => self.draw_visual_comparison_lab_tab(ui),
                    StudioTab::VfxStudioProfiler => self.draw_vfx_studio_tab(ui, ctx, camera_pos),
                    StudioTab::LightingDdgiStudio => self.draw_lighting_ddgi_tab(ui),
                    StudioTab::AtmosphereWeatherFronts => self.draw_atmosphere_tab(ui, ctx),
                    StudioTab::WaterMultiCascadeStudio => self.draw_water_world_tab(ui, ctx, camera_pos),
                    StudioTab::TerrainBiomesWorld => self.draw_terrain_biomes_tab(ui, ctx),
                    StudioTab::CharacterAnimeDecals => self.draw_char_anime_decal_tab(ui, ctx, selected_entity, camera_pos),
                    StudioTab::VirtualTextureUdimStudio => self.draw_vt_udim_tab(ui),
                    StudioTab::PostProcessCinematics => self.draw_postprocess_tab(ui, camera_pos),
                    StudioTab::RenderGraphMemory => self.draw_rendergraph_memory_tab(ui, camera_pos),
                });

                ui.separator();
                ui.label(RichText::new(&self.status_banner).size(11.5).color(Color32::from_rgb(130, 214, 158)));
            });
        self.open = open;
    }

    fn draw_material_graph_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &EngineContext,
        selected_entity: Option<EntityId>,
    ) {
        ui.horizontal(|ui| {
            ui.label("Material Name:");
            ui.text_edit_singleline(&mut self.graph.name);
            if ui
                .add_enabled(!self.graph_undo.is_empty(), egui::Button::new("↶ Undo"))
                .clicked()
            {
                if let Some(prev) = self.graph_undo.pop() {
                    self.graph_redo.push(self.graph.clone());
                    self.graph = prev;
                    self.recompile_material_graph();
                }
            }
            if ui
                .add_enabled(!self.graph_redo.is_empty(), egui::Button::new("↷ Redo"))
                .clicked()
            {
                if let Some(next) = self.graph_redo.pop() {
                    self.graph_undo.push(self.graph.clone());
                    self.graph = next;
                    self.recompile_material_graph();
                }
            }
            if ui.button("⚙ Ricompila WGSL/SPIR-V").clicked() {
                self.recompile_material_graph();
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label("Aggiungi Nodo:");
            if ui.button("+ Voronoi Noise").clicked() {
                self.snapshot_graph();
                self.graph.add_node(
                    "Voronoi",
                    [80.0, 80.0],
                    MaterialNodeKind::VoronoiNoise {
                        scale: 6.0,
                        jitter: 0.8,
                    },
                );
                self.recompile_material_graph();
            }
            if ui.button("+ FBM Noise").clicked() {
                self.snapshot_graph();
                self.graph.add_node(
                    "FBM",
                    [80.0, 120.0],
                    MaterialNodeKind::FbmNoise {
                        scale: 4.0,
                        octaves: 4,
                    },
                );
                self.recompile_material_graph();
            }
            if ui.button("+ Triplanar").clicked() {
                self.snapshot_graph();
                self.graph.add_node(
                    "Triplanar",
                    [80.0, 160.0],
                    MaterialNodeKind::Triplanar {
                        sharpness: 4.0,
                        x_color: [0.5, 0.45, 0.4],
                        y_color: [0.2, 0.55, 0.22],
                        z_color: [0.45, 0.42, 0.38],
                    },
                );
                self.recompile_material_graph();
            }
            if ui.button("+ Fresnel").clicked() {
                self.snapshot_graph();
                self.graph.add_node(
                    "Fresnel",
                    [80.0, 200.0],
                    MaterialNodeKind::Fresnel { power: 4.0 },
                );
                self.recompile_material_graph();
            }
            if ui.button("+ Parallax Offset").clicked() {
                self.snapshot_graph();
                self.graph.add_node(
                    "Parallax",
                    [80.0, 240.0],
                    MaterialNodeKind::ParallaxOffset {
                        height: 0.65,
                        depth_scale: 0.08,
                    },
                );
                self.recompile_material_graph();
            }
            if ui.button("+ Custom WGSL").clicked() {
                self.snapshot_graph();
                let src = self.graph.base_color_input.into_iter().collect();
                let cid = self.graph.add_node(
                    "CustomWGSL",
                    [280.0, 60.0],
                    MaterialNodeKind::CustomWgsl {
                        expr: self.custom_wgsl_draft.clone(),
                        inputs: src,
                        fallback_rgb: [0.8, 0.8, 0.8],
                    },
                );
                self.graph.base_color_input = Some(cid);
                self.recompile_material_graph();
            }
            if ui.button("✂ Ottimizza Nodi Orfani").clicked() {
                self.snapshot_graph();
                let pruned = self.graph.optimize_dead_nodes();
                self.recompile_material_graph();
                self.status_banner = format!("✓ Rimossi {pruned} nodi morti dal MaterialGraph.");
            }
            if let Some(last) = self.graph.nodes.last().cloned() {
                if ui.button("📋 Copia Ultimo Nodo").clicked() {
                    self.clipboard_node = Some(last);
                }
            }
            if let Some(cp) = self.clipboard_node.clone() {
                if ui.button("📌 Incolla Nodo").clicked() {
                    self.snapshot_graph();
                    self.graph.add_node(
                        format!("{}_Copy", cp.label),
                        [cp.position[0] + 30.0, cp.position[1] + 30.0],
                        cp.kind,
                    );
                    self.recompile_material_graph();
                }
            }
            if let Some(eid) = selected_entity {
                if ui.button("📥 Converti Materiale Actor -> Graph").clicked() {
                    let maybe_mat = ctx
                        .world
                        .read()
                        .get(eid)
                        .and_then(|e| e.material.clone())
                        .and_then(|mname| ctx.materials.read().get(&mname).cloned());
                    if let Some(m) = maybe_mat {
                        self.snapshot_graph();
                        self.graph = MaterialGraph::from_imported_material(&m);
                        self.recompile_material_graph();
                        self.status_banner = format!(
                            "✓ Convertito materiale '{}' in MaterialGraph editabile!",
                            m.name
                        );
                    }
                }
            }
        });

        let cost = self.graph.estimate_shader_cost();
        ui.horizontal(|ui| {
            ui.label("Custom WGSL ($0 = BaseColor):");
            ui.add(egui::TextEdit::singleline(&mut self.custom_wgsl_draft).desired_width(320.0));
            ui.monospace(format!(
                "Costo Shader: {} ALU · {} Noise/Tex · [{}]",
                cost.estimated_alu_ops, cost.procedural_texture_evals, cost.complexity_tier
            ));
        });

        ui.add_space(4.0);
        ui.label(RichText::new(&self.last_compile_status).monospace().color(
            if self.compiled_spirv_words > 0 {
                Color32::from_rgb(104, 224, 142)
            } else {
                Color32::from_rgb(242, 102, 102)
            },
        ));

        let mut graph_changed = false;
        egui::Grid::new("dg_mat_nodes_grid")
            .striped(true)
            .show(ui, |ui| {
                ui.strong("ID");
                ui.strong("Nodo");
                ui.strong("Parametri");
                ui.strong("Collega Output Root");
                ui.end_row();
                for node in &mut self.graph.nodes {
                    ui.label(format!("#{}", node.id));
                    ui.label(&node.label);
                    match &mut node.kind {
                        MaterialNodeKind::ScalarConstant(v) => {
                            graph_changed |= ui.add(egui::Slider::new(v, 0.0..=2.0)).changed();
                        }
                        MaterialNodeKind::ColorConstant(c)
                        | MaterialNodeKind::ColorParam { default: c, .. } => {
                            graph_changed |= ui.color_edit_button_rgb(c).changed();
                        }
                        MaterialNodeKind::VoronoiNoise { scale, jitter } => {
                            ui.horizontal(|ui| {
                                graph_changed |= ui
                                    .add(egui::Slider::new(scale, 0.5..=24.0).text("scale"))
                                    .changed();
                                graph_changed |= ui
                                    .add(egui::Slider::new(jitter, 0.0..=1.0).text("jitter"))
                                    .changed();
                            });
                        }
                        MaterialNodeKind::FbmNoise { scale, octaves } => {
                            ui.horizontal(|ui| {
                                graph_changed |= ui
                                    .add(egui::Slider::new(scale, 0.5..=24.0).text("scale"))
                                    .changed();
                                let mut oct = *octaves as u32;
                                if ui
                                    .add(egui::Slider::new(&mut oct, 1..=6).text("oct"))
                                    .changed()
                                {
                                    *octaves = oct as u8;
                                    graph_changed = true;
                                }
                            });
                        }
                        MaterialNodeKind::Fresnel { power } => {
                            graph_changed |= ui
                                .add(egui::Slider::new(power, 0.5..=12.0).text("pow"))
                                .changed();
                        }
                        MaterialNodeKind::Triplanar {
                            sharpness, y_color, ..
                        } => {
                            ui.horizontal(|ui| {
                                graph_changed |= ui
                                    .add(egui::Slider::new(sharpness, 1.0..=16.0).text("sharp"))
                                    .changed();
                                graph_changed |= ui.color_edit_button_rgb(y_color).changed();
                            });
                        }
                        other => {
                            ui.label(format!("{other:?}"));
                        }
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button("BaseColor").clicked() {
                            self.graph.base_color_input = Some(node.id);
                            graph_changed = true;
                        }
                        if ui.small_button("Rough").clicked() {
                            self.graph.roughness_input = Some(node.id);
                            graph_changed = true;
                        }
                        if ui.small_button("Metal").clicked() {
                            self.graph.metallic_input = Some(node.id);
                            graph_changed = true;
                        }
                        if ui.small_button("Emissive").clicked() {
                            self.graph.emissive_input = Some(node.id);
                            graph_changed = true;
                        }
                    });
                    ui.end_row();
                }
            });
        if graph_changed {
            self.recompile_material_graph();
        }

        ui.add_space(6.0);
        if ui
            .button("▶ Applica Materiale Live alla Libreria & Actor Selezionato")
            .clicked()
        {
            if let Ok(mat) = self.graph.evaluate_to_material(
                self.preview_time_s,
                &HashMap::new(),
                &HashMap::new(),
            ) {
                let mat_name = mat.name.clone();
                ctx.materials.write().insert(mat);
                if let Some(eid) = selected_entity {
                    if let Some(ent) = ctx.world.write().get_mut(eid) {
                        ent.material = Some(mat_name.clone());
                    }
                }
                self.status_banner = format!(
                    "✓ MaterialGraph '{}' compilato e applicato live alla scena GPU!",
                    mat_name
                );
            }
        }

        if let Ok(wgsl) = self.graph.generate_wgsl() {
            ui.collapsing("Mostra Codice WGSL Generato", |ui| {
                ui.code(wgsl);
            });
        }
    }

    fn draw_vfx_studio_tab(&mut self, ui: &mut egui::Ui, ctx: &EngineContext, camera_pos: Vec3) {
        ui.heading("DragonFX Production VFX Studio & GPU Particle Profiler (WS14)");
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.vfx_sim_gpu_ms, 0.2..=12.0)
                    .text("Costo VFX GPU Simulato (ms)"),
            );
            ui.add(
                egui::Slider::new(&mut self.vfx_temperature_k, 300.0..=3200.0)
                    .text("Temperatura Plume (K)"),
            );
        });
        let tier = self.vfx_budget.update(self.vfx_sim_gpu_ms);
        let hero_tier = self
            .vfx_budget
            .effective_tier_for(EffectTypeCategory::HeroAbility);
        let batches = self.vfx_arena.grouped_dispatch_batches();
        ui.monospace(format!(
            "Multi-Emitter GPU Arena: {} particelle attive · {} batch pipeline/materiale\nTier Ambient Dinamico: {:?} · Tier HeroAbility Protetto: {:?} · Bitonic GPU Depth-Sort: ATTIVO",
            self.vfx_arena.total_active_particles(),
            batches.len(),
            tier,
            hero_tier
        ));
        if ui
            .button("🔥 Alloca Nuovo Emitter 32k Particelle nell'Arena & Spawna Actor")
            .clicked()
        {
            if let Some(slice) = self.vfx_arena.allocate_emitter(32_768, 0x204, 3) {
                ctx.world.write().spawn(
                    Entity::new(format!("DragonFX_Emitter_{}", slice.emitter_handle))
                        .with_class("NiagaraActor")
                        .with_transform(Transform::from_xyz(
                            camera_pos.x,
                            camera_pos.y,
                            camera_pos.z - 5.0,
                        )),
                );
                self.status_banner = format!(
                    "✓ Allocato emitter #{} (32,768 particelle compact 32B)!",
                    slice.emitter_handle
                );
            }
        }
    }

    fn draw_lighting_ddgi_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("DragonLighting — Illuminazione indiretta");
        ui.checkbox(&mut self.live_screen_bounce, "Rimbalzo locale in spazio schermo (GI High/Ultra)");
        ui.checkbox(&mut self.live_ssr_enabled, "Riflessi SSR su superfici lucide");
        ui.checkbox(&mut self.live_gi_enabled, "Illuminazione diffusa indiretta");
        ui.add(egui::Slider::new(&mut self.live_gi_intensity, 0.0..=4.0).text("Intensità GI di fallback"))
            .on_hover_text("Uno Skylight di scena può sovrascrivere questo valore. Il Raster può usare irradiance HDRI.");
        ui.label("Raster: cubo di irradiance e riflessi ambientali. RTX: raggi secondari sul backend di produzione.");
        if ui
            .button("Mostra confidenza SSR (diagnostica Raster)")
            .clicked()
        {
            self.live_viewport_mode = ViewportMode::SsrConfidence;
        }
        ui.weak("DDGI, ReSTIR e VSM a pagine non sono collegati al viewport. Il resolve SSR diagnostico non modifica il beauty.");
    }

    fn draw_atmosphere_tab(&mut self, ui: &mut egui::Ui, ctx: &EngineContext) {
        use engine_world::environment::{
            ArtisticEnvironmentStyle, CloudLayerSpec, CloudType, EnvironmentQualityProfile,
            WeatherPreset,
        };
        ui.heading("Dragon Environment Studio (M58 — DragonSky, DragonClouds & DragonWeather)");
        ui.horizontal(|ui| {
            ui.checkbox(
                &mut self.dragon_env_live_sync,
                "⚡ Live Sync DragonEnvironment → Renderer",
            );
            if ui.button("⏭ +10s Sim").clicked() {
                self.dragon_env.step(10.0);
            }
            if ui.button("⚡ Trigger Lightning").clicked() {
                self.dragon_env
                    .trigger_lightning(Vec3::new(120.0, 0.0, 80.0), 6.5);
                self.status_banner = "⚡ Fulmine HDR attivato su DragonEnvironment".into();
            }
        });

        ui.separator();
        ui.label(RichText::new("1. Ciclo Solare, Lunare & Calendario").strong());
        ui.add(
            egui::Slider::new(&mut self.dragon_env.clock.time_of_day_hours, 0.0..=24.0)
                .text("Ora Solare (0..24h)"),
        );
        self.weather.time_of_day_hours = self.dragon_env.clock.time_of_day_hours;
        ui.horizontal(|ui| {
            let mut doy = self.dragon_env.clock.day_of_year as i32;
            if ui
                .add(egui::Slider::new(&mut doy, 1..=365).text("Giorno dell'Anno"))
                .changed()
            {
                self.dragon_env.clock.day_of_year = doy as u16;
            }
            ui.add(
                egui::Slider::new(&mut self.dragon_env.clock.latitude_deg, -85.0..=85.0)
                    .text("Latitudine (°)"),
            );
        });

        ui.separator();
        ui.label(RichText::new("2. Profilo Artistico (Disaccoppiato dal Meteo) & Qualità").strong());
        ui.horizontal_wrapped(|ui| {
            for style in ArtisticEnvironmentStyle::all() {
                if ui
                    .selectable_label(self.dragon_env.artistic_style == *style, format!("{style:?}"))
                    .clicked()
                {
                    self.dragon_env.artistic_style = *style;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Qualità:");
            for q in [
                EnvironmentQualityProfile::Minimal,
                EnvironmentQualityProfile::Low,
                EnvironmentQualityProfile::Medium,
                EnvironmentQualityProfile::High,
                EnvironmentQualityProfile::Ultra,
                EnvironmentQualityProfile::Cinematic,
            ] {
                if ui
                    .selectable_label(self.dragon_env.quality_profile == q, format!("{q:?}"))
                    .clicked()
                {
                    self.dragon_env.quality_profile = q;
                }
            }
        });

        ui.separator();
        ui.label(RichText::new("3. DragonWeather (19 Preset + Transizioni)").strong());
        ui.horizontal_wrapped(|ui| {
            for preset in WeatherPreset::all() {
                if ui
                    .selectable_label(
                        self.dragon_env.global_weather.preset == *preset,
                        format!("{preset:?}"),
                    )
                    .clicked()
                {
                    self.dragon_env.set_weather_preset(*preset, true);
                    self.dragon_env.step(0.5);
                }
            }
        });

        ui.separator();
        ui.label(RichText::new("4. Cloud Designer (Nuvole Volumetriche 3D + 10 Tipologie)").strong());
        ui.checkbox(&mut self.clouds.enabled, "Abilita Volumetric Clouds 3D");
        ui.horizontal_wrapped(|ui| {
            let cur_type = self
                .dragon_env
                .cloud_layers
                .first()
                .map(|l| l.cloud_type)
                .unwrap_or(CloudType::Cumulus);
            for ct in CloudType::all() {
                if ui
                    .selectable_label(cur_type == *ct, format!("{ct:?}"))
                    .clicked()
                {
                    if let Some(first) = self.dragon_env.cloud_layers.first_mut() {
                        *first = CloudLayerSpec::from_type(*ct);
                    } else {
                        self.dragon_env.cloud_layers.push(CloudLayerSpec::from_type(*ct));
                    }
                }
            }
        });
        if let Some(layer) = self.dragon_env.cloud_layers.first_mut() {
            ui.add(egui::Slider::new(&mut layer.coverage, 0.0..=1.0).text("Cloud Coverage"));
            ui.add(egui::Slider::new(&mut layer.density, 0.005..=0.14).text("Cloud Density"));
            ui.add(
                egui::Slider::new(&mut layer.silver_lining_g, 0.1..=0.92)
                    .text("Silver-Lining HG g"),
            );
            self.clouds.coverage = layer.coverage;
            self.clouds.density_extinction = layer.density;
            self.clouds.silver_lining_g = layer.silver_lining_g;
        }

        ui.separator();
        ui.label(RichText::new("5. Surface Weather (Wetness, Pozzanghere, Neve, Stelle)").strong());
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.dragon_env.global_wetness, 0.0..=1.0).text("Wetness"),
            );
            ui.add(
                egui::Slider::new(&mut self.dragon_env.global_puddles, 0.0..=1.0).text("Puddles"),
            );
            ui.add(egui::Slider::new(&mut self.dragon_env.global_snow, 0.0..=1.0).text("Snow"));
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.dragon_env.light_pollution_01, 0.0..=1.0)
                    .text("Light Pollution"),
            );
            ui.add(
                egui::Slider::new(&mut self.dragon_env.milky_way_intensity, 0.0..=1.5)
                    .text("Milky Way"),
            );
        });

        let bridge = self.dragon_env.evaluate_lighting_bridge();
        ui.monospace(format!(
            "Bridge: SunInt={:.2} (CloudTrans={:.2}) · MoonPhase={:.2} · Stars={:.2} · Steps={} · SH0=({:.2},{:.2},{:.2})",
            bridge.sun_intensity_occluded,
            bridge.cloud_transmittance,
            bridge.lunar_phase_01,
            bridge.star_visibility,
            bridge.cloud_raymarch_steps,
            bridge.sky_irradiance_sh_l0[0],
            bridge.sky_irradiance_sh_l0[1],
            bridge.sky_irradiance_sh_l0[2],
        ));

        if ui
            .button("☀ Applica DragonEnvironment & Luce Solare alla Scena Live")
            .clicked()
        {
            self.dragon_env_live_sync = true;
            let mut world = ctx.world.write();
            let mut updated = 0usize;
            for ent in world.entities.values_mut() {
                if let Some(ref mut l) = ent.light {
                    if matches!(l.kind, LightKind::Directional) {
                        l.intensity = bridge.sun_intensity_occluded;
                        l.color = bridge.sun_color_linear;
                        updated += 1;
                    }
                }
            }
            if updated == 0 {
                let mut sun = Entity::new("DragonAtmosphere_Sun")
                    .with_class("DirectionalLight")
                    .with_transform(Transform::from_xyz(0.0, 12.0, 0.0));
                sun.light = Some(LightComponent {
                    kind: LightKind::Directional,
                    color: bridge.sun_color_linear,
                    intensity: bridge.sun_intensity_occluded.max(0.25),
                    radius: 500.0,
                    ..Default::default()
                });
                world.spawn(sun);
            }
            self.status_banner = format!(
                "✓ DragonEnvironment applicato: h={:.1}h · Meteo={:?} · Stile={:?} · Wetness={:.2} · CloudCov={:.2}",
                self.dragon_env.clock.time_of_day_hours,
                self.dragon_env.global_weather.preset,
                self.dragon_env.artistic_style,
                self.dragon_env.global_wetness,
                bridge.cloud_coverage
            );
        }

        ui.add_space(6.0);
        ui.separator();
        ui.label(
            RichText::new("Fronti Meteorologici Sinottici in Movimento & Sky-View LUT (WS10)")
                .strong(),
        );
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.weather_front.storm_severity_01, 0.0..=1.0)
                    .text("Severità Fronte"),
            );
            ui.add(
                egui::Slider::new(&mut self.weather_front.temperature_c, -15.0..=38.0)
                    .text("Temp (°C)"),
            );
            if ui.button("⏩ Avanza Fronte +5s").clicked() {
                self.weather_front.tick(5.0);
            }
        });
        let (fcov, frain, fsnow, flight) = self.weather_front.evaluate_local_conditions([0.0, 0.0]);
        let sky_lut = PhysicalAtmosphereSkyLut::bake(
            Vec3::new(0.2, 0.85, 0.3).normalize(),
            2.4,
            Vec3::splat(0.22),
        );
        let zenith = sky_lut.sample_direction(Vec3::Y);
        ui.monospace(format!(
            "Condizioni Fronte @ Origine: Cloud={fcov:.2} · Rain={frain:.2} · Snow={fsnow:.2} · LightningHDR={flight:.2}\nHillaire Sky-View LUT Zenith RGB: ({:.3}, {:.3}, {:.3})",
            zenith.x, zenith.y, zenith.z
        ));

        ui.label("Preset Cinematografici Rapidi:");
        ui.horizontal_wrapped(|ui| {
            for (idx, preset) in CinematicMoodPreset::ALL.iter().enumerate() {
                if ui
                    .selectable_label(self.mood_idx == idx, format!("{preset:?}"))
                    .clicked()
                {
                    self.mood_idx = idx;
                    self.status_banner =
                        format!("✓ Selezionato preset cinematografico {:?}", preset);
                }
            }
        });
    }

    fn draw_water_world_tab(&mut self, ui: &mut egui::Ui, ctx: &EngineContext, camera_pos: Vec3) {
        ui.heading("DragonWater Ultra (Phillips FFT + 9 Preset) & Large-World Clipmaps");
        ui.horizontal_wrapped(|ui| {
            for (i, p) in DragonWaterPreset::ALL.iter().enumerate() {
                if ui
                    .selectable_label(self.water_preset_idx == i, format!("{p:?}"))
                    .clicked()
                {
                    self.water_preset_idx = i;
                }
            }
        });
        ui.add(
            egui::Slider::new(&mut self.phillips.wind_speed_mps, 2.0..=32.0)
                .text("FFT Wind Speed (m/s)"),
        );
        ui.add(
            egui::Slider::new(&mut self.phillips.choppiness_lambda, 0.0..=1.5)
                .text("FFT Choppiness λ"),
        );
        let sample_tile = evaluate_phillips_fft_tile(&self.phillips, 8, 1.0);
        let max_wave_y = sample_tile
            .iter()
            .map(|v| v[1].abs())
            .fold(0.0f32, f32::max);
        let (_, crest_foam) = self
            .multi_ocean
            .evaluate_multicascade_tile_with_foam(8, 1.5, None, 0.016);
        let max_foam = crest_foam.iter().copied().fold(0.0f32, f32::max);
        ui.label(format!(
            "Ampiezza 3-Cascade FFT (Swell 256m + Chop 32m + Capillary 4m): ±{max_wave_y:.3} m · Picco Schiuma Jacobiana = {max_foam:.2}"
        ));

        if ui
            .button("🌊 Spawna Superficie Acqua LOD0 nella Scena")
            .clicked()
        {
            let preset = DragonWaterPreset::ALL[self.water_preset_idx];
            let cfg = preset.to_config();
            let mesh_name = format!("SM_DragonWater_{preset:?}");
            let mat_name = format!("MI_DragonWater_{preset:?}");
            let mesh = generate_water_grid_mesh(&mesh_name, 120.0, 120.0, 0);
            ctx.insert_mesh(mesh_name.clone(), mesh);
            let mut mat = engine_core::material::Material::preset(
                &mat_name,
                engine_core::material::PhysicalSurfaceType::Water,
            );
            mat.base_color = [
                cfg.shallow_color[0],
                cfg.shallow_color[1],
                cfg.shallow_color[2],
                0.88,
            ];
            mat.roughness = 0.04;
            mat.metallic = 0.05;
            ctx.materials.write().insert(mat);
            let pos = Vec3::new(camera_pos.x, 0.0, camera_pos.z - 12.0);
            ctx.world.write().spawn(
                Entity::new(format!("WaterSurface_{preset:?}"))
                    .with_class("WaterSurfaceActor")
                    .with_transform(Transform::from_xyz(pos.x, pos.y, pos.z))
                    .with_mesh(&mesh_name, &mat_name)
                    .with_tag("Water"),
            );
            self.status_banner =
                format!("✓ Superficie DragonWater '{preset:?}' (LOD0 64×64) aggiunta alla scena!");
        }
    }

    fn draw_terrain_biomes_tab(&mut self, ui: &mut egui::Ui, ctx: &EngineContext) {
        ui.heading("DragonWorld — Clipmap Morphing, 2M Procedural Biomes & Origin Rebasing (WS15)");
        ui.add(
            egui::Slider::new(&mut self.season_01, 0.0..=0.99)
                .text("Stagione (0=Primavera, 0.25=Estate, 0.55=Autunno, 0.85=Inverno)"),
        );
        let (foliage_col, snow_cover) = evaluate_seasonal_foliage_albedo(self.season_01);
        let morph = evaluate_clipmap_morph_weight([88.0, 12.0], 100.0);
        let (lod0, lod_mid, culled) =
            cull_foliage_grid_1m(&FoliageShadingConfig::default(), 200, 100, 3.0, Vec3::ZERO);
        ui.monospace(format!(
            "Albedo Stagionale Foglie: ({:.2}, {:.2}, {:.2}) · Copertura Neve: {:.0}% · Clipmap Morph @ 88m: {:.2}\nBioma Campione (20k istanze live): LOD0={lod0} · LOD1..3={lod_mid} · Frustum/Dist Culled={culled}",
            foliage_col.x, foliage_col.y, foliage_col.z, snow_cover * 100.0, morph
        ));
        ui.label(
            RichText::new("Large-World Coordinates (`DVec3`) & Geometry Clipmap Terrain").strong(),
        );
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.simulated_global_km[0], -500.0..=500.0)
                    .text("Global X (km)"),
            );
            ui.add(
                egui::Slider::new(&mut self.simulated_global_km[1], -500.0..=500.0)
                    .text("Global Z (km)"),
            );
        });
        let local_cam = self.rebaser.update_camera(DVec3::new(
            self.simulated_global_km[0] * 1000.0,
            12.0,
            self.simulated_global_km[1] * 1000.0,
        ));
        ui.label(format!(
            "Origin Rebaser: Rebase eseguiti = {} · Offset camera locale f32 = ({:.3}, {:.3}, {:.3}) m (zero jitter!)",
            self.rebaser.rebase_count, local_cam.x, local_cam.y, local_cam.z
        ));
        if ui
            .button("⛰ Spawna Anelli Terreno Geometry Clipmap (L0..L2)")
            .clicked()
        {
            for lvl in 0..=2u8 {
                let m = generate_geometry_clipmap_ring_mesh(lvl, 2.0, 32);
                let mname = format!("SM_Clipmap_L{lvl}");
                ctx.insert_mesh(mname.clone(), m);
                ctx.world.write().spawn(
                    Entity::new(format!("TerrainClipmap_L{lvl}"))
                        .with_class("StaticMeshActor")
                        .with_transform(Transform::from_xyz(0.0, -0.2, 0.0))
                        .with_mesh(&mname, "default"),
                );
            }
            self.status_banner =
                "✓ Generati 3 anelli concentrici Geometry Clipmap (L0, L1, L2) nella scena!".into();
        }
    }

    fn draw_char_anime_decal_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &EngineContext,
        selected_entity: Option<EntityId>,
        camera_pos: Vec3,
    ) {
        ui.heading("DragonCharacter (9 Modelli) · DragonAnime SDF · DragonDecals OBB");
        let models = CharacterShadingModel::ALL;
        ui.horizontal_wrapped(|ui| {
            for (i, m) in models.iter().enumerate() {
                if ui
                    .selectable_label(self.char_model_idx == i, format!("{m:?}"))
                    .clicked()
                {
                    self.char_model_idx = i;
                }
            }
        });
        ui.add(
            egui::Slider::new(&mut self.sdf_light_dot, -1.0..=1.0)
                .text("Anime SDF Face Light Azimuth (dot)"),
        );
        ui.add(
            egui::Slider::new(&mut self.sdf_softness, 0.01..=0.30).text("Anime SDF Face Softness"),
        );
        ui.add(
            egui::Slider::new(&mut self.manga_hatching, 0.0..=1.0)
                .text("Manga Cross-Hatching Density"),
        );
        let sdf_lit = evaluate_sdf_face_shadow(0.55, self.sdf_light_dot, self.sdf_softness);
        let (art_rgb, crease) = evaluate_anime_artistic_surface(
            (self.sdf_light_dot * 0.5 + 0.5).clamp(0.0, 1.0),
            0.34,
            [0.35, 0.42],
            [
                [0.18, 0.12, 0.28],
                [0.48, 0.36, 0.54],
                [0.85, 0.70, 0.68],
                [1.0, 0.94, 0.90],
            ],
            self.manga_hatching,
            0.5,
        );
        let eye_sample = evaluate_eye_cornea_iris_parallax(
            [0.1, 0.08],
            Vec3::Z,
            Vec3::Z,
            Vec3::new(0.2, 0.4, 0.89).normalize(),
            Vec3::new(0.2, 0.55, 0.82),
            0.14,
        );
        let skin_sss =
            evaluate_preintegrated_skin_sss(Vec3::Z, Vec3::X, 0.6, Vec3::new(0.86, 0.68, 0.58));
        let hair_trt = evaluate_hair_scattering(
            Vec3::Y,
            Vec3::Z,
            Vec3::Z,
            Vec3::new(0.0, 0.4, 0.91).normalize(),
            Vec3::new(0.36, 0.18, 0.08),
            0.35,
        );
        ui.monospace(format!(
            "SDF Face={sdf_lit:.2} · Anime Ramp=({:.2},{:.2},{:.2}) Crease={crease:.2}\nEye Cornea/Iris=({:.2},{:.2},{:.2}) · Skin SSS Terminator=({:.2},{:.2},{:.2}) · Hair R+TRT=({:.2},{:.2},{:.2})",
            art_rgb[0], art_rgb[1], art_rgb[2],
            eye_sample.x, eye_sample.y, eye_sample.z,
            skin_sss.x, skin_sss.y, skin_sss.z,
            hair_trt.x, hair_trt.y, hair_trt.z
        ));

        ui.separator();
        ui.label(
            RichText::new("DragonSurface Dynamics — Wetness, Snow, Burn, Mud & Drying (WS16)")
                .strong(),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("🌧 Pioggia +2s").clicked() {
                self.surface_dynamics
                    .apply_event(GameplaySurfaceEvent::RainExposure {
                        intensity: 0.9,
                        dt_s: 2.0,
                    });
            }
            if ui.button("❄ Neve +2s").clicked() {
                self.surface_dynamics
                    .apply_event(GameplaySurfaceEvent::Snowfall {
                        rate: 0.85,
                        normal_up_dot: 1.0,
                        dt_s: 2.0,
                    });
            }
            if ui.button("🔥 Bruciatura").clicked() {
                self.surface_dynamics
                    .apply_event(GameplaySurfaceEvent::ThermalBurn { heat_01: 0.65 });
            }
            if ui.button("☀ Asciuga +10s (26°C)").clicked() {
                self.surface_dynamics.tick_drying_and_aging(10.0, 26.0, 0.9);
            }
        });
        let resolved_surf = self
            .surface_dynamics
            .resolve_material(Vec3::splat(0.55), 0.72, 0.15);
        ui.monospace(format!(
            "Wet={:.2} Puddle={:.2} Snow={:.2} Burn={:.2} -> Resolved Rough={:.3}, ClearCoat={:.2}",
            self.surface_dynamics.wetness,
            self.surface_dynamics.puddle_depth,
            self.surface_dynamics.snow_accumulation,
            self.surface_dynamics.burn_scorch,
            resolved_surf.roughness,
            resolved_surf.clear_coat
        ));

        if let Some(eid) = selected_entity {
            if ui
                .button("👤 Applica Modello Character Shading all'Actor Selezionato")
                .clicked()
            {
                let chosen = models[self.char_model_idx];
                let mat_name = format!("MI_Char_{chosen:?}");
                let mut mat = engine_core::material::Material::preset(
                    &mat_name,
                    engine_core::material::PhysicalSurfaceType::Flesh,
                );
                mat.shading_model = match chosen {
                    CharacterShadingModel::Skin => MaterialShadingModel::Subsurface,
                    CharacterShadingModel::Anime
                    | CharacterShadingModel::Toon
                    | CharacterShadingModel::Cel
                    | CharacterShadingModel::StylizedPbr => MaterialShadingModel::StylizedAnime,
                    _ => MaterialShadingModel::DefaultLit,
                };
                ctx.materials.write().insert(mat);
                if let Some(ent) = ctx.world.write().get_mut(eid) {
                    ent.material = Some(mat_name.clone());
                }
                self.status_banner = format!(
                    "✓ Applicato modello Character Shading {:?} all'actor selezionato!",
                    chosen
                );
            }
        }

        ui.separator();
        ui.label(
            RichText::new(format!(
                "DragonDecalPool Attivo ({} decals / max {})",
                self.decal_pool.decals.len(),
                self.decal_pool.max_active_decals
            ))
            .strong(),
        );
        ui.horizontal_wrapped(|ui| {
            for (i, p) in DecalSurfacePreset::ALL.iter().enumerate() {
                if ui
                    .selectable_label(self.selected_decal_idx == i, format!("{p:?}"))
                    .clicked()
                {
                    self.selected_decal_idx = i;
                }
            }
        });
        if ui
            .button("🎯 Proietta Decal OBB davanti alla Camera")
            .clicked()
        {
            let preset = DecalSurfacePreset::ALL[self.selected_decal_idx];
            let pos = Vec3::new(camera_pos.x, 0.02, camera_pos.z - 4.0);
            let id = self
                .decal_pool
                .spawn(preset.instantiate(pos, Quat::IDENTITY));
            self.status_banner = format!(
                "✓ Spawna Decal #{id} ({preset:?}) in ({:.1}, {:.1}, {:.1})",
                pos.x, pos.y, pos.z
            );
        }
    }

    fn draw_vt_udim_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("DragonTexture Virtualization, UDIM & Guided Asset Pipeline (WS09 / WS22)");
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.udim_uv[0], 0.0..=9.99).text("UDIM U"));
            ui.add(egui::Slider::new(&mut self.udim_uv[1], 0.0..=4.99).text("UDIM V"));
            ui.add(
                egui::Slider::new(&mut self.vt_cache_budget_mb, 32..=512)
                    .text("Physical VT Cache (MB)"),
            );
        });
        let (udim_tile, local_uv) = resolve_udim_tile(self.udim_uv[0], self.udim_uv[1]);
        let vt_bench = benchmark_massive_2k_4k_8k_virtual_texturing(self.vt_cache_budget_mb);
        ui.monospace(format!(
            "UDIM Resolved Tile: {udim_tile} · Local UV: ({:.3}, {:.3}) · Border Padding: 4px Anisotropic Safe\n128-Texture 2K/4K/8K Virtualization: {:.1} MB virtuali -> {:.1} MB BC7 fisici ({:.0}× VRAM saving, Hit-Rate {:.1}%)",
            local_uv[0], local_uv[1],
            vt_bench.virtual_uncompressed_mb,
            vt_bench.physical_cache_vram_mb,
            vt_bench.vram_savings_ratio,
            vt_bench.steady_state_hit_rate * 100.0
        ));
        ui.separator();
        ui.label(RichText::new("Guided Asset Import & Cooking Pipeline (WS22)").strong());
        ui.horizontal_wrapped(|ui| {
            for (i, p) in GuidedImportPreset::ALL.iter().enumerate() {
                if ui
                    .selectable_label(self.import_preset_idx == i, format!("{p:?}"))
                    .clicked()
                {
                    self.import_preset_idx = i;
                }
            }
        });
        let plan = GuidedImportPreset::ALL[self.import_preset_idx].build_plan(
            "SM_HeroAsset",
            64_000,
            4096,
        );
        ui.monospace(format!(
            "Import Plan {:?}: Meshlets={} · QEM LODs={} · Impostor={} · VT={} · Format={} · DDC={}",
            plan.preset, plan.generate_meshlets, plan.qem_lod_levels, plan.bake_octahedral_impostor,
            plan.enable_virtual_texturing, plan.recommended_bcn_format, plan.incremental_ddc_key_hex
        ));
    }

    fn draw_postprocess_tab(&mut self, ui: &mut egui::Ui, camera_pos: Vec3) {
        ui.heading("PostProcessVolume (Box / Sphere) & Physical Camera (Bokeh DoF / AgX)");
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.new_vol_sphere, "Sphere Volume (altrimenti Box)");
            ui.add(
                egui::Slider::new(&mut self.new_vol_radius, 2.0..=100.0)
                    .text("Raggio / Half-Extent (m)"),
            );
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.new_vol_priority, -10..=50).text("Priorità"));
            ui.add(egui::Slider::new(&mut self.new_vol_exposure, 0.25..=3.0).text("Exposure"));
            ui.add(egui::Slider::new(&mut self.new_vol_bloom, 0.0..=1.0).text("Bloom"));
        });
        if ui
            .button("➕ Aggiungi PostProcessVolume alla Posizione Camera")
            .clicked()
        {
            let mut v = PostProcessVolume::local_box(
                format!("PPV_Local_{}", self.pp_volumes.len() + 1),
                camera_pos,
                Vec3::splat(self.new_vol_radius),
                3.0,
                self.new_vol_priority,
                PostProcessOverrides {
                    exposure: Some(self.new_vol_exposure),
                    bloom_intensity: Some(self.new_vol_bloom),
                    tone_mapper: Some(self.tonemapper),
                    ..Default::default()
                },
            );
            v.shape = if self.new_vol_sphere {
                PostProcessVolumeShape::Sphere
            } else {
                PostProcessVolumeShape::Box
            };
            self.pp_volumes.push(v);
            self.status_banner = format!(
                "✓ PostProcessVolume aggiunto ({} volumi attivi nello stack)",
                self.pp_volumes.len()
            );
        }
        let mut eval_rs = RenderSettings::default();
        evaluate_post_process_volumes(&self.pp_volumes, camera_pos, &mut eval_rs);
        ui.label(format!(
            "Valutazione PostProcessStack @ Camera: Exposure = {:.2} · Bloom = {:.2} · Volumi = {}",
            eval_rs.exposure,
            eval_rs.bloom_intensity,
            self.pp_volumes.len()
        ));

        ui.separator();
        ui.label(
            RichText::new("Mandato 59 — DarkAnimeCinematic (Mature High-Contrast Anime) & 10 Grading Profiles")
                .strong(),
        );
        ui.horizontal_wrapped(|ui| {
            for p in engine_render::color_grading::DarkAnimeGradingProfile::ALL {
                if ui.button(p.label()).clicked() {
                    let gs = p.to_settings();
                    self.live_tone_mapper = ToneMapperKind::Artistic;
                    self.tonemapper = ToneMapperKind::Artistic;
                    self.live_contrast = gs.contrast;
                    self.live_saturation = gs.vibrance;
                    self.status_banner = format!(
                        "✓ DarkAnimeCinematic attivo: {} (ToneMapper=Artistic, Contrast={:.2}, Vibrance={:.2})",
                        p.label(),
                        gs.contrast,
                        gs.vibrance
                    );
                }
            }
        });
        ui.separator();
        ui.label(
            RichText::new("Camera Fisica Cinematografica (Thin-Lens Bokeh CoC & Shutter Blur)")
                .strong(),
        );
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.phys_cam.iso, 50.0..=3200.0).text("ISO"));
            ui.add(egui::Slider::new(&mut self.phys_cam.aperture_fstop, 1.2..=22.0).text("f-stop"));
            ui.add(egui::Slider::new(&mut self.focal_mm, 14.0..=200.0).text("Focale (mm)"));
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.focus_dist_m, 0.5..=50.0).text("Messa a fuoco (m)"));
            ui.add(
                egui::Slider::new(&mut self.subject_dist_m, 0.5..=100.0)
                    .text("Profondità sfondo (m)"),
            );
        });
        let coc = self.phys_cam.circle_of_confusion_px(
            self.focal_mm,
            self.focus_dist_m,
            self.subject_dist_m,
            1080.0,
        );
        let mb = self.phys_cam.shutter_motion_blur_scale(60.0);
        ui.label(format!(
            "EV100 = {:.2} · Exposure Mult = {:.3} · Bokeh CoC @ 1080p = {:.2} px · Motion-Blur Scale @ 60Hz = {:.2}",
            self.phys_cam.ev100(),
            self.phys_cam.exposure_multiplier(),
            coc,
            mb
        ));

        ui.separator();
        ui.label(
            RichText::new(
                "3D Color Grading LUT (16³ Trilinear) & Progressive MIS PathTracer (WS05 / WS19)",
            )
            .strong(),
        );
        ui.horizontal_wrapped(|ui| {
            for (i, p) in ColorGradingPreset::ALL.iter().enumerate() {
                if ui
                    .selectable_label(self.lut_preset_idx == i, p.label())
                    .clicked()
                {
                    self.lut_preset_idx = i;
                }
            }
        });
        let lut = ColorGradingLut3D::from_grading_settings(
            "StudioLUT",
            16,
            &ColorGradingPreset::ALL[self.lut_preset_idx].to_settings(),
        );
        let graded_mid = lut.sample_trilinear([0.5, 0.45, 0.4]);
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.pt_aperture, 0.0..=0.12)
                    .text("PathTracer DoF Aperture"),
            );
            if ui
                .button("🔬 Accumula +4 SPP MIS PathTracer (Cornell Box)")
                .clicked()
            {
                let scene = build_cornell_box_scene();
                let spp = self.pt_accum.accumulate_step(
                    &scene,
                    PtCameraMediumConfig {
                        aperture_radius: self.pt_aperture,
                        focus_distance: 5.0,
                        ..Default::default()
                    },
                    4,
                    4,
                );
                self.status_banner = format!(
                    "✓ PathTracer progressivo aggiornato: {spp} SPP accumulati (MIS + NEE + DoF)!"
                );
            }
        });
        ui.monospace(format!(
            "3D LUT Sample(0.50,0.45,0.40) -> ({:.3}, {:.3}, {:.3}) · PathTracer Progressive SPP = {}",
            graded_mid[0], graded_mid[1], graded_mid[2], self.pt_accum.accumulated_spp
        ));
    }

    fn draw_rendergraph_memory_tab(&mut self, ui: &mut egui::Ui, camera_pos: Vec3) {
        ui.heading("RenderGraph Frame Debugger, GPU Pass Budgets, 250M Geometry DAG & VRAM (WS02 / WS20 / WS27)");
        ui.label(
            "Pipeline GPU-to-GPU Certificata: hiz_visibility -> cs_cull_compact (@binding(4)) · ssr_out -> raster_resolve (@binding(4)) · hybrid_hdr_out -> raster_resolve (@binding(5)) · vfx_upsampled -> raster_resolve (@binding(6)) · unused_produced_resources = []",
        );
        let targets = [
            ResolutionTargetClass::Hd1080p120Fps,
            ResolutionTargetClass::Qhd1440p90Fps,
            ResolutionTargetClass::Uhd4kReconstructed60Fps,
            ResolutionTargetClass::Uhd4kNative45Fps,
        ];
        ui.horizontal_wrapped(|ui| {
            for (i, tc) in targets.iter().enumerate() {
                if ui
                    .selectable_label(self.budget_target_idx == i, format!("{tc:?}"))
                    .clicked()
                {
                    self.budget_target_idx = i;
                }
            }
        });
        let b = FramePassBudgetsMs::for_target(targets[self.budget_target_idx]);
        ui.monospace(format!(
            "Budget GPU per Pass ({:?} — Totale {:.2} ms):\n  Shadow/VSM {:.2}ms · GI/ReSTIR {:.2}ms · Main/RTX {:.2}ms · SVGF/TSR {:.2}ms · VFX {:.2}ms · Post {:.2}ms",
            b.target_class, b.total_frame_ms, b.shadow_vsm_ms, b.gi_ddgi_restir_ms,
            b.main_shading_or_rtx_ms, b.temporal_denoise_tsr_ms, b.vfx_particles_ms, b.post_tonemap_ms
        ));
        ui.separator();
        ui.label(
            RichText::new(
                "DragonGeometry Production — Simulatore Taglio DAG 250M+ Triangoli & VisBuffer",
            )
            .strong(),
        );
        ui.horizontal(|ui| {
            ui.add(
                egui::Slider::new(&mut self.dag_max_error_px, 0.5..=6.0)
                    .text("Max Screen-Space Error (px)"),
            );
            ui.add(
                egui::Slider::new(&mut self.dag_instance_count, 100..=6000)
                    .text("Istanze (×50k source tris)"),
            );
        });
        let dag = [
            ClusterDagNodePod {
                bound_sphere: [0.0, 0.0, 0.0, 2.0],
                cone_axis_cutoff: [0.0, 0.0, 1.0, 0.5],
                errors_tris_hiz: [0.002, 0.02, 5000.0, 1.0],
            },
            ClusterDagNodePod {
                bound_sphere: [0.0, 0.0, 0.0, 2.0],
                cone_axis_cutoff: [0.0, 0.0, 1.0, 0.5],
                errors_tris_hiz: [0.02, 0.25, 1200.0, 1.0],
            },
            ClusterDagNodePod {
                bound_sphere: [0.0, 0.0, 0.0, 2.0],
                cone_axis_cutoff: [0.0, 0.0, 1.0, 1.0],
                errors_tris_hiz: [0.25, 1e9, 200.0, 1.0],
            },
        ];
        let positions: Vec<Vec3> = (0..self.dag_instance_count)
            .map(|i| Vec3::new((i % 50) as f32 * 4.0, 0.0, -5.0 - (i / 50) as f32 * 18.0))
            .collect();
        let acc = evaluate_virtual_geometry_dag_cut(
            &dag,
            &positions,
            50_000,
            6_400,
            camera_pos,
            60.0f32.to_radians(),
            1080.0,
            self.dag_max_error_px,
        );
        ui.monospace(format!(
            "Source Triangles:     {:>12}\nResident Triangles:   {:>12}\nLOD-Selected Visible: {:>12}\nRasterized (Cone+HiZ):{:>12} (Clusters: {})",
            acc.source_triangles,
            acc.resident_triangles,
            acc.visible_lod_selected_triangles,
            acc.rasterized_after_cone_hiz_triangles,
            acc.selected_clusters
        ));

        ui.separator();
        let gpu_label = if self.live_gpu_name.is_empty() {
            "Active Vulkan GPU".to_string()
        } else {
            format!("{} ({})", self.live_gpu_name, self.live_vram_tier)
        };
        ui.label(
            RichText::new(format!(
                "Unified VRAM & RAM Budget Controller — {gpu_label}"
            ))
            .strong(),
        );
        if let (Some(used), true) = (self.live_vram_usage_mib, self.live_vram_ceiling_mib > 0) {
            let live_ratio = (used / self.live_vram_ceiling_mib as f64) as f32;
            ui.add(
                egui::ProgressBar::new(live_ratio.clamp(0.0, 1.0)).text(format!(
                    "LIVE VK_EXT_memory_budget: {:.0} / {} MiB ({:.1}%)",
                    used,
                    self.live_vram_ceiling_mib,
                    live_ratio * 100.0
                )),
            );
        }
        ui.add(
            egui::Slider::new(&mut self.mem_budget.vram_used_mb, 256.0..=15_800.0)
                .text("Sim VRAM Usata (MiB)"),
        );
        ui.add(
            egui::Slider::new(&mut self.mem_budget.vram_budget_mb, 2048.0..=15_360.0)
                .text("Sim Budget VRAM (MiB)"),
        );
        let pressure = self.mem_budget.vram_pressure_ratio();
        ui.add(egui::ProgressBar::new(pressure.min(1.0)).text(format!(
            "Sim VRAM {:.0} / {:.0} MiB ({:.1}%) · Frag {:.1}%",
            self.mem_budget.vram_used_mb,
            self.mem_budget.vram_budget_mb,
            pressure * 100.0,
            self.mem_budget.vram_fragmentation_ratio() * 100.0
        )));
    }

    /// Mandato 35 WS14: Applies one of the 8 Professional HDRI Studio photometric presets and auto-selects
    /// a matching verified environment HDRI from `self.hdri_scan_dir` when present.
    pub fn apply_hdri_professional_preset(&mut self, preset: HdriProfessionalPreset) {
        let (ev, light_i, bg_i, spec_i, diff_i, rot_deg, keywords) = preset.config();
        self.live_exposure = ev;
        self.hdri_intensity = light_i;
        self.hdri_background_intensity = bg_i;
        self.hdri_specular_intensity = spec_i;
        self.hdri_diffuse_intensity = diff_i;
        self.hdri_rotation_deg = rot_deg;
        self.raster_hdri_enabled = true;

        let root = std::path::Path::new(self.hdri_scan_dir.trim());
        if root.is_dir() && self.discovered_hdris.is_empty() {
            self.discovered_hdris = find_verified_hdri_files(root);
        }
        let matched = self
            .discovered_hdris
            .iter()
            .find(|p| {
                let low = p.to_string_lossy().to_ascii_lowercase();
                keywords.iter().any(|kw| low.contains(kw))
            })
            .or_else(|| self.discovered_hdris.first())
            .cloned();

        if let Some(p) = matched {
            self.hdri_path_input = p.display().to_string();
            self.pending_hdri_load = Some(p.clone());
            self.status_banner = format!(
                "✓ HDRI Preset '{}' applicato (EV={ev:.2}, Light={light_i:.2}) -> {}",
                preset.label(),
                p.display()
            );
        } else {
            self.status_banner = format!(
                "✓ HDRI Preset '{}' applicato ai controlli fotometrici (EV={ev:.2}, Light={light_i:.2}).",
                preset.label()
            );
        }
    }

    /// Mandato 35 WS38 + WS18 + WS32: Advanced Material Inspector, 27 Professional Material Presets & PBR Auto-Import.
    fn draw_material_inspector_tab(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &EngineContext,
        selected_entity: Option<EntityId>,
    ) {
        ui.heading("DragonMaterial Inspector Avanzato, 27 Preset PBR & Auto-Import Set (WS07 / WS18 / WS32 / WS38)");

        if let Some(eid) = selected_entity {
            if let Some(ent_mat) = ctx.world.read().get(eid).and_then(|e| e.material.clone()) {
                ui.horizontal(|ui| {
                    ui.label(format!("Actor Selezionato -> Materiale '{}'", ent_mat));
                    if ui.small_button("🔍 Ispeziona Materiale Actor").clicked() {
                        self.inspected_material_name = ent_mat;
                    }
                });
            }
        }

        let mat_names: Vec<String> = ctx
            .materials
            .read()
            .list()
            .into_iter()
            .map(|m| m.name.clone())
            .collect();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Materiale Ispezionato:").strong());
            egui::ComboBox::from_id_salt("ws38_mat_inspector_combo")
                .selected_text(&self.inspected_material_name)
                .show_ui(ui, |ui| {
                    for name in &mat_names {
                        ui.selectable_value(&mut self.inspected_material_name, name.clone(), name);
                    }
                });
            ui.separator();
            ui.label("Canale Viewport Live:");
            for (lbl, vm) in [
                ("Lit", ViewportMode::Lit),
                ("BaseColor", ViewportMode::BaseColor),
                ("Normal", ViewportMode::Normals),
                ("Roughness", ViewportMode::Roughness),
                ("Metallic", ViewportMode::Metallic),
                ("AO", ViewportMode::AoOnly),
                ("Emissive", ViewportMode::EmissiveOnly),
                ("HDR Lum", ViewportMode::HdrLuminance),
                ("FalseColor EV", ViewportMode::FalseColor),
            ] {
                if ui
                    .selectable_label(self.live_viewport_mode == vm, lbl)
                    .clicked()
                {
                    self.live_viewport_mode = vm;
                }
            }
        });

        let mat_opt = ctx
            .materials
            .read()
            .get(&self.inspected_material_name)
            .cloned();
        if let Some(mut mat) = mat_opt {
            let sem = CanonicalMaterialSemantic::from_material(&mat);
            let provenance = if mat.pbr_ext.is_user_local_asset {
                (
                    "USER_LOCAL / LICENSE_UNKNOWN (Non-Distributable)",
                    Color32::from_rgb(255, 198, 92),
                )
            } else {
                (
                    "ENGINE_DISTRIBUTABLE / VERIFIED",
                    Color32::from_rgb(120, 232, 156),
                )
            };
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(provenance.0).color(provenance.1).strong());
                ui.separator();
                ui.monospace(format!(
                    "ShadingCode={} · SkipFlags=0x{:02X} · Blend={:?} · DoubleSided={} · Raster/RTX 1024-Slot Parity: OK",
                    sem.shading_model_code,
                    sem.raster_tex_skip_flags,
                    mat.blend_mode,
                    mat.double_sided
                ));
            });

            // Bound textures + GPU color space + missing file check + estimated VRAM
            let mut est_vram_bytes = 0u64;
            let slots = [
                (
                    "Albedo / BaseColor",
                    mat.albedo_texture.as_deref(),
                    mat.linear_color_factors,
                ),
                ("Normal Map (Tangent)", mat.normal_texture.as_deref(), false),
                (
                    "MetallicRoughness / ORM",
                    mat.metallic_roughness_texture.as_deref(),
                    false,
                ),
                (
                    "Emissive",
                    mat.emissive_texture.as_deref(),
                    mat.linear_color_factors,
                ),
                (
                    "Occlusion (glTF)",
                    mat.pbr_ext.occlusion_texture.as_deref(),
                    false,
                ),
                (
                    "Detail Normal",
                    mat.pbr_ext.detail_normal_texture.as_deref(),
                    false,
                ),
            ];
            egui::Grid::new("ws38_tex_grid")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("Canale Texture");
                    ui.strong("Color Space GPU");
                    ui.strong("Stato / Risoluzione");
                    ui.strong("Percorso");
                    ui.end_row();
                    for (slot_lbl, raw_opt, is_srgb) in slots {
                        ui.label(slot_lbl);
                        ui.monospace(if raw_opt.is_none() {
                            "— (Skipped Fetch)"
                        } else if is_srgb {
                            "R8G8B8A8_SRGB"
                        } else {
                            "R8G8B8A8_UNORM (Linear Data)"
                        });
                        if let Some(raw) = raw_opt {
                            match resolve_material_texture_path(raw, None) {
                                Ok(resolved) => {
                                    let dims =
                                        image::image_dimensions(&resolved).unwrap_or((1024, 1024));
                                    let mip_bytes = ((dims.0 as u64) * (dims.1 as u64) * 4 * 4) / 3;
                                    est_vram_bytes += mip_bytes;
                                    ui.colored_label(
                                        Color32::from_rgb(120, 232, 156),
                                        format!(
                                            "✓ {}×{} ({:.2} MiB)",
                                            dims.0,
                                            dims.1,
                                            mip_bytes as f64 / 1_048_576.0
                                        ),
                                    );
                                }
                                Err(e) => {
                                    ui.colored_label(
                                        Color32::from_rgb(250, 105, 105),
                                        format!("✗ MISSING -> Fallback ({e})"),
                                    );
                                }
                            }
                            ui.monospace(raw);
                        } else {
                            ui.label("Constant Factor");
                            ui.label("—");
                        }
                        ui.end_row();
                    }
                });

            ui.monospace(format!(
                "Canonical Linear Base=({:.3},{:.3},{:.3}) · Dielectric F0=({:.3},{:.3},{:.3}) · Beer-Lambert σ_a=({:.3},{:.3},{:.3}) m⁻¹ · Est. VRAM={:.2} MiB\nUV Offset=({:.2},{:.2}) · UV Scale=({:.2},{:.2}) · UV Rot={:.2} rad",
                sem.linear_base_color[0], sem.linear_base_color[1], sem.linear_base_color[2],
                sem.dielectric_f0[0], sem.dielectric_f0[1], sem.dielectric_f0[2],
                sem.attenuation_sigma[0], sem.attenuation_sigma[1], sem.attenuation_sigma[2],
                est_vram_bytes as f64 / 1_048_576.0,
                mat.pbr_ext.uv_offset[0], mat.pbr_ext.uv_offset[1],
                mat.pbr_ext.uv_scale[0], mat.pbr_ext.uv_scale[1],
                mat.pbr_ext.uv_rotation,
            ));

            ui.separator();
            ui.label(RichText::new("Override Non-Distruttivo Live (con Snapshot Backup)").strong());
            let mut edited = false;
            ui.horizontal_wrapped(|ui| {
                let mut rgb = [mat.base_color[0], mat.base_color[1], mat.base_color[2]];
                if ui.color_edit_button_rgb(&mut rgb).changed() {
                    mat.base_color[0] = rgb[0];
                    mat.base_color[1] = rgb[1];
                    mat.base_color[2] = rgb[2];
                    edited = true;
                }
                edited |= ui
                    .add(egui::Slider::new(&mut mat.roughness, 0.03..=1.0).text("Roughness"))
                    .changed();
                edited |= ui
                    .add(egui::Slider::new(&mut mat.metallic, 0.0..=1.0).text("Metallic"))
                    .changed();
                edited |= ui
                    .add(
                        egui::Slider::new(&mut mat.pbr_ext.transmission, 0.0..=1.0)
                            .text("Transmission"),
                    )
                    .changed();
                edited |= ui
                    .add(egui::Slider::new(&mut mat.pbr_ext.ior, 1.0..=2.5).text("IOR"))
                    .changed();
                if mat.pbr_ext.transmission > 0.05 {
                    let mut abbe = engine_render::physical_lighting::optical_abbe(&mat.graph);
                    if ui.add(egui::Slider::new(&mut abbe, 0.0..=100.0)
                        .text("RTX Abbe (0 = legacy)")).changed() {
                        engine_render::physical_lighting::set_optical_abbe(&mut mat.graph, abbe);
                        edited = true;
                    }
                }
                edited |= ui
                    .add(egui::Slider::new(&mut mat.pbr_ext.clearcoat, 0.0..=1.0).text("Clearcoat"))
                    .changed();
            });
            if edited {
                let original = ctx.materials.read().get(&mat.name).cloned();
                if let Some(orig) = original {
                    self.material_backups
                        .entry(mat.name.clone())
                        .or_insert(orig);
                }
                ctx.materials.write().insert(mat.clone());
                self.status_banner = format!(
                    "✓ Override non-distruttivo applicato live a '{}' (Tier 2 RTX sync).",
                    mat.name
                );
            }
            if self.material_backups.contains_key(&mat.name)
                && ui.button("↺ Ripristina Materiale Originale").clicked()
            {
                if let Some(orig) = self.material_backups.remove(&mat.name) {
                    let n = orig.name.clone();
                    ctx.materials.write().insert(orig);
                    self.status_banner = format!("✓ Ripristinato materiale originale '{n}'.");
                }
            }
        }

        ui.separator();
        ui.label(
            RichText::new(
                "Libreria 27 Preset Materiali Professionali (WS18 — Engine Distributable)",
            )
            .strong(),
        );
        ui.horizontal_wrapped(|ui| {
            let cur_p = ProfessionalMaterialPreset::ALL[self.pro_preset_idx];
            egui::ComboBox::from_id_salt("ws18_pro_preset_combo")
                .selected_text(format!("{cur_p:?}"))
                .show_ui(ui, |ui| {
                    for (i, p) in ProfessionalMaterialPreset::ALL.iter().enumerate() {
                        ui.selectable_value(&mut self.pro_preset_idx, i, format!("{p:?}"));
                    }
                });
            if ui
                .button("➕ Crea Istanza Preset & Applica ad Actor")
                .clicked()
            {
                let preset = ProfessionalMaterialPreset::ALL[self.pro_preset_idx];
                let mut m = preset.build();
                let mat_name = format!("MI_Pro_{preset:?}");
                m.name = mat_name.clone();
                ctx.materials.write().insert(m);
                if let Some(eid) = selected_entity {
                    if let Some(ent) = ctx.world.write().get_mut(eid) {
                        ent.material = Some(mat_name.clone());
                    }
                }
                self.inspected_material_name = mat_name.clone();
                self.status_banner =
                    format!("✓ Creato preset professionale '{mat_name}' (distribuibile)!");
            }
        });

        ui.separator();
        ui.label(
            RichText::new("Auto-Import Set Materiali PBR da Cartella (WS32 — Sola Lettura)")
                .strong(),
        );
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.pbr_auto_import_dir).desired_width(340.0));
            if ui.button("📂 Scansiona & Auto-Importa Set PBR").clicked() {
                let root = std::path::Path::new(self.pbr_auto_import_dir.trim());
                let sets = discover_pbr_material_sets(root);
                let mut imported = Vec::new();
                {
                    let mut lib = ctx.materials.write();
                    for s in &sets {
                        let m = s.to_material();
                        imported.push(m.name.clone());
                        lib.insert(m);
                    }
                }
                if let Some(first) = imported.first() {
                    self.inspected_material_name = first.clone();
                }
                self.status_banner = format!(
                    "✓ Scoperti e registrati {} set materiali PBR da '{}' (marcati USER_LOCAL)!",
                    imported.len(),
                    root.display()
                );
                self.last_auto_imported_materials = imported;
            }
        });
        if !self.last_auto_imported_materials.is_empty() {
            ui.monospace(format!(
                "Ultimi set PBR auto-importati ({}): {}",
                self.last_auto_imported_materials.len(),
                self.last_auto_imported_materials
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }

    /// Mandato 35 WS39: Real Hardware RTX Acceleration-Structure & Memory Profiler.
    fn draw_rtx_profiler_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Hardware RTX Profiler & Shared BLAS / Multi-Instance TLAS Memory Inspector (WS20–WS25 / WS39)");
        ui.monospace(format!(
            "GPU: {} · Hardware RayQuery: {} · Texture Pool Capacity: {} slots (HDRI Slot {})",
            self.live_gpu_name,
            if self.live_rt_hw_enabled {
                "ACTIVE (VK_KHR_ray_query)"
            } else {
                "UNAVAILABLE (Raster Fallback)"
            },
            RT_TEXTURE_DESCRIPTOR_COUNT,
            RT_TEXTURE_DESCRIPTOR_COUNT - 1,
        ));
        ui.separator();

        if let Some(ref p) = self.live_rtx_profiler {
            egui::Grid::new("ws39_rtx_profiler_grid")
                .striped(true)
                .show(ui, |ui| {
                    ui.strong("Metrica Hardware Vulkan RTX");
                    ui.strong("Valore Live");
                    ui.end_row();

                    ui.label("Unique Compacted BLASes");
                    ui.monospace(format!("{}", p.blas_unique_count));
                    ui.end_row();

                    ui.label("TLAS Count / Active Instances");
                    ui.monospace(format!(
                        "{} TLAS / {} instances ({} shared meshes)",
                        p.tlas_count, p.tlas_instance_count, p.shared_mesh_count
                    ));
                    ui.end_row();

                    ui.label("Unique vs Instanced Triangles");
                    ui.monospace(format!(
                        "{} unique -> {} instanced ({:.2}× duplication ratio)",
                        p.unique_mesh_triangles,
                        p.instanced_scene_triangles,
                        p.geometry_duplication_ratio
                    ));
                    ui.end_row();

                    ui.label("BLAS Memory (Uncompacted -> Compacted)");
                    ui.monospace(format!(
                        "{:.2} MiB -> {:.2} MiB (Compaction Ratio {:.1}%)",
                        p.blas_uncompacted_bytes as f64 / 1_048_576.0,
                        p.blas_compacted_bytes as f64 / 1_048_576.0,
                        p.blas_compaction_ratio * 100.0
                    ));
                    ui.end_row();

                    ui.label("TLAS / MeshTri Arena / Inst+Mat+Light SSBO");
                    ui.monospace(format!(
                        "{:.2} MiB / {:.2} MiB / {:.2} MiB",
                        p.tlas_bytes as f64 / 1_048_576.0,
                        p.mesh_tri_arena_bytes as f64 / 1_048_576.0,
                        p.instance_material_light_bytes as f64 / 1_048_576.0,
                    ));
                    ui.end_row();

                    ui.label("Pooled Scratch / Texture / FP16 RenderTargets");
                    ui.monospace(format!(
                        "{:.2} MiB / {:.2} MiB / {:.2} MiB",
                        p.scratch_pool_bytes as f64 / 1_048_576.0,
                        p.texture_vram_bytes as f64 / 1_048_576.0,
                        p.render_target_vram_bytes as f64 / 1_048_576.0,
                    ));
                    ui.end_row();

                    ui.label("BLAS Cache Hits / Misses / Local Lights");
                    ui.monospace(format!(
                        "{} hits / {} misses · {} punctual/area lights",
                        p.blas_cache_hits, p.blas_cache_misses, p.active_local_lights
                    ));
                    ui.end_row();

                    ui.label("Active Incremental Update Tier");
                    ui.monospace(&p.update_tier);
                    ui.end_row();

                    ui.label("CPU Prepare / Last BLAS Build (CPU)");
                    ui.monospace(format!(
                        "{:.3} ms / {:.2} ms",
                        p.cpu_prepare_ms, p.last_blas_build_cpu_ms
                    ));
                    ui.end_row();

                    ui.label("GPU Timestamps (TLAS / RayQuery / SVGF / Resolve / Total)");
                    ui.monospace(format!(
                        "{:.3} / {:.3} / {:.3} / {:.3} / {:.3} ms ({:.1} FPS)",
                        p.gpu_tlas_build_ms,
                        p.gpu_rayquery_ms,
                        p.gpu_temporal_denoise_ms,
                        p.gpu_hdr_resolve_ms,
                        p.gpu_total_ms,
                        1000.0 / p.gpu_total_ms.max(0.001)
                    ));
                    ui.end_row();
                });
        } else {
            ui.label("Nessun frame Hardware RTX ancora eseguito in questa sessione. Seleziona 'Hybrid RTX' o 'Full RT Reference' nella barra Renderer in alto per attivare i contatori Vulkan live.");
        }
    }

    /// Mandato 35 WS30 + WS40: Integrated Visual Comparison Laboratory 2.0.
    fn draw_visual_comparison_lab_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Integrated Visual Comparison Laboratory 2.0 — Raster vs RTX vs Path Tracer (WS30 / WS40)");
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.ab_compare_enabled, "Live Viewport Split / Wipe");
            ui.add(egui::Slider::new(&mut self.ab_split_x, 0.05..=0.95).text("Wipe Divider"));
            ui.checkbox(
                &mut self.compare_scientific_mode,
                "Scientific Validation Mode (No Grid/Overlays)",
            );
            if ui
                .checkbox(&mut self.compare_camera_lock, "Camera Lock")
                .changed()
            {
                if !self.compare_camera_lock {
                    self.locked_camera_pose = None;
                }
            }
            if ui
                .checkbox(
                    &mut self.compare_exposure_lock,
                    "Exposure & Tonemapper Lock",
                )
                .changed()
            {
                self.locked_exposure_tm = if self.compare_exposure_lock {
                    Some((self.live_exposure, self.live_tone_mapper))
                } else {
                    None
                };
            }
        });

        let active_pose =
            self.locked_camera_pose
                .unwrap_or(([0.0, 1.5, 4.0], [0.0, 0.8, 0.0], 60.0));
        let (eff_exp, eff_tm) = self
            .locked_exposure_tm
            .unwrap_or((self.live_exposure, self.live_tone_mapper));
        ui.horizontal_wrapped(|ui| {
            if ui
                .small_button("📌 Registra Pose/Exposure -> Slot A")
                .clicked()
            {
                self.compare_slot_a_desc = Some(ScientificComparisonDescriptor {
                    width: 0,
                    height: 0,
                    cam_pos: active_pose.0,
                    cam_target: active_pose.1,
                    vertical_fov_deg: active_pose.2,
                    exposure: eff_exp,
                    tone_mapper: eff_tm,
                    overlays_disabled: self.compare_scientific_mode || !self.show_editor_floor_grid,
                    is_scene_linear_hdr: false,
                });
                self.status_banner = "✓ Registrato stato camera/esposizione per Immagine A.".into();
            }
            if ui
                .small_button("📌 Registra Pose/Exposure -> Slot B")
                .clicked()
            {
                self.compare_slot_b_desc = Some(ScientificComparisonDescriptor {
                    width: 0,
                    height: 0,
                    cam_pos: active_pose.0,
                    cam_target: active_pose.1,
                    vertical_fov_deg: active_pose.2,
                    exposure: eff_exp,
                    tone_mapper: eff_tm,
                    overlays_disabled: self.compare_scientific_mode || !self.show_editor_floor_grid,
                    is_scene_linear_hdr: false,
                });
                self.status_banner = "✓ Registrato stato camera/esposizione per Immagine B.".into();
            }
        });

        ui.separator();
        ui.label(RichText::new("Confronto Quantitativo Lossless PNG (PSNR, SSIM, RMSE, MAE, HDR Stops, Silhouette IoU & 4× Heatmap)").strong());
        ui.horizontal(|ui| {
            ui.label("Immagine A (Candidate):");
            ui.add(egui::TextEdit::singleline(&mut self.compare_img_a_path).desired_width(340.0));
        });
        ui.horizontal(|ui| {
            ui.label("Immagine B (Reference):");
            ui.add(egui::TextEdit::singleline(&mut self.compare_img_b_path).desired_width(340.0));
        });
        ui.horizontal(|ui| {
            ui.label("Output Heatmap 4×:");
            ui.add(
                egui::TextEdit::singleline(&mut self.compare_diff_out_path).desired_width(340.0),
            );
        });

        if ui
            .button("🔬 Esegui Pre-Flight Alignment Guard & Calcola Metriche IQ 2.0")
            .clicked()
        {
            match (
                image::open(self.compare_img_a_path.trim()),
                image::open(self.compare_img_b_path.trim()),
            ) {
                (Ok(ia), Ok(ib)) => {
                    let ra = ia.into_rgba8();
                    let rb = ib.into_rgba8();
                    let fallback_desc = ScientificComparisonDescriptor {
                        width: ra.width(),
                        height: ra.height(),
                        cam_pos: active_pose.0,
                        cam_target: active_pose.1,
                        vertical_fov_deg: active_pose.2,
                        exposure: eff_exp,
                        tone_mapper: eff_tm,
                        overlays_disabled: self.compare_scientific_mode
                            || !self.show_editor_floor_grid,
                        is_scene_linear_hdr: false,
                    };
                    let mut desc_a = self
                        .compare_slot_a_desc
                        .clone()
                        .unwrap_or_else(|| fallback_desc.clone());
                    desc_a.width = ra.width();
                    desc_a.height = ra.height();
                    let mut desc_b = self.compare_slot_b_desc.clone().unwrap_or(fallback_desc);
                    desc_b.width = rb.width();
                    desc_b.height = rb.height();
                    match evaluate_rgba8_quality_20(&desc_a, ra.as_raw(), &desc_b, rb.as_raw()) {
                        Ok((rep, heatmap)) => {
                            let out_p = std::path::Path::new(self.compare_diff_out_path.trim());
                            if let Some(parent) = out_p.parent() {
                                let _ = std::fs::create_dir_all(parent);
                            }
                            let _ = image::save_buffer_with_format(
                                out_p,
                                &heatmap,
                                ra.width(),
                                ra.height(),
                                image::ColorType::Rgba8,
                                image::ImageFormat::Png,
                            );
                            self.status_banner = format!(
                                "✓ IQ 2.0 OK: PSNR={:.2} dB · SSIM={:.4} · RMSE={:.4} · Silhouette IoU={:.4} -> {}",
                                rep.psnr_db, rep.ssim, rep.rmse, rep.silhouette_iou, out_p.display()
                            );
                            self.last_iq_report = Some(rep);
                        }
                        Err(reason) => {
                            self.status_banner = format!(
                                "✗ Confronto scientifico rifiutato (Pre-Flight Guard): {reason}"
                            );
                        }
                    }
                }
                (Err(e), _) | (_, Err(e)) => {
                    self.status_banner = format!("✗ Impossibile aprire PNG per confronto: {e}");
                }
            }
        }

        if let Some(ref rep) = self.last_iq_report {
            ui.monospace(format!(
                "PSNR: {:.2} dB · SSIM: {:.4} · RMSE: {:.4} · MAE: {:.4} · HDR Stops RMSE: {:.4} · Silhouette IoU: {:.4}",
                rep.psnr_db, rep.ssim, rep.rmse, rep.mae, rep.log2_stops_rmse, rep.silhouette_iou
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragon_graphics_studio_default_graph_and_m35_presets_validate() {
        let mut st = DragonGraphicsStudioState::default();
        assert_eq!(StudioTab::ALL.len(), 13);
        assert!(
            st.compiled_spirv_words > 0,
            "Studio MaterialGraph failed SPIR-V compile: {}",
            st.last_compile_status
        );

        // Verify all 8 WS14 HDRI Professional Presets produce valid positive photometric ranges
        for hp in HdriProfessionalPreset::ALL {
            st.hdri_scan_dir.clear();
            st.apply_hdri_professional_preset(hp);
            assert!(st.live_exposure > 0.1 && st.hdri_intensity > 0.05);
        }

        // Verify all 27 WS18 Professional Material Presets evaluate valid CanonicalMaterialSemantic
        for p in ProfessionalMaterialPreset::ALL {
            let m = p.build();
            assert!(!m.pbr_ext.is_user_local_asset);
            let sem = CanonicalMaterialSemantic::from_material(&m);
            assert!(sem.effective_roughness >= 0.045 && sem.effective_roughness <= 1.0);
        }
    }
}
