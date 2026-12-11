//! UE5-Style Project & Engine Settings Window (`engine_settings_window.rs`).
//! Centralizes EVERY engine subsystem in a clean, categorized, live-synced UI:
//! - Gameplay & Controls (MovementMode: Modern/Tank, GameplayCameraMode: ThirdPerson/FirstPerson/FixedCamera)
//! - Rendering & Vulkan 1.3 (GI, bloom, exposure, saturation, vignette, fog and video effects)
//! - Physics (Rapier3D Gravity, Time Scale, Water Buoyancy)
//! - Audio (WASAPI / MetaSound Submix Master, SFX, Ambient, Mute)
//! - AI & MCP Bridge (Combat Coordinator Attack Tokens, AI Toggle, MCP Port)
//! - Editor & Viewport (Fly Speed, Grid/Rotation/Scale Snaps, Gizmo, Auto-Save)

use crate::{theme, EditorApp};
use engine_audio::AudioBus;
use engine_core::settings::{EngineSettings, GameplayCameraMode, MovementMode, VideoEffects};
use engine_physics::materials::{ImpactEffectProfile, MaterialInteractionMatrix, MaterialKind};
use engine_render::nextgen_pipeline::AtmosphereAndLightingDirector;
use engine_render::view_mode::RenderSettings;
use glam::Vec3;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsCategory {
    MapsAndModes,
    Gameplay,
    Rendering,
    Physics,
    Audio,
    AiMcp,
    Editor,
}

impl SettingsCategory {
    const ALL: [Self; 7] = [
        Self::MapsAndModes,
        Self::Gameplay,
        Self::Rendering,
        Self::Physics,
        Self::Audio,
        Self::AiMcp,
        Self::Editor,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::MapsAndModes => "🗺 Maps & Modes (GameInstance)",
            Self::Gameplay => "🎮 Gameplay & Controls",
            Self::Rendering => "🎨 Rendering & Vulkan",
            Self::Physics => "⚙ Physics (Rapier3D)",
            Self::Audio => "🎵 Audio (MetaSound)",
            Self::AiMcp => "🤖 AI & MCP Bridge",
            Self::Editor => "🖥 Editor & Viewport",
        }
    }
}

impl EditorApp {
    /// Pushes every setting in `self.engine_settings` directly into the live engine subsystems (zero clone!).
    pub(crate) fn apply_engine_settings_live(&mut self) {
        let s = &self.engine_settings;

        // 1. Gameplay & Controls
        self.player_ctrl.apply_engine_settings(s);
        self.re_fixed_camera_mode = s.camera_mode == GameplayCameraMode::FixedCamera;
        self.camera.fov_degrees = s.camera_fov.clamp(30.0, 120.0);
        if let Some(bp) = self
            .blueprints
            .write()
            .graphs
            .get_mut("BP_ThirdPersonCharacter")
        {
            for v in &mut bp.var_defs {
                match v.name.as_str() {
                    "WalkSpeed" => v.default_value = serde_json::json!(s.walk_speed),
                    "SprintMultiplier" => v.default_value = serde_json::json!(s.sprint_multiplier),
                    "JumpVelocity" => v.default_value = serde_json::json!(s.jump_velocity),
                    "CameraDistance" => v.default_value = serde_json::json!(s.camera_distance),
                    _ => {}
                }
            }
        }

        // Project defaults supply lighting only when the scene has no authored light of that kind.
        if let Some(r) = self.renderer.as_mut() {
            apply_render_settings(&mut r.settings, s, &self.atmosphere_director);
        }

        // 3. Physics (Rapier3D)
        self.physics.gravity = Vec3::new(0.0, s.gravity_y, 0.0);
        self.physics.time_scale = s.physics_time_scale.clamp(0.05, 4.0);
        self.physics.water_level = if s.water_buoyancy_enabled {
            Some(s.water_level)
        } else {
            None
        };

        // 4. Audio (WASAPI / MetaSound)
        self.audio_mixer
            .set_bus(AudioBus::Master, s.master_volume, s.mute_audio);
        self.audio_mixer
            .set_bus(AudioBus::Sfx, s.sfx_volume, s.mute_audio);
        self.audio_mixer
            .set_bus(AudioBus::Ambient, s.ambient_volume, s.mute_audio);

        // 5. AI & Combat Coordinator
        self.combat_coordinator.max_attack_tokens = s.max_attack_tokens.max(1);

        // 6. Editor & Viewport
        self.camera_fly_speed = s.camera_fly_speed.clamp(1.0, 80.0);
        self.grid_snap = s.grid_snap.max(0.0);
        self.rot_snap_deg = s.rot_snap_deg.max(0.0);
        self.scale_snap = s.scale_snap.max(0.0);
        self.show_gizmo = s.show_gizmo;
    }

    /// Saves `EngineSettings` into `<ProjectRoot>/Saved/engine_settings.json`.
    pub(crate) fn save_engine_settings(&mut self) {
        let path = self
            .current_project
            .saved_dir()
            .join("engine_settings.json");
        match self.engine_settings.save_to_file(&path) {
            Ok(()) => {
                let interaction_path =
                    self.current_project.content_dir().join("Physics").join(
                        engine_physics::materials::MaterialInteractionMatrix::PROJECT_FILENAME,
                    );
                let interaction_save = std::fs::create_dir_all(
                    interaction_path
                        .parent()
                        .unwrap_or(&self.current_project.content_dir()),
                )
                .and_then(|_| {
                    let text = self
                        .physics
                        .material_interactions
                        .to_json()
                        .map_err(std::io::Error::other)?;
                    std::fs::write(&interaction_path, text)
                });
                if let Err(error) = interaction_save {
                    self.ctx.logger.error(
                        "Physics",
                        format!("Failed to save material interactions: {}", error),
                    );
                }
                self.status_toast = Some((
                    format!("💾 Engine Settings salvate ({})", path.display()),
                    Instant::now(),
                ));
                self.ctx.logger.info(
                    "Settings",
                    format!("Saved engine_settings.json -> {}", path.display()),
                );
            }
            Err(e) => {
                self.ctx.logger.error(
                    "Settings",
                    format!("Failed to save engine_settings.json: {}", e),
                );
            }
        }
    }

    /// Draws the UE5-Style Project & Engine Settings body directly inside its docked UE5 Document Tab.
    pub(crate) fn draw_engine_settings_body(&mut self, ui: &mut egui::Ui) {
        let mut dirty = false;
        let mut do_save = false;

        // Top Action Bar
        ui.horizontal(|ui| {
            ui.strong(format!(
                "⚙ Project & Engine Settings — {}",
                self.project_name
            ));
            ui.separator();
            if ui
                .add(egui::Button::new("💾 Save Settings").fill(theme::UE5_PLAY_GREEN))
                .clicked()
            {
                do_save = true;
            }
            if ui.button("🧟 Survival Horror Preset").clicked() {
                self.engine_settings = EngineSettings::survival_horror_preset();
                dirty = true;
            }
            if ui.button("🎮 Modern TPS Preset").clicked() {
                self.engine_settings = EngineSettings::default();
                if let Some(r) = self.renderer.as_mut() {
                    r.settings = RenderSettings::default();
                }
                dirty = true;
            }
            if ui.button("↺ Reset Defaults").clicked() {
                self.engine_settings = EngineSettings::default();
                dirty = true;
            }
        });
        ui.separator();

        // Main Split: Left Category Sidebar + Right Scrollable Settings Panel
        let avail = ui.available_size();
        ui.horizontal_top(|ui| {
            // Left Sidebar (explicit vertical layout inside horizontal_top!)
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(egui::Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(210.0);
                        ui.set_max_width(210.0);
                        ui.set_min_height((avail.y - 16.0).max(260.0));
                        ui.small("ENGINE CATEGORIES");
                        ui.add_space(6.0);
                        for cat in SettingsCategory::ALL {
                            let selected = self.settings_tab == cat;
                            let btn = egui::Button::new(egui::RichText::new(cat.label()).color(
                                if selected {
                                    egui::Color32::WHITE
                                } else {
                                    egui::Color32::from_gray(220)
                                },
                            ))
                            .fill(if selected {
                                theme::UE5_ACCENT
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .min_size(egui::vec2(194.0, 28.0));
                            if ui.add(btn).clicked() {
                                self.settings_tab = cat;
                            }
                            ui.add_space(3.0);
                        }
                    });
                });

            ui.add_space(12.0);

            // Right Category Content (explicit vertical layout inside ScrollArea!)
            let right_w = (avail.x - 248.0).max(360.0);
            egui::ScrollArea::vertical()
                .id_salt("engine_settings_scroll")
                .max_height((avail.y - 8.0).max(260.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(right_w);
                        ui.set_max_width(right_w);
                        match self.settings_tab {
                            SettingsCategory::MapsAndModes => {
                                dirty |= self.draw_maps_and_modes_tab(ui);
                            }
                            SettingsCategory::Gameplay => {
                                dirty |= draw_gameplay_tab(ui, &mut self.engine_settings);
                            }
                            SettingsCategory::Rendering => {
                                dirty |= draw_rendering_tab(
                                    ui,
                                    &mut self.engine_settings,
                                    &mut self.atmosphere_director,
                                    &mut self.preview_biome_fog,
                                );
                                ui.separator();
                                ui.heading("Presentazione e frequenza dei fotogrammi");
                                ui.checkbox(
                                    &mut self.engine_settings.frame_pacing.vsync,
                                    "Sincronizzazione verticale (VSync)",
                                )
                                .on_hover_text(
                                    "Si applica quando la modalità di presentazione è automatica.",
                                );
                                ui.horizontal(|ui| {
                                    ui.label("Limite FPS (0 = illimitato)");
                                    ui.add(
                                        egui::DragValue::new(
                                            &mut self.engine_settings.frame_pacing.fps_cap,
                                        )
                                        .range(0..=u32::MAX),
                                    );
                                });
                            }
                            SettingsCategory::Physics => {
                                dirty |= draw_physics_tab(
                                    ui,
                                    &mut self.engine_settings,
                                    &self.ctx,
                                    &mut self.physics.material_interactions,
                                    &mut self.interaction_material_a,
                                    &mut self.interaction_material_b,
                                );
                            }
                            SettingsCategory::Audio => {
                                dirty |= draw_audio_tab(ui, &mut self.engine_settings);
                            }
                            SettingsCategory::AiMcp => {
                                dirty |= draw_ai_mcp_tab(ui, &mut self.engine_settings);
                            }
                            SettingsCategory::Editor => {
                                dirty |= draw_editor_tab(ui, &mut self.engine_settings);
                            }
                        }
                    });
                });
        });

        if dirty || do_save {
            self.apply_engine_settings_live();
        }
        if do_save {
            self.save_engine_settings();
        }
    }

    /// UE5 "Maps & Modes" Project Settings tab: Default GameModeBase, Global GameInstance Singleton & Subsystems.
    fn draw_maps_and_modes_tab(&mut self, ui: &mut egui::Ui) -> bool {
        let mut dirty = false;
        ui.heading("🗺 Maps & Modes — GameModeBase & Global GameInstance");
        ui.small("Configura la modalità di gioco predefinita (GameModeBase) e la classe Singleton Globale (GameInstance) che mantiene i dati persistenti in tutte le scene.");
        ui.separator();

        // Collect all GameModeBase, GameInstance, and GameInstanceSubsystem classes from ClassRegistry
        let (gm_classes, gi_classes, gis_classes) = {
            let reg = self.ctx.classes.read();
            let mut gms = vec!["GameModeBase".to_string()];
            let mut gis = vec!["GameInstance".to_string()];
            let mut subs = Vec::new();
            for (cname, _) in &reg.classes {
                let chain = reg.inheritance_chain(cname);
                if cname != "GameModeBase" && chain.iter().any(|p| p == "GameModeBase") {
                    gms.push(cname.clone());
                } else if cname != "GameInstance" && chain.iter().any(|p| p == "GameInstance") {
                    gis.push(cname.clone());
                } else if cname != "GameInstanceSubsystem"
                    && chain.iter().any(|p| p == "GameInstanceSubsystem")
                {
                    subs.push(cname.clone());
                }
            }
            gms.sort();
            gis.sort();
            subs.sort();
            (gms, gis, subs)
        };

        // 1. Default GameModeBase
        ui.strong("🎮 Default Modes");
        egui::Grid::new("settings_maps_modes_grid").num_columns(2).spacing([18.0, 10.0]).show(ui, |ui| {
            ui.label("Default GameMode (GameModeBase):");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("settings_default_gamemode")
                    .width(220.0)
                    .selected_text(&self.engine_settings.default_game_mode)
                    .show_ui(ui, |ui| {
                        for gm in &gm_classes {
                            if ui.selectable_value(&mut self.engine_settings.default_game_mode, gm.clone(), gm).changed() {
                                dirty = true;
                            }
                        }
                    });
                if ui.small_button("➕ Nuovo GameModeBase").clicked() {
                    let count = self.ctx.classes.read().classes.len();
                    self.class_picker.open_with_parent("GameModeBase", count);
                }
            });
            ui.end_row();

            // 2. Global GameInstance Singleton
            ui.label("Global Game Instance Class:");
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("settings_global_game_instance")
                    .width(220.0)
                    .selected_text(&self.engine_settings.game_instance_class)
                    .show_ui(ui, |ui| {
                        for gi in &gi_classes {
                            if ui.selectable_value(&mut self.engine_settings.game_instance_class, gi.clone(), gi).changed() {
                                dirty = true;
                            }
                        }
                    });
                if ui
                    .add(egui::Button::new("➕ Crea Global GameInstance").fill(theme::UE5_ADD_GREEN))
                    .on_hover_text("Crea subito una classe Singleton GameInstance globale per conservare variabili tra tutte le scene")
                    .clicked()
                {
                    let gi_name = self.create_global_game_instance_blueprint();
                    self.engine_settings.game_instance_class = gi_name.clone();
                    self.sync_game_instance_defaults();
                    let _ = self.ctx.game_instance.read().save_to_file(
                        &self.current_project.saved_dir().join("global_game_instance.json"),
                    );
                    self.save_engine_settings();
                    dirty = true;
                    self.open_editor_tab(crate::app::editor_tabs::EditorTab::Blueprint(gi_name.clone()));
                    self.show_toast(format!("✓ Creata e attivata Global GameInstance '{}'", gi_name));
                }
                if self.blueprints.read().graphs.contains_key(&self.engine_settings.game_instance_class)
                    && ui.small_button("📘 Apri Blueprint").clicked()
                {
                    let name = self.engine_settings.game_instance_class.clone();
                    self.active_blueprint_name = name.clone();
                    self.open_editor_tab(crate::app::editor_tabs::EditorTab::Blueprint(name));
                }
            });
            ui.end_row();
        });

        ui.add_space(12.0);
        ui.separator();

        // 3. GameInstance Subsystems
        ui.horizontal(|ui| {
            ui.strong(format!(
                "🧩 Game Instance Subsystems ({})",
                gis_classes.len()
            ));
            if ui.small_button("➕ Crea GameInstanceSubsystem").clicked() {
                let count = self.ctx.classes.read().classes.len();
                self.class_picker
                    .open_with_parent("GameInstanceSubsystem", count);
            }
        });
        ui.small("I sottosistemi GameInstance sono singleton modulari creati automaticamente con il GameInstance globale (es. SaveSubsystem, QuestSubsystem, AudioSubsystem).");
        if gis_classes.is_empty() {
            ui.colored_label(egui::Color32::from_gray(150), "  Nessun sottosistema creato. Usa '➕ Crea GameInstanceSubsystem' o il Pick Parent Class.");
        } else {
            for sub in &gis_classes {
                ui.horizontal(|ui| {
                    ui.colored_label(egui::Color32::from_rgb(72, 162, 224), "●");
                    ui.label(sub);
                    if self.blueprints.read().graphs.contains_key(sub)
                        && ui.small_button("📘 Apri").clicked()
                    {
                        self.active_blueprint_name = sub.clone();
                        self.open_editor_tab(crate::app::editor_tabs::EditorTab::Blueprint(
                            sub.clone(),
                        ));
                    }
                });
            }
        }
        self.draw_levels_and_game_instance_ui(ui);
        dirty
    }

    /// Creates a new Global `GameInstance` Blueprint Singleton pre-populated with cross-scene variable examples.
    pub(crate) fn create_global_game_instance_blueprint(&mut self) -> String {
        use engine_core::actor_class::{ClassCategory, ClassDef};
        use engine_scripting::{BlueprintGraph, BlueprintVariable, PinType};
        use serde_json::json;

        let base = format!("GI_{}_Global", self.project_name.replace(' ', "_"));
        let mut name = base.clone();
        let mut idx = 2usize;
        while self.blueprints.read().graphs.contains_key(&name) {
            name = format!("{}_{}", base, idx);
            idx += 1;
        }

        let mut bp = BlueprintGraph::new(&name);
        bp.parent_class = "GameInstance".into();
        for (vn, vt, val, tip) in [
            (
                "PlayerScore",
                PinType::Int,
                json!(0),
                "Punteggio persistente tra tutte le scene",
            ),
            (
                "CurrentChapter",
                PinType::String,
                json!("Chapter_01"),
                "Capitolo o livello corrente",
            ),
            (
                "bHardcoreMode",
                PinType::Bool,
                json!(false),
                "Flag globale modalità difficile",
            ),
            (
                "MasterDifficultyScale",
                PinType::Float,
                json!(1.0),
                "Moltiplicatore difficoltà globale",
            ),
            (
                "LastCheckpointLocation",
                PinType::Vec3,
                json!([0.0, 0.0, 0.0]),
                "Ultima posizione checkpoint globale",
            ),
        ] {
            let mut v = BlueprintVariable::new(vn, vt);
            v.default_value = val;
            v.category = "Global Persistent Data".into();
            v.tooltip = tip.into();
            v.instance_editable = true;
            bp.add_variable(v);
        }
        bp.add_comment(
            "Global GameInstance Singleton — Tutte le variabili qui definite persistono in ogni scena!",
            [20.0, 20.0],
            [620.0, 140.0],
            [46, 152, 138],
        );
        bp.compile();
        self.blueprints.write().insert(bp);

        let mut cls = ClassDef::new(
            &name,
            Some("GameInstance"),
            ClassCategory::Custom,
            "Global Singleton GameInstance persisting variables across all scenes.",
        );
        cls.icon = "GI".into();
        cls.color = [46, 184, 168];
        cls.placeable = false;
        cls.blueprint_name = Some(name.clone());
        cls.folder = "Blueprints".into();
        self.ctx.classes.write().classes.insert(name.clone(), cls);
        self.active_blueprint_name = name.clone();
        name
    }
}

fn draw_gameplay_tab(ui: &mut egui::Ui, s: &mut EngineSettings) -> bool {
    let mut dirty = false;
    ui.heading("🎮 Gameplay, Movement & Camera");
    ui.separator();

    egui::Grid::new("settings_gameplay_grid")
        .num_columns(2)
        .spacing([18.0, 10.0])
        .show(ui, |ui| {
            ui.strong("Movement Mode");
            ui.horizontal(|ui| {
                if ui
                    .selectable_value(
                        &mut s.movement_mode,
                        MovementMode::Modern,
                        MovementMode::Modern.label(),
                    )
                    .changed()
                {
                    dirty = true;
                }
                if ui
                    .selectable_value(
                        &mut s.movement_mode,
                        MovementMode::Tank,
                        MovementMode::Tank.label(),
                    )
                    .changed()
                {
                    dirty = true;
                }
            });
            ui.end_row();

            ui.strong("Gameplay Camera Mode");
            ui.horizontal(|ui| {
                for mode in [
                    GameplayCameraMode::ThirdPerson,
                    GameplayCameraMode::FirstPerson,
                    GameplayCameraMode::FixedCamera,
                ] {
                    if ui
                        .selectable_value(&mut s.camera_mode, mode, mode.label())
                        .changed()
                    {
                        dirty = true;
                    }
                }
            });
            ui.end_row();

            ui.label("Walk Speed (m/s)");
            dirty |= ui
                .add(egui::Slider::new(&mut s.walk_speed, 1.0..=12.0))
                .changed();
            ui.end_row();

            ui.label("Sprint Multiplier");
            dirty |= ui
                .add(egui::Slider::new(&mut s.sprint_multiplier, 1.0..=3.0))
                .changed();
            ui.end_row();

            ui.label("Jump Velocity (m/s)");
            dirty |= ui
                .add(egui::Slider::new(&mut s.jump_velocity, 2.0..=15.0))
                .changed();
            ui.end_row();

            ui.label("Tank Turn Speed (rad/s)");
            dirty |= ui
                .add(egui::Slider::new(&mut s.tank_turn_speed, 0.8..=6.0))
                .changed();
            ui.end_row();

            ui.label("Mouse Look Sensitivity");
            dirty |= ui
                .add(egui::Slider::new(&mut s.mouse_sensitivity, 0.2..=3.5))
                .changed();
            ui.end_row();

            ui.label("Invert Mouse Y");
            dirty |= ui
                .checkbox(&mut s.invert_y, "Invert vertical look axis")
                .changed();
            ui.end_row();

            ui.label("Third-Person Boom Distance");
            dirty |= ui
                .add(egui::Slider::new(&mut s.camera_distance, 2.0..=12.0))
                .changed();
            ui.end_row();

            ui.label("Camera Field of View (FOV)");
            dirty |= ui
                .add(egui::Slider::new(&mut s.camera_fov, 35.0..=110.0).suffix("°"))
                .changed();
            ui.end_row();

            ui.label("Fixed Camera Position (X, Y, Z)");
            ui.horizontal(|ui| {
                dirty |= ui
                    .add(
                        egui::DragValue::new(&mut s.fixed_camera_pos[0])
                            .speed(0.1)
                            .prefix("X: "),
                    )
                    .changed();
                dirty |= ui
                    .add(
                        egui::DragValue::new(&mut s.fixed_camera_pos[1])
                            .speed(0.1)
                            .prefix("Y: "),
                    )
                    .changed();
                dirty |= ui
                    .add(
                        egui::DragValue::new(&mut s.fixed_camera_pos[2])
                            .speed(0.1)
                            .prefix("Z: "),
                    )
                    .changed();
            });
            ui.end_row();
        });

    ui.add_space(8.0);
    ui.small("Tip: Movement Mode e Camera Mode sono indipendenti — puoi usare tutte e 6 le combinazioni (es. Fixed Camera + Modern come RE HD Remaster Alternative, oppure Fixed Camera + Tank classico).");
    dirty
}

fn draw_rendering_tab(
    ui: &mut egui::Ui,
    s: &mut EngineSettings,
    director: &mut AtmosphereAndLightingDirector,
    preview_biome_fog: &mut bool,
) -> bool {
    use engine_render::gi::GiQuality;
    use engine_render::nextgen_pipeline::BiomeRenderProfile;
    let initial_tier = s.raster_quality_tier;
    let mut dirty = false;
    ui.heading("Rendering, GI e atmosfera");
    ui.separator();
    ui.small("Le luci Directional e Sky Light della scena si modificano nell'Inspector. I valori ambiente del progetto alimentano il renderer quando manca la luce corrispondente.");

    ui.checkbox(preview_biome_fog, "Preview biome fog")
        .on_hover_text(
            "Preview the biome's fog density without changing project settings. A positive \
             density can make fog visible where the current graphics profile and view mode \
             allow it. RTX also requires Height fog in RTX. Preview pauses during Play In Editor.",
        );
    ui.horizontal_wrapped(|ui| {
        ui.strong("Biome Presets (PDA_BiomeRenderProfile):");
        for (lbl, prof) in [
            (
                "⛈ Mansion Storm",
                BiomeRenderProfile::preset_mansion_storm(),
            ),
            (
                "☀ Mediterranean Noon",
                BiomeRenderProfile::preset_mediterranean_noon(),
            ),
            ("❄ Alpine Snow", BiomeRenderProfile::preset_alpine_snow()),
            (
                "🌧 Cyber Rain Noir",
                BiomeRenderProfile::preset_cyber_rain_noir(),
            ),
            (
                "🕳 Cave: Mezzogiorno Zenitale",
                BiomeRenderProfile::preset_cave_zenith_noon(),
            ),
            (
                "🌅 Cave: Pomeriggio Caldo",
                BiomeRenderProfile::preset_cave_warm_afternoon(),
            ),
            (
                "☁ Cave: Nuvoloso",
                BiomeRenderProfile::preset_cave_overcast(),
            ),
            (
                "🌌 Cave: Crepuscolo",
                BiomeRenderProfile::preset_cave_twilight(),
            ),
        ] {
            if ui.button(lbl).clicked() {
                director.transition_to_profile(prof, 0.0);
                let (_, _, sun_int) = director.compute_sun_light();
                s.sun_intensity = sun_int;
                s.gi_intensity = director.current.gi_intensity;
                s.exposure = director.current.exposure;
                s.bloom_intensity = director.current.bloom_intensity;
                s.saturation = director.current.saturation;
                s.vignette = director.current.vignette;
                if !*preview_biome_fog {
                    s.fog_density = director.current.volumetric_fog_density;
                }
                dirty = true;
            }
        }
    });
    ui.add_space(6.0);

    egui::Grid::new("settings_render_grid").num_columns(2).spacing([18.0, 10.0]).show(ui, |ui| {
        ui.strong("Qualità illuminazione globale");
        ui.horizontal(|ui| {
            for quality in GiQuality::ALL {
                dirty |= ui.selectable_value(&mut s.gi_quality, quality, quality.label()).changed();
            }
        });
        ui.end_row();

        ui.label("Time of Day (0..24h)");
        if ui.add(egui::Slider::new(&mut director.current.time_of_day_hours, 0.0..=24.0).suffix("h")).changed() {
            let (_, _, sun_int) = director.compute_sun_light();
            s.sun_intensity = sun_int;
            dirty = true;
        }
        ui.end_row();

        ui.label("Volumetric Clouds Coverage");
        if ui.add(egui::Slider::new(&mut director.current.cloud_coverage, 0.0..=1.0)).changed() {
            let (_, _, sun_int) = director.compute_sun_light();
            s.sun_intensity = sun_int;
            dirty = true;
        }
        ui.end_row();

        ui.label("MPC Wetness / Rain Puddles");
        dirty |= ui.add(egui::Slider::new(&mut director.current.mpc.wetness, 0.0..=1.0)).changed();
        ui.end_row();

        ui.label("MPC Snow Accumulation");
        dirty |= ui.add(egui::Slider::new(&mut director.current.mpc.snow_accumulation, 0.0..=1.0)).changed();
        ui.end_row();

        ui.label("Nanite WPO / RVT / HW RT");
        ui.horizontal(|ui| {
            dirty |= ui.checkbox(&mut director.geometry.nanite_clusters_enabled, "Nanite Clusters").changed();
            dirty |= ui.checkbox(&mut director.geometry.rvt_virtual_texturing, "RVT Virtual Tex").changed();
            dirty |= ui.checkbox(&mut director.hw_raytracing_enabled, "HW Ray Tracing").changed();
        });
        ui.end_row();

        ui.label("Intensità GI di default");
        dirty |= ui.add(egui::DragValue::new(&mut s.gi_intensity).speed(0.01).range(0.0..=f32::MAX)).changed();
        ui.end_row();

        ui.label("GI Multi-Bounce Strength");
        dirty |= ui.add(egui::DragValue::new(&mut s.gi_bounce_strength).speed(0.01).range(0.0..=f32::MAX)).changed();
        ui.end_row();

        ui.label("Ambient Occlusion Strength");
        dirty |= ui.add(egui::Slider::new(&mut s.gi_ao_strength, 0.0..=1.0)).changed();
        ui.end_row();

        ui.label("Intensità sole di default");
        dirty |= ui.add(egui::DragValue::new(&mut s.sun_intensity).speed(0.01).range(0.0..=f32::MAX)).changed();
        ui.end_row();

        ui.label("Bloom Intensity");
        dirty |= ui.add(egui::DragValue::new(&mut s.bloom_intensity).speed(0.01).range(0.0..=f32::MAX)).changed();
        ui.end_row();

        ui.label("ACES / AgX Exposure");
        dirty |= ui.add(egui::DragValue::new(&mut s.exposure).speed(0.01).range(0.0..=f32::MAX)).changed();
        ui.end_row();

        ui.label("Color Saturation");
        dirty |= ui.add(egui::DragValue::new(&mut s.saturation).speed(0.01).range(0.0..=f32::MAX)).changed();
        ui.end_row();

        ui.label("Cinematic Vignette");
        dirty |= ui.add(egui::Slider::new(&mut s.vignette, 0.0..=1.0)).changed();
        ui.end_row();

        use engine_render::adaptive_quality::{AdaptiveQualityController, QualityTier};
        ui.label("Raster quality profile");
        egui::ComboBox::from_id_salt("raster_quality").selected_text(s.raster_quality_tier.label()).show_ui(ui, |ui| {
            for tier in QualityTier::ALL {
                if ui.selectable_value(&mut s.raster_quality_tier,tier,tier.label()).changed() {
                    if tier != QualityTier::Custom {
                        let mut preset = RenderSettings::default();
                        preset.apply_engine_video_settings(s);
                        AdaptiveQualityController::apply_tier(tier,&mut preset);
                        s.gi_quality = preset.gi_quality;
                        s.gi_ao_strength = preset.gi_ao_strength;
                        s.fog_density = preset.fog_density;
                        s.bloom_intensity = preset.bloom_intensity;
                        s.raster_render_scale = preset.render_scale.clamp(0.5,1.0);
                        s.raster_target_fps = preset.raster_target_fps;
                        s.raster_detail = preset.raster_detail;
                        s.raster_aa = preset.raster_aa;
                    }
                    dirty = true;
                }
            }
        });
        ui.end_row();
        ui.label("Internal resolution scale");
        if ui.add(egui::Slider::new(&mut s.raster_render_scale,0.5..=1.0).fixed_decimals(2)).changed() {
            s.raster_quality_tier = QualityTier::Custom;
            dirty = true;
        }
        ui.end_row();
        ui.label("Dynamic resolution");
        let mut dynamic = s.raster_target_fps != 0;
        if ui.checkbox(&mut dynamic,"Adapt to GPU time").changed() {
            s.raster_target_fps = if dynamic {30} else {0};
            s.raster_quality_tier = QualityTier::Custom;
            dirty = true;
        }
        ui.end_row();
        if dynamic {
            ui.label("GPU target FPS");
            if ui.add(egui::DragValue::new(&mut s.raster_target_fps).range(15..=240)).changed() {
                s.raster_quality_tier = QualityTier::Custom;
                dirty = true;
            }
            ui.end_row();
        }

        ui.label("Raster shadows");
        egui::ComboBox::from_id_salt("raster_shadows").selected_text(
            s.raster_detail.shadow_quality.map(|q|format!("{q:?}")).unwrap_or_else(||"Match GI".into())
        ).show_ui(ui,|ui|{
            dirty |= ui.selectable_value(&mut s.raster_detail.shadow_quality,None,"Match GI").changed();
            for q in engine_core::settings::GiQuality::ALL {
                dirty |= ui.selectable_value(&mut s.raster_detail.shadow_quality,Some(q),format!("{q:?}")).changed();
            }
        });
        ui.end_row();
        ui.label("Draw distance (0 = camera)");
        dirty |= ui.add(egui::DragValue::new(&mut s.raster_detail.draw_distance).speed(1.0).range(0.0..=100000.0)).changed();
        ui.end_row();
        ui.label("LOD bias");
        dirty |= ui.add(egui::Slider::new(&mut s.raster_detail.lod_bias,-2.0..=2.0)).changed();
        ui.end_row();
        ui.label("Texture mip bias");
        dirty |= ui.add(egui::Slider::new(&mut s.raster_detail.texture_mip_bias,-1.0..=3.0)).changed();
        ui.end_row();
        ui.label("Raster effects");
        ui.horizontal(|ui|{
            dirty |= ui.checkbox(&mut s.raster_detail.particles,"Particles").changed();
            dirty |= ui.checkbox(&mut s.raster_detail.reflections,"Reflections").changed();
        });
        ui.end_row();

        ui.label("Raster anti-aliasing");
        use engine_core::settings::RasterAa;
        let aa_label = |mode| match mode {
            RasterAa::Native => "Native", RasterAa::Fxaa => "FXAA", RasterAa::Taa => "TAA",
        };
        egui::ComboBox::from_id_salt("raster_aa").selected_text(aa_label(s.raster_aa)).show_ui(ui, |ui| {
            for mode in [RasterAa::Native, RasterAa::Fxaa, RasterAa::Taa] {
                dirty |= ui.selectable_value(&mut s.raster_aa, mode, aa_label(mode)).changed();
            }
        });
        ui.end_row();
        if s.raster_aa != RasterAa::Native {
            ui.label("Resolve sharpening");
            dirty |= ui.add(egui::Slider::new(&mut s.temporal_sharpen, 0.0..=1.0)).changed();
            ui.end_row();
        }

        ui.label("Volumetric Fog Density");
        dirty |= ui.add(egui::DragValue::new(&mut s.fog_density).speed(0.001).range(0.0..=f32::MAX)).changed();
        dirty |= ui.checkbox(&mut s.rtx_height_fog_enabled, "Height fog in RTX")
            .on_hover_text("Apply the configured density to surface hits in production RTX Lit mode. Raster fog is unchanged.")
            .changed();
        ui.end_row();

        dirty |= draw_video_effect_controls(ui, &mut s.video_effects);
    });
    if dirty && s.raster_quality_tier == initial_tier {
        s.raster_quality_tier = engine_core::settings::QualityTier::Custom;
    }
    dirty
}

pub(crate) fn apply_render_settings(
    renderer: &mut RenderSettings,
    settings: &EngineSettings,
    atmosphere: &AtmosphereAndLightingDirector,
) {
    atmosphere.apply_to_render_settings(renderer);
    renderer.apply_engine_video_settings(settings);
}

pub(crate) fn apply_biome_fog_preview(
    renderer: &mut RenderSettings,
    atmosphere: &AtmosphereAndLightingDirector,
    preview_biome_fog: bool,
    pie_active: bool,
) -> Option<f32> {
    (preview_biome_fog && !pie_active).then(|| {
        std::mem::replace(
            &mut renderer.fog_density,
            atmosphere.current.volumetric_fog_density,
        )
    })
}

pub(crate) fn draw_video_effect_controls(ui: &mut egui::Ui, effects: &mut VideoEffects) -> bool {
    let mut changed = false;
    ui.label("Griglia di snap dei vertici")
        .on_hover_text("0 disattiva lo snap");
    changed |= ui
        .add(
            egui::DragValue::new(&mut effects.vertex_snap_grid)
                .speed(1.0)
                .range(0.0..=f32::MAX),
        )
        .changed();
    ui.end_row();
    ui.label("Livelli di colore")
        .on_hover_text("0 disattiva la quantizzazione");
    changed |= ui
        .add(
            egui::DragValue::new(&mut effects.color_levels)
                .speed(1.0)
                .range(0.0..=f32::MAX),
        )
        .changed();
    ui.end_row();
    ui.label("Intensità scanline CRT")
        .on_hover_text("0 disattiva le scanline");
    changed |= ui
        .add(
            egui::DragValue::new(&mut effects.crt_scanlines)
                .speed(0.01)
                .range(0.0..=1.0),
        )
        .changed();
    ui.end_row();
    changed
}

fn draw_physics_tab(
    ui: &mut egui::Ui,
    s: &mut EngineSettings,
    ctx: &engine_core::EngineContext,
    matrix: &mut MaterialInteractionMatrix,
    selected_a: &mut MaterialKind,
    selected_b: &mut MaterialKind,
) -> bool {
    use engine_physics::collision_system::{
        validate_world_collisions, CollisionPreset, ObjectChannel, TraceChannel,
    };
    let mut dirty = false;
    ui.heading("⚙ Physics (Rapier3D) & Collision Channels");
    ui.separator();

    egui::Grid::new("settings_physics_grid")
        .num_columns(2)
        .spacing([18.0, 10.0])
        .show(ui, |ui| {
            ui.label("Gravity Y (m/s²)");
            dirty |= ui
                .add(egui::Slider::new(&mut s.gravity_y, -30.0..=0.0))
                .changed();
            ui.end_row();

            ui.label("Physics Time Scale");
            dirty |= ui
                .add(egui::Slider::new(&mut s.physics_time_scale, 0.05..=3.0))
                .changed();
            ui.end_row();

            ui.label("Water Buoyancy Plane");
            dirty |= ui
                .checkbox(
                    &mut s.water_buoyancy_enabled,
                    "Enable water floating & drag",
                )
                .changed();
            ui.end_row();

            ui.label("Water Level Height (Y)");
            dirty |= ui
                .add(egui::Slider::new(&mut s.water_level, -5.0..=10.0))
                .changed();
            ui.end_row();
        });

    ui.add_space(12.0);
    ui.strong("🛡 Collision Presets & Channel Matrix (Object + Trace Channels)");
    ui.separator();
    egui::Grid::new("collision_matrix_grid")
        .striped(true)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            ui.strong("Preset");
            ui.strong("WorldStatic");
            ui.strong("Pawn");
            ui.strong("Projectile");
            ui.strong("Hitbox");
            ui.strong("WeaponTrace");
            ui.end_row();
            for preset in [
                CollisionPreset::BlockAll,
                CollisionPreset::Projectile,
                CollisionPreset::Interactable,
                CollisionPreset::Hitbox,
                CollisionPreset::RagdollDebris,
                CollisionPreset::GhostPhase,
            ] {
                ui.label(format!("{:?}", preset));
                ui.small(format!(
                    "{:?}",
                    preset.response_to(ObjectChannel::WorldStatic)
                ));
                ui.small(format!("{:?}", preset.response_to(ObjectChannel::Pawn)));
                ui.small(format!(
                    "{:?}",
                    preset.response_to(ObjectChannel::Projectile)
                ));
                ui.small(format!("{:?}", preset.response_to(ObjectChannel::Hitbox)));
                ui.small(format!(
                    "{:?}",
                    preset.trace_response(TraceChannel::WeaponTrace)
                ));
                ui.end_row();
            }
        });

    ui.add_space(12.0);
    ui.strong("Physical Material Interaction Asset");
    ui.label("Le regole agiscono sui contatti PIE e sono salvate in Content/Physics/ContactMaterialInteractions.json.");
    let mut dirty = false;
    ui.horizontal(|ui| {
        ui.label("Material A");
        egui::ComboBox::from_id_salt("interaction_material_a")
            .selected_text(format!("{:?}", selected_a))
            .show_ui(ui, |ui| {
                for kind in MaterialKind::ALL {
                    ui.selectable_value(selected_a, kind, format!("{:?}", kind));
                }
            });
        ui.label("Material B");
        egui::ComboBox::from_id_salt("interaction_material_b")
            .selected_text(format!("{:?}", selected_b))
            .show_ui(ui, |ui| {
                for kind in MaterialKind::ALL {
                    ui.selectable_value(selected_b, kind, format!("{:?}", kind));
                }
            });
    });
    let mut interaction = matrix.resolve(*selected_a, *selected_b);
    let had_override = matrix.has_override(*selected_a, *selected_b);
    let mut interaction_dirty = false;
    let mut remove_override = false;
    egui::Grid::new("physical_material_pair_grid")
        .num_columns(2)
        .spacing([18.0, 8.0])
        .show(ui, |ui| {
            ui.label("Rule source");
            ui.label(if matrix.has_authored_override(*selected_a, *selected_b) {
                "Project-authored pair override"
            } else if had_override {
                "Calibrated engine preset"
            } else {
                "Combined material presets"
            });
            ui.end_row();
            ui.label("Static friction");
            interaction_dirty |= ui
                .add(egui::Slider::new(
                    &mut interaction.static_friction,
                    0.0..=2.0,
                ))
                .changed();
            ui.end_row();
            ui.label("Dynamic friction");
            interaction_dirty |= ui
                .add(egui::Slider::new(
                    &mut interaction.dynamic_friction,
                    0.0..=2.0,
                ))
                .changed();
            ui.end_row();
            ui.label("Restitution");
            interaction_dirty |= ui
                .add(egui::Slider::new(&mut interaction.restitution, 0.0..=1.0))
                .changed();
            ui.end_row();
            ui.label("Rolling resistance");
            interaction_dirty |= ui
                .add(egui::Slider::new(
                    &mut interaction.rolling_resistance,
                    0.0..=0.5,
                ))
                .changed();
            ui.end_row();
            ui.label("Impact absorption");
            interaction_dirty |= ui
                .add(egui::Slider::new(
                    &mut interaction.impact_absorption,
                    0.0..=1.0,
                ))
                .changed();
            ui.end_row();
        });
    ui.horizontal(|ui| {
        ui.label("Impact effect");
        egui::ComboBox::from_id_salt("interaction_effect_profile")
            .selected_text(format!("{:?}", interaction.effect))
            .show_ui(ui, |ui| {
                for effect in [
                    ImpactEffectProfile::MetalSparks,
                    ImpactEffectProfile::StoneDust,
                    ImpactEffectProfile::WoodSplinters,
                    ImpactEffectProfile::GlassShatter,
                    ImpactEffectProfile::SoftThud,
                    ImpactEffectProfile::WaterSplash,
                    ImpactEffectProfile::MudSpray,
                    ImpactEffectProfile::SnowPuff,
                ] {
                    interaction_dirty |= ui
                        .selectable_value(&mut interaction.effect, effect, format!("{:?}", effect))
                        .changed();
                }
            });
        if had_override && ui.button("Remove override").clicked() {
            remove_override = true;
        }
    });
    if remove_override {
        dirty |= matrix.remove_override(*selected_a, *selected_b);
    } else if interaction_dirty {
        matrix.set_override(*selected_a, *selected_b, interaction);
        dirty = true;
    }

    ui.add_space(10.0);
    ui.strong("🔧 EUW_CollisionSetupTool — Live World Validator");
    let issues = validate_world_collisions(&ctx.world.read());
    if issues.is_empty() {
        ui.colored_label(
            egui::Color32::from_rgb(108, 235, 152),
            "✓ Tutti gli attori del livello superano la validazione collisioni (0 errori).",
        );
    } else {
        for iss in &issues {
            ui.colored_label(
                egui::Color32::from_rgb(245, 185, 75),
                format!("⚠ [{}] {}", iss.code, iss.message),
            );
        }
    }
    dirty
}

fn draw_audio_tab(ui: &mut egui::Ui, s: &mut EngineSettings) -> bool {
    let mut dirty = false;
    ui.heading("🎵 Audio (Windows WASAPI / MetaSound)");
    ui.separator();

    egui::Grid::new("settings_audio_grid")
        .num_columns(2)
        .spacing([18.0, 10.0])
        .show(ui, |ui| {
            ui.label("Master Volume");
            dirty |= ui
                .add(egui::Slider::new(&mut s.master_volume, 0.0..=1.5))
                .changed();
            ui.end_row();

            ui.label("SFX Bus Volume");
            dirty |= ui
                .add(egui::Slider::new(&mut s.sfx_volume, 0.0..=1.5))
                .changed();
            ui.end_row();

            ui.label("Ambient Bus Volume");
            dirty |= ui
                .add(egui::Slider::new(&mut s.ambient_volume, 0.0..=1.5))
                .changed();
            ui.end_row();

            ui.label("Mute All Audio");
            dirty |= ui
                .checkbox(&mut s.mute_audio, "Mute Master / SFX / Ambient buses")
                .changed();
            ui.end_row();
        });
    dirty
}

fn draw_ai_mcp_tab(ui: &mut egui::Ui, s: &mut EngineSettings) -> bool {
    let mut dirty = false;
    ui.heading("🤖 Enemy AI & Agent MCP Bridge");
    ui.separator();

    egui::Grid::new("settings_ai_grid")
        .num_columns(2)
        .spacing([18.0, 10.0])
        .show(ui, |ui| {
            ui.label("Enemy AI Enabled (PIE)");
            dirty |= ui
                .checkbox(
                    &mut s.ai_enabled,
                    "Run Perception, Behavior Trees & Tactical Steering",
                )
                .changed();
            ui.end_row();

            ui.label("Max Concurrent Attackers");
            dirty |= ui
                .add(egui::Slider::new(&mut s.max_attack_tokens, 1..=8))
                .changed();
            ui.end_row();

            ui.label("AI MCP Bridge Port");
            dirty |= ui
                .add(egui::DragValue::new(&mut s.mcp_port).range(1024..=65535))
                .changed();
            ui.end_row();
        });
    dirty
}

fn draw_editor_tab(ui: &mut egui::Ui, s: &mut EngineSettings) -> bool {
    let mut dirty = false;
    ui.heading("🖥 Editor & Viewport Preferences");
    ui.separator();

    egui::Grid::new("settings_editor_grid")
        .num_columns(2)
        .spacing([18.0, 10.0])
        .show(ui, |ui| {
            ui.label("Viewport Camera Fly Speed");
            dirty |= ui
                .add(egui::Slider::new(&mut s.camera_fly_speed, 2.0..=50.0))
                .changed();
            ui.end_row();

            ui.label("Position Grid Snap (0 = Off)");
            dirty |= ui
                .add(egui::Slider::new(&mut s.grid_snap, 0.0..=4.0))
                .changed();
            ui.end_row();

            ui.label("Rotation Snap Degrees (0 = Off)");
            dirty |= ui
                .add(egui::Slider::new(&mut s.rot_snap_deg, 0.0..=90.0))
                .changed();
            ui.end_row();

            ui.label("Scale Snap Step (0 = Off)");
            dirty |= ui
                .add(egui::Slider::new(&mut s.scale_snap, 0.0..=1.0))
                .changed();
            ui.end_row();

            ui.label("Show 3D Transform Gizmo");
            dirty |= ui
                .checkbox(
                    &mut s.show_gizmo,
                    "Display Move / Rotate / Scale viewport gizmos",
                )
                .changed();
            ui.end_row();

            ui.label("Auto-Save Project Settings");
            dirty |= ui
                .checkbox(
                    &mut s.auto_save_enabled,
                    "Save engine_settings.json on Project Save",
                )
                .changed();
            ui.end_row();
        });
    dirty
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_render::gi::GiQuality;
    use engine_render::view_mode::ViewportMode;

    #[test]
    fn biome_fog_preview_only_overrides_live_density() {
        let mut atmosphere = AtmosphereAndLightingDirector::default();
        atmosphere.current.volumetric_fog_density = 0.045;

        for (fog_density, rtx_height_fog_enabled) in [(0.0, false), (0.012, true)] {
            let settings = EngineSettings {
                fog_density,
                rtx_height_fog_enabled,
                gi_quality: GiQuality::Low,
                ..EngineSettings::default()
            };
            let authored = serde_json::to_value(&settings).unwrap();
            let mut renderer = RenderSettings {
                view_mode: ViewportMode::Wireframe,
                ..RenderSettings::default()
            };

            apply_render_settings(&mut renderer, &settings, &atmosphere);
            for (preview, pie_active, expected_density) in [
                (false, false, fog_density),
                (true, false, 0.045),
                (true, true, fog_density),
                (true, false, 0.045),
                (false, false, fog_density),
            ] {
                let previous_density =
                    apply_biome_fog_preview(&mut renderer, &atmosphere, preview, pie_active);
                assert_eq!(renderer.fog_density, expected_density);
                assert_eq!(renderer.rtx_height_fog_enabled, rtx_height_fog_enabled);
                assert_eq!(renderer.gi_quality, GiQuality::Low);
                assert_eq!(renderer.view_mode, ViewportMode::Wireframe);
                assert_eq!(serde_json::to_value(&settings).unwrap(), authored);
                if let Some(density) = previous_density {
                    renderer.fog_density = density;
                }
                assert_eq!(renderer.fog_density, settings.fog_density);
            }
        }
    }
}
