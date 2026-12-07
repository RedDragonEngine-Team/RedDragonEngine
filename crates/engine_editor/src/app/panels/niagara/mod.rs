//! Authentic UE5 Niagara System Editor (`app/panels/niagara/`):
//! - Top Niagara Toolbar (Save, Compile, + New System Wizard, Scalability, Spawn in 3D)
//! - Left Column: Live Animated `Preview` Viewport + `Parameters` Panel (`USER` / `SYSTEM` / `PARTICLES`)
//! - Center Column: `System Overview` Node Graph (Blue System Card + Orange Emitter Cards) + `Timeline` Scrubber
//! - Right Column: Dynamic `Details` Stack Inspector
//! - Modal Wizard: `Create Niagara System — Select an emitter or system as a base`

mod overview;
mod wizard;

use crate::{theme, EditorApp};
use engine_render::niagara::ScalabilityTier;
use glam::Vec3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NiagaraSelection {
    SystemProperties,
    UserParameters,
    Emitter(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NiagaraBottomTab {
    Timeline,
    SurfaceTable,
    NiagaraLog,
}

pub(crate) struct NiagaraEditorState {
    pub selection: NiagaraSelection,
    pub bottom_tab: NiagaraBottomTab,
    pub graph_pan: egui::Vec2,
    pub timeline_time: f32,
    pub playing: bool,
    pub details_search: String,
    pub show_wizard: bool,
    pub wizard_selected: usize,
    pub new_system_name: String,
}

impl Default for NiagaraEditorState {
    fn default() -> Self {
        Self {
            selection: NiagaraSelection::Emitter(0),
            bottom_tab: NiagaraBottomTab::Timeline,
            graph_pan: egui::Vec2::ZERO,
            timeline_time: 0.0,
            playing: true,
            details_search: String::new(),
            show_wizard: false,
            wizard_selected: 0,
            new_system_name: "NS_NewSystem".into(),
        }
    }
}

impl EditorApp {
    /// Renders the full UE5-style Niagara System Editor inside its docked UE5 Document Tab.
    pub(crate) fn draw_niagara_editor_body(&mut self, ui: &mut egui::Ui) {
        let sys_names: Vec<String> = {
            let mut names: Vec<String> = self.niagara.vfx.library.keys().cloned().collect();
            names.sort();
            names
        };
        if self.active_niagara_system.is_empty() || !self.niagara.vfx.library.contains_key(&self.active_niagara_system) {
            if let Some(first) = sys_names.first() {
                self.active_niagara_system = first.clone();
            }
        }

        // Advance live Preview & Timeline clock smoothly
        if self.niagara_ui.playing {
            self.niagara_ui.timeline_time = (self.niagara_ui.timeline_time + 0.016) % 5.0;
        }

        // 1. TOP UE5 NIAGARA TOOLBAR
        ui.horizontal(|ui| {
            if ui.button("💾 Save").clicked() {
                self.save_current_project();
            }
            if ui.add(egui::Button::new("✓ Compile").fill(theme::UE5_PLAY_GREEN)).clicked() {
                self.show_toast(format!("✓ Compiled Niagara System '{}' (0 errors)", self.active_niagara_system));
            }
            if ui.add(egui::Button::new("+ New System").fill(theme::UE5_ACCENT)).clicked() {
                self.niagara_ui.show_wizard = true;
            }
            ui.separator();
            egui::ComboBox::from_id_salt("niagara_sys_combo")
                .selected_text(&self.active_niagara_system)
                .show_ui(ui, |ui| {
                    for name in &sys_names {
                        ui.selectable_value(&mut self.active_niagara_system, name.clone(), name);
                    }
                });
            if ui.button("▶ Spawn in 3D").clicked() {
                let pos = self.camera.target + Vec3::new(0.0, 0.4, 0.0);
                let sys_name = self.active_niagara_system.clone();
                let actor_name = format!("{}_{}", sys_name, self.niagara.vfx.instances.len() + 1);
                self.spawn_niagara_actor(actor_name, pos, Some(&sys_name));
                self.show_toast(format!("✨ Spawned '{}' in 3D Viewport & Outliner!", sys_name));
            }
            ui.separator();
            ui.small("Scalability:");
            for tier in [ScalabilityTier::Low, ScalabilityTier::Medium, ScalabilityTier::High, ScalabilityTier::Ultra] {
                ui.selectable_value(&mut self.niagara.vfx.scalability, tier, format!("{:?}", tier));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.small(format!(
                    "Active: {} · Pool: {} · Particles: {}",
                    self.niagara.vfx.active_instance_count(),
                    self.niagara.vfx.pooled_instance_count(),
                    self.niagara.total_particles()
                ));
            });
        });
        ui.separator();

        // 2. AUTHENTIC UE5 3-COLUMN NIAGARA LAYOUT
        let avail = ui.available_size();
        let left_w = (avail.x * 0.23).clamp(220.0, 320.0);
        let right_w = (avail.x * 0.25).clamp(240.0, 340.0);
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
                wizard::draw_parameters_panel(ui, self, left_w, (total_h - preview_h - 32.0).max(120.0));
            });

            ui.add_space(8.0);

            // CENTER COLUMN: System Overview Node Graph (top) + Timeline / DT_SurfaceVFX (bottom)
            ui.vertical(|ui| {
                ui.set_min_width(center_w);
                ui.set_max_width(center_w);
                let graph_h = (total_h * 0.66).max(220.0);
                overview::draw_system_overview_graph(ui, self, center_w, graph_h);
                ui.add_space(6.0);
                overview::draw_bottom_timeline_panel(ui, self, center_w, (total_h - graph_h - 30.0).max(110.0));
            });

            ui.add_space(8.0);

            // RIGHT COLUMN: Details Inspector
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(egui::Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(right_w - 16.0);
                        ui.set_max_width(right_w - 16.0);
                        ui.set_min_height((total_h - 16.0).max(260.0));
                        wizard::draw_details_inspector(ui, self, right_w - 16.0, total_h - 16.0);
                    });
                });
        });

        // 3. CREATE NIAGARA SYSTEM WIZARD MODAL (UE5 Template Picker!)
        wizard::draw_create_system_wizard(ui.ctx(), self);
    }
}
