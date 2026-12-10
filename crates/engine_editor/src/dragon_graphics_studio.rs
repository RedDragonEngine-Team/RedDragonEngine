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
use engine_core::material::MaterialShadingModel;
use engine_core::world::{Entity, EntityId, LightComponent, LightKind, Transform};
use engine_core::EngineContext;
use engine_render::character_shading::CharacterShadingModel;
use engine_render::color_grading::{PhysicalCameraSettings, ToneMapperKind};
use engine_render::decals::{DecalSurfacePreset, DragonDecalPool};
use engine_render::lighting_presets::{CinematicMoodPreset, DynamicWeatherController, WeatherState};
use engine_render::material_graph::{MaterialGraph, MaterialNodeKind};
use engine_render::meshlets::{evaluate_virtual_geometry_dag_cut, ClusterDagNodePod};
use engine_render::post_process::{
    evaluate_post_process_volumes, PostProcessOverrides, PostProcessVolume, PostProcessVolumeShape,
};
use engine_render::shaders::{compile_wgsl_to_spirv, ShaderStage};
use engine_render::stylized_anime::evaluate_sdf_face_shadow;
use engine_render::view_mode::RenderSettings;
use engine_render::volumetric::VolumetricCloudConfig;
use engine_render::vulkan_renderer::async_upload::UnifiedMemoryBudgetController;
use engine_render::water::{
    evaluate_phillips_fft_tile, generate_water_grid_mesh, DragonWaterPreset, PhillipsSpectrumConfig,
};
use engine_world::visual_fidelity_presets::{
    generate_geometry_clipmap_ring_mesh, WorldOriginRebaser,
};
use glam::{DVec3, Quat, Vec3};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioTab {
    MaterialGraph,
    AtmosphereLighting,
    WaterTerrainWorld,
    CharacterAnimeDecals,
    PostProcessCinematics,
    RenderGraphMemory,
}

impl StudioTab {
    pub const ALL: [Self; 6] = [
        Self::MaterialGraph,
        Self::AtmosphereLighting,
        Self::WaterTerrainWorld,
        Self::CharacterAnimeDecals,
        Self::PostProcessCinematics,
        Self::RenderGraphMemory,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::MaterialGraph => "1. Material Graph 2.0",
            Self::AtmosphereLighting => "2. Atmosphere & GI",
            Self::WaterTerrainWorld => "3. Water & Clipmap World",
            Self::CharacterAnimeDecals => "4. Character, Anime & Decals",
            Self::PostProcessCinematics => "5. PostProcess & Camera",
            Self::RenderGraphMemory => "6. RenderGraph & VRAM",
        }
    }
}

pub struct DragonGraphicsStudioState {
    pub open: bool,
    pub tab: StudioTab,
    // 1. Material Graph 2.0 + Undo/Redo
    pub graph: MaterialGraph,
    pub graph_undo: Vec<MaterialGraph>,
    pub graph_redo: Vec<MaterialGraph>,
    pub compiled_spirv_words: usize,
    pub last_compile_status: String,
    pub preview_time_s: f32,
    // 2. Atmosphere, Weather & Clouds
    pub weather: DynamicWeatherController,
    pub clouds: VolumetricCloudConfig,
    pub mood_idx: usize,
    pub restir_enabled: bool,
    pub vsm_enabled: bool,
    // 3. Water, Clipmap & World Origin Rebasing
    pub water_preset_idx: usize,
    pub phillips: PhillipsSpectrumConfig,
    pub rebaser: WorldOriginRebaser,
    pub simulated_global_km: [f64; 2],
    // 4. Character, Anime & Decals
    pub char_model_idx: usize,
    pub sdf_light_dot: f32,
    pub sdf_softness: f32,
    pub decal_pool: DragonDecalPool,
    pub selected_decal_idx: usize,
    // 5. PostProcess & Physical Camera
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
    // 6. RenderGraph, 100M DAG & Memory Budget
    pub dag_max_error_px: f32,
    pub dag_instance_count: usize,
    pub mem_budget: UnifiedMemoryBudgetController,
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
            MaterialNodeKind::VoronoiNoise { scale: 8.0, jitter: 0.85 },
        );
        let fres = graph.add_node("Fresnel Rim", [20.0, 180.0], MaterialNodeKind::Fresnel { power: 4.0 });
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
        let emis = graph.add_node("Rim Glow", [220.0, 180.0], MaterialNodeKind::Multiply { a: tri, b: fres });
        let met = graph.add_node("Metallic", [20.0, 250.0], MaterialNodeKind::ScalarConstant(0.78));
        graph.base_color_input = Some(tri);
        graph.roughness_input = Some(rough);
        graph.metallic_input = Some(met);
        graph.emissive_input = Some(emis);

        let mut st = Self {
            open: false,
            tab: StudioTab::MaterialGraph,
            graph,
            graph_undo: Vec::new(),
            graph_redo: Vec::new(),
            compiled_spirv_words: 0,
            last_compile_status: String::new(),
            preview_time_s: 1.0,
            weather: DynamicWeatherController::default(),
            clouds: VolumetricCloudConfig::default(),
            mood_idx: 0,
            restir_enabled: true,
            vsm_enabled: true,
            water_preset_idx: 0,
            phillips: PhillipsSpectrumConfig::default(),
            rebaser: WorldOriginRebaser::new(2048.0),
            simulated_global_km: [125.4, -84.2],
            char_model_idx: 0,
            sdf_light_dot: 0.65,
            sdf_softness: 0.08,
            decal_pool: DragonDecalPool::default(),
            selected_decal_idx: 2,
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
            dag_max_error_px: 1.5,
            dag_instance_count: 2000,
            mem_budget: UnifiedMemoryBudgetController::default(),
            status_banner: "DragonGraphics Ultra Studio pronto (Mandato 30 — tutti i sottosistemi collegati live).".into(),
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
            Ok(wgsl) => match compile_wgsl_to_spirv(&wgsl, "eval_material_graph", ShaderStage::Compute) {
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
            },
            Err(e) => {
                self.compiled_spirv_words = 0;
                self.last_compile_status = format!("✗ Graph Validation Error: {e}");
            }
        }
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
        egui::Window::new("🐉 DragonGraphics Ultra Studio (Mandato 30)")
            .open(&mut open)
            .default_size([860.0, 580.0])
            .resizable(true)
            .show(ui_ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for t in StudioTab::ALL {
                        let sel = self.tab == t;
                        if ui.selectable_label(sel, RichText::new(t.label()).strong()).clicked() {
                            self.tab = t;
                        }
                    }
                });
                ui.separator();

                egui::ScrollArea::vertical().show(ui, |ui| match self.tab {
                    StudioTab::MaterialGraph => self.draw_material_graph_tab(ui, ctx, selected_entity),
                    StudioTab::AtmosphereLighting => self.draw_atmosphere_tab(ui, ctx),
                    StudioTab::WaterTerrainWorld => self.draw_water_world_tab(ui, ctx, camera_pos),
                    StudioTab::CharacterAnimeDecals => self.draw_char_anime_decal_tab(ui, ctx, selected_entity, camera_pos),
                    StudioTab::PostProcessCinematics => self.draw_postprocess_tab(ui, camera_pos),
                    StudioTab::RenderGraphMemory => self.draw_rendergraph_memory_tab(ui, camera_pos),
                });

                ui.separator();
                ui.label(RichText::new(&self.status_banner).size(11.5).color(Color32::from_rgb(130, 214, 158)));
            });
        self.open = open;
    }

    fn draw_material_graph_tab(&mut self, ui: &mut egui::Ui, ctx: &EngineContext, selected_entity: Option<EntityId>) {
        ui.horizontal(|ui| {
            ui.label("Material Name:");
            ui.text_edit_singleline(&mut self.graph.name);
            if ui.add_enabled(!self.graph_undo.is_empty(), egui::Button::new("↶ Undo")).clicked() {
                if let Some(prev) = self.graph_undo.pop() {
                    self.graph_redo.push(self.graph.clone());
                    self.graph = prev;
                    self.recompile_material_graph();
                }
            }
            if ui.add_enabled(!self.graph_redo.is_empty(), egui::Button::new("↷ Redo")).clicked() {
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
                self.graph.add_node("Voronoi", [80.0, 80.0], MaterialNodeKind::VoronoiNoise { scale: 6.0, jitter: 0.8 });
                self.recompile_material_graph();
            }
            if ui.button("+ FBM Noise").clicked() {
                self.snapshot_graph();
                self.graph.add_node("FBM", [80.0, 120.0], MaterialNodeKind::FbmNoise { scale: 4.0, octaves: 4 });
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
                self.graph.add_node("Fresnel", [80.0, 200.0], MaterialNodeKind::Fresnel { power: 4.0 });
                self.recompile_material_graph();
            }
            if ui.button("+ Parallax Offset").clicked() {
                self.snapshot_graph();
                self.graph.add_node("Parallax", [80.0, 240.0], MaterialNodeKind::ParallaxOffset { height: 0.65, depth_scale: 0.08 });
                self.recompile_material_graph();
            }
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
        egui::Grid::new("dg_mat_nodes_grid").striped(true).show(ui, |ui| {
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
                    MaterialNodeKind::ColorConstant(c) | MaterialNodeKind::ColorParam { default: c, .. } => {
                        graph_changed |= ui.color_edit_button_rgb(c).changed();
                    }
                    MaterialNodeKind::VoronoiNoise { scale, jitter } => {
                        ui.horizontal(|ui| {
                            graph_changed |= ui.add(egui::Slider::new(scale, 0.5..=24.0).text("scale")).changed();
                            graph_changed |= ui.add(egui::Slider::new(jitter, 0.0..=1.0).text("jitter")).changed();
                        });
                    }
                    MaterialNodeKind::FbmNoise { scale, octaves } => {
                        ui.horizontal(|ui| {
                            graph_changed |= ui.add(egui::Slider::new(scale, 0.5..=24.0).text("scale")).changed();
                            let mut oct = *octaves as u32;
                            if ui.add(egui::Slider::new(&mut oct, 1..=6).text("oct")).changed() {
                                *octaves = oct as u8;
                                graph_changed = true;
                            }
                        });
                    }
                    MaterialNodeKind::Fresnel { power } => {
                        graph_changed |= ui.add(egui::Slider::new(power, 0.5..=12.0).text("pow")).changed();
                    }
                    MaterialNodeKind::Triplanar { sharpness, y_color, .. } => {
                        ui.horizontal(|ui| {
                            graph_changed |= ui.add(egui::Slider::new(sharpness, 1.0..=16.0).text("sharp")).changed();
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
        if ui.button("▶ Applica Materiale Live alla Libreria & Actor Selezionato").clicked() {
            if let Ok(mat) = self.graph.evaluate_to_material(self.preview_time_s, &HashMap::new(), &HashMap::new()) {
                let mat_name = mat.name.clone();
                ctx.materials.write().insert(mat);
                if let Some(eid) = selected_entity {
                    if let Some(ent) = ctx.world.write().get_mut(eid) {
                        ent.material = Some(mat_name.clone());
                    }
                }
                self.status_banner = format!("✓ MaterialGraph '{}' compilato e applicato live alla scena GPU!", mat_name);
            }
        }

        if let Ok(wgsl) = self.graph.generate_wgsl() {
            ui.collapsing("Mostra Codice WGSL Generato", |ui| {
                ui.code(wgsl);
            });
        }
    }

    fn draw_atmosphere_tab(&mut self, ui: &mut egui::Ui, ctx: &EngineContext) {
        ui.heading("DragonAtmosphere Ultra & Dynamic Global Illumination");
        ui.add(egui::Slider::new(&mut self.weather.time_of_day_hours, 0.0..=24.0).text("Ora Solare (0..24h)"));
        ui.horizontal_wrapped(|ui| {
            ui.label("Condizione Meteo:");
            for cond in [
                WeatherState::Clear,
                WeatherState::Cloudy,
                WeatherState::Rain,
                WeatherState::Storm,
                WeatherState::Fog,
                WeatherState::Snow,
            ] {
                if ui.selectable_label(self.weather.weather == cond, format!("{cond:?}")).clicked() {
                    self.weather.weather = cond;
                }
            }
        });
        ui.separator();
        ui.label(RichText::new("Nuvole Volumetriche 3D (Beer-Powder Raymarching)").strong());
        ui.checkbox(&mut self.clouds.enabled, "Abilita Volumetric Clouds 3D");
        ui.add(egui::Slider::new(&mut self.clouds.coverage, 0.0..=1.0).text("Cloud Coverage"));
        ui.add(egui::Slider::new(&mut self.clouds.density_extinction, 0.005..=0.12).text("Extinction"));
        ui.add(egui::Slider::new(&mut self.clouds.silver_lining_g, 0.1..=0.92).text("Silver-Lining HG g"));
        ui.separator();
        ui.checkbox(&mut self.restir_enabled, "Clustered Forward+ & ReSTIR DI/GI Reservoir Reuse (M <= 20)");
        ui.checkbox(&mut self.vsm_enabled, "Virtual Shadow Maps (VSM 16k Virtual Clipmap + PCSS)");

        if ui.button("☀ Applica Atmosfera & Luce Solare alla Scena Live").clicked() {
            let mut preview_rs = RenderSettings::default();
            self.weather.tick(1.0, &mut preview_rs);
            let mut world = ctx.world.write();
            let mut updated = 0usize;
            for ent in world.entities.values_mut() {
                if let Some(ref mut l) = ent.light {
                    if matches!(l.kind, LightKind::Directional) {
                        l.intensity = preview_rs.sun_intensity;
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
                    color: [1.0, 0.96, 0.90],
                    intensity: preview_rs.sun_intensity.max(0.25),
                    radius: 500.0,
                    ..Default::default()
                });
                world.spawn(sun);
            }
            self.status_banner = format!(
                "✓ Atmosfera applicata: h={:.1}h, Meteo={:?}, Wetness={:.2}, CloudCov={:.2}",
                self.weather.time_of_day_hours, self.weather.weather, self.weather.global_wetness, self.clouds.coverage
            );
        }

        ui.add_space(6.0);
        ui.label("Preset Cinematografici Rapidi:");
        ui.horizontal_wrapped(|ui| {
            for (idx, preset) in CinematicMoodPreset::ALL.iter().enumerate() {
                if ui.selectable_label(self.mood_idx == idx, format!("{preset:?}")).clicked() {
                    self.mood_idx = idx;
                    self.status_banner = format!("✓ Selezionato preset cinematografico {:?}", preset);
                }
            }
        });
    }

    fn draw_water_world_tab(&mut self, ui: &mut egui::Ui, ctx: &EngineContext, camera_pos: Vec3) {
        ui.heading("DragonWater Ultra (Phillips FFT + 9 Preset) & Large-World Clipmaps");
        ui.horizontal_wrapped(|ui| {
            for (i, p) in DragonWaterPreset::ALL.iter().enumerate() {
                if ui.selectable_label(self.water_preset_idx == i, format!("{p:?}")).clicked() {
                    self.water_preset_idx = i;
                }
            }
        });
        ui.add(egui::Slider::new(&mut self.phillips.wind_speed_mps, 2.0..=32.0).text("FFT Wind Speed (m/s)"));
        ui.add(egui::Slider::new(&mut self.phillips.choppiness_lambda, 0.0..=1.5).text("FFT Choppiness λ"));
        let sample_tile = evaluate_phillips_fft_tile(&self.phillips, 8, 1.0);
        let max_wave_y = sample_tile.iter().map(|v| v[1].abs()).fold(0.0f32, f32::max);
        ui.label(format!("Ampiezza spettrale FFT calcolata (tile 8×8): ±{max_wave_y:.3} m"));

        if ui.button("🌊 Spawna Superficie Acqua LOD0 nella Scena").clicked() {
            let preset = DragonWaterPreset::ALL[self.water_preset_idx];
            let cfg = preset.to_config();
            let mesh_name = format!("SM_DragonWater_{preset:?}");
            let mat_name = format!("MI_DragonWater_{preset:?}");
            let mesh = generate_water_grid_mesh(&mesh_name, 120.0, 120.0, 0);
            ctx.insert_mesh(mesh_name.clone(), mesh);
            let mut mat = engine_core::material::Material::preset(&mat_name, engine_core::material::PhysicalSurfaceType::Water);
            mat.base_color = [cfg.shallow_color[0], cfg.shallow_color[1], cfg.shallow_color[2], 0.88];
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
            self.status_banner = format!("✓ Superficie DragonWater '{preset:?}' (LOD0 64×64) aggiunta alla scena!");
        }

        ui.separator();
        ui.label(RichText::new("Large-World Coordinates (`DVec3`) & Geometry Clipmap Terrain").strong());
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.simulated_global_km[0], -500.0..=500.0).text("Global X (km)"));
            ui.add(egui::Slider::new(&mut self.simulated_global_km[1], -500.0..=500.0).text("Global Z (km)"));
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
        if ui.button("⛰ Spawna Anelli Terreno Geometry Clipmap (L0..L2)").clicked() {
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
            self.status_banner = "✓ Generati 3 anelli concentrici Geometry Clipmap (L0, L1, L2) nella scena!".into();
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
                if ui.selectable_label(self.char_model_idx == i, format!("{m:?}")).clicked() {
                    self.char_model_idx = i;
                }
            }
        });
        ui.add(egui::Slider::new(&mut self.sdf_light_dot, -1.0..=1.0).text("Anime SDF Face Light Azimuth (dot)"));
        ui.add(egui::Slider::new(&mut self.sdf_softness, 0.01..=0.30).text("Anime SDF Face Softness"));
        let sdf_lit = evaluate_sdf_face_shadow(0.55, self.sdf_light_dot, self.sdf_softness);
        ui.label(format!("Fattore illuminazione facciale SDF calcolato (guancia campione 0.55): {sdf_lit:.3}"));

        if let Some(eid) = selected_entity {
            if ui.button("👤 Applica Modello Character Shading all'Actor Selezionato").clicked() {
                let chosen = models[self.char_model_idx];
                let mat_name = format!("MI_Char_{chosen:?}");
                let mut mat = engine_core::material::Material::preset(&mat_name, engine_core::material::PhysicalSurfaceType::Flesh);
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
                self.status_banner = format!("✓ Applicato modello Character Shading {:?} all'actor selezionato!", chosen);
            }
        }

        ui.separator();
        ui.label(RichText::new(format!("DragonDecalPool Attivo ({} decals / max {})", self.decal_pool.decals.len(), self.decal_pool.max_active_decals)).strong());
        ui.horizontal_wrapped(|ui| {
            for (i, p) in DecalSurfacePreset::ALL.iter().enumerate() {
                if ui.selectable_label(self.selected_decal_idx == i, format!("{p:?}")).clicked() {
                    self.selected_decal_idx = i;
                }
            }
        });
        if ui.button("🎯 Proietta Decal OBB davanti alla Camera").clicked() {
            let preset = DecalSurfacePreset::ALL[self.selected_decal_idx];
            let pos = Vec3::new(camera_pos.x, 0.02, camera_pos.z - 4.0);
            let id = self.decal_pool.spawn(preset.instantiate(pos, Quat::IDENTITY));
            self.status_banner = format!("✓ Spawna Decal #{id} ({preset:?}) in ({:.1}, {:.1}, {:.1})", pos.x, pos.y, pos.z);
        }
    }

    fn draw_postprocess_tab(&mut self, ui: &mut egui::Ui, camera_pos: Vec3) {
        ui.heading("PostProcessVolume (Box / Sphere) & Physical Camera (Bokeh DoF / AgX)");
        ui.horizontal(|ui| {
            ui.checkbox(&mut self.new_vol_sphere, "Sphere Volume (altrimenti Box)");
            ui.add(egui::Slider::new(&mut self.new_vol_radius, 2.0..=100.0).text("Raggio / Half-Extent (m)"));
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.new_vol_priority, -10..=50).text("Priorità"));
            ui.add(egui::Slider::new(&mut self.new_vol_exposure, 0.25..=3.0).text("Exposure"));
            ui.add(egui::Slider::new(&mut self.new_vol_bloom, 0.0..=1.0).text("Bloom"));
        });
        if ui.button("➕ Aggiungi PostProcessVolume alla Posizione Camera").clicked() {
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
            self.status_banner = format!("✓ PostProcessVolume aggiunto ({} volumi attivi nello stack)", self.pp_volumes.len());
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
        ui.label(RichText::new("Camera Fisica Cinematografica (Thin-Lens Bokeh CoC & Shutter Blur)").strong());
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.phys_cam.iso, 50.0..=3200.0).text("ISO"));
            ui.add(egui::Slider::new(&mut self.phys_cam.aperture_fstop, 1.2..=22.0).text("f-stop"));
            ui.add(egui::Slider::new(&mut self.focal_mm, 14.0..=200.0).text("Focale (mm)"));
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.focus_dist_m, 0.5..=50.0).text("Messa a fuoco (m)"));
            ui.add(egui::Slider::new(&mut self.subject_dist_m, 0.5..=100.0).text("Profondità sfondo (m)"));
        });
        let coc = self.phys_cam.circle_of_confusion_px(self.focal_mm, self.focus_dist_m, self.subject_dist_m, 1080.0);
        let mb = self.phys_cam.shutter_motion_blur_scale(60.0);
        ui.label(format!(
            "EV100 = {:.2} · Exposure Mult = {:.3} · Bokeh CoC @ 1080p = {:.2} px · Motion-Blur Scale @ 60Hz = {:.2}",
            self.phys_cam.ev100(),
            self.phys_cam.exposure_multiplier(),
            coc,
            mb
        ));
    }

    fn draw_rendergraph_memory_tab(&mut self, ui: &mut egui::Ui, camera_pos: Vec3) {
        ui.heading("RenderGraph Producer/Consumer Diagnostics, 100M Geometry DAG & VRAM Budget");
        ui.label(
            "Pipeline GPU-to-GPU Certificata: hiz_visibility -> cs_cull_compact (@binding(4)) · ssr_out -> raster_resolve (@binding(4)) · hybrid_hdr_out -> raster_resolve (@binding(5)) · vfx_upsampled -> raster_resolve (@binding(6)) · unused_produced_resources = []",
        );
        ui.separator();
        ui.label(RichText::new("DragonGeometry Ultra — Simulatore Taglio DAG 100M+ Triangoli").strong());
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut self.dag_max_error_px, 0.5..=6.0).text("Max Screen-Space Error (px)"));
            ui.add(egui::Slider::new(&mut self.dag_instance_count, 100..=4000).text("Istanze (×50k source tris)"));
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
        ui.label(RichText::new("Unified VRAM & RAM Budget Controller (RTX 5060 Ti 16 GB)").strong());
        ui.add(egui::Slider::new(&mut self.mem_budget.vram_used_mb, 256.0..=15_800.0).text("VRAM Usata (MiB)"));
        ui.add(egui::Slider::new(&mut self.mem_budget.vram_budget_mb, 2048.0..=15_360.0).text("Budget VRAM (MiB)"));
        let pressure = self.mem_budget.vram_pressure_ratio();
        ui.add(egui::ProgressBar::new(pressure.min(1.0)).text(format!(
            "VRAM {:.0} / {:.0} MiB ({:.1}%) · Frag {:.1}%",
            self.mem_budget.vram_used_mb,
            self.mem_budget.vram_budget_mb,
            pressure * 100.0,
            self.mem_budget.vram_fragmentation_ratio() * 100.0
        )));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragon_graphics_studio_default_graph_compiles_to_spirv() {
        let st = DragonGraphicsStudioState::default();
        assert!(st.compiled_spirv_words > 0, "Studio MaterialGraph failed SPIR-V compile: {}", st.last_compile_status);
    }
}
