//! Advanced VFX Engine Editor (`app/panels/niagara/`, `§4`, `§5`, `§18`, `§22`, `§26`):
//! - **Modalità Semplice (`§5`)**: 8-Category 115+ Preset Library, AI Natural-Language Authoring,
//!   12 Intuitive Semantic Controls (`SimpleModeControls`), A/B Variant Comparison, Environment Reactivity.
//! - **Modalità Avanzata (`§4`, `§5`, `§22`)**: 9-Stage Visual Effect Graph + Cached SPIR-V Compiler,
//!   UE5 Emitter Stack Cards, Multi-Phase Timeline Scrubber, Undo/Redo, Auto-Save / `.vfx.json` Hot-Reload,
//!   Integrated VFX Profiler, 8 Diagnostic Views & Automated Optimization Advisor.
//! - **5 Interactive Laboratory Scenes (`§26`)**: `VFX Laboratory`, `Fire Laboratory`,
//!   `Anime Combat Laboratory`, `Physics VFX Laboratory`, `VFX Stress Test`.

mod overview;
mod vfx_advanced;
pub(crate) mod vfx_labs;
mod wizard;

use crate::{theme, EditorApp};
use engine_render::niagara::graph::VfxGraph;
use engine_render::niagara::{
    generate_vfx_from_prompt, NiagaraSystemAsset, ScalabilityTier, SimpleModeControls,
    VfxPresetCategory, VfxVersionedEnvelope,
};
use glam::Vec3;
use vfx_labs::VfxLabKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VfxEditorMode {
    Simple,
    Advanced,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NiagaraSelection {
    SystemProperties,
    UserParameters,
    Emitter(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NiagaraBottomTab {
    Timeline,
    Profiler,
    SurfaceTable,
    NiagaraLog,
}

pub(crate) struct NiagaraEditorState {
    pub mode: VfxEditorMode,
    pub show_9_stage_graph: bool,
    pub selection: NiagaraSelection,
    pub bottom_tab: NiagaraBottomTab,
    pub graph_pan: egui::Vec2,
    pub timeline_time: f32,
    pub playback_speed: f32,
    pub preview_env_idx: u8,
    preview: Option<overview::SystemPreview>,
    preview_yaw: f32,
    preview_elevation: f32,
    pub playing: bool,
    pub details_search: String,
    pub preset_search: String,
    pub selected_category: Option<VfxPresetCategory>,
    pub simple_controls: SimpleModeControls,
    pub clean_preset_base: Option<NiagaraSystemAsset>,
    pub variant_a_snapshot: Option<NiagaraSystemAsset>,
    pub ai_prompt: String,
    pub active_graph: VfxGraph,
    pub graph_node_search: String,
    pub last_compile_status: String,
    pub undo_stack: Vec<NiagaraSystemAsset>,
    pub redo_stack: Vec<NiagaraSystemAsset>,
    pub show_wizard: bool,
    pub wizard_selected: usize,
    pub new_system_name: String,
}

impl Default for NiagaraEditorState {
    fn default() -> Self {
        let initial_bundle =
            generate_vfx_from_prompt("fuoco realistico da campo con scintille e fumo");
        Self {
            mode: VfxEditorMode::Simple,
            show_9_stage_graph: true,
            selection: NiagaraSelection::Emitter(0),
            bottom_tab: NiagaraBottomTab::Profiler,
            graph_pan: egui::Vec2::ZERO,
            timeline_time: 0.0,
            playback_speed: 1.0,
            preview_env_idx: 0,
            preview: None,
            preview_yaw: 0.30,
            preview_elevation: 0.24,
            playing: true,
            details_search: String::new(),
            preset_search: String::new(),
            selected_category: None,
            simple_controls: SimpleModeControls::default(),
            clean_preset_base: None,
            variant_a_snapshot: None,
            ai_prompt: "fuoco blu alto 3 metri con scintille e vento".into(),
            active_graph: initial_bundle.graph,
            graph_node_search: String::new(),
            last_compile_status: "SPIR-V Cache Ready".into(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            show_wizard: false,
            wizard_selected: 0,
            new_system_name: "NS_NewSystem".into(),
        }
    }
}

impl EditorApp {
    fn niagara_preview_duration(&self) -> f32 {
        self.niagara
            .vfx
            .library
            .get(&self.active_niagara_system)
            .map_or(1.0, |system| system.duration.max(1.0 / 60.0))
    }

    pub(crate) fn push_vfx_undo_snapshot(&mut self) {
        if let Some(cur) = self
            .niagara
            .vfx
            .library
            .get(&self.active_niagara_system)
            .cloned()
        {
            if self.niagara_ui.undo_stack.len() >= 32 {
                self.niagara_ui.undo_stack.remove(0);
            }
            self.niagara_ui.undo_stack.push(cur);
            self.niagara_ui.redo_stack.clear();
        }
    }

    pub(crate) fn sync_simple_controls_from_active(&mut self) {
        if let Some(sys) = self
            .niagara
            .vfx
            .library
            .get(&self.active_niagara_system)
            .cloned()
        {
            self.niagara_ui.simple_controls.duration_s = sys.duration;
            self.niagara_ui.simple_controls.intensity = sys.default_params.intensity;
            self.niagara_ui.simple_controls.color = sys.default_params.color;
            if let Some(em) = sys.emitters.first() {
                self.niagara_ui.simple_controls.temperature_kelvin =
                    em.temperature_kelvin.max(800.0);
            }
            self.niagara_ui.clean_preset_base = Some(sys);
        }
    }

    fn save_active_vfx_envelope_to_disk(&mut self) {
        let Some(sys) = self
            .niagara
            .vfx
            .library
            .get(&self.active_niagara_system)
            .cloned()
        else {
            return;
        };
        let dir = self.current_project.content_dir().join("Particles");
        let _ = std::fs::create_dir_all(&dir);
        let sys_name = sys.name.clone();
        let (asset_id, path) = self
            .niagara
            .vfx
            .project_system_source(&sys_name)
            .map(|(id, path)| (id.to_owned(), path.to_owned()))
            .unwrap_or_else(|| (sys_name.clone(), dir.join(format!("{sys_name}.vfx.json"))));
        let env = VfxVersionedEnvelope::wrap("NiagaraSystemAsset", asset_id, sys);
        if let Ok(txt) = env.to_pretty_json() {
            if std::fs::write(&path, txt).is_ok() {
                self.show_toast(format!(
                    "💾 Salvato '{}' in {:?}",
                    self.active_niagara_system, path
                ));
            }
        }
    }

    fn hot_reload_active_vfx_from_disk(&mut self) {
        let path = self
            .niagara
            .vfx
            .project_system_source(&self.active_niagara_system)
            .map(|(_, path)| path.to_owned())
            .unwrap_or_else(|| {
                self.current_project
                    .content_dir()
                    .join("Particles")
                    .join(format!("{}.vfx.json", self.active_niagara_system))
            });
        if let Ok(txt) = std::fs::read_to_string(&path) {
            if let Ok(env) = serde_json::from_str::<VfxVersionedEnvelope<NiagaraSystemAsset>>(&txt)
            {
                self.push_vfx_undo_snapshot();
                self.niagara
                    .vfx
                    .library
                    .insert(env.payload.name.clone(), env.payload.clone());
                self.active_niagara_system = env.payload.name;
                self.sync_simple_controls_from_active();
                self.show_toast("🔄 Hot-Reload VFX completato da disco (.vfx.json)!");
                return;
            }
        }
        self.show_toast(
            "Nessun file .vfx.json trovato su disco per questo preset (usa 💾 Save VFX)",
        );
    }

    /// Renders the unified **Simple + Advanced VFX Editor** inside its docked UE5 Document Tab.
    pub(crate) fn draw_niagara_editor_body(&mut self, ui: &mut egui::Ui) {
        let sys_names: Vec<String> = {
            let mut names: Vec<String> = self.niagara.vfx.library.keys().cloned().collect();
            names.sort();
            names
        };
        if self.active_niagara_system.is_empty()
            || !self
                .niagara
                .vfx
                .library
                .contains_key(&self.active_niagara_system)
        {
            if let Some(first) = sys_names.first() {
                self.active_niagara_system = first.clone();
                self.sync_simple_controls_from_active();
            }
        }
        if self.niagara_ui.clean_preset_base.is_none() {
            self.sync_simple_controls_from_active();
        }

        if self.niagara_ui.playing {
            let dt = ui.input(|input| input.stable_dt);
            self.niagara_ui.timeline_time = (self.niagara_ui.timeline_time
                + dt * self.niagara_ui.playback_speed)
                .rem_euclid(self.niagara_preview_duration());
        }

        // 1. TOP UNIFIED VFX ENGINE TOOLBAR (Mode Switcher, Save/Hot-Reload, Undo/Redo, 5 Labs, Scalability)
        ui.horizontal_wrapped(|ui| {
            // Simple vs Advanced Mode Switcher (§5)
            let is_simple = self.niagara_ui.mode == VfxEditorMode::Simple;
            if ui
                .add(
                    egui::Button::new("✨ Modalità Semplice").fill(if is_simple {
                        theme::UE5_ACCENT
                    } else {
                        theme::UE5_HEADER
                    }),
                )
                .clicked()
            {
                self.niagara_ui.mode = VfxEditorMode::Simple;
            }
            if ui
                .add(
                    egui::Button::new("🕸 Modalità Avanzata").fill(if !is_simple {
                        theme::UE5_ACCENT
                    } else {
                        theme::UE5_HEADER
                    }),
                )
                .clicked()
            {
                self.niagara_ui.mode = VfxEditorMode::Advanced;
            }

            ui.separator();
            if ui
                .button("💾 Save VFX")
                .on_hover_text("Salva envelope versionato .vfx.json")
                .clicked()
            {
                self.save_active_vfx_envelope_to_disk();
            }
            if ui
                .button("🔄 Hot-Reload")
                .on_hover_text("Ricarica a caldo .vfx.json da disco")
                .clicked()
            {
                self.hot_reload_active_vfx_from_disk();
            }
            if ui
                .add_enabled(
                    !self.niagara_ui.undo_stack.is_empty(),
                    egui::Button::new("↩"),
                )
                .on_hover_text("Undo VFX")
                .clicked()
            {
                if let Some(prev) = self.niagara_ui.undo_stack.pop() {
                    if let Some(cur) = self
                        .niagara
                        .vfx
                        .library
                        .get(&self.active_niagara_system)
                        .cloned()
                    {
                        self.niagara_ui.redo_stack.push(cur);
                    }
                    self.niagara
                        .vfx
                        .library
                        .insert(self.active_niagara_system.clone(), prev);
                    self.sync_simple_controls_from_active();
                }
            }
            if ui
                .add_enabled(
                    !self.niagara_ui.redo_stack.is_empty(),
                    egui::Button::new("↪"),
                )
                .on_hover_text("Redo VFX")
                .clicked()
            {
                if let Some(next) = self.niagara_ui.redo_stack.pop() {
                    if let Some(cur) = self
                        .niagara
                        .vfx
                        .library
                        .get(&self.active_niagara_system)
                        .cloned()
                    {
                        self.niagara_ui.undo_stack.push(cur);
                    }
                    self.niagara
                        .vfx
                        .library
                        .insert(self.active_niagara_system.clone(), next);
                    self.sync_simple_controls_from_active();
                }
            }
            if ui
                .add(egui::Button::new("+ New").fill(theme::UE5_ADD_GREEN))
                .clicked()
            {
                self.niagara_ui.show_wizard = true;
            }

            ui.separator();
            egui::ComboBox::from_id_salt("niagara_sys_combo")
                .selected_text(&self.active_niagara_system)
                .show_ui(ui, |ui| {
                    for name in &sys_names {
                        if ui
                            .selectable_value(&mut self.active_niagara_system, name.clone(), name)
                            .changed()
                        {
                            self.niagara_ui.clean_preset_base = None;
                        }
                    }
                });
            if ui.button("▶ Spawn in 3D").clicked() {
                let pos = self.camera.target + Vec3::new(0.0, 0.4, 0.0);
                let sys_name = self.active_niagara_system.clone();
                let actor_name = format!("{}_{}", sys_name, self.niagara.vfx.instances.len() + 1);
                self.spawn_niagara_actor(actor_name, pos, Some(&sys_name));
                self.show_toast(format!("✨ Spawnato '{}' nella scena 3D!", sys_name));
            }

            ui.separator();
            // 5 Interactive Laboratory Scenes Dropdown (§26)
            egui::ComboBox::from_id_salt("vfx_5_labs_menu")
                .selected_text("🧪 5 Laboratory Scenes ▾")
                .show_ui(ui, |ui| {
                    let mut chosen_lab = None;
                    for lab in VfxLabKind::ALL {
                        if ui.button(lab.label()).clicked() {
                            chosen_lab = Some(lab);
                        }
                    }
                    if let Some(lab) = chosen_lab {
                        self.open_vfx_laboratory_scene(lab);
                    }
                });

            ui.separator();
            for tier in [
                ScalabilityTier::Minimal,
                ScalabilityTier::Low,
                ScalabilityTier::Medium,
                ScalabilityTier::High,
                ScalabilityTier::Ultra,
            ] {
                ui.selectable_value(
                    &mut self.niagara.vfx.scalability,
                    tier,
                    format!("{:?}", tier),
                );
            }
        });
        ui.separator();

        // 2. BODY: SIMPLE MODE vs ADVANCED MODE (§5)
        match self.niagara_ui.mode {
            VfxEditorMode::Simple => {
                vfx_advanced::draw_simple_mode_body(ui, self);
            }
            VfxEditorMode::Advanced => {
                let avail = ui.available_size();
                let left_w = (avail.x * 0.22).clamp(210.0, 300.0);
                let right_w = (avail.x * 0.24).clamp(230.0, 330.0);
                let center_w = (avail.x - left_w - right_w - 24.0).max(360.0);
                let total_h = (avail.y - 6.0).max(320.0);

                ui.horizontal_top(|ui| {
                    // LEFT COLUMN: Live Preview Viewport (top) + Parameters Panel (bottom)
                    ui.vertical(|ui| {
                        ui.set_min_width(left_w);
                        ui.set_max_width(left_w);
                        let preview_h = (total_h * 0.44).clamp(150.0, 300.0);
                        overview::draw_preview_viewport(ui, self, left_w, preview_h);
                        ui.add_space(6.0);
                        wizard::draw_parameters_panel(
                            ui,
                            self,
                            left_w,
                            (total_h - preview_h - 32.0).max(120.0),
                        );
                    });

                    ui.add_space(8.0);

                    // CENTER COLUMN: 9-Stage Visual Effect Graph OR UE5 Emitter Cards + Timeline/Profiler
                    ui.vertical(|ui| {
                        ui.set_min_width(center_w);
                        ui.set_max_width(center_w);
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut self.niagara_ui.show_9_stage_graph,
                                true,
                                "🕸 9-Stage Visual Effect Graph",
                            );
                            ui.selectable_value(
                                &mut self.niagara_ui.show_9_stage_graph,
                                false,
                                "🟠 Emitter Stack Overview",
                            );
                        });
                        let graph_h = (total_h * 0.63).max(210.0);
                        if self.niagara_ui.show_9_stage_graph {
                            vfx_advanced::draw_9_stage_vfx_graph(ui, self, center_w, graph_h);
                        } else {
                            overview::draw_system_overview_graph(ui, self, center_w, graph_h);
                        }
                        ui.add_space(6.0);
                        overview::draw_bottom_timeline_panel(
                            ui,
                            self,
                            center_w,
                            (total_h - graph_h - 46.0).max(115.0),
                        );
                    });

                    ui.add_space(8.0);

                    // RIGHT COLUMN: Details Stack Inspector
                    egui::Frame::none()
                        .fill(theme::UE5_BG_DARKEST)
                        .rounding(egui::Rounding::same(4.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_min_width(right_w - 16.0);
                                ui.set_max_width(right_w - 16.0);
                                ui.set_min_height((total_h - 16.0).max(260.0));
                                wizard::draw_details_inspector(
                                    ui,
                                    self,
                                    right_w - 16.0,
                                    total_h - 16.0,
                                );
                            });
                        });
                });
            }
        }

        wizard::draw_create_system_wizard(ui.ctx(), self);
    }
}
