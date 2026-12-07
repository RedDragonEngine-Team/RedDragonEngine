//! Central 3D Viewport Overlay: Perspective/Lit/GI/Landscape Pills, 3D Gizmos, Corner Axes, Project Browser & Toast.

use crate::{gizmo, landscape_tools, project_browser, theme, ui_designer, DraggedAsset, EditorApp, GizmoTool};
use egui::Color32;
use engine_render::particles::ParticleEmitterConfig;
use engine_render::view_mode::ViewportMode;
use glam::Vec3;

impl EditorApp {
    pub(crate) fn draw_viewport_overlay_and_modals(&mut self, ui_ctx: &egui::Context) {
            // 7. CENTRAL 3D VIEWPORT OPENING + FLOATING UE5 PILLS + 3D GIZMOS + CORNER AXES
            egui::CentralPanel::default()
                .frame(egui::Frame::none())
                .show(ui_ctx, |ui| {
                    let vp_rect = ui.max_rect();
                    self.viewport_rect_logical = vp_rect;

                    // Floating UE5 Viewport Header Bar (responsive: dynamic threshold for Landscape Sculpt/Foliage tools so pills NEVER overlap!)
                    let single_row_min_w = if self.landscape_state.mode != landscape_tools::LandscapeMode::Off {
                        1380.0
                    } else {
                        1120.0
                    };
                    let compact_two_rows = vp_rect.width() < single_row_min_w;
                    let bar_h = if compact_two_rows { 62.0 } else { 30.0 };
                    let bar_rect = egui::Rect::from_min_size(
                        vp_rect.min + egui::vec2(8.0, 6.0),
                        egui::vec2((vp_rect.width() - 16.0).max(100.0), bar_h),
                    );
                    self.viewport_bar_rect = bar_rect;
                    let over_floating_win = ui_ctx
                        .layer_id_at(self.mouse_pos)
                        .map(|l| l.order != egui::Order::Background)
                        .unwrap_or(false);
                    self.pointer_in_3d_viewport = vp_rect.contains(self.mouse_pos)
                        && !bar_rect.contains(self.mouse_pos)
                        && !over_floating_win;
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
                        let pill = egui::Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(24, 24, 28, 215))
                            .rounding(egui::Rounding::same(12.0))
                            .inner_margin(egui::Margin::symmetric(8.0, 3.0));

                        let draw_left_pill = |app: &mut EditorApp, ui: &mut egui::Ui| {
                            pill.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.small("Perspective");
                                    ui.separator();
                                    if let Some(r) = app.renderer.as_mut() {
                                        egui::ComboBox::from_id_salt("vp_lit_combo")
                                            .selected_text(r.settings.view_mode.label())
                                            .width(96.0)
                                            .show_ui(ui, |ui| {
                                                for m in ViewportMode::ALL {
                                                    ui.selectable_value(&mut r.settings.view_mode, m, m.label());
                                                }
                                            });
                                        ui.menu_button(format!("GI: {}", r.settings.gi_quality.label()), |ui| {
                                            ui.strong("Dynamic Global Illumination (6-Axis)");
                                            ui.horizontal(|ui| {
                                                for q in engine_render::gi::GiQuality::ALL {
                                                    ui.selectable_value(&mut r.settings.gi_quality, q, q.label());
                                                }
                                            });
                                            ui.separator();
                                            ui.add(egui::Slider::new(&mut r.settings.gi_intensity, 0.0..=2.2).text("GI Intensity"));
                                            ui.add(egui::Slider::new(&mut r.settings.gi_bounce_strength, 0.0..=2.5).text("Color Bounce"));
                                            ui.add(egui::Slider::new(&mut r.settings.gi_ao_strength, 0.0..=1.0).text("Cavity & Sky AO"));
                                            ui.add(egui::Slider::new(&mut r.settings.fog_density, 0.0..=0.04).text("Sun Haze / Fog"));
                                            ui.add(egui::Slider::new(&mut r.settings.sun_intensity, 0.0..=5.0).text("Sun Intensity"));
                                        });
                                    }
                                    ui.menu_button("Show", |ui| {
                                        ui.checkbox(&mut app.show_gizmo, "Transform Gizmos");
                                        ui.checkbox(&mut app.show_hud_overlay, "UMG HUD");
                                    });
                                    ui.separator();
                                    landscape_tools::draw_landscape_controls(
                                        ui,
                                        &mut app.landscape_state,
                                        &mut app.terrain,
                                        &app.ctx,
                                    );
                                });
                            });
                        };

                        let draw_right_pill = |app: &mut EditorApp, ui: &mut egui::Ui| {
                            pill.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.menu_button(format!("Cam {:.0}", app.camera_fly_speed), |ui| {
                                        ui.small("Viewport Camera Speed");
                                        for (lbl, spd) in [("1 (Slow)", 4.0), ("2 (Normal)", 10.0), ("4 (Fast)", 22.0), ("8 (Ultra)", 45.0)] {
                                            if ui.selectable_label((app.camera_fly_speed - spd).abs() < 0.5, lbl).clicked() {
                                                app.camera_fly_speed = spd;
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                    let sc_lbl = if app.scale_snap <= 0.001 {
                                        "S:Off".to_string()
                                    } else {
                                        format!("S:{:.2}", app.scale_snap)
                                    };
                                    ui.menu_button(sc_lbl, |ui| {
                                        ui.small("Scale Snap");
                                        for (lbl, v) in [("Off", 0.0), ("0.10", 0.1), ("0.25", 0.25), ("0.50", 0.5)] {
                                            if ui.button(lbl).clicked() { app.scale_snap = v; ui.close_menu(); }
                                        }
                                    });
                                    let rot_lbl = if app.rot_snap_deg <= 0.1 {
                                        "R:Off".to_string()
                                    } else {
                                        format!("R:{:.0}°", app.rot_snap_deg)
                                    };
                                    ui.menu_button(rot_lbl, |ui| {
                                        ui.small("Rotation Snap");
                                        for (lbl, v) in [("Off", 0.0), ("5°", 5.0), ("15°", 15.0), ("30°", 30.0), ("45°", 45.0), ("90°", 90.0)] {
                                            if ui.button(lbl).clicked() { app.rot_snap_deg = v; ui.close_menu(); }
                                        }
                                    });
                                    let snap_lbl = if app.grid_snap <= 0.001 {
                                        "G:Off".to_string()
                                    } else {
                                        format!("G:{:.2}", app.grid_snap)
                                    };
                                    ui.menu_button(snap_lbl, |ui| {
                                        ui.small("Location Grid Snap");
                                        for (lbl, v) in [("Off (Smooth)", 0.0), ("0.10 m", 0.1), ("0.25 m", 0.25), ("0.50 m", 0.5), ("1.00 m", 1.0)] {
                                            if ui.button(lbl).clicked() { app.grid_snap = v; ui.close_menu(); }
                                        }
                                    });
                                    let space_btn = egui::Button::new(app.gizmo_space.label())
                                        .fill(if app.gizmo_space == gizmo::GizmoSpace::Local {
                                            theme::UE5_ACCENT
                                        } else {
                                            Color32::from_rgb(42, 46, 56)
                                        });
                                    if ui.add(space_btn).on_hover_text("Toggle World / Local Transform Space").clicked() {
                                        app.gizmo_space = match app.gizmo_space {
                                            gizmo::GizmoSpace::World => gizmo::GizmoSpace::Local,
                                            gizmo::GizmoSpace::Local => gizmo::GizmoSpace::World,
                                        };
                                    }
                                    ui.separator();
                                    ui.selectable_value(&mut app.gizmo_tool, GizmoTool::Scale, "Scale");
                                    ui.selectable_value(&mut app.gizmo_tool, GizmoTool::Rotate, "Rot");
                                    ui.selectable_value(&mut app.gizmo_tool, GizmoTool::Translate, "Move");
                                    ui.selectable_value(&mut app.gizmo_tool, GizmoTool::Select, "Sel");
                                });
                            });
                        };

                        if compact_two_rows {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                ui.horizontal(|ui| {
                                    draw_left_pill(self, ui);
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    draw_right_pill(self, ui);
                                });
                            });
                        } else {
                            ui.horizontal(|ui| {
                                draw_left_pill(self, ui);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    draw_right_pill(self, ui);
                                });
                            });
                        }
                    });

                    // Multi-Axis 3D Transform Gizmo (X/Y/Z + XY/XZ/YZ planes + Center Free)
                    let painter = ui.painter_at(vp_rect);
                    if self.show_gizmo && !self.pie_active {
                        if let Some(sel_id) = self.selected_entity {
                            if let Some((pos, rot)) = self.ctx.world.read().get(sel_id).map(|e| (e.transform.position, e.transform.rotation)) {
                                gizmo::draw_gizmo_ex(
                                    &painter,
                                    &self.camera,
                                    pos,
                                    rot,
                                    vp_rect,
                                    self.active_gizmo_handle,
                                    self.gizmo_tool,
                                    self.gizmo_space,
                                );
                            }
                        }
                    }

                    // Bottom-left UE5 RGB Mini-Axes indicator
                    let mini_o = egui::pos2(vp_rect.left() + 26.0, vp_rect.bottom() - 24.0);
                    painter.line_segment([mini_o, mini_o + egui::vec2(18.0, 0.0)], egui::Stroke::new(2.0_f32, theme::UE5_AXIS_X));
                    painter.line_segment([mini_o, mini_o + egui::vec2(0.0, -18.0)], egui::Stroke::new(2.0_f32, theme::UE5_AXIS_Z));
                    painter.line_segment([mini_o, mini_o + egui::vec2(-11.0, 8.0)], egui::Stroke::new(2.0_f32, theme::UE5_AXIS_Y));

                    // Live PIE Combat HUD (Bottom-Right: Player HP Bar + Pistol Ammo)
                    if self.pie_active {
                        let hud_w = 210.0;
                        let hud_h = if self.horror_weapon_enabled { 56.0 } else { 36.0 };
                        let hud_rect = egui::Rect::from_min_size(
                            egui::pos2(vp_rect.right() - hud_w - 14.0, vp_rect.bottom() - hud_h - 14.0),
                            egui::vec2(hud_w, hud_h),
                        );
                        painter.rect_filled(hud_rect, 6.0, Color32::from_rgba_unmultiplied(16, 18, 24, 220));
                        painter.rect_stroke(hud_rect, 6.0, egui::Stroke::new(1.0_f32, Color32::from_rgb(64, 72, 88)));
                        let hp_frac = (self.player_hp / 100.0).clamp(0.0, 1.0);
                        let hp_col = if hp_frac > 0.6 {
                            Color32::from_rgb(64, 206, 112)
                        } else if hp_frac > 0.3 {
                            Color32::from_rgb(236, 182, 48)
                        } else {
                            Color32::from_rgb(224, 58, 66)
                        };
                        let bar_bg = egui::Rect::from_min_size(hud_rect.min + egui::vec2(10.0, 10.0), egui::vec2(hud_w - 20.0, 16.0));
                        painter.rect_filled(bar_bg, 3.0, Color32::from_rgb(36, 40, 48));
                        let bar_fill = egui::Rect::from_min_size(bar_bg.min, egui::vec2(bar_bg.width() * hp_frac, bar_bg.height()));
                        painter.rect_filled(bar_fill, 3.0, hp_col);
                        painter.text(
                            bar_bg.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("HP  {:.0} / 100", self.player_hp),
                            egui::FontId::proportional(11.0),
                            Color32::WHITE,
                        );
                        if self.horror_weapon_enabled {
                            let status_line = if self.horror_pistol_equipped {
                                format!("AMMO: {} | [RMB] Aim [LMB] Fire [Tab/I] Inv", self.horror_ammo)
                            } else {
                                "DISARMATO | [Tab / I] Equipaggia Pistola".into()
                            };
                            painter.text(
                                egui::pos2(hud_rect.left() + 10.0, hud_rect.bottom() - 12.0),
                                egui::Align2::LEFT_CENTER,
                                status_line,
                                egui::FontId::monospace(10.0),
                                Color32::from_rgb(220, 226, 236),
                            );
                        }
                    }

                    // Optional Live UMG HUD Preview inside viewport (executes Widget Blueprint Graph on Button clicks!)
                    if self.show_hud_overlay {
                        if self.horror_weapon_enabled && self.active_widget_name == "WBP_Inventory" {
                            // Sync editable Blueprint Variables (`GreenHerbHeal`, `AutoDefense`) live into REmake Inventory!
                            if let Some(wg) = self.widget_graphs.get("WBP_Inventory") {
                                crate::app::remake_inventory_ui::sync_blueprint_vars_to_remake_inventory(
                                    wg,
                                    &mut self.remake_inventory,
                                );
                            }
                            self.remake_inventory.sync_ammo_from_game(self.horror_ammo);
                            let z_positions: Vec<(Vec3, bool)> = {
                                let w = self.ctx.world.read();
                                self.zombie_enemies
                                    .iter()
                                    .filter_map(|z| w.get(z.entity_id).map(|e| (e.transform.position, z.alive)))
                                    .collect()
                            };
                            let dt_ui = ui_ctx.input(|i| i.unstable_dt).clamp(0.001, 0.05);
                            let (inv_action, play_tick_sfx) = crate::app::remake_inventory_ui::draw_remake_inventory_overlay(
                                ui,
                                vp_rect,
                                &mut self.remake_inventory,
                                self.player_hp,
                                self.player_ctrl.position,
                                self.player_ctrl.yaw,
                                &z_positions,
                                dt_ui,
                            );
                            if play_tick_sfx {
                                let tick = engine_audio::MetaSoundPatch::preset_surface_impact(
                                    engine_core::material::PhysicalSurfaceType::Metal,
                                );
                                let _ = self.audio_mixer.play_patch_pitched(&tick, &std::collections::HashMap::new(), 0.25, 0.25, 2.2);
                            }
                            if let Some(tree) = self.ui_widgets.get_mut("WBP_Inventory") {
                                crate::app::remake_inventory_ui::sync_remake_data_to_widget_tree(
                                    tree,
                                    &self.remake_inventory,
                                    self.player_hp,
                                );
                            }
                            match inv_action {
                                plugin_survival_horror::RemakeInventoryAction::Healed { new_hp, .. } => {
                                    self.player_hp = new_hp;
                                    if let Some(wg) = self.widget_graphs.get_mut("WBP_Inventory") {
                                        wg.execute_event("ui.remake_use", 0.016, &self.ctx);
                                    }
                                    self.show_toast(format!("Vitality restored -> {:.0}% ({})", new_hp, self.remake_inventory.health_status(new_hp).label()));
                                }
                                plugin_survival_horror::RemakeInventoryAction::Reloaded { new_ammo } => {
                                    self.horror_ammo = new_ammo;
                                    if let Some(wg) = self.widget_graphs.get_mut("WBP_Inventory") {
                                        wg.execute_event("ui.remake_combine", 0.016, &self.ctx);
                                    }
                                    self.show_toast(format!("Handgun Reloaded -> {}/15", new_ammo));
                                }
                                plugin_survival_horror::RemakeInventoryAction::WeaponEquipped { is_handgun, ammo } => {
                                    self.horror_pistol_equipped = is_handgun;
                                    if is_handgun {
                                        self.horror_ammo = ammo;
                                    }
                                    {
                                        let mut w = self.ctx.world.write();
                                        if let Some(pid) = w.find_by_name("Remy_Pistol").map(|e| e.id) {
                                            if let Some(pe) = w.get_mut(pid) {
                                                pe.active = is_handgun && self.pie_active;
                                            }
                                        }
                                    }
                                    if let Some(wg) = self.widget_graphs.get_mut("WBP_Inventory") {
                                        wg.execute_event("ui.remake_use", 0.016, &self.ctx);
                                    }
                                }
                                plugin_survival_horror::RemakeInventoryAction::CloseInventory => {
                                    if let Some(wg) = self.widget_graphs.get_mut("WBP_Inventory") {
                                        wg.execute_event("ui.remake_exit", 0.016, &self.ctx);
                                    }
                                    if self.ui_widgets.contains_key("WBP_MainHUD") {
                                        self.active_widget_name = "WBP_MainHUD".into();
                                    }
                                    if self.pie_active {
                                        self.set_pie_mouse_capture(true);
                                    }
                                }
                                plugin_survival_horror::RemakeInventoryAction::SavedGame => {
                                    self.save_current_project();
                                }
                                plugin_survival_horror::RemakeInventoryAction::None => {}
                            }
                        } else {
                            let clicked_hook = if let Some(tree) = self.ui_widgets.get(&self.active_widget_name) {
                                ui_designer::render_ui_tree_overlay(ui, vp_rect, tree, &self.ctx)
                            } else {
                                None
                            };
                            if let Some(hook) = clicked_hook {
                                if let Some(wg) = self.widget_graphs.get_mut(&self.active_widget_name) {
                                    wg.execute_event(&hook, 0.016, &self.ctx);
                                }
                            }
                        }
                    }

                    // UE5 Content Browser -> 3D Viewport Drag-and-Drop Visual Feedback & Drop Handler
                    if let Some(dragged) = self.dragged_asset.clone() {
                        if let Some(ptr) = ui_ctx.input(|i| i.pointer.hover_pos()) {
                            let over_vp = vp_rect.contains(ptr);
                            if over_vp {
                                painter.rect_stroke(vp_rect.shrink(2.0), 4.0, egui::Stroke::new(2.5_f32, theme::UE5_ACCENT));
                            }
                            let (badge, name, col) = match &dragged {
                                DraggedAsset::Mesh(n) => ("3D", n.as_str(), theme::UE5_ASSET_MESH),
                                DraggedAsset::Blueprint(n) => ("BP", n.as_str(), theme::UE5_ASSET_BP),
                                DraggedAsset::Material(n) => ("MAT", n.as_str(), theme::UE5_ASSET_MAT),
                                DraggedAsset::Prefab(n) => ("PF", n.as_str(), theme::UE5_ASSET_PROP),
                                DraggedAsset::Particle(n) => ("VFX", n.as_str(), theme::UE5_ASSET_VFX),
                            };
                            egui::Area::new(egui::Id::new("ue5_cb_drag_ghost"))
                                .fixed_pos(ptr + egui::vec2(14.0, 14.0))
                                .order(egui::Order::Tooltip)
                                .interactable(false)
                                .show(ui_ctx, |ui| {
                                    egui::Frame::none()
                                        .fill(Color32::from_rgba_unmultiplied(24, 28, 36, 235))
                                        .stroke(egui::Stroke::new(1.5_f32, col))
                                        .rounding(egui::Rounding::same(5.0))
                                        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.colored_label(col, format!("[{}]", badge));
                                                ui.strong(name);
                                                if over_vp {
                                                    ui.colored_label(theme::UE5_PLAY_GREEN, "-> Drop in 3D");
                                                }
                                            });
                                        });
                                });

                            if !ui_ctx.input(|i| i.pointer.primary_down()) {
                                if over_vp {
                                    let drop_pos = self.screen_to_ground(ptr);
                                    match dragged {
                                        DraggedAsset::Mesh(mn) => {
                                            self.spawn_actor(&mn, &mn, "metal", drop_pos + Vec3::Y * 0.75, "StaticMeshActor");
                                            self.ctx.logger.info("DragDrop", format!("Placed 3D Mesh '{}' at ({:.1}, {:.1})", mn, drop_pos.x, drop_pos.z));
                                        }
                                        DraggedAsset::Blueprint(bp) => {
                                            if bp == "BP_ZombieEnemy" {
                                                if let Some(zid) = self.spawn_zombie_enemy_at(drop_pos) {
                                                    self.selected_entity = Some(zid);
                                                }
                                            } else {
                                                let n = self.ctx.world.read().entities.len();
                                                let inst = self.ctx.classes.read().instantiate_entity(&bp, format!("{}_{}", bp, n), drop_pos + Vec3::Y * 0.75);
                                                if let Ok(ent) = inst {
                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                    let id = self.ctx.world.write().spawn(ent);
                                                    self.selected_entity = Some(id);
                                                } else {
                                                    self.spawn_actor(&bp, "cube", "plastic", drop_pos + Vec3::Y * 0.75, "Blueprint");
                                                }
                                            }
                                            self.ctx.logger.info("DragDrop", format!("Dropped Blueprint '{}' into Level", bp));
                                        }
                                        DraggedAsset::Prefab(pf_name) => {
                                            if let Some(pf) = self.ctx.prefabs.read().prefabs.get(&pf_name).cloned() {
                                                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                let ids = pf.spawn_into(&mut self.ctx.world.write(), drop_pos);
                                                if let Some(&first) = ids.first() {
                                                    self.selected_entity = Some(first);
                                                }
                                                self.ctx.logger.info("DragDrop", format!("Dropped Prefab '{}' into Level", pf_name));
                                            }
                                        }
                                        DraggedAsset::Particle(vfx_name) => {
                                            self.niagara.add_emitter(ParticleEmitterConfig {
                                                name: format!("{}_{}", vfx_name, self.niagara.emitters.len()),
                                                position: drop_pos + Vec3::Y * 0.6,
                                                ..Default::default()
                                            });
                                            self.ctx.logger.info("DragDrop", format!("Dropped Niagara VFX '{}' into Level", vfx_name));
                                        }
                                        DraggedAsset::Material(mat_name) => {
                                            self.pick_entity_in_viewport(ptr);
                                            if let Some(sel) = self.selected_entity {
                                                if let Some(e) = self.ctx.world.write().get_mut(sel) {
                                                    e.material = Some(mat_name.clone());
                                                    self.ctx.logger.info("DragDrop", format!("Applied Material '{}' to '{}'", mat_name, e.name));
                                                }
                                            }
                                        }
                                    }
                                }
                                self.dragged_asset = None;
                            }
                        } else if !ui_ctx.input(|i| i.pointer.primary_down()) {
                            self.dragged_asset = None;
                        }
                    }

                    // 8. UE5 STARTUP PROJECT BROWSER MODAL (Create Real Disk Project or Open Saved Project!)
                    if let Some(launch) = project_browser::draw_project_browser(ui_ctx, &mut self.project_browser) {
                        match launch {
                            project_browser::ProjectLaunchAction::Create { project_name, template, retro_ps1 } => {
                                self.apply_project_template(project_name, template, retro_ps1);
                            }
                            project_browser::ProjectLaunchAction::OpenProject(manifest) => {
                                self.load_project(manifest);
                            }
                        }
                    }

                    // Ctrl+S shortcut to save active project immediately
                    if ui_ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S)) && !self.project_browser.open {
                        self.save_current_project();
                    }

                    // 9. FLOATING SAVE / LOAD STATUS TOAST BANNER
                    if let Some((msg, at)) = self.status_toast.clone() {
                        if at.elapsed().as_secs_f32() < 3.5 {
                            egui::Area::new(egui::Id::new("ue5_status_toast"))
                                .anchor(egui::Align2::CENTER_TOP, [0.0, 74.0])
                                .order(egui::Order::Tooltip)
                                .interactable(false)
                                .show(ui_ctx, |ui| {
                                    egui::Frame::none()
                                        .fill(Color32::from_rgba_unmultiplied(24, 92, 48, 240))
                                        .stroke(egui::Stroke::new(1.5_f32, theme::UE5_PLAY_GREEN))
                                        .rounding(egui::Rounding::same(6.0))
                                        .inner_margin(egui::Margin::symmetric(14.0, 6.0))
                                        .show(ui, |ui| {
                                            ui.colored_label(Color32::WHITE, egui::RichText::new(msg).strong());
                                        });
                                });
                        } else {
                            self.status_toast = None;
                        }
                    }
                });
    }
}
