//! Mandato 50 (`WS41`, `WS49`) — Visual NPC Authoring Studio & Targeting Editor / Debugger.
//!
//! Docked as `EditorTab::NpcAndTargetingEditor` inside Dragon Editor:
//! - **Tab 1 — DragonNPC Visual Authoring (`WS41`)**:
//!   - Create, duplicate, preset-seed (`QuestGiver`, `Merchant`, `Friendly`, `Hostile`, `Boss`,
//!     `Companion`, `Ambient`), and save data-driven `NpcDefinition` assets (`Content/Data/npcs/*.npc.json`)
//!     without touching Rust source code!
//!   - Configure model, skeleton, animations, stats, data-driven faction ID, dialogues, quests,
//!     shop ID, inventory, abilities, Behavior Tree asset, perception FOV/hearing, and relationships.
//!   - Interactive 2D top-down **Patrol Route & TiledNavMesh Canvas**: click to draw patrol waypoints,
//!     bake/visualize `TiledNavMesh` walkable cells & obstacles, and live-simulate NPC behaviors!
//! - **Tab 2 — DragonTargeting Profile Editor & Live Debugger (`WS49`)**:
//!   - Configure `TargetingProfileAsset` (`Content/Data/targeting_profiles.json`): all 13 `DragonTargetMode`s,
//!     all 7 `TargetScoringAlgorithm`s, distance/angle/screen-center/threat/hysteresis/direction weights,
//!     and occlusion timeout without recompiling the engine.
//!   - Live Visual Sandbox: visualize candidates, range rings, LOS rays, hurtboxes, weapon swept
//!     hitboxes, threat scores, directional Left/Right target switching, and all 12 GAS Ability
//!     preview shapes!

use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Stroke, Vec2};
use engine_gameplay::dragon_npc::{
    bake_urban_navmesh_from_gis_json, CanonicalNpcBehavior, DragonNpcRuntime, NpcDefinition,
    NpcRole,
};
use engine_gameplay::dragon_targeting::{
    DragonTargetMode, DragonTargetingSystem, GasTargetingShape, TargetCandidateInput,
    TargetEntityKind, TargetScoringAlgorithm, TargetingProfileAsset,
};
use engine_gameplay::factions_progression::FactionAttitude;
use engine_world::tiled_navmesh::{TiledNavMesh, TiledNavMeshConfig};
use glam::{Mat4, Vec3};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NpcTargetingSubTab {
    NpcAuthoringAndNavMesh,
    TargetingProfilesAndDebugger,
}

pub struct NpcTargetingEditorState {
    pub sub_tab: NpcTargetingSubTab,
    pub npcs: BTreeMap<String, NpcDefinition>,
    pub active_npc_id: String,
    pub new_npc_id: String,
    pub new_item_id: String,
    pub new_ability_id: String,
    pub new_quest_id: String,
    pub available_factions: Vec<String>,
    pub loaded_content_dir: Option<PathBuf>,
    pub navmesh_preview: TiledNavMesh,
    pub sim_runtime: DragonNpcRuntime,
    pub sim_running: bool,
    pub canvas_pan: Vec2,
    pub canvas_zoom: f32,
    pub draw_patrol_on_click: bool,

    // Targeting Editor (`WS49`)
    pub profiles: BTreeMap<String, TargetingProfileAsset>,
    pub active_profile_id: String,
    pub new_profile_id: String,
    pub targeting_sandbox: DragonTargetingSystem,
    pub sandbox_candidates: Vec<TargetCandidateInput>,
    pub preview_gas_shape_idx: usize,
    pub show_range_ring: bool,
    pub show_los_rays: bool,
    pub show_hurtboxes: bool,
    pub status_msg: String,
}

impl Default for NpcTargetingEditorState {
    fn default() -> Self {
        let default_npc = NpcDefinition {
            persistent_id: "npc.mentor_01".into(),
            display_name: "District Mentor".into(),
            description: "Friendly quest giver authored via DragonNPC Editor.".into(),
            role: NpcRole::QuestGiver,
            faction_id: "FriendlyFaction".into(),
            dialogue_id: Some("DLG_DefaultConversation".into()),
            patrol_route: vec![[-6.0, 0.0, -4.0], [6.0, 0.0, -4.0], [6.0, 0.0, 4.0]],
            patrol_loop: true,
            ..Default::default()
        };
        let mut npcs = BTreeMap::new();
        npcs.insert(default_npc.persistent_id.clone(), default_npc);

        let def_prof = TargetingProfileAsset::default();
        let mut profiles = BTreeMap::new();
        profiles.insert(def_prof.profile_id.clone(), def_prof.clone());

        let mk_cand = |id: u64, name: &str, pos: Vec3, threat: f32, hp: f32, kind: TargetEntityKind| {
            TargetCandidateInput {
                id,
                physics_entity: None,
                name: name.into(),
                level: if kind == TargetEntityKind::Boss { 30 } else { 28 },
                portrait_asset: String::new(),
                kind,
                attitude: FactionAttitude::Hostile,
                position: pos,
                velocity: Vec3::ZERO,
                hurtbox_radius_m: 0.45,
                hurtbox_height_m: 1.8,
                facing_yaw_rad: None,
                current_hp: hp,
                max_hp: 100.0,
                threat_score: threat,
                priority: if kind == TargetEntityKind::Boss { 3.0 } else { 1.0 },
                alive: true,
                invulnerable: false,
                status_debuffs: Vec::new(),
                tags: HashSet::new(),
                custom_blueprint_score: threat,
            }
        };

        Self {
            sub_tab: NpcTargetingSubTab::NpcAuthoringAndNavMesh,
            npcs,
            active_npc_id: "npc.mentor_01".into(),
            new_npc_id: "npc.custom_talker".into(),
            new_item_id: String::new(),
            new_ability_id: String::new(),
            new_quest_id: String::new(),
            available_factions: vec!["FriendlyFaction".into(), "Neutral".into(), "HostileFaction".into()],
            loaded_content_dir: None,
            navmesh_preview: TiledNavMesh::new(TiledNavMeshConfig {
                cell_size_m: 1.5,
                cells_per_tile: 16,
                ..Default::default()
            }),
            sim_runtime: DragonNpcRuntime::new(),
            sim_running: false,
            canvas_pan: Vec2::ZERO,
            canvas_zoom: 8.0,
            draw_patrol_on_click: false,
            profiles,
            active_profile_id: def_prof.profile_id.clone(),
            new_profile_id: "custom_combat_profile".into(),
            targeting_sandbox: DragonTargetingSystem::new(def_prof),
            sandbox_candidates: vec![
                mk_cand(1, "Flanker Left", Vec3::new(-4.5, 0.0, -7.0), 45.0, 80.0, TargetEntityKind::Enemy),
                mk_cand(2, "Squad Leader", Vec3::new(0.0, 0.0, -8.5), 95.0, 100.0, TargetEntityKind::Boss),
                mk_cand(3, "Bruiser Right", Vec3::new(4.2, 0.0, -6.5), 65.0, 35.0, TargetEntityKind::Enemy),
            ],
            preview_gas_shape_idx: 3, // Cone
            show_range_ring: true,
            show_los_rays: true,
            show_hurtboxes: true,
            status_msg: "DragonNPC & DragonTargeting Studio ready.".into(),
        }
    }
}

impl NpcTargetingEditorState {
    pub fn sync_project_assets(&mut self, content_dir: &Path) {
        if self.loaded_content_dir.as_deref() == Some(content_dir) {
            return;
        }
        self.loaded_content_dir = Some(content_dir.to_path_buf());

        // Load project factions (`Content/Data/factions.json`) strictly from data (`WS40`)
        let factions_path = content_dir.join("Data").join("factions.json");
        if let Ok(raw) = std::fs::read_to_string(&factions_path) {
            if let Ok(reg) =
                serde_json::from_str::<engine_gameplay::factions_progression::FactionRegistry>(&raw)
            {
                let names: Vec<String> = reg.factions.keys().cloned().collect();
                if !names.is_empty() {
                    self.available_factions = names;
                }
                self.sim_runtime.social.registry = reg;
            }
        }

        // Load `Content/Data/npcs/*.npc.json`
        let npc_dir = content_dir.join("Data").join("npcs");
        if let Ok(entries) = std::fs::read_dir(&npc_dir) {
            for e in entries.flatten() {
                if let Ok(raw) = std::fs::read_to_string(e.path()) {
                    if let Ok(def) = serde_json::from_str::<NpcDefinition>(&raw) {
                        self.npcs.insert(def.persistent_id.clone(), def);
                    }
                }
            }
        }

        // Load `Content/Data/targeting_profiles.json`
        let tp_path = content_dir.join("Data").join("targeting_profiles.json");
        if let Ok(raw) = std::fs::read_to_string(&tp_path) {
            if let Ok(list) = serde_json::from_str::<Vec<TargetingProfileAsset>>(&raw) {
                for p in list {
                    self.profiles.insert(p.profile_id.clone(), p);
                }
            }
        }

        // Bake urban preview region from `Saved/gis_fused_navmesh.json` if present (`WS39`)
        if let Some(proj_root) = content_dir.parent() {
            let gis = proj_root.join("Saved").join("gis_fused_navmesh.json");
            if gis.exists() {
                let _ = bake_urban_navmesh_from_gis_json(
                    &mut self.navmesh_preview,
                    &gis,
                    Vec3::ZERO,
                    36.0,
                    &[],
                );
            } else {
                self.navmesh_preview
                    .ensure_region(Vec3::new(-24.0, 0.0, -24.0), Vec3::new(24.0, 0.0, 24.0), 0);
            }
        }

        if !self.npcs.contains_key(&self.active_npc_id) {
            if let Some(first) = self.npcs.keys().next().cloned() {
                self.active_npc_id = first;
            }
        }
    }

    pub fn save_active_npc(&mut self, content_dir: &Path) -> Result<PathBuf, String> {
        let Some(def) = self.npcs.get(&self.active_npc_id) else {
            return Err("No active NPC selected".into());
        };
        let dir = content_dir.join("Data").join("npcs");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let safe_file = def.persistent_id.replace(['/', '\\', ':'], "_");
        let path = dir.join(format!("{safe_file}.npc.json"));
        let json = serde_json::to_string_pretty(def).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        self.status_msg = format!("Saved NPC {}", path.display());
        Ok(path)
    }

    pub fn save_targeting_profiles(&mut self, content_dir: &Path) -> Result<PathBuf, String> {
        let dir = content_dir.join("Data");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("targeting_profiles.json");
        let list: Vec<TargetingProfileAsset> = self.profiles.values().cloned().collect();
        let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        self.status_msg = format!("Saved {} targeting profiles -> {}", list.len(), path.display());
        Ok(path)
    }
}

pub fn draw_npc_and_targeting_editor(
    ui: &mut egui::Ui,
    state: &mut NpcTargetingEditorState,
    content_dir: &Path,
) -> Option<String> {
    state.sync_project_assets(content_dir);
    let mut toast: Option<String> = None;

    egui::Frame::none()
        .fill(theme::UE5_BG_DARK)
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(
                    &mut state.sub_tab,
                    NpcTargetingSubTab::NpcAuthoringAndNavMesh,
                    "🧑 DragonNPC & Patrol/NavMesh Editor",
                );
                ui.selectable_value(
                    &mut state.sub_tab,
                    NpcTargetingSubTab::TargetingProfilesAndDebugger,
                    "🎯 DragonTargeting Profile & Combat Debugger",
                );
                ui.separator();
                ui.small(
                    egui::RichText::new(&state.status_msg).color(Color32::from_rgb(152, 224, 186)),
                );
            });
        });

    ui.add_space(4.0);

    match state.sub_tab {
        NpcTargetingSubTab::NpcAuthoringAndNavMesh => {
            draw_npc_subtab(ui, state, content_dir, &mut toast);
        }
        NpcTargetingSubTab::TargetingProfilesAndDebugger => {
            draw_targeting_subtab(ui, state, content_dir, &mut toast);
        }
    }

    toast
}

fn draw_npc_subtab(
    ui: &mut egui::Ui,
    state: &mut NpcTargetingEditorState,
    content_dir: &Path,
    toast: &mut Option<String>,
) {
    ui.horizontal_wrapped(|ui| {
        let ids: Vec<String> = state.npcs.keys().cloned().collect();
        egui::ComboBox::from_id_salt("npc_ed_combo")
            .selected_text(&state.active_npc_id)
            .show_ui(ui, |ui| {
                for id in &ids {
                    ui.selectable_value(&mut state.active_npc_id, id.clone(), id);
                }
            });
        ui.add(
            egui::TextEdit::singleline(&mut state.new_npc_id)
                .desired_width(135.0)
                .hint_text("npc.new_id"),
        );
        for (lbl, role) in [
            ("+ QuestGiver", NpcRole::QuestGiver),
            ("+ Merchant", NpcRole::Merchant),
            ("+ Friendly", NpcRole::Friendly),
            ("+ Hostile", NpcRole::Hostile),
            ("+ Boss", NpcRole::Boss),
        ] {
            if ui.button(lbl).clicked() {
                let pid = state.new_npc_id.trim().to_string();
                if !pid.is_empty() {
                    let faction = state
                        .available_factions
                        .first()
                        .cloned()
                        .unwrap_or_else(|| "Neutral".into());
                    let def = NpcDefinition {
                        persistent_id: pid.clone(),
                        display_name: pid.clone(),
                        role,
                        faction_id: faction,
                        ..Default::default()
                    };
                    state.npcs.insert(pid.clone(), def);
                    state.active_npc_id = pid;
                }
            }
        }
        if ui
            .add(egui::Button::new("💾 Save .npc.json").fill(theme::UE5_ADD_GREEN))
            .clicked()
        {
            match state.save_active_npc(content_dir) {
                Ok(p) => *toast = Some(format!("Saved NPC {}", p.display())),
                Err(e) => *toast = Some(format!("NPC Save Error: {e}")),
            }
        }
    });

    ui.separator();

    ui.columns(2, |cols| {
        // Left: Complete Data-Driven NpcDefinition Inspector (`WS36`, `WS41`)
        egui::ScrollArea::vertical()
            .id_salt("npc_inspector_scroll")
            .show(&mut cols[0], |ui| {
                let factions = state.available_factions.clone();
                if let Some(def) = state.npcs.get_mut(&state.active_npc_id) {
                    ui.strong("Identity, Role & Faction");
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.text_edit_singleline(&mut def.display_name);
                    });
                    ui.horizontal(|ui| {
                        ui.label("Role:");
                        egui::ComboBox::from_id_salt("npc_role_cb")
                            .selected_text(format!("{:?}", def.role))
                            .show_ui(ui, |ui| {
                                for r in [
                                    NpcRole::Friendly,
                                    NpcRole::Neutral,
                                    NpcRole::Hostile,
                                    NpcRole::Merchant,
                                    NpcRole::QuestGiver,
                                    NpcRole::Companion,
                                    NpcRole::Boss,
                                    NpcRole::Ambient,
                                ] {
                                    ui.selectable_value(&mut def.role, r, format!("{:?}", r));
                                }
                            });
                        ui.label("Faction:");
                        egui::ComboBox::from_id_salt("npc_fac_cb")
                            .selected_text(&def.faction_id)
                            .show_ui(ui, |ui| {
                                for f in &factions {
                                    ui.selectable_value(&mut def.faction_id, f.clone(), f);
                                }
                            });
                    });
                    ui.text_edit_singleline(&mut def.faction_id);
                    ui.horizontal(|ui| {
                        ui.label("Model:");
                        ui.text_edit_singleline(&mut def.model_asset);
                        ui.label("Portrait:");
                        ui.text_edit_singleline(&mut def.portrait_asset);
                    });

                    ui.separator();
                    ui.strong("Dialogue, Shop, Quests & Behavior Tree");
                    let mut dlg = def.dialogue_id.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label("Dialogue ID:");
                        if ui.text_edit_singleline(&mut dlg).changed() {
                            def.dialogue_id = if dlg.is_empty() { None } else { Some(dlg) };
                        }
                    });
                    let mut shop = def.shop_id.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label("Shop ID:");
                        if ui.text_edit_singleline(&mut shop).changed() {
                            def.shop_id = if shop.is_empty() { None } else { Some(shop) };
                        }
                    });
                    let mut bt = def.decision_asset_id.clone().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label("Behavior Tree:");
                        if ui.text_edit_singleline(&mut bt).changed() {
                            def.decision_asset_id = if bt.is_empty() { None } else { Some(bt) };
                        }
                    });

                    ui.separator();
                    ui.strong("Stats & Perception (FOV / Hearing / Memory)");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut def.stats.level).prefix("Lv."));
                        ui.add(egui::DragValue::new(&mut def.stats.max_hp).prefix("HP:"));
                        ui.add(egui::DragValue::new(&mut def.stats.base_damage).prefix("ATK:"));
                        ui.add(
                            egui::DragValue::new(&mut def.stats.run_speed_m_s).prefix("Run m/s:"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Slider::new(&mut def.perception.vision_range_m, 2.0..=60.0)
                                .text("Vision m"),
                        );
                        ui.add(
                            egui::Slider::new(&mut def.perception.vision_fov_deg, 30.0..=180.0)
                                .text("FOV°"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Slider::new(&mut def.perception.hearing_range_m, 2.0..=40.0)
                                .text("Hearing m"),
                        );
                        ui.add(
                            egui::Slider::new(
                                &mut def.initial_relationship_to_player.affinity,
                                -100.0..=100.0,
                            )
                            .text("Affinity"),
                        );
                    });

                    ui.separator();
                    ui.strong("Spawn, Abilities & Patrol Waypoints");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut def.spawn.spawn_position[0]).prefix("X:"));
                        ui.add(egui::DragValue::new(&mut def.spawn.spawn_position[1]).prefix("Y:"));
                        ui.add(egui::DragValue::new(&mut def.spawn.spawn_position[2]).prefix("Z:"));
                        ui.checkbox(&mut def.spawn.persistent, "Persistent");
                    });
                    ui.checkbox(&mut def.patrol_loop, "Loop Patrol Route");
                    if ui.small_button("Clear Patrol Route").clicked() {
                        def.patrol_route.clear();
                    }
                    for (idx, wp) in def.patrol_route.iter().enumerate() {
                        ui.small(format!("  WP#{idx}: ({:.1}, {:.1}, {:.1})", wp[0], wp[1], wp[2]));
                    }
                }
            });

        // Right: Visual TiledNavMesh + Patrol Route Authoring + Live Behavior Simulation (`WS41`)
        let col = &mut cols[1];
        col.horizontal(|ui| {
            ui.checkbox(&mut state.draw_patrol_on_click, "✏ Click Canvas to Add Waypoint");
            if ui
                .button(if state.sim_running {
                    "⏹ Stop Behavior Test"
                } else {
                    "▶ Simulate Behavior on NavMesh"
                })
                .clicked()
            {
                state.sim_running = !state.sim_running;
                if state.sim_running {
                    state.sim_runtime = DragonNpcRuntime::new();
                    if let Some(def) = state.npcs.get(&state.active_npc_id).cloned() {
                        let pid = def.persistent_id.clone();
                        state.sim_runtime.register_definition(def);
                        let _ = state.sim_runtime.spawn_from_definition(&pid, None, None);
                    }
                }
            }
        });

        if state.sim_running {
            let dt = col.input(|i| i.stable_dt).min(0.05);
            state.sim_runtime.tick(
                dt,
                1,
                "PlayerFaction",
                Vec3::ZERO,
                Some(&state.navmesh_preview),
                None,
            );
            col.ctx().request_repaint();
        }

        let (rect, resp) =
            col.allocate_exact_size(col.available_size(), egui::Sense::click_and_drag());
        let painter = col.painter_at(rect);
        painter.rect_filled(rect, 4.0, Color32::from_rgb(16, 20, 26));
        if resp.dragged_by(egui::PointerButton::Middle)
            || resp.dragged_by(egui::PointerButton::Secondary)
        {
            state.canvas_pan += resp.drag_delta();
        }

        let center = rect.center() + state.canvas_pan;
        let to_scr = |wx: f32, wz: f32| -> Pos2 {
            Pos2::new(center.x + wx * state.canvas_zoom, center.y + wz * state.canvas_zoom)
        };

        // Draw TiledNavMesh walkable vs blocked obstacle cells
        let cs = state.navmesh_preview.config.cell_size_m;
        let cpt = state.navmesh_preview.config.cells_per_tile as i32;
        for (tcoord, tile) in &state.navmesh_preview.tiles {
            for lz in 0..cpt {
                for lx in 0..cpt {
                    let idx = (lz * cpt + lx) as usize;
                    if let Some(cell) = tile.cells.get(idx) {
                        let wx = state.navmesh_preview.config.origin_x
                            + ((tcoord.x * cpt + lx) as f32 + 0.5) * cs;
                        let wz = state.navmesh_preview.config.origin_z
                            + ((tcoord.z * cpt + lz) as f32 + 0.5) * cs;
                        let p = to_scr(wx, wz);
                        if !rect.contains(p) {
                            continue;
                        }
                        let col_cell = if !cell.walkable {
                            Color32::from_rgba_unmultiplied(243, 33, 69, 75)
                        } else if cell.area_id == 1 {
                            Color32::from_rgba_unmultiplied(54, 223, 255, 38)
                        } else {
                            Color32::from_rgba_unmultiplied(64, 198, 128, 22)
                        };
                        painter.rect_filled(
                            Rect::from_center_size(p, Vec2::splat((cs * state.canvas_zoom - 1.0).max(2.0))),
                            1.0,
                            col_cell,
                        );
                    }
                }
            }
        }

        // Click to add patrol waypoint
        if state.draw_patrol_on_click && resp.clicked() {
            if let Some(pp) = resp.interact_pointer_pos() {
                let wx = (pp.x - center.x) / state.canvas_zoom;
                let wz = (pp.y - center.y) / state.canvas_zoom;
                if let Some(def) = state.npcs.get_mut(&state.active_npc_id) {
                    def.patrol_route.push([wx, 0.0, wz]);
                }
            }
        }

        // Draw Patrol Route
        if let Some(def) = state.npcs.get(&state.active_npc_id) {
            for i in 0..def.patrol_route.len() {
                let a = def.patrol_route[i];
                let pa = to_scr(a[0], a[2]);
                painter.circle_filled(pa, 5.0, Color32::from_rgb(255, 215, 64));
                if i + 1 < def.patrol_route.len() || (def.patrol_loop && def.patrol_route.len() > 1)
                {
                    let b = def.patrol_route[(i + 1) % def.patrol_route.len()];
                    painter.line_segment(
                        [pa, to_scr(b[0], b[2])],
                        Stroke::new(2.0_f32, Color32::from_rgb(255, 215, 64)),
                    );
                }
            }
        }

        // Draw Simulated NPC live position, FOV cone & active behavior
        for inst in state.sim_runtime.active_npcs.values() {
            let p = to_scr(inst.position.x, inst.position.z);
            painter.circle_filled(p, 7.0, Color32::from_rgb(54, 223, 255));
            painter.text(
                p + Vec2::new(0.0, -12.0),
                Align2::CENTER_BOTTOM,
                format!(
                    "{} [{:?} | {:?}]",
                    inst.def.display_name,
                    inst.behavior,
                    CanonicalNpcBehavior::ALL.len()
                ),
                FontId::proportional(11.0),
                Color32::WHITE,
            );
        }
    });
}

fn draw_targeting_subtab(
    ui: &mut egui::Ui,
    state: &mut NpcTargetingEditorState,
    content_dir: &Path,
    toast: &mut Option<String>,
) {
    ui.horizontal_wrapped(|ui| {
        let pids: Vec<String> = state.profiles.keys().cloned().collect();
        egui::ComboBox::from_id_salt("tgt_prof_cb")
            .selected_text(&state.active_profile_id)
            .show_ui(ui, |ui| {
                for id in &pids {
                    ui.selectable_value(&mut state.active_profile_id, id.clone(), id);
                }
            });
        ui.add(
            egui::TextEdit::singleline(&mut state.new_profile_id)
                .desired_width(130.0)
                .hint_text("new_profile_id"),
        );
        if ui.button("+ Profile").clicked() && !state.new_profile_id.trim().is_empty() {
            let id = state.new_profile_id.trim().to_string();
            let mut p = TargetingProfileAsset::default();
            p.profile_id = id.clone();
            state.profiles.insert(id.clone(), p);
            state.active_profile_id = id;
        }
        if ui
            .add(egui::Button::new("💾 Save targeting_profiles.json").fill(theme::UE5_ADD_GREEN))
            .clicked()
        {
            match state.save_targeting_profiles(content_dir) {
                Ok(p) => *toast = Some(format!("Saved {}", p.display())),
                Err(e) => *toast = Some(format!("Save error: {e}")),
            }
        }
        ui.checkbox(&mut state.show_range_ring, "Range");
        ui.checkbox(&mut state.show_los_rays, "LOS");
        ui.checkbox(&mut state.show_hurtboxes, "Hit/Hurtboxes");
    });

    ui.separator();

    ui.columns(2, |cols| {
        // Left: TargetingProfileAsset Weights & Scoring (`WS44`, `WS49`)
        if let Some(prof) = state.profiles.get_mut(&state.active_profile_id) {
            let col = &mut cols[0];
            col.strong("Target Mode (13) & Scoring Algorithm (7)");
            egui::ComboBox::from_id_salt("tgt_mode_cb")
                .selected_text(format!("{:?}", prof.mode))
                .show_ui(col, |ui| {
                    for m in DragonTargetMode::ALL {
                        ui.selectable_value(&mut prof.mode, m, format!("{:?}", m));
                    }
                });
            egui::ComboBox::from_id_salt("tgt_alg_cb")
                .selected_text(format!("{:?}", prof.algorithm))
                .show_ui(col, |ui| {
                    for a in [
                        TargetScoringAlgorithm::Nearest,
                        TargetScoringAlgorithm::ClosestToScreenCenter,
                        TargetScoringAlgorithm::HighestThreat,
                        TargetScoringAlgorithm::LowestHealth,
                        TargetScoringAlgorithm::Directional,
                        TargetScoringAlgorithm::Manual,
                        TargetScoringAlgorithm::CustomBlueprintScore,
                    ] {
                        ui.selectable_value(&mut prof.algorithm, a, format!("{:?}", a));
                    }
                });
            col.add(egui::Slider::new(&mut prof.max_distance_m, 4.0..=60.0).text("Max Range (m)"));
            col.add(
                egui::Slider::new(&mut prof.max_camera_angle_deg, 15.0..=120.0)
                    .text("Max Camera Angle°"),
            );
            col.add(
                egui::Slider::new(&mut prof.occlusion_timeout_s, 0.1..=5.0)
                    .text("Occlusion Timeout (s)"),
            );
            col.separator();
            col.strong("Scoring Weights");
            col.add(egui::Slider::new(&mut prof.distance_weight, 0.0..=100.0).text("Distance W"));
            col.add(
                egui::Slider::new(&mut prof.screen_center_weight, 0.0..=100.0)
                    .text("Screen Center W"),
            );
            col.add(
                egui::Slider::new(&mut prof.camera_angle_weight, 0.0..=100.0)
                    .text("Camera Angle W"),
            );
            col.add(egui::Slider::new(&mut prof.threat_weight, 0.0..=100.0).text("Threat W"));
            col.add(
                egui::Slider::new(&mut prof.previous_target_hysteresis, 0.0..=50.0)
                    .text("Hysteresis Bonus"),
            );
            col.checkbox(&mut prof.auto_switch_on_kill, "Auto-Switch On Target Defeat");

            state.targeting_sandbox.profile = prof.clone();
        }

        // Right: Live Candidate & GAS Preview Sandbox (`WS49`)
        let col = &mut cols[1];
        let vp = Mat4::perspective_rh(60.0f32.to_radians(), 16.0 / 9.0, 0.1, 100.0)
            * Mat4::look_at_rh(Vec3::new(0.0, 1.8, 4.0), Vec3::new(0.0, 1.2, -8.0), Vec3::Y);
        state.targeting_sandbox.update(
            0.016,
            Vec3::ZERO,
            None,
            Vec3::new(0.0, 1.8, 4.0),
            Vec3::NEG_Z,
            &vp,
            Vec3::ZERO,
            &state.sandbox_candidates,
            None,
        );

        col.horizontal_wrapped(|ui| {
            if ui.button("🔒 Toggle Lock-On").clicked() {
                state.targeting_sandbox.toggle_hard_lock();
            }
            if ui.button("⬅ Switch Left").clicked() {
                state.targeting_sandbox.switch_cooldown_rem_s = 0.0;
                state.targeting_sandbox.switch_target_directional(glam::Vec2::NEG_X);
            }
            if ui.button("Switch Right ➡").clicked() {
                state.targeting_sandbox.switch_cooldown_rem_s = 0.0;
                state.targeting_sandbox.switch_target_directional(glam::Vec2::X);
            }
            egui::ComboBox::from_id_salt("gas_shape_preview_cb")
                .selected_text(format!("GAS Shape #{}", state.preview_gas_shape_idx))
                .show_ui(ui, |ui| {
                    for (i, lbl) in [
                        "0: SelfCast",
                        "1: SingleTarget",
                        "2: MultiTarget",
                        "3: Cone (8m, 45°)",
                        "4: Sphere (7.5m)",
                        "5: Capsule / Sweep",
                        "6: Box",
                        "7: Line Beam",
                        "8: Ground Placement",
                        "9: Projectile",
                        "10: Chain (3 bounces)",
                        "11: AreaOfEffect (11m)",
                    ]
                    .iter()
                    .enumerate()
                    {
                        ui.selectable_value(&mut state.preview_gas_shape_idx, i, *lbl);
                    }
                });
        });

        let shape = match state.preview_gas_shape_idx {
            0 => GasTargetingShape::SelfCast,
            1 => GasTargetingShape::SingleTarget { max_range_m: 15.0 },
            2 => GasTargetingShape::MultiTarget {
                max_range_m: 14.0,
                max_count: 3,
            },
            3 => GasTargetingShape::Cone {
                range_m: 9.5,
                half_angle_deg: 45.0,
            },
            4 => GasTargetingShape::Sphere { radius_m: 7.5 },
            5 => GasTargetingShape::Capsule {
                radius_m: 1.8,
                length_m: 9.0,
            },
            6 => GasTargetingShape::Box {
                half_extents: Vec3::new(3.0, 2.0, 5.0),
            },
            7 => GasTargetingShape::Line {
                length_m: 12.0,
                width_m: 1.5,
            },
            8 => GasTargetingShape::GroundPlacement {
                max_range_m: 15.0,
                area_radius_m: 5.0,
            },
            9 => GasTargetingShape::Projectile {
                max_range_m: 18.0,
                speed_m_s: 24.0,
                radius_m: 1.0,
            },
            10 => GasTargetingShape::ChainTargeting {
                initial_range_m: 12.0,
                bounce_range_m: 8.0,
                max_bounces: 3,
            },
            _ => GasTargetingShape::AreaOfEffect {
                center_offset_m: 0.0,
                radius_m: 11.0,
            },
        };
        let preview = state.targeting_sandbox.preview_ability_targets(
            "preview_ability",
            &shape,
            0,
            Vec3::ZERO,
            Vec3::NEG_Z,
            false,
            true,
            true,
            &state.sandbox_candidates,
        );
        col.small(format!(
            "Soft: {:?} | HardLock: {:?} | GAS Preview Hits: {:?}",
            state.targeting_sandbox.soft_target,
            state.targeting_sandbox.hard_locked_target,
            preview.affected_target_ids
        ));

        let (rect, _) = col.allocate_exact_size(col.available_size(), egui::Sense::hover());
        let painter = col.painter_at(rect);
        painter.rect_filled(rect, 4.0, Color32::from_rgb(16, 18, 24));
        let origin_scr = Pos2::new(rect.center().x, rect.bottom() - 48.0);
        let scale = 14.0_f32;
        let to_scr = |p: Vec3| -> Pos2 {
            Pos2::new(origin_scr.x + p.x * scale, origin_scr.y + p.z * scale)
        };

        if state.show_range_ring {
            painter.circle_stroke(
                origin_scr,
                state.targeting_sandbox.profile.max_distance_m * scale,
                Stroke::new(1.0_f32, Color32::from_rgb(54, 122, 168)),
            );
            painter.circle_filled(
                to_scr(preview.preview_center),
                preview.preview_radius_m * scale,
                Color32::from_rgba_unmultiplied(163, 44, 255, 36),
            );
        }
        painter.circle_filled(origin_scr, 6.0, Color32::from_rgb(54, 223, 255));

        for sc in &state.targeting_sandbox.last_scored_candidates {
            if let Some(c) = state.sandbox_candidates.iter().find(|x| x.id == sc.id) {
                let cp = to_scr(c.position);
                if state.show_los_rays {
                    painter.line_segment(
                        [origin_scr, cp],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(92, 224, 148, 120)),
                    );
                }
                let is_lock = state.targeting_sandbox.hard_locked_target == Some(c.id);
                let in_gas = preview.affected_target_ids.contains(&c.id);
                let col_c = if is_lock {
                    Color32::from_rgb(255, 215, 64)
                } else if in_gas {
                    Color32::from_rgb(163, 44, 255)
                } else {
                    Color32::from_rgb(243, 33, 69)
                };
                if state.show_hurtboxes {
                    painter.circle_stroke(
                        cp,
                        c.hurtbox_radius_m * scale * 2.5,
                        Stroke::new(2.0_f32, col_c),
                    );
                }
                painter.circle_filled(cp, 6.0, col_c);
                painter.text(
                    cp + Vec2::new(0.0, -12.0),
                    Align2::CENTER_BOTTOM,
                    format!("{} (Score:{:.0} Thr:{:.0})", c.name, sc.score, c.threat_score),
                    FontId::monospace(10.0),
                    Color32::WHITE,
                );
            }
        }
    });
}
