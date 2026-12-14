//! Central 3D Viewport Overlay: Perspective/Lit/GI/Landscape Pills, 3D Gizmos, Corner Axes, Project Browser & Toast.

use crate::{
    gizmo, landscape_tools, project_browser, theme, ue5_panels, ui_designer, DraggedAsset,
    EditorApp, GizmoTool, PlaceActorKind,
};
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

                    // ── UE5.6+ FULL-WIDTH DOCKED VIEWPORT TOOLBAR (matching 1.PNG & 2.PNG) ──
                    let has_landscape = self.landscape_state.mode != landscape_tools::LandscapeMode::Off;
                    let bar_h = if has_landscape { 58.0 } else { 30.0 };
                    let bar_rect = egui::Rect::from_min_size(
                        egui::pos2(full_rect.left(), full_rect.top() + header_h),
                        egui::vec2(full_rect.width().max(100.0), bar_h),
                    );
                    let vp_rect = egui::Rect::from_min_max(
                        egui::pos2(full_rect.left(), bar_rect.bottom()),
                        full_rect.max,
                    );
                    self.viewport_rect_logical = vp_rect;
                    self.viewport_bar_rect = bar_rect;

                    // Paint solid UE5.6+ dark toolbar strip + subtle bottom border + top-left active blue corner
                    ui.painter().rect_filled(bar_rect, 0.0, Color32::from_rgb(24, 26, 30));
                    ui.painter().line_segment(
                        [egui::pos2(bar_rect.left(), bar_rect.bottom()), egui::pos2(bar_rect.right(), bar_rect.bottom())],
                        egui::Stroke::new(1.0_f32, Color32::from_rgb(12, 13, 16)),
                    );
                    let tri = vec![
                        bar_rect.min,
                        bar_rect.min + egui::vec2(7.0, 0.0),
                        bar_rect.min + egui::vec2(0.0, 7.0),
                    ];
                    ui.painter().add(egui::Shape::convex_polygon(tri, Color32::from_rgb(38, 152, 255), egui::Stroke::NONE));

                    let over_floating_win = ui_ctx
                        .layer_id_at(self.mouse_pos)
                        .map(|l| l.order != egui::Order::Background)
                        .unwrap_or(false);
                    self.pointer_in_3d_viewport = vp_rect.contains(self.mouse_pos)
                        && !bar_rect.contains(self.mouse_pos)
                        && !over_floating_win;

                    let inner_bar = egui::Rect::from_min_size(
                        bar_rect.min + egui::vec2(8.0, 3.0),
                        egui::vec2((bar_rect.width() - 16.0).max(80.0), 24.0),
                    );

                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_bar), |ui| {
                        let ue_blue = Color32::from_rgb(46, 168, 255);
                        let pill_bg = Color32::from_rgb(42, 45, 52);
                        let pill_hover = Color32::from_rgb(56, 60, 70);
                        let pill_open = Color32::from_rgb(34, 78, 128);
                        let pill_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(58, 62, 72));
                        let icon_idle = Color32::from_rgb(212, 216, 224);

                        #[derive(Clone, Copy)]
                        enum VpPillIcon {
                            None,
                            Camera,
                            CamSpeed,
                            LitSphere,
                            Eye,
                            Gauge,
                            Gear,
                        }

                        // Helper: crisp vector downward chevron `v` (never renders as a missing-glyph box!)
                        let paint_chevron = |p: &egui::Painter, c: egui::Pos2, col: Color32| {
                            let pts = vec![
                                c + egui::vec2(-3.0, -1.4),
                                c + egui::vec2(0.0, 1.8),
                                c + egui::vec2(3.0, -1.4),
                            ];
                            p.add(egui::Shape::line(pts, egui::Stroke::new(1.3_f32, col)));
                        };

                        // Helper: paints crisp UE5.6 vector icons matching 1.PNG
                        let paint_pill_icon = |p: &egui::Painter, r: egui::Rect, kind: VpPillIcon, col: Color32| {
                            let c = r.center();
                            let st = egui::Stroke::new(1.3_f32, col);
                            match kind {
                                VpPillIcon::None => {}
                                VpPillIcon::Camera => {
                                    let body = egui::Rect::from_center_size(c + egui::vec2(-1.8, 0.0), egui::vec2(8.5, 6.4));
                                    p.rect_filled(body, 1.4, col);
                                    let lens = vec![
                                        egui::pos2(body.right() + 0.4, c.y - 1.4),
                                        egui::pos2(body.right() + 3.8, c.y - 3.2),
                                        egui::pos2(body.right() + 3.8, c.y + 3.2),
                                        egui::pos2(body.right() + 0.4, c.y + 1.4),
                                    ];
                                    p.add(egui::Shape::convex_polygon(lens, col, egui::Stroke::NONE));
                                }
                                VpPillIcon::CamSpeed => {
                                    let body = egui::Rect::from_center_size(c + egui::vec2(-1.5, -2.0), egui::vec2(7.0, 4.8));
                                    p.rect_filled(body, 1.2, col);
                                    let lens = vec![
                                        egui::pos2(body.right() + 0.3, body.center().y - 1.1),
                                        egui::pos2(body.right() + 3.0, body.center().y - 2.3),
                                        egui::pos2(body.right() + 3.0, body.center().y + 2.3),
                                        egui::pos2(body.right() + 0.3, body.center().y + 1.1),
                                    ];
                                    p.add(egui::Shape::convex_polygon(lens, col, egui::Stroke::NONE));
                                    // Forward speed arrow underneath
                                    let ay = c.y + 3.6;
                                    p.line_segment([egui::pos2(c.x - 5.2, ay), egui::pos2(c.x + 4.4, ay)], st);
                                    p.line_segment([egui::pos2(c.x + 2.0, ay - 2.2), egui::pos2(c.x + 4.6, ay)], st);
                                    p.line_segment([egui::pos2(c.x + 2.0, ay + 2.2), egui::pos2(c.x + 4.6, ay)], st);
                                }
                                VpPillIcon::LitSphere => {
                                    p.circle_filled(c, 5.6, Color32::from_rgb(92, 98, 110));
                                    p.circle_filled(c + egui::vec2(-1.0, -1.0), 4.1, col);
                                    p.circle_filled(c + egui::vec2(-2.1, -2.1), 1.6, Color32::WHITE);
                                    p.circle_stroke(c, 5.6, egui::Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 110)));
                                }
                                VpPillIcon::Eye => {
                                    ue5_panels::paint_ui_icon(p, r, ue5_panels::UiIconKind::EyeOpen, col);
                                }
                                VpPillIcon::Gauge => {
                                    // Crisp UE5.6 speedometer/gauge icon
                                    let mut arc = Vec::with_capacity(11);
                                    for i in 0..=10 {
                                        let ang = std::f32::consts::PI + (i as f32 / 10.0) * std::f32::consts::PI;
                                        arc.push(c + egui::vec2(ang.cos() * 5.6, ang.sin() * 5.6 + 2.2));
                                    }
                                    p.add(egui::Shape::line(arc, st));
                                    p.circle_filled(c + egui::vec2(0.0, 2.2), 1.5, col);
                                    p.line_segment([c + egui::vec2(0.0, 2.2), c + egui::vec2(3.4, -2.0)], egui::Stroke::new(1.4_f32, ue_blue));
                                }
                                VpPillIcon::Gear => {
                                    p.circle_stroke(c, 3.3, egui::Stroke::new(1.7_f32, col));
                                    for i in 0..8 {
                                        let ang = i as f32 * std::f32::consts::TAU / 8.0;
                                        let p0 = c + egui::vec2(ang.cos() * 3.8, ang.sin() * 3.8);
                                        let p1 = c + egui::vec2(ang.cos() * 5.9, ang.sin() * 5.9);
                                        p.line_segment([p0, p1], egui::Stroke::new(1.7_f32, col));
                                    }
                                }
                            }
                        };

                        // Helper: sleek UE5.6 rounded pill button with vector icon + label + vector chevron + dropdown popup
                        let draw_vp_pill = |ui: &mut egui::Ui,
                                            id_salt: &str,
                                            icon: VpPillIcon,
                                            label: Option<&str>,
                                            tip: &str,
                                            add_contents: &mut dyn FnMut(&mut egui::Ui)| {
                            let popup_id = ui.make_persistent_id(id_salt);
                            let is_open = ui.memory(|m| m.is_popup_open(popup_id));
                            let has_icon = !matches!(icon, VpPillIcon::None);
                            let text_w = label.map(|l| l.chars().count() as f32 * 6.2 + 4.0).unwrap_or(0.0);
                            let w = (if has_icon { 18.0 } else { 4.0 }) + text_w + 14.0;
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::click());
                            let bg = if is_open {
                                pill_open
                            } else if resp.hovered() {
                                pill_hover
                            } else {
                                pill_bg
                            };
                            let p = ui.painter_at(rect);
                            p.rect_filled(rect, egui::Rounding::same(4.0), bg);
                            p.rect_stroke(rect, egui::Rounding::same(4.0), pill_stroke);

                            let mut x = rect.left() + 6.0;
                            if has_icon {
                                let ir = egui::Rect::from_center_size(egui::pos2(x + 6.0, rect.center().y), egui::vec2(14.0, 14.0));
                                paint_pill_icon(&p, ir, icon, if is_open { Color32::WHITE } else { icon_idle });
                                x += 15.0;
                            }
                            if let Some(txt) = label {
                                p.text(
                                    egui::pos2(x, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    txt,
                                    egui::FontId::proportional(10.8),
                                    Color32::from_rgb(232, 236, 244),
                                );
                            }
                            paint_chevron(&p, egui::pos2(rect.right() - 7.5, rect.center().y + 0.5), Color32::from_rgb(168, 174, 186));

                            let resp = resp.on_hover_text(tip);
                            if resp.clicked() {
                                ui.memory_mut(|m| m.toggle_popup(popup_id));
                            }
                            egui::popup_below_widget(
                                ui,
                                popup_id,
                                &resp,
                                egui::PopupCloseBehavior::CloseOnClickOutside,
                                |ui| {
                                    ui.set_min_width(165.0);
                                    add_contents(ui);
                                },
                            );
                        };

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;

                            // ─── LEFT SIDE: Transform Gizmos + Coordinate Space + Snapping (exact 1.PNG order!) ───
                            let draw_gizmo_icon_btn = |ui: &mut egui::Ui, tool: GizmoTool, active: bool, tip: &str| -> bool {
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                                if resp.hovered() {
                                    ui.painter().rect_filled(r, 4.0, Color32::from_rgb(52, 56, 66));
                                }
                                let c = r.center();
                                let col = if active { ue_blue } else { icon_idle };
                                let st = egui::Stroke::new(1.55_f32, col);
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
                                        ui.painter().circle_stroke(c, 5.4, st);
                                        ui.painter().circle_filled(c + egui::vec2(5.4, 0.0), 1.9, col);
                                    }
                                    GizmoTool::Scale => {
                                        ui.painter().rect_stroke(egui::Rect::from_center_size(c + egui::vec2(-2.0, 2.0), egui::vec2(6.5, 6.5)), 1.0, st);
                                        ui.painter().line_segment([c + egui::vec2(0.5, -0.5), c + egui::vec2(5.5, -5.5)], st);
                                        ui.painter().rect_filled(egui::Rect::from_center_size(c + egui::vec2(5.0, -5.0), egui::vec2(3.5, 3.5)), 0.5, col);
                                    }
                                }
                                resp.on_hover_text(tip).clicked()
                            };

                            if draw_gizmo_icon_btn(ui, GizmoTool::Select, self.gizmo_tool == GizmoTool::Select, "Select Tool (Q)") {
                                self.gizmo_tool = GizmoTool::Select;
                            }
                            if draw_gizmo_icon_btn(ui, GizmoTool::Translate, self.gizmo_tool == GizmoTool::Translate, "Move / Translate Tool (W)") {
                                self.gizmo_tool = GizmoTool::Translate;
                            }
                            if draw_gizmo_icon_btn(ui, GizmoTool::Rotate, self.gizmo_tool == GizmoTool::Rotate, "Rotate Tool (E)") {
                                self.gizmo_tool = GizmoTool::Rotate;
                            }
                            if draw_gizmo_icon_btn(ui, GizmoTool::Scale, self.gizmo_tool == GizmoTool::Scale, "Scale Tool (R)") {
                                self.gizmo_tool = GizmoTool::Scale;
                            }

                            ui.separator();

                            // World / Local Coordinate Space vector icon toggle
                            let (sp_rect, sp_resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                            let is_local = self.gizmo_space == gizmo::GizmoSpace::Local;
                            if sp_resp.hovered() {
                                ui.painter().rect_filled(sp_rect, 4.0, Color32::from_rgb(52, 56, 66));
                            }
                            let sc = sp_rect.center();
                            let sp_fg = if is_local { ue_blue } else { icon_idle };
                            if is_local {
                                ui.painter().rect_stroke(egui::Rect::from_center_size(sc, egui::vec2(10.0, 10.0)), 1.5, egui::Stroke::new(1.4_f32, sp_fg));
                            } else {
                                ui.painter().circle_stroke(sc, 5.5, egui::Stroke::new(1.3_f32, sp_fg));
                                ui.painter().line_segment([sc + egui::vec2(-5.5, 0.0), sc + egui::vec2(5.5, 0.0)], egui::Stroke::new(1.0_f32, sp_fg));
                                ui.painter().line_segment([sc + egui::vec2(0.0, -5.5), sc + egui::vec2(0.0, 5.5)], egui::Stroke::new(1.0_f32, sp_fg));
                            }
                            if sp_resp.on_hover_text(format!("Coordinate Space: {} (Toggle World / Local)", self.gizmo_space.label())).clicked() {
                                self.gizmo_space = match self.gizmo_space {
                                    gizmo::GizmoSpace::World => gizmo::GizmoSpace::Local,
                                    gizmo::GizmoSpace::Local => gizmo::GizmoSpace::World,
                                };
                            }

                            ui.separator();

                            // Grid Location Snap (Blue grid icon + crisp pill with vector chevron)
                            let grid_on = self.grid_snap > 0.001;
                            let (gr, gresp) = ui.allocate_exact_size(egui::vec2(18.0, 20.0), egui::Sense::click());
                            let gcol = if grid_on { ue_blue } else { Color32::from_rgb(138, 144, 156) };
                            let gbox = egui::Rect::from_center_size(gr.center(), egui::vec2(11.0, 11.0));
                            ui.painter().rect_stroke(gbox, 1.5, egui::Stroke::new(1.2_f32, gcol));
                            ui.painter().line_segment([egui::pos2(gbox.center().x, gbox.top()), egui::pos2(gbox.center().x, gbox.bottom())], egui::Stroke::new(1.0_f32, gcol));
                            ui.painter().line_segment([egui::pos2(gbox.left(), gbox.center().y), egui::pos2(gbox.right(), gbox.center().y)], egui::Stroke::new(1.0_f32, gcol));
                            if gresp.on_hover_text("Toggle Location Grid Snap").clicked() {
                                self.grid_snap = if grid_on { 0.0 } else { 0.25 };
                            }
                            let snap_lbl = if !grid_on { "Off".to_string() } else { format!("{:.2}", self.grid_snap) };
                            let mut cur_grid = self.grid_snap;
                            draw_vp_pill(ui, "vp_grid_snap_pop", VpPillIcon::None, Some(&snap_lbl), "Location Grid Snap", &mut |ui| {
                                ui.small("Location Grid Snap");
                                ui.separator();
                                for (lbl, v) in [("Off (Smooth)", 0.0), ("0.10 m", 0.1), ("0.25 m", 0.25), ("0.50 m", 0.5), ("1.00 m", 1.0)] {
                                    if ui.selectable_label((cur_grid - v).abs() < 0.001, lbl).clicked() {
                                        cur_grid = v;
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                }
                            });
                            self.grid_snap = cur_grid;

                            // Rotation Snap
                            let rot_on = self.rot_snap_deg > 0.1;
                            let (rr, rresp) = ui.allocate_exact_size(egui::vec2(18.0, 20.0), egui::Sense::click());
                            let rcol = if rot_on { ue_blue } else { Color32::from_rgb(138, 144, 156) };
                            ui.painter().circle_stroke(rr.center(), 5.0, egui::Stroke::new(1.3_f32, rcol));
                            ui.painter().circle_filled(rr.center() + egui::vec2(3.8, -3.2), 1.8, rcol);
                            if rresp.on_hover_text("Toggle Rotation Snap").clicked() {
                                self.rot_snap_deg = if rot_on { 0.0 } else { 5.0 };
                            }
                            let rot_lbl = if !rot_on { "Off".to_string() } else { format!("{:.0}°", self.rot_snap_deg) };
                            let mut cur_rot = self.rot_snap_deg;
                            draw_vp_pill(ui, "vp_rot_snap_pop", VpPillIcon::None, Some(&rot_lbl), "Rotation Snap", &mut |ui| {
                                ui.small("Rotation Snap");
                                ui.separator();
                                for (lbl, v) in [("Off", 0.0), ("5°", 5.0), ("15°", 15.0), ("30°", 30.0), ("45°", 45.0), ("90°", 90.0)] {
                                    if ui.selectable_label((cur_rot - v).abs() < 0.1, lbl).clicked() {
                                        cur_rot = v;
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                }
                            });
                            self.rot_snap_deg = cur_rot;

                            // Scale Snap
                            let sc_on = self.scale_snap > 0.001;
                            let (sr, sresp) = ui.allocate_exact_size(egui::vec2(18.0, 20.0), egui::Sense::click());
                            let scol = if sc_on { ue_blue } else { Color32::from_rgb(138, 144, 156) };
                            ui.painter().rect_stroke(egui::Rect::from_center_size(sr.center(), egui::vec2(10.0, 10.0)), 1.5, egui::Stroke::new(1.3_f32, scol));
                            ui.painter().rect_filled(egui::Rect::from_center_size(sr.center() + egui::vec2(3.5, -3.5), egui::vec2(4.0, 4.0)), 0.5, scol);
                            if sresp.on_hover_text("Toggle Scale Snap").clicked() {
                                self.scale_snap = if sc_on { 0.0 } else { 0.25 };
                            }
                            let sc_lbl = if !sc_on { "Off".to_string() } else { format!("{:.2}", self.scale_snap) };
                            let mut cur_sc = self.scale_snap;
                            draw_vp_pill(ui, "vp_scale_snap_pop", VpPillIcon::None, Some(&sc_lbl), "Scale Snap", &mut |ui| {
                                ui.small("Scale Snap");
                                ui.separator();
                                for (lbl, v) in [("Off", 0.0), ("0.10", 0.1), ("0.25", 0.25), ("0.50", 0.5)] {
                                    if ui.selectable_label((cur_sc - v).abs() < 0.001, lbl).clicked() {
                                        cur_sc = v;
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                }
                            });
                            self.scale_snap = cur_sc;

                            // ─── RIGHT SIDE: Perspective, Cam Speed, Lit, Show (Eye), GI (Gauge), Settings (Gear) ───
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;

                                // 6. Viewport Settings Pill (crisp vector Gear icon + chevron)
                                let mut focus_req = false;
                                let mut reset_cam_req = false;
                                let mut show_gizmo_tmp = self.show_gizmo;
                                let mut show_hud_tmp = self.show_hud_overlay;
                                draw_vp_pill(ui, "vp_settings_pop", VpPillIcon::Gear, None, "Viewport Settings", &mut |ui| {
                                    ui.strong("Viewport Settings");
                                    ui.separator();
                                    if ui.button("Focus Selected (F)").clicked() {
                                        focus_req = true;
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                    if ui.button("Reset Camera Position").clicked() {
                                        reset_cam_req = true;
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                    ui.checkbox(&mut show_gizmo_tmp, "Show Transform Gizmos");
                                    ui.checkbox(&mut show_hud_tmp, "Show UMG HUD Overlay");
                                });
                                self.show_gizmo = show_gizmo_tmp;
                                self.show_hud_overlay = show_hud_tmp;
                                if focus_req {
                                    if let Some(sel) = self.selected_entity {
                                        let w = self.ctx.world.read();
                                        let _ = crate::viewport_helpers::focus_camera_on_entity(&mut self.camera, &w, sel);
                                    }
                                }
                                if reset_cam_req {
                                    self.camera.position = Vec3::new(0.0, 4.0, 9.0);
                                    self.camera.target = Vec3::ZERO;
                                }

                                // 5. GI / Scalability Pill (crisp vector Gauge icon + chevron, matching 1.PNG!)
                                if let Some(r) = self.renderer.as_mut() {
                                    let gi_tip = format!("Dynamic Global Illumination ({})", r.settings.gi_quality.label());
                                    draw_vp_pill(ui, "vp_gi_pop", VpPillIcon::Gauge, None, &gi_tip, &mut |ui| {
                                        ui.strong("Dynamic Global Illumination (6-Axis)");
                                        ui.horizontal(|ui| {
                                            for q in engine_render::gi::GiQuality::ALL {
                                                ui.selectable_value(&mut r.settings.gi_quality, q, q.label());
                                            }
                                        });
                                        ui.separator();
                                        let lights = &r.scene_cache.cached_lights;
                                        if lights.has_any_skylight {
                                            ui.small("La Sky Light della scena controlla l'intensità GI.");
                                        } else {
                                            ui.add(egui::Slider::new(&mut r.settings.gi_intensity, 0.0..=2.2).text("GI Intensity"));
                                        }
                                        ui.add(egui::Slider::new(&mut r.settings.gi_bounce_strength, 0.0..=2.5).text("Color Bounce"));
                                        ui.add(egui::Slider::new(&mut r.settings.gi_ao_strength, 0.0..=1.0).text("Cavity & Sky AO"));
                                        if self.preview_biome_fog && !self.pie_active {
                                            ui.small("Sun Haze / Fog is controlled by Preview biome fog");
                                        } else {
                                            ui.add(egui::Slider::new(&mut r.settings.fog_density, 0.0..=0.04).text("Sun Haze / Fog"));
                                        }
                                        if lights.has_any_directional {
                                            ui.small("La Directional Light della scena controlla l'intensità solare.");
                                        } else {
                                            ui.add(egui::Slider::new(&mut r.settings.sun_intensity, 0.0..=5.0).text("Sun Intensity"));
                                        }
                                    });
                                }

                                // 4. Show Flags Pill (crisp vector Eye icon + chevron, matching 1.PNG!)
                                let mut sg = self.show_gizmo;
                                let mut sh = self.show_hud_overlay;
                                draw_vp_pill(ui, "vp_show_pop", VpPillIcon::Eye, None, "Show Flags", &mut |ui| {
                                    ui.strong("Show Flags");
                                    ui.separator();
                                    ui.checkbox(&mut sg, "Transform Gizmos");
                                    ui.checkbox(&mut sh, "UMG HUD");
                                });
                                self.show_gizmo = sg;
                                self.show_hud_overlay = sh;

                                // 3. Lit / View Mode Pill (crisp shaded 3D Sphere icon + Lit + chevron)
                                if let Some(r) = self.renderer.as_mut() {
                                    let short_mode = match r.settings.view_mode {
                                        ViewportMode::Lit => "Lit",
                                        ViewportMode::Unlit => "Unlit",
                                        ViewportMode::Wireframe => "Wireframe",
                                        _ => r.settings.view_mode.label(),
                                    };
                                    draw_vp_pill(ui, "vp_lit_pop", VpPillIcon::LitSphere, Some(short_mode), "View Mode (Lit / Unlit / Wireframe)", &mut |ui| {
                                        ui.strong("View Mode");
                                        ui.separator();
                                        for m in ViewportMode::ALL {
                                            if ui.selectable_label(r.settings.view_mode == m, m.label()).clicked() {
                                                r.settings.view_mode = m;
                                                ui.memory_mut(|m| m.close_popup());
                                            }
                                        }
                                    });
                                }

                                // 2. Camera Speed Pill (crisp vector Camera+Arrow icon + speed + chevron)
                                let spd_lbl = format!("{:.0}", self.camera_fly_speed);
                                let mut cur_spd = self.camera_fly_speed;
                                draw_vp_pill(ui, "vp_camspeed_pop", VpPillIcon::CamSpeed, Some(&spd_lbl), "Viewport Camera Speed", &mut |ui| {
                                    ui.small("Viewport Camera Speed");
                                    ui.separator();
                                    for (lbl, spd) in [("1 (Slow)", 4.0), ("2 (Normal)", 10.0), ("4 (Fast)", 22.0), ("8 (Ultra)", 45.0)] {
                                        if ui.selectable_label((cur_spd - spd).abs() < 0.5, lbl).clicked() {
                                            cur_spd = spd;
                                            ui.memory_mut(|m| m.close_popup());
                                        }
                                    }
                                });
                                self.camera_fly_speed = cur_spd;

                                // 1. Perspective Pill (crisp vector Video Camera icon + Perspective + chevron)
                                let mut cam_preset: Option<(Vec3, Vec3)> = None;
                                draw_vp_pill(ui, "vp_persp_pop", VpPillIcon::Camera, Some("Perspective"), "Camera View (Perspective / Ortho)", &mut |ui| {
                                    ui.strong("Camera View");
                                    ui.separator();
                                    if ui.button("Perspective (Default)").clicked() {
                                        cam_preset = Some((Vec3::new(0.0, 4.0, 9.0), Vec3::ZERO));
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                    if ui.button("Top (Overhead)").clicked() {
                                        cam_preset = Some((Vec3::new(0.0, 18.0, 0.01), Vec3::ZERO));
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                    if ui.button("Front").clicked() {
                                        cam_preset = Some((Vec3::new(0.0, 2.0, 12.0), Vec3::new(0.0, 2.0, 0.0)));
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                    if ui.button("Side (Right)").clicked() {
                                        cam_preset = Some((Vec3::new(12.0, 2.0, 0.0), Vec3::new(0.0, 2.0, 0.0)));
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                });
                                if let Some((pos, tgt)) = cam_preset {
                                    self.camera.position = pos;
                                    self.camera.target = tgt;
                                }
                            });
                        });
                    });

                    // Optional second strip for Landscape Sculpt/Foliage tools when Landscape Mode is active
                    if has_landscape {
                        let land_bar = egui::Rect::from_min_size(
                            bar_rect.min + egui::vec2(8.0, 31.0),
                            egui::vec2((bar_rect.width() - 16.0).max(80.0), 24.0),
                        );
                        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(land_bar), |ui| {
                            ui.horizontal(|ui| {
                                landscape_tools::draw_landscape_controls(
                                    ui,
                                    &mut self.landscape_state,
                                    &mut self.terrain,
                                    &self.ctx,
                                );
                            });
                        });
                    }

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

                    // 7b. M50 CANONICAL DRAGONUI + UNIFIED GAMEPLAY SESSION OVERLAY (Shared identically with Standalone!)
                    let is_pure_horror =
                        self.current_project.template == "SurvivalHorror" || self.horror_weapon_enabled;
                    if self.pie_active
                        && (self.action_rpg.enabled || self.m50_session.is_some())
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
                                .unwrap_or((self.player_ctrl.position, self.player_ctrl.yaw))
                        };

                        if self.m50_session.is_some() {
                            let raw_dt = ui_ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
                            let dt_pie = if self.playing {
                                raw_dt * self.pie_time_scale.clamp(0.05, 4.0)
                            } else if self.pie_single_step_pending {
                                self.pie_single_step_pending = false;
                                (1.0 / 60.0) * self.pie_time_scale.clamp(0.05, 4.0)
                            } else {
                                0.0
                            };

                            // WS83: Live Hot-Reload polling during PIE with safe rollback on syntax errors
                            {
                                let pdir = self.current_project.project_dir();
                                let mut reload_toasts = Vec::new();
                                if let Some(ref mut sess) = self.m50_session {
                                    for res in self.m50_hot_reload.poll_and_reload(&pdir, sess) {
                                        match res {
                                            Ok(msg) => reload_toasts.push(format!("🔥 {msg}")),
                                            Err(err) => reload_toasts.push(format!("⚠ {err}")),
                                        }
                                    }
                                }
                                if let Some(last_msg) = reload_toasts.pop() {
                                    self.show_toast(last_msg);
                                }
                            }
                            // Bridge edge-triggered gameplay & UI keys into `EngineContext.dragon_input`
                            let (pie_lmb_press, pie_rmb_press) = if self.m50_session.is_some() {
                                (
                                    std::mem::take(&mut self.pie_lmb_attack_queued),
                                    std::mem::take(&mut self.pie_rmb_attack_queued),
                                )
                            } else {
                                (false, false)
                            };
                            {
                                let mut di = self.ctx.dragon_input.write();
                                di.begin_frame();
                                ui_ctx.input(|i| {
                                    let mx = (i.key_down(egui::Key::D) as i32 - i.key_down(egui::Key::A) as i32) as f32;
                                    let mz = (i.key_down(egui::Key::W) as i32 - i.key_down(egui::Key::S) as i32) as f32;
                                    di.set_axis_2d("Move", [mx, mz]);
                                    di.feed_digital_action(
                                        "Attack",
                                        pie_lmb_press || i.key_down(egui::Key::J),
                                        0.12,
                                    );
                                    di.feed_digital_action(
                                        "HeavyAttack",
                                        pie_rmb_press || i.key_down(egui::Key::K),
                                        0.12,
                                    );
                                    di.feed_digital_action(
                                        "Block",
                                        i.key_down(egui::Key::V) || i.modifiers.ctrl,
                                        0.12,
                                    );
                                    for (ekey, act) in [
                                        (egui::Key::E, "Interact"),
                                        (egui::Key::F, "Examine"),
                                        (egui::Key::R, "DrawSheatheWeapon"),
                                        (egui::Key::G, "PlayInstrument"),
                                        (egui::Key::X, "DropWeapon"),
                                        (egui::Key::C, "KickAttack"),
                                        (egui::Key::Z, "Dodge"),
                                        (egui::Key::Num1, "Ability1"),
                                        (egui::Key::Num2, "Ability2"),
                                        (egui::Key::Num3, "Ability3"),
                                        (egui::Key::Num4, "Ability4"),
                                        (egui::Key::I, "Inventory"),
                                        (egui::Key::L, "QuestJournal"),
                                        (egui::Key::M, "Map"),
                                        (egui::Key::Tab, "LockOn"),
                                        (egui::Key::Q, "SwitchTarget"),
                                        (egui::Key::F5, "QuickSave"),
                                        (egui::Key::B, "BandFollow"),
                                        (egui::Key::F9, "QuickLoad"),
                                        (egui::Key::ArrowUp, "ChoiceUp"),
                                        (egui::Key::ArrowDown, "ChoiceDown"),
                                        (egui::Key::Enter, "ChoiceConfirm"),
                                        (egui::Key::Num1, "Choice1"),
                                        (egui::Key::Num2, "Choice2"),
                                        (egui::Key::Num3, "Choice3"),
                                        (egui::Key::Num4, "Choice4"),
                                    ] {
                                        di.feed_digital_action(act, i.key_down(ekey), 0.12);
                                    }
                                });
                            }

                            // Mirror PIE's live 3D skeletal animated enemies & combat state into `UnifiedGameplaySession`
                            let mut newly_defeated = Vec::new();
                            if let Some(ref mut sess) = self.m50_session {
                                sess.player_hp = self.player_hp;
                                sess.player_max_hp = self.action_rpg.progression.max_hp.max(100.0);
                                sess.player_energy = self.action_rpg.progression.energy;
                                sess.player_max_energy = self.action_rpg.progression.max_energy.max(100.0);
                                sess.combo_hits = self.action_rpg.combo.hit_count;
                                for (k, &v) in &self.action_rpg.cooldowns {
                                    sess.ability_cooldowns.insert(k.clone(), v);
                                }
                                if self.action_rpg.cinematic.active
                                    && !self.action_rpg.cinematic.ability_title.is_empty()
                                {
                                    sess.active_ability_banner = Some((
                                        self.action_rpg.cinematic.ability_title.to_uppercase(),
                                        format!("[{}]", self.action_rpg.cinematic.ability_slot),
                                        self.action_rpg.cinematic.remaining_s.max(0.2),
                                    ));
                                }
                                if !self.action_rpg.current_location.district.is_empty() {
                                    sess.district_title = self.action_rpg.current_location.district.clone();
                                }
                                if !self.action_rpg.current_location.street.is_empty() {
                                    sess.street_subtitle = self.action_rpg.current_location.street.clone();
                                }

                                if sess.npcs.active_npcs.is_empty() && !self.zombie_enemies.is_empty() {
                                    let prev_alive: std::collections::HashSet<u64> = sess
                                        .external_enemies
                                        .iter()
                                        .filter(|e| e.alive)
                                        .map(|e| e.id)
                                        .collect();
                                    sess.external_enemies = self
                                        .zombie_enemies
                                        .iter()
                                        .enumerate()
                                        .map(|(i, z)| {
                                            let id = 1000 + i as u64;
                                            let is_boss = z.display_name.to_lowercase().contains("boss")
                                                || z.display_name.to_lowercase().contains("capo")
                                                || z.display_name.to_lowercase().contains("re ");
                                            if prev_alive.contains(&id) && !z.alive {
                                                newly_defeated.push((
                                                    z.display_name.clone(),
                                                    is_boss,
                                                    z.loco.position,
                                                ));
                                            }
                                            engine_gameplay::m50_unified_session::ExternalCombatantMirror {
                                                id,
                                                entity_id: Some(z.entity_id),
                                                name: z.display_name.clone(),
                                                level: if is_boss { 30 } else { 28 },
                                                position: z.loco.position,
                                                hp: z.hp,
                                                max_hp: z.max_hp,
                                                alive: z.alive,
                                                is_boss,
                                            }
                                        })
                                        .collect();
                                    for (ename, is_boss, epos) in newly_defeated {
                                        sess.notify_external_enemy_killed(
                                            &ename,
                                            if is_boss { 180 } else { 50 },
                                            epos,
                                        );
                                    }
                                    // Mirror newly spawned PIE floating combat damage numbers
                                    for fct in &mut self.action_rpg.fct_pool {
                                        if fct.active && fct.age_s <= dt_pie * 1.5 {
                                            if let Ok(num) = fct.text.trim_matches(|c: char| !c.is_ascii_digit()).parse::<f32>() {
                                                sess.record_floating_damage(
                                                    fct.world_pos,
                                                    num,
                                                    matches!(fct.kind, crate::action_rpg_pie::CombatTextKind::Critical),
                                                );
                                            }
                                        }
                                    }
                                }
                            }

                            let (frame_out, ui_blocks, pending_atk_sfx) = {
                                let sess = self.m50_session.as_mut().unwrap();
                                let run_skeletal_combat =
                                    !sess.npcs.active_npcs.is_empty() || self.zombie_enemies.is_empty();
                                let out = sess.tick(
                                    dt_pie,
                                    p_pos,
                                    p_yaw,
                                    &self.camera,
                                    [vp_rect.width(), vp_rect.height()],
                                    &self.ctx,
                                    Some(&mut self.physics),
                                    run_skeletal_combat,
                                );
                                self.player_hp = sess.player_hp;
                                self.action_rpg.progression.energy = sess.player_energy;
                                if let Some(locked_tid) = sess.targeting.hard_locked_target {
                                    self.action_rpg.targeting.locked_target = Some(locked_tid);
                                }
                                self.m50_ui_backend.paint_world_space_projections(
                                    &painter,
                                    vp_rect,
                                    &out.projected_world_ui,
                                    sess.ui.clock_seconds(),
                                );
                                self.m50_ui_backend.render_runtime_overlay(
                                    ui_ctx,
                                    &painter,
                                    vp_rect,
                                    &mut sess.ui,
                                    &self.ctx,
                                    dt_pie,
                                );
                                (out, sess.ui.blocks_gameplay_input(), sess.pending_attack_audio.take())
                            };

                            if ui_blocks && self.pie_mouse_captured {
                                self.set_pie_mouse_capture(false);
                            }
                            if let Some((tp_pos, tp_yaw)) = frame_out.requested_teleport {
                                self.player_ctrl.position = tp_pos;
                                self.player_ctrl.yaw = tp_yaw;
                                self.character_debug.reset_runtime_for_pie(tp_pos);
                            } else if let Some(yaw) = frame_out.requested_player_yaw {
                                self.player_ctrl.yaw = yaw;
                                self.character_debug.motor.yaw_rad = yaw;
                            }
                            for burst in &frame_out.combat_vfx_bursts {
                                let cam_n = (self.camera.position - burst.position).normalize_or_zero();
                                let imp_n = if cam_n.length_squared() > 0.1 {
                                    cam_n
                                } else {
                                    burst.impact_normal
                                };
                                let _ = self.niagara.vfx.spawn_system_at_location(
                                    &burst.preset,
                                    burst.position,
                                    burst.scale.clamp(0.4, 3.0),
                                    "CombatTekkenVfx",
                                    Some(engine_render::niagara::NiagaraUserParams {
                                        intensity: burst.intensity.clamp(0.4, 3.0),
                                        impact_normal: imp_n,
                                        ..Default::default()
                                    }),
                                );
                            }
                            for (preset, pos) in &frame_out.vfx_cues {
                                let cam_n = (self.camera.position - *pos).normalize_or_zero();
                                let _ = self.niagara.vfx.spawn_system_at_location(
                                    preset,
                                    *pos,
                                    1.0,
                                    "CombatVfxCue",
                                    (cam_n.length_squared() > 0.1).then(|| engine_render::niagara::NiagaraUserParams {
                                        impact_normal: cam_n,
                                        ..Default::default()
                                    }),
                                );
                            }
                            if !frame_out.combat_vfx_bursts.is_empty() || !frame_out.vfx_cues.is_empty() {
                                // Emit frame-0 burst particles immediately without 1-frame PIE lag
                                self.niagara.update_with_camera(0.001, self.camera.position);
                            }
                            if frame_out.hitstop_s > 0.0 {
                                self.action_rpg.melee.hitstop_remaining_s =
                                    self.action_rpg.melee.hitstop_remaining_s.max(frame_out.hitstop_s);
                            }
                            if frame_out.camera_shake > 0.0 {
                                self.camera.shake_intensity =
                                    self.camera.shake_intensity.max(frame_out.camera_shake);
                            }
                            if frame_out.player_impulse_vel.length_squared() > 1e-4 {
                                // Resolved cleanly via Rapier capsule sweep inside pie_loop::step_pie_and_simulation
                                self.player_ctrl.external_velocity += frame_out.player_impulse_vel;
                            }
                            if frame_out.player_separation_delta.length_squared() > 1e-6 {
                                let sep = frame_out.player_separation_delta;
                                if self.physics.metrics().total_colliders > 0 {
                                    let player_eid = self.ctx.world.read().find_by_name("Remy_Player").map(|e| e.id);
                                    let res = self.physics.move_character_capsule_stateful(
                                        self.character_debug.motor.position,
                                        sep,
                                        0.34,
                                        1.78,
                                        0.40,
                                        46.0,
                                        self.player_ctrl.grounded,
                                        dt_pie.max(1.0 / 120.0),
                                        player_eid,
                                    );
                                    self.character_debug.motor.position = res.position;
                                    self.player_ctrl.position = res.position;
                                } else {
                                    self.player_ctrl.position += sep;
                                    self.character_debug.motor.position += sep;
                                }
                            }
                            let mut pie_audio_iter = pending_atk_sfx.into_iter().chain(frame_out.audio_cues.iter().cloned());
                            for cue in &mut pie_audio_iter {
                                let (patch, pitch) = if cue.contains("parry") {
                                    (engine_audio::MetaSoundPatch::preset_surface_impact(engine_core::material::PhysicalSurfaceType::Metal), 1.55)
                                } else if cue.contains("block") {
                                    (engine_audio::MetaSoundPatch::preset_surface_impact(engine_core::material::PhysicalSurfaceType::Metal), 1.15)
                                } else if cue.contains("heavy") || cue.contains("wall_slam") || cue.contains("knockdown") || cue.contains("scream") || cue.contains("growl") {
                                    (engine_audio::MetaSoundPatch::preset_explosion(), 1.60)
                                } else if cue.contains("guitar") {
                                    (engine_audio::MetaSoundPatch::preset_surface_impact(engine_core::material::PhysicalSurfaceType::Metal), 0.92)
                                } else if cue.contains("kick") || cue.contains("dodge") {
                                    (engine_audio::MetaSoundPatch::preset_surface_impact(engine_core::material::PhysicalSurfaceType::Wood), 1.25)
                                } else {
                                    (engine_audio::MetaSoundPatch::preset_surface_impact(engine_core::material::PhysicalSurfaceType::Wood), 1.05)
                                };
                                let _ = self.audio_mixer.play_patch_pitched(&patch, &std::collections::HashMap::new(), 0.45, 0.45, pitch);
                            }
                        } else {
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
