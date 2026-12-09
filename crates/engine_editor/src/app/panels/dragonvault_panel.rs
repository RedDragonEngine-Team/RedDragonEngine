//! DragonVault — Local-First Creative Asset & Content Platform Window (`app/panels/dragonvault_panel.rs`).
//!
//! Real interactive editor window backed directly by `engine_assets::dragonvault::DragonVaultIndex`:
//! - Top bar: Live search, provider filter (`All` / `Official` / `Project` / `Installed Packs`),
//!   sort selector, Grid/List toggle, and Refresh Index button.
//! - Left sidebar: Dynamic categories with live counts, Favorites filter, and Registered Type summary.
//! - Center view: Responsive Content Cards / List rows displaying stable `ContentId`, title, category,
//!   version, provider badge, and favorite toggle (never loads heavy binary payloads while browsing!).
//! - Right detail drawer: Full metadata, live Compatibility Inspector, transitive dependency closure
//!   (Selective Packaging preview), and interactive actions: **Add to Scene**, **Create Variant**,
//!   and **Toggle Favorite**.

use crate::{theme, ue5_panels, EditorApp};
use egui::{Color32, RichText, Rounding, Stroke, Vec2};
use engine_assets::dragonvault::{
    inspect_compatibility, open_default_dragonvault, resolve_selective_package_closure,
    ContentMetadata, DragonVaultIndex, UserCollections, VaultQuery, VaultSortOrder,
};
use engine_core::plugin_sdk::SemVer;
use engine_core::world::{Entity, Transform};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum VaultViewMode {
    #[default]
    Grid,
    List,
}

#[derive(Default)]
pub(crate) struct DragonVaultPanelState {
    pub(crate) index: Option<DragonVaultIndex>,
    pub(crate) collections: UserCollections,
    pub(crate) search_text: String,
    pub(crate) selected_category: Option<String>,
    pub(crate) selected_provider: Option<String>,
    pub(crate) favorites_only: bool,
    pub(crate) view_mode: VaultViewMode,
    pub(crate) sort: VaultSortOrder,
    pub(crate) selected_asset_id: Option<String>,
    pub(crate) status_note: String,
}

impl DragonVaultPanelState {
    pub(crate) fn ensure_loaded(&mut self, project_dir: &std::path::Path) {
        if self.index.is_some() {
            return;
        }
        self.reload(project_dir);
    }

    pub(crate) fn reload(&mut self, project_dir: &std::path::Path) {
        let proj_content = project_dir.join("content");
        match open_default_dragonvault(Some(&proj_content)) {
            Ok(idx) => {
                self.status_note = format!(
                    "Indexed {} assets across {} content types (Offline-First)",
                    idx.len(),
                    idx.type_registry.all_types().len()
                );
                self.index = Some(idx);
            }
            Err(e) => {
                self.status_note = format!("DragonVault scan error: {}", e);
                self.index = Some(DragonVaultIndex::new());
            }
        }
    }
}

fn category_color(cat: &str) -> Color32 {
    match cat {
        "VFX" => Color32::from_rgb(245, 132, 48),
        "Skills & Abilities" => Color32::from_rgb(164, 96, 242),
        "Materials" => Color32::from_rgb(48, 178, 224),
        "Audio" | "Music" => Color32::from_rgb(56, 198, 134),
        _ => theme::UE5_ACCENT,
    }
}

impl EditorApp {
    pub(crate) fn draw_dragonvault_window(&mut self, ui_ctx: &egui::Context) {
        let (t, frame) = ue5_panels::animate_window_open(ui_ctx, "dragonvault_window", self.show_dragonvault_window);
        if !self.show_dragonvault_window {
            return;
        }
        let proj_dir = self.current_project.project_dir();
        self.dragonvault_state.ensure_loaded(&proj_dir);

        let mut open = self.show_dragonvault_window;
        let mut spawn_request: Option<ContentMetadata> = None;
        let mut variant_request: Option<ContentMetadata> = None;

        egui::Window::new("DragonVault — Universal Content Library (Offline-First)")
            .id(egui::Id::new("dragonvault_window"))
            .open(&mut open)
            .default_size(Vec2::new(1140.0, 680.0))
            .min_size(Vec2::new(780.0, 460.0))
            .frame(frame)
            .show(ui_ctx, |ui| {
                ui.multiply_opacity(t);

                // ── Top Bar ──────────────────────────────────────────────────────
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Search:").strong());
                    ui.add(
                        egui::TextEdit::singleline(&mut self.dragonvault_state.search_text)
                            .hint_text("Filter by name, id, tag, category...")
                            .desired_width(260.0),
                    );

                    ui.separator();
                    for (label, prov) in [
                        ("All", None),
                        ("Official", Some("official")),
                        ("Project", Some("project")),
                        ("Installed", Some("installed_packs")),
                    ] {
                        let active = self.dragonvault_state.selected_provider.as_deref() == prov;
                        if ui.selectable_label(active, label).clicked() {
                            self.dragonvault_state.selected_provider = prov.map(String::from);
                        }
                    }

                    ui.separator();
                    ui.selectable_value(&mut self.dragonvault_state.view_mode, VaultViewMode::Grid, "Grid");
                    ui.selectable_value(&mut self.dragonvault_state.view_mode, VaultViewMode::List, "List");

                    ui.separator();
                    egui::ComboBox::from_id_salt("dv_sort")
                        .selected_text(match self.dragonvault_state.sort {
                            VaultSortOrder::Relevance => "Relevance",
                            VaultSortOrder::TitleAsc => "Title A-Z",
                            VaultSortOrder::TitleDesc => "Title Z-A",
                            VaultSortOrder::SizeAsc => "Smallest",
                            VaultSortOrder::SizeDesc => "Largest",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.dragonvault_state.sort, VaultSortOrder::Relevance, "Relevance");
                            ui.selectable_value(&mut self.dragonvault_state.sort, VaultSortOrder::TitleAsc, "Title A-Z");
                            ui.selectable_value(&mut self.dragonvault_state.sort, VaultSortOrder::TitleDesc, "Title Z-A");
                            ui.selectable_value(&mut self.dragonvault_state.sort, VaultSortOrder::SizeAsc, "Smallest");
                            ui.selectable_value(&mut self.dragonvault_state.sort, VaultSortOrder::SizeDesc, "Largest");
                        });

                    if ui.button("Refresh").clicked() {
                        self.dragonvault_state.reload(&proj_dir);
                    }
                });

                ui.label(
                    RichText::new(&self.dragonvault_state.status_note)
                        .size(10.5)
                        .color(Color32::from_rgb(148, 166, 192)),
                );
                ui.separator();

                let Some(index) = self.dragonvault_state.index.as_ref() else {
                    return;
                };

                let cat_counts = index.category_counts();
                let query = VaultQuery {
                    text: self.dragonvault_state.search_text.clone(),
                    category: self.dragonvault_state.selected_category.clone(),
                    provider: self.dragonvault_state.selected_provider.clone(),
                    sort: self.dragonvault_state.sort,
                    offset: 0,
                    limit: 120,
                    ..Default::default()
                };
                let page = index.search(&query);
                let items: Vec<ContentMetadata> = if self.dragonvault_state.favorites_only {
                    page.items
                        .into_iter()
                        .filter(|m| self.dragonvault_state.collections.favorites.contains(&m.id))
                        .collect()
                } else {
                    page.items
                };

                // ── 3-Pane Body ──────────────────────────────────────────────────
                ui.columns(3, |cols| {
                    // Left: Categories & Collections
                    cols[0].set_max_width(210.0);
                    cols[0].heading("Categories");
                    egui::ScrollArea::vertical().id_salt("dv_cats").show(&mut cols[0], |ui| {
                        let all_active = self.dragonvault_state.selected_category.is_none()
                            && !self.dragonvault_state.favorites_only;
                        if ui
                            .selectable_label(all_active, format!("All Content ({})", index.len()))
                            .clicked()
                        {
                            self.dragonvault_state.selected_category = None;
                            self.dragonvault_state.favorites_only = false;
                        }
                        if ui
                            .selectable_label(
                                self.dragonvault_state.favorites_only,
                                format!("Favorites ({})", self.dragonvault_state.collections.favorites.len()),
                            )
                            .clicked()
                        {
                            self.dragonvault_state.favorites_only = !self.dragonvault_state.favorites_only;
                        }
                        ui.separator();
                        for (cat, count) in &cat_counts {
                            let sel = self.dragonvault_state.selected_category.as_deref() == Some(cat.as_str());
                            if ui.selectable_label(sel, format!("{} ({})", cat, count)).clicked() {
                                self.dragonvault_state.selected_category = Some(cat.clone());
                                self.dragonvault_state.favorites_only = false;
                            }
                        }
                    });

                    // Center: Cards / List
                    cols[1].heading(format!("Catalog ({} matches)", items.len()));
                    egui::ScrollArea::vertical().id_salt("dv_items").show(&mut cols[1], |ui| {
                        for item in &items {
                            let selected = self.dragonvault_state.selected_asset_id.as_deref() == Some(item.id.as_str());
                            let accent = category_color(&item.category);
                            let fav = self.dragonvault_state.collections.favorites.contains(&item.id);
                            let border = if selected {
                                Stroke::new(1.8_f32, accent)
                            } else {
                                Stroke::new(1.0_f32, Color32::from_rgb(54, 62, 74))
                            };
                            let fill = if selected {
                                Color32::from_rgb(36, 44, 58)
                            } else {
                                Color32::from_rgb(26, 30, 38)
                            };
                            egui::Frame::none()
                                .fill(fill)
                                .stroke(border)
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let badge = if fav { "★" } else { "☆" };
                                        if ui.small_button(badge).clicked() {
                                            self.dragonvault_state.collections.toggle_favorite(&item.id);
                                        }
                                        if ui
                                            .selectable_label(
                                                selected,
                                                RichText::new(&item.title).strong().color(Color32::WHITE),
                                            )
                                            .clicked()
                                        {
                                            self.dragonvault_state.selected_asset_id = Some(item.id.clone());
                                            self.dragonvault_state.collections.record_recent(&item.id);
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            ui.label(RichText::new(&item.category).size(10.0).color(accent));
                                        });
                                    });
                                    if self.dragonvault_state.view_mode == VaultViewMode::Grid {
                                        ui.label(
                                            RichText::new(&item.id)
                                                .size(9.5)
                                                .monospace()
                                                .color(Color32::from_rgb(138, 152, 174)),
                                        );
                                        ui.label(
                                            RichText::new(&item.short_description)
                                                .size(10.5)
                                                .color(Color32::from_rgb(186, 194, 206)),
                                        );
                                    }
                                });
                            ui.add_space(4.0);
                        }
                    });

                    // Right: Asset Detail Drawer
                    cols[2].heading("Asset Inspector");
                    egui::ScrollArea::vertical().id_salt("dv_detail").show(&mut cols[2], |ui| {
                        let Some(sel_id) = self.dragonvault_state.selected_asset_id.as_deref() else {
                            ui.label("Select any DragonVault asset to inspect metadata, dependencies, and actions.");
                            return;
                        };
                        let Some(meta) = index.get(sel_id) else {
                            ui.label("Selected asset no longer indexed.");
                            return;
                        };

                        ui.label(RichText::new(&meta.title).size(15.0).strong().color(Color32::WHITE));
                        ui.label(RichText::new(&meta.id).monospace().size(10.5).color(Color32::from_rgb(130, 178, 240)));
                        ui.add_space(4.0);
                        ui.label(&meta.description);
                        ui.separator();

                        ui.label(format!("Type: {}  |  Category: {} / {}", meta.content_type, meta.category, meta.subcategory));
                        ui.label(format!(
                            "Version: {}.{}.{}  |  License: {}  |  Provider: {}",
                            meta.version.major, meta.version.minor, meta.version.patch, meta.license, meta.source_provider
                        ));
                        ui.label(format!("Payload Size: {} bytes", meta.size_bytes));
                        if let Some(base) = &meta.base_asset_id {
                            ui.label(RichText::new(format!("Variant of: {}", base)).color(Color32::from_rgb(112, 214, 154)));
                        }
                        if !meta.tags.is_empty() {
                            ui.label(format!("Tags: {}", meta.tags.join(", ")));
                        }

                        // Live Compatibility & Selective Packaging Closure
                        let caps: HashSet<String> = [
                            "render.vfx", "render.vulkan", "render.pbr", "gameplay.gas", "ui.core", "audio.core",
                        ]
                        .into_iter()
                        .map(String::from)
                        .collect();
                        if let Ok(compat) = inspect_compatibility(index, sel_id, &SemVer::new(0, 2, 0), &caps) {
                            let badge = if compat.compatible {
                                RichText::new("✓ Compatible with current engine").color(Color32::from_rgb(76, 216, 132))
                            } else {
                                RichText::new("⚠ Compatibility issues detected").color(Color32::from_rgb(240, 176, 64))
                            };
                            ui.label(badge);
                        }

                        let closure = resolve_selective_package_closure(index, &[meta.id.clone()]);
                        ui.separator();
                        ui.label(RichText::new("Selective Packaging Closure:").strong());
                        ui.label(format!(
                            "Includes {} asset(s) ({} bytes) — excludes {} unused catalog items",
                            closure.included_ids.len(),
                            closure.total_included_bytes,
                            closure.excluded_catalog_count
                        ));
                        for dep_id in &closure.included_ids {
                            if dep_id != &meta.id {
                                ui.label(RichText::new(format!("  • {}", dep_id)).size(10.0).monospace());
                            }
                        }

                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("+ Add to Scene").clicked() {
                                spawn_request = Some(meta.clone());
                            }
                            if ui.button("Create Variant").clicked() {
                                variant_request = Some(meta.clone());
                            }
                        });
                    });
                });
            });

        self.show_dragonvault_window = open;

        // Execute deferred actions cleanly outside borrow of `dragonvault_state`
        if let Some(meta) = spawn_request {
            let mut w = self.ctx.world.write();
            let mut e = Entity::new(format!("Vault_{}", meta.title));
            e.transform = Transform {
                position: glam::Vec3::new(0.0, 1.0, 0.0),
                ..Transform::default()
            };
            e.tags.insert(format!("dragonvault:{}", meta.id));
            e.tags.insert(format!("content_type:{}", meta.content_type));
            w.spawn(e);
            drop(w);
            self.project_dirty = true;
            self.show_toast(&format!("DragonVault: spawned '{}' ({}) into scene", meta.title, meta.id));
        }

        if let Some(meta) = variant_request {
            if let Some(idx) = self.dragonvault_state.index.as_mut() {
                let mut v = meta.clone();
                let n = idx.len() + 1;
                v.id = format!("project.variant.{}.v{}", meta.content_type, n);
                v.title = format!("{} (Variant #{})", meta.title, n);
                v.base_asset_id = Some(meta.id.clone());
                v.source_provider = "project".to_string();
                if idx.upsert(v.clone()).is_ok() {
                    self.dragonvault_state.selected_asset_id = Some(v.id.clone());
                    self.show_toast(&format!("DragonVault: created lightweight variant '{}'", v.id));
                }
            }
        }
    }
}
