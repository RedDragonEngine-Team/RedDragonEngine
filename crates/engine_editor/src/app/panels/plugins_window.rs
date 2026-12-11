//! Pro-Grade Unreal Engine 5.5-Style Plugins Manager (`app/panels/plugins_window.rs`).
//! 3-Pane UE5 Layout:
//! - Top Bar: Status Filter (`Tutti` / `Attivi` / `Disattivati`), Live Search, Batch Enable/Disable & `+ Nuovo Plugin` Wizard
//! - Left Sidebar: Dynamic Categories with counts + System Status
//! - Center List: Rich selectable Plugin Cards with 52x52 vector icons & instant lifecycle toggle
//! - Right Inspector: Full Plugin Details, Tags, Live Lifecycle Controls & Disk Scaffold Creator

use crate::{theme, ue5_panels, EditorApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PluginStatusFilter {
    All,
    Enabled,
    Disabled,
}

#[derive(Clone)]
struct NewPluginWizard {
    open: bool,
    name: String,
    id: String,
    category: String,
    author: String,
    description: String,
}

impl Default for NewPluginWizard {
    fn default() -> Self {
        Self {
            open: false,
            name: "My Custom Plugin".into(),
            id: "plugin_custom".into(),
            category: "Gameplay".into(),
            author: "Studio".into(),
            description: "Estensione modulare personalizzata per RedDragonEngine.".into(),
        }
    }
}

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
    } else if l.contains("gameplay") {
        Color32::from_rgb(56, 198, 122)
    } else {
        theme::UE5_ACCENT
    }
}

/// Draws a crisp square rounded icon badge using egui's vector painter.
fn paint_plugin_icon_badge(
    ui: &mut egui::Ui,
    size: f32,
    plugin_id: &str,
    category: &str,
    name: &str,
    accent: Color32,
    enabled: bool,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();

    let bg_alpha = if enabled { 52 } else { 22 };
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

    p.rect_filled(rect, Rounding::same((size * 0.18).clamp(6.0, 12.0)), bg);
    p.rect_stroke(
        rect,
        Rounding::same((size * 0.18).clamp(6.0, 12.0)),
        Stroke::new(1.5_f32, border_col),
    );

    let sheen = Rect::from_min_max(
        Pos2::new(rect.left() + 6.0, rect.top() + 3.0),
        Pos2::new(rect.right() - 6.0, rect.top() + 5.0),
    );
    p.rect_filled(
        sheen,
        Rounding::same(2.0),
        Color32::from_rgba_unmultiplied(255, 255, 255, if enabled { 38 } else { 14 }),
    );

    let c = rect.center();
    let sc = size / 56.0;
    let lower_id = plugin_id.to_lowercase();
    let lower_cat = category.to_lowercase();

    if lower_id.contains("prerendered")
        || lower_cat.contains("camera")
        || lower_cat.contains("render")
    {
        let body = Rect::from_center_size(
            c + Vec2::new(-3.0 * sc, 2.0 * sc),
            Vec2::new(22.0 * sc, 15.0 * sc),
        );
        p.rect_stroke(body, Rounding::same(3.0 * sc), Stroke::new(2.0_f32, fg));
        let lens = vec![
            Pos2::new(body.right() + 1.0 * sc, c.y + 2.0 * sc),
            Pos2::new(body.right() + 9.0 * sc, c.y - 4.0 * sc),
            Pos2::new(body.right() + 9.0 * sc, c.y + 8.0 * sc),
        ];
        p.add(egui::Shape::convex_polygon(
            lens,
            Color32::TRANSPARENT,
            Stroke::new(2.0_f32, fg),
        ));
        p.circle_stroke(
            Pos2::new(body.left() + 6.0 * sc, body.top() - 4.0 * sc),
            4.0 * sc,
            Stroke::new(1.8_f32, accent),
        );
        p.circle_stroke(
            Pos2::new(body.right() - 6.0 * sc, body.top() - 4.0 * sc),
            4.0 * sc,
            Stroke::new(1.8_f32, accent),
        );
        p.circle_filled(body.center(), 2.5 * sc, accent);
    } else if lower_id.contains("horror")
        || lower_cat.contains("horror")
        || lower_cat.contains("genre")
    {
        let handle = Rect::from_center_size(
            c + Vec2::new(-8.0 * sc, 5.0 * sc),
            Vec2::new(14.0 * sc, 7.0 * sc),
        );
        p.rect_filled(handle, Rounding::same(2.0 * sc), fg);
        let head = vec![
            Pos2::new(handle.right(), handle.top() - 2.0 * sc),
            Pos2::new(handle.right() + 6.0 * sc, handle.top() - 5.0 * sc),
            Pos2::new(handle.right() + 6.0 * sc, handle.bottom() + 5.0 * sc),
            Pos2::new(handle.right(), handle.bottom() + 2.0 * sc),
        ];
        p.add(egui::Shape::convex_polygon(head, fg, Stroke::NONE));
        let beam = vec![
            Pos2::new(handle.right() + 7.0 * sc, handle.top() - 4.0 * sc),
            Pos2::new(rect.right() - 6.0 * sc, rect.top() + 10.0 * sc),
            Pos2::new(rect.right() - 6.0 * sc, rect.bottom() - 8.0 * sc),
            Pos2::new(handle.right() + 7.0 * sc, handle.bottom() + 4.0 * sc),
        ];
        p.add(egui::Shape::convex_polygon(
            beam,
            Color32::from_rgba_unmultiplied(255, 210, 120, if enabled { 95 } else { 40 }),
            Stroke::NONE,
        ));
    } else {
        let initials: String = name
            .split_whitespace()
            .filter_map(|w| w.chars().next())
            .take(2)
            .collect::<String>()
            .to_uppercase();
        let label = if initials.is_empty() {
            "PL".to_string()
        } else {
            initials
        };
        p.text(
            c,
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(20.0 * sc),
            fg,
        );
    }
}

impl EditorApp {
    pub(crate) fn draw_plugins_manager_window(&mut self, ui_ctx: &egui::Context) {
        let (t, frame) =
            ue5_panels::animate_window_open(ui_ctx, "plugins_manager", self.show_plugins_window);
        if !self.show_plugins_window {
            return;
        }

        let search_id = egui::Id::new("plugins_manager_search_query");
        let cat_id = egui::Id::new("plugins_manager_selected_cat");
        let status_id = egui::Id::new("plugins_manager_status_filter");
        let sel_id = egui::Id::new("plugins_manager_selected_pid");
        let wiz_id = egui::Id::new("plugins_manager_new_wizard");

        let mut search_query =
            ui_ctx.data_mut(|d| d.get_temp::<String>(search_id).unwrap_or_default());
        let mut selected_cat =
            ui_ctx.data_mut(|d| d.get_temp::<String>(cat_id).unwrap_or_else(|| "All".into()));
        let mut status_filter = ui_ctx.data_mut(|d| {
            d.get_temp::<PluginStatusFilter>(status_id)
                .unwrap_or(PluginStatusFilter::All)
        });
        let mut selected_pid =
            ui_ctx.data_mut(|d| d.get_temp::<Option<String>>(sel_id).unwrap_or(None));
        let mut wizard =
            ui_ctx.data_mut(|d| d.get_temp::<NewPluginWizard>(wiz_id).unwrap_or_default());

        let mut open = self.show_plugins_window;
        let scr = ui_ctx.screen_rect();
        let win_w = (scr.width() - 120.0).clamp(780.0, 1020.0);
        let win_h = (scr.height() - 120.0).clamp(480.0, 620.0);

        let mut toggle_req: Option<(String, bool)> = None;
        let mut batch_enable: Option<bool> = None;
        let mut create_plugin_req: Option<NewPluginWizard> = None;

        egui::Window::new("Plugins Manager — RedDragon Modular Extensions")
            .id(egui::Id::new("ue5_plugins_manager_win_v2"))
            .open(&mut open)
            .frame(frame)
            .anchor(Align2::CENTER_CENTER, [0.0, (1.0 - t) * 14.0])
            .fixed_size([win_w, win_h])
            .collapsible(false)
            .resizable(false)
            .show(ui_ctx, |ui| {
                ui.multiply_opacity(t);

                let list = self.plugins.list();
                let total_cnt = list.len();
                let enabled_cnt = list.iter().filter(|(_, e)| *e).count();

                // Ensure a default selected plugin for the right Inspector
                if selected_pid.as_ref().map(|id| !list.iter().any(|(m, _)| &m.id == id)).unwrap_or(true) {
                    selected_pid = list.first().map(|(m, _)| m.id.clone());
                }

                // ─── TOP UE5 COMMAND BAR ───
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Plugins Manager").size(16.0).strong().color(Color32::WHITE));
                    ui.add_space(6.0);
                    egui::Frame::none()
                        .fill(Color32::from_rgb(28, 66, 46))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 2.0))
                        .show(ui, |ui| {
                            ui.colored_label(
                                Color32::from_rgb(108, 235, 152),
                                format!("● {}/{} Attivi", enabled_cnt, total_cnt),
                            );
                        });

                    ui.separator();
                    ui.selectable_value(&mut status_filter, PluginStatusFilter::All, format!("Tutti ({})", total_cnt));
                    ui.selectable_value(&mut status_filter, PluginStatusFilter::Enabled, format!("Attivi ({})", enabled_cnt));
                    ui.selectable_value(
                        &mut status_filter,
                        PluginStatusFilter::Disabled,
                        format!("Disattivati ({})", total_cnt.saturating_sub(enabled_cnt)),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(RichText::new(" + Nuovo Plugin ").color(Color32::WHITE).strong()).fill(theme::UE5_ADD_GREEN))
                            .clicked()
                        {
                            wizard.open = !wizard.open;
                        }
                        if ui.small_button("Disattiva Tutti").clicked() {
                            batch_enable = Some(false);
                        }
                        if ui.small_button("Attiva Tutti").clicked() {
                            batch_enable = Some(true);
                        }
                        ui.add_sized(
                            [185.0, 22.0],
                            egui::TextEdit::singleline(&mut search_query).hint_text("🔍 Cerca plugin, tag, autore..."),
                        );
                    });
                });

                // Optional inline `+ Nuovo Plugin` Scaffold Creator banner
                if wizard.open {
                    ui.add_space(6.0);
                    egui::Frame::none()
                        .fill(Color32::from_rgb(22, 30, 42))
                        .stroke(Stroke::new(1.0_f32, theme::UE5_ACCENT))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.colored_label(theme::UE5_ACCENT, RichText::new("🧩 Crea Nuovo Plugin Modulare (Rust + plugin.json)").strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("✕ Chiudi").clicked() {
                                        wizard.open = false;
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.small("Nome:");
                                ui.add_sized([150.0, 20.0], egui::TextEdit::singleline(&mut wizard.name));
                                ui.small("ID:");
                                ui.add_sized([130.0, 20.0], egui::TextEdit::singleline(&mut wizard.id));
                                ui.small("Categoria:");
                                ui.add_sized([110.0, 20.0], egui::TextEdit::singleline(&mut wizard.category));
                                ui.small("Autore:");
                                ui.add_sized([100.0, 20.0], egui::TextEdit::singleline(&mut wizard.author));
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.small("Descrizione:");
                                ui.add_sized([ui.available_width() - 140.0, 20.0], egui::TextEdit::singleline(&mut wizard.description));
                                if ui
                                    .add(egui::Button::new(RichText::new("✓ Genera su Disco").color(Color32::WHITE).strong()).fill(theme::UE5_ACCENT))
                                    .clicked()
                                {
                                    create_plugin_req = Some(wizard.clone());
                                    wizard.open = false;
                                }
                            });
                        });
                }

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                // Count categories dynamically
                let mut cat_counts: BTreeMap<String, usize> = BTreeMap::new();
                for (m, _) in &list {
                    *cat_counts.entry(m.category.clone()).or_insert(0) += 1;
                }

                let avail_w = ui.available_width();
                let body_h = ui.available_height().max(320.0);
                let sidebar_w = 166.0;
                let inspector_w = 264.0;
                let list_w = (avail_w - sidebar_w - inspector_w - 28.0).max(260.0);

                let q = search_query.trim().to_lowercase();

                // ─── 3-PANE UE5 BODY: SIDEBAR | PLUGIN CARDS | INSPECTOR ───
                ui.horizontal_top(|ui| {
                    // PANE 1: LEFT CATEGORY SIDEBAR
                    egui::Frame::none()
                        .fill(Color32::from_rgb(18, 20, 26))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_min_size(Vec2::new(sidebar_w - 16.0, body_h - 16.0));
                                ui.set_max_size(Vec2::new(sidebar_w - 16.0, body_h - 16.0));

                                ui.label(RichText::new("CATEGORIE").size(10.0).strong().color(Color32::from_rgb(132, 142, 160)));
                                ui.add_space(6.0);

                                if ui
                                    .selectable_label(selected_cat == "All", format!("📦 Tutte ({})", total_cnt))
                                    .clicked()
                                {
                                    selected_cat = "All".into();
                                }
                                ui.add_space(2.0);
                                for (cat, cnt) in &cat_counts {
                                    let acc = category_accent(cat);
                                    ui.horizontal(|ui| {
                                        let (dr, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                        ui.painter().circle_filled(dr.center(), 3.5, acc);
                                        if ui
                                            .selectable_label(selected_cat == *cat, format!("{} ({})", cat, cnt))
                                            .clicked()
                                        {
                                            selected_cat = cat.clone();
                                        }
                                    });
                                }

                                ui.add_space(12.0);
                                ui.separator();
                                ui.add_space(6.0);
                                ui.label(RichText::new("ARCHITETTURA").size(10.0).strong().color(Color32::from_rgb(132, 142, 160)));
                                ui.add_space(4.0);
                                ui.small("• Hot Enable/Disable");
                                ui.small("• Hook Lifecycle Sync");
                                ui.small("• Isolato per Progetto");
                                ui.add_space(6.0);
                                ui.colored_label(Color32::from_gray(125), "Dir: plugins/");
                            });
                        });

                    ui.add_space(8.0);

                    // PANE 2: CENTER SCROLLABLE PLUGIN CARDS
                    ui.vertical(|ui| {
                        ui.set_min_width(list_w);
                        ui.set_max_width(list_w);

                        let filtered: Vec<_> = list
                            .iter()
                            .filter(|(m, en)| {
                                if selected_cat != "All" && m.category != selected_cat {
                                    return false;
                                }
                                match status_filter {
                                    PluginStatusFilter::All => {}
                                    PluginStatusFilter::Enabled if !*en => return false,
                                    PluginStatusFilter::Disabled if *en => return false,
                                    _ => {}
                                }
                                if !q.is_empty()
                                    && !m.name.to_lowercase().contains(&q)
                                    && !m.id.to_lowercase().contains(&q)
                                    && !m.category.to_lowercase().contains(&q)
                                    && !m.description.to_lowercase().contains(&q)
                                    && !m.author.to_lowercase().contains(&q)
                                    && !m.tags.iter().any(|tag| tag.to_lowercase().contains(&q))
                                {
                                    return false;
                                }
                                true
                            })
                            .collect();

                        egui::ScrollArea::vertical()
                            .id_salt("ue5_plugins_cards_scroll")
                            .max_height(body_h - 4.0)
                            .show(ui, |ui| {
                                if filtered.is_empty() {
                                    ui.add_space(24.0);
                                    ui.colored_label(Color32::from_gray(150), "Nessun plugin corrisponde ai filtri attuali.");
                                }
                                for (manifest, enabled) in filtered {
                                    let is_sel = selected_pid.as_deref() == Some(manifest.id.as_str());
                                    let accent = category_accent(&manifest.category);
                                    let card_bg = if is_sel {
                                        Color32::from_rgb(30, 44, 62)
                                    } else if *enabled {
                                        Color32::from_rgb(28, 32, 40)
                                    } else {
                                        Color32::from_rgb(22, 24, 30)
                                    };
                                    let border = if is_sel {
                                        theme::UE5_ACCENT
                                    } else if *enabled {
                                        Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 130)
                                    } else {
                                        Color32::from_rgb(50, 54, 64)
                                    };

                                    let resp = egui::Frame::none()
                                        .fill(card_bg)
                                        .stroke(Stroke::new(if is_sel { 1.6_f32 } else { 1.1_f32 }, border))
                                        .rounding(Rounding::same(8.0))
                                        .inner_margin(egui::Margin::same(10.0))
                                        .show(ui, |ui| {
                                            ui.horizontal_top(|ui| {
                                                paint_plugin_icon_badge(
                                                    ui,
                                                    50.0,
                                                    &manifest.id,
                                                    &manifest.category,
                                                    &manifest.name,
                                                    accent,
                                                    *enabled,
                                                );
                                                ui.add_space(10.0);
                                                ui.vertical(|ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(&manifest.name)
                                                                .size(14.0)
                                                                .strong()
                                                                .color(Color32::WHITE),
                                                        );
                                                        ui.small(RichText::new(format!("v{}", manifest.version)).color(Color32::from_gray(150)));
                                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                            let btn_lbl = if *enabled { "✓ Attivo" } else { "○ Disattivo" };
                                                            let btn_col = if *enabled {
                                                                Color32::from_rgb(36, 138, 76)
                                                            } else {
                                                                Color32::from_rgb(60, 64, 74)
                                                            };
                                                            if ui
                                                                .add_sized(
                                                                    [88.0, 24.0],
                                                                    egui::Button::new(RichText::new(btn_lbl).small().strong()).fill(btn_col),
                                                                )
                                                                .clicked()
                                                            {
                                                                toggle_req = Some((manifest.id.clone(), !*enabled));
                                                            }
                                                        });
                                                    });
                                                    ui.add_space(2.0);
                                                    ui.label(
                                                        RichText::new(&manifest.description)
                                                            .size(11.0)
                                                            .color(Color32::from_rgb(190, 198, 212)),
                                                    );
                                                    ui.add_space(4.0);
                                                    ui.horizontal_wrapped(|ui| {
                                                        egui::Frame::none()
                                                            .fill(Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 45))
                                                            .rounding(Rounding::same(4.0))
                                                            .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                                                            .show(ui, |ui| {
                                                                ui.colored_label(accent, RichText::new(&manifest.category).small().strong());
                                                            });
                                                        for tag in &manifest.tags {
                                                            ui.small(RichText::new(format!("#{}", tag)).color(Color32::from_gray(145)));
                                                        }
                                                    });
                                                });
                                            });
                                        })
                                        .response;

                                    if resp.interact(Sense::click()).clicked() {
                                        selected_pid = Some(manifest.id.clone());
                                    }
                                    ui.add_space(6.0);
                                }
                            });
                    });

                    ui.add_space(8.0);

                    // PANE 3: RIGHT PLUGIN INSPECTOR
                    egui::Frame::none()
                        .fill(Color32::from_rgb(20, 23, 30))
                        .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_min_size(Vec2::new(inspector_w - 20.0, body_h - 20.0));
                                ui.set_max_size(Vec2::new(inspector_w - 20.0, body_h - 20.0));

                                ui.label(RichText::new("DETTAGLI PLUGIN").size(10.0).strong().color(Color32::from_rgb(132, 142, 160)));
                                ui.add_space(8.0);

                                if let Some((manifest, enabled)) = selected_pid
                                    .as_ref()
                                    .and_then(|pid| list.iter().find(|(m, _)| &m.id == pid))
                                {
                                    let accent = category_accent(&manifest.category);
                                    ui.horizontal(|ui| {
                                        paint_plugin_icon_badge(ui, 56.0, &manifest.id, &manifest.category, &manifest.name, accent, *enabled);
                                        ui.add_space(8.0);
                                        ui.vertical(|ui| {
                                            ui.label(RichText::new(&manifest.name).strong().size(14.0).color(Color32::WHITE));
                                            ui.small(format!("Versione {} · Engine {}", manifest.version, manifest.engine_version_req));
                                            let state_lbl = self
                                                .plugins
                                                .lifecycle_state(&manifest.id)
                                                .map(|s| format!("{:?}", s))
                                                .unwrap_or_else(|| if *enabled { "Active".into() } else { "Disabled".into() });
                                            ui.colored_label(
                                                if *enabled { Color32::from_rgb(108, 235, 152) } else { Color32::from_gray(150) },
                                                if *enabled {
                                                    format!("● Attivo in Runtime ({})", state_lbl)
                                                } else {
                                                    format!("○ Disattivato ({})", state_lbl)
                                                },
                                            );
                                        });
                                    });

                                    ui.add_space(8.0);
                                    ui.separator();
                                    ui.add_space(6.0);
                                    ui.label(RichText::new(&manifest.description).size(11.5).color(Color32::from_rgb(205, 212, 224)));
                                    ui.add_space(8.0);

                                    egui::Grid::new("plugin_inspector_meta").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                                        ui.small("Plugin ID:");
                                        ui.small(RichText::new(&manifest.id).color(Color32::WHITE));
                                        ui.end_row();
                                        ui.small("Categoria:");
                                        ui.colored_label(accent, &manifest.category);
                                        ui.end_row();
                                        ui.small("Autore:");
                                        ui.small(RichText::new(&manifest.author).color(Color32::WHITE));
                                        ui.end_row();
                                        if !manifest.dependencies.is_empty() {
                                            ui.small("Dipendenze:");
                                            ui.small(
                                                RichText::new(manifest.dependencies.join(", "))
                                                    .color(Color32::from_rgb(186, 206, 238)),
                                            );
                                            ui.end_row();
                                        }
                                    });

                                    if !manifest.tags.is_empty() {
                                        ui.add_space(8.0);
                                        ui.label(RichText::new("TAG & CAPACITÀ").size(9.5).strong().color(Color32::from_rgb(132, 142, 160)));
                                        ui.add_space(3.0);
                                        ui.horizontal_wrapped(|ui| {
                                            for tag in &manifest.tags {
                                                egui::Frame::none()
                                                    .fill(Color32::from_rgb(32, 37, 48))
                                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(56, 64, 80)))
                                                    .rounding(Rounding::same(4.0))
                                                    .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                                    .show(ui, |ui| {
                                                        ui.add(egui::Label::new(RichText::new(format!("#{}", tag)).small()).extend());
                                                    });
                                            }
                                        });
                                    }

                                    ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                                        let w_btn = inspector_w - 24.0;
                                        let (lbl, col) = if *enabled {
                                            ("Disattiva Plugin", Color32::from_rgb(148, 52, 56))
                                        } else {
                                            ("✓ Attiva Plugin", theme::UE5_ADD_GREEN)
                                        };
                                        if ui
                                            .add_sized([w_btn, 30.0], egui::Button::new(RichText::new(lbl).color(Color32::WHITE).strong()).fill(col))
                                            .clicked()
                                        {
                                            toggle_req = Some((manifest.id.clone(), !*enabled));
                                        }
                                        ui.add_space(4.0);
                                        if ui.add_sized([w_btn, 24.0], egui::Button::new("📋 Copia ID Plugin")).clicked() {
                                            ui.ctx().copy_text(manifest.id.clone());
                                            self.show_toast(format!("📋 Copiato ID '{}'", manifest.id));
                                        }
                                    });
                                } else {
                                    ui.colored_label(Color32::from_gray(140), "Seleziona un plugin dalla lista per ispezionarne i dettagli.");
                                }
                            });
                        });
                });

                // Execute live plugin lifecycle toggles (with EngineContext + Reflection Sync!)
                if let Some((pid, next_en)) = toggle_req {
                    if self.plugins.set_enabled_with_ctx(&pid, next_en, &self.ctx) {
                        self.ctx.reflection.write().sync_from_plugin_manager(&self.plugins);
                        self.show_toast(format!(
                            "🧩 Plugin '{}' {}",
                            pid,
                            if next_en { "Attivato" } else { "Disattivato" }
                        ));
                    } else {
                        self.show_toast(format!("Plugin '{}' non trovato", pid));
                    }
                }
                if let Some(en_all) = batch_enable {
                    let ids: Vec<String> = self.plugins.list().into_iter().map(|(m, _)| m.id).collect();
                    for pid in &ids {
                        let _ = self.plugins.set_enabled_with_ctx(pid, en_all, &self.ctx);
                    }
                    self.ctx.reflection.write().sync_from_plugin_manager(&self.plugins);
                    self.show_toast(if en_all {
                        format!("✓ Attivati tutti i {} plugin", ids.len())
                    } else {
                        format!("○ Disattivati tutti i {} plugin", ids.len())
                    });
                }
                if let Some(wiz) = create_plugin_req {
                    let safe_id: String = wiz
                        .id
                        .trim()
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c.to_ascii_lowercase() } else { '_' })
                        .collect();
                    let safe_id = if safe_id.is_empty() { "plugin_custom".into() } else { safe_id };
                    let pdir = std::path::Path::new("plugins").join(&safe_id);
                    let _ = std::fs::create_dir_all(pdir.join("src"));
                    let manifest_json = serde_json::json!({
                        "id": safe_id,
                        "name": wiz.name.trim(),
                        "version": "0.1.0",
                        "category": wiz.category.trim(),
                        "author": wiz.author.trim(),
                        "description": wiz.description.trim(),
                        "tags": [wiz.category.trim().to_lowercase(), "custom"]
                    });
                    let _ = std::fs::write(
                        pdir.join("plugin.json"),
                        serde_json::to_string_pretty(&manifest_json).unwrap_or_default(),
                    );
                    let lib_rs = format!(
                        "//! {} — Modular RedDragonEngine Plugin\nuse engine_core::{{EngineContext, plugin::{{EnginePlugin, PluginManifest}}}};\n\npub struct CustomPlugin;\n\nimpl EnginePlugin for CustomPlugin {{\n    fn manifest(&self) -> PluginManifest {{\n        PluginManifest {{\n            id: {:?}.into(),\n            name: {:?}.into(),\n            version: \"0.1.0\".into(),\n            category: {:?}.into(),\n            author: {:?}.into(),\n            description: {:?}.into(),\n            tags: vec![\"custom\".into()],\n            ..PluginManifest::default()\n        }}\n    }}\n    fn on_enable(&mut self, ctx: &EngineContext) {{\n        ctx.logger.info(\"Plugin\", \"Enabled {}\");\n    }}\n}}\n",
                        wiz.name.trim(), safe_id, wiz.name.trim(), wiz.category.trim(), wiz.author.trim(), wiz.description.trim(), safe_id
                    );
                    let _ = std::fs::write(pdir.join("src").join("lib.rs"), lib_rs);
                    self.show_toast(format!("✓ Generato scaffold plugin in plugins/{}/", safe_id));
                }
            });

        ui_ctx.data_mut(|d| {
            d.insert_temp(search_id, search_query);
            d.insert_temp(cat_id, selected_cat);
            d.insert_temp(status_id, status_filter);
            d.insert_temp(sel_id, selected_pid);
            d.insert_temp(wiz_id, wizard);
        });
        self.show_plugins_window = open;
    }
}
