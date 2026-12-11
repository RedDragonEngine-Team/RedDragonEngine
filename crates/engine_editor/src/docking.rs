//! Unreal Engine 5-Style Dynamic Window Docking, Left/Right Auto-Hide Sidebars & Drag-to-Dock Overlay.
//!
//! Features:
//! - Any core panel (`PlaceActors`, `Outliner`, `Details`, `ContentBrowser`) can live in:
//!   `Left`, `Right`, `Bottom`, `LeftSidebar`, `RightSidebar`, `Floating`, or Native OS Window.
//! - Dragging a docked panel's tab header detaches it smoothly into a Floating Window.
//! - Dragging a Floating Window near screen edges lights up glowing UE5 Blue Drop Zones
//!   (`Dock Left`, `Left Sidebar`, `Dock Right`, `Right Sidebar`, `Dock Bottom`) and snaps on release.
//! - Left & Right 28px vertical UE5 Sidebars host pinned tabs that slide out as overlay drawers.
//! - Interactive draggable horizontal splitters between stacked docked panels (e.g. Outliner / Details).

use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Ui, Vec2};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DockZone {
    Left,
    Right,
    Bottom,
    LeftSidebar,
    RightSidebar,
    Floating,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DockPanelId {
    PlaceActors,
    Outliner,
    Details,
    ContentBrowser,
}

impl DockPanelId {
    pub fn label(self) -> &'static str {
        match self {
            Self::PlaceActors => "Place Actors",
            Self::Outliner => "Outliner",
            Self::Details => "Details",
            Self::ContentBrowser => "Content Browser",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            Self::PlaceActors => "ACT",
            Self::Outliner => "OUT",
            Self::Details => "DET",
            Self::ContentBrowser => "CB",
        }
    }

    pub fn accent(self) -> Color32 {
        match self {
            Self::PlaceActors => Color32::from_rgb(86, 178, 255),
            Self::Outliner => Color32::from_rgb(240, 198, 92),
            Self::Details => Color32::from_rgb(122, 214, 148),
            Self::ContentBrowser => theme::UE5_FOLDER_GOLD,
        }
    }

    pub fn default_zone(self) -> DockZone {
        match self {
            Self::PlaceActors => DockZone::Left,
            Self::Outliner => DockZone::Right,
            Self::Details => DockZone::Right,
            Self::ContentBrowser => DockZone::Bottom,
        }
    }

    pub fn default_sidebar(self) -> DockZone {
        match self {
            Self::PlaceActors | Self::ContentBrowser => DockZone::LeftSidebar,
            Self::Outliner | Self::Details => DockZone::RightSidebar,
        }
    }

    pub const ALL: [DockPanelId; 4] = [
        Self::PlaceActors,
        Self::Outliner,
        Self::Details,
        Self::ContentBrowser,
    ];
}

#[derive(Debug, Clone)]
pub struct DockLayoutState {
    pub zones: HashMap<DockPanelId, DockZone>,
    pub active_left_drawer: Option<DockPanelId>,
    pub active_right_drawer: Option<DockPanelId>,
    pub left_split_ratio: f32,
    pub right_split_ratio: f32,
    pub dragging_panel: Option<DockPanelId>,
}

impl Default for DockLayoutState {
    fn default() -> Self {
        let mut zones = HashMap::new();
        for p in DockPanelId::ALL {
            zones.insert(p, p.default_zone());
        }
        Self {
            zones,
            active_left_drawer: None,
            active_right_drawer: None,
            left_split_ratio: 0.50,
            right_split_ratio: 0.42,
            dragging_panel: None,
        }
    }
}

impl DockLayoutState {
    pub fn zone(&self, panel: DockPanelId) -> DockZone {
        self.zones
            .get(&panel)
            .copied()
            .unwrap_or_else(|| panel.default_zone())
    }

    pub fn set_zone(&mut self, panel: DockPanelId, zone: DockZone) {
        self.zones.insert(panel, zone);
        if self.active_left_drawer == Some(panel) && zone != DockZone::LeftSidebar {
            self.active_left_drawer = None;
        }
        if self.active_right_drawer == Some(panel) && zone != DockZone::RightSidebar {
            self.active_right_drawer = None;
        }
    }

    pub fn toggle_sidebar(&mut self, panel: DockPanelId) {
        let cur = self.zone(panel);
        if matches!(cur, DockZone::LeftSidebar | DockZone::RightSidebar) {
            self.set_zone(panel, panel.default_zone());
        } else {
            let sb = panel.default_sidebar();
            self.set_zone(panel, sb);
            match sb {
                DockZone::LeftSidebar => self.active_left_drawer = None,
                DockZone::RightSidebar => self.active_right_drawer = None,
                _ => {}
            }
        }
    }

    #[allow(dead_code)]
    pub fn panels_in(&self, zone: DockZone) -> Vec<DockPanelId> {
        DockPanelId::ALL
            .into_iter()
            .filter(|&p| self.zone(p) == zone)
            .collect()
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct DockTabAction {
    pub pop_out_os: bool,
    pub hide_panel: bool,
    pub new_zone: Option<DockZone>,
    pub toggle_sidebar: bool,
    pub start_drag: bool,
}

/// Draws a sleek UE5-style Dockable Panel Tab Header with:
/// - Drag grip (`⋮⋮`) supporting Drag-to-Detach / Drag-to-Dock
/// - Right-click UE5 docking menu (`Dock Left`, `Dock Right`, `Pin to Left/Right Sidebar`, `Float`, `Pop Out OS`, `Close`)
/// - Quick action buttons: `Pin` (Sidebar), `Float/Dock`, `OS`, `×`.
pub fn draw_ue5_dock_tab_header(
    ui: &mut Ui,
    panel: DockPanelId,
    title_override: Option<&str>,
    cur_zone: DockZone,
) -> DockTabAction {
    let mut act = DockTabAction::default();
    let title = title_override.unwrap_or_else(|| panel.label());
    let is_sidebar = matches!(cur_zone, DockZone::LeftSidebar | DockZone::RightSidebar);
    let is_floating = cur_zone == DockZone::Floating;

    let hdr_resp = egui::Frame::none()
        .fill(theme::UE5_BG_DARKEST)
        .inner_margin(egui::Margin::symmetric(6.0, 4.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                // Drag handle grip + panel title (interactive click & drag to detach/dock!)
                let grip_w = (ui.available_width() - 108.0).max(52.0);
                let (grip_rect, grip_resp) =
                    ui.allocate_exact_size(Vec2::new(grip_w, 18.0), Sense::click_and_drag());

                // Subtle UE5 top accent stripe on active tab
                let accent_bar = Rect::from_min_size(
                    Pos2::new(grip_rect.left() - 4.0, grip_rect.top() - 3.0),
                    Vec2::new(grip_rect.width() + 4.0, 2.0),
                );
                ui.painter().rect_filled(accent_bar, 1.0, panel.accent());

                let grip_col = if grip_resp.hovered() || grip_resp.dragged() {
                    Color32::from_rgb(200, 210, 228)
                } else {
                    Color32::from_rgb(105, 112, 126)
                };
                // Paint 2x3 crisp vector grip dots (never renders a missing-glyph `□` tofu box!)
                let gx0 = grip_rect.left() + 3.0;
                let gy0 = grip_rect.center().y - 4.0;
                for row in 0..3 {
                    for col in 0..2 {
                        ui.painter().circle_filled(
                            Pos2::new(gx0 + col as f32 * 4.0, gy0 + row as f32 * 4.0),
                            1.15,
                            grip_col,
                        );
                    }
                }
                ui.painter().text(
                    grip_rect.left_center() + Vec2::new(14.0, 0.0),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional(12.0),
                    Color32::from_rgb(234, 238, 246),
                );

                if grip_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if grip_resp.drag_started()
                    || (grip_resp.dragged() && grip_resp.drag_delta().length() > 1.5)
                {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    act.start_drag = true;
                }
                grip_resp
                    .on_hover_text(
                        "Trascina per staccare/agganciare • Click destro per opzioni Dock/Sidebar",
                    )
                    .context_menu(|ui| {
                        ui.label(egui::RichText::new(format!("⚓ {}", title)).strong());
                        ui.separator();
                        if ui.button("⬅ Aggancia a Sinistra (Dock Left)").clicked() {
                            act.new_zone = Some(DockZone::Left);
                            ui.close_menu();
                        }
                        if ui.button("➡ Aggancia a Destra (Dock Right)").clicked() {
                            act.new_zone = Some(DockZone::Right);
                            ui.close_menu();
                        }
                        if panel == DockPanelId::ContentBrowser {
                            if ui.button("⬇ Aggancia in Basso (Dock Bottom)").clicked() {
                                act.new_zone = Some(DockZone::Bottom);
                                ui.close_menu();
                            }
                        }
                        ui.separator();
                        if ui.button("📌 Sposta nella Sidebar Sinistra").clicked() {
                            act.new_zone = Some(DockZone::LeftSidebar);
                            ui.close_menu();
                        }
                        if ui.button("📌 Sposta nella Sidebar Destra").clicked() {
                            act.new_zone = Some(DockZone::RightSidebar);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("🗗 Stacca come Finestra Mobile (Float)").clicked() {
                            act.new_zone = Some(DockZone::Floating);
                            ui.close_menu();
                        }
                        if ui.button("🗖 Apri in Finestra OS Separata").clicked() {
                            act.pop_out_os = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui
                            .button(
                                egui::RichText::new("✕ Nascondi Pannello")
                                    .color(Color32::from_rgb(235, 96, 96)),
                            )
                            .clicked()
                        {
                            act.hide_panel = true;
                            ui.close_menu();
                        }
                    });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("×")
                                    .size(12.0)
                                    .color(theme::UE5_TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Nascondi pannello")
                        .clicked()
                    {
                        act.hide_panel = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("OS")
                                    .size(9.5)
                                    .color(theme::UE5_TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("Stacca in finestra nativa Windows OS")
                        .clicked()
                    {
                        act.pop_out_os = true;
                    }
                    let float_lbl = if is_floating { "Dock" } else { "Float" };
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new(float_lbl).size(9.5).color(
                                if is_floating {
                                    theme::UE5_ACCENT
                                } else {
                                    theme::UE5_TEXT_MUTED
                                },
                            ))
                            .frame(false),
                        )
                        .on_hover_text(if is_floating {
                            "Riaggancia nel layout"
                        } else {
                            "Stacca come finestra mobile"
                        })
                        .clicked()
                    {
                        act.new_zone = Some(if is_floating {
                            panel.default_zone()
                        } else {
                            DockZone::Floating
                        });
                    }
                    let pin_lbl = if is_sidebar { "Restore" } else { "Pin" };
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new(pin_lbl).size(9.5).color(
                                if is_sidebar {
                                    theme::UE5_ACCENT
                                } else {
                                    theme::UE5_TEXT_MUTED
                                },
                            ))
                            .frame(false),
                        )
                        .on_hover_text(if is_sidebar {
                            "Ripristina dalla Sidebar nel layout fisso"
                        } else {
                            "Comprimi nella Sidebar laterale (auto-hide UE5)"
                        })
                        .clicked()
                    {
                        act.toggle_sidebar = true;
                    }
                });
            });
        });
    let _ = hdr_resp;
    ui.add_space(2.0);
    act
}

/// Interactive draggable horizontal splitter bar between two vertically stacked docked panels.
pub fn draw_draggable_h_splitter(ui: &mut Ui, id_salt: &str, ratio: &mut f32, total_h: f32) {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 6.0), Sense::click_and_drag());
    let hovered = resp.hovered() || resp.dragged();
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if resp.dragged() && total_h > 120.0 {
        *ratio = (*ratio + resp.drag_delta().y / total_h).clamp(0.18, 0.82);
    }
    let col = if hovered {
        theme::UE5_ACCENT
    } else {
        theme::UE5_BG_DARKEST
    };
    ui.painter().rect_filled(rect, 0.0, col);
    // Subtle UE5 center grip dots
    let c = rect.center();
    let dot_col = if hovered {
        Color32::WHITE
    } else {
        Color32::from_rgb(95, 102, 116)
    };
    for dx in [-10.0_f32, 0.0, 10.0] {
        ui.painter()
            .circle_filled(Pos2::new(c.x + dx, c.y), 1.3, dot_col);
    }
    let _ = id_salt;
}

/// Renders a sleek UE5 28px vertical Sidebar rail along the Left or Right edge for pinned tabs.
/// Clicking a tab slides out (or closes) that panel's overlay drawer; right-clicking lets you restore/float it.
pub fn draw_ue5_sidebar_rail(
    ui_ctx: &egui::Context,
    is_left: bool,
    pinned: &[DockPanelId],
    active_drawer: &mut Option<DockPanelId>,
    dock_layout: &mut DockLayoutState,
) {
    if pinned.is_empty() {
        return;
    }
    let id = if is_left {
        "ue5_left_sidebar_rail"
    } else {
        "ue5_right_sidebar_rail"
    };
    let panel = if is_left {
        egui::SidePanel::left(id)
    } else {
        egui::SidePanel::right(id)
    };
    panel
        .exact_width(28.0)
        .resizable(false)
        .frame(
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                .inner_margin(egui::Margin::symmetric(2.0, 6.0)),
        )
        .show(ui_ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                for &pid in pinned {
                    let is_open = *active_drawer == Some(pid);
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(22.0, 74.0), Sense::click());
                    let bg = if is_open {
                        Color32::from_rgb(36, 62, 104)
                    } else if resp.hovered() {
                        Color32::from_rgb(44, 48, 58)
                    } else {
                        Color32::from_rgb(26, 29, 36)
                    };
                    ui.painter().rect_filled(rect, Rounding::same(4.0), bg);
                    ui.painter().rect_stroke(
                        rect,
                        Rounding::same(4.0),
                        Stroke::new(
                            1.0_f32,
                            if is_open {
                                theme::UE5_ACCENT
                            } else {
                                theme::UE5_BORDER
                            },
                        ),
                    );
                    // Side accent indicator stripe
                    let stripe_x = if is_left {
                        rect.left() + 1.0
                    } else {
                        rect.right() - 3.0
                    };
                    ui.painter().rect_filled(
                        Rect::from_min_size(
                            Pos2::new(stripe_x, rect.top() + 5.0),
                            Vec2::new(2.0, rect.height() - 10.0),
                        ),
                        1.0,
                        pid.accent(),
                    );
                    // Stacked vertical letters for crisp readability without font rotation issues
                    let tag = pid.short_tag();
                    let chars: Vec<char> = tag.chars().collect();
                    let step = 13.0_f32;
                    let start_y =
                        rect.center().y - (chars.len().saturating_sub(1) as f32 * step) * 0.5;
                    for (idx, ch) in chars.iter().enumerate() {
                        ui.painter().text(
                            Pos2::new(
                                rect.center().x + if is_left { 1.0 } else { -1.0 },
                                start_y + idx as f32 * step,
                            ),
                            Align2::CENTER_CENTER,
                            ch.to_string(),
                            FontId::proportional(10.5),
                            if is_open {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(200, 206, 218)
                            },
                        );
                    }
                    if resp.clicked() {
                        if is_open {
                            *active_drawer = None;
                        } else {
                            *active_drawer = Some(pid);
                        }
                    }
                    resp.on_hover_text(format!(
                        "{} (Click: Apri/Chiudi Drawer • Tasto destro: Ripristina)",
                        pid.label()
                    ))
                    .context_menu(|ui| {
                        if ui.button("⚓ Ripristina nel Layout Fisso").clicked() {
                            dock_layout.set_zone(pid, pid.default_zone());
                            ui.close_menu();
                        }
                        if ui.button("🗗 Apri come Finestra Mobile (Float)").clicked() {
                            dock_layout.set_zone(pid, DockZone::Floating);
                            ui.close_menu();
                        }
                    });
                }
            });
        });
}

/// Renders glowing UE5 Blue Drop-Zone overlays when the user is dragging any panel to dock/pin it!
/// Returns `Some((panel, target_zone))` on the frame the user releases the mouse over a drop zone.
pub fn draw_ue5_dock_drop_zones(
    ui_ctx: &egui::Context,
    dock_layout: &mut DockLayoutState,
) -> Option<(DockPanelId, DockZone)> {
    let dragging = dock_layout.dragging_panel?;
    let ptr = ui_ctx.input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos()));
    let released = ui_ctx.input(|i| i.pointer.primary_released() || !i.pointer.primary_down());

    let screen = ui_ctx.screen_rect();
    let top_y = screen.top() + 68.0;
    let bot_y = screen.bottom() - 28.0;
    let mid_h = (bot_y - top_y).max(160.0);

    // 5 clean UE5 edge targets: Left Sidebar, Dock Left, Right Sidebar, Dock Right, Dock Bottom
    let targets: [(DockZone, Rect, &str); 5] = [
        (
            DockZone::LeftSidebar,
            Rect::from_min_size(
                Pos2::new(screen.left() + 4.0, top_y),
                Vec2::new(42.0, mid_h),
            ),
            "📌\nSidebar\nSX",
        ),
        (
            DockZone::Left,
            Rect::from_min_size(
                Pos2::new(screen.left() + 52.0, top_y),
                Vec2::new(145.0, mid_h),
            ),
            "⬅ Dock Left",
        ),
        (
            DockZone::RightSidebar,
            Rect::from_min_size(
                Pos2::new(screen.right() - 46.0, top_y),
                Vec2::new(42.0, mid_h),
            ),
            "📌\nSidebar\nDX",
        ),
        (
            DockZone::Right,
            Rect::from_min_size(
                Pos2::new(screen.right() - 197.0, top_y),
                Vec2::new(145.0, mid_h),
            ),
            "➡ Dock Right",
        ),
        (
            DockZone::Bottom,
            Rect::from_min_size(
                Pos2::new(screen.left() + 210.0, bot_y - 115.0),
                Vec2::new((screen.width() - 420.0).max(180.0), 110.0),
            ),
            "⬇ Dock Bottom",
        ),
    ];

    let mut hovered_zone: Option<DockZone> = None;
    let painter = ui_ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("ue5_dock_drop_zones_layer"),
    ));

    for &(zone, rect, label) in &targets {
        // Only offer Bottom dock for ContentBrowser (keeps layout clean)
        if zone == DockZone::Bottom && dragging != DockPanelId::ContentBrowser {
            continue;
        }
        let is_hov = ptr.map(|p| rect.contains(p)).unwrap_or(false);
        if is_hov {
            hovered_zone = Some(zone);
        }
        let fill = if is_hov {
            Color32::from_rgba_unmultiplied(36, 132, 255, 110)
        } else {
            Color32::from_rgba_unmultiplied(36, 118, 224, 34)
        };
        let stroke = if is_hov {
            Stroke::new(2.2_f32, Color32::from_rgb(102, 188, 255))
        } else {
            Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(88, 162, 248, 140))
        };
        painter.rect_filled(rect, Rounding::same(6.0), fill);
        painter.rect_stroke(rect, Rounding::same(6.0), stroke);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(if is_hov { 13.5 } else { 11.5 }),
            if is_hov {
                Color32::WHITE
            } else {
                Color32::from_rgb(198, 224, 255)
            },
        );
    }

    if released {
        dock_layout.dragging_panel = None;
        if let Some(z) = hovered_zone {
            dock_layout.set_zone(dragging, z);
            return Some((dragging, z));
        }
    }
    None
}
