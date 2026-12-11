//! UE5-Style UMG Widget Blueprint Designer (Modular OOP Architecture).
//! - mod.rs    : UiDesignerState, UE5 Top Toolbar, Palette, Hierarchy & Details Inspector
//! - canvas.rs : WYSIWYG 2D Canvas, 8-Handle Resize, Snap Guides & Runtime Overlay Renderer

mod canvas;
mod gallery;
mod palette;
use canvas::draw_wysiwyg_canvas;
pub use canvas::render_ui_tree_overlay;
mod widgets;
use widgets::{draw_anchor_picker_grid, draw_hierarchy_node};

use crate::theme;
use egui::{Color32, Pos2, Rect, Rounding, Vec2};
use engine_core::EngineContext;
use engine_ui::{Anchor, ShapeKind, UiColor, UiTree, Widget, WidgetId, WidgetKind};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetEditorMode {
    Designer,
    Graph,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeMode {
    BottomRight,
    RightEdge,
    BottomEdge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewAnim {
    None,
    FadeIn,
    SlideLeft,
    Pulse,
}

pub struct UiDesignerState {
    pub mode: WidgetEditorMode,
    /// When the user clicks `+ OnClicked (Graph)` in Details, queues `(event_title, hook_name)`
    /// to auto-generate an Event node in this Widget Blueprint's embedded Graph and switch to Graph mode!
    pub pending_graph_event: Option<(String, String)>,
    pub selected_widget: Option<WidgetId>,
    pub palette_search: String,
    pub screen_res: [f32; 2],
    /// `None` = Auto-Fit, `Some(z)` = fixed zoom factor (0.5, 0.75, 1.0).
    pub zoom_override: Option<f32>,
    pub grid_snap: f32,
    pub show_grid: bool,
    pub show_safe_zone: bool,
    pub show_outlines: bool,
    pub dragging_widget: Option<WidgetId>,
    pub resizing_widget: Option<(WidgetId, ResizeMode)>,
    pub undo_stack: Vec<UiTree>,
    pub redo_stack: Vec<UiTree>,
    pub new_binding_key: String,
    pub preview_anim: PreviewAnim,
    pub anim_time: f32,
    pub anim_playing: bool,
}

impl Default for UiDesignerState {
    fn default() -> Self {
        Self {
            mode: WidgetEditorMode::Designer,
            pending_graph_event: None,
            selected_widget: None,
            palette_search: String::new(),
            screen_res: [1280.0, 720.0],
            zoom_override: None,
            grid_snap: 4.0,
            show_grid: true,
            show_safe_zone: false,
            show_outlines: false,
            dragging_widget: None,
            resizing_widget: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            new_binding_key: "player.ammo".into(),
            preview_anim: PreviewAnim::None,
            anim_time: 0.0,
            anim_playing: false,
        }
    }
}

impl UiDesignerState {
    fn push_undo(&mut self, tree: &UiTree) {
        if self.undo_stack.len() >= 32 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(tree.clone());
        self.redo_stack.clear();
    }
}

pub(super) fn to_color32(c: UiColor, opacity: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (c.r.clamp(0.0, 1.0) * 255.0) as u8,
        (c.g.clamp(0.0, 1.0) * 255.0) as u8,
        (c.b.clamp(0.0, 1.0) * 255.0) as u8,
        (c.a.clamp(0.0, 1.0) * opacity.clamp(0.0, 1.0) * 255.0) as u8,
    )
}

fn edit_ui_color(ui: &mut egui::Ui, label: &str, c: &mut UiColor) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [88.0, 18.0],
            egui::Label::new(egui::RichText::new(label).small()),
        );
        let mut arr = c.to_array();
        if ui.color_edit_button_rgba_unmultiplied(&mut arr).changed() {
            *c = UiColor::from_array(arr);
        }
    });
}

pub(super) fn widget_badge(kind: &WidgetKind) -> (&'static str, Color32) {
    match kind {
        WidgetKind::Canvas | WidgetKind::HudLayer => ("Cnv", theme::UE5_ACCENT),
        WidgetKind::HorizontalBox { .. } => ("HBox", theme::UE5_ASSET_PROP),
        WidgetKind::VerticalBox { .. } => ("VBox", theme::UE5_ASSET_PROP),
        WidgetKind::GridPanel { .. } => ("Grid", theme::UE5_ASSET_PROP),
        WidgetKind::ScrollBox { .. } => ("Scr", Color32::from_rgb(102, 186, 224)),
        WidgetKind::Overlay => ("Ovl", Color32::from_rgb(162, 132, 224)),
        WidgetKind::Border { .. } => ("Brd", Color32::from_rgb(142, 168, 204)),
        WidgetKind::ScaleBox { .. } => ("Scl", Color32::from_rgb(138, 178, 132)),
        WidgetKind::SizeBox { .. } => ("Siz", Color32::from_rgb(138, 178, 132)),
        WidgetKind::WrapBox { .. } => ("Wrp", theme::UE5_ASSET_PROP),
        WidgetKind::WidgetSwitcher { .. } => ("Swi", Color32::from_rgb(218, 146, 78)),
        WidgetKind::BackgroundBlur { .. } => ("Blr", Color32::from_rgb(142, 206, 238)),
        WidgetKind::Panel { .. } => ("Pnl", Color32::from_rgb(130, 150, 180)),
        WidgetKind::Window { .. } => ("Win", theme::UE5_ASSET_BP),
        WidgetKind::Modal { .. } => ("Mdl", theme::UE5_ASSET_UI),
        WidgetKind::Button { .. } => ("Btn", theme::UE5_PLAY_GREEN),
        WidgetKind::Text { .. } => ("Txt", Color32::from_rgb(220, 220, 225)),
        WidgetKind::RichText { .. } => ("RTx", Color32::from_rgb(242, 212, 132)),
        WidgetKind::TextInput { .. } => ("Inp", theme::UE5_ASSET_MESH),
        WidgetKind::SpinBox { .. } => ("Num", Color32::from_rgb(138, 198, 245)),
        WidgetKind::ComboBox { .. } => ("Cmb", theme::UE5_ASSET_MESH),
        WidgetKind::ProgressBar { .. } => ("Bar", theme::UE5_ASSET_MAT),
        WidgetKind::RadialGauge { .. } => ("Rad", theme::UE5_ASSET_MAT),
        WidgetKind::Slider { .. } => ("Sld", theme::UE5_ASSET_MESH),
        WidgetKind::Checkbox { .. } => ("Chk", theme::UE5_ASSET_MESH),
        WidgetKind::ToggleSwitch { .. } => ("Swt", Color32::from_rgb(76, 214, 148)),
        WidgetKind::KeybindButton { .. } => ("Key", Color32::from_rgb(235, 168, 72)),
        WidgetKind::CircularThrobber { .. } => ("Spn", Color32::from_rgb(122, 198, 248)),
        WidgetKind::ListView { .. } => ("Lst", Color32::from_rgb(112, 188, 224)),
        WidgetKind::TabBar { .. } => ("Tab", Color32::from_rgb(218, 162, 72)),
        WidgetKind::Slot { .. } => ("Slt", theme::UE5_ASSET_MAP),
        WidgetKind::ActionHotbar { .. } => ("Hot", Color32::from_rgb(235, 148, 56)),
        WidgetKind::Minimap { .. } => ("Map", Color32::from_rgb(82, 206, 152)),
        WidgetKind::Crosshair { .. } => ("Aim", Color32::from_rgb(235, 92, 92)),
        WidgetKind::CompassBar { .. } => ("Cmp", Color32::from_rgb(238, 198, 72)),
        WidgetKind::NotificationToast { .. } => ("Tst", Color32::from_rgb(138, 192, 245)),
        WidgetKind::Image { .. } => ("Img", theme::UE5_ASSET_AUDIO),
        WidgetKind::Divider { .. } => ("Div", Color32::from_rgb(150, 155, 165)),
        WidgetKind::Spacer => ("Spc", Color32::from_rgb(110, 115, 125)),
        WidgetKind::Shape { .. } => ("Shp", theme::UE5_ASSET_VFX),
    }
}

pub(super) fn is_container(kind: &WidgetKind) -> bool {
    matches!(
        kind,
        WidgetKind::Canvas
            | WidgetKind::HudLayer
            | WidgetKind::HorizontalBox { .. }
            | WidgetKind::VerticalBox { .. }
            | WidgetKind::GridPanel { .. }
            | WidgetKind::ScrollBox { .. }
            | WidgetKind::Overlay
            | WidgetKind::Border { .. }
            | WidgetKind::ScaleBox { .. }
            | WidgetKind::SizeBox { .. }
            | WidgetKind::WrapBox { .. }
            | WidgetKind::WidgetSwitcher { .. }
            | WidgetKind::BackgroundBlur { .. }
            | WidgetKind::Panel { .. }
            | WidgetKind::Window { .. }
            | WidgetKind::Modal { .. }
    )
}

pub(super) fn anchor_point_in_rect(anchor: Anchor, canvas: Rect) -> Pos2 {
    match anchor {
        Anchor::TopLeft | Anchor::Stretch => canvas.left_top(),
        Anchor::TopCenter => Pos2::new(canvas.center().x, canvas.top()),
        Anchor::TopRight => canvas.right_top(),
        Anchor::CenterLeft => Pos2::new(canvas.left(), canvas.center().y),
        Anchor::Center => canvas.center(),
        Anchor::CenterRight => Pos2::new(canvas.right(), canvas.center().y),
        Anchor::BottomLeft => canvas.left_bottom(),
        Anchor::BottomCenter => Pos2::new(canvas.center().x, canvas.bottom()),
        Anchor::BottomRight => canvas.right_bottom(),
    }
}

pub(super) fn snap_val(v: f32, snap: f32) -> f32 {
    if snap <= 0.001 {
        v
    } else {
        (v / snap).round() * snap
    }
}

/// Draws a filled rect with optional 2-tone vertical gradient.
pub(super) fn paint_gradient_rect(
    painter: &egui::Painter,
    r: Rect,
    rad: f32,
    top: Color32,
    bottom: Option<Color32>,
) {
    if let Some(bot) = bottom {
        let mid_y = r.center().y;
        let top_r = Rect::from_min_max(r.min, Pos2::new(r.right(), mid_y));
        let bot_r = Rect::from_min_max(Pos2::new(r.left(), mid_y), r.max);
        painter.rect_filled(
            top_r,
            Rounding {
                nw: rad,
                ne: rad,
                sw: 0.0,
                se: 0.0,
            },
            top,
        );
        painter.rect_filled(
            bot_r,
            Rounding {
                nw: 0.0,
                ne: 0.0,
                sw: rad,
                se: rad,
            },
            bot,
        );
    } else {
        painter.rect_filled(r, rad, top);
    }
}

/// Full Powerhouse UE5-Style 4-Pane UMG Widget Blueprint Designer.
pub fn draw_ui_designer_window(
    ui: &mut egui::Ui,
    tree: &mut UiTree,
    state: &mut UiDesignerState,
    show_overlay: &mut bool,
    ctx: &EngineContext,
) {
    let fallback_root = tree
        .roots
        .first()
        .copied()
        .unwrap_or_else(|| tree.create_default_hud());

    // Advance live animation preview timer
    if state.anim_playing {
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        state.anim_time = (state.anim_time + dt) % 1.5;
        ui.ctx().request_repaint();
    }

    // Keyboard shortcuts (Delete, Ctrl+D duplicate, Arrow key nudge) when no text field has focus
    if !ui.ctx().wants_keyboard_input() {
        if let Some(sel_id) = state.selected_widget {
            if ui.input(|i| i.key_pressed(egui::Key::Delete)) && !tree.roots.contains(&sel_id) {
                state.push_undo(tree);
                tree.remove_widget(sel_id);
                state.selected_widget = None;
            } else if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::D)) {
                if let Some(orig) = tree.widgets.get(&sel_id).cloned() {
                    state.push_undo(tree);
                    let mut dup = Widget::new(format!("{}_Copy", orig.name), orig.kind, orig.rect);
                    dup.anchor = orig.anchor;
                    dup.style = orig.style;
                    dup.binding_key = orig.binding_key;
                    dup.rect.x += 16.0;
                    dup.rect.y += 16.0;
                    let new_id = tree.add_child(fallback_root, dup);
                    state.selected_widget = Some(new_id);
                }
            } else {
                let step = if state.grid_snap > 0.1 {
                    state.grid_snap
                } else {
                    1.0
                };
                let mut dx = 0.0;
                let mut dy = 0.0;
                if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                    dx -= step;
                }
                if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                    dx += step;
                }
                if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    dy -= step;
                }
                if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    dy += step;
                }
                if dx != 0.0 || dy != 0.0 {
                    if let Some(w) = tree.widgets.get_mut(&sel_id) {
                        if !w.style.locked {
                            w.rect.x += dx;
                            w.rect.y += dy;
                        }
                    }
                }
            }
        }
    }

    let target_parent = state
        .selected_widget
        .and_then(|id| tree.widgets.get(&id).map(|w| (id, is_container(&w.kind))))
        .and_then(|(id, cont)| if cont { Some(id) } else { None })
        .unwrap_or(fallback_root);

    // 1. TOP UE5 UMG TOOLBAR (Row 1: Canvas/Templates/IO + Row 2: Quick Align & Animation)
    egui::Frame::none()
        .fill(theme::UE5_BG_DARK)
        .inner_margin(egui::Margin::symmetric(6.0, 4.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(theme::UE5_ASSET_UI, egui::RichText::new("UMG").strong());
                gallery::draw_gallery_and_theme_toolbar(ui, tree, state, ctx);
                ui.separator();

                // Resolution
                let res_lbl = format!("{:.0}x{:.0}", state.screen_res[0], state.screen_res[1]);
                egui::ComboBox::from_id_salt("umg_res_combo")
                    .selected_text(res_lbl)
                    .width(86.0)
                    .show_ui(ui, |ui| {
                        for (lbl, res) in [
                            ("1920x1080 (FHD)", [1920.0, 1080.0]),
                            ("1280x720 (HD)", [1280.0, 720.0]),
                            ("1280x800 (Deck)", [1280.0, 800.0]),
                            ("2560x1440 (QHD)", [2560.0, 1440.0]),
                            ("3840x2160 (4K)", [3840.0, 2160.0]),
                        ] {
                            if ui.selectable_label(state.screen_res == res, lbl).clicked() {
                                state.screen_res = res;
                            }
                        }
                    });

                // Zoom
                let zoom_lbl = match state.zoom_override {
                    None => "Fit".into(),
                    Some(z) => format!("{:.0}%", z * 100.0),
                };
                egui::ComboBox::from_id_salt("umg_zoom_combo")
                    .selected_text(zoom_lbl)
                    .width(54.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.zoom_override, None, "Auto Fit");
                        ui.selectable_value(&mut state.zoom_override, Some(0.5), "50%");
                        ui.selectable_value(&mut state.zoom_override, Some(0.75), "75%");
                        ui.selectable_value(&mut state.zoom_override, Some(1.0), "100%");
                    });

                // Grid Snap
                let snap_lbl = if state.grid_snap <= 0.1 {
                    "Snap:Off".into()
                } else {
                    format!("{:.0}px", state.grid_snap)
                };
                egui::ComboBox::from_id_salt("umg_snap_combo")
                    .selected_text(snap_lbl)
                    .width(56.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.grid_snap, 0.0, "Off");
                        ui.selectable_value(&mut state.grid_snap, 4.0, "4 px");
                        ui.selectable_value(&mut state.grid_snap, 8.0, "8 px");
                        ui.selectable_value(&mut state.grid_snap, 16.0, "16 px");
                    });

                ui.checkbox(&mut state.show_grid, "Grid");
                ui.checkbox(&mut state.show_safe_zone, "SafeZone");
                ui.checkbox(&mut state.show_outlines, "Outlines");
                ui.checkbox(show_overlay, "Live");
                ui.separator();

                // Ready-to-use UE5 Game UI Templates
                ui.menu_button("Templates", |ui| {
                    if ui.button("Default FPS / Action HUD").clicked() {
                        state.push_undo(tree);
                        *tree = UiTree::new();
                        tree.create_default_hud();
                        state.selected_widget = None;
                        ui.close_menu();
                    }
                    if ui.button("AAA Main Menu").clicked() {
                        state.push_undo(tree);
                        *tree = UiTree::new();
                        tree.create_main_menu_template();
                        state.selected_widget = None;
                        ui.close_menu();
                    }
                    if ui.button("RPG Radial HUD").clicked() {
                        state.push_undo(tree);
                        *tree = UiTree::new();
                        tree.create_rpg_hud_template();
                        state.selected_widget = None;
                        ui.close_menu();
                    }
                    if ui.button("+ Pause Menu Modal").clicked() {
                        state.push_undo(tree);
                        let id = tree.create_pause_menu_template();
                        state.selected_widget = Some(id);
                        ui.close_menu();
                    }
                    if ui.button("+ Inventory Grid Modal").clicked() {
                        state.push_undo(tree);
                        let id = tree.create_inventory_modal();
                        state.selected_widget = Some(id);
                        ui.close_menu();
                    }
                    #[cfg(feature = "plugin_survival_horror")]
                    if ui.button("REmake Inventory (Survival Horror)").clicked() {
                        state.push_undo(tree);
                        *tree = crate::app::remake_inventory_ui::build_remake_inventory_widget_blueprint();
                        state.selected_widget = tree.roots.first().copied();
                        ui.close_menu();
                    }
                });

                // Undo / Redo
                if ui.small_button("Undo").on_hover_text("Undo UMG change").clicked() {
                    if let Some(prev) = state.undo_stack.pop() {
                        state.redo_stack.push(tree.clone());
                        *tree = prev;
                        state.selected_widget = None;
                    }
                }
                if ui.small_button("Redo").on_hover_text("Redo UMG change").clicked() {
                    if let Some(next) = state.redo_stack.pop() {
                        state.undo_stack.push(tree.clone());
                        *tree = next;
                        state.selected_widget = None;
                    }
                }

                if ui.small_button("Save").clicked() {
                    let _ = tree.save_to_file(Path::new("ui/hud.ui.json"));
                    ctx.logger.info("UI", "Saved ui/hud.ui.json");
                }
                if ui.small_button("Load").clicked() {
                    if let Ok(loaded) = UiTree::load_from_file(Path::new("ui/hud.ui.json")) {
                        state.push_undo(tree);
                        *tree = loaded;
                        state.selected_widget = None;
                        ctx.logger.info("UI", "Loaded ui/hud.ui.json");
                    }
                }
            });

            // Row 2: Quick Alignment + Animation Preview Bar
            ui.horizontal_wrapped(|ui| {
                ui.small("Align:");
                let mut align_action: Option<&str> = None;
                for (lbl, tip) in [
                    ("L", "Align Left"),
                    ("CH", "Center Horizontally"),
                    ("R", "Align Right"),
                    ("T", "Align Top"),
                    ("CV", "Center Vertically"),
                    ("B", "Align Bottom"),
                    ("FillW", "Match Screen Width"),
                    ("FillH", "Match Screen Height"),
                ] {
                    if ui.small_button(lbl).on_hover_text(tip).clicked() {
                        align_action = Some(lbl);
                    }
                }
                if let (Some(act), Some(sel_id)) = (align_action, state.selected_widget) {
                    state.push_undo(tree);
                    if let Some(w) = tree.widgets.get_mut(&sel_id) {
                        match act {
                            "L" => { w.anchor = Anchor::TopLeft; w.rect.x = 16.0; }
                            "CH" => { w.anchor = Anchor::TopCenter; w.rect.x = 0.0; }
                            "R" => { w.anchor = Anchor::TopRight; w.rect.x = -16.0; }
                            "T" => { w.rect.y = 16.0; }
                            "CV" => { w.anchor = Anchor::Center; w.rect.x = 0.0; w.rect.y = 0.0; }
                            "B" => { w.anchor = Anchor::BottomCenter; w.rect.y = -w.rect.height - 16.0; }
                            "FillW" => { w.rect.x = 0.0; w.rect.width = state.screen_res[0]; }
                            "FillH" => { w.rect.y = 0.0; w.rect.height = state.screen_res[1]; }
                            _ => {}
                        }
                    }
                }

                ui.separator();
                ui.small("Anim:");
                egui::ComboBox::from_id_salt("umg_anim_combo")
                    .selected_text(format!("{:?}", state.preview_anim))
                    .width(74.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.preview_anim, PreviewAnim::None, "None");
                        ui.selectable_value(&mut state.preview_anim, PreviewAnim::FadeIn, "FadeIn");
                        ui.selectable_value(&mut state.preview_anim, PreviewAnim::SlideLeft, "SlideLeft");
                        ui.selectable_value(&mut state.preview_anim, PreviewAnim::Pulse, "Pulse");
                    });
                let play_lbl = if state.anim_playing { "■ Stop" } else { "▶ Play" };
                if ui.small_button(play_lbl).clicked() {
                    state.anim_playing = !state.anim_playing;
                    if state.anim_playing && state.preview_anim == PreviewAnim::None {
                        state.preview_anim = PreviewAnim::FadeIn;
                    }
                    state.anim_time = 0.0;
                }
                ui.add_sized([72.0, 16.0], egui::Slider::new(&mut state.anim_time, 0.0..=1.5).show_value(false))
                    .on_hover_text("Scrub UMG Animation Playhead (0.0s .. 1.5s)");
                if let Some(sel_id) = state.selected_widget {
                    ui.separator();
                    if ui.small_button("Z+").on_hover_text("Bring Forward (Z-Order +1)").clicked() {
                        state.push_undo(tree);
                        if let Some(w) = tree.widgets.get_mut(&sel_id) {
                            w.style.z_index += 1;
                        }
                    }
                    if ui.small_button("Z-").on_hover_text("Send Backward (Z-Order -1)").clicked() {
                        state.push_undo(tree);
                        if let Some(w) = tree.widgets.get_mut(&sel_id) {
                            w.style.z_index -= 1;
                        }
                    }
                    if ui.small_button("Dup").on_hover_text("Duplicate Widget (Ctrl+D)").clicked() {
                        if let Some(orig) = tree.widgets.get(&sel_id).cloned() {
                            state.push_undo(tree);
                            let mut dup = Widget::new(format!("{}_Copy", orig.name), orig.kind, orig.rect);
                            dup.anchor = orig.anchor;
                            dup.style = orig.style;
                            dup.binding_key = orig.binding_key;
                            dup.rect.x += 16.0;
                            dup.rect.y += 16.0;
                            let new_id = tree.add_child(fallback_root, dup);
                            state.selected_widget = Some(new_id);
                        }
                    }
                }
            });
        });

    ui.add_space(4.0);
    let avail = ui.available_size();
    let body_h = avail.y.max(240.0);
    let left_w = (avail.x * 0.23).clamp(155.0, 195.0);
    let right_w = (avail.x * 0.28).clamp(195.0, 240.0);
    let center_w = (avail.x - left_w - right_w - 28.0).max(160.0);

    ui.horizontal_top(|ui| {
        // 2. LEFT COLUMN: UE5 PALETTE (TOP) + HIERARCHY TREE (BOTTOM)
        ui.allocate_ui_with_layout(
            Vec2::new(left_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(left_w);
                ui.small("PALETTE (Click to Add)");
                ui.add_sized(
                    [left_w - 4.0, 20.0],
                    egui::TextEdit::singleline(&mut state.palette_search).hint_text("Search Palette..."),
                );
                let palette_h = body_h * 0.48;
                match palette::draw_umg_palette(ui, &state.palette_search, palette_h) {
                    palette::PaletteAction::SpawnWidget(w) => {
                        state.push_undo(tree);
                        let id = tree.add_child(target_parent, w);
                        state.selected_widget = Some(id);
                        *show_overlay = true;
                    }
                    palette::PaletteAction::SpawnInventoryModal => {
                        state.push_undo(tree);
                        let id = tree.create_inventory_modal();
                        state.selected_widget = Some(id);
                        *show_overlay = true;
                    }
                    palette::PaletteAction::SpawnPreset(p) => {
                        state.push_undo(tree);
                        let id = palette::spawn_composite_preset(tree, target_parent, p);
                        state.selected_widget = Some(id);
                        *show_overlay = true;
                    }
                    palette::PaletteAction::None => {}
                }

                ui.separator();

                // 2b. RECURSIVE HIERARCHY TREE
                ui.small("HIERARCHY");
                let mut to_delete: Option<WidgetId> = None;
                let mut to_duplicate: Option<WidgetId> = None;
                let roots = tree.roots.clone();
                egui::ScrollArea::vertical()
                    .id_salt("umg_hierarchy_scroll")
                    .max_height((body_h * 0.42).max(100.0))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            for root_id in roots {
                                draw_hierarchy_node(
                                    ui,
                                    tree,
                                    root_id,
                                    0,
                                    &mut state.selected_widget,
                                    &mut to_delete,
                                    &mut to_duplicate,
                                );
                            }
                        });
                    });

                if let Some(id) = to_delete {
                    state.push_undo(tree);
                    tree.remove_widget(id);
                    if state.selected_widget == Some(id) {
                        state.selected_widget = None;
                    }
                }
                if let Some(id) = to_duplicate {
                    if let Some(orig) = tree.widgets.get(&id).cloned() {
                        state.push_undo(tree);
                        let mut dup = Widget::new(format!("{}_Copy", orig.name), orig.kind, orig.rect);
                        dup.anchor = orig.anchor;
                        dup.style = orig.style;
                        dup.binding_key = orig.binding_key;
                        dup.rect.x += 16.0;
                        dup.rect.y += 16.0;
                        let new_id = tree.add_child(fallback_root, dup);
                        state.selected_widget = Some(new_id);
                    }
                }
            },
        );

        ui.separator();

        // 3. CENTER PANE: INTERACTIVE WYSIWYG UMG DESIGNER CANVAS
        ui.allocate_ui_with_layout(
            Vec2::new(center_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                draw_wysiwyg_canvas(ui, tree, state, ctx, Vec2::new(center_w, body_h));
            },
        );

        ui.separator();

        // 4. RIGHT COLUMN: UE5 UMG DETAILS INSPECTOR
        ui.allocate_ui_with_layout(
            Vec2::new(right_w, body_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(right_w);
                ui.small("DETAILS");
                ui.separator();
                egui::ScrollArea::vertical().id_salt("umg_details_scroll").show(ui, |ui| {
                    if let Some(sel_id) = state.selected_widget {
                        let data_keys: Vec<String> = tree.data.floats.keys().cloned().collect();
                        if let Some(w) = tree.widgets.get_mut(&sel_id) {
                            let (badge, bcol) = widget_badge(&w.kind);
                            ui.horizontal(|ui| {
                                ui.colored_label(bcol, format!("[{}]", badge));
                                ui.add_sized([right_w - 64.0, 20.0], egui::TextEdit::singleline(&mut w.name));
                            });
                            ui.add_space(4.0);

                            // QUICK STYLE PRESETS
                            ui.horizontal_wrapped(|ui| {
                                ui.small("Theme:");
                                if ui.small_button("Glass").clicked() {
                                    w.style.background = UiColor::rgba(0.08, 0.10, 0.14, 0.82);
                                    w.style.gradient_end = Some(UiColor::rgba(0.04, 0.06, 0.10, 0.92));
                                    w.style.border_color = UiColor::rgba(0.45, 0.65, 0.95, 0.65);
                                    w.style.corner_radius = 8.0;
                                    w.style.shadow_enabled = true;
                                }
                                if ui.small_button("UE5").clicked() {
                                    w.style.background = UiColor::ACCENT;
                                    w.style.gradient_end = Some(UiColor::rgba(0.04, 0.34, 0.78, 1.0));
                                    w.style.border_color = UiColor::WHITE;
                                    w.style.corner_radius = 5.0;
                                }
                                if ui.small_button("Cyber").clicked() {
                                    w.style.background = UiColor::rgba(0.06, 0.04, 0.14, 0.92);
                                    w.style.gradient_end = Some(UiColor::rgba(0.16, 0.04, 0.24, 0.95));
                                    w.style.border_color = UiColor::rgba(0.0, 0.95, 0.95, 1.0);
                                    w.style.border_width = 1.8;
                                    w.style.corner_radius = 2.0;
                                }
                                if ui.small_button("Horror").clicked() {
                                    w.style.background = UiColor::rgba(0.12, 0.03, 0.03, 0.92);
                                    w.style.gradient_end = Some(UiColor::rgba(0.04, 0.01, 0.01, 0.96));
                                    w.style.border_color = UiColor::rgba(0.75, 0.12, 0.12, 0.9);
                                    w.style.corner_radius = 2.0;
                                }
                            });
                            ui.add_space(3.0);

                            // SLOT (Canvas Panel Slot) + Visual 3x3 UE5 Anchor Picker
                            egui::CollapsingHeader::new("Slot (Canvas)").default_open(true).show(ui, |ui| {
                                draw_anchor_picker_grid(ui, &mut w.anchor);
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.add_sized([42.0, 18.0], egui::Label::new(egui::RichText::new("Pos").small()));
                                    ui.add(egui::DragValue::new(&mut w.rect.x).prefix("X:").speed(1.0));
                                    ui.add(egui::DragValue::new(&mut w.rect.y).prefix("Y:").speed(1.0));
                                });
                                ui.horizontal(|ui| {
                                    ui.add_sized([42.0, 18.0], egui::Label::new(egui::RichText::new("Size").small()));
                                    ui.add(egui::DragValue::new(&mut w.rect.width).prefix("W:").speed(1.0).range(8.0..=1920.0));
                                    ui.add(egui::DragValue::new(&mut w.rect.height).prefix("H:").speed(1.0).range(4.0..=1080.0));
                                });
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut w.style.z_index).prefix("Z:"));
                                    ui.checkbox(&mut w.style.locked, "Lock on Canvas");
                                });
                            });

                            // RENDER TRANSFORM & PADDING
                            egui::CollapsingHeader::new("Transform & Padding").default_open(false).show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.small("Scale:");
                                    ui.add(egui::DragValue::new(&mut w.style.scale[0]).prefix("X:").speed(0.02).range(0.1..=4.0));
                                    ui.add(egui::DragValue::new(&mut w.style.scale[1]).prefix("Y:").speed(0.02).range(0.1..=4.0));
                                });
                                ui.add(egui::Slider::new(&mut w.style.rotation_deg, -180.0..=180.0).text("Angle"));
                                ui.horizontal(|ui| {
                                    ui.small("Pad:");
                                    ui.add(egui::DragValue::new(&mut w.style.padding[0]).prefix("T:").speed(0.5).range(0.0..=64.0));
                                    ui.add(egui::DragValue::new(&mut w.style.padding[3]).prefix("L:").speed(0.5).range(0.0..=64.0));
                                });
                            });

                            // APPEARANCE & STYLE
                            egui::CollapsingHeader::new("Appearance").default_open(true).show(ui, |ui| {
                                ui.add(egui::Slider::new(&mut w.style.opacity, 0.0..=1.0).text("Opacity"));
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut w.style.corner_radius).prefix("Rad:").speed(0.5).range(0.0..=48.0));
                                    ui.add(egui::DragValue::new(&mut w.style.border_width).prefix("Bdr:").speed(0.2).range(0.0..=10.0));
                                });
                                ui.checkbox(&mut w.style.shadow_enabled, "Drop Shadow");
                                edit_ui_color(ui, "Background", &mut w.style.background);

                                let mut use_grad = w.style.gradient_end.is_some();
                                if ui.checkbox(&mut use_grad, "2-Tone Gradient").changed() {
                                    w.style.gradient_end = if use_grad {
                                        Some(UiColor::rgba(0.04, 0.05, 0.08, 0.95))
                                    } else {
                                        None
                                    };
                                }
                                if let Some(ge) = &mut w.style.gradient_end {
                                    edit_ui_color(ui, "Grad Bottom", ge);
                                }

                                let mut use_hover = w.style.hover_color.is_some();
                                if ui.checkbox(&mut use_hover, "Custom Hover Tint").changed() {
                                    w.style.hover_color = if use_hover { Some(UiColor::ACCENT) } else { None };
                                }
                                if let Some(hc) = &mut w.style.hover_color {
                                    edit_ui_color(ui, "Hover Color", hc);
                                }

                                edit_ui_color(ui, "Border Color", &mut w.style.border_color);
                            });

                            // CONTENT, BINDINGS & EVENTS
                            egui::CollapsingHeader::new("Content & Events").default_open(true).show(ui, |ui| {
                                let cur_bind = w.binding_key.clone().unwrap_or_else(|| "None".into());
                                egui::ComboBox::from_label("Binding")
                                    .selected_text(&cur_bind)
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_label(w.binding_key.is_none(), "None").clicked() {
                                            w.binding_key = None;
                                        }
                                        for key in &data_keys {
                                            if ui.selectable_label(w.binding_key.as_deref() == Some(key.as_str()), key).clicked() {
                                                w.binding_key = Some(key.clone());
                                            }
                                        }
                                    });

                                match &mut w.kind {
                                    WidgetKind::ProgressBar { value, min, max, fill_color, show_label } => {
                                        ui.add(egui::Slider::new(value, *min..=*max).text("Value"));
                                        ui.checkbox(show_label, "Show Label");
                                        edit_ui_color(ui, "Fill Color", fill_color);
                                    }
                                    WidgetKind::RadialGauge { value, min, max, fill_color, thickness, label } => {
                                        ui.add(egui::Slider::new(value, *min..=*max).text("Value"));
                                        ui.add(egui::Slider::new(thickness, 2.0..=24.0).text("Ring W"));
                                        ui.horizontal(|ui| { ui.small("Label:"); ui.text_edit_singleline(label); });
                                        edit_ui_color(ui, "Arc Color", fill_color);
                                    }
                                    WidgetKind::Text { content, font_size, color } => {
                                        ui.text_edit_singleline(content);
                                        ui.add(egui::Slider::new(font_size, 8.0..=48.0).text("Font"));
                                        edit_ui_color(ui, "Text Color", color);
                                    }
                                    WidgetKind::TextInput { text, placeholder, on_submit_hook } => {
                                        ui.horizontal(|ui| { ui.small("Text:"); ui.text_edit_singleline(text); });
                                        ui.horizontal(|ui| { ui.small("Hint:"); ui.text_edit_singleline(placeholder); });
                                        ui.horizontal(|ui| { ui.small("Hook:"); ui.text_edit_singleline(on_submit_hook); });
                                        if ui.add(egui::Button::new("+ OnTextSubmitted (Graph)").fill(theme::UE5_ADD_GREEN)).clicked() {
                                            state.pending_graph_event = Some((format!("OnTextSubmitted ({})", w.name), on_submit_hook.clone()));
                                        }
                                    }
                                    WidgetKind::ComboBox { options, selected_index, on_change_hook } => {
                                        let mut joined = options.join(", ");
                                        ui.small("Options (comma-separated):");
                                        if ui.text_edit_singleline(&mut joined).changed() {
                                            *options = joined.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                                            if *selected_index >= options.len() {
                                                *selected_index = 0;
                                            }
                                        }
                                        if !options.is_empty() {
                                            ui.add(egui::DragValue::new(selected_index).prefix("Selected:").range(0..=options.len().saturating_sub(1)));
                                        }
                                        ui.horizontal(|ui| { ui.small("Hook:"); ui.text_edit_singleline(on_change_hook); });
                                        if ui.add(egui::Button::new("+ OnSelectionChanged (Graph)").fill(theme::UE5_ADD_GREEN)).clicked() {
                                            state.pending_graph_event = Some((format!("OnSelectionChanged ({})", w.name), on_change_hook.clone()));
                                        }
                                    }
                                    WidgetKind::Button { label, on_click_hook } => {
                                        ui.horizontal(|ui| { ui.small("Label:"); ui.text_edit_singleline(label); });
                                        ui.horizontal(|ui| { ui.small("OnClick:"); ui.text_edit_singleline(on_click_hook); });
                                        if ui.add(egui::Button::new("+ OnClicked (Graph)").fill(theme::UE5_ADD_GREEN)).clicked() {
                                            state.pending_graph_event = Some((format!("OnClicked ({})", w.name), on_click_hook.clone()));
                                        }
                                    }
                                    WidgetKind::Slider { value, min, max, on_change_hook } => {
                                        ui.add(egui::Slider::new(value, *min..=*max).text("Value"));
                                        ui.horizontal(|ui| { ui.small("Hook:"); ui.text_edit_singleline(on_change_hook); });
                                        if ui.add(egui::Button::new("+ OnValueChanged (Graph)").fill(theme::UE5_ADD_GREEN)).clicked() {
                                            state.pending_graph_event = Some((format!("OnValueChanged ({})", w.name), on_change_hook.clone()));
                                        }
                                    }
                                    WidgetKind::Checkbox { checked, label, on_toggle_hook } => {
                                        ui.checkbox(checked, "Checked");
                                        ui.horizontal(|ui| { ui.small("Label:"); ui.text_edit_singleline(label); });
                                        ui.horizontal(|ui| { ui.small("Hook:"); ui.text_edit_singleline(on_toggle_hook); });
                                        if ui.add(egui::Button::new("+ OnCheckChanged (Graph)").fill(theme::UE5_ADD_GREEN)).clicked() {
                                            state.pending_graph_event = Some((format!("OnCheckChanged ({})", w.name), on_toggle_hook.clone()));
                                        }
                                    }
                                    WidgetKind::Slot { item_id, count, .. } => {
                                        let mut item = item_id.clone().unwrap_or_default();
                                        if ui.text_edit_singleline(&mut item).changed() {
                                            *item_id = if item.is_empty() { None } else { Some(item) };
                                        }
                                        ui.add(egui::DragValue::new(count).prefix("Count:"));
                                    }
                                    WidgetKind::Image { asset_path, tint } => {
                                        ui.horizontal(|ui| { ui.small("Asset:"); ui.text_edit_singleline(asset_path); });
                                        edit_ui_color(ui, "Tint", tint);
                                    }
                                    WidgetKind::Divider { horizontal, thickness } => {
                                        ui.checkbox(horizontal, "Horizontal");
                                        ui.add(egui::Slider::new(thickness, 1.0..=10.0).text("Thick"));
                                    }
                                    WidgetKind::HorizontalBox { spacing } | WidgetKind::VerticalBox { spacing } => {
                                        ui.add(egui::Slider::new(spacing, 0.0..=32.0).text("Spacing"));
                                    }
                                    WidgetKind::GridPanel { columns, spacing } => {
                                        ui.add(egui::DragValue::new(columns).prefix("Cols:").range(1..=12));
                                        ui.add(egui::Slider::new(spacing, 0.0..=32.0).text("Spacing"));
                                    }
                                    WidgetKind::Shape { kind, fill, stroke, stroke_width } => {
                                        edit_ui_color(ui, "Fill", fill);
                                        edit_ui_color(ui, "Stroke", stroke);
                                        ui.add(egui::Slider::new(stroke_width, 0.0..=10.0).text("Stroke W"));
                                        if let ShapeKind::Circle { radius } = kind {
                                            ui.add(egui::Slider::new(radius, 4.0..=180.0).text("Radius"));
                                        }
                                    }
                                    WidgetKind::Panel { title } => {
                                        let mut t = title.clone().unwrap_or_default();
                                        if ui.text_edit_singleline(&mut t).changed() {
                                            *title = if t.is_empty() { None } else { Some(t) };
                                        }
                                    }
                                    WidgetKind::Window { title, .. } | WidgetKind::Modal { title, .. } => {
                                        ui.text_edit_singleline(title);
                                    }
                                    WidgetKind::RichText { content, font_size, color, highlight_color } => {
                                        ui.text_edit_singleline(content);
                                        ui.add(egui::Slider::new(font_size, 8.0..=48.0).text("Font"));
                                        edit_ui_color(ui, "Text Color", color);
                                        edit_ui_color(ui, "Highlight", highlight_color);
                                    }
                                    WidgetKind::SpinBox { value, min, max, step, on_change_hook } => {
                                        ui.add(egui::Slider::new(value, *min..=*max).text("Value"));
                                        ui.add(egui::DragValue::new(step).speed(0.5).prefix("Step: "));
                                        ui.horizontal(|ui| { ui.small("Hook:"); ui.text_edit_singleline(on_change_hook); });
                                        if ui.add(egui::Button::new("+ OnValueChanged (Graph)").fill(theme::UE5_ADD_GREEN)).clicked() {
                                            state.pending_graph_event = Some((format!("OnSpinChanged ({})", w.name), on_change_hook.clone()));
                                        }
                                    }
                                    WidgetKind::ToggleSwitch { on, label, on_color, on_toggle_hook } => {
                                        ui.checkbox(on, "On");
                                        ui.horizontal(|ui| { ui.small("Label:"); ui.text_edit_singleline(label); });
                                        edit_ui_color(ui, "On Color", on_color);
                                        ui.horizontal(|ui| { ui.small("Hook:"); ui.text_edit_singleline(on_toggle_hook); });
                                        if ui.add(egui::Button::new("+ OnToggled (Graph)").fill(theme::UE5_ADD_GREEN)).clicked() {
                                            state.pending_graph_event = Some((format!("OnToggled ({})", w.name), on_toggle_hook.clone()));
                                        }
                                    }
                                    WidgetKind::KeybindButton { action_name, key_label, on_rebind_hook } => {
                                        ui.horizontal(|ui| { ui.small("Action:"); ui.text_edit_singleline(action_name); });
                                        ui.horizontal(|ui| { ui.small("Key:"); ui.text_edit_singleline(key_label); });
                                        ui.horizontal(|ui| { ui.small("Hook:"); ui.text_edit_singleline(on_rebind_hook); });
                                    }
                                    WidgetKind::CircularThrobber { speed, radius, color, label } => {
                                        ui.add(egui::Slider::new(speed, 0.5..=12.0).text("Speed"));
                                        ui.add(egui::Slider::new(radius, 8.0..=64.0).text("Radius"));
                                        ui.horizontal(|ui| { ui.small("Label:"); ui.text_edit_singleline(label); });
                                        edit_ui_color(ui, "Color", color);
                                    }
                                    WidgetKind::ListView { items, selected_index, on_select_hook } => {
                                        let mut joined = items.join(", ");
                                        ui.small("Items (comma-separated):");
                                        if ui.text_edit_singleline(&mut joined).changed() {
                                            *items = joined.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                                        }
                                        if !items.is_empty() {
                                            ui.add(egui::DragValue::new(selected_index).prefix("Sel:").range(0..=items.len().saturating_sub(1)));
                                        }
                                        ui.horizontal(|ui| { ui.small("Hook:"); ui.text_edit_singleline(on_select_hook); });
                                    }
                                    WidgetKind::TabBar { tabs, active_tab, on_tab_hook } => {
                                        let mut joined = tabs.join(", ");
                                        ui.small("Tabs (comma-separated):");
                                        if ui.text_edit_singleline(&mut joined).changed() {
                                            *tabs = joined.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                                        }
                                        if !tabs.is_empty() {
                                            ui.add(egui::DragValue::new(active_tab).prefix("Active:").range(0..=tabs.len().saturating_sub(1)));
                                        }
                                        ui.horizontal(|ui| { ui.small("Hook:"); ui.text_edit_singleline(on_tab_hook); });
                                    }
                                    WidgetKind::ActionHotbar { slot_count, active_slot } => {
                                        ui.add(egui::Slider::new(slot_count, 1..=10).text("Slots"));
                                        ui.add(egui::DragValue::new(active_slot).prefix("Active:").range(0..=(*slot_count).saturating_sub(1)));
                                    }
                                    WidgetKind::Minimap { zoom, show_player_arrow, show_grid, radar_color } => {
                                        ui.add(egui::Slider::new(zoom, 0.25..=4.0).text("Zoom"));
                                        ui.checkbox(show_player_arrow, "Player Arrow");
                                        ui.checkbox(show_grid, "Radar Grid");
                                        edit_ui_color(ui, "Radar", radar_color);
                                    }
                                    WidgetKind::Crosshair { style, size, gap, thickness, color } => {
                                        egui::ComboBox::from_id_salt("umg_crosshair_style")
                                            .selected_text(style.as_str())
                                            .show_ui(ui, |ui| {
                                                for s in ["Cross", "Dot", "Circle", "Cross+Dot"] {
                                                    ui.selectable_value(style, s.into(), s);
                                                }
                                            });
                                        ui.add(egui::Slider::new(size, 4.0..=36.0).text("Size"));
                                        ui.add(egui::Slider::new(gap, 0.0..=18.0).text("Gap"));
                                        ui.add(egui::Slider::new(thickness, 1.0..=6.0).text("Thick"));
                                        edit_ui_color(ui, "Color", color);
                                    }
                                    WidgetKind::CompassBar { heading_deg, show_markers, accent_color } => {
                                        ui.add(egui::Slider::new(heading_deg, 0.0..=360.0).text("Heading°"));
                                        ui.checkbox(show_markers, "Show Markers");
                                        edit_ui_color(ui, "Accent", accent_color);
                                    }
                                    WidgetKind::NotificationToast { title, subtitle, accent_color } => {
                                        ui.horizontal(|ui| { ui.small("Title:"); ui.text_edit_singleline(title); });
                                        ui.horizontal(|ui| { ui.small("Sub:"); ui.text_edit_singleline(subtitle); });
                                        edit_ui_color(ui, "Accent", accent_color);
                                    }
                                    WidgetKind::ScrollBox { horizontal, spacing } => {
                                        ui.checkbox(horizontal, "Horizontal");
                                        ui.add(egui::Slider::new(spacing, 0.0..=32.0).text("Spacing"));
                                    }
                                    WidgetKind::WrapBox { spacing } => {
                                        ui.add(egui::Slider::new(spacing, 0.0..=32.0).text("Spacing"));
                                    }
                                    WidgetKind::WidgetSwitcher { active_index } => {
                                        ui.add(egui::DragValue::new(active_index).prefix("Active Child: "));
                                    }
                                    WidgetKind::BackgroundBlur { blur_strength, tint } => {
                                        ui.add(egui::Slider::new(blur_strength, 0.0..=24.0).text("Blur"));
                                        edit_ui_color(ui, "Tint", tint);
                                    }
                                    WidgetKind::Border { padding } => {
                                        ui.add(egui::Slider::new(padding, 0.0..=32.0).text("Padding"));
                                    }
                                    _ => {}
                                }
                            });
                        }
                    } else {
                        ui.small("Select a widget on the Canvas or Hierarchy to edit its UMG properties.");
                    }

                    ui.separator();
                    egui::CollapsingHeader::new("Live Data Bindings").default_open(true).show(ui, |ui| {
                        let keys: Vec<String> = tree.data.floats.keys().cloned().collect();
                        for k in keys {
                            if let Some(val) = tree.data.floats.get_mut(&k) {
                                ui.add(egui::Slider::new(val, 0.0..=100.0).text(&k));
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.add_sized([115.0, 18.0], egui::TextEdit::singleline(&mut state.new_binding_key).hint_text("new.key"));
                            if ui.small_button("+ Key").clicked() && !state.new_binding_key.trim().is_empty() {
                                tree.data.floats.entry(state.new_binding_key.trim().to_string()).or_insert(50.0);
                            }
                        });
                    });
                });
            },
        );
    });
}
