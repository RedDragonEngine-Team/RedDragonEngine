//! Floating UE5 Editor Windows (Sequencer, Quests, UI Designer, Dialogue, Animation, Persistence, NavMesh, Blueprint, MetaSound, Material, Physics).

use crate::{class_picker, import_dialog, theme, ue5_panels, EditorApp};
use engine_core::material::PhysicalSurfaceType;
use engine_core::world::{Entity, Transform};
use engine_gameplay::camera::CameraKeyframe;
use engine_gameplay::player_controller::ControlScheme;
use engine_physics::{BodyKind, ColliderShapeDesc, JointKind, RigidBodyDesc};
use glam::{Quat, Vec3};
use std::path::Path;

impl EditorApp {
    pub(crate) fn draw_floating_tool_windows(&mut self, ui_ctx: &egui::Context) {
        self.urban_world_editor.draw_window_with_world(
            ui_ctx,
            &mut self.m66_world,
            &self.ctx,
            &mut self.camera.target,
            &mut self.camera.position,
        );
        self.vehicle_editor.draw_window(ui_ctx);
        if self.dragon_graphics_studio.open {
            if let Some(ref renderer) = self.renderer {
                self.dragon_graphics_studio.pull_from_renderer(renderer);
            }
        }
        self.dragon_graphics_studio.draw_window(
            ui_ctx,
            &self.ctx,
            self.selected_entity,
            self.camera.position,
        );
        if self.dragon_graphics_studio.open {
            if self.dragon_graphics_studio.compare_camera_lock {
                if let Some((pos, tgt, fov)) = self.dragon_graphics_studio.locked_camera_pose {
                    self.camera.position = glam::Vec3::from_array(pos);
                    self.camera.target = glam::Vec3::from_array(tgt);
                    self.camera.fov_degrees = fov;
                } else {
                    self.dragon_graphics_studio.locked_camera_pose = Some((
                        self.camera.position.to_array(),
                        self.camera.target.to_array(),
                        self.camera.fov_degrees,
                    ));
                }
            }
            if let Some(ref mut renderer) = self.renderer {
                self.dragon_graphics_studio.sync_with_renderer(renderer);
            }
        }
        self.combat_editor.draw_window(
            ui_ctx,
            &self.ctx,
            &mut self.action_rpg,
            &mut self.player_ctrl,
            self.player_hp,
            &self.mannequin_clips,
        );
        self.character_debug.show_window(
            ui_ctx,
            &mut self.player_ctrl,
            &self.mannequin_skel,
            &self.mannequin_clips,
            &mut self.mannequin_sm,
            &self.player_rig_parts,
            self.renderer.as_mut(),
        );
        self.unified_graph.draw_window(ui_ctx);
        self.pro_editor.draw_keymap_window(ui_ctx);
        {
            let mut cat = self.ctx.asset_catalog.write();
            let mut w = self.ctx.world.write();
            let mut mats = self.ctx.materials.write();
            self.pro_editor.draw_asset_governance_window(
                ui_ctx,
                &mut cat,
                &mut w,
                &mut mats,
                &self.current_project.project_dir(),
            );
        }
        if let Some(action) = {
            let w = self.ctx.world.read();
            let cat = self.ctx.asset_catalog.read();
            self.pro_editor.draw_command_palette(ui_ctx, &w, &cat)
        } {
            match action {
                crate::pro_editor_tools::PaletteAction::SelectEntity(eid) => {
                    self.selected_entity = Some(eid);
                    self.pro_editor.sync_single_selection(Some(eid));
                    let w = self.ctx.world.read();
                    let _ =
                        crate::viewport_helpers::focus_camera_on_entity(&mut self.camera, &w, eid);
                }
                crate::pro_editor_tools::PaletteAction::ToggleUnifiedGraph => {
                    self.unified_graph.show_window = !self.unified_graph.show_window;
                }
                crate::pro_editor_tools::PaletteAction::ToggleProfiler => {
                    ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new("win_profiler"), true));
                }
                crate::pro_editor_tools::PaletteAction::ToggleCharacterDebugger => {
                    self.character_debug.show_window = !self.character_debug.show_window;
                    self.character_debug.overlay_enabled = self.character_debug.show_window;
                }
                crate::pro_editor_tools::PaletteAction::ToggleSimulateInEditor => {
                    self.pro_editor.simulate_in_editor = !self.pro_editor.simulate_in_editor;
                    self.playing = self.pro_editor.simulate_in_editor;
                    self.show_toast(if self.pro_editor.simulate_in_editor {
                        "▶ Simulate In Editor (SIE): ATTIVO (camera libera + fisica/AI)"
                    } else {
                        "■ Simulate In Editor (SIE): DISATTIVO"
                    });
                }
                crate::pro_editor_tools::PaletteAction::SaveProject => {
                    self.save_current_project();
                }
                crate::pro_editor_tools::PaletteAction::RunAssetAudit => {
                    self.pro_editor.show_asset_governance = true;
                }
            }
        }
        if let Some(autosave_p) = self.pro_editor.pending_autosave_recovery.clone() {
            egui::Window::new("Crash Recovery — Autosave Più Recente Rilevato")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ui_ctx, |ui| {
                    ui.label(format!(
                        "Trovato autosave più recente del salvataggio principale:\n{}",
                        autosave_p.display()
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("✓ Ripristina Autosave").clicked() {
                            if let Ok(w) = engine_core::world::World::load_from_file(&autosave_p) {
                                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                *self.ctx.world.write() = w;
                                self.show_toast("✓ Scena ripristinata da Crash Recovery Autosave");
                            }
                            self.pro_editor.pending_autosave_recovery = None;
                        }
                        if ui.button("Ignora").clicked() {
                            self.pro_editor.pending_autosave_recovery = None;
                        }
                    });
                });
        }
        if self.vehicle_editor.pending_viewport_spawn {
            self.vehicle_editor.pending_viewport_spawn = false;
            let prefab = self.vehicle_editor.prefab.clone();
            let mesh = crate::vehicle_editor::build_prefab_chassis_mesh(&prefab);
            let pbr = self.vehicle_editor.prefab.paint.evaluate_pbr(0.8);
            let entity = Entity::new(format!("BP_{}", prefab.base.id));
            let mesh_key = format!("SM_VehicleRuntime_{}", entity.id);
            let mat_key = format!("MI_VehiclePaint_{}", entity.id);
            let mut mat =
                engine_core::material::Material::preset(&mat_key, PhysicalSurfaceType::Metal);
            mat.base_color = pbr.base_color;
            mat.metallic = pbr.metallic;
            mat.roughness = pbr.roughness;
            if pbr.clear_coat > 0.1 {
                mat.shading_model = engine_core::material::MaterialShadingModel::ClearCoat;
            }
            self.ctx.insert_mesh(mesh_key.clone(), mesh);
            self.ctx.materials.write().insert(mat);
            let cam_fwd = (self.camera.target - self.camera.position).normalize_or_zero();
            let spawn_pos = self.camera.position + cam_fwd * 6.5;
            let ground_pos = Vec3::new(spawn_pos.x, 0.0, spawn_pos.z);
            let eid = self.ctx.world.write().spawn(
                entity
                    .with_class("VehicleActor")
                    .with_transform(Transform::from_xyz(
                        ground_pos.x,
                        ground_pos.y,
                        ground_pos.z,
                    ))
                    .with_mesh(&mesh_key, &mat_key)
                    .with_tag("Vehicle"),
            );
            super::project_io::hydrate_runtime_vehicle_parts(
                &self.ctx,
                eid,
                prefab.clone(),
                &mesh_key,
                &mat_key,
            );
            let (half_extents, body_offset) = crate::vehicle_editor::vehicle_local_bounds(&prefab)
                .map(|(min, max)| ((max - min) * 0.5, (max + min) * 0.5))
                .unwrap_or((Vec3::new(0.92, 0.72, 2.2), Vec3::new(0.0, 0.75, 0.0)));
            self.physics.add_body(
                eid,
                ground_pos + body_offset,
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Dynamic,
                    mass: self.vehicle_editor.prefab.base.mass_kg,
                    shape: ColliderShapeDesc::Box {
                        half_extents: half_extents.to_array(),
                    },
                    ..Default::default()
                },
            );
            self.physics
                .bind_body_to_entity_pose(eid, ground_pos, Quat::IDENTITY);
            self.vehicle_editor.status_line = format!(
                "Spawned '{}' in 3D Viewport at ({:.1}, {:.1}, {:.1})",
                mesh_key, ground_pos.x, ground_pos.y, ground_pos.z
            );
        }
        // 6b. FLOATING UE5 SEQUENCER / CUTSCENE TIMELINE WINDOW
        let (seq_t, seq_frame) =
            ue5_panels::animate_window_open(ui_ctx, "sequencer", self.show_sequencer_window);
        if self.show_sequencer_window {
            let mut open = self.show_sequencer_window;
            egui::Window::new("🎬 Sequencer — Cutscene Timeline")
                .frame(seq_frame)
                .open(&mut open)
                .default_size([540.0, 170.0])
                .resizable(true)
                .show(ui_ctx, |ui| {
                    ui.multiply_opacity(seq_t);
                    ui.horizontal(|ui| {
                        if ui
                            .button(if self.sequencer.playing {
                                "⏸ Pause"
                            } else {
                                "▶ Play Cutscene"
                            })
                            .clicked()
                        {
                            self.sequencer.playing = !self.sequencer.playing;
                        }
                        if ui.button("⏮ Reset").clicked() {
                            self.sequencer.current_time = 0.0;
                        }
                        ui.checkbox(&mut self.sequencer.looping, "Loop");
                        if ui.button("+ Keyframe (Current Cam)").clicked() {
                            self.sequencer.camera_track.push(CameraKeyframe {
                                time: self.sequencer.current_time,
                                position: self.camera.position,
                                target: self.camera.target,
                                fov_degrees: self.camera.fov_degrees,
                            });
                            self.sequencer.camera_track.sort_by(|a, b| {
                                a.time
                                    .partial_cmp(&b.time)
                                    .unwrap_or(std::cmp::Ordering::Equal)
                            });
                        }
                    });
                    ui.add(
                        egui::Slider::new(
                            &mut self.sequencer.current_time,
                            0.0..=self.sequencer.duration,
                        )
                        .text("Time (s)"),
                    );
                    ui.small(format!(
                        "Camera Track Keyframes: {} | Duration: {:.1}s",
                        self.sequencer.camera_track.len(),
                        self.sequencer.duration
                    ));
                });
            self.show_sequencer_window = open;
        }

        // 6c. FLOATING QUESTS & GAMEPLAY TRACKER WINDOW
        let (qst_t, qst_frame) =
            ue5_panels::animate_window_open(ui_ctx, "quests", self.show_quests_window);
        if self.show_quests_window {
            let mut open = self.show_quests_window;
            egui::Window::new("📜 Quests & World Events")
                .frame(qst_frame)
                .open(&mut open)
                .default_size([360.0, 210.0])
                .resizable(true)
                .show(ui_ctx, |ui| {
                    ui.multiply_opacity(qst_t);
                    for q in self.quests.quests.values() {
                        ui.strong(format!("{} [{:?}]", q.title, q.status));
                        ui.small(&q.summary);
                        for obj in &q.objectives {
                            let mark = if obj.is_done() { "☑" } else { "☐" };
                            ui.label(format!(
                                "  {} {} ({}/{})",
                                mark, obj.description, obj.current_count, obj.target_count
                            ));
                        }
                        ui.separator();
                    }
                });
            self.show_quests_window = open;
        }

        // (Widget Blueprint Editor is now docked as a full-workspace UE5 Document Tab in `editor_tabs.rs`!)

        // 6e. FLOATING DIALOGUE PLAYTESTER WINDOW
        let (dlg_t, dlg_frame) =
            ue5_panels::animate_window_open(ui_ctx, "dialogue", self.show_dialogue_window);
        if self.show_dialogue_window {
            let mut open = self.show_dialogue_window;
            egui::Window::new("💬 Dialogue System (Hook-Driven)")
                .frame(dlg_frame)
                .open(&mut open)
                .default_size([400.0, 200.0])
                .resizable(true)
                .show(ui_ctx, |ui| {
                    ui.multiply_opacity(dlg_t);
                    if let Some(node) = self.dialogue.current_node().cloned() {
                        ui.strong(format!("{} ({})", node.speaker, node.emotion));
                        ui.separator();
                        ui.label(&node.text);
                        ui.add_space(6.0);
                        for (idx, ch) in node.choices.iter().enumerate() {
                            if ui.button(format!("▸ {}", ch.label)).clicked() {
                                self.dialogue.choose(idx, &self.ctx);
                            }
                        }
                    } else {
                        ui.small("Dialogue finished.");
                    }
                });
            self.show_dialogue_window = open;
        }

        // 6f. FLOATING ANIMATION & RIGGING SUITE (State Machine + BlendSpace1D + Upper-Body Layers + Notifies)
        let (anim_t, anim_frame) =
            ue5_panels::animate_window_open(ui_ctx, "anim_suite", self.show_anim_window);
        if self.show_anim_window {
            let mut open = self.show_anim_window;
            egui::Window::new("Animation & Rigging Suite (UE5)")
                    .frame(anim_frame)
                    .open(&mut open)
                    .default_size([420.0, 290.0])
                    .resizable(true)
                    .show(ui_ctx, |ui| {
                        ui.multiply_opacity(anim_t);
                        ui.horizontal(|ui| {
                            ui.strong(format!("Rig: {} ({} bones)", self.mannequin_skel.name, self.mannequin_skel.bones.len()));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.colored_label(theme::UE5_ACCENT, format!("State: {}", self.mannequin_sm.current_state));
                            });
                        });
                        ui.separator();

                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.use_blendspace, false, "State Machine");
                            ui.selectable_value(&mut self.use_blendspace, true, "BlendSpace 1D (Idle->Walk->Run)");
                        });
                        ui.add(egui::Slider::new(&mut self.mannequin_speed, 0.0..=5.0).text("Locomotion Speed"));
                        self.mannequin_sm.set_param("Speed", self.mannequin_speed);

                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.small("Upper-Body Layer:");
                            let cur_layer = self.upper_body_layer.clone().unwrap_or_else(|| "None".into());
                            egui::ComboBox::from_id_salt("anim_upper_layer")
                                .selected_text(&cur_layer)
                                .show_ui(ui, |ui| {
                                    if ui.selectable_label(self.upper_body_layer.is_none(), "None").clicked() {
                                        self.upper_body_layer = None;
                                    }
                                    for cname in ["Attack_Slash", "Jump"] {
                                        if ui.selectable_label(self.upper_body_layer.as_deref() == Some(cname), cname).clicked() {
                                            self.upper_body_layer = Some(cname.into());
                                        }
                                    }
                                });
                        });
                        if self.upper_body_layer.is_some() {
                            ui.add(egui::Slider::new(&mut self.upper_body_weight, 0.0..=1.0).text("Layer Blend Weight"));
                        }

                        ui.separator();
                        egui::CollapsingHeader::new("Skeleton Hierarchy & Anim Notifies").default_open(false).show(ui, |ui| {
                            for (idx, b) in self.mannequin_skel.bones.iter().enumerate() {
                                let p_str = b.parent.map(|p| self.mannequin_skel.bones[p].name.as_str()).unwrap_or("Root");
                                ui.small(format!("  [{}] {} (parent: {})", idx, b.name, p_str));
                            }
                            ui.small("Notifies: Walk/Run -> anim.footstep (WASAPI Audio), Attack_Slash -> anim.attack_hit");
                        });
                    });
            self.show_anim_window = open;
        }

        // (Material Editor is now docked as a full-workspace UE5 Document Tab in `editor_tabs.rs`!)

        // 6g. FLOATING LEVELS & PERSISTENCE WINDOW
        let (prs_t, prs_frame) =
            ue5_panels::animate_window_open(ui_ctx, "persistence", self.show_persistence_window);
        if self.show_persistence_window {
            let mut open = self.show_persistence_window;
            egui::Window::new("💾 World Persistence & Level Transitions")
                .frame(prs_frame)
                .open(&mut open)
                .default_size([380.0, 210.0])
                .resizable(true)
                .show(ui_ctx, |ui| {
                    ui.multiply_opacity(prs_t);
                    ui.label(format!(
                        "Current Level: {}",
                        self.ctx.world.read().level_name
                    ));
                    ui.horizontal(|ui| {
                        if ui.button("Mark Selected Collected").clicked() {
                            if let Some(sel) = self.selected_entity.take() {
                                let (lvl, ename) = {
                                    let w = self.ctx.world.read();
                                    (w.level_name.clone(), w.get(sel).map(|e| e.name.clone()))
                                };
                                if let Some(name) = ename {
                                    self.ctx.persistence.write().mark_collected(&lvl, &name);
                                    self.ctx.world.write().despawn(sel);
                                    self.ctx.logger.info(
                                        "Persistence",
                                        format!("Collected & persisted '{}' in '{}'", name, lvl),
                                    );
                                }
                            }
                        }
                        if ui.button("Save Slot (saves/slot1.json)").clicked() {
                            self.ctx
                                .persistence
                                .write()
                                .record_world_state(&self.ctx.world.read());
                            let _ = self
                                .ctx
                                .persistence
                                .read()
                                .save_to_file(Path::new("saves/slot1.json"));
                            self.ctx
                                .logger
                                .info("Persistence", "Saved saves/slot1.json");
                        }
                    });
                    if ui.button("Re-Apply Persistence to Level").clicked() {
                        self.ctx
                            .persistence
                            .read()
                            .apply_to_world(&mut self.ctx.world.write());
                    }
                });
            self.show_persistence_window = open;
        }

        // 6h. FLOATING NAVMESH AI & CHUNK STREAMING WINDOW
        let (nav_t, nav_frame) =
            ue5_panels::animate_window_open(ui_ctx, "navmesh", self.show_navmesh_window);
        if self.show_navmesh_window {
            let mut open = self.show_navmesh_window;
            egui::Window::new("NavMesh A* AI & World Streaming")
                .frame(nav_frame)
                .open(&mut open)
                .default_size([380.0, 220.0])
                .resizable(true)
                .show(ui_ctx, |ui| {
                    ui.multiply_opacity(nav_t);
                    ui.horizontal(|ui| {
                        if ui.button("Bake NavMesh").clicked() {
                            self.nav_grid.bake_from_world(&self.ctx.world.read(), 0.45);
                            self.ctx.logger.info(
                                "NavMesh",
                                "Re-baked 64x64 NavMesh grid from World obstacles",
                            );
                        }
                        if ui.button("Send NPC_Guard_01 to (-4, 0, -4)").clicked() {
                            let start = self
                                .ctx
                                .world
                                .read()
                                .find_by_name("NPC_Guard_01")
                                .map(|e| e.transform.position)
                                .unwrap_or(Vec3::new(4.0, 0.9, 3.0));
                            self.npc_agent.set_destination(
                                start,
                                Vec3::new(-4.0, 0.0, -4.0),
                                &self.nav_grid,
                            );
                            self.ctx.logger.info(
                                "NavMesh",
                                format!(
                                    "Computed A* path ({} waypoints)",
                                    self.npc_agent.path.len()
                                ),
                            );
                        }
                    });
                    ui.separator();
                    ui.strong("PIE Player Control Scheme:");
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut self.player_ctrl.scheme,
                            ControlScheme::ThirdPerson,
                            "Third-Person",
                        );
                        ui.selectable_value(
                            &mut self.player_ctrl.scheme,
                            ControlScheme::FirstPerson,
                            "First-Person",
                        );
                        ui.selectable_value(
                            &mut self.player_ctrl.scheme,
                            ControlScheme::TankSurvivalHorror,
                            "Tank (RE)",
                        );
                    });
                    ui.separator();
                    ui.small(format!(
                        "Active Streamed Chunks: {} | NPC Waypoints Remaining: {}",
                        self.chunk_streamer.loaded_chunks.len(),
                        self.npc_agent
                            .path
                            .len()
                            .saturating_sub(self.npc_agent.current_wp)
                    ));
                });
            self.show_navmesh_window = open;
        }

        // Tiled navigation inspector kept separate from the legacy NavGrid controls above (toggleable from Tools menu).
        let (tnav_t, tnav_frame) = ue5_panels::animate_window_open(
            ui_ctx,
            "tiled_navmesh",
            self.show_tiled_navmesh_window,
        );
        if self.show_tiled_navmesh_window {
            let mut open = self.show_tiled_navmesh_window;
            egui::Window::new("Tiled NavMesh Inspector")
                    .frame(tnav_frame)
                    .open(&mut open)
                    .default_size([390.0, 330.0])
                    .resizable(true)
                    .show(ui_ctx, |ui| {
                        ui.multiply_opacity(tnav_t);
                    let mesh = &self.tiled_nav_mesh;
                    let mut layers: Vec<i16> = mesh.tiles.keys().map(|coord| coord.layer).collect();
                    layers.sort_unstable();
                    layers.dedup();
                    let tile_coords: Vec<_> = mesh.tiles.keys().copied().collect();
                    let selected = self.tiled_nav_selected;
                    let selected_label = selected.map_or_else(
                        || "No tile selected".to_owned(),
                        |c| format!("Tile ({}, {}) · layer {}", c.x, c.z, c.layer),
                    );
                    ui.strong("Incremental tiled runtime");
                    ui.small(format!(
                        "{} tiles · {} dirty · {} layers · revision {}",
                        mesh.tiles.len(), mesh.dirty_tile_count(), layers.len(), mesh.revision()
                    ));
                    ui.small(format!(
                        "Cell {:.2} m · tile {:.1} m · {} area costs · {} off-mesh links",
                        mesh.config.cell_size_m, mesh.config.tile_size_m(),
                        mesh.area_costs.len(), mesh.links.len()
                    ));
                    ui.horizontal(|ui| {
                        ui.label("Tile");
                        egui::ComboBox::from_id_salt("tiled_nav_selected_tile")
                            .selected_text(selected_label)
                            .show_ui(ui, |ui| {
                                for coord in &tile_coords {
                                    ui.selectable_value(
                                        &mut self.tiled_nav_selected,
                                        Some(*coord),
                                        format!("({}, {}) · L{}", coord.x, coord.z, coord.layer),
                                    );
                                }
                            });
                    });
                    if let Some(coord) = self.tiled_nav_selected {
                        let tile_size = self.tiled_nav_mesh.config.tile_size_m();
                        let tile_loaded = self.tiled_nav_mesh.tiles.contains_key(&coord);
                        let tile_dirty = self.tiled_nav_mesh.is_tile_dirty(coord);
                        let tile_path = std::path::PathBuf::from("Content/NavMesh/Tiles").join(
                            format!("tile_{}_{}_{}.rnav.json", coord.layer, coord.x, coord.z),
                        );
                        ui.small(format!(
                            "Selected tile: {}; dirty: {}; dirty tiles in mesh: {}",
                            if tile_loaded { "loaded" } else { "missing" },
                            tile_dirty,
                            self.tiled_nav_mesh.dirty_tile_count()
                        ));
                        ui.small(format!("Asset: {}", tile_path.display()));
                        ui.horizontal(|ui| {
                            if ui.add_enabled(tile_loaded && !tile_dirty, egui::Button::new("Save tile asset")).clicked() {
                                let result = self.tiled_nav_mesh.serialize_tile(coord)
                                    .map_err(|error| error.to_string())
                                    .and_then(|json| std::fs::create_dir_all(tile_path.parent().unwrap_or(std::path::Path::new("Content/NavMesh/Tiles")))
                                        .and_then(|_| std::fs::write(&tile_path, json))
                                        .map_err(|error| error.to_string()));
                                self.tiled_nav_message = match result {
                                    Ok(()) => format!("Saved {}", tile_path.display()),
                                    Err(error) => format!("Tile save failed: {error}"),
                                };
                            }
                            if ui.button("Load tile asset").clicked() {
                                self.tiled_nav_message = match std::fs::read_to_string(&tile_path)
                                    .map_err(|error| error.to_string())
                                    .and_then(|json| self.tiled_nav_mesh.load_tile_asset(&json).map_err(|error| error.to_string())) {
                                        Ok(loaded) => format!("Loaded tile ({}, {}, layer {})", loaded.x, loaded.z, loaded.layer),
                                        Err(error) => format!("Tile load failed: {error}"),
                                    };
                            }
                            if ui.add_enabled(tile_loaded, egui::Button::new("Unload from memory")).clicked() {
                                self.tiled_nav_mesh.unload_tile(coord);
                                self.tiled_nav_message = format!("Unloaded tile ({}, {}, layer {}); asset stays on disk", coord.x, coord.z, coord.layer);
                            }
                        });
                        if !self.tiled_nav_message.is_empty() { ui.small(&self.tiled_nav_message); }
                        ui.horizontal(|ui| {
                            if ui.button("Mark tile dirty").clicked() {
                                self.tiled_nav_mesh.mark_tile_dirty(coord);
                            }
                            if ui.button("Rebuild selected tile").clicked() {
                                let min = Vec3::new(
                                    self.tiled_nav_mesh.config.origin_x + coord.x as f32 * tile_size,
                                    f32::from(coord.layer) * self.tiled_nav_mesh.config.layer_height_m,
                                    self.tiled_nav_mesh.config.origin_z + coord.z as f32 * tile_size,
                                );
                                // Keep the upper bound inside this tile so floor-based region
                                // mapping does not include its positive-edge neighbour.
                                let max = min + Vec3::new(tile_size - 0.001, 0.0, tile_size - 0.001);
                                let world = self.ctx.world.read();
                                let meshes = self.ctx.asset_registry.read();
                                self.tiled_nav_mesh.rebuild_region_from_geometry(&world, &meshes, min, max, coord.layer, 45.0);
                            }
                        });
                    }
                    ui.separator();
                    ui.collapsing("Layers and tile status", |ui| {
                        if layers.is_empty() {
                            ui.label("No tiles loaded; queries outside loaded tiles report a missing-tile failure.");
                        }
                        for layer in &layers {
                            let count = self.tiled_nav_mesh.tiles.keys().filter(|c| c.layer == *layer).count();
                            ui.label(format!("Layer {layer}: {count} loaded tiles"));
                        }
                    });
                    ui.collapsing("Area costs", |ui| {
                        for (area, cost) in &self.tiled_nav_mesh.area_costs {
                            ui.label(format!("Area {area}: traversal multiplier {cost:.2}"));
                        }
                    });
                    ui.collapsing("Off-mesh links", |ui| {
                        if self.tiled_nav_mesh.links.is_empty() {
                            ui.label("No traversal links authored.");
                        }
                        for link in &self.tiled_nav_mesh.links {
                            ui.label(format!(
                                "#{} {:?} · {} · cost {:.2} · {:?} → {:?}{}",
                                link.id,
                                link.kind,
                                if link.enabled { "enabled" } else { "disabled" },
                                link.cost,
                                self.tiled_nav_mesh.config.world_to_cell(link.start).layer,
                                self.tiled_nav_mesh.config.world_to_cell(link.end).layer,
                                if link.bidirectional { " · bidirectional" } else { "" }
                            ));
                        }
                    });
                    ui.separator();
                    ui.small("Tile assets are versioned and can be saved, unloaded and streamed back. Bake rasterizes indexed mesh triangles and carves tagged obstacle AABBs; automatic World Partition streaming is not connected.");
                });
            self.show_tiled_navmesh_window = open;
        }

        let saved_dir_ei = self.current_project.saved_dir();
        if let Some(msg) = crate::enhanced_input_editor::draw_enhanced_input_debugger_window(
            ui_ctx,
            &mut self.show_enhanced_input_debugger,
            &self.ctx,
            &saved_dir_ei,
        ) {
            self.show_toast(msg);
        }

        self.draw_global_modals(ui_ctx);

        // (MetaSound & Blueprint Editors are now docked as full-workspace UE5 Document Tabs in `editor_tabs.rs`!)

        // 6i. FLOATING PHYSICS & FORCES LAB WINDOW
        let (phy_t, phy_frame) =
            ue5_panels::animate_window_open(ui_ctx, "physics_lab", self.show_physics_window);
        if self.show_physics_window {
            let mut open = self.show_physics_window;
            egui::Window::new("Physics & Forces Lab (Rapier3D)")
                .frame(phy_frame)
                .open(&mut open)
                .default_size([400.0, 310.0])
                .resizable(true)
                .show(ui_ctx, |ui| {
                    ui.multiply_opacity(phy_t);
                    ui.horizontal(|ui| {
                        ui.small(format!(
                            "Rigid Bodies: {}  |  Active Joints: {}",
                            self.physics.body_count(),
                            self.physics.joint_count()
                        ));
                    });
                    ui.separator();

                    // Gravity & Time Scale
                    ui.horizontal_wrapped(|ui| {
                        ui.small("Gravity:");
                        if ui.small_button("Earth (-9.81)").clicked() {
                            self.physics.gravity = Vec3::new(0.0, -9.81, 0.0);
                        }
                        if ui.small_button("Moon (-1.62)").clicked() {
                            self.physics.gravity = Vec3::new(0.0, -1.62, 0.0);
                        }
                        if ui.small_button("Zero-G (0)").clicked() {
                            self.physics.gravity = Vec3::ZERO;
                        }
                        if ui.small_button("Heavy (-24)").clicked() {
                            self.physics.gravity = Vec3::new(0.0, -24.0, 0.0);
                        }
                    });
                    ui.add(
                        egui::Slider::new(&mut self.physics.gravity.y, -30.0..=5.0)
                            .text("Gravity Y"),
                    );

                    ui.horizontal(|ui| {
                        ui.add(
                            egui::Slider::new(&mut self.physics.time_scale, 0.1..=2.0)
                                .text("Time Scale"),
                        );
                        if ui.small_button("Slow-Mo").clicked() {
                            self.physics.time_scale = 0.25;
                        }
                        if ui.small_button("1x").clicked() {
                            self.physics.time_scale = 1.0;
                        }
                    });

                    // Water Buoyancy Plane
                    ui.separator();
                    let mut water_on = self.physics.water_level.is_some();
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut water_on, "Water Buoyancy Plane").changed() {
                            self.physics.water_level = if water_on { Some(1.6) } else { None };
                        }
                        if let Some(wy) = &mut self.physics.water_level {
                            ui.add(egui::Slider::new(wy, -1.0..=6.0).text("Water Y"));
                        }
                    });

                    // Interactive Physics Demos
                    ui.separator();
                    ui.small("INTERACTIVE PHYSICS SANDBOX");
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Spawn Crate Tower (3x3)").clicked() {
                            self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                            for row in 0..3 {
                                for col in 0..3 {
                                    let pos = Vec3::new(
                                        -1.1 + col as f32 * 1.1,
                                        0.8 + row as f32 * 1.1,
                                        2.5,
                                    );
                                    let mat_name = if (row + col) % 2 == 0 {
                                        "wood"
                                    } else {
                                        "metal"
                                    };
                                    let id = self.ctx.world.write().spawn(
                                        Entity::new(format!("PhysCrate_{}_{}", row, col))
                                            .with_class("StaticMeshActor")
                                            .with_transform(Transform::from_xyz(
                                                pos.x, pos.y, pos.z,
                                            ))
                                            .with_mesh("cube", mat_name)
                                            .with_tag("Physics"),
                                    );
                                    let shape = ColliderShapeDesc::Box {
                                        half_extents: [0.5, 0.5, 0.5],
                                    };
                                    let desc = self
                                        .ctx
                                        .materials
                                        .read()
                                        .get(mat_name)
                                        .map(|m| {
                                            RigidBodyDesc::from_material(
                                                m,
                                                BodyKind::Dynamic,
                                                shape.clone(),
                                            )
                                        })
                                        .unwrap_or_default();
                                    self.physics.add_body(id, pos, Quat::IDENTITY, &desc);
                                }
                            }
                            self.ctx
                                .logger
                                .info("Physics", "Spawned 3x3 physical crate tower");
                        }
                        let exp_btn =
                            egui::Button::new("Detonate Explosion!").fill(theme::UE5_AXIS_X);
                        if ui.add(exp_btn).clicked() {
                            let n = self.physics.apply_radial_explosion(
                                Vec3::new(0.0, 0.8, 2.5),
                                10.0,
                                140.0,
                                0.85,
                                &self.ctx,
                            );
                            self.camera.shake_intensity = 0.35;
                            self.camera.shake_time = 0.4;
                            self.audio_mixer
                                .play_surface_impact(PhysicalSurfaceType::Rock);
                            self.ctx.logger.info(
                                "Physics",
                                format!("Radial explosion launched {} dynamic bodies!", n),
                            );
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Spawn Pendulum (Spherical Joint)").clicked() {
                            let anchor_pos = Vec3::new(2.5, 5.2, 2.5);
                            let bob_pos = Vec3::new(2.5, 2.6, 2.5);
                            let a_id = self.ctx.world.write().spawn(
                                Entity::new("Pendulum_Anchor")
                                    .with_class("Actor")
                                    .with_transform(Transform {
                                        position: anchor_pos,
                                        scale: Vec3::splat(0.35),
                                        ..Default::default()
                                    })
                                    .with_mesh("cube", "iron"),
                            );
                            let b_id = self.ctx.world.write().spawn(
                                Entity::new("Pendulum_Bob")
                                    .with_class("Actor")
                                    .with_transform(Transform {
                                        position: bob_pos,
                                        scale: Vec3::splat(0.8),
                                        ..Default::default()
                                    })
                                    .with_mesh("sphere", "metal"),
                            );
                            self.physics.add_body(
                                a_id,
                                anchor_pos,
                                Quat::IDENTITY,
                                &RigidBodyDesc {
                                    kind: BodyKind::Static,
                                    shape: ColliderShapeDesc::Box {
                                        half_extents: [0.2, 0.2, 0.2],
                                    },
                                    ..Default::default()
                                },
                            );
                            self.physics.add_body(
                                b_id,
                                bob_pos,
                                Quat::IDENTITY,
                                &RigidBodyDesc {
                                    kind: BodyKind::Dynamic,
                                    shape: ColliderShapeDesc::Sphere { radius: 0.4 },
                                    mass: 12.0,
                                    ..Default::default()
                                },
                            );
                            self.physics.add_joint(
                                a_id,
                                b_id,
                                JointKind::Spherical,
                                Vec3::new(0.0, -2.6, 0.0),
                                Vec3::ZERO,
                            );
                            self.physics.apply_impulse(b_id, Vec3::new(75.0, 0.0, 15.0));
                            self.selected_entity = Some(b_id);
                            self.ctx
                                .logger
                                .info("Physics", "Spawned Spherical Joint Pendulum");
                        }
                        if ui.button("Spawn Bouncy Ball (Rubber)").clicked() {
                            let pos = Vec3::new(0.0, 5.5, 1.5);
                            let id = self.ctx.world.write().spawn(
                                Entity::new("Bouncy_Sphere")
                                    .with_class("Actor")
                                    .with_transform(Transform::from_xyz(pos.x, pos.y, pos.z))
                                    .with_mesh("sphere", "rubber"),
                            );
                            let shape = ColliderShapeDesc::Sphere { radius: 0.5 };
                            let mut desc = self
                                .ctx
                                .materials
                                .read()
                                .get("rubber")
                                .map(|m| {
                                    RigidBodyDesc::from_material(
                                        m,
                                        BodyKind::Dynamic,
                                        shape.clone(),
                                    )
                                })
                                .unwrap_or_default();
                            desc.restitution = 0.92;
                            desc.ccd_enabled = true;
                            self.physics.add_body(id, pos, Quat::IDENTITY, &desc);
                            self.selected_entity = Some(id);
                        }
                    });
                });
            self.show_physics_window = open;
        }
    }

    /// Global modals (Pick Parent Class & Asset Import) that can be triggered from any UE5 tab.
    pub(crate) fn draw_global_modals(&mut self, ui_ctx: &egui::Context) {
        if let Some(created) = class_picker::draw_pick_parent_class_modal(
            ui_ctx,
            &mut self.class_picker,
            &self.ctx,
            &self.blueprints,
        ) {
            if let Some(id) = created.spawned_entity_id {
                self.selected_entity = Some(id);
            }
            if let Some(bp_name) = created.blueprint_created {
                let _ = self.current_project.create_content_folder("Blueprints");
                self.content_folders = self.current_project.list_content_folders();
                self.active_blueprint_name = bp_name.clone();
                self.selected_folder = "Blueprints".into();
                self.open_editor_tab(crate::app::editor_tabs::EditorTab::Blueprint(bp_name));
            }
        }

        if let Some(import_req) = import_dialog::draw_import_dialog(
            ui_ctx,
            &mut self.import_dialog,
            &self.content_folders,
        ) {
            self.execute_import_request(import_req);
        }
    }
}
