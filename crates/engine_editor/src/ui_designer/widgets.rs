//! UMG Designer Reusable Inspector Widgets: Palette Item, Hierarchy Tree Node & 3x3 Anchor Picker.

use super::widget_badge;
use crate::theme;
use egui::Color32;
use engine_ui::{Anchor, UiTree, WidgetId};
pub(super) fn palette_item(ui: &mut egui::Ui, badge: &str, col: Color32, label: &str) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.colored_label(col, format!("[{}]", badge));
        if ui.selectable_label(false, label).clicked() {
            clicked = true;
        }
    });
    clicked
}

pub(super) fn draw_hierarchy_node(
    ui: &mut egui::Ui,
    tree: &mut UiTree,
    id: WidgetId,
    depth: usize,
    selected: &mut Option<WidgetId>,
    to_delete: &mut Option<WidgetId>,
    to_duplicate: &mut Option<WidgetId>,
) {
    let Some((name, mut visible, locked, badge, bcol, children)) = tree.widgets.get(&id).map(|w| {
        let (b, c) = widget_badge(&w.kind);
        (
            w.name.clone(),
            w.visible,
            w.style.locked,
            b,
            c,
            w.children.clone(),
        )
    }) else {
        return;
    };

    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * 10.0);
        if ui.checkbox(&mut visible, "").changed() {
            if let Some(w) = tree.widgets.get_mut(&id) {
                w.visible = visible;
            }
        }
        ui.colored_label(bcol, format!("[{}]", badge));
        let lbl = if locked {
            format!("{} [L]", name)
        } else {
            name
        };
        let is_sel = *selected == Some(id);
        if ui.selectable_label(is_sel, lbl).clicked() {
            *selected = Some(id);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if depth > 0 && ui.small_button("x").on_hover_text("Delete").clicked() {
                *to_delete = Some(id);
            }
            if depth > 0 && ui.small_button("+").on_hover_text("Duplicate").clicked() {
                *to_duplicate = Some(id);
            }
        });
    });

    for child_id in children {
        draw_hierarchy_node(
            ui,
            tree,
            child_id,
            depth + 1,
            selected,
            to_delete,
            to_duplicate,
        );
    }
}

/// Visual 3x3 + Stretch Anchor Picker Grid (signature UE5 UMG widget).
pub(super) fn draw_anchor_picker_grid(ui: &mut egui::Ui, anchor: &mut Anchor) {
    let rows = [
        [Anchor::TopLeft, Anchor::TopCenter, Anchor::TopRight],
        [Anchor::CenterLeft, Anchor::Center, Anchor::CenterRight],
        [
            Anchor::BottomLeft,
            Anchor::BottomCenter,
            Anchor::BottomRight,
        ],
    ];
    let labels = [["TL", "TC", "TR"], ["CL", "C", "CR"], ["BL", "BC", "BR"]];
    ui.horizontal(|ui| {
        egui::Grid::new("ue5_umg_anchor_grid")
            .spacing([3.0, 3.0])
            .show(ui, |ui| {
                for r in 0..3 {
                    for c in 0..3 {
                        let a = rows[r][c];
                        let active = *anchor == a;
                        let btn = egui::Button::new(egui::RichText::new(labels[r][c]).size(10.0))
                            .fill(if active {
                                theme::UE5_ACCENT
                            } else {
                                theme::UE5_HEADER
                            });
                        if ui.add_sized([26.0, 20.0], btn).clicked() {
                            *anchor = a;
                        }
                    }
                    ui.end_row();
                }
            });
        ui.vertical(|ui| {
            let stretch_active = *anchor == Anchor::Stretch;
            let sbtn = egui::Button::new("Stretch").fill(if stretch_active {
                theme::UE5_ACCENT
            } else {
                theme::UE5_HEADER
            });
            if ui.add_sized([62.0, 24.0], sbtn).clicked() {
                *anchor = Anchor::Stretch;
            }
            ui.small(format!("{:?}", anchor));
        });
    });
}
