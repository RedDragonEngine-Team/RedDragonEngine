//! Modern UE5-Style Plugins Manager Window (`app/panels/plugins_window.rs`).
//! Features crisp 56x56px fixed-size vector-drawn icon badges, category accent colors,
//! independent live search, status badges, tag pills, and instant Enable/Disable toggles.

use crate::{theme, ue5_panels, EditorApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};

fn category_accent(cat: &str) -> Color32 {
    let l = cat.to_lowercase();
    if l.contains("render") || l.contains("camera") {
        Color32::from_rgb(44, 152, 224)
    } else if l.contains("genre") || l.contains("horror") {
        Color32::from_rgb(212, 74, 86)
    } else if l.contains("audio") {
        Color32::from_rgb(48, 186, 168)
    } else if l.contains("ai") {
        Color32::from_rgb(154, 92, 232)
    } else {
        theme::UE5_ACCENT
    }
}

/// Draws a crisp 56x56px rounded icon badge using egui's vector painter so it never stretches
/// horizontally and never renders missing-glyph tofu boxes (`□`).
fn paint_plugin_icon_badge(ui: &mut egui::Ui, plugin_id: &str, category: &str, name: &str, accent: Color32, enabled: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(56.0, 56.0), Sense::hover());
    let p = ui.painter();

    let bg_alpha = if enabled { 48 } else { 22 };
    let bg = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), bg_alpha);
    let border_col = if enabled {
        accent
    } else {
        Color32::from_rgb(76, 82, 96)
    };
    let fg = if enabled {
        Color32::WHITE
    } else {
        Color32::from_rgb(150, 156, 168)
    };

    p.rect_filled(rect, Rounding::same(10.0), bg);
    p.rect_stroke(rect, Rounding::same(10.0), Stroke::new(1.5_f32, border_col));

    // Subtle top sheen bar inside the badge
    let sheen = Rect::from_min_max(
        Pos2::new(rect.left() + 6.0, rect.top() + 3.0),
        Pos2::new(rect.right() - 6.0, rect.top() + 5.0),
    );
    p.rect_filled(
        sheen,
        Rounding::same(2.0),
        Color32::from_rgba_unmultiplied(255, 255, 255, if enabled { 35 } else { 14 }),
    );

    let c = rect.center();
    let lower_id = plugin_id.to_lowercase();
    let lower_cat = category.to_lowercase();

    if lower_id.contains("prerendered") || lower_cat.contains("camera") || lower_cat.contains("render") {
        // Vector Cinema Camera / Fixed-Angle Lens icon
        let body = Rect::from_center_size(c + Vec2::new(-3.0, 2.0), Vec2::new(22.0, 15.0));
        p.rect_stroke(body, Rounding::same(3.0), Stroke::new(2.0_f32, fg));
        // Lens triangle on right
        let lens = vec![
            Pos2::new(body.right() + 1.0, c.y + 2.0),
            Pos2::new(body.right() + 9.0, c.y - 4.0),
            Pos2::new(body.right() + 9.0, c.y + 8.0),
        ];
        p.add(egui::Shape::convex_polygon(lens, Color32::TRANSPARENT, Stroke::new(2.0_f32, fg)));
        // Film reels on top
        p.circle_stroke(Pos2::new(body.left() + 6.0, body.top() - 4.0), 4.0, Stroke::new(1.8_f32, accent));
        p.circle_stroke(Pos2::new(body.right() - 6.0, body.top() - 4.0), 4.0, Stroke::new(1.8_f32, accent));
        // Inner lens dot
        p.circle_filled(body.center(), 2.5, accent);
    } else if lower_id.contains("horror") || lower_cat.contains("horror") || lower_cat.contains("genre") {
        // Vector Flashlight + Light Cone icon
        let handle = Rect::from_center_size(c + Vec2::new(-8.0, 5.0), Vec2::new(14.0, 7.0));
        p.rect_filled(handle, Rounding::same(2.0), fg);
        let head = vec![
            Pos2::new(handle.right(), handle.top() - 2.0),
            Pos2::new(handle.right() + 6.0, handle.top() - 5.0),
            Pos2::new(handle.right() + 6.0, handle.bottom() + 5.0),
            Pos2::new(handle.right(), handle.bottom() + 2.0),
        ];
        p.add(egui::Shape::convex_polygon(head, fg, Stroke::NONE));
        // Glowing beam cone
        let beam = vec![
            Pos2::new(handle.right() + 7.0, handle.top() - 4.0),
            Pos2::new(rect.right() - 6.0, rect.top() + 10.0),
            Pos2::new(rect.right() - 6.0, rect.bottom() - 8.0),
            Pos2::new(handle.right() + 7.0, handle.bottom() + 4.0),
        ];
        p.add(egui::Shape::convex_polygon(
            beam,
            Color32::from_rgba_unmultiplied(255, 210, 120, if enabled { 95 } else { 40 }),
            Stroke::NONE,
        ));
    } else {
        // Crisp 2-letter monogram fallback for any custom plugin
        let initials: String = name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let label = if initials.is_empty() { "PL".to_string() } else { initials };
        p.text(c, Align2::CENTER_CENTER, label, FontId::proportional(20.0), fg);
    }
}

impl EditorApp {
    pub(crate) fn draw_plugins_manager_window(&mut self, ui_ctx: &egui::Context) {
        let (t, frame) = ue5_panels::animate_window_open(ui_ctx, "plugins_manager", self.show_plugins_window);
        if !self.show_plugins_window {
            return;
        }

        let search_id = egui::Id::new("plugins_manager_search_query");
        let mut search_query = ui_ctx.data_mut(|d| d.get_temp::<String>(search_id).unwrap_or_default());

        let mut open = self.show_plugins_window;
        egui::Window::new("Plugins Manager — Modular Engine Extensions")
            .open(&mut open)
            .frame(frame)
            .default_size([760.0, 480.0])
            .min_width(600.0)
            .resizable(true)
            .show(ui_ctx, |ui| {
                ui.multiply_opacity(t);

                let list = self.plugins.list();
                let enabled_cnt = list.iter().filter(|(_, e)| *e).count();

                // Header banner with stats + independent search box
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Installed Plugins").size(16.0).strong().color(Color32::WHITE));
                    ui.add_space(8.0);
                    egui::Frame::none()
                        .fill(Color32::from_rgb(32, 68, 48))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                        .show(ui, |ui| {
                            ui.colored_label(
                                Color32::from_rgb(108, 235, 152),
                                format!("● {}/{} Active", enabled_cnt, list.len()),
                            );
                        });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_sized(
                            [220.0, 22.0],
                            egui::TextEdit::singleline(&mut search_query).hint_text("Search plugins..."),
                        );
                    });
                });
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                let q = search_query.trim().to_lowercase();
                let mut toggle_req: Option<(String, bool)> = None;

                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (manifest, enabled) in list {
                        if !q.is_empty()
                            && !manifest.name.to_lowercase().contains(&q)
                            && !manifest.category.to_lowercase().contains(&q)
                            && !manifest.description.to_lowercase().contains(&q)
                            && !manifest.tags.iter().any(|t| t.to_lowercase().contains(&q))
                        {
                            continue;
                        }
                        let accent = category_accent(&manifest.category);
                        let card_bg = if enabled {
                            Color32::from_rgb(30, 34, 42)
                        } else {
                            Color32::from_rgb(24, 26, 31)
                        };
                        let border = if enabled {
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150)
                        } else {
                            Color32::from_rgb(52, 56, 66)
                        };

                        egui::Frame::none()
                            .fill(card_bg)
                            .stroke(Stroke::new(1.2_f32, border))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(egui::Margin::same(12.0))
                            .show(ui, |ui| {
                                ui.horizontal_top(|ui| {
                                    // Fixed-size 56x56px vector icon badge (never stretches!)
                                    paint_plugin_icon_badge(
                                        ui,
                                        &manifest.id,
                                        &manifest.category,
                                        &manifest.name,
                                        accent,
                                        enabled,
                                    );

                                    ui.add_space(12.0);

                                    // Plugin details column filling remaining card width
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&manifest.name)
                                                    .size(15.0)
                                                    .strong()
                                                    .color(Color32::WHITE),
                                            );
                                            egui::Frame::none()
                                                .fill(Color32::from_rgb(44, 48, 58))
                                                .rounding(Rounding::same(4.0))
                                                .inner_margin(egui::Margin::symmetric(6.0, 1.0))
                                                .show(ui, |ui| {
                                                    ui.small(format!("v{}", manifest.version));
                                                });
                                            egui::Frame::none()
                                                .fill(Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 50))
                                                .rounding(Rounding::same(4.0))
                                                .inner_margin(egui::Margin::symmetric(6.0, 1.0))
                                                .show(ui, |ui| {
                                                    ui.colored_label(
                                                        accent,
                                                        RichText::new(&manifest.category).small().strong(),
                                                    );
                                                });

                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                let btn_lbl = if enabled { "✓ Enabled" } else { "○ Disabled" };
                                                let btn_col = if enabled {
                                                    Color32::from_rgb(36, 138, 76)
                                                } else {
                                                    Color32::from_rgb(62, 66, 76)
                                                };
                                                if ui
                                                    .add_sized(
                                                        [96.0, 26.0],
                                                        egui::Button::new(RichText::new(btn_lbl).strong()).fill(btn_col),
                                                    )
                                                    .clicked()
                                                {
                                                    toggle_req = Some((manifest.id.clone(), !enabled));
                                                }
                                            });
                                        });

                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(&manifest.description)
                                                .color(Color32::from_rgb(196, 202, 214)),
                                        );
                                        ui.add_space(6.0);

                                        ui.horizontal_wrapped(|ui| {
                                            ui.small(
                                                RichText::new(format!(
                                                    "Author: {}  •  ID: {}",
                                                    manifest.author, manifest.id
                                                ))
                                                .color(Color32::GRAY),
                                            );
                                            for tag in &manifest.tags {
                                                egui::Frame::none()
                                                    .fill(Color32::from_rgb(38, 42, 52))
                                                    .rounding(Rounding::same(4.0))
                                                    .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                                                    .show(ui, |ui| {
                                                        ui.small(format!("#{}", tag));
                                                    });
                                            }
                                        });
                                    });
                                });
                            });
                        ui.add_space(8.0);
                    }
                });

                if let Some((pid, next_en)) = toggle_req {
                    if self.plugins.set_enabled(&pid, next_en) {
                        self.show_toast(format!(
                            "Plugin '{}' {}",
                            pid,
                            if next_en { "Enabled" } else { "Disabled" }
                        ));
                    } else {
                        self.show_toast(format!("Plugin '{}' not found", pid));
                    }
                }
            });

        ui_ctx.data_mut(|d| d.insert_temp(search_id, search_query));
        self.show_plugins_window = open;
    }
}
