//! In-Editor Combat, Combo Graph, Weapon Socket, Jump Physics & Character PBR Material Inspector.
//!
//! Allows real-time editing without restarting or recompiling:
//! 1. Character Skin/Hair/Eyes/Cloth/Shoes PBR Material Inspector (`Subsurface`, Roughness, Metallic).
//! 2. Node-Based Combo Graph & Attack Frame-Window Timeline Editor (`Unarmed` & `Weapon` graphs).
//! 3. Weapon RightHand Socket Grip Offset/Rotation & Physical Material Editor.
//! 4. Live Combat, Jump Lifecycle & Defense/Parry Debugger.

use crate::action_rpg_pie::ActionRpgPieState;
use engine_core::material::MaterialShadingModel;
use engine_core::EngineContext;
use engine_gameplay::player_controller::PlayerController;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatEditorTab {
    CharacterMaterials,
    ComboGraphAndTimeline,
    WeaponAndHandSocket,
    JumpAndCombatDebugger,
}

pub struct CombatEditorState {
    pub open: bool,
    pub active_tab: CombatEditorTab,
    pub edit_armed_graph: bool,
    pub selected_node_id: String,
    pub status_msg: String,
}

impl Default for CombatEditorState {
    fn default() -> Self {
        Self {
            open: false,
            active_tab: CombatEditorTab::CharacterMaterials,
            edit_armed_graph: true,
            selected_node_id: "wpn_horizontal_slash".into(),
            status_msg: "Combat, Combo & Character Material Editor ready.".into(),
        }
    }
}

impl CombatEditorState {
    pub fn draw_window(
        &mut self,
        ui_ctx: &egui::Context,
        engine_ctx: &EngineContext,
        action_rpg: &mut ActionRpgPieState,
        player_ctrl: &mut PlayerController,
        player_hp: f32,
        clips: &std::collections::HashMap<String, engine_animation::AnimationClip>,
    ) {
        if !self.open {
            return;
        }
        let mut open = self.open;
        egui::Window::new("Combat, Combo, Weapon & Character PBR Inspector")
            .open(&mut open)
            .default_size([560.0, 600.0])
            .show(ui_ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut self.active_tab, CombatEditorTab::CharacterMaterials, "Character PBR Materials");
                    ui.selectable_value(&mut self.active_tab, CombatEditorTab::ComboGraphAndTimeline, "Combo Graph & Timeline");
                    ui.selectable_value(&mut self.active_tab, CombatEditorTab::WeaponAndHandSocket, "Weapon & RightHand Socket");
                    ui.selectable_value(&mut self.active_tab, CombatEditorTab::JumpAndCombatDebugger, "Jump & Combat Debugger");
                });
                ui.separator();

                match self.active_tab {
                    CombatEditorTab::CharacterMaterials => Self::draw_character_materials(ui, engine_ctx),
                    CombatEditorTab::ComboGraphAndTimeline => self.draw_combo_graph(ui, action_rpg, clips),
                    CombatEditorTab::WeaponAndHandSocket => self.draw_weapon_socket(ui, action_rpg),
                    CombatEditorTab::JumpAndCombatDebugger => {
                        Self::draw_debugger(ui, action_rpg, player_ctrl, player_hp);
                    }
                }

                ui.separator();
                ui.small(&self.status_msg);
            });
        self.open = open;
    }

    fn draw_character_materials(ui: &mut egui::Ui, engine_ctx: &EngineContext) {
        ui.heading("Live Character & Surface PBR Inspector");
        ui.small("Tune Skin (Subsurface), Hair, Eyes, Cloth, Leather, and Metal roughness/metallic in real time.");
        let mut mats = engine_ctx.materials.write();
        let mut names: Vec<String> = mats.list().into_iter().map(|m| m.name.clone()).collect();
        names.sort();
        egui::ScrollArea::vertical().max_height(430.0).show(ui, |ui| {
            for name in names {
                let Some(m) = mats.get_mut(&name) else { continue };
                ui.collapsing(format!("{} ({:?})", m.name, m.shading_model), |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Base Color:");
                        ui.color_edit_button_rgba_unmultiplied(&mut m.base_color);
                        egui::ComboBox::from_id_salt(format!("sm_{}", m.name))
                            .selected_text(format!("{:?}", m.shading_model))
                            .show_ui(ui, |ui| {
                                for sm in [
                                    MaterialShadingModel::DefaultLit,
                                    MaterialShadingModel::Subsurface,
                                    MaterialShadingModel::ClearCoat,
                                    MaterialShadingModel::StylizedAnime,
                                ] {
                                    ui.selectable_value(&mut m.shading_model, sm, format!("{sm:?}"));
                                }
                            });
                    });
                    ui.add(egui::Slider::new(&mut m.roughness, 0.04..=1.0).text("Roughness"));
                    ui.add(egui::Slider::new(&mut m.metallic, 0.0..=1.0).text("Metallic"));
                    ui.add(egui::Slider::new(&mut m.ambient_occlusion, 0.1..=1.0).text("Ambient Occlusion"));
                });
            }
        });
    }

    fn draw_combo_graph(&mut self, ui: &mut egui::Ui, action_rpg: &mut ActionRpgPieState, clips: &std::collections::HashMap<String, engine_animation::AnimationClip>) {
        ui.small("Changes are saved only when you choose Save graph.");
        ui.horizontal(|ui| {
            if ui.selectable_label(self.edit_armed_graph, "Armed Weapon Combo Graph").clicked() {
                self.edit_armed_graph = true;
                self.selected_node_id = action_rpg.weapon_combo.entry_light.clone();
            }
            if ui.selectable_label(!self.edit_armed_graph, "Unarmed Martial Combo Graph").clicked() {
                self.edit_armed_graph = false;
                self.selected_node_id = action_rpg.unarmed_combo.entry_light.clone();
            }
        });

        let (graph, load_error, filename) = if self.edit_armed_graph {
            (&mut action_rpg.weapon_combo, &action_rpg.weapon_combo_load_error, "combo_weapon.json")
        } else {
            (&mut action_rpg.unarmed_combo, &action_rpg.unarmed_combo_load_error, "combo_unarmed.json")
        };

        if let Some(error) = load_error {
            ui.colored_label(egui::Color32::YELLOW, format!(
                "Project graph could not be loaded; defaults are in use. Fix the file and reopen the project before saving: {error}"
            ));
        }

        let mut node_keys: Vec<String> = graph.nodes.keys().cloned().collect();
        node_keys.sort();
        ui.horizontal_wrapped(|ui| {
            for k in &node_keys {
                ui.selectable_value(&mut self.selected_node_id, k.clone(), k);
            }
        });
        ui.separator();

        if let Some(node) = graph.nodes.get_mut(&self.selected_node_id) {
            ui.heading(format!("{} ({})", node.display_name, node.node_id));
            ui.horizontal(|ui| {
                ui.label("Animation clip:");
                ui.text_edit_singleline(&mut node.animation_clip);
                ui.label(format!("Socket bone: {}", node.socket_bone));
            });
            if !clips.contains_key(&node.animation_clip) {
                ui.colored_label(egui::Color32::YELLOW, "Animation clip not loaded for this character.");
            }
            ui.add(egui::Slider::new(&mut node.total_duration_s, 0.20..=1.60).text("Total Duration (s)"));
            ui.add(egui::Slider::new(&mut node.hitbox_start_s, 0.02..=node.total_duration_s).text("Hitbox Active Start (s)"));
            ui.add(egui::Slider::new(&mut node.hitbox_end_s, node.hitbox_start_s..=node.total_duration_s).text("Hitbox Active End (s)"));
            ui.add(egui::Slider::new(&mut node.combo_window_start_s, 0.05..=node.total_duration_s).text("Combo Window Start (s)"));
            ui.add(egui::Slider::new(&mut node.combo_window_end_s, node.combo_window_start_s..=node.total_duration_s).text("Combo Window End (s)"));
            ui.add(egui::Slider::new(&mut node.dodge_cancel_start_s, 0.0..=node.total_duration_s).text("Dodge Cancel Start (s)"));
            ui.add(egui::Slider::new(&mut node.base_damage, 4.0..=150.0).text("Base Damage"));
            ui.add(egui::Slider::new(&mut node.stamina_cost, 0.0..=50.0).text("Stamina Cost"));
            ui.add(egui::Slider::new(&mut node.knockback_force, 0.0..=20.0).text("Knockback Impulse"));
            ui.add(egui::Slider::new(&mut node.hitstop_s, 0.0..=0.15).text("Hitstop (s)"));
            ui.add(egui::Slider::new(&mut node.camera_shake, 0.0..=0.5).text("Camera Shake"));
            ui.checkbox(&mut node.super_armor, "Super Armor (Uninterruptible)");

            ui.separator();
            ui.strong("Branching Transitions:");
            for (inp, (target, hit_req)) in &node.transitions {
                ui.label(format!("  {:?} -> '{}' (Hit-Confirm Required: {})", inp, target, hit_req));
            }
        }
        ui.separator();
        let save_enabled = action_rpg.combo_asset_dir.is_some() && load_error.is_none();
        if ui.add_enabled(save_enabled, egui::Button::new("Save graph to project")).clicked() {
            let path = action_rpg.combo_asset_dir.as_ref().unwrap().join(filename);
            self.status_msg = match graph.save_to_file(&path) {
                Ok(()) => format!("Saved combo graph: {}", path.display()),
                Err(error) => format!("Could not save combo graph: {error}"),
            };
        }
        if action_rpg.combo_asset_dir.is_none() {
            ui.small("Open a project before saving this graph.");
        }
    }

    fn draw_weapon_socket(&mut self, ui: &mut egui::Ui, action_rpg: &mut ActionRpgPieState) {
        ui.heading("Equipped Weapon & RightHand Socket Alignment");
        if let Some(ref mut wpn) = action_rpg.combat_ctrl.weapon_in_inventory {
            ui.label(format!("Active Weapon: '{}' [Material: {:?}]", wpn.display_name, wpn.material));
            ui.add(egui::Slider::new(&mut wpn.grip_local_offset[0], -0.4..=0.4).text("Grip Offset X (m)"));
            ui.add(egui::Slider::new(&mut wpn.grip_local_offset[1], -0.4..=0.4).text("Grip Offset Y (m)"));
            ui.add(egui::Slider::new(&mut wpn.grip_local_offset[2], -0.4..=0.4).text("Grip Offset Z (m)"));
            ui.add(egui::Slider::new(&mut wpn.grip_local_euler_rad[0], -3.14..=3.14).text("Grip Pitch (rad)"));
            ui.add(egui::Slider::new(&mut wpn.grip_local_euler_rad[1], -3.14..=3.14).text("Grip Yaw (rad)"));
            ui.add(egui::Slider::new(&mut wpn.grip_local_euler_rad[2], -3.14..=3.14).text("Grip Roll (rad)"));
            ui.add(egui::Slider::new(&mut wpn.length_m, 0.3..=2.2).text("Blade / Instrument Length (m)"));
            ui.add(egui::Slider::new(&mut wpn.base_damage, 5.0..=120.0).text("Weapon Base Damage"));
            ui.add(egui::Slider::new(&mut wpn.mass_kg, 0.5..=15.0).text("Weapon Mass (kg)"));
        } else {
            ui.label("No weapon currently in inventory (Bare-Handed Martial Arts active).");
            ui.label("Walk up to the Guitar or Bat in PIE and press [E] to equip it!");
        }
    }

    fn draw_debugger(
        ui: &mut egui::Ui,
        action_rpg: &ActionRpgPieState,
        player_ctrl: &mut PlayerController,
        player_hp: f32,
    ) {
        ui.heading("Jump Physics & Live Combat Debugger");
        ui.add(egui::Slider::new(&mut player_ctrl.jump_speed, 3.5..=14.0).text("Jump Takeoff Speed (m/s)"));
        ui.add(egui::Slider::new(&mut player_ctrl.gravity, -40.0..=-9.8).text("Base Gravity (m/s²)"));
        ui.add(egui::Slider::new(&mut player_ctrl.air_control, 0.05..=1.0).text("Air Control"));
        ui.add(egui::Slider::new(&mut player_ctrl.coyote_time_max_s, 0.0..=0.30).text("Coyote Time (s)"));
        ui.add(egui::Slider::new(&mut player_ctrl.jump_buffer_max_s, 0.0..=0.30).text("Jump Buffer (s)"));
        ui.add(egui::Slider::new(&mut player_ctrl.max_jumps, 1..=3).text("Max Jumps"));

        ui.separator();
        ui.label(format!(
            "Jump State: {:?} | Grounded: {} | Vel Y: {:.2} m/s | Pos Y: {:.2} m",
            player_ctrl.jump_state, player_ctrl.grounded, player_ctrl.velocity_y, player_ctrl.position.y
        ));
        ui.label(format!(
            "Life State: {:?} | HP: {:.0}/{:.0} | Stamina: {:.0}/{:.0} | Defense: {:?}",
            action_rpg.combat_ctrl.life_state,
            player_hp,
            action_rpg.progression.max_hp,
            action_rpg.combat_ctrl.stamina,
            action_rpg.combat_ctrl.max_stamina,
            action_rpg.combat_ctrl.defense
        ));
        ui.label(format!(
            "Active Combo Node: {:?} (t = {:.2}s) | Hit Confirmed: {} | Targets Hit This Swing: {}",
            action_rpg.combat_ctrl.active_node_id,
            action_rpg.combat_ctrl.node_elapsed_s,
            action_rpg.combat_ctrl.hit_confirmed,
            action_rpg.combat_ctrl.hit_targets_this_swing.len()
        ));
        ui.label(format!(
            "Seated in Vehicle: {:?} | Weapon Drawn: {}",
            action_rpg.active_vehicle_id,
            action_rpg.combat_ctrl.weapon_drawn_in_hand
        ));
    }
}
