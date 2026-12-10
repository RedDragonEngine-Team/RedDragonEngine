//! Central 3D Viewport Overlay: Perspective/Lit/GI/Landscape Pills, 3D Gizmos, Corner Axes, Project Browser & Toast.

use crate::{gizmo, landscape_tools, project_browser, theme, ue5_panels, ui_designer, DraggedAsset, EditorApp, GizmoTool, PlaceActorKind};
use egui::Color32;
use engine_core::world::LightComponent;
use engine_render::view_mode::ViewportMode;
use engine_world::geo_lidar::{import_geojson_city, sample_palermo_geojson, GeoOrigin};
use glam::{Quat, Vec3};

impl EditorApp {
    pub(crate) fn draw_viewport_overlay_and_modals(&mut self, ui_ctx: &egui::Context) {
            // 7. CENTRAL 3D VIEWPORT OPENING + VIEWPORT TAB HEADER + OVERLAY TOOLBARS + 3D GIZMOS + CORNER AXES
            egui::CentralPanel::default()
                .frame(egui::Frame::none())
                .show(ui_ctx, |ui| {
                    let full_rect = ui.max_rect();
                    // Sleek Viewport Panel Tab Header (22px tall, matching OrangeEngine / UE5)
                    let header_h = 22.0;
                    let header_rect = egui::Rect::from_min_size(full_rect.min, egui::vec2(full_rect.width(), header_h));
                    ui.painter().rect_filled(header_rect, 0.0, theme::UE5_BG_DARKEST);
                    ui.painter().line_segment(
                        [
                            egui::pos2(header_rect.left(), header_rect.bottom()),
                            egui::pos2(header_rect.right(), header_rect.bottom()),
                        ],
                        egui::Stroke::new(1.0_f32, theme::UE5_BORDER),
                    );
                    let tab_rect = egui::Rect::from_min_size(header_rect.min + egui::vec2(4.0, 2.0), egui::vec2(84.0, header_h - 2.0));
                    ui.painter().rect_filled(
                        tab_rect,
                        egui::Rounding { nw: 3.0, ne: 3.0, sw: 0.0, se: 0.0 },
                        theme::UE5_PANEL,
                    );
                    ui.painter().text(
                        tab_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Viewport",
                        egui::FontId::proportional(11.5),
                        Color32::from_rgb(232, 234, 238),
                    );

                    let vp_rect = egui::Rect::from_min_max(
                        egui::pos2(full_rect.left(), full_rect.top() + header_h),
                        full_rect.max,
                    );
                    self.viewport_rect_logical = vp_rect;

                    // Floating UE5 Viewport Header Bar (responsive: dynamic threshold for Landscape Sculpt/Foliage tools so pills NEVER overlap!)
                    let single_row_min_w = if self.landscape_state.mode != landscape_tools::LandscapeMode::Off {
                        1380.0
                    } else {
                        1120.0
                    };
                    let compact_two_rows = vp_rect.width() < single_row_min_w;
                    let bar_h = if compact_two_rows { 60.0 } else { 28.0 };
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
                            .fill(Color32::from_rgba_unmultiplied(22, 22, 25, 225))
                            .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(64, 66, 74, 190)))
                            .rounding(egui::Rounding::same(4.0))
                            .inner_margin(egui::Margin::symmetric(7.0, 2.0));

                        let draw_left_pill = |app: &mut EditorApp, ui: &mut egui::Ui| {
                            pill.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    // Perspective icon + label
                                    let (pr, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                                    ui.painter().rect_stroke(pr.shrink(2.0), 2.0, egui::Stroke::new(1.2_f32, theme::UE5_TEXT_MUTED));
                                    ui.painter().line_segment([pr.center_bottom() - egui::vec2(0.0, 2.0), pr.center_top() + egui::vec2(0.0, 2.0)], egui::Stroke::new(1.0_f32, theme::UE5_TEXT_MUTED));
                                    ui.label(egui::RichText::new("Perspective").size(11.5).color(Color32::from_rgb(228, 230, 236)));
                                    ui.separator();
                                    if let Some(r) = app.renderer.as_mut() {
                                        // Lit sphere icon
                                        let (lr, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                                        ui.painter().circle_filled(lr.center(), 5.5, Color32::from_rgb(185, 194, 210));
                                        ui.painter().circle_filled(lr.center() + egui::vec2(-1.8, -1.8), 2.0, Color32::WHITE);
                                        egui::ComboBox::from_id_salt("vp_lit_combo")
                                            .selected_text(r.settings.view_mode.label())
                                            .width(92.0)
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
                                            if app.preview_biome_fog && !app.pie_active {
                                                ui.small("Sun Haze / Fog is controlled by Preview biome fog");
                                            } else {
                                                ui.add(egui::Slider::new(&mut r.settings.fog_density, 0.0..=0.04).text("Sun Haze / Fog"));
                                            }
                                            ui.add(egui::Slider::new(&mut r.settings.sun_intensity, 0.0..=5.0).text("Sun Intensity"));
                                        });
                                    }
                                    ui.menu_button("Show", |ui| {
                                        ui.checkbox(&mut app.show_gizmo, "Transform Gizmos");
                                        ui.checkbox(&mut app.show_hud_overlay, "UMG HUD");
                                    });
                                    if app.landscape_state.mode != landscape_tools::LandscapeMode::Off {
                                        ui.separator();
                                        landscape_tools::draw_landscape_controls(
                                            ui,
                                            &mut app.landscape_state,
                                            &mut app.terrain,
                                            &app.ctx,
                                        );
                                    }
                                });
                            });
                        };

                        let draw_right_pill = |app: &mut EditorApp, ui: &mut egui::Ui| {
                            pill.show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 3.0;
                                    // UE5 Camera Fly Speed selector
                                    ui.menu_button(format!("Cam {:.0}", app.camera_fly_speed), |ui| {
                                        ui.small("Viewport Camera Speed");
                                        for (lbl, spd) in [("1 (Slow)", 4.0), ("2 (Normal)", 10.0), ("4 (Fast)", 22.0), ("8 (Ultra)", 45.0)] {
                                            if ui.selectable_label((app.camera_fly_speed - spd).abs() < 0.5, lbl).clicked() {
                                                app.camera_fly_speed = spd;
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                    // Scale Snap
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
                                    // Rotation Snap
                                    let rot_lbl = if app.rot_snap_deg <= 0.1 {
                                        "R:Off".to_string()
                                    } else {
                                        format!("{:.0}°", app.rot_snap_deg)
                                    };
                                    ui.menu_button(rot_lbl, |ui| {
                                        ui.small("Rotation Snap");
                                        for (lbl, v) in [("Off", 0.0), ("5°", 5.0), ("15°", 15.0), ("30°", 30.0), ("45°", 45.0), ("90°", 90.0)] {
                                            if ui.button(lbl).clicked() { app.rot_snap_deg = v; ui.close_menu(); }
                                        }
                                    });
                                    // Grid Location Snap
                                    let snap_lbl = if app.grid_snap <= 0.001 {
                                        "G:Off".to_string()
                                    } else {
                                        format!("{:.2}m", app.grid_snap)
                                    };
                                    ui.menu_button(snap_lbl, |ui| {
                                        ui.small("Location Grid Snap");
                                        for (lbl, v) in [("Off (Smooth)", 0.0), ("0.10 m", 0.1), ("0.25 m", 0.25), ("0.50 m", 0.5), ("1.00 m", 1.0)] {
                                            if ui.button(lbl).clicked() { app.grid_snap = v; ui.close_menu(); }
                                        }
                                    });
                                    // World / Local Coordinate Space vector icon toggle
                                    let (sp_rect, sp_resp) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), egui::Sense::click());
                                    let is_local = app.gizmo_space == gizmo::GizmoSpace::Local;
                                    ui.painter().rect_filled(
                                        sp_rect,
                                        3.0,
                                        if is_local { theme::UE5_ACCENT } else if sp_resp.hovered() { Color32::from_rgb(52, 56, 64) } else { Color32::from_rgb(38, 40, 46) },
                                    );
                                    let sc = sp_rect.center();
                                    let fg = Color32::WHITE;
                                    if is_local {
                                        ui.painter().rect_stroke(egui::Rect::from_center_size(sc, egui::vec2(10.0, 10.0)), 1.5, egui::Stroke::new(1.4_f32, fg));
                                    } else {
                                        ui.painter().circle_stroke(sc, 5.5, egui::Stroke::new(1.3_f32, fg));
                                        ui.painter().line_segment([sc + egui::vec2(-5.5, 0.0), sc + egui::vec2(5.5, 0.0)], egui::Stroke::new(1.0_f32, fg));
                                        ui.painter().line_segment([sc + egui::vec2(0.0, -5.5), sc + egui::vec2(0.0, 5.5)], egui::Stroke::new(1.0_f32, fg));
                                    }
                                    if sp_resp.on_hover_text(format!("Coordinate Space: {} (Click to Toggle World / Local)", app.gizmo_space.label())).clicked() {
                                        app.gizmo_space = match app.gizmo_space {
                                            gizmo::GizmoSpace::World => gizmo::GizmoSpace::Local,
                                            gizmo::GizmoSpace::Local => gizmo::GizmoSpace::World,
                                        };
                                    }
                                    ui.separator();

                                    // UE5 Vector Icon Buttons: Scale, Rotate, Move, Select (RTL order)
                                    let draw_gizmo_icon_btn = |ui: &mut egui::Ui, tool: GizmoTool, active: bool, tip: &str| -> bool {
                                        let (r, resp) = ui.allocate_exact_size(egui::vec2(22.0, 20.0), egui::Sense::click());
                                        let bg = if active {
                                            theme::UE5_ACCENT
                                        } else if resp.hovered() {
                                            Color32::from_rgb(52, 56, 64)
                                        } else {
                                            Color32::TRANSPARENT
                                        };
                                        ui.painter().rect_filled(r, 3.0, bg);
                                        let c = r.center();
                                        let col = if active { Color32::WHITE } else { Color32::from_rgb(206, 210, 218) };
                                        let st = egui::Stroke::new(1.5_f32, col);
                                        match tool {
                                            GizmoTool::Select => {
                                                let pts = vec![
                                                    egui::pos2(c.x - 4.0, c.y - 6.0),
                                                    egui::pos2(c.x + 4.5, c.y + 1.5),
                                                    egui::pos2(c.x + 0.5, c.y + 2.0),
                                                    egui::pos2(c.x - 1.5, c.y + 6.0),
                                                ];
                                                ui.painter().add(egui::Shape::convex_polygon(pts, col, egui::Stroke::NONE));
                                            }
                                            GizmoTool::Translate => {
                                                ui.painter().line_segment([c + egui::vec2(-6.0, 0.0), c + egui::vec2(6.0, 0.0)], st);
                                                ui.painter().line_segment([c + egui::vec2(0.0, -6.0), c + egui::vec2(0.0, 6.0)], st);
                                                for d in [egui::vec2(6.0, 0.0), egui::vec2(-6.0, 0.0), egui::vec2(0.0, 6.0), egui::vec2(0.0, -6.0)] {
                                                    ui.painter().circle_filled(c + d, 1.8, col);
                                                }
                                            }
                                            GizmoTool::Rotate => {
                                                ui.painter().circle_stroke(c, 5.5, st);
                                                ui.painter().circle_filled(c + egui::vec2(5.5, 0.0), 2.0, col);
                                            }
                                            GizmoTool::Scale => {
                                                ui.painter().rect_stroke(egui::Rect::from_center_size(c + egui::vec2(-2.0, 2.0), egui::vec2(6.5, 6.5)), 1.0, st);
                                                ui.painter().line_segment([c + egui::vec2(0.5, -0.5), c + egui::vec2(5.5, -5.5)], st);
                                                ui.painter().rect_filled(egui::Rect::from_center_size(c + egui::vec2(5.0, -5.0), egui::vec2(3.5, 3.5)), 0.5, col);
                                            }
                                        }
                                        resp.on_hover_text(tip).clicked()
                                    };
                                    if draw_gizmo_icon_btn(ui, GizmoTool::Scale, app.gizmo_tool == GizmoTool::Scale, "Scale Tool (R)") {
                                        app.gizmo_tool = GizmoTool::Scale;
                                    }
                                    if draw_gizmo_icon_btn(ui, GizmoTool::Rotate, app.gizmo_tool == GizmoTool::Rotate, "Rotate Tool (E)") {
                                        app.gizmo_tool = GizmoTool::Rotate;
                                    }
                                    if draw_gizmo_icon_btn(ui, GizmoTool::Translate, app.gizmo_tool == GizmoTool::Translate, "Move / Translate Tool (W)") {
                                        app.gizmo_tool = GizmoTool::Translate;
                                    }
                                    if draw_gizmo_icon_btn(ui, GizmoTool::Select, app.gizmo_tool == GizmoTool::Select, "Select Tool (Q)") {
                                        app.gizmo_tool = GizmoTool::Select;
                                    }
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

                    // UE5 3D Scene Visualizers + UE5 Glowing Orange Selection Outline
                    let painter = ui.painter_at(vp_rect);
                    if !self.pie_active {
                        let world_ro = self.ctx.world.read();
                        let meshes_ro = self.ctx.asset_registry.read();
                        crate::viewport_helpers::draw_ue5_selection_outline(
                            &painter,
                            &self.camera,
                            vp_rect,
                            &world_ro,
                            &meshes_ro,
                            self.selected_entity,
                        );
                        crate::viewport_helpers::draw_ue5_scene_visualizers(
                            &painter,
                            &self.camera,
                            vp_rect,
                            &world_ro,
                            self.selected_entity,
                            #[cfg(feature = "plugin_prerendered_bg")]
                            &self.prerendered_bg,
                        );
                    }

                    // Multi-Axis 3D Transform Gizmo (X/Y/Z + XY/XZ/YZ planes + Center Free)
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

                    // Bottom-left UE5 / OrangeEngine RGB Mini-Axes indicator with X/Y/Z labels
                    let mini_o = egui::pos2(vp_rect.left() + 28.0, vp_rect.bottom() - 26.0);
                    let x_end = mini_o + egui::vec2(20.0, 0.0);
                    let y_end = mini_o + egui::vec2(0.0, -20.0);
                    let z_end = mini_o + egui::vec2(-12.0, 9.0);
                    painter.line_segment([mini_o, x_end], egui::Stroke::new(2.0_f32, theme::UE5_AXIS_X));
                    painter.line_segment([mini_o, y_end], egui::Stroke::new(2.0_f32, theme::UE5_AXIS_Y));
                    painter.line_segment([mini_o, z_end], egui::Stroke::new(2.0_f32, theme::UE5_AXIS_Z));
                    painter.text(x_end + egui::vec2(5.0, 0.0), egui::Align2::LEFT_CENTER, "X", egui::FontId::proportional(9.5), theme::UE5_AXIS_X);
                    painter.text(y_end + egui::vec2(0.0, -5.0), egui::Align2::CENTER_BOTTOM, "Y", egui::FontId::proportional(9.5), theme::UE5_AXIS_Y);
                    painter.text(z_end + egui::vec2(-4.0, 3.0), egui::Align2::RIGHT_TOP, "Z", egui::FontId::proportional(9.5), theme::UE5_AXIS_Z);

                    // Live PIE Combat HUD (Bottom-Right: Player HP Bar + Ammo) — strictly hidden in Survival Horror & Action RPG (which has its own dedicated HUD)!
                    if self.pie_active
                        && !self.horror_weapon_enabled
                        && !self.action_rpg.enabled
                        && self.current_project.template != "SurvivalHorror"
                    {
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
                    // Strictly hidden during Cutscenes and Main Menu / Loading Screen!
                    if self.show_hud_overlay
                        && !self.horror_intro_cutscene.active
                        && !self.horror_main_menu.is_open()
                        && !(self.pie_active && self.action_rpg.enabled)
                    {
                        #[cfg(feature = "plugin_survival_horror")]
                        let handled_horror_inv = self.pie_active && self.horror_weapon_enabled && self.active_widget_name == "WBP_Inventory";
                        #[cfg(not(feature = "plugin_survival_horror"))]
                        let handled_horror_inv = false;
                        #[cfg(feature = "plugin_survival_horror")]
                        if handled_horror_inv {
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
                            let content_dir = self.current_project.content_dir();
                            let (inv_action, play_tick_sfx) = crate::app::remake_inventory_ui::draw_remake_inventory_overlay(
                                ui,
                                vp_rect,
                                &content_dir,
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
                                    self.active_widget_name = "WBP_MainHUD".into();
                                    if self.horror_weapon_enabled {
                                        self.show_hud_overlay = false;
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
                        }
                        if !handled_horror_inv && self.current_project.template != "SurvivalHorror" && !self.horror_weapon_enabled {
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

                    self.character_debug.draw_viewport_3d_overlays(
                        ui.painter(),
                        vp_rect,
                        &self.camera,
                        &self.player_ctrl,
                    );

                    // UE5 Content Browser & Place Actors -> 3D Viewport Drag-and-Drop Visual Feedback & Drop Handler
                    if let Some(dragged) = self.dragged_asset.clone() {
                        if ui_ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                            self.dragged_asset = None;
                        } else if let Some(ptr) = ui_ctx.input(|i| i.pointer.hover_pos()) {
                            let over_vp = vp_rect.contains(ptr);
                            let drop_pos = if over_vp { self.screen_to_surface_drop(ptr) } else { Vec3::ZERO };

                            let (badge, name, col, actor_icon_opt, y_off) = match &dragged {
                                DraggedAsset::Mesh(n) => ("3D", n.as_str(), theme::UE5_ASSET_MESH, None, 0.5_f32),
                                DraggedAsset::Blueprint(n) => ("BP", n.as_str(), theme::UE5_ASSET_BP, None, 0.5_f32),
                                DraggedAsset::Material(n) => ("MAT", n.as_str(), theme::UE5_ASSET_MAT, None, 0.0_f32),
                                DraggedAsset::Prefab(n) => ("PF", n.as_str(), theme::UE5_ASSET_PROP, None, 0.0_f32),
                                DraggedAsset::Particle(n) => ("VFX", n.as_str(), theme::UE5_ASSET_VFX, Some(ue5_panels::ActorIconKind::Niagara), 0.8_f32),
                                DraggedAsset::PlaceActor(k) => {
                                    let (ico, c) = k.icon_and_color();
                                    ("ACTOR", k.label(), c, Some(ico), k.spawn_y_offset())
                                }
                            };

                            if over_vp {
                                painter.rect_stroke(vp_rect.shrink(2.0), 4.0, egui::Stroke::new(2.0_f32, col));
                                // Live 3D Drop Target Reticle on surface + vertical guide + 3D Billboard preview!
                                let spawn_pos = drop_pos + Vec3::Y * y_off;
                                let proj_vp = |p: Vec3| -> Option<egui::Pos2> {
                                    self.camera
                                        .project_to_screen(p, vp_rect.width(), vp_rect.height())
                                        .map(|[x, y]| egui::Pos2::new(vp_rect.left() + x, vp_rect.top() + y))
                                };
                                // Ground/surface target ring
                                let segs = 24;
                                for ring_r in [0.22_f32, 0.48_f32] {
                                    let mut prev = None;
                                    for i in 0..=segs {
                                        let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
                                        let cur = proj_vp(drop_pos + Vec3::new(a.cos() * ring_r, 0.02, a.sin() * ring_r));
                                        if let (Some(p0), Some(p1)) = (prev, cur) {
                                            painter.line_segment(
                                                [p0, p1],
                                                egui::Stroke::new(if ring_r < 0.3 { 2.0_f32 } else { 1.2_f32 }, col),
                                            );
                                        }
                                        prev = cur;
                                    }
                                }
                                if let (Some(p_ground), Some(p_spawn)) = (proj_vp(drop_pos), proj_vp(spawn_pos)) {
                                    if y_off > 0.05 {
                                        painter.line_segment(
                                            [p_ground, p_spawn],
                                            egui::Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 185)),
                                        );
                                    }
                                    // Live 3D Billboard preview medallion at spawn height
                                    if let Some(ico) = actor_icon_opt {
                                        painter.circle_filled(p_spawn, 18.0, Color32::from_rgba_unmultiplied(18, 22, 28, 220));
                                        painter.circle_stroke(p_spawn, 18.0, egui::Stroke::new(1.8_f32, col));
                                        let irec = egui::Rect::from_center_size(p_spawn, egui::vec2(24.0, 24.0));
                                        ue5_panels::paint_actor_vector_icon(&painter, irec, ico, col);
                                    }
                                    painter.text(
                                        p_ground + egui::vec2(0.0, 14.0),
                                        egui::Align2::CENTER_TOP,
                                        format!("({:.1}, {:.1}, {:.1})", spawn_pos.x, spawn_pos.y, spawn_pos.z),
                                        egui::FontId::monospace(10.0),
                                        Color32::from_rgb(236, 240, 248),
                                    );
                                }
                            }

                            egui::Area::new(egui::Id::new("ue5_cb_drag_ghost"))
                                .fixed_pos(ptr + egui::vec2(16.0, 14.0))
                                .order(egui::Order::Tooltip)
                                .interactable(false)
                                .show(ui_ctx, |ui| {
                                    egui::Frame::none()
                                        .fill(Color32::from_rgba_unmultiplied(22, 26, 34, 240))
                                        .stroke(egui::Stroke::new(1.5_f32, col))
                                        .rounding(egui::Rounding::same(5.0))
                                        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                if let Some(ico) = actor_icon_opt {
                                                    let (ir, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                                                    ue5_panels::paint_actor_vector_icon(ui.painter(), ir, ico, col);
                                                } else {
                                                    ui.colored_label(col, format!("[{}]", badge));
                                                }
                                                ui.strong(name);
                                                if over_vp {
                                                    ui.colored_label(theme::UE5_PLAY_GREEN, "· Rilascia in scena");
                                                }
                                            });
                                        });
                                });

                            if !ui_ctx.input(|i| i.pointer.primary_down()) {
                                if over_vp {
                                    let spawn_pos = drop_pos + Vec3::Y * y_off;
                                    match dragged {
                                        DraggedAsset::PlaceActor(kind) => {
                                            let n = self.ctx.world.read().entities.len() + 1;
                                            match kind {
                                                PlaceActorKind::CameraActor => {
                                                    self.spawn_billboard_actor(&format!("CameraActor_{}", n), "CameraActor", spawn_pos, Quat::IDENTITY, Vec3::ONE, "Camera");
                                                }
                                                PlaceActorKind::TriggerVolume => {
                                                    self.spawn_billboard_actor(&format!("TriggerVolume_{}", n), "TriggerVolume", spawn_pos, Quat::IDENTITY, Vec3::splat(2.0), "Trigger");
                                                }
                                                PlaceActorKind::CutsceneActor => {
                                                    let id = self.spawn_billboard_actor(&format!("CutsceneActor_{}", n), "CutsceneActor", spawn_pos, Quat::IDENTITY, Vec3::ONE, "CutsceneActor");
                                                    if let Some(e) = self.ctx.world.write().get_mut(id) {
                                                        e.cutscene = Some(engine_core::world::CutsceneComponent::default());
                                                    }
                                                }
                                                PlaceActorKind::PlayerStart => {
                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                    let id = self.spawn_player_start(drop_pos, Quat::IDENTITY);
                                                    self.selected_entity = Some(id);
                                                }
                                                PlaceActorKind::HorrorSurvivor => {
                                                    let mut w = self.ctx.world.write();
                                                    if let Some(pid) = w.find_by_name("Remy_Player").map(|e| e.id) {
                                                        if let Some(pe) = w.get_mut(pid) {
                                                            pe.transform.position = drop_pos;
                                                            pe.active = true;
                                                        }
                                                        self.selected_entity = Some(pid);
                                                    }
                                                }
                                                PlaceActorKind::ZombieEnemy => {
                                                    if let Some(id) = self.spawn_zombie_enemy_at(drop_pos) {
                                                        self.selected_entity = Some(id);
                                                    }
                                                }
                                                PlaceActorKind::Cube => {
                                                    self.spawn_actor(&format!("SM_Cube_{}", n), "cube", "plastic", spawn_pos, "StaticMesh");
                                                }
                                                PlaceActorKind::Sphere => {
                                                    self.spawn_actor(&format!("SM_Sphere_{}", n), "sphere", "metal", spawn_pos, "StaticMesh");
                                                }
                                                PlaceActorKind::Stairs => {
                                                    self.spawn_actor(&format!("Blockout_Stairs_{}", n), "stairs", "iron", drop_pos, "Blockout");
                                                }
                                                PlaceActorKind::DirectionalLight => {
                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                    let rot = Quat::from_euler(glam::EulerRot::YXZ, 0.6, -0.8, 0.0);
                                                    let id = self.spawn_light_actor(&format!("DirectionalLight_{}", n), spawn_pos, rot, LightComponent::directional());
                                                    self.selected_entity = Some(id);
                                                }
                                                PlaceActorKind::PointLight => {
                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                    let id = self.spawn_light_actor(&format!("PointLight_{}", n), spawn_pos, Quat::IDENTITY, LightComponent::point([1.0, 0.86, 0.65], 3.5, 10.0));
                                                    self.selected_entity = Some(id);
                                                }
                                                PlaceActorKind::SpotLight => {
                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                    let rot = Quat::from_euler(glam::EulerRot::YXZ, 0.0, -0.75, 0.0);
                                                    let id = self.spawn_light_actor(&format!("SpotLight_{}", n), spawn_pos, rot, LightComponent::spot([1.0, 0.94, 0.82], 5.5, 14.0, 20.0, 36.0));
                                                    self.selected_entity = Some(id);
                                                }
                                                PlaceActorKind::RectLight => {
                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                    let rot = Quat::from_euler(glam::EulerRot::YXZ, 0.0, -0.45, 0.0);
                                                    let id = self.spawn_light_actor(&format!("RectLight_{}", n), spawn_pos, rot, LightComponent::rect([0.92, 0.96, 1.0], 3.5, 12.0, 2.5, 1.4));
                                                    self.selected_entity = Some(id);
                                                }
                                                PlaceActorKind::SkyLight => {
                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                    let id = self.spawn_light_actor(&format!("SkyLight_{}", n), spawn_pos, Quat::IDENTITY, LightComponent::sky_light([0.34, 0.54, 0.84], 0.85));
                                                    self.selected_entity = Some(id);
                                                }
                                                PlaceActorKind::NiagaraEmitter => {
                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                    let vname = format!("NS_Emitter_{}", self.niagara.emitters.len() + 1);
                                                    self.spawn_niagara_actor(vname, spawn_pos, None);
                                                }
                                                PlaceActorKind::AmbientSound => {
                                                    self.spawn_billboard_actor(&format!("AmbientSound_{}", n), "AmbientSound", spawn_pos, Quat::IDENTITY, Vec3::ONE, "Audio");
                                                }
                                                PlaceActorKind::EmptyActor => {
                                                    self.spawn_billboard_actor(&format!("Actor_{}", n), "Actor", spawn_pos, Quat::IDENTITY, Vec3::ONE, "Actor");
                                                }
                                                PlaceActorKind::PalermoGeoJson => {
                                                    let _ = import_geojson_city(&sample_palermo_geojson(), GeoOrigin::palermo(), 0.35, &self.ctx);
                                                    self.quests.notify_event("geojson_imported", 1, &self.ctx);
                                                }
                                            }
                                            self.show_toast(format!("✓ Posizionato '{}' in ({:.1}, {:.1}, {:.1})", kind.label(), spawn_pos.x, spawn_pos.y, spawn_pos.z));
                                        }
                                        DraggedAsset::Mesh(mn) => {
                                            self.spawn_actor(&mn, &mn, "metal", spawn_pos, "StaticMeshActor");
                                            self.ctx.logger.info("DragDrop", format!("Placed 3D Mesh '{}' at ({:.1}, {:.1})", mn, drop_pos.x, drop_pos.z));
                                        }
                                        DraggedAsset::Blueprint(bp) => {
                                            if bp == "BP_ZombieEnemy" {
                                                if let Some(zid) = self.spawn_zombie_enemy_at(drop_pos) {
                                                    self.selected_entity = Some(zid);
                                                }
                                            } else {
                                                let n = self.ctx.world.read().entities.len();
                                                let inst = self.ctx.classes.read().instantiate_entity(&bp, format!("{}_{}", bp, n), spawn_pos);
                                                if let Ok(ent) = inst {
                                                    self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                                                    let id = self.ctx.world.write().spawn(ent);
                                                    self.selected_entity = Some(id);
                                                } else {
                                                    self.spawn_billboard_actor(&format!("{}_{}", bp, n), &bp, spawn_pos, Quat::IDENTITY, Vec3::ONE, "Blueprint");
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
                                            self.spawn_niagara_actor(format!("{}_{}", vfx_name, self.niagara.emitters.len() + 1), spawn_pos, None);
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

                    // 7b. ACTION RPG HUD OVERLAY (Active in PIE when project ships Content/Data/abilities.json; disabled in pure Survival Horror for zero-HUD immersion!)
                    let is_pure_horror =
                        self.current_project.template == "SurvivalHorror" || self.horror_weapon_enabled;
                    if self.pie_active
                        && self.action_rpg.enabled
                        && !is_pure_horror
                        && !self.project_browser.open
                    {
                        let (p_pos, p_yaw) = {
                            let w = self.ctx.world.read();
                            w.find_by_tag("Player")
                                .into_iter()
                                .next()
                                .or_else(|| w.find_by_name("Remy_Player"))
                                .map(|e| (e.transform.position, e.transform.rotation.to_euler(glam::EulerRot::YXZ).0))
                                .unwrap_or((Vec3::ZERO, 0.0))
                        };
                        let enemy_hud: Vec<(u64, String, Vec3, f32, f32, bool)> = self
                            .zombie_enemies
                            .iter()
                            .enumerate()
                            .map(|(i, z)| (1000 + i as u64, z.display_name.clone(), z.loco.position, z.hp, z.max_hp, z.alive))
                            .collect();
                        let npc_hud: Vec<(String, Vec3)> = self
                            .ctx
                            .world
                            .read()
                            .find_by_tag("NPC")
                            .into_iter()
                            .map(|e| (e.name.clone(), e.transform.position))
                            .collect();
                        self.action_rpg.draw_hud(
                            ui_ctx,
                            self.viewport_rect_logical,
                            &self.camera,
                            p_pos,
                            p_yaw,
                            self.player_hp,
                            &enemy_hud,
                            &npc_hud,
                        );
                    }

                    // 7b-horror. Pure Survival Horror: ZERO on-screen HUD! Show ONLY Victory / Game Over modals when triggered in PIE.
                    if self.pie_active
                        && is_pure_horror
                        && self.plugins.is_enabled("genre.survival_horror")
                        && !self.project_browser.open
                        && !self.horror_main_menu.is_open()
                        && !self.horror_intro_cutscene.active
                    {
                        // Victory Overlay ("MANSION ESCAPED")
                        let escaped = ui_ctx
                            .data(|d| d.get_temp::<bool>(egui::Id::new("ue5_horror_escaped")).unwrap_or(false));
                        if escaped {
                            egui::Area::new(egui::Id::new("ue5_horror_victory_overlay"))
                                .anchor(egui::Align2::CENTER_CENTER, [0.0, -20.0])
                                .order(egui::Order::Foreground)
                                .show(ui_ctx, |ui| {
                                    egui::Frame::none()
                                        .fill(Color32::from_rgba_unmultiplied(14, 24, 18, 238))
                                        .stroke(egui::Stroke::new(2.0_f32, Color32::from_rgb(92, 214, 128)))
                                        .rounding(egui::Rounding::same(8.0))
                                        .inner_margin(egui::Margin::same(20.0))
                                        .show(ui, |ui| {
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    egui::RichText::new("FUGA DALLA MAGIONE RIUSCITA")
                                                        .size(20.0)
                                                        .strong()
                                                        .color(Color32::from_rgb(122, 236, 148)),
                                                );
                                                ui.add_space(6.0);
                                                ui.label("Hai recuperato la Sword Key e sbloccato l'uscita della Spencer Mansion.");
                                                ui.add_space(12.0);
                                                ui.horizontal(|ui| {
                                                    if ui.button("Continua Esplorazione").clicked() {
                                                        ui_ctx.data_mut(|d| {
                                                            d.insert_temp(egui::Id::new("ue5_horror_escaped"), false);
                                                        });
                                                    }
                                                    if ui.button("Torna all'Editor").clicked() {
                                                        ui_ctx.data_mut(|d| {
                                                            d.insert_temp(egui::Id::new("ue5_horror_escaped"), false);
                                                        });
                                                        self.pie_active = false;
                                                        self.show_hud_overlay = false;
                                                        self.set_pie_mouse_capture(false);
                                                        self.exit_pie_restore_player_start();
                                                    }
                                                });
                                            });
                                        });
                                });
                        }

                        // Game Over Overlay ("YOU DIED")
                        if self.player_hp <= 0.0 {
                            egui::Area::new(egui::Id::new("ue5_horror_gameover_overlay"))
                                .anchor(egui::Align2::CENTER_CENTER, [0.0, -20.0])
                                .order(egui::Order::Foreground)
                                .show(ui_ctx, |ui| {
                                    egui::Frame::none()
                                        .fill(Color32::from_rgba_unmultiplied(28, 10, 10, 240))
                                        .stroke(egui::Stroke::new(2.0_f32, Color32::from_rgb(208, 46, 46)))
                                        .rounding(egui::Rounding::same(8.0))
                                        .inner_margin(egui::Margin::same(22.0))
                                        .show(ui, |ui| {
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    egui::RichText::new("YOU DIED")
                                                        .size(26.0)
                                                        .strong()
                                                        .color(Color32::from_rgb(232, 54, 54)),
                                                );
                                                ui.add_space(8.0);
                                                ui.horizontal(|ui| {
                                                    let reset_hp = if self.action_rpg.enabled {
                                                        self.action_rpg.player_combatant.max_health()
                                                    } else {
                                                        100.0
                                                    };
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                egui::RichText::new("Carica Partita")
                                                                    .strong()
                                                                    .color(Color32::WHITE),
                                                            )
                                                            .fill(Color32::from_rgb(168, 42, 42)),
                                                        )
                                                        .clicked()
                                                    {
                                                        self.player_hp = reset_hp;
                                                        self.horror_main_menu.open_load_from_gameover();
                                                        self.set_pie_mouse_capture(false);
                                                    }
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                egui::RichText::new("Menu Principale")
                                                                    .color(Color32::WHITE),
                                                            )
                                                            .fill(Color32::from_rgb(56, 32, 36)),
                                                        )
                                                        .clicked()
                                                    {
                                                        self.player_hp = reset_hp;
                                                        self.horror_main_menu.open_title();
                                                        self.set_pie_mouse_capture(false);
                                                    }
                                                });
                                            });
                                        });
                                });
                        }
                    }

                    // 7c. EVOCATIVE RESIDENT EVIL MAIN MENU, LOADING SCREEN, TYPEWRITER SAVE/LOAD & OPTIONS OVERLAY
                    #[cfg(feature = "plugin_survival_horror")]
                    if self.horror_main_menu.is_open() && !self.project_browser.open {
                        if self.pie_mouse_captured {
                            self.set_pie_mouse_capture(false);
                        }
                        let start_map = self.resolve_horror_start_map_name();
                        let ink_ribbons = self.count_ink_ribbons();
                        let pname = self.project_name.clone();
                        let dt = ui_ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
                        let content_dir = self.current_project.content_dir();
                        let menu_action = crate::app::horror_main_menu::draw_horror_main_menu(
                            ui_ctx,
                            vp_rect,
                            &content_dir,
                            &mut self.horror_main_menu,
                            self.ui_widgets.get("WBP_MainMenu"),
                            &pname,
                            &start_map,
                            ink_ribbons,
                            dt,
                        );
                        self.handle_horror_menu_action(menu_action);
                    }

                    // 7d. OPENING SURVIVAL HORROR WAKE-UP CUTSCENE (Letterbox + "Dove mi trovo?" + Fade to Black)
                    if self.pie_active && !self.project_browser.open && !self.horror_main_menu.is_open() {
                        let skipped = crate::app::horror_intro_cutscene::draw_horror_intro_cutscene_overlay(
                            ui_ctx,
                            vp_rect,
                            &mut self.horror_intro_cutscene,
                        );
                        if skipped {
                            self.mannequin_sm.current_state = "Idle".into();
                            self.mannequin_sm.current_time = 0.0;
                            self.set_pie_mouse_capture(true);
                        }
                    }

                    // 7e. UE5 ON-SCREEN PRINT STRING DEBUG LOG (Top-Left of Viewport during PIE!)
                    if self.pie_active {
                        let dt_log = ui_ctx.input(|i| i.unstable_dt).clamp(0.001, 0.05);
                        let active_msgs: Vec<(String, [u8; 3], f32)> = {
                            let mut logs = self.screen_debug_logs.lock();
                            for item in logs.iter_mut() {
                                item.2 -= dt_log;
                            }
                            logs.retain(|item| item.2 > 0.0);
                            logs.clone()
                        };
                        if !active_msgs.is_empty() {
                            ui_ctx.request_repaint();
                            egui::Area::new(egui::Id::new("ue5_pie_print_string_overlay"))
                                .fixed_pos(vp_rect.min)
                                .order(egui::Order::Foreground)
                                .interactable(false)
                                .show(ui_ctx, |ui| {
                                    let p = ui.painter_at(vp_rect);
                                    let mut y = vp_rect.top() + 14.0;
                                    let x = vp_rect.left() + 14.0;
                                    let font = egui::FontId::monospace(13.0);
                                    for (msg, rgb, rem) in &active_msgs {
                                        let alpha = ((*rem / 0.45).clamp(0.0, 1.0) * 255.0) as u8;
                                        let shadow_a = ((*rem / 0.45).clamp(0.0, 1.0) * 220.0) as u8;
                                        p.text(
                                            egui::Pos2::new(x + 1.0, y + 1.0),
                                            egui::Align2::LEFT_TOP,
                                            msg,
                                            font.clone(),
                                            Color32::from_rgba_unmultiplied(0, 0, 0, shadow_a),
                                        );
                                        p.text(
                                            egui::Pos2::new(x, y),
                                            egui::Align2::LEFT_TOP,
                                            msg,
                                            font.clone(),
                                            Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], alpha),
                                        );
                                        y += 18.0;
                                    }
                                });
                        }
                    } else {
                        let mut logs = self.screen_debug_logs.lock();
                        if !logs.is_empty() {
                            logs.clear();
                        }
                    }

                    // 8. UE5 STARTUP PROJECT BROWSER MODAL (Create Real Disk Project or Open Saved Project!)
                    if let Some(launch) = project_browser::draw_project_browser(ui_ctx, &mut self.project_browser) {
                        match launch {
                            project_browser::ProjectLaunchAction::Create { project_name, template } => {
                                self.apply_project_template(project_name, template);
                            }
                            project_browser::ProjectLaunchAction::OpenProject(manifest) => {
                                self.load_project(manifest);
                            }
                            project_browser::ProjectLaunchAction::ExitEngine => {
                                self.project_dirty = false;
                                self.confirmed_exit = true;
                            }
                        }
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
