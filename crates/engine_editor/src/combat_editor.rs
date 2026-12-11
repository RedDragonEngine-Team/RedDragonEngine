//! Visual Universal Gameplay Framework Editor, Node Graph, Timeline Scrubber, Validator,
//! Reference Finder & Live 3D Gameplay Debugger (`crates/engine_editor/src/combat_editor.rs`) — Mandate §8.
//!
//! Enables designers to author, preview, validate, undo/redo, and save Attributes, Abilities,
//! Effects, Combo Graphs, Weapons/Items/Equipment, Bone Sockets, Interactions, Factions, and
//! Character Materials directly to project JSON assets with **zero engine Rust code edits**.

use crate::action_rpg_pie::ActionRpgPieState;
use engine_core::material::MaterialShadingModel;
use engine_core::EngineContext;
use engine_gameplay::action_combat::HitReaction;
use engine_gameplay::advanced_combat::{
    CombatAttackNode, ComboGraphAsset, ComboInputKind, HurtboxZone, MeleeWeaponAsset,
};
use engine_gameplay::gas::{AbilityCost, AttributeDef, AttributeSchemaAsset};
use engine_gameplay::items_inventory::{
    ItemCapabilityFlags, ItemDefinition, ProjectItemCatalog, SocketAttachmentSpec,
};
use engine_gameplay::player_controller::PlayerController;
use engine_gameplay::universal_gas::{
    AbilityActivationMode, AbilityCuePayload, AbilityDeliveryPayload, AbilityPhaseDef,
    AbilityTargetingMode, AbilityTimelineCue, AoeShape, UniversalAbilityAsset,
};
use engine_gameplay::validator_refs::{
    find_gameplay_references, validate_gameplay_bundle, GameplayBundleView, ValidationSeverity,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatEditorTab {
    AttributesAndEffects,
    AbilitiesAndTimeline,
    ComboGraphCanvas,
    ItemsEquipmentSockets,
    InteractionsAndFactions,
    ValidatorAndReferences,
    LiveDebuggerAndTracer,
    CharacterMaterials,
}

#[derive(Debug, Clone)]
pub struct GameplayEditorSnapshot {
    pub attribute_schema: AttributeSchemaAsset,
    pub universal_abilities: Vec<UniversalAbilityAsset>,
    pub unarmed_combo: ComboGraphAsset,
    pub weapon_combo: ComboGraphAsset,
    pub item_catalog: ProjectItemCatalog,
}

pub struct CombatEditorState {
    pub open: bool,
    pub active_tab: CombatEditorTab,
    pub edit_armed_graph: bool,
    pub selected_node_id: String,
    pub selected_ability_idx: usize,
    pub selected_item_idx: usize,
    pub timeline_scrub_s: f32,
    pub new_id_buf: String,
    pub new_name_buf: String,
    pub new_transition_target: String,
    pub reference_search_query: String,
    pub tracer_category_filter: String,
    pub undo_stack: Vec<GameplayEditorSnapshot>,
    pub redo_stack: Vec<GameplayEditorSnapshot>,
    pub status_msg: String,
}

impl Default for CombatEditorState {
    fn default() -> Self {
        Self {
            open: false,
            active_tab: CombatEditorTab::AbilitiesAndTimeline,
            edit_armed_graph: true,
            selected_node_id: "wpn_horizontal_slash".into(),
            selected_ability_idx: 0,
            selected_item_idx: 0,
            timeline_scrub_s: 0.0,
            new_id_buf: String::new(),
            new_name_buf: String::new(),
            new_transition_target: String::new(),
            reference_search_query: "Strength".into(),
            tracer_category_filter: String::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            status_msg: "Universal Gameplay Framework Editor ready (Undo/Redo enabled).".into(),
        }
    }
}

impl CombatEditorState {
    pub fn capture_snapshot(action_rpg: &ActionRpgPieState) -> GameplayEditorSnapshot {
        GameplayEditorSnapshot {
            attribute_schema: action_rpg.attribute_schema.clone(),
            universal_abilities: action_rpg.universal_abilities.clone(),
            unarmed_combo: action_rpg.unarmed_combo.clone(),
            weapon_combo: action_rpg.weapon_combo.clone(),
            item_catalog: action_rpg.item_catalog.clone(),
        }
    }

    pub fn push_undo_checkpoint(&mut self, action_rpg: &ActionRpgPieState) {
        if self.undo_stack.len() >= 48 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(Self::capture_snapshot(action_rpg));
        self.redo_stack.clear();
    }

    pub fn apply_snapshot(snap: GameplayEditorSnapshot, action_rpg: &mut ActionRpgPieState) {
        if let Ok(built) = snap.attribute_schema.build_attribute_set() {
            action_rpg.player_combatant.attributes = built;
        }
        action_rpg.attribute_schema = snap.attribute_schema;
        action_rpg.universal_abilities = snap.universal_abilities;
        action_rpg.unarmed_combo = snap.unarmed_combo;
        action_rpg.weapon_combo = snap.weapon_combo;
        action_rpg.item_defs = snap.item_catalog.into_definition_map();
        action_rpg.item_catalog = snap.item_catalog;
    }

    pub fn undo(&mut self, action_rpg: &mut ActionRpgPieState) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(Self::capture_snapshot(action_rpg));
        Self::apply_snapshot(prev, action_rpg);
        self.status_msg = format!("Undo applied ({} remaining).", self.undo_stack.len());
        true
    }

    pub fn redo(&mut self, action_rpg: &mut ActionRpgPieState) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(Self::capture_snapshot(action_rpg));
        Self::apply_snapshot(next, action_rpg);
        self.status_msg = format!("Redo applied ({} remaining).", self.redo_stack.len());
        true
    }

    /// Creates a brand-new data-driven weapon/item and optionally saves `Content/Data/items.json`
    /// with ZERO engine Rust code changes (`§8`).
    pub fn author_new_weapon_asset(
        &mut self,
        action_rpg: &mut ActionRpgPieState,
        item_id: &str,
        display_name: &str,
        base_damage: f32,
    ) -> Result<(), String> {
        self.push_undo_checkpoint(action_rpg);
        let mut def = ItemDefinition::simple(item_id, display_name, 2.8, 1);
        def.category = "Weapon".into();
        def.equip_slot = Some("MainHand".into());
        def.capabilities = ItemCapabilityFlags {
            usable: false,
            equippable: true,
            carriable: true,
            interactable: true,
            destructible: true,
        };
        let mut wpn = MeleeWeaponAsset::preset_wooden_club_or_bat();
        wpn.id = item_id.to_string();
        wpn.display_name = display_name.to_string();
        wpn.base_damage = base_damage;
        def.melee_weapon_profile = Some(wpn);
        def.socket_attachment = Some(SocketAttachmentSpec::default());

        action_rpg.item_catalog.items.retain(|i| i.id != item_id);
        action_rpg.item_catalog.items.push(def.clone());
        action_rpg.item_defs.insert(def.id.clone(), def);
        self.selected_item_idx = action_rpg.item_catalog.items.len().saturating_sub(1);

        if let Some(ref dir) = action_rpg.combo_asset_dir {
            action_rpg
                .item_catalog
                .save_to_file(&dir.join("items.json"))?;
        }
        Ok(())
    }

    /// Creates a brand-new multi-phase `UniversalAbilityAsset` and optionally saves
    /// `Content/Data/abilities_universal.json` with ZERO engine Rust code changes (`§8`).
    pub fn author_new_ability_asset(
        &mut self,
        action_rpg: &mut ActionRpgPieState,
        ability_id: &str,
        display_name: &str,
        base_damage: f32,
        aoe_radius_m: f32,
    ) -> Result<(), String> {
        self.push_undo_checkpoint(action_rpg);
        let asset = UniversalAbilityAsset {
            id: ability_id.to_string(),
            display_name: display_name.to_string(),
            category: "Energy".into(),
            activation_mode: AbilityActivationMode::Manual,
            targeting: AbilityTargetingMode::DirectionalForward,
            priority: 15,
            interruptible: true,
            cooldown_sec: 3.0,
            global_cooldown_sec: 0.1,
            max_charges: 1,
            costs: vec![AbilityCost {
                attribute_id: "Energy".into(),
                amount: 20.0,
            }],
            activation_conditions: Default::default(),
            granted_tags_while_active: vec!["State.Ability.Active".into()],
            cancel_abilities_with_tags: vec![],
            block_abilities_with_tags: vec![],
            ability_tags: vec!["Ability.Energy.Shockwave".into()],
            phases: vec![
                AbilityPhaseDef {
                    phase_name: "Startup".into(),
                    duration_s: 0.14,
                    payload_active: false,
                    can_cancel_into_dodge: true,
                    can_chain_combo: false,
                    super_armor: false,
                },
                AbilityPhaseDef {
                    phase_name: "Active".into(),
                    duration_s: 0.24,
                    payload_active: true,
                    can_cancel_into_dodge: false,
                    can_chain_combo: true,
                    super_armor: true,
                },
                AbilityPhaseDef {
                    phase_name: "Recovery".into(),
                    duration_s: 0.20,
                    payload_active: false,
                    can_cancel_into_dodge: true,
                    can_chain_combo: true,
                    super_armor: false,
                },
            ],
            delivery: AbilityDeliveryPayload::AreaOfEffect {
                shape: AoeShape::Sphere {
                    radius_m: aoe_radius_m,
                },
                forward_offset_m: 1.0,
                max_targets: 8,
                falloff_exponent: 0.0,
                base_damage,
                damage_type: "Energy".into(),
                knockback_impulse: 10.0,
                launch_up_impulse: 2.0,
                reaction: HitReaction::Knockback,
                hitstop_s: 0.06,
            },
            timeline_cues: vec![AbilityTimelineCue {
                time_s: 0.14,
                event: AbilityCuePayload::TriggerPayload {
                    magnitude_multiplier: 1.0,
                },
            }],
            effects_on_self: vec![],
            effects_on_target: vec![],
            chained_ability_ids: vec![],
        };
        action_rpg
            .universal_abilities
            .retain(|a| a.id != ability_id);
        action_rpg.universal_abilities.push(asset.clone());
        action_rpg
            .player_combatant
            .grant_ability(asset, &mut action_rpg.tag_registry);
        self.selected_ability_idx = action_rpg.universal_abilities.len().saturating_sub(1);

        if let Some(ref dir) = action_rpg.combo_asset_dir {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            let body = serde_json::to_string_pretty(&action_rpg.universal_abilities)
                .map_err(|e| e.to_string())?;
            std::fs::write(dir.join("abilities_universal.json"), body)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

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
        egui::Window::new("Universal Gameplay Framework — Visual Authoring & Live Debugger")
            .open(&mut open)
            .default_size([760.0, 650.0])
            .show(ui_ctx, |ui| {
                // Top Toolbar: Undo / Redo + Viewport 3D Hitbox & Actor State Toggles + Presets
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !self.undo_stack.is_empty(),
                            egui::Button::new(format!("↶ Undo ({})", self.undo_stack.len())),
                        )
                        .clicked()
                    {
                        self.undo(action_rpg);
                    }
                    if ui
                        .add_enabled(
                            !self.redo_stack.is_empty(),
                            egui::Button::new(format!("↷ Redo ({})", self.redo_stack.len())),
                        )
                        .clicked()
                    {
                        self.redo(action_rpg);
                    }
                    ui.separator();
                    ui.checkbox(
                        &mut action_rpg.debug_draw_hitboxes,
                        "3D Hitboxes & Hurtboxes",
                    );
                    ui.checkbox(
                        &mut action_rpg.debug_draw_actor_states,
                        "3D Actor States & Tags",
                    );
                });
                ui.separator();

                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(
                        &mut self.active_tab,
                        CombatEditorTab::AttributesAndEffects,
                        "Attributes & Tags",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        CombatEditorTab::AbilitiesAndTimeline,
                        "Abilities & Timeline",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        CombatEditorTab::ComboGraphCanvas,
                        "Combo Graph Editor",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        CombatEditorTab::ItemsEquipmentSockets,
                        "Items & Sockets",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        CombatEditorTab::InteractionsAndFactions,
                        "Interactions & Factions",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        CombatEditorTab::ValidatorAndReferences,
                        "Validator & References",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        CombatEditorTab::LiveDebuggerAndTracer,
                        "Debugger & Event Tracer",
                    );
                    ui.selectable_value(
                        &mut self.active_tab,
                        CombatEditorTab::CharacterMaterials,
                        "Character PBR",
                    );
                });
                ui.separator();

                match self.active_tab {
                    CombatEditorTab::AttributesAndEffects => {
                        self.draw_attributes_tab(ui, action_rpg);
                    }
                    CombatEditorTab::AbilitiesAndTimeline => {
                        self.draw_abilities_timeline_tab(ui, action_rpg);
                    }
                    CombatEditorTab::ComboGraphCanvas => {
                        self.draw_combo_graph_canvas(ui, action_rpg, clips);
                    }
                    CombatEditorTab::ItemsEquipmentSockets => {
                        self.draw_items_and_sockets_tab(ui, action_rpg);
                    }
                    CombatEditorTab::InteractionsAndFactions => {
                        self.draw_interactions_factions_tab(ui, action_rpg);
                    }
                    CombatEditorTab::ValidatorAndReferences => {
                        self.draw_validator_and_references_tab(ui, action_rpg);
                    }
                    CombatEditorTab::LiveDebuggerAndTracer => {
                        self.draw_live_debugger_and_tracer(ui, action_rpg, player_ctrl, player_hp);
                    }
                    CombatEditorTab::CharacterMaterials => {
                        Self::draw_character_materials(ui, engine_ctx);
                    }
                }

                ui.separator();
                ui.small(&self.status_msg);
            });
        self.open = open;
    }

    fn draw_attributes_tab(&mut self, ui: &mut egui::Ui, action_rpg: &mut ActionRpgPieState) {
        ui.heading("Configurable Data-Driven Attributes, Derived Formulas & Tags (§1, §3)");
        ui.horizontal(|ui| {
            if ui.button("Load Universal Character Preset").clicked() {
                self.push_undo_checkpoint(action_rpg);
                action_rpg.attribute_schema = AttributeSchemaAsset::standard_universal_template();
                if let Ok(built) = action_rpg.attribute_schema.build_attribute_set() {
                    action_rpg.player_combatant.attributes = built;
                }
                self.status_msg = "Loaded standard Universal Attribute Preset.".into();
            }
            ui.label("New Attribute ID:");
            ui.text_edit_singleline(&mut self.new_id_buf);
            if ui.button("+ Add Custom Attribute").clicked() && !self.new_id_buf.trim().is_empty() {
                self.push_undo_checkpoint(action_rpg);
                let id = self.new_id_buf.trim().to_string();
                let def = AttributeDef {
                    id: id.clone(),
                    base_value: 100.0,
                    min_value: 0.0,
                    max_value: 1000.0,
                    regen_per_sec: 0.0,
                };
                action_rpg
                    .attribute_schema
                    .attributes
                    .retain(|a| a.id != id);
                action_rpg.attribute_schema.attributes.push(def.clone());
                action_rpg.player_combatant.attributes.define(def);
                self.status_msg = format!("Added custom attribute '{id}'.");
            }
            if let Some(ref dir) = action_rpg.combo_asset_dir {
                if ui.button("💾 Save attributes.json").clicked() {
                    if let Ok(body) = serde_json::to_string_pretty(&action_rpg.attribute_schema) {
                        let path = dir.join("attributes.json");
                        let _ = std::fs::write(&path, body);
                        self.status_msg = format!("Saved {}", path.display());
                    }
                }
            }
        });
        ui.separator();

        egui::ScrollArea::vertical()
            .max_height(380.0)
            .show(ui, |ui| {
                for attr in &mut action_rpg.attribute_schema.attributes {
                    let live_val = action_rpg
                        .player_combatant
                        .attributes
                        .get(&attr.id)
                        .unwrap_or(attr.base_value);
                    ui.horizontal(|ui| {
                        ui.strong(format!("{:<20}", attr.id));
                        ui.label(format!("Live: {:.1}", live_val));
                        if ui
                            .add(
                                egui::DragValue::new(&mut attr.base_value)
                                    .speed(1.0)
                                    .prefix("Base: "),
                            )
                            .changed()
                        {
                            action_rpg
                                .player_combatant
                                .attributes
                                .set_base(&attr.id, attr.base_value);
                        }
                        ui.add(
                            egui::DragValue::new(&mut attr.max_value)
                                .speed(5.0)
                                .prefix("Max: "),
                        );
                        ui.add(
                            egui::DragValue::new(&mut attr.regen_per_sec)
                                .speed(0.25)
                                .prefix("Regen/s: "),
                        );
                    });
                }
                ui.separator();
                ui.strong(format!(
                    "Registered Hierarchical Gameplay Tags ({} total):",
                    action_rpg.tag_registry.len()
                ));
                ui.small(action_rpg.tag_registry.all_tag_names().join(" • "));
            });
    }

    fn draw_abilities_timeline_tab(
        &mut self,
        ui: &mut egui::Ui,
        action_rpg: &mut ActionRpgPieState,
    ) {
        ui.heading("Universal Gameplay Ability System & Multi-Phase Timeline Scrubber (§2, §8)");
        ui.horizontal(|ui| {
            ui.label("ID:");
            ui.text_edit_singleline(&mut self.new_id_buf);
            ui.label("Name:");
            ui.text_edit_singleline(&mut self.new_name_buf);
            if ui.button("+ Create New Ability (JSON)").clicked() {
                let id = if self.new_id_buf.trim().is_empty() {
                    format!(
                        "ability.custom_{}",
                        action_rpg.universal_abilities.len() + 1
                    )
                } else {
                    self.new_id_buf.trim().to_string()
                };
                let name = if self.new_name_buf.trim().is_empty() {
                    "New Energy Pulse".to_string()
                } else {
                    self.new_name_buf.trim().to_string()
                };
                match self.author_new_ability_asset(action_rpg, &id, &name, 48.0, 5.0) {
                    Ok(()) => self.status_msg = format!("Created & saved ability '{id}'!"),
                    Err(e) => self.status_msg = format!("Error saving ability: {e}"),
                }
            }
        });
        ui.separator();

        if action_rpg.universal_abilities.is_empty() {
            ui.label(
                "No Universal Abilities loaded yet. Click '+ Create New Ability (JSON)' above!",
            );
            return;
        }
        self.selected_ability_idx = self
            .selected_ability_idx
            .min(action_rpg.universal_abilities.len() - 1);

        ui.horizontal_wrapped(|ui| {
            for (idx, ab) in action_rpg.universal_abilities.iter().enumerate() {
                ui.selectable_value(
                    &mut self.selected_ability_idx,
                    idx,
                    format!("{} ({})", ab.display_name, ab.id),
                );
            }
        });
        ui.separator();

        let ab = &mut action_rpg.universal_abilities[self.selected_ability_idx];
        ui.horizontal(|ui| {
            ui.label("Display Name:");
            ui.text_edit_singleline(&mut ab.display_name);
            ui.add(egui::DragValue::new(&mut ab.priority).prefix("Priority: "));
            ui.add(
                egui::DragValue::new(&mut ab.cooldown_sec)
                    .speed(0.1)
                    .prefix("Cooldown: ")
                    .suffix("s"),
            );
            ui.checkbox(&mut ab.interruptible, "Interruptible");
        });

        // Visual Multi-Track Ability Phase & Cue Timeline Scrubber (§8)
        let total_dur = ab.total_duration_s().max(0.2);
        self.timeline_scrub_s = self.timeline_scrub_s.clamp(0.0, total_dur);
        ui.add(
            egui::Slider::new(&mut self.timeline_scrub_s, 0.0..=total_dur)
                .text("Timeline Preview Scrubber (s)"),
        );

        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width().max(320.0), 74.0),
            egui::Sense::click_and_drag(),
        );
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 4.0, egui::Color32::from_rgb(20, 22, 30));

        let mut cursor_t = 0.0_f32;
        for phase in &ab.phases {
            let x0 = rect.left() + (cursor_t / total_dur) * rect.width();
            let x1 = rect.left() + ((cursor_t + phase.duration_s) / total_dur) * rect.width();
            let phase_rect = egui::Rect::from_min_max(
                egui::pos2(x0, rect.top() + 6.0),
                egui::pos2(x1.max(x0 + 2.0), rect.top() + 36.0),
            );
            let col = if phase.payload_active {
                egui::Color32::from_rgb(205, 48, 82)
            } else if phase.can_chain_combo {
                egui::Color32::from_rgb(45, 150, 115)
            } else {
                egui::Color32::from_rgb(65, 95, 165)
            };
            painter.rect_filled(phase_rect, 3.0, col);
            painter.text(
                phase_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("{} ({:.2}s)", phase.phase_name, phase.duration_s),
                egui::FontId::proportional(10.0),
                egui::Color32::WHITE,
            );
            cursor_t += phase.duration_s;
        }

        // Draw Cue Diamond Markers on Track 2
        for cue in &ab.timeline_cues {
            let cx = rect.left() + (cue.time_s / total_dur).clamp(0.0, 1.0) * rect.width();
            let cy = rect.top() + 54.0;
            painter.circle_filled(egui::pos2(cx, cy), 5.0, egui::Color32::GOLD);
        }

        // Playhead line
        let px = rect.left() + (self.timeline_scrub_s / total_dur) * rect.width();
        painter.line_segment(
            [egui::pos2(px, rect.top()), egui::pos2(px, rect.bottom())],
            egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(0, 230, 255)),
        );

        ui.separator();
        for phase in &mut ab.phases {
            ui.horizontal(|ui| {
                ui.strong(format!("{:<12}", phase.phase_name));
                ui.add(egui::Slider::new(&mut phase.duration_s, 0.02..=2.0).text("Duration (s)"));
                ui.checkbox(&mut phase.payload_active, "Hitbox/Payload");
                ui.checkbox(&mut phase.can_chain_combo, "Combo Window");
                ui.checkbox(&mut phase.super_armor, "Super Armor");
            });
        }
    }

    fn draw_combo_graph_canvas(
        &mut self,
        ui: &mut egui::Ui,
        action_rpg: &mut ActionRpgPieState,
        clips: &std::collections::HashMap<String, engine_animation::AnimationClip>,
    ) {
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.edit_armed_graph, "Armed Weapon Combo Graph")
                .clicked()
            {
                self.edit_armed_graph = true;
                self.selected_node_id = action_rpg.weapon_combo.entry_light.clone();
            }
            if ui
                .selectable_label(!self.edit_armed_graph, "Unarmed Martial Combo Graph")
                .clicked()
            {
                self.edit_armed_graph = false;
                self.selected_node_id = action_rpg.unarmed_combo.entry_light.clone();
            }
            if ui.button("+ Add Attack Node").clicked() {
                self.push_undo_checkpoint(action_rpg);
                let g = if self.edit_armed_graph {
                    &mut action_rpg.weapon_combo
                } else {
                    &mut action_rpg.unarmed_combo
                };
                let nid = format!("attack_node_{}", g.nodes.len() + 1);
                g.nodes.insert(
                    nid.clone(),
                    CombatAttackNode {
                        node_id: nid.clone(),
                        display_name: "New Strike".into(),
                        animation_clip: "PunchRight".into(),
                        socket_bone: "RightHand".into(),
                        total_duration_s: 0.42,
                        hitbox_start_s: 0.10,
                        hitbox_end_s: 0.24,
                        combo_window_start_s: 0.18,
                        combo_window_end_s: 0.40,
                        dodge_cancel_start_s: 0.16,
                        super_armor: false,
                        base_damage: 24.0,
                        stamina_cost: 8.0,
                        knockback_force: 4.5,
                        launch_up: 0.0,
                        hitstop_s: 0.04,
                        camera_shake: 0.12,
                        max_targets: 3,
                        target_zone: HurtboxZone::Torso,
                        transitions: Default::default(),
                    },
                );
                self.selected_node_id = nid;
            }
        });

        let (graph, load_error, filename) = if self.edit_armed_graph {
            (
                &mut action_rpg.weapon_combo,
                &action_rpg.weapon_combo_load_error,
                "combo_weapon.json",
            )
        } else {
            (
                &mut action_rpg.unarmed_combo,
                &action_rpg.unarmed_combo_load_error,
                "combo_unarmed.json",
            )
        };

        if let Some(error) = load_error {
            ui.colored_label(egui::Color32::YELLOW, format!("Load warning: {error}"));
        }

        // Interactive 2D Visual Node Graph Canvas (§8)
        let mut node_keys: Vec<String> = graph.nodes.keys().cloned().collect();
        node_keys.sort();
        let (canvas_rect, resp) = ui.allocate_exact_size(
            egui::vec2(ui.available_width().max(360.0), 155.0),
            egui::Sense::click(),
        );
        let painter = ui.painter_at(canvas_rect);
        painter.rect_filled(canvas_rect, 6.0, egui::Color32::from_rgb(16, 18, 26));

        let mut node_centers = std::collections::HashMap::new();
        let cols = 4usize.max(1);
        for (idx, k) in node_keys.iter().enumerate() {
            let col_i = idx % cols;
            let row_i = idx / cols;
            let box_min = egui::pos2(
                canvas_rect.left() + 14.0 + col_i as f32 * 172.0,
                canvas_rect.top() + 14.0 + row_i as f32 * 64.0,
            );
            let box_rect = egui::Rect::from_min_size(box_min, egui::vec2(154.0, 46.0));
            node_centers.insert(k.clone(), box_rect.center());
            if resp.clicked() {
                if let Some(mp) = resp.interact_pointer_pos() {
                    if box_rect.contains(mp) {
                        self.selected_node_id = k.clone();
                    }
                }
            }
            let selected = &self.selected_node_id == k;
            let fill = if selected {
                egui::Color32::from_rgb(72, 46, 128)
            } else {
                egui::Color32::from_rgb(32, 36, 52)
            };
            let border = if graph.entry_light == *k || graph.entry_heavy == *k {
                egui::Color32::GOLD
            } else if selected {
                egui::Color32::from_rgb(0, 224, 255)
            } else {
                egui::Color32::from_rgb(90, 100, 128)
            };
            painter.rect_filled(box_rect, 5.0, fill);
            painter.rect_stroke(box_rect, 5.0, egui::Stroke::new(1.6_f32, border));
            painter.text(
                box_rect.center(),
                egui::Align2::CENTER_CENTER,
                k,
                egui::FontId::proportional(10.5),
                egui::Color32::WHITE,
            );
        }
        // Draw transition wires
        for (src_id, node) in &graph.nodes {
            if let Some(&p0) = node_centers.get(src_id) {
                for (inp, (dst_id, _)) in &node.transitions {
                    if let Some(&p1) = node_centers.get(dst_id) {
                        let wire_col = match inp {
                            ComboInputKind::LightAttack => egui::Color32::from_rgb(0, 220, 255),
                            ComboInputKind::HeavyAttack => egui::Color32::from_rgb(255, 90, 120),
                            _ => egui::Color32::GOLD,
                        };
                        painter.line_segment([p0, p1], egui::Stroke::new(1.5_f32, wire_col));
                    }
                }
            }
        }

        ui.separator();
        if let Some(node) = graph.nodes.get_mut(&self.selected_node_id) {
            ui.horizontal(|ui| {
                ui.strong(&node.node_id);
                ui.text_edit_singleline(&mut node.display_name);
                ui.label("Clip:");
                ui.text_edit_singleline(&mut node.animation_clip);
                ui.label("Bone:");
                ui.text_edit_singleline(&mut node.socket_bone);
            });
            if !clips.contains_key(&node.animation_clip) {
                ui.colored_label(
                    egui::Color32::YELLOW,
                    "Note: Animation clip name not currently in loaded character clip set.",
                );
            }
            ui.add(
                egui::Slider::new(&mut node.total_duration_s, 0.20..=1.60)
                    .text("Total Duration (s)"),
            );
            ui.add(
                egui::Slider::new(&mut node.hitbox_start_s, 0.02..=node.total_duration_s)
                    .text("Hitbox Start (s)"),
            );
            ui.add(
                egui::Slider::new(
                    &mut node.hitbox_end_s,
                    node.hitbox_start_s..=node.total_duration_s,
                )
                .text("Hitbox End (s)"),
            );
            ui.add(
                egui::Slider::new(&mut node.combo_window_start_s, 0.05..=node.total_duration_s)
                    .text("Combo Window Start (s)"),
            );
            ui.add(
                egui::Slider::new(
                    &mut node.combo_window_end_s,
                    node.combo_window_start_s..=node.total_duration_s,
                )
                .text("Combo Window End (s)"),
            );
            ui.add(egui::Slider::new(&mut node.base_damage, 4.0..=150.0).text("Base Damage"));
            ui.add(egui::Slider::new(&mut node.hitstop_s, 0.0..=0.18).text("Hitstop (s)"));
            ui.checkbox(&mut node.super_armor, "Super Armor");

            ui.horizontal(|ui| {
                ui.label("Link LightAttack ->");
                ui.text_edit_singleline(&mut self.new_transition_target);
                if ui.button("Connect").clicked() && !self.new_transition_target.trim().is_empty() {
                    node.transitions.insert(
                        ComboInputKind::LightAttack,
                        (self.new_transition_target.trim().to_string(), false),
                    );
                }
            });
        }

        let save_enabled = action_rpg.combo_asset_dir.is_some() && load_error.is_none();
        if ui
            .add_enabled(save_enabled, egui::Button::new("💾 Save Combo Graph JSON"))
            .clicked()
        {
            let path = action_rpg.combo_asset_dir.as_ref().unwrap().join(filename);
            self.status_msg = match graph.save_to_file(&path) {
                Ok(()) => format!("Saved combo graph: {}", path.display()),
                Err(error) => format!("Could not save combo graph: {error}"),
            };
        }
    }

    fn draw_items_and_sockets_tab(
        &mut self,
        ui: &mut egui::Ui,
        action_rpg: &mut ActionRpgPieState,
    ) {
        ui.heading("Universal Items, Weapons, Equipment Slots & Bone-Socket Authoring (§5, §8)");
        ui.horizontal(|ui| {
            ui.label("ID:");
            ui.text_edit_singleline(&mut self.new_id_buf);
            ui.label("Name:");
            ui.text_edit_singleline(&mut self.new_name_buf);
            if ui.button("+ Create New Weapon (JSON)").clicked() {
                let id = if self.new_id_buf.trim().is_empty() {
                    format!("wpn.custom_{}", action_rpg.item_catalog.items.len() + 1)
                } else {
                    self.new_id_buf.trim().to_string()
                };
                let name = if self.new_name_buf.trim().is_empty() {
                    "Custom Heavy Blade".to_string()
                } else {
                    self.new_name_buf.trim().to_string()
                };
                match self.author_new_weapon_asset(action_rpg, &id, &name, 36.0) {
                    Ok(()) => {
                        self.status_msg = format!("Created & saved weapon '{id}' in items.json!")
                    }
                    Err(e) => self.status_msg = format!("Failed saving items.json: {e}"),
                }
            }
        });
        ui.separator();

        if !action_rpg.item_catalog.items.is_empty() {
            self.selected_item_idx = self
                .selected_item_idx
                .min(action_rpg.item_catalog.items.len() - 1);
            ui.horizontal_wrapped(|ui| {
                for (idx, it) in action_rpg.item_catalog.items.iter().enumerate() {
                    ui.selectable_value(
                        &mut self.selected_item_idx,
                        idx,
                        format!("{} [{}]", it.name, it.category),
                    );
                }
            });
            let item = &mut action_rpg.item_catalog.items[self.selected_item_idx];
            ui.horizontal(|ui| {
                ui.label(format!("ID: {}", item.id));
                ui.text_edit_singleline(&mut item.name);
                ui.add(
                    egui::DragValue::new(&mut item.weight_kg)
                        .speed(0.1)
                        .prefix("Weight: ")
                        .suffix(" kg"),
                );
                ui.add(egui::DragValue::new(&mut item.max_stack).prefix("Max Stack: "));
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut item.capabilities.usable, "Usable");
                ui.checkbox(&mut item.capabilities.equippable, "Equippable");
                ui.checkbox(&mut item.capabilities.carriable, "Carriable");
                ui.checkbox(&mut item.capabilities.interactable, "Interactable");
                ui.checkbox(&mut item.capabilities.destructible, "Destructible");
            });
            if let Some(ref mut sock) = item.socket_attachment {
                ui.strong(format!(
                    "Skeletal Socket Preview — Drawn: '{}' / Holstered: '{:?}'",
                    sock.drawn_socket_bone, sock.holstered_socket_bone
                ));
                ui.add(
                    egui::Slider::new(&mut sock.drawn_local_offset[0], -0.5..=0.5)
                        .text("Drawn Offset X"),
                );
                ui.add(
                    egui::Slider::new(&mut sock.drawn_local_offset[1], -0.5..=0.5)
                        .text("Drawn Offset Y"),
                );
                ui.add(
                    egui::Slider::new(&mut sock.drawn_local_offset[2], -0.5..=0.5)
                        .text("Drawn Offset Z"),
                );
                let angle_range = -std::f32::consts::PI..=std::f32::consts::PI;
                ui.add(
                    egui::Slider::new(&mut sock.drawn_local_euler_rad[0], angle_range.clone())
                        .text("Drawn Pitch (rad)"),
                );
                ui.add(
                    egui::Slider::new(&mut sock.drawn_local_euler_rad[1], angle_range.clone())
                        .text("Drawn Yaw (rad)"),
                );
                ui.add(
                    egui::Slider::new(&mut sock.drawn_local_euler_rad[2], angle_range)
                        .text("Drawn Roll (rad)"),
                );
            }
            if let Some(ref dir) = action_rpg.combo_asset_dir {
                if ui.button("💾 Save items.json").clicked() {
                    action_rpg.item_defs = action_rpg.item_catalog.into_definition_map();
                    self.status_msg = match action_rpg
                        .item_catalog
                        .save_to_file(&dir.join("items.json"))
                    {
                        Ok(()) => "Saved Content/Data/items.json!".into(),
                        Err(e) => format!("Save error: {e}"),
                    };
                }
            }
        }

        ui.separator();
        ui.strong("Live Equipped Weapon Alignment Override:");
        if let Some(ref mut wpn) = action_rpg.combat_ctrl.weapon_in_inventory {
            ui.label(format!(
                "Equipped in Hand: '{}' ({:?})",
                wpn.display_name, wpn.material
            ));
            ui.add(egui::Slider::new(&mut wpn.length_m, 0.3..=2.2).text("Weapon Reach Length (m)"));
            ui.add(egui::Slider::new(&mut wpn.base_damage, 5.0..=140.0).text("Base Damage"));
        } else {
            ui.small("Player is currently Bare-Handed (press [E] near any WeaponPickup in PIE).");
        }
    }

    fn draw_interactions_factions_tab(
        &mut self,
        ui: &mut egui::Ui,
        action_rpg: &mut ActionRpgPieState,
    ) {
        ui.heading("Universal Interactions, Accessibility, Factions & Mission Rules (§6, §7)");
        ui.strong("Interaction Accessibility & Prompt Options:");
        ui.horizontal(|ui| {
            ui.checkbox(
                &mut action_rpg
                    .interaction_system
                    .accessibility
                    .auto_complete_holds,
                "Auto-Complete Timed Holds",
            );
            ui.checkbox(
                &mut action_rpg
                    .interaction_system
                    .accessibility
                    .single_press_replaces_mash,
                "Single-Press Repeated Actions",
            );
            ui.checkbox(
                &mut action_rpg
                    .interaction_system
                    .accessibility
                    .high_contrast_prompts,
                "High-Contrast Prompts",
            );
        });
        ui.separator();
        ui.strong(format!(
            "Configured Factions ({}) & Relations ({}):",
            action_rpg.factions.factions.len(),
            action_rpg.factions.relations.len()
        ));
        for f in action_rpg.factions.factions.values() {
            ui.label(format!(
                "• {} (Team {}, FriendlyFire: {})",
                f.display_name, f.default_team_id, f.friendly_fire_enabled
            ));
        }
        for r in &action_rpg.factions.relations {
            ui.small(format!(
                "  {} <-> {} : {:?}",
                r.faction_a, r.faction_b, r.attitude
            ));
        }
        ui.separator();
        ui.strong(format!(
            "Mission & Match Outcome: {:?}",
            action_rpg.mission_director.outcome
        ));
        for m in action_rpg.mission_director.missions.values() {
            ui.label(format!("Mission '{}' [{:?}]", m.title, m.state));
            for obj in &m.objectives {
                ui.small(format!(
                    "  - {}: {}/{}",
                    obj.description, obj.current_count, obj.required_count
                ));
            }
        }
    }

    fn draw_validator_and_references_tab(
        &mut self,
        ui: &mut egui::Ui,
        action_rpg: &ActionRpgPieState,
    ) {
        ui.heading("Cross-Asset Gameplay Validator & Reference Finder (§8)");
        let graphs = [
            action_rpg.unarmed_combo.clone(),
            action_rpg.weapon_combo.clone(),
        ];
        let bundle = GameplayBundleView {
            attributes: Some(&action_rpg.attribute_schema),
            abilities: &action_rpg.universal_abilities,
            combo_graphs: &graphs,
            items: Some(&action_rpg.item_catalog),
            factions: Some(&action_rpg.factions),
            skill_tree: Some(&action_rpg.player_skill_tree),
            missions: Some(&action_rpg.mission_director),
        };
        let issues = validate_gameplay_bundle(&bundle);
        if issues.is_empty() {
            ui.colored_label(
                egui::Color32::LIGHT_GREEN,
                "✓ Validation Passed: 0 errors, 0 warnings across Attributes, Abilities, Combos, Items, and Factions!",
            );
        } else {
            for iss in &issues {
                let col = match iss.severity {
                    ValidationSeverity::Error => egui::Color32::LIGHT_RED,
                    ValidationSeverity::Warning => egui::Color32::YELLOW,
                };
                ui.colored_label(
                    col,
                    format!(
                        "[{:?}] {} ({}) — {}",
                        iss.severity, iss.domain, iss.asset_id, iss.message
                    ),
                );
            }
        }

        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Search References (Attribute / Tag / Ability / Clip / Item):");
            ui.text_edit_singleline(&mut self.reference_search_query);
        });
        let matches = find_gameplay_references(&self.reference_search_query, &bundle);
        ui.label(format!("Found {} references:", matches.len()));
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for m in matches {
                    ui.label(format!(
                        "• [{}] {} -> {} = '{}'",
                        m.asset_domain, m.asset_id, m.field_path, m.matched_symbol
                    ));
                }
            });
    }

    fn draw_live_debugger_and_tracer(
        &mut self,
        ui: &mut egui::Ui,
        action_rpg: &mut ActionRpgPieState,
        player_ctrl: &mut PlayerController,
        player_hp: f32,
    ) {
        ui.heading("Live Gameplay Debugger, Projectile Pool & Event Tracer (§8, §9)");
        ui.label(format!(
            "LifeState: {:?} | HP: {:.0}/{:.0} | Stamina: {:.0} | Energy: {:.0} | Defense: {:?} | Hitstop: {:.3}s",
            action_rpg.combat_ctrl.life_state,
            player_hp,
            action_rpg.player_combatant.max_health(),
            action_rpg.combat_ctrl.stamina,
            action_rpg.progression.energy,
            action_rpg.combat_ctrl.defense,
            action_rpg.melee.hitstop_remaining_s
        ));
        ui.label(format!(
            "Active Combo Node: {:?} (t={:.2}s) | Active Projectiles (Pooled): {}/{} | Inventory Items: {}",
            action_rpg.combat_ctrl.active_node_id,
            action_rpg.combat_ctrl.node_elapsed_s,
            action_rpg.projectile_pool.active_count(),
            action_rpg.projectile_pool.slots.len(),
            action_rpg.player_inventory.items.len()
        ));
        ui.label(format!(
            "Jump: {:?} (Grounded: {}, VelY: {:.2}) | Vehicle: {:?} | Weapon Drawn: {}",
            player_ctrl.jump_state,
            player_ctrl.grounded,
            player_ctrl.velocity_y,
            action_rpg.active_vehicle_id,
            action_rpg.combat_ctrl.weapon_drawn_in_hand
        ));

        ui.separator();
        ui.horizontal(|ui| {
            ui.strong(format!(
                "Gameplay Event Tracer ({} / {} ring-buffer entries):",
                action_rpg.event_tracer.entries.len(),
                action_rpg.event_tracer.capacity
            ));
            ui.checkbox(&mut action_rpg.event_tracer.paused, "Pause");
            if ui.button("Clear Trace").clicked() {
                action_rpg.event_tracer.clear();
            }
            ui.label("Filter:");
            ui.text_edit_singleline(&mut self.tracer_category_filter);
        });
        let filt = self.tracer_category_filter.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .max_height(250.0)
            .show(ui, |ui| {
                for ev in action_rpg.event_tracer.entries.iter().rev() {
                    if !filt.is_empty()
                        && !ev.category.to_lowercase().contains(&filt)
                        && !ev.actor_label.to_lowercase().contains(&filt)
                    {
                        continue;
                    }
                    ui.monospace(format!(
                        "#{:04} [{:6.2}s] [{:<10}] {:<18} | {}",
                        ev.seq, ev.timestamp_s, ev.category, ev.actor_label, ev.detail
                    ));
                }
            });
    }

    fn draw_character_materials(ui: &mut egui::Ui, engine_ctx: &EngineContext) {
        ui.heading("Live Character & Surface PBR Inspector");
        let mut mats = engine_ctx.materials.write();
        let mut names: Vec<String> = mats.list().into_iter().map(|m| m.name.clone()).collect();
        names.sort();
        egui::ScrollArea::vertical()
            .max_height(430.0)
            .show(ui, |ui| {
                for name in names {
                    let Some(m) = mats.get_mut(&name) else {
                        continue;
                    };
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
                                        ui.selectable_value(
                                            &mut m.shading_model,
                                            sm,
                                            format!("{sm:?}"),
                                        );
                                    }
                                });
                            egui::ComboBox::from_id_salt(format!("bm_{}", m.name))
                                .selected_text(format!("{:?}", m.blend_mode))
                                .show_ui(ui, |ui| {
                                    for bm in [
                                        engine_core::material::MaterialBlendMode::Opaque,
                                        engine_core::material::MaterialBlendMode::Masked,
                                        engine_core::material::MaterialBlendMode::Translucent,
                                        engine_core::material::MaterialBlendMode::Additive,
                                    ] {
                                        ui.selectable_value(
                                            &mut m.blend_mode,
                                            bm,
                                            format!("{bm:?}"),
                                        );
                                    }
                                });
                        });
                        // Mandato 26-B §10-§11: One-click generic Character / Surface presets
                        ui.horizontal_wrapped(|ui| {
                            ui.small("Preset:");
                            if ui.small_button("Skin").clicked() {
                                m.shading_model = MaterialShadingModel::Subsurface;
                                m.roughness = 0.72;
                                m.metallic = 0.0;
                            }
                            if ui.small_button("Anime").clicked() {
                                m.shading_model = MaterialShadingModel::StylizedAnime;
                                m.roughness = 0.65;
                                m.metallic = 0.0;
                            }
                            if ui.small_button("ClearCoat").clicked() {
                                m.shading_model = MaterialShadingModel::ClearCoat;
                                m.roughness = 0.14;
                                m.metallic = 0.65;
                            }
                            if ui.small_button("Cloth").clicked() {
                                m.shading_model = MaterialShadingModel::DefaultLit;
                                m.roughness = 0.88;
                                m.metallic = 0.0;
                            }
                        });
                        ui.add(egui::Slider::new(&mut m.roughness, 0.04..=1.0).text("Roughness"));
                        ui.add(egui::Slider::new(&mut m.metallic, 0.0..=1.0).text("Metallic"));
                        ui.add(
                            egui::Slider::new(&mut m.ambient_occlusion, 0.1..=1.0)
                                .text("Ambient Occlusion"),
                        );
                        ui.horizontal(|ui| {
                            ui.label("Emissive:");
                            ui.color_edit_button_rgb(&mut m.emissive);
                            ui.add(
                                egui::Slider::new(&mut m.emissive_strength, 0.0..=12.0)
                                    .text("HDR Strength"),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.add(egui::Slider::new(&mut m.opacity, 0.0..=1.0).text("Opacity"));
                            ui.add(
                                egui::Slider::new(&mut m.alpha_cutoff, 0.0..=1.0)
                                    .text("Alpha Cutoff"),
                            );
                            ui.checkbox(&mut m.double_sided, "Double-Sided");
                        });
                    });
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visual_editor_creates_new_weapon_and_ability_on_disk_and_supports_undo_redo() {
        let temp_proj = std::env::temp_dir().join(format!(
            "rde_gameplay_editor_test_{}",
            engine_core::world::EntityId::new_v4()
        ));
        let data_dir = temp_proj.join("Content").join("Data");
        std::fs::create_dir_all(&data_dir).unwrap();

        let mut action_rpg = ActionRpgPieState::default();
        action_rpg.combo_asset_dir = Some(data_dir.clone());
        let mut editor = CombatEditorState::default();

        // Author a brand-new weapon & ability without touching engine code!
        editor
            .author_new_weapon_asset(
                &mut action_rpg,
                "wpn.plasma_halberd",
                "Plasma Halberd",
                62.0,
            )
            .unwrap();
        editor
            .author_new_ability_asset(&mut action_rpg, "ab.nova_strike", "Nova Strike", 85.0, 6.0)
            .unwrap();

        assert!(action_rpg.item_defs.contains_key("wpn.plasma_halberd"));
        assert!(action_rpg
            .universal_abilities
            .iter()
            .any(|a| a.id == "ab.nova_strike"));
        assert!(data_dir.join("items.json").exists());
        assert!(data_dir.join("abilities_universal.json").exists());

        // Undo both operations -> Redo!
        assert!(editor.undo(&mut action_rpg));
        assert!(!action_rpg
            .universal_abilities
            .iter()
            .any(|a| a.id == "ab.nova_strike"));
        assert!(editor.redo(&mut action_rpg));
        assert!(action_rpg
            .universal_abilities
            .iter()
            .any(|a| a.id == "ab.nova_strike"));

        let _ = std::fs::remove_dir_all(temp_proj);
    }
}
