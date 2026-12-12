//! UE5 Modular Side Panels: Place Actors (Left), World Outliner (Far-Right) & Details Inspector (Inner-Right).

use crate::docking::{self, DockPanelId, DockZone};
use crate::{
    theme, ue5_panels, DetachablePanel, DraggedAsset, EditorApp, EditorMode, PlaceActorKind,
};
use egui::Color32;
use engine_core::prefab::Prefab;
use engine_core::world::{Entity, EntityId, LightKind, Transform};
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use engine_world::blockout::{bevel_polygon_2d, extrude_polygon, round_mesh_vertices};
use engine_world::geo_lidar::import_lidar_xyz_to_terrain;
use engine_world::terrain::TerrainBrush;
use glam::{Quat, Vec3};
use serde_json::json;

#[cfg(test)]
#[path = "side_panels_tests.rs"]
mod tests;

impl EditorApp {
    fn is_dock_panel_visible(&self, panel: DockPanelId) -> bool {
        match panel {
            DockPanelId::PlaceActors => {
                self.show_place_actors && !self.is_panel_external(DetachablePanel::PlaceActors)
            }
            DockPanelId::Outliner => {
                self.show_outliner && !self.is_panel_external(DetachablePanel::Outliner)
            }
            DockPanelId::Details => {
                self.show_details && !self.is_panel_external(DetachablePanel::Details)
            }
            DockPanelId::ContentBrowser => false, // Managed by bottom_drawer.rs
        }
    }

    fn apply_dock_tab_action(&mut self, panel: DockPanelId, act: docking::DockTabAction) {
        if act.hide_panel {
            match panel {
                DockPanelId::PlaceActors => self.show_place_actors = false,
                DockPanelId::Outliner => self.show_outliner = false,
                DockPanelId::Details => self.show_details = false,
                DockPanelId::ContentBrowser => self.show_bottom_drawer = false,
            }
        }
        if act.pop_out_os {
            let dp = match panel {
                DockPanelId::PlaceActors => Some(DetachablePanel::PlaceActors),
                DockPanelId::Outliner => Some(DetachablePanel::Outliner),
                DockPanelId::Details => Some(DetachablePanel::Details),
                DockPanelId::ContentBrowser => None,
            };
            if let Some(dp) = dp {
                self.pending_popouts.push(dp);
            }
        }
        if act.toggle_sidebar {
            self.dock_layout.toggle_sidebar(panel);
            let z = self.dock_layout.zone(panel);
            self.sync_legacy_floating_flag(panel, z == DockZone::Floating);
            self.show_toast(format!("📌 '{}' -> {:?}", panel.label(), z));
        }
        if let Some(nz) = act.new_zone {
            self.dock_layout.set_zone(panel, nz);
            self.sync_legacy_floating_flag(panel, nz == DockZone::Floating);
            self.show_toast(format!("⚓ '{}' -> {:?}", panel.label(), nz));
        }
        if act.start_drag {
            if self.dock_layout.zone(panel) != DockZone::Floating {
                self.dock_layout.set_zone(panel, DockZone::Floating);
                self.sync_legacy_floating_flag(panel, true);
            }
            self.dock_layout.dragging_panel = Some(panel);
        }
    }

    fn sync_legacy_floating_flag(&mut self, panel: DockPanelId, floating: bool) {
        match panel {
            DockPanelId::PlaceActors => self.place_actors_floating = floating,
            DockPanelId::Outliner => self.outliner_floating = floating,
            DockPanelId::Details => self.details_floating = floating,
            DockPanelId::ContentBrowser => self.content_floating = floating,
        }
    }

    fn draw_dock_panel_body(&mut self, ui: &mut egui::Ui, panel: DockPanelId, level_name: &str) {
        match panel {
            DockPanelId::PlaceActors => self.draw_place_actors_contents(ui),
            DockPanelId::Outliner => self.draw_outliner_contents(ui, level_name),
            DockPanelId::Details => self.draw_details_contents(ui),
            DockPanelId::ContentBrowser => {}
        }
    }

    pub(crate) fn draw_side_panels(&mut self, ui_ctx: &egui::Context, level_name: &str) {
        let side_panels = [
            DockPanelId::PlaceActors,
            DockPanelId::Outliner,
            DockPanelId::Details,
        ];

        // 1. LEFT & RIGHT UE5 VERTICAL SIDEBAR RAILS (for pinned/auto-hide panels!)
        let left_pinned: Vec<DockPanelId> = side_panels
            .iter()
            .copied()
            .filter(|&p| {
                self.is_dock_panel_visible(p) && self.dock_layout.zone(p) == DockZone::LeftSidebar
            })
            .collect();
        let right_pinned: Vec<DockPanelId> = side_panels
            .iter()
            .copied()
            .filter(|&p| {
                self.is_dock_panel_visible(p) && self.dock_layout.zone(p) == DockZone::RightSidebar
            })
            .collect();

        let mut active_l = self
            .dock_layout
            .active_left_drawer
            .filter(|p| left_pinned.contains(p));
        let mut active_r = self
            .dock_layout
            .active_right_drawer
            .filter(|p| right_pinned.contains(p));
        docking::draw_ue5_sidebar_rail(
            ui_ctx,
            true,
            &left_pinned,
            &mut active_l,
            &mut self.dock_layout,
        );
        docking::draw_ue5_sidebar_rail(
            ui_ctx,
            false,
            &right_pinned,
            &mut active_r,
            &mut self.dock_layout,
        );
        self.dock_layout.active_left_drawer = active_l;
        self.dock_layout.active_right_drawer = active_r;

        // 2. DYNAMIC LEFT DOCK (1, 2, or 3 panels with draggable horizontal splitter!)
        let left_docked: Vec<DockPanelId> = side_panels
            .iter()
            .copied()
            .filter(|&p| {
                self.is_dock_panel_visible(p) && self.dock_layout.zone(p) == DockZone::Left
            })
            .collect();
        let left_open = !left_docked.is_empty();
        let left_t =
            ue5_panels::animate_panel_slide(ui_ctx, "ue5_left_dock_slide", left_open, 0.22);
        if left_open && left_t > 0.01 {
            let lw_id = egui::Id::new("ue5_left_dock_saved_w");
            let saved_lw = ui_ctx.data(|d| d.get_temp::<f32>(lw_id).unwrap_or(235.0));
            let panel = if left_t < 0.995 {
                egui::SidePanel::left("ue5_left_dock")
                    .exact_width((saved_lw * left_t).max(12.0))
                    .resizable(false)
            } else {
                egui::SidePanel::left("ue5_left_dock")
                    .default_width(saved_lw)
                    .min_width(190.0)
                    .max_width(420.0)
            };
            let resp = panel
                .frame(
                    egui::Frame::none()
                        .fill(theme::UE5_PANEL)
                        .stroke(egui::Stroke::new(1.0_f32, theme::UE5_BORDER))
                        .inner_margin(egui::Margin::same(4.0)),
                )
                .show(ui_ctx, |ui| {
                    ui.multiply_opacity(left_t);
                    let avail = ui.available_size();
                    if left_docked.len() == 1 {
                        self.draw_dock_panel_body(ui, left_docked[0], level_name);
                    } else if left_docked.len() == 2 {
                        let top_h = (avail.y * self.dock_layout.left_split_ratio)
                            .clamp(140.0, (avail.y - 160.0).max(140.0));
                        ui.allocate_ui_with_layout(
                            egui::vec2(avail.x, top_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_clip_rect(ui.max_rect());
                                self.draw_dock_panel_body(ui, left_docked[0], level_name);
                            },
                        );
                        docking::draw_draggable_h_splitter(
                            ui,
                            "left_dock_split",
                            &mut self.dock_layout.left_split_ratio,
                            avail.y,
                        );
                        ui.allocate_ui_with_layout(
                            egui::vec2(avail.x, ui.available_height().max(80.0)),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_clip_rect(ui.max_rect());
                                self.draw_dock_panel_body(ui, left_docked[1], level_name);
                            },
                        );
                    } else {
                        let each_h = (avail.y / left_docked.len() as f32).max(110.0);
                        for (idx, &pid) in left_docked.iter().enumerate() {
                            if idx > 0 {
                                ui.separator();
                            }
                            ui.allocate_ui_with_layout(
                                egui::vec2(avail.x, each_h - 4.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_clip_rect(ui.max_rect());
                                    self.draw_dock_panel_body(ui, pid, level_name);
                                },
                            );
                        }
                    }
                });
            if left_t >= 0.995 {
                let w = resp.response.rect.width();
                if w >= 190.0 {
                    ui_ctx.data_mut(|d| d.insert_temp(lw_id, w));
                }
            }
        }

        // 3. DYNAMIC RIGHT DOCK (Outliner + Details or any dragged panel, with draggable splitter!)
        let right_docked: Vec<DockPanelId> = side_panels
            .iter()
            .copied()
            .filter(|&p| {
                self.is_dock_panel_visible(p) && self.dock_layout.zone(p) == DockZone::Right
            })
            .collect();
        let right_open = !right_docked.is_empty();
        let right_t =
            ue5_panels::animate_panel_slide(ui_ctx, "ue5_right_dock_slide", right_open, 0.22);
        if right_open && right_t > 0.01 {
            let rw_id = egui::Id::new("ue5_right_dock_saved_w");
            let saved_rw = ui_ctx.data(|d| d.get_temp::<f32>(rw_id).unwrap_or(305.0));
            let panel = if right_t < 0.995 {
                egui::SidePanel::right("ue5_right_dock")
                    .exact_width((saved_rw * right_t).max(12.0))
                    .resizable(false)
            } else {
                egui::SidePanel::right("ue5_right_dock")
                    .default_width(saved_rw)
                    .min_width(245.0)
                    .max_width(500.0)
            };
            let resp = panel
                .frame(
                    egui::Frame::none()
                        .fill(theme::UE5_PANEL)
                        .stroke(egui::Stroke::new(1.0_f32, theme::UE5_BORDER))
                        .inner_margin(egui::Margin::same(4.0)),
                )
                .show(ui_ctx, |ui| {
                    ui.multiply_opacity(right_t);
                    let avail = ui.available_size();
                    if right_docked.len() == 1 {
                        self.draw_dock_panel_body(ui, right_docked[0], level_name);
                    } else if right_docked.len() == 2 {
                        let top_h = (avail.y * self.dock_layout.right_split_ratio)
                            .clamp(140.0, (avail.y - 160.0).max(140.0));
                        ui.allocate_ui_with_layout(
                            egui::vec2(avail.x, top_h),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_clip_rect(ui.max_rect());
                                self.draw_dock_panel_body(ui, right_docked[0], level_name);
                            },
                        );
                        docking::draw_draggable_h_splitter(
                            ui,
                            "right_dock_split",
                            &mut self.dock_layout.right_split_ratio,
                            avail.y,
                        );
                        ui.allocate_ui_with_layout(
                            egui::vec2(avail.x, ui.available_height().max(80.0)),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_clip_rect(ui.max_rect());
                                self.draw_dock_panel_body(ui, right_docked[1], level_name);
                            },
                        );
                    } else {
                        let each_h = (avail.y / right_docked.len() as f32).max(110.0);
                        for (idx, &pid) in right_docked.iter().enumerate() {
                            if idx > 0 {
                                ui.separator();
                            }
                            ui.allocate_ui_with_layout(
                                egui::vec2(avail.x, each_h - 4.0),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_clip_rect(ui.max_rect());
                                    self.draw_dock_panel_body(ui, pid, level_name);
                                },
                            );
                        }
                    }
                });
            if right_t >= 0.995 {
                let w = resp.response.rect.width();
                if w >= 245.0 {
                    ui_ctx.data_mut(|d| d.insert_temp(rw_id, w));
                }
            }
        }

        // 4. SLIDE-OUT SIDEBAR OVERLAY DRAWERS (UE5 Auto-Hide Sidebar Panels!)
        let screen = ui_ctx.screen_rect();
        if let Some(lpid) = self.dock_layout.active_left_drawer {
            let drawer_h = (screen.height() - 105.0).max(240.0);
            egui::Area::new(egui::Id::new("ue5_left_sidebar_drawer"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(screen.left() + 30.0, screen.top() + 72.0))
                .show(ui_ctx, |ui| {
                    egui::Frame::none()
                        .fill(theme::UE5_PANEL)
                        .stroke(egui::Stroke::new(1.4_f32, theme::UE5_ACCENT))
                        .rounding(egui::Rounding::same(4.0))
                        .shadow(egui::epaint::Shadow {
                            offset: egui::vec2(4.0, 4.0),
                            blur: 14.0,
                            spread: 0.0,
                            color: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
                        })
                        .inner_margin(egui::Margin::same(5.0))
                        .show(ui, |ui| {
                            ui.set_min_size(egui::vec2(265.0, drawer_h));
                            ui.set_max_size(egui::vec2(290.0, drawer_h));
                            self.draw_dock_panel_body(ui, lpid, level_name);
                        });
                });
        }
        if let Some(rpid) = self.dock_layout.active_right_drawer {
            let drawer_w = 310.0_f32;
            let drawer_h = (screen.height() - 105.0).max(240.0);
            egui::Area::new(egui::Id::new("ue5_right_sidebar_drawer"))
                .order(egui::Order::Foreground)
                .fixed_pos(egui::pos2(
                    screen.right() - drawer_w - 30.0,
                    screen.top() + 72.0,
                ))
                .show(ui_ctx, |ui| {
                    egui::Frame::none()
                        .fill(theme::UE5_PANEL)
                        .stroke(egui::Stroke::new(1.4_f32, theme::UE5_ACCENT))
                        .rounding(egui::Rounding::same(4.0))
                        .shadow(egui::epaint::Shadow {
                            offset: egui::vec2(-4.0, 4.0),
                            blur: 14.0,
                            spread: 0.0,
                            color: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
                        })
                        .inner_margin(egui::Margin::same(5.0))
                        .show(ui, |ui| {
                            ui.set_min_size(egui::vec2(drawer_w, drawer_h));
                            ui.set_max_size(egui::vec2(drawer_w, drawer_h));
                            self.draw_dock_panel_body(ui, rpid, level_name);
                        });
                });
        }

        // 5. FLOATING DETACHED WINDOWS (with smooth open animation & Drag-to-Dock!)
        for &pid in &side_panels {
            if self.is_dock_panel_visible(pid) && self.dock_layout.zone(pid) == DockZone::Floating {
                let (t, frame) = ue5_panels::animate_window_open(ui_ctx, pid.short_tag(), true);
                let def_sz = match pid {
                    DockPanelId::PlaceActors => [245.0, 440.0],
                    DockPanelId::Outliner => [290.0, 420.0],
                    _ => [310.0, 480.0],
                };
                let win_resp = egui::Window::new(pid.label())
                    .id(egui::Id::new(("ue5_float_win", pid.short_tag())))
                    .frame(frame)
                    .default_size(def_sz)
                    .resizable(true)
                    .show(ui_ctx, |ui| {
                        ui.multiply_opacity(t);
                        self.draw_dock_panel_body(ui, pid, level_name);
                    });
                // Dragging the floating window's native egui titlebar also activates UE5 edge Drop-Zones!
                if let Some(ir) = win_resp {
                    if ir.response.dragged() {
                        self.dock_layout.dragging_panel = Some(pid);
                    }
                }
            }
        }

        // 6. GLOWING UE5 BLUE DROP-ZONE OVERLAYS WHEN DRAGGING ANY PANEL!
        if let Some((pid, target_zone)) =
            docking::draw_ue5_dock_drop_zones(ui_ctx, &mut self.dock_layout)
        {
            self.sync_legacy_floating_flag(pid, target_zone == DockZone::Floating);
            self.show_toast(format!(
                "⚓ '{}' agganciato in {:?}",
                pid.label(),
                target_zone
            ));
        }
    }

    fn draw_place_actors_contents(&mut self, ui: &mut egui::Ui) {
        let title = if self.editor_mode == EditorMode::Landscape {
            "Landscape"
        } else {
            "Place Actors"
        };
        let act = docking::draw_ue5_dock_tab_header(
            ui,
            DockPanelId::PlaceActors,
            Some(title),
            self.dock_layout.zone(DockPanelId::PlaceActors),
        );
        self.apply_dock_tab_action(DockPanelId::PlaceActors, act);

        if self.editor_mode == EditorMode::Blockout {
            ui.small("BLOCKOUT & GEOMETRY OPS");
            ui.add(egui::Slider::new(&mut self.bevel_amount, 0.0..=1.2).text("Bevel (m)"));
            if ui.button("+ Beveled Building (Smussato)").clicked() {
                let pts = bevel_polygon_2d(
                    &[[-2.5, -2.0], [2.5, -2.0], [2.5, 2.0], [-2.5, 2.0]],
                    self.bevel_amount,
                    3,
                );
                let name = format!("BevelBldg_{}", self.ctx.world.read().entities.len());
                let mesh = extrude_polygon(&name, &pts, 0.0, 5.5);
                self.ctx.insert_mesh(name.clone(), mesh);
                self.spawn_actor(&name, &name, "rock", Vec3::new(5.0, 0.0, -4.0), "Blockout");
            }
            if ui.button("◯ Round / Smooth Selected Mesh").clicked() {
                if let Some(sel) = self.selected_entity {
                    let _ = self.ctx.with_entity_mesh_mut(sel, |mesh| {
                        round_mesh_vertices(mesh, 2, 0.35);
                    });
                }
            }
            if ui.button("⛰ Import LiDAR Cloud (Sample)").clicked() {
                let sample_lidar = "0 0.2 0\n8 1.5 0\n16 0.4 0\n0 0.8 8\n8 3.6 8\n16 1.2 8\n0 0.3 16\n8 1.4 16\n16 0.5 16\n";
                if let Ok((_, lmesh)) =
                    import_lidar_xyz_to_terrain("LiDAR_MontePellegrino", sample_lidar, 16)
                {
                    self.ctx.insert_mesh("lidar_mesh", lmesh);
                    self.spawn_actor(
                        "LiDAR_Scan",
                        "lidar_mesh",
                        "rock",
                        Vec3::new(-9.0, 0.0, -8.0),
                        "LiDAR",
                    );
                }
            }
            if ui.button("⚡ Generate Auto-LODs (Selected)").clicked() {
                if let Some(sel) = self.selected_entity {
                    let mesh_name = self.ctx.world.read().get(sel).and_then(|e| e.mesh.clone());
                    if let Some(mn) = mesh_name {
                        let mut lod_msg = None;
                        let _ = self.ctx.with_entity_mesh_mut(sel, |m| {
                            let lod0 = m.triangle_count();
                            engine_assets::mesh_opt::optimize_mesh_topology(m);
                            engine_assets::mesh_opt::generate_qem_lods(
                                m,
                                &[(15.0, 0.50), (35.0, 0.22)],
                            );
                            let lod1 = m.lod_meshes.first().map(|(_, i)| i.len() / 3).unwrap_or(0);
                            let lod2 = m.lod_meshes.get(1).map(|(_, i)| i.len() / 3).unwrap_or(0);
                            lod_msg = Some(format!(
                                "{}: LOD0={}t -> LOD1={}t -> LOD2={}t (QEM)",
                                mn, lod0, lod1, lod2
                            ));
                        });
                        if let Some(msg) = lod_msg {
                            self.lod_report = msg;
                            self.ctx.logger.info("Optimizer", self.lod_report.clone());
                        }
                    }
                }
            }
            if !self.lod_report.is_empty() {
                ui.small(&self.lod_report);
            }
        } else if self.editor_mode == EditorMode::Landscape {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.brush_kind, TerrainBrush::Raise, "Raise");
                ui.selectable_value(&mut self.brush_kind, TerrainBrush::Lower, "Lower");
                ui.selectable_value(&mut self.brush_kind, TerrainBrush::Extrude, "Extrude");
                ui.selectable_value(
                    &mut self.brush_kind,
                    TerrainBrush::Flatten { target_height: 0 },
                    "Flatten",
                );
                ui.selectable_value(&mut self.brush_kind, TerrainBrush::Smooth, "Smooth");
            });
            ui.add(egui::Slider::new(&mut self.brush_radius, 1.0..=14.0).text("Radius"));
            ui.add(egui::Slider::new(&mut self.brush_strength, 0.1..=3.0).text("Strength"));
            ui.small("Tip: Left-click & drag directly on the 3D ground!");
            if ui.button("Scatter Foliage (Trees)").clicked() {
                self.terrain.scatter_foliage("tree_pine", 10, 0.8, 1.4, 42);
                for (i, f) in self.terrain.foliage.iter().rev().take(5).enumerate() {
                    self.ctx.world.write().spawn(
                        Entity::new(format!("Foliage_Tree_{}", i))
                            .with_transform(Transform {
                                position: f.position + Vec3::new(0.0, 1.2 * f.scale, 0.0),
                                rotation: Quat::from_rotation_y(f.yaw_rad),
                                scale: Vec3::new(0.45 * f.scale, 2.4 * f.scale, 0.45 * f.scale),
                            })
                            .with_mesh("cube", "wood")
                            .with_tag("Foliage"),
                    );
                }
            }
        } else {
            ui.add_sized(
                [ui.available_width(), 22.0],
                egui::TextEdit::singleline(&mut self.place_search)
                    .hint_text("Search actor types..."),
            );
            ui.add_space(4.0);

            // OrangeEngine / UE5 Category Filter Bar (only categories that exist in RedDragonEngine)
            let cat_id = egui::Id::new("place_actors_cat_filter");
            let mut active_cat: u8 = ui.ctx().data(|d| d.get_temp::<u8>(cat_id).unwrap_or(0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let cats: [(u8, &str, &str); 5] = [
                    (0, "All", "All Actor Types"),
                    (1, "Mesh", "Static Meshes & Blockout"),
                    (2, "Light", "Dynamic & GI Lights"),
                    (3, "Play", "Gameplay & AI Actors"),
                    (4, "FX", "VFX & World Generators"),
                ];
                for (idx, lbl, tip) in cats {
                    let selected = active_cat == idx;
                    let btn =
                        egui::Button::new(egui::RichText::new(lbl).size(10.5).color(if selected {
                            Color32::WHITE
                        } else {
                            theme::UE5_TEXT_MUTED
                        }))
                        .fill(if selected {
                            theme::UE5_ACCENT
                        } else {
                            theme::UE5_HEADER
                        })
                        .rounding(egui::Rounding::same(3.0));
                    if ui.add(btn).on_hover_text(tip).clicked() {
                        active_cat = idx;
                    }
                }
            });
            ui.ctx().data_mut(|d| d.insert_temp(cat_id, active_cat));

            let cat_header = match active_cat {
                1 => "MESHES & GEOMETRY",
                2 => "LIGHTS",
                3 => "GAMEPLAY & AI",
                4 => "VFX & WORLD",
                _ => "ALL",
            };
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new(cat_header)
                    .size(10.0)
                    .color(theme::UE5_TEXT_MUTED),
            );
            ui.add_space(2.0);

            let q = self.place_search.trim().to_lowercase();
            let matches = |cat: u8, name: &str, desc: &str| -> bool {
                (active_cat == 0 || active_cat == cat)
                    && (q.is_empty()
                        || name.to_lowercase().contains(&q)
                        || desc.to_lowercase().contains(&q))
            };

            egui::ScrollArea::vertical().id_salt("place_actors_scroll").show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.small(egui::RichText::new("Trascina un Actor nella Viewport 3D").color(theme::UE5_TEXT_MUTED));
                            ui.add_space(2.0);

                            let mut start_drag = |ui: &mut egui::Ui, cat: u8, kind: PlaceActorKind, desc: &str| -> Option<egui::Response> {
                                let title = kind.label();
                                if !matches(cat, title, desc) {
                                    return None;
                                }
                                let (ico, col) = kind.icon_and_color();
                                let resp = ue5_panels::draw_place_actor_card_v2(ui, ico, col, title, desc);
                                if resp.drag_started() {
                                    self.dragged_asset = Some(DraggedAsset::PlaceActor(kind));
                                }
                                Some(resp)
                            };

                            start_drag(ui, 3, PlaceActorKind::EmptyActor, "Attore vuoto con Billboard UE5");
                            start_drag(ui, 3, PlaceActorKind::CameraActor, "Telecamera di scena con Billboard e Frustum 3D");
                            start_drag(ui, 3, PlaceActorKind::TriggerVolume, "Volume Trigger per eventi Overlap (solo wireframe + Billboard)");
                            start_drag(ui, 3, PlaceActorKind::CutsceneActor, "Cutscene Actor (Level Sequence) con AutoPlay e dialogo configurabile");
                            start_drag(ui, 3, PlaceActorKind::PlayerStart, "Punto di partenza del giocatore in Play-In-Editor (PIE)");

                            if self.current_project.template == "SurvivalHorror" {
                                if let Some(resp) = start_drag(
                                    ui,
                                    3,
                                    PlaceActorKind::HorrorSurvivor,
                                    "Personaggio Giocabile Survival Horror (Doppio clic per aprire il Blueprint)",
                                ) {
                                    if resp.double_clicked() {
                                        if let Some(pid) = self.ctx.world.read().find_by_name("Remy_Player").map(|e| e.id) {
                                            self.selected_entity = Some(pid);
                                        }
                                        self.active_blueprint_name = "BP_HorrorSurvivor".into();
                                        let tab = crate::app::editor_tabs::EditorTab::Blueprint("BP_HorrorSurvivor".into());
                                        if !self.open_tabs.contains(&tab) {
                                            self.open_tabs.push(tab.clone());
                                        }
                                        self.active_tab = tab;
                                    }
                                }
                                start_drag(ui, 3, PlaceActorKind::ZombieEnemy, "Nemico AI Zombie animato riutilizzabile");
                            }

                            start_drag(ui, 1, PlaceActorKind::Cube, "Cubo Static Mesh PBR");
                            start_drag(ui, 1, PlaceActorKind::Sphere, "Sfera Static Mesh PBR Metallica");
                            start_drag(ui, 1, PlaceActorKind::Stairs, "Scala Blockout per prototipazione livelli");

                            start_drag(ui, 2, PlaceActorKind::DirectionalLight, "Luce Solare Direzionale con ombre dinamiche e Billboard");
                            start_drag(ui, 2, PlaceActorKind::PointLight, "Luce Puntiforme omnidirezionale con Billboard");
                            start_drag(ui, 2, PlaceActorKind::SpotLight, "Faretto Direzionale a cono con Billboard");
                            start_drag(ui, 2, PlaceActorKind::RectLight, "Pannello Luminoso rettangolare da studio con Billboard");
                            start_drag(ui, 2, PlaceActorKind::SkyLight, "Luce Cielo / Ambiente GI con Billboard");

                            start_drag(ui, 4, PlaceActorKind::NiagaraEmitter, "Sistema particellare Niagara VFX con Billboard");
                            start_drag(ui, 4, PlaceActorKind::AmbientSound, "Sorgente Audio Ambientale 3D con Billboard");
                            start_drag(ui, 4, PlaceActorKind::PalermoGeoJson, "Genera città 3D data-driven da GeoJSON");
                        });
        }
    }

    fn draw_outliner_contents(&mut self, ui: &mut egui::Ui, level_name: &str) {
        let act = docking::draw_ue5_dock_tab_header(
            ui,
            DockPanelId::Outliner,
            None,
            self.dock_layout.zone(DockPanelId::Outliner),
        );
        self.apply_dock_tab_action(DockPanelId::Outliner, act);

        // Persistent Outliner UI state (filter category, sort mode, collapsed parent nodes)
        let filter_id = egui::Id::new("ue5_outliner_type_filter");
        let sort_id = egui::Id::new("ue5_outliner_sort_mode");
        let collapsed_id = egui::Id::new("ue5_outliner_collapsed_parents");
        let mut active_filter: u8 = ui.ctx().data(|d| d.get_temp::<u8>(filter_id).unwrap_or(0));
        let mut sort_mode: u8 = ui.ctx().data(|d| d.get_temp::<u8>(sort_id).unwrap_or(0));
        let mut collapsed_parents: std::collections::HashSet<EntityId> = ui
            .ctx()
            .data(|d| d.get_temp::<std::collections::HashSet<EntityId>>(collapsed_id))
            .unwrap_or_default();

        let mut quick_spawn: Option<&'static str> = None;

        // ── 1. Search Bar + Quick Add + Sort Mode ─────────────────────────────
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let clear_w = if self.outliner_search.is_empty() {
                0.0
            } else {
                20.0
            };
            let search_w = (ui.available_width() - 56.0 - clear_w).max(80.0);
            ui.add_sized(
                [search_w, 22.0],
                egui::TextEdit::singleline(&mut self.outliner_search).hint_text("Search actors..."),
            );
            if !self.outliner_search.is_empty()
                && ui
                    .add_sized([18.0, 22.0], egui::Button::new("✕"))
                    .on_hover_text("Pulisci ricerca")
                    .clicked()
            {
                self.outliner_search.clear();
            }
            let sort_lbl = match sort_mode {
                1 => "Z–A",
                2 => "Typ",
                _ => "A–Z",
            };
            if ui
                .add_sized(
                    [28.0, 22.0],
                    egui::Button::new(egui::RichText::new(sort_lbl).size(9.5)),
                )
                .on_hover_text("Ordina: A–Z / Z–A / Tipo")
                .clicked()
            {
                sort_mode = (sort_mode + 1) % 3;
            }
            ui.menu_button(
                egui::RichText::new("+")
                    .strong()
                    .color(theme::UE5_PLAY_GREEN),
                |ui| {
                    ui.set_min_width(150.0);
                    ui.label(
                        egui::RichText::new("QUICK ADD ACTOR")
                            .size(9.5)
                            .strong()
                            .color(theme::UE5_TEXT_MUTED),
                    );
                    ui.separator();
                    if ui.button("◈ Empty Actor").clicked() {
                        quick_spawn = Some("empty");
                        ui.close_menu();
                    }
                    if ui.button("▲ Static Mesh (Cube)").clicked() {
                        quick_spawn = Some("cube");
                        ui.close_menu();
                    }
                    if ui.button("✦ Point Light").clicked() {
                        quick_spawn = Some("point_light");
                        ui.close_menu();
                    }
                    if ui.button("◎ Camera Actor").clicked() {
                        quick_spawn = Some("camera");
                        ui.close_menu();
                    }
                    if ui.button("▣ Trigger Volume").clicked() {
                        quick_spawn = Some("trigger");
                        ui.close_menu();
                    }
                },
            );
        });

        ui.add_space(3.0);

        // ── 2. Sleek Category Filter Pills ────────────────────────────────────
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.5;
            let filters: [(u8, &str, Color32); 6] = [
                (0, "All", theme::UE5_ACCENT),
                (1, "Mesh", Color32::from_rgb(185, 194, 210)),
                (2, "Light", Color32::from_rgb(248, 198, 72)),
                (3, "Cam", Color32::from_rgb(76, 178, 248)),
                (4, "BP", Color32::from_rgb(72, 206, 134)),
                (5, "FX", Color32::from_rgb(238, 126, 56)),
            ];
            for (fid, lbl, accent) in filters {
                let is_sel = active_filter == fid;
                let fill = if is_sel {
                    accent.linear_multiply(0.32)
                } else {
                    Color32::from_rgb(24, 27, 34)
                };
                let stroke = if is_sel {
                    egui::Stroke::new(1.0_f32, accent)
                } else {
                    egui::Stroke::new(1.0_f32, Color32::from_rgb(44, 49, 60))
                };
                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(lbl).size(9.5).strong().color(
                            if is_sel {
                                Color32::WHITE
                            } else {
                                theme::UE5_TEXT_MUTED
                            },
                        ))
                        .fill(fill)
                        .stroke(stroke)
                        .rounding(egui::Rounding::same(3.5))
                        .min_size(egui::vec2(28.0, 17.0)),
                    )
                    .clicked()
                {
                    active_filter = fid;
                }
            }
        });

        ui.add_space(3.0);

        // ── 3. Column Header Strip ────────────────────────────────────────────
        egui::Frame::none()
            .fill(Color32::from_rgb(17, 19, 25))
            .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(38, 43, 54)))
            .rounding(egui::Rounding::same(3.0))
            .inner_margin(egui::Margin::symmetric(6.0, 3.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (er, _) =
                        ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                    ue5_panels::paint_ui_icon(
                        ui.painter(),
                        er,
                        ue5_panels::UiIconKind::EyeOpen,
                        theme::UE5_TEXT_MUTED,
                    );
                    ui.label(
                        egui::RichText::new("Item Label")
                            .size(10.0)
                            .strong()
                            .color(theme::UE5_TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new("Type")
                                .size(10.0)
                                .strong()
                                .color(theme::UE5_TEXT_MUTED),
                        );
                    });
                });
            });

        #[derive(Clone)]
        struct OutlinerEntry {
            id: EntityId,
            parent: Option<EntityId>,
            name: String,
            active: bool,
            typ: String,
            icon: ue5_panels::ActorIconKind,
            col: Color32,
            cat_bucket: u8,
            pos: Vec3,
            has_physics: bool,
            has_bp: bool,
        }

        let q = self.outliner_search.to_lowercase();
        let (all_entries, hidden_total): (Vec<OutlinerEntry>, usize) = {
            let w = self.ctx.world.read();
            let mut hidden = 0usize;
            let list: Vec<OutlinerEntry> = w
                .entities
                .values()
                .filter(|e| {
                    !e.tags.contains("RemyPart")
                        && !e.tags.contains("PlayerPart")
                        && !e.tags.contains("ZombiePart")
                        && !e.tags.contains("ImportedPart")
                        && e.name != "Remy_Pistol"
                        && e.name != "Remy_DefenseDagger"
                })
                .map(|e| {
                    if !e.active {
                        hidden += 1;
                    }
                    let (icon, col, bucket) = if let Some(ref lc) = e.light {
                        let (ic, cl) = match lc.kind {
                            LightKind::Directional => (
                                ue5_panels::ActorIconKind::DirectionalLight,
                                Color32::from_rgb(245, 205, 72),
                            ),
                            LightKind::Point => (
                                ue5_panels::ActorIconKind::PointLight,
                                Color32::from_rgb(248, 192, 68),
                            ),
                            LightKind::Spot => (
                                ue5_panels::ActorIconKind::SpotLight,
                                Color32::from_rgb(245, 175, 80),
                            ),
                            LightKind::Rect
                            | LightKind::Disk
                            | LightKind::Sphere
                            | LightKind::Tube => (
                                ue5_panels::ActorIconKind::RectLight,
                                Color32::from_rgb(138, 198, 245),
                            ),
                            LightKind::SkyLight => (
                                ue5_panels::ActorIconKind::SkyLight,
                                Color32::from_rgb(96, 178, 246),
                            ),
                        };
                        (ic, cl, 2u8)
                    } else if e.class_name == "NiagaraActor" {
                        (
                            ue5_panels::ActorIconKind::Niagara,
                            theme::UE5_ASSET_VFX,
                            5u8,
                        )
                    } else if e.class_name == "PlayerStart" {
                        (
                            ue5_panels::ActorIconKind::PlayerStart,
                            theme::UE5_PLAY_GREEN,
                            4u8,
                        )
                    } else if e.class_name == "BP_ZombieEnemy" {
                        (ue5_panels::ActorIconKind::Enemy, theme::UE5_BRAND_RED, 4u8)
                    } else if e.class_name.contains("Character")
                        || e.class_name == "BP_HorrorSurvivor"
                        || e.class_name.starts_with("BP_")
                    {
                        (
                            ue5_panels::ActorIconKind::Character,
                            Color32::from_rgb(56, 178, 250),
                            4u8,
                        )
                    } else if e.class_name.contains("Camera") || e.camera.is_some() {
                        (
                            ue5_panels::ActorIconKind::Camera,
                            Color32::from_rgb(76, 174, 248),
                            3u8,
                        )
                    } else if e.class_name.contains("Volume")
                        || e.class_name.contains("Trigger")
                        || e.class_name.contains("Cutscene")
                    {
                        (
                            ue5_panels::ActorIconKind::Volume,
                            Color32::from_rgb(168, 120, 246),
                            5u8,
                        )
                    } else if e.class_name == "AmbientSound" || e.class_name == "AudioActor" {
                        (
                            ue5_panels::ActorIconKind::Audio,
                            Color32::from_rgb(176, 120, 245),
                            5u8,
                        )
                    } else if e.class_name == "Actor" && e.mesh.is_none() {
                        (
                            ue5_panels::ActorIconKind::EmptyActor,
                            Color32::from_rgb(118, 174, 232),
                            4u8,
                        )
                    } else if e.class_name.contains("Foliage") || e.tags.contains("Foliage") {
                        (
                            ue5_panels::ActorIconKind::Foliage,
                            Color32::from_rgb(74, 188, 96),
                            1u8,
                        )
                    } else if e.mesh.as_deref() == Some("sphere") {
                        (
                            ue5_panels::ActorIconKind::Sphere,
                            theme::UE5_ASSET_MESH,
                            1u8,
                        )
                    } else if e.mesh.as_deref() == Some("stairs") {
                        (
                            ue5_panels::ActorIconKind::Stairs,
                            Color32::from_rgb(175, 182, 196),
                            1u8,
                        )
                    } else {
                        (
                            ue5_panels::ActorIconKind::Cube,
                            Color32::from_rgb(185, 192, 206),
                            1u8,
                        )
                    };
                    OutlinerEntry {
                        id: e.id,
                        parent: e.parent,
                        name: e.name.clone(),
                        active: e.active,
                        typ: e.class_name.clone(),
                        icon,
                        col,
                        cat_bucket: bucket,
                        pos: e.transform.position,
                        has_physics: e.tags.contains("Physics")
                            || e.tags.contains("Collider")
                            || e.mesh.is_some(),
                        has_bp: e.class_name.starts_with("BP_")
                            || e.tags.iter().any(|t| {
                                t.starts_with("dragonvault:") || t.starts_with("blueprint:")
                            }),
                    }
                })
                .collect();
            (list, hidden)
        };

        let total_world_actors = all_entries.len();

        // Filter entries by search query + category pill
        let mut filtered: Vec<OutlinerEntry> = all_entries
            .into_iter()
            .filter(|e| active_filter == 0 || e.cat_bucket == active_filter)
            .filter(|e| {
                q.is_empty()
                    || e.name.to_lowercase().contains(&q)
                    || e.typ.to_lowercase().contains(&q)
            })
            .collect();

        // Sort according to active mode
        filtered.sort_by(|a, b| match sort_mode {
            1 => b
                .name
                .bytes()
                .map(|c| c.to_ascii_lowercase())
                .cmp(a.name.bytes().map(|c| c.to_ascii_lowercase())),
            2 => a
                .typ
                .cmp(&b.typ)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            _ => a
                .name
                .bytes()
                .map(|c| c.to_ascii_lowercase())
                .cmp(b.name.bytes().map(|c| c.to_ascii_lowercase())),
        });

        // Build true Parent -> Children hierarchical display list!
        let id_set: std::collections::HashSet<EntityId> = filtered.iter().map(|e| e.id).collect();
        let mut children_map: std::collections::HashMap<EntityId, Vec<usize>> =
            std::collections::HashMap::new();
        let mut roots: Vec<usize> = Vec::new();
        for (idx, e) in filtered.iter().enumerate() {
            if let Some(pid) = e.parent {
                if id_set.contains(&pid) && pid != e.id {
                    children_map.entry(pid).or_default().push(idx);
                    continue;
                }
            }
            roots.push(idx);
        }

        // Flatten visible tree rows: `(entry_idx, depth, child_count)`
        let mut display_rows: Vec<(usize, u8, usize)> = Vec::with_capacity(filtered.len());
        fn push_tree_rows(
            idx: usize,
            depth: u8,
            filtered: &[OutlinerEntry],
            children_map: &std::collections::HashMap<EntityId, Vec<usize>>,
            collapsed: &std::collections::HashSet<EntityId>,
            out: &mut Vec<(usize, u8, usize)>,
        ) {
            let id = filtered[idx].id;
            let kids = children_map.get(&id);
            let kid_count = kids.map(|v| v.len()).unwrap_or(0);
            out.push((idx, depth, kid_count));
            if kid_count > 0 && depth < 6 && !collapsed.contains(&id) {
                if let Some(list) = kids {
                    for &c_idx in list {
                        push_tree_rows(c_idx, depth + 1, filtered, children_map, collapsed, out);
                    }
                }
            }
        }
        for r_idx in roots {
            push_tree_rows(
                r_idx,
                0,
                &filtered,
                &children_map,
                &collapsed_parents,
                &mut display_rows,
            );
        }
        let shown_count = filtered.len();

        let rename_id = egui::Id::new("outliner_renaming_actor");
        let mut renaming: Option<(EntityId, String, bool)> = ui
            .ctx()
            .data_mut(|d| d.get_temp::<Option<(EntityId, String, bool)>>(rename_id))
            .flatten();

        if renaming.is_none()
            && !ui.ctx().wants_keyboard_input()
            && ui.input(|i| i.key_pressed(egui::Key::F2))
        {
            if let Some(sel_id) = self.selected_entity {
                if let Some(cur_name) = self.ctx.world.read().get(sel_id).map(|e| e.name.clone()) {
                    renaming = Some((sel_id, cur_name, true));
                }
            }
        }

        let mut commit_rename: Option<(EntityId, String)> = None;
        let mut duplicate_id: Option<EntityId> = None;
        let mut delete_id: Option<EntityId> = None;
        let mut add_child_to: Option<EntityId> = None;
        let mut unparent_id: Option<EntityId> = None;
        let mut isolate_id: Option<EntityId> = None;
        let mut show_all_actors = false;

        // ── 4. Hierarchical World Tree ────────────────────────────────────────
        let list_h = (ui.available_height() - 26.0).max(60.0);
        egui::ScrollArea::vertical()
                        .id_salt("outliner_tree_scroll")
                        .max_height(list_h)
                        .show(ui, |ui| {
                            egui::CollapsingHeader::new(
                                egui::RichText::new(format!("◆ {}  ({})", level_name, shown_count))
                                    .strong()
                                    .size(11.5)
                                    .color(Color32::from_rgb(235, 206, 126)),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                let ctrl_held = ui.input(|i| i.modifiers.ctrl);
                                let total_rows = display_rows.len();
                                egui::ScrollArea::vertical()
                                    .id_salt("outliner_virt_rows")
                                    .max_height((list_h - 26.0).max(40.0))
                                    .show_rows(ui, 21.0, total_rows, |ui, row_range| {
                                        for row_pos in row_range {
                                            let (entry_idx, depth, kid_count) = display_rows[row_pos];
                                            let ent = &filtered[entry_idx];
                                            let id = ent.id;
                                            let sel = self.selected_entity == Some(id)
                                                || self.pro_editor.selected_entities.contains(&id);

                                            // Alternating subtle zebra background + UE5 blue selection highlight
                                            let row_bg = if sel {
                                                Color32::from_rgb(30, 68, 118)
                                            } else if row_pos % 2 == 1 {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 6)
                                            } else {
                                                Color32::TRANSPARENT
                                            };

                                            let row_frame = egui::Frame::none()
                                                .fill(row_bg)
                                                .rounding(egui::Rounding::same(3.0))
                                                .inner_margin(egui::Margin::symmetric(3.0, 1.0));
                                            let inner_resp = row_frame.show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;

                                                    // Eye Visibility Toggle
                                                    if ue5_panels::draw_eye_toggle_button(ui, ent.active) {
                                                        let mut w = self.ctx.world.write();
                                                        let new_active = !ent.active;
                                                        if let Some(e) = w.get_mut(id) {
                                                            e.active = new_active;
                                                        }
                                                        for child in w.entities.values_mut() {
                                                            if child.parent == Some(id) {
                                                                child.active = new_active;
                                                            }
                                                        }
                                                    }

                                                    // Hierarchy indentation + collapse chevron
                                                    if depth > 0 {
                                                        ui.add_space(depth as f32 * 12.0);
                                                    }
                                                    if kid_count > 0 {
                                                        let is_col = collapsed_parents.contains(&id);
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    egui::RichText::new(if is_col { "▸" } else { "▾" })
                                                                        .size(10.0)
                                                                        .color(theme::UE5_TEXT_MUTED),
                                                                )
                                                                .frame(false)
                                                                .min_size(egui::vec2(12.0, 16.0)),
                                                            )
                                                            .clicked()
                                                        {
                                                            if is_col {
                                                                collapsed_parents.remove(&id);
                                                            } else {
                                                                collapsed_parents.insert(id);
                                                            }
                                                        }
                                                    }

                                                    // Crisp Actor Icon
                                                    let icon_col = if ent.active { ent.col } else { ent.col.linear_multiply(0.45) };
                                                    ue5_panels::draw_inline_actor_icon(ui, ent.icon, icon_col);

                                                    let row_w = ui.available_width();
                                                    let badge_reserve = 72.0;
                                                    let name_w = (row_w - badge_reserve).max(58.0);

                                                    let is_renaming_this = renaming.as_ref().map(|(rid, _, _)| *rid == id).unwrap_or(false);
                                                    if is_renaming_this {
                                                        if let Some((_, ref mut draft, ref mut needs_focus)) = renaming {
                                                            let ed = ui.add_sized(
                                                                [name_w, 18.0],
                                                                egui::TextEdit::singleline(draft),
                                                            );
                                                            if *needs_focus {
                                                                ed.request_focus();
                                                                *needs_focus = false;
                                                            }
                                                            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                                                            let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                                                            if esc {
                                                                renaming = None;
                                                            } else if enter || ed.lost_focus() {
                                                                let new_n = draft.trim().to_string();
                                                                if !new_n.is_empty() && new_n != ent.name {
                                                                    commit_rename = Some((id, new_n));
                                                                }
                                                                renaming = None;
                                                            }
                                                        }
                                                    } else {
                                                        let label_col = if !ent.active {
                                                            Color32::from_rgb(112, 120, 134)
                                                        } else if sel {
                                                            Color32::WHITE
                                                        } else {
                                                            Color32::from_rgb(218, 224, 234)
                                                        };
                                                        let mut rt = egui::RichText::new(&ent.name).size(11.3).color(label_col);
                                                        if !ent.active {
                                                            rt = rt.italics();
                                                        } else if sel {
                                                            rt = rt.strong();
                                                        }
                                                        let resp = ui
                                                            .add_sized([name_w, 18.0], egui::SelectableLabel::new(false, rt))
                                                            .on_hover_ui(|ui| {
                                                                ui.label(egui::RichText::new(&ent.name).strong().color(Color32::WHITE));
                                                                ui.small(format!("Type: {}", ent.typ));
                                                                ui.small(format!("Pos: ({:.1}, {:.1}, {:.1})", ent.pos.x, ent.pos.y, ent.pos.z));
                                                                if ent.has_bp {
                                                                    ui.colored_label(Color32::from_rgb(92, 186, 255), "❖ Blueprint attached");
                                                                }
                                                                if ent.has_physics {
                                                                    ui.colored_label(Color32::from_rgb(104, 214, 146), "◉ Physics Collider");
                                                                }
                                                                if kid_count > 0 {
                                                                    ui.small(format!("Children: {}", kid_count));
                                                                }
                                                            });

                                                        if resp.clicked() {
                                                            if ctrl_held {
                                                                self.pro_editor.toggle_multi_selection(id, &mut self.selected_entity);
                                                            } else {
                                                                self.selected_entity = Some(id);
                                                                self.pro_editor.sync_single_selection(Some(id));
                                                            }
                                                        }
                                                        if resp.double_clicked() {
                                                            self.selected_entity = Some(id);
                                                            self.pro_editor.sync_single_selection(Some(id));
                                                            let w = self.ctx.world.read();
                                                            let _ = crate::viewport_helpers::focus_camera_on_entity(&mut self.camera, &w, id);
                                                        }
                                                        resp.context_menu(|ui| {
                                                            self.selected_entity = Some(id);
                                                            if ui.button("Rename (F2)").clicked() {
                                                                renaming = Some((id, ent.name.clone(), true));
                                                                ui.close_menu();
                                                            }
                                                            if ui.button("Focus Camera (F)").clicked() {
                                                                let w = self.ctx.world.read();
                                                                let _ = crate::viewport_helpers::focus_camera_on_entity(&mut self.camera, &w, id);
                                                                ui.close_menu();
                                                            }
                                                            if ui.button(if ent.active { "Hide Actor" } else { "Show Actor" }).clicked() {
                                                                if let Some(e) = self.ctx.world.write().get_mut(id) {
                                                                    e.active = !e.active;
                                                                }
                                                                ui.close_menu();
                                                            }
                                                            if ui.button("Isolate (Hide Others)").clicked() {
                                                                isolate_id = Some(id);
                                                                ui.close_menu();
                                                            }
                                                            if ui.button("Show All Actors").clicked() {
                                                                show_all_actors = true;
                                                                ui.close_menu();
                                                            }
                                                            ui.separator();
                                                            if ui.button("Duplicate").clicked() {
                                                                duplicate_id = Some(id);
                                                                ui.close_menu();
                                                            }
                                                            if ui.button("+ Add Child Empty Actor").clicked() {
                                                                add_child_to = Some(id);
                                                                ui.close_menu();
                                                            }
                                                            if ent.parent.is_some() && ui.button("Unparent").clicked() {
                                                                unparent_id = Some(id);
                                                                ui.close_menu();
                                                            }
                                                            ui.separator();
                                                            if ui
                                                                .button(egui::RichText::new("Delete").color(Color32::from_rgb(235, 92, 92)))
                                                                .clicked()
                                                            {
                                                                delete_id = Some(id);
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }

                                                    // Right-aligned High-Contrast Colored Type Pill Badge (crisp black text, clean non-truncated labels)
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        let clean_typ: String = match ent.typ.as_str() {
                                                            "StaticMeshActor" => "StaticMesh".into(),
                                                            "DirectionalLight" => "DirLight".into(),
                                                            "CameraActor" => "Camera".into(),
                                                            "TriggerVolume" => "Trigger".into(),
                                                            "CutsceneActor" => "Cutscene".into(),
                                                            "AmbientSound" | "AudioActor" => "Audio".into(),
                                                            "NiagaraActor" => "Niagara".into(),
                                                            "BP_HorrorSurvivor" => "Survivor".into(),
                                                            "BP_ZombieEnemy" => "Enemy".into(),
                                                            other => {
                                                                let trimmed = other.strip_prefix("BP_").unwrap_or(other);
                                                                if trimmed.len() > 11 {
                                                                    format!("{}…", &trimmed[..10])
                                                                } else {
                                                                    trimmed.to_string()
                                                                }
                                                            }
                                                        };
                                                        let badge_fill = if ent.active {
                                                            Color32::from_rgb(
                                                                ((icon_col.r() as u16 * 3 + 235) / 4) as u8,
                                                                ((icon_col.g() as u16 * 3 + 235) / 4) as u8,
                                                                ((icon_col.b() as u16 * 3 + 235) / 4) as u8,
                                                            )
                                                        } else {
                                                            Color32::from_rgb(132, 138, 148)
                                                        };
                                                        egui::Frame::none()
                                                            .fill(badge_fill)
                                                            .stroke(egui::Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 90)))
                                                            .rounding(egui::Rounding::same(3.5))
                                                            .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                                                            .show(ui, |ui| {
                                                                ui.label(
                                                                    egui::RichText::new(clean_typ)
                                                                        .size(9.2)
                                                                        .strong()
                                                                        .color(Color32::from_rgb(12, 14, 18)),
                                                                );
                                                            });
                                                    });
                                                });
                                            });

                                            // Left 3px UE5 accent bar on selected row
                                            if sel {
                                                let r = inner_resp.response.rect;
                                                let bar = egui::Rect::from_min_size(r.min, egui::vec2(2.8, r.height()));
                                                ui.painter().rect_filled(bar, egui::Rounding::same(1.5), theme::UE5_ACCENT);
                                            }
                                        }
                                    });
                            });
                        });

        // ── 5. Deferred World Mutations (Undo-safe) ───────────────────────────
        if let Some(kind) = quick_spawn {
            self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
            let pos = self.camera.position
                + (self.camera.target - self.camera.position).normalize_or_zero() * 4.0;
            let n = self.ctx.world.read().entities.len() + 1;
            let new_id = match kind {
                "cube" => self.ctx.world.write().spawn(
                    Entity::new(format!("StaticMesh_{n}"))
                        .with_mesh("cube", "default")
                        .with_transform(Transform::from_xyz(pos.x, pos.y.max(0.5), pos.z)),
                ),
                "point_light" => {
                    let mut e = Entity::new(format!("PointLight_{n}"));
                    e.class_name = "PointLight".into();
                    e.light = Some(engine_core::world::LightComponent::point(
                        [1.0, 0.92, 0.78],
                        8.0,
                        14.0,
                    ));
                    e.transform.position = Vec3::new(pos.x, pos.y.max(2.0), pos.z);
                    self.ctx.world.write().spawn(e)
                }
                "camera" => {
                    let mut e = Entity::new(format!("CameraActor_{n}"));
                    e.class_name = "CameraActor".into();
                    e.transform.position = Vec3::new(pos.x, pos.y.max(1.6), pos.z);
                    self.ctx.world.write().spawn(e)
                }
                "trigger" => {
                    let mut e = Entity::new(format!("TriggerVolume_{n}"));
                    e.class_name = "TriggerVolume".into();
                    e.transform.position = Vec3::new(pos.x, pos.y.max(1.0), pos.z);
                    self.ctx.world.write().spawn(e)
                }
                _ => {
                    let mut e = Entity::new(format!("Actor_{n}"));
                    e.class_name = "Actor".into();
                    e.transform.position = Vec3::new(pos.x, pos.y.max(0.5), pos.z);
                    self.ctx.world.write().spawn(e)
                }
            };
            self.selected_entity = Some(new_id);
            self.pro_editor.sync_single_selection(Some(new_id));
            self.project_dirty = true;
            self.show_toast("Nuovo Actor aggiunto dall'Outliner");
        }
        if let Some(pid) = add_child_to {
            self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
            let n = self.ctx.world.read().entities.len() + 1;
            let mut child = Entity::new(format!("ChildActor_{n}"));
            child.class_name = "Actor".into();
            child.parent = Some(pid);
            let cid = self.ctx.world.write().spawn(child);
            collapsed_parents.remove(&pid);
            self.selected_entity = Some(cid);
            self.project_dirty = true;
            self.show_toast("Creato Child Actor");
        }
        if let Some(uid) = unparent_id {
            self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
            if let Some(e) = self.ctx.world.write().get_mut(uid) {
                e.parent = None;
            }
            self.project_dirty = true;
            self.show_toast("Actor scollegato dal parent");
        }
        if let Some(iso_id) = isolate_id {
            {
                let mut w = self.ctx.world.write();
                for e in w.entities.values_mut() {
                    e.active = e.id == iso_id || e.parent == Some(iso_id);
                }
            }
            self.show_toast("Actor isolato nella scena");
        }
        if show_all_actors {
            {
                let mut w = self.ctx.world.write();
                for e in w.entities.values_mut() {
                    e.active = true;
                }
            }
            self.show_toast("Tutti gli Actor visibili");
        }
        if let Some((rid, new_name)) = commit_rename {
            self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
            let old_opt = {
                let mut w = self.ctx.world.write();
                w.get_mut(rid).map(|ent| {
                    let old = ent.name.clone();
                    ent.name = new_name.clone();
                    old
                })
            };
            if let Some(old) = old_opt {
                self.show_toast(format!("Rinominato '{}' -> '{}'", old, new_name));
            }
        }
        if let Some(did) = duplicate_id {
            let clone_opt = self.ctx.world.read().get(did).cloned();
            if let Some(mut cloned) = clone_opt {
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                cloned.id = EntityId::new_v4();
                cloned.name = format!("{}_Copy", cloned.name);
                cloned.transform.position.x += 1.0;
                let new_id = self.ctx.world.write().spawn(cloned);
                self.selected_entity = Some(new_id);
                self.show_toast("Actor duplicato");
            }
        }
        if let Some(del_id) = delete_id {
            self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
            self.ctx.world.write().despawn(del_id);
            if self.selected_entity == Some(del_id) {
                self.selected_entity = None;
            }
            self.show_toast("Actor eliminato");
        }

        ui.ctx().data_mut(|d| {
            d.insert_temp(rename_id, renaming);
            d.insert_temp(filter_id, active_filter);
            d.insert_temp(sort_id, sort_mode);
            d.insert_temp(collapsed_id, collapsed_parents);
        });

        // ── 6. Polished Status Footer ─────────────────────────────────────────
        ui.separator();
        ui.horizontal(|ui| {
            let sel_cnt = self
                .pro_editor
                .selected_entities
                .len()
                .max(usize::from(self.selected_entity.is_some()));
            ui.label(
                egui::RichText::new(format!(
                    "{}/{} actors · {} sel",
                    shown_count, total_world_actors, sel_cnt
                ))
                .size(10.0)
                .color(theme::UE5_TEXT_MUTED),
            );
            if hidden_total > 0 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button(format!("Show All ({})", hidden_total))
                        .on_hover_text("Rendi di nuovo visibili tutti gli actor nascosti")
                        .clicked()
                    {
                        let mut w = self.ctx.world.write();
                        for e in w.entities.values_mut() {
                            e.active = true;
                        }
                    }
                });
            }
        });
    }

    fn draw_details_contents(&mut self, ui: &mut egui::Ui) {
        let act = docking::draw_ue5_dock_tab_header(
            ui,
            DockPanelId::Details,
            None,
            self.dock_layout.zone(DockPanelId::Details),
        );
        self.apply_dock_tab_action(DockPanelId::Details, act);

        let Some(sel_id) = self.selected_entity else {
            ui.add_space(18.0);
            ui.vertical_centered(|ui| {
                ui.colored_label(
                    Color32::from_gray(160),
                    egui::RichText::new("Nessun oggetto selezionato").strong().size(12.5),
                );
                ui.add_space(4.0);
                ui.small("Clicca su un Actor nella Scena 3D o nell'Outliner per modificarne posizione, materiale, fisica e proprietà.");
            });
            return;
        };

        let mut sync_sun_dir: Option<Vec3> = None;
        let mut sync_gi_intensity: Option<f32> = None;
        let undo_drag_id = egui::Id::new("details_undo_pushed_this_drag");
        if !ui.input(|i| i.pointer.any_down()) {
            ui.ctx().data_mut(|d| d.insert_temp(undo_drag_id, false));
        }

        let cat_filter_id = egui::Id::new("ue5_details_category_tab");
        // 0 = Tutto, 1 = Trasformazione, 2 = Aspetto, 3 = Fisica, 4 = Logica
        let mut cat_tab: u8 = ui
            .ctx()
            .data(|d| d.get_temp::<u8>(cat_filter_id).unwrap_or(0));
        let mut toast_msg: Option<String> = None;
        let mut open_bp_tab: Option<String> = None;
        let mut open_niagara_tab: Option<Option<String>> = None;
        let mut preview_cam: Option<(Vec3, Quat, f32, bool, String, String)> = None;
        let mut disable_prerendered_preview = false;
        let mut select_entity_after: Option<EntityId> = None;
        let mut create_cam_for_trigger = false;
        let mut browse_cam_image: Option<bool> = None; // false = plate, true = depth map

        let mut w = self.ctx.world.write();
        #[allow(unused_variables)]
        let level_name_snap = w.level_name.clone();
        let all_scene_cameras = if w.get(sel_id).is_some_and(|e| e.trigger.is_some()) {
            let mut cameras: Vec<_> = w
                .entities
                .values()
                .filter(|e| e.class_name == "CameraActor" || e.camera.is_some())
                .map(|e| (e.id, e.name.clone()))
                .collect();
            cameras.sort_by(|a, b| a.1.cmp(&b.1));
            cameras
        } else {
            Vec::new()
        };
        #[allow(unused_mut)]
        let mut deferred_spawn_ent: Option<engine_core::world::Entity> = None;
        let mut request_snap_floor = false;
        let pre_edit_ent = w.get(sel_id).cloned();
        let pre_edit_revision = w.entity_revision(sel_id);
        let all_actor_names: Vec<String> = w
            .entities
            .values()
            .take(120)
            .map(|e| e.name.clone())
            .collect();
        let mut deferred_prefab_action: Option<crate::creation_wizards::DeferredPrefabWorldAction> = None;

        if let Some(ent) = w.get_mut(sel_id) {
            // ─── 1. INTESTAZIONE CHIARA DELL'OGGETTO SELEZIONATO ───
            let cls_accent = ue5_panels::blueprint_class_accent(&ent.class_name);
            let human_type: String = match ent.class_name.as_str() {
                "StaticMeshActor" => "Oggetto 3D Statico (Static Mesh)".to_string(),
                "PointLightActor" => "Luce Puntiforme (Point Light)".to_string(),
                "SpotLightActor" => "Faretto Direzionale (Spot Light)".to_string(),
                "DirectionalLightActor" => "Luce Solare (Directional Light)".to_string(),
                "RectLightActor" => "Pannello Luminoso (Rect Light)".to_string(),
                "SkyLightActor" => "Luce Cielo / Ambiente (Sky Light)".to_string(),
                "PlayerStart" => "Punto di Partenza Giocatore (Player Start)".to_string(),
                "CameraActor" => "Telecamera di Scena (Camera)".to_string(),
                "TriggerVolume" => "Zona Trigger (Attivatore Eventi)".to_string(),
                "NiagaraActor" => "Effetto Particellare (Niagara VFX)".to_string(),
                "AmbientSound" | "AudioActor" => "Sorgente Audio 3D (Ambient Sound)".to_string(),
                "Actor" => "Attore Scena (Empty Actor)".to_string(),
                "BP_HorrorSurvivor" => {
                    "Personaggio Giocabile Survival Horror (BP_HorrorSurvivor)".to_string()
                }
                "BP_ThirdPersonCharacter" => {
                    "Personaggio Terza Persona (BP_ThirdPersonCharacter)".to_string()
                }
                "BP_FirstPersonCharacter" => {
                    "Personaggio Prima Persona (BP_FirstPersonCharacter)".to_string()
                }
                "BP_StarterCharacter" => {
                    "Personaggio Giocabile Starter (BP_StarterCharacter)".to_string()
                }
                "BP_ZombieEnemy" => "Nemico AI (Zombie)".to_string(),
                other => other.to_string(),
            };

            egui::Frame::none()
                .fill(Color32::from_rgb(24, 30, 40))
                .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(54, 68, 92)))
                .rounding(egui::Rounding::same(6.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (ico_r, _) =
                            ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
                        ue5_panels::paint_blueprint_class_icon(
                            ui.painter(),
                            ico_r,
                            &ent.class_name,
                            cls_accent,
                        );
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                let name_w = (ui.available_width() - 68.0).max(80.0);
                                ui.add_sized(
                                    [name_w, 20.0],
                                    egui::TextEdit::singleline(&mut ent.name)
                                        .hint_text("Nome oggetto..."),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new("+ Prefab")
                                                .small()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(theme::UE5_ADD_GREEN),
                                    )
                                    .on_hover_text(
                                        "Salva questo oggetto come Prefab riutilizzabile",
                                    )
                                    .clicked()
                                {
                                    let pf_name = format!("PF_{}", ent.name);
                                    self.ctx
                                        .prefabs
                                        .write()
                                        .insert(Prefab::from_entity(&pf_name, "Custom", ent));
                                    toast_msg = Some(format!("✓ Salvato Prefab '{}'", pf_name));
                                }
                            });
                            ui.colored_label(
                                Color32::from_rgb(155, 185, 225),
                                egui::RichText::new(human_type).size(10.5),
                            );
                        });
                    });
                });

            // Pulsante rapido per aprire il Blueprint o Niagara collegato
            let linked_bp = {
                let bps = self.blueprints.read();
                if bps.graphs.contains_key(&ent.class_name) {
                    Some(ent.class_name.clone())
                } else if bps.graphs.contains_key(&ent.name) {
                    Some(ent.name.clone())
                } else if ent.name == "Remy_Player"
                    && bps.graphs.contains_key("BP_ThirdPersonCharacter")
                {
                    Some("BP_ThirdPersonCharacter".to_string())
                } else {
                    None
                }
            };
            if let Some(bp_name) = linked_bp {
                ui.add_space(4.0);
                let bp_btn = egui::Button::new(
                    egui::RichText::new(format!("📘 Modifica Logica Blueprint ({})", bp_name))
                        .color(Color32::WHITE)
                        .strong(),
                )
                .fill(Color32::from_rgb(32, 108, 205));
                if ui.add_sized([ui.available_width(), 24.0], bp_btn).clicked() {
                    open_bp_tab = Some(bp_name);
                }
            }
            if ent.class_name == "NiagaraActor" {
                ui.add_space(4.0);
                let ng_btn = egui::Button::new(
                    egui::RichText::new("✨ Modifica Effetto in Niagara VFX")
                        .color(Color32::WHITE)
                        .strong(),
                )
                .fill(Color32::from_rgb(176, 92, 34));
                if ui.add_sized([ui.available_width(), 24.0], ng_btn).clicked() {
                    let sys = ent
                        .components
                        .get("niagara_system")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    open_niagara_tab = Some(sys);
                }
            }

            // ─── 2. BARRA DI RICERCA E FILTRI SEZIONE REALI ───
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                let sw = if self.details_search.is_empty() {
                    ui.available_width()
                } else {
                    (ui.available_width() - 24.0).max(80.0)
                };
                ui.add_sized(
                    [sw, 21.0],
                    egui::TextEdit::singleline(&mut self.details_search)
                        .hint_text("🔍 Cerca impostazione (es. posizione, materiale, fisica)..."),
                );
                if !self.details_search.is_empty() && ui.small_button("✕").clicked() {
                    self.details_search.clear();
                }
            });
            ui.add_space(3.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
                for (idx, lbl) in [
                    (0_u8, "Tutto"),
                    (1, "Spazio"),
                    (2, "Aspetto"),
                    (3, "Fisica"),
                    (4, "Logica"),
                ] {
                    if ui
                        .selectable_label(cat_tab == idx, egui::RichText::new(lbl).size(11.0))
                        .clicked()
                    {
                        cat_tab = idx;
                    }
                }
            });
            ui.ctx().data_mut(|d| d.insert_temp(cat_filter_id, cat_tab));
            ui.separator();

            let q = self.details_search.trim().to_lowercase();
            let matches_q =
                |keywords: &str| -> bool { q.is_empty() || keywords.to_lowercase().contains(&q) };

            let scroll_h = ui.available_height().max(100.0);
            egui::ScrollArea::vertical()
                .id_salt("ue5_details_sections_scroll")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    // Sezione speciale Pre-Rendered Camera Zones (solo se pertinente e plugin abilitato)
                    #[cfg(feature = "plugin_prerendered_bg")]
                    if cat_tab == 0 || cat_tab == 4 {
                        let mut pctx = super::prerendered_inspector::PreRenderedInspectorCtx {
                            plugin: &mut self.prerendered_bg,
                            camera: &mut self.camera,
                            renderer: &mut self.renderer,
                            status_toast: &mut self.status_toast,
                            active_blueprint_name: &mut self.active_blueprint_name,
                            open_tabs: &mut self.open_tabs,
                            active_tab: &mut self.active_tab,
                            level_name: &level_name_snap,
                        };
                        if let Some(new_e) = super::prerendered_inspector::draw_prerendered_details_section(
                            ui,
                            &ent.name,
                            &ent.class_name,
                            &mut pctx,
                        ) {
                            deferred_spawn_ent = Some(new_e);
                        }
                    }

                    // ═══ SEZIONE A: TRASFORMAZIONE (POSIZIONE, ROTAZIONE, SCALA) ═══
                    if (cat_tab == 0 || cat_tab == 1)
                        && matches_q("trasformazione transform posizione location rotazione rotation scala scale suolo pavimento mobilità")
                    {
                        egui::CollapsingHeader::new(
                            egui::RichText::new("📐 Posizione, Rotazione e Scala").strong().color(Color32::from_rgb(225, 232, 245)),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(20, 23, 29))
                                .rounding(egui::Rounding::same(5.0))
                                .inner_margin(egui::Margin::same(7.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ue5_panels::draw_ue5_vec3_row(ui, "Posizione", &mut ent.transform.position, 0.1);
                                        if ui.small_button("↺").on_hover_text("Riporta Posizione a (0, 0, 0)").clicked() {
                                            ent.transform.position = Vec3::ZERO;
                                        }
                                    });

                                    let (yaw, pitch, roll) = ent.transform.rotation.to_euler(glam::EulerRot::YXZ);
                                    let mut rot_deg = Vec3::new(pitch.to_degrees(), yaw.to_degrees(), roll.to_degrees());
                                    let prev_rot = rot_deg;
                                    ui.horizontal(|ui| {
                                        ue5_panels::draw_ue5_vec3_row(ui, "Rotazione°", &mut rot_deg, 1.0);
                                        if ui.small_button("↺").on_hover_text("Azzera Rotazione a (0°, 0°, 0°)").clicked() {
                                            rot_deg = Vec3::ZERO;
                                        }
                                    });
                                    if (rot_deg - prev_rot).length_squared() > 1e-5 {
                                        ent.transform.rotation = Quat::from_euler(
                                            glam::EulerRot::YXZ,
                                            rot_deg.y.to_radians(),
                                            rot_deg.x.to_radians(),
                                            rot_deg.z.to_radians(),
                                        );
                                    }

                                    let prev_scale = ent.transform.scale;
                                    ui.horizontal(|ui| {
                                        ue5_panels::draw_ue5_vec3_row(ui, "Scala", &mut ent.transform.scale, 0.05);
                                        if ui.small_button("↺").on_hover_text("Ripristina Scala originale (1, 1, 1)").clicked() {
                                            ent.transform.scale = Vec3::ONE;
                                        }
                                    });
                                    if self.uniform_scale_lock && (ent.transform.scale - prev_scale).length_squared() > 1e-6 {
                                        let changed = if (ent.transform.scale.x - prev_scale.x).abs() > 1e-5 {
                                            ent.transform.scale.x
                                        } else if (ent.transform.scale.y - prev_scale.y).abs() > 1e-5 {
                                            ent.transform.scale.y
                                        } else {
                                            ent.transform.scale.z
                                        };
                                        ent.transform.scale = Vec3::splat(changed.max(0.05));
                                    }

                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.checkbox(&mut self.uniform_scale_lock, "Scala Uniforme")
                                            .on_hover_text("Ridimensiona X, Y e Z contemporaneamente mantenendo le proporzioni");
                                        if ui
                                            .small_button("⬇ Appoggia al Suolo (Fine)")
                                            .on_hover_text("Adagia la base dell'oggetto sul pavimento o sull'oggetto sottostante")
                                            .clicked()
                                        {
                                            request_snap_floor = true;
                                        }
                                    });

                                    ui.add_space(3.0);
                                    ui.horizontal(|ui| {
                                        ui.small("Mobilità:");
                                        for (idx, lbl, tip) in [
                                            (0, "Statico", "Oggetto fisso che non si muove mai durante il gioco (massime prestazioni)"),
                                            (1, "Fisso", "Posizione fissa ma può cambiare stato/colore"),
                                            (2, "Mobile", "Può muoversi liberamente tramite fisica o Blueprint"),
                                        ] {
                                            ui.selectable_value(&mut self.mobility_idx, idx, lbl).on_hover_text(tip);
                                        }
                                    });
                                });
                        });
                        ui.add_space(4.0);
                    }

                    // ═══ SEZIONE B: ASPETTO, MODELLO 3D & MATERIALE ═══
                    if (cat_tab == 0 || cat_tab == 2)
                        && (ent.mesh.is_some() || ent.light.is_none())
                        && matches_q("aspetto visibile mesh modello 3d materiale superficie colore legno metallo attrito")
                    {
                        egui::CollapsingHeader::new(
                            egui::RichText::new("🎨 Aspetto, Modello 3D e Materiale").strong().color(Color32::from_rgb(225, 232, 245)),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(20, 23, 29))
                                .rounding(egui::Rounding::same(5.0))
                                .inner_margin(egui::Margin::same(7.0))
                                .show(ui, |ui| {
                                    ui.checkbox(&mut ent.active, "Visibile nella Scena")
                                        .on_hover_text("Mostra o nasconde l'oggetto nel livello");

                                    ui.add_space(3.0);
                                    let cur_mesh = ent.mesh.clone().unwrap_or_else(|| "(Nessuna Mesh)".into());
                                    ui.horizontal(|ui| {
                                        ui.add_sized([82.0, 18.0], egui::Label::new(egui::RichText::new("Modello 3D:").small()));
                                        egui::ComboBox::from_id_salt("details_mesh_picker")
                                            .width((ui.available_width() - 6.0).max(110.0))
                                            .selected_text(&cur_mesh)
                                            .show_ui(ui, |ui| {
                                                let names = self.ctx.list_mesh_names();
                                                let primitives = ["cube", "sphere", "plane"];
                                                for m in primitives.iter().copied().chain(names.iter().map(String::as_str)
                                                    .filter(|name| !primitives.contains(name))) {
                                                    if ui.selectable_label(cur_mesh == m, m).clicked() {
                                                        ent.mesh = Some(m.to_owned());
                                                    }
                                                }
                                            });
                                    });

                                    let current_mat = ent.material.clone().unwrap_or_else(|| "default".into());
                                    ui.horizontal(|ui| {
                                        ui.add_sized([82.0, 18.0], egui::Label::new(egui::RichText::new("Materiale:").small()));
                                        egui::ComboBox::from_id_salt("details_surface_mat_picker")
                                            .width((ui.available_width() - 6.0).max(110.0))
                                            .selected_text(&current_mat)
                                            .show_ui(ui, |ui| {
                                                let mut mat_names: Vec<_> = self.ctx.materials.read().list()
                                                    .into_iter().map(|m| m.name.clone()).collect();
                                                mat_names.sort();
                                                for mn in &mat_names {
                                                    if ui.selectable_label(current_mat == *mn, mn).clicked() {
                                                        ent.material = Some(mn.clone());
                                                    }
                                                }
                                            });
                                    });

                                    if let Some(mat) = self.ctx.materials.read().get(&current_mat) {
                                        ui.add_space(4.0);
                                        let surf_raw = format!("{:?}", mat.physical.surface_type);
                                        let surf_it: &str = match surf_raw.as_str() {
                                            "Wood" => "Legno",
                                            "Metal" => "Metallo",
                                            "Rock" | "Stone" => "Pietra / Roccia",
                                            "Glass" => "Vetro",
                                            "Dirt" => "Terra",
                                            "Water" | "Fluid" => "Acqua / Fluido",
                                            "Flesh" => "Organico",
                                            other => other,
                                        };
                                        egui::Grid::new("details_mat_info_grid")
                                            .num_columns(2)
                                            .spacing([12.0, 2.0])
                                            .show(ui, |ui| {
                                                ui.colored_label(Color32::from_gray(145), "Superficie fisica:");
                                                ui.small(egui::RichText::new(surf_it).color(Color32::WHITE));
                                                ui.end_row();
                                                ui.colored_label(Color32::from_gray(145), "Densità / Peso:");
                                                ui.small(format!("{:.0} kg/m³", mat.physical.density_kg_m3));
                                                ui.end_row();
                                                ui.colored_label(Color32::from_gray(145), "Attrito superficie:");
                                                ui.small(format!("{:.0}%", mat.effective_friction() * 100.0));
                                                ui.end_row();
                                            });
                                    }
                                });
                        });
                        ui.add_space(4.0);
                    }

                    // ═══ SEZIONE C: ILLUMINAZIONE (SOLO PER LE LUCI!) ═══
                    if (cat_tab == 0 || cat_tab == 2)
                        && ent.light.is_some()
                        && matches_q("luce light colore intensità raggio ombre shadows cono kelvin fisica lux lumen candela")
                    {
                        if let Some(ref mut lc) = ent.light {
                            let mode_tag = if lc.physical_mode { "Fisica 1/d²" } else { "Legacy" };
                            egui::CollapsingHeader::new(
                                egui::RichText::new(format!("💡 Impostazioni Luce ({} · {})", lc.kind.label(), mode_tag))
                                    .strong()
                                    .color(Color32::from_rgb(248, 214, 112)),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(20, 23, 29))
                                    .rounding(egui::Rounding::same(5.0))
                                    .inner_margin(egui::Margin::same(7.0))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.small("Tipo di Luce:");
                                            egui::ComboBox::from_id_salt("details_light_kind")
                                                .selected_text(lc.kind.label())
                                                .show_ui(ui, |ui| {
                                                    for k in LightKind::ALL {
                                                        if ui.selectable_value(&mut lc.kind, k, k.label()).changed() {
                                                            ent.class_name = k.class_name().into();
                                                            let allowed = engine_core::world::LightPhotometricUnit::for_kind(k);
                                                            if !allowed.contains(&lc.photometric_unit) {
                                                                lc.photometric_unit = engine_core::world::LightPhotometricUnit::Unitless;
                                                            }
                                                        }
                                                    }
                                                });
                                        });
                                        ui.horizontal(|ui| {
                                            ui.small("Preset Rapido (24):");
                                            egui::ComboBox::from_id_salt("details_light_preset_24")
                                                .selected_text("Applica Preset...")
                                                .show_ui(ui, |ui| {
                                                    for preset in engine_render::lighting_library::LightPresetKind::ALL {
                                                        if ui.selectable_label(false, preset.label()).clicked() {
                                                            *lc = preset.to_light_component();
                                                            ent.class_name = lc.kind.class_name().into();
                                                        }
                                                    }
                                                });
                                        });
                                        ui.horizontal(|ui| {
                                            ui.checkbox(&mut lc.physical_mode, "Modalità Fisica (1/d²)")
                                                .on_hover_text("Disattiva per preservare l'illuminazione Legacy delle scene esistenti; attiva per attenuazione inversa quadratica e unità Lux/Candela/Lumen/Nits.");
                                            if !lc.physical_mode && ui.small_button("Migra -> Fisica").clicked() {
                                                *lc = engine_render::physical_lighting::migrate_legacy_light(lc);
                                            }
                                        });
                                        if lc.physical_mode {
                                            let allowed = engine_core::world::LightPhotometricUnit::for_kind(lc.kind);
                                            if !allowed.contains(&lc.photometric_unit) {
                                                lc.photometric_unit = engine_core::world::LightPhotometricUnit::Unitless;
                                            }
                                            ui.horizontal(|ui| {
                                                ui.small("Unità Fotometrica:");
                                                egui::ComboBox::from_id_salt("details_light_unit")
                                                    .selected_text(lc.photometric_unit.label())
                                                    .show_ui(ui, |ui| {
                                                        for &u in allowed {
                                                            ui.selectable_value(&mut lc.photometric_unit, u, u.label());
                                                        }
                                                    });
                                            });
                                        }
                                        ui.horizontal(|ui| {
                                            ui.small("Colore Luce:");
                                            ui.color_edit_button_rgb(&mut lc.color);
                                        });
                                        ui.checkbox(&mut lc.use_temperature, "Usa Temperatura Colore (Kelvin)");
                                        if lc.use_temperature {
                                            ui.add(
                                                egui::Slider::new(&mut lc.color_temperature_k, 1500.0..=15000.0)
                                                    .step_by(50.0)
                                                    .text("Temperatura (K)"),
                                            );
                                            ui.add(egui::Slider::new(&mut lc.color_tint, -1.0..=1.0).text("Tint (Verde/Magenta)"));
                                            ui.checkbox(&mut lc.normalize_temperature_luminance, "Normalizza Luminanza (Flusso Costante)");
                                            ui.horizontal(|ui| {
                                                ui.small("Preset:");
                                                for &(lbl, k) in &[("2800K", 2800.0), ("4500K", 4500.0), ("6500K", 6500.0), ("10000K", 10000.0)] {
                                                    if ui.small_button(lbl).clicked() {
                                                        lc.color_temperature_k = k;
                                                    }
                                                }
                                            });
                                        }
                                        let (int_range, int_label) = if !lc.physical_mode {
                                            (0.0..=15.0, "Intensità")
                                        } else {
                                            match lc.photometric_unit {
                                                engine_core::world::LightPhotometricUnit::Lux => (0.0..=150000.0, "Illuminamento (Lux)"),
                                                engine_core::world::LightPhotometricUnit::Lumen => (0.0..=50000.0, "Flusso Luminoso (lm)"),
                                                engine_core::world::LightPhotometricUnit::Candela => (0.0..=10000.0, "Intensità (cd)"),
                                                engine_core::world::LightPhotometricUnit::Nits => (0.0..=50000.0, "Luminanza (Nits)"),
                                                engine_core::world::LightPhotometricUnit::Unitless => (0.0..=25.0, "Intensità Fisica"),
                                            }
                                        };
                                        ui.add(egui::Slider::new(&mut lc.intensity, int_range).text(int_label));
                                        if matches!(lc.kind, LightKind::Point | LightKind::Spot | LightKind::Rect | LightKind::Disk | LightKind::Sphere | LightKind::Tube) {
                                            ui.add(egui::Slider::new(&mut lc.radius, 1.0..=60.0).text("Raggio Illuminazione (m)"));
                                            if lc.physical_mode || lc.kind.is_area() {
                                                ui.add(egui::Slider::new(&mut lc.source_radius, 0.03..=2.5).text("Raggio Sorgente (m)"));
                                            }
                                        }
                                        if lc.kind == LightKind::Spot {
                                            ui.add(egui::Slider::new(&mut lc.inner_cone_deg, 1.0..=80.0).text("Cono Interno (°)"));
                                            ui.add(egui::Slider::new(&mut lc.outer_cone_deg, 2.0..=88.0).text("Cono Esterno (°)"));
                                            if lc.outer_cone_deg < lc.inner_cone_deg + 1.0 {
                                                lc.outer_cone_deg = (lc.inner_cone_deg + 1.0).min(88.0);
                                            }
                                        }
                                        if lc.kind == LightKind::Rect {
                                            ui.add(egui::Slider::new(&mut lc.rect_width, 0.2..=12.0).text("Larghezza Pannello (m)"));
                                            ui.add(egui::Slider::new(&mut lc.rect_height, 0.2..=12.0).text("Altezza Pannello (m)"));
                                        }
                                        if lc.kind == LightKind::Tube {
                                            ui.add(egui::Slider::new(&mut lc.tube_length, 0.2..=10.0).text("Lunghezza Tubo (m)"));
                                        }
                                        if matches!(lc.kind, LightKind::Rect | LightKind::Disk) {
                                            ui.checkbox(&mut lc.two_sided, "Emissione Bifacciale (Two-Sided)");
                                        }
                                        ui.horizontal(|ui| {
                                            ui.checkbox(&mut lc.cast_shadows, "Ombre Dinamiche");
                                            ui.checkbox(&mut lc.is_static, "Luce Statica");
                                        });
                                        egui::CollapsingHeader::new("Contributi & Layer Avanzati")
                                            .default_open(false)
                                            .show(ui, |ui| {
                                                ui.add(egui::Slider::new(&mut lc.direct_intensity_scale, 0.0..=3.0).text("Diretta"));
                                                ui.add(egui::Slider::new(&mut lc.indirect_intensity_scale, 0.0..=3.0).text("Indiretta (GI)"));
                                                ui.add(egui::Slider::new(&mut lc.specular_intensity_scale, 0.0..=3.0).text("Speculare"));
                                                ui.add(egui::Slider::new(&mut lc.volumetric_intensity_scale, 0.0..=3.0).text("Volumetrica"));
                                            });
                                        if matches!(lc.kind, LightKind::Directional | LightKind::Spot | LightKind::Rect | LightKind::Disk | LightKind::Tube) {
                                            let (mut yaw, mut pitch, _) = ent.transform.rotation.to_euler(glam::EulerRot::YXZ);
                                            let mut y_deg = yaw.to_degrees();
                                            let mut p_deg = pitch.to_degrees();
                                            let c1 = ui.add(egui::Slider::new(&mut y_deg, -180.0..=180.0).text("Direzione Orizzontale (°)")).changed();
                                            let c2 = ui.add(egui::Slider::new(&mut p_deg, -89.0..=89.0).text("Inclinazione Verticale (°)")).changed();
                                            if c1 || c2 {
                                                yaw = y_deg.to_radians();
                                                pitch = p_deg.to_radians();
                                                ent.transform.rotation = Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
                                            }
                                        }
                                    });
                            });
                            ui.add_space(4.0);
                        }
                    }

                    // ═══ SEZIONE C2: TELECAMERA DI SCENA (FISSA / SEMI-MOVENTE / FONDALE PRE-RENDERIZZATO + DEPTH MAP) ═══
                    if ent.class_name == "CameraActor" && ent.camera.is_none() {
                        ent.camera = Some(engine_core::world::CameraComponent::default());
                    }
                    if (cat_tab == 0 || cat_tab == 2 || cat_tab == 4)
                        && ent.camera.is_some()
                        && matches_q("camera telecamera fov fissa tracking semi movente prerendered fondale depth map")
                    {
                        if let Some(ref mut cam_c) = ent.camera {
                            let mode_badge = match cam_c.mode {
                                engine_core::world::SceneCameraMode::Fixed => "Fissa",
                                engine_core::world::SceneCameraMode::LookAtPlayer => "Semi-Movente",
                            };
                            egui::CollapsingHeader::new(
                                egui::RichText::new(format!("🎥 Impostazioni Telecamera ({})", mode_badge))
                                    .strong()
                                    .color(Color32::from_rgb(104, 206, 255)),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(20, 23, 29))
                                    .rounding(egui::Rounding::same(5.0))
                                    .inner_margin(egui::Margin::same(7.0))
                                    .show(ui, |ui| {
                                        ui.small("Modalità Telecamera:");
                                        ui.horizontal(|ui| {
                                            let is_fixed = cam_c.mode == engine_core::world::SceneCameraMode::Fixed;
                                            if ui
                                                .add(
                                                    egui::Button::new(egui::RichText::new("🔒 Totalmente Fissa").small().color(Color32::WHITE))
                                                        .fill(if is_fixed { theme::UE5_ACCENT } else { Color32::from_rgb(42, 46, 56) }),
                                                )
                                                .on_hover_text("Posizione e inquadratura completamente bloccate (stile Resident Evil classico)")
                                                .clicked()
                                            {
                                                cam_c.mode = engine_core::world::SceneCameraMode::Fixed;
                                            }
                                            if ui
                                                .add(
                                                    egui::Button::new(egui::RichText::new("🎯 Semi-Movente").small().color(Color32::WHITE))
                                                        .fill(if !is_fixed { theme::UE5_ACCENT } else { Color32::from_rgb(42, 46, 56) }),
                                                )
                                                .on_hover_text("La camera resta ferma sul treppiede ma ruota dolcemente seguendo il giocatore")
                                                .clicked()
                                            {
                                                cam_c.mode = engine_core::world::SceneCameraMode::LookAtPlayer;
                                            }
                                        });
                                        ui.add_space(4.0);
                                        ui.add(egui::Slider::new(&mut cam_c.fov_degrees, 20.0..=110.0).text("Campo Visivo (FOV°)"));
                                        ui.add(
                                            egui::Slider::new(&mut cam_c.blend_time_sec, 0.0..=3.0)
                                                .text("Transizione (sec)")
                                                .suffix(" s"),
                                        )
                                        .on_hover_text("0.0 = Taglio istantaneo stile Resident Evil | >0 = Transizione fluida");
                                        ui.add(egui::Slider::new(&mut cam_c.priority, -10..=50).text("Priorità"));
                                        ui.checkbox(&mut cam_c.is_initial_camera, "Telecamera Iniziale del Livello (Avvio PIE)");

                                        if cam_c.mode == engine_core::world::SceneCameraMode::LookAtPlayer {
                                            ui.add_space(4.0);
                                            ui.separator();
                                            ui.colored_label(Color32::from_rgb(138, 210, 250), egui::RichText::new("Inseguimento Rotazionale (Semi-Movente)").small().strong());
                                            ui.add(egui::Slider::new(&mut cam_c.tracking_speed, 0.5..=14.0).text("Velocità Rotazione"));
                                            ui.add(egui::Slider::new(&mut cam_c.target_offset_y, 0.0..=2.2).text("Altezza Mira Giocatore (m)"));
                                            ui.add(egui::Slider::new(&mut cam_c.max_yaw_deg, 5.0..=180.0).text("Limite Orizzontale (±°)"));
                                            ui.add(egui::Slider::new(&mut cam_c.max_pitch_deg, 5.0..=80.0).text("Limite Verticale (±°)"));
                                        }

                                        ui.add_space(6.0);
                                        ui.horizontal_wrapped(|ui| {
                                            if ui
                                                .add(egui::Button::new(egui::RichText::new("👁 Anteprima Inquadratura").small().color(Color32::WHITE)).fill(Color32::from_rgb(44, 118, 178)))
                                                .on_hover_text("Guarda attraverso questa telecamera nella Viewport 3D (mostra anche il fondale pre-renderizzato se attivo)")
                                                .clicked()
                                            {
                                                preview_cam = Some((
                                                    ent.transform.position,
                                                    ent.transform.rotation,
                                                    cam_c.fov_degrees,
                                                    cam_c.use_prerendered,
                                                    cam_c.prerendered_plate_path.clone(),
                                                    cam_c.depth_map_path.clone(),
                                                ));
                                            }
                                            if ui
                                                .add(egui::Button::new(egui::RichText::new("📍 Allinea a Vista Attuale").small().color(Color32::WHITE)).fill(Color32::from_rgb(54, 128, 86)))
                                                .on_hover_text("Copia posizione e direzione attuali della Viewport 3D dentro questa telecamera")
                                                .clicked()
                                            {
                                                let fwd = (self.camera.target - self.camera.position).normalize_or_zero();
                                                if fwd.length_squared() > 1e-4 {
                                                    let yaw = (-fwd.x).atan2(-fwd.z);
                                                    let pitch = fwd.y.clamp(-0.999, 0.999).asin();
                                                    ent.transform.position = self.camera.position;
                                                    ent.transform.rotation = Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
                                                    cam_c.fov_degrees = self.camera.fov_degrees.clamp(20.0, 110.0);
                                                    toast_msg = Some(format!("📍 Telecamera '{}' allineata alla vista Viewport", ent.name));
                                                }
                                            }
                                        });

                                        ui.add_space(6.0);
                                        ui.separator();
                                        ui.colored_label(
                                            Color32::from_rgb(242, 188, 92),
                                            egui::RichText::new("🖼 Fondale Pre-Renderizzato & Depth Map").small().strong(),
                                        );
                                        ui.checkbox(&mut cam_c.use_prerendered, "Usa Fondale Pre-Renderizzato per questa Camera");
                                        if cam_c.use_prerendered {
                                            ui.horizontal(|ui| {
                                                ui.small("Fondale:");
                                                ui.add_sized([125.0, 19.0], egui::TextEdit::singleline(&mut cam_c.prerendered_plate_path).hint_text("path/fondale.png"));
                                                if ui.small_button("📂 Sfoglia").clicked() {
                                                    browse_cam_image = Some(false);
                                                }
                                            });
                                            ui.horizontal(|ui| {
                                                ui.small("Depth Map:");
                                                ui.add_sized([118.0, 19.0], egui::TextEdit::singleline(&mut cam_c.depth_map_path).hint_text("path/depth.png (opzionale)"));
                                                if ui.small_button("📂 Sfoglia").clicked() {
                                                    browse_cam_image = Some(true);
                                                }
                                            });
                                            if ui.small_button("✕ Esci da Anteprima Fondale 2D").clicked() {
                                                disable_prerendered_preview = true;
                                            }
                                        }
                                    });
                            });
                            ui.add_space(4.0);
                        }
                    }

                    // ═══ SEZIONE C3: TRIGGER TELECAMERA (LINK TRIGGER -> CAMERA ACTOR) ═══
                    if ent.class_name == "TriggerVolume" && ent.trigger.is_none() {
                        ent.trigger = Some(engine_core::world::TriggerComponent::default());
                    }
                    if ent.class_name == "CutsceneActor" && ent.cutscene.is_none() {
                        ent.cutscene = Some(engine_core::world::CutsceneComponent::default());
                    }
                    if (cat_tab == 0 || cat_tab == 3 || cat_tab == 4)
                        && ent.cutscene.is_some()
                        && matches_q("cutscene sequenza filmato autoplay dialogo level blueprint")
                    {
                        if let Some(ref mut cs) = ent.cutscene {
                            egui::CollapsingHeader::new(
                                egui::RichText::new("🎬 Cutscene / Level Sequence")
                                    .strong()
                                    .color(Color32::from_rgb(245, 168, 48)),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(20, 23, 29))
                                    .rounding(egui::Rounding::same(5.0))
                                    .inner_margin(egui::Margin::same(7.0))
                                    .show(ui, |ui| {
                                        ui.checkbox(&mut cs.auto_play, "Avvia automaticamente all'inizio (AutoPlay)")
                                            .on_hover_text("Se attivo, la cutscene parte in automatico all'avvio del livello / Nuova Partita. Se disattivo, puoi avviarla dal Level Blueprint con PlayCutscene.");
                                        ui.checkbox(&mut cs.play_once, "Riproduci una sola volta (Play Once)");
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            ui.add_sized([92.0, 18.0], egui::Label::new(egui::RichText::new("ID Sequenza").small()));
                                            ui.text_edit_singleline(&mut cs.cutscene_id);
                                        });
                                        ui.horizontal(|ui| {
                                            ui.add_sized([92.0, 18.0], egui::Label::new(egui::RichText::new("Durata (s)").small()));
                                            ui.add(egui::DragValue::new(&mut cs.duration).speed(0.1).range(1.5..=60.0).suffix(" s"));
                                        });
                                        ui.horizontal(|ui| {
                                            ui.add_sized([92.0, 18.0], egui::Label::new(egui::RichText::new("Speaker").small()));
                                            ui.text_edit_singleline(&mut cs.speaker);
                                        });
                                        ui.horizontal(|ui| {
                                            ui.add_sized([92.0, 18.0], egui::Label::new(egui::RichText::new("Dialogo").small()));
                                            ui.text_edit_singleline(&mut cs.dialogue_line);
                                        });
                                        ui.horizontal(|ui| {
                                            ui.add_sized([92.0, 18.0], egui::Label::new(egui::RichText::new("Sottotitolo (s)").small()));
                                            ui.add(egui::DragValue::new(&mut cs.dialogue_start).speed(0.1).range(0.0..=55.0).prefix("Da "));
                                            ui.add(egui::DragValue::new(&mut cs.dialogue_end).speed(0.1).range(0.5..=60.0).prefix("A "));
                                        });
                                        ui.small(
                                            egui::RichText::new("💡 Richiamabile anche dal Level Blueprint tramite il nodo 'Play Cutscene'.")
                                                .color(Color32::from_rgb(168, 178, 194)),
                                        );
                                    });
                            });
                        }
                    }
                    if (cat_tab == 0 || cat_tab == 3 || cat_tab == 4)
                        && ent.trigger.is_some()
                        && matches_q("trigger camera telecamera link collega cambio inquadratura volume")
                    {
                        if let Some(ref mut trig_c) = ent.trigger {
                            egui::CollapsingHeader::new(
                                egui::RichText::new("🎯 Trigger Telecamera (Cambio Inquadratura)")
                                    .strong()
                                    .color(Color32::from_rgb(192, 148, 255)),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(20, 23, 29))
                                    .rounding(egui::Rounding::same(5.0))
                                    .inner_margin(egui::Margin::same(7.0))
                                    .show(ui, |ui| {
                                        ui.small("Quando il giocatore entra in questo Trigger, la vista passa alla Telecamera collegata:");
                                        ui.add_space(3.0);
                                        let cur_label = trig_c
                                            .linked_camera
                                            .clone()
                                            .unwrap_or_else(|| "(Nessuna Telecamera)".to_string());
                                        ui.horizontal(|ui| {
                                            ui.small("Telecamera:");
                                            egui::ComboBox::from_id_salt("details_trigger_linked_cam")
                                                .selected_text(cur_label)
                                                .show_ui(ui, |ui| {
                                                    if ui.selectable_label(trig_c.linked_camera.is_none(), "(Nessuna)").clicked() {
                                                        trig_c.linked_camera = None;
                                                    }
                                                    for (_, cname) in &all_scene_cameras {
                                                        let sel = trig_c.linked_camera.as_deref() == Some(cname.as_str());
                                                        if ui.selectable_label(sel, cname).clicked() {
                                                            trig_c.linked_camera = Some(cname.clone());
                                                        }
                                                    }
                                                });
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal_wrapped(|ui| {
                                            if ui
                                                .add(egui::Button::new(egui::RichText::new("+ Crea & Collega Camera Qui").small().color(Color32::WHITE)).fill(theme::UE5_ADD_GREEN))
                                                .on_hover_text("Crea subito una nuova CameraActor alla posizione della vista attuale e la collega a questo Trigger")
                                                .clicked()
                                            {
                                                create_cam_for_trigger = true;
                                            }
                                            if let Some(ref lname) = trig_c.linked_camera {
                                                if let Some((cid, _)) = all_scene_cameras.iter().find(|(_, n)| n == lname) {
                                                    if ui.small_button("🎥 Seleziona Camera").clicked() {
                                                        select_entity_after = Some(*cid);
                                                    }
                                                }
                                            }
                                        });
                                        ui.add_space(4.0);
                                        ui.add(egui::Slider::new(&mut trig_c.priority, -10..=50).text("Priorità Trigger"));
                                        ui.add(egui::Slider::new(&mut trig_c.hysteresis_margin, 0.0..=1.0).text("Margine Anti-Sfarfallio (m)"));
                                        ui.checkbox(&mut trig_c.revert_on_exit, "Ripristina Camera precedente all'uscita");
                                        ui.checkbox(&mut trig_c.one_shot, "Attiva solo la prima volta (One-Shot)");
                                    });
                            });
                            ui.add_space(4.0);
                        }
                    }

                    // ═══ SEZIONE D: FISICA & COLLISIONI ═══
                    if (cat_tab == 0 || cat_tab == 3)
                        && matches_q("fisica physics collisione collider gravità rigidbody dinamico statico trigger")
                    {
                        egui::CollapsingHeader::new(
                            egui::RichText::new("⚙ Fisica e Collisioni").strong().color(Color32::from_rgb(225, 232, 245)),
                        )
                        .default_open(true)
                        .show(ui, |ui| {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(20, 23, 29))
                                .rounding(egui::Rounding::same(5.0))
                                .inner_margin(egui::Margin::same(7.0))
                                .show(ui, |ui| {
                                    if self.physics.has_body(sel_id) {
                                        let spd = self.physics.velocity(sel_id).map(|v| v.length()).unwrap_or(0.0);
                                        ui.colored_label(
                                            Color32::from_rgb(108, 230, 148),
                                            format!("● Collisione / Fisica Attiva  (Velocità: {:.2} m/s)", spd),
                                        );
                                        ui.add_space(4.0);
                                        ui.horizontal_wrapped(|ui| {
                                            if ui.small_button("⏹ Ferma").on_hover_text("Azzera immediatamente la velocità dell'oggetto").clicked() {
                                                self.physics.set_velocity(sel_id, Vec3::ZERO);
                                            }
                                            if ui
                                                .small_button("🛡 Collisione Continua (CCD)")
                                                .on_hover_text("Evita che oggetti molto veloci attraversino muri sottili")
                                                .clicked()
                                            {
                                                self.physics.set_ccd_enabled(sel_id, true);
                                            }
                                            if ui
                                                .button(egui::RichText::new("✕ Rimuovi Fisica").small().color(Color32::from_rgb(235, 110, 110)))
                                                .clicked()
                                            {
                                                self.physics.remove_body(sel_id);
                                            }
                                        });
                                        egui::CollapsingHeader::new(egui::RichText::new("Test Rapidi Fisica").small())
                                            .default_open(false)
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    if ui.small_button("⬆ Spinta in Alto").clicked() {
                                                        self.physics.apply_impulse(sel_id, Vec3::new(0.0, 95.0, 0.0));
                                                    }
                                                    if ui.small_button("⟳ Dai Rotazione").clicked() {
                                                        self.physics.apply_torque_impulse(sel_id, Vec3::new(0.0, 28.0, 12.0));
                                                    }
                                                });
                                            });
                                    } else {
                                        ui.colored_label(Color32::from_gray(155), "Nessuna fisica attiva su questo oggetto.");
                                        ui.small("Scegli come deve comportarsi nel mondo di gioco:");
                                        ui.add_space(4.0);
                                        let pos = ent.transform.position;
                                        let rot = ent.transform.rotation;
                                        let scl = ent.transform.scale;
                                        let mat_name = ent.material.clone().unwrap_or_else(|| "default".into());
                                        let mesh_name = ent.mesh.clone();
                                        ui.horizontal_wrapped(|ui| {
                                            if ui
                                                .small_button("+ Oggetto Fisico (Cade)")
                                                .on_hover_text("Cade con la gravità e può essere spinto o colpito (es. casse, barili)")
                                                .clicked()
                                            {
                                                let shape = ColliderShapeDesc::Box { half_extents: (scl * 0.5).max(Vec3::splat(0.2)).to_array() };
                                                let desc = self.ctx.materials.read().get(&mat_name)
                                                    .map(|m| RigidBodyDesc::from_material(m, BodyKind::Dynamic, shape.clone()))
                                                    .unwrap_or(RigidBodyDesc { kind: BodyKind::Dynamic, shape, ..Default::default() });
                                                self.physics.add_body(sel_id, pos, rot, &desc);
                                            }
                                            if ui
                                                .small_button("+ Ostacolo Fisso (Muro/Suolo)")
                                                .on_hover_text("Blocca il giocatore e gli oggetti senza muoversi (es. pavimenti, pareti)")
                                                .clicked()
                                            {
                                                let shape = ColliderShapeDesc::Box { half_extents: (scl * 0.5).max(Vec3::splat(0.2)).to_array() };
                                                let desc = self.ctx.materials.read().get(&mat_name)
                                                    .map(|m| RigidBodyDesc::from_material(m, BodyKind::Static, shape.clone()))
                                                    .unwrap_or(RigidBodyDesc { kind: BodyKind::Static, shape, ..Default::default() });
                                                self.physics.add_body(sel_id, pos, rot, &desc);
                                            }
                                            if ui
                                                .small_button("+ Collisione Mesh Precisa")
                                                .on_hover_text("Usa la forma esatta dei triangoli 3D (ideale per scale, rampe o terreni)")
                                                .clicked()
                                            {
                                                if let Some(mn) = &mesh_name {
                                                    if let Some(mdata) = self.ctx.get_mesh_shared(mn) {
                                                        let response = self.ctx.materials.read().get(&mat_name)
                                                            .map(|m| (m.effective_friction(), m.physical.restitution))
                                                            .unwrap_or((0.7, 0.15));
                                                        self.physics.add_trimesh_collider(sel_id, pos, rot, scl, &mdata, response.0, response.1);
                                                    }
                                                }
                                            }
                                            if ui
                                                .small_button("+ Zona Trigger")
                                                .on_hover_text("Non blocca il passaggio ma rileva quando il giocatore entra nell'area")
                                                .clicked()
                                            {
                                                let shape = ColliderShapeDesc::Box { half_extents: (scl * 0.5).max(Vec3::splat(0.3)).to_array() };
                                                self.physics.add_body(sel_id, pos, rot, &RigidBodyDesc { kind: BodyKind::Static, is_sensor: true, shape, ..Default::default() });
                                            }
                                        });
                                    }
                                });
                        });
                        ui.add_space(4.0);
                    }

                    // ═══ SEZIONE E: COMPONENTI & IMPOSTAZIONI GAMEPLAY ═══
                    if (cat_tab == 0 || cat_tab == 4)
                        && matches_q("componenti logica gameplay proprietà tick nascosto massa vita")
                    {
                        egui::CollapsingHeader::new(
                            egui::RichText::new("🧩 Componenti e Comportamento").strong().color(Color32::from_rgb(225, 232, 245)),
                        )
                        .default_open(cat_tab == 4)
                        .show(ui, |ui| {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(20, 23, 29))
                                .rounding(egui::Rounding::same(5.0))
                                .inner_margin(egui::Margin::same(7.0))
                                .show(ui, |ui| {
                                    ui.small(egui::RichText::new("Componenti collegati:").color(Color32::from_gray(165)));
                                    let comp_keys: Vec<String> = ent
                                        .components
                                        .keys()
                                        .filter(|k| !k.starts_with('_'))
                                        .cloned()
                                        .collect();
                                    let mut remove_comp: Option<String> = None;
                                    if comp_keys.is_empty() {
                                        ui.small("  • Trasformazione Scena (Base)");
                                    } else {
                                        for ck in &comp_keys {
                                            let friendly_comp = match ck.as_str() {
                                                "SceneComponent" => "Trasformazione Scena (SceneComponent)",
                                                "StaticMeshComponent" => "Modello 3D (StaticMeshComponent)",
                                                other => other,
                                            };
                                            ui.horizontal(|ui| {
                                                ui.small(format!("  • {}", friendly_comp));
                                                if ck != "SceneComponent" {
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        if ui.small_button("✕").on_hover_text("Rimuovi componente").clicked() {
                                                            remove_comp = Some(ck.clone());
                                                        }
                                                    });
                                                }
                                            });
                                        }
                                    }
                                    if let Some(rc) = remove_comp {
                                        ent.components.remove(&rc);
                                    }

                                    let mut avail_comps: Vec<String> = self
                                        .ctx
                                        .classes
                                        .read()
                                        .classes
                                        .values()
                                        .filter(|c| c.is_component)
                                        .map(|c| c.name.clone())
                                        .collect();
                                    avail_comps.sort();
                                    ui.add_space(3.0);
                                    ui.menu_button("+ Aggiungi Componente", |ui| {
                                        for cname in &avail_comps {
                                            if ui.button(cname).clicked() {
                                                ent.components.entry(cname.clone()).or_insert_with(|| json!({ "active": true }));
                                                ui.close_menu();
                                            }
                                        }
                                    });

                                    // Proprietà di gameplay tradotte in italiano chiaro!
                                    if let Some(serde_json::Value::Object(prop_map)) = ent.components.get_mut("_Properties") {
                                        if !prop_map.is_empty() {
                                            ui.add_space(6.0);
                                            ui.separator();
                                            ui.small(egui::RichText::new("Opzioni Oggetto:").color(Color32::from_gray(165)));
                                            let mut keys: Vec<String> = prop_map.keys().cloned().collect();
                                            keys.sort();
                                            for k in keys {
                                                let friendly_label = match k.as_str() {
                                                    "bCanEverTick" => "Aggiorna ogni Frame (Tick)",
                                                    "bHiddenInGame" => "Nascondi durante il Gioco",
                                                    "bReplicates" => "Sincronizza in Rete",
                                                    "bSimulatePhysics" => "Simula Fisica all'Avvio",
                                                    "bAutoSpawnPlayer" => "Spawn Automatico Giocatore",
                                                    "PlayerStartTag" => "Tag Punto di Spawn",
                                                    "InitialLifeSpan" => "Durata Vita (sec, 0=Infinita)",
                                                    "MassKg" => "Massa (kg)",
                                                    "Mobility" => continue, // Già gestito in Trasformazione!
                                                    other => other,
                                                };
                                                if !q.is_empty()
                                                    && !friendly_label.to_lowercase().contains(&q)
                                                    && !k.to_lowercase().contains(&q)
                                                {
                                                    continue;
                                                }
                                                if let Some(val) = prop_map.get_mut(&k) {
                                                    ui.horizontal(|ui| {
                                                        ui.add_sized(
                                                            [152.0, 18.0],
                                                            egui::Label::new(egui::RichText::new(friendly_label).small()),
                                                        );
                                                        match val {
                                                            serde_json::Value::Bool(b) => {
                                                                ui.checkbox(b, "");
                                                            }
                                                            serde_json::Value::Number(num) => {
                                                                let mut f = num.as_f64().unwrap_or(0.0) as f32;
                                                                if ui.add(egui::DragValue::new(&mut f).speed(0.1)).changed() {
                                                                    if let Some(n) = serde_json::Number::from_f64(f as f64) {
                                                                        *num = n;
                                                                    }
                                                                }
                                                            }
                                                            serde_json::Value::String(s) => {
                                                                ui.add_sized([105.0, 18.0], egui::TextEdit::singleline(s));
                                                            }
                                                            _ => {
                                                                ui.small(val.to_string());
                                                            }
                                                        }
                                                    });
                                                }
                                            }
                                        }
                                    }
                                });
                        });
                        ui.add_space(4.0);
                    }

                    // ═══ SEZIONE F: IMPOSTAZIONI NEMICO AI (SOLO PER ZOMBIE / NEMICI) ═══
                    if (cat_tab == 0 || cat_tab == 4)
                        && matches_q("nemico zombie ai salute hp danno velocità vista udito")
                    {
                        if let Some(z_rig) = self.zombie_enemies.iter_mut().find(|z| z.entity_id == sel_id) {
                            egui::CollapsingHeader::new(
                                egui::RichText::new("🧟 Intelligenza Artificiale e Statistiche Nemico")
                                    .strong()
                                    .color(Color32::from_rgb(245, 130, 130)),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                egui::Frame::none()
                                    .fill(Color32::from_rgb(20, 23, 29))
                                    .rounding(egui::Rounding::same(5.0))
                                    .inner_margin(egui::Margin::same(7.0))
                                    .show(ui, |ui| {
                                        let hp_frac = (z_rig.hp / z_rig.max_hp.max(1.0)).clamp(0.0, 1.0);
                                        ui.add(
                                            egui::ProgressBar::new(hp_frac).text(format!(
                                                "Salute: {:.0} / {:.0} ({})",
                                                z_rig.hp,
                                                z_rig.max_hp,
                                                if z_rig.alive { "Vivo" } else { "Eliminato" }
                                            )),
                                        );
                                        let mut changed = false;
                                        ui.add_space(3.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.small("Profilo Rapido:");
                                            if ui.small_button("Zombie Classico").clicked() {
                                                z_rig.max_hp = 100.0;
                                                z_rig.hp = 100.0;
                                                z_rig.attack_damage = 15.0;
                                                z_rig.ai.config = engine_gameplay::enemy_ai::EnemyAIConfig::melee_zombie();
                                                changed = true;
                                            }
                                            if ui.small_button("Corridore Veloce").clicked() {
                                                z_rig.max_hp = 65.0;
                                                z_rig.hp = 65.0;
                                                z_rig.attack_damage = 12.0;
                                                z_rig.ai.config = engine_gameplay::enemy_ai::EnemyAIConfig::melee_zombie();
                                                z_rig.ai.config.chase_speed = 3.8;
                                                z_rig.ai.config.sight_radius = 18.0;
                                                changed = true;
                                            }
                                            if ui.small_button("Bruto Corazzato").clicked() {
                                                z_rig.max_hp = 260.0;
                                                z_rig.hp = 260.0;
                                                z_rig.attack_damage = 32.0;
                                                z_rig.ai.config = engine_gameplay::enemy_ai::EnemyAIConfig::melee_zombie();
                                                z_rig.ai.config.chase_speed = 1.1;
                                                z_rig.ai.config.attack_cooldown = 1.9;
                                                changed = true;
                                            }
                                        });
                                        if ui.add(egui::Slider::new(&mut z_rig.max_hp, 20.0..=500.0).text("Salute Massima")).changed() {
                                            if !self.pie_active {
                                                z_rig.hp = z_rig.max_hp;
                                            } else {
                                                z_rig.hp = z_rig.hp.min(z_rig.max_hp);
                                            }
                                            changed = true;
                                        }
                                        changed |= ui.add(egui::Slider::new(&mut z_rig.attack_damage, 1.0..=80.0).text("Danno Attacco")).changed();
                                        changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.chase_speed, 0.5..=8.0).text("Velocità Inseguimento")).changed();
                                        changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.walk_speed, 0.2..=4.0).text("Velocità Pattuglia")).changed();
                                        if ui.add(egui::Slider::new(&mut z_rig.ai.config.sight_radius, 3.0..=35.0).text("Distanza Visiva (m)")).changed() {
                                            z_rig.ai.config.lose_sight_radius = z_rig.ai.config.sight_radius + 3.5;
                                            changed = true;
                                        }
                                        changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.sight_fov_deg, 40.0..=360.0).text("Angolo Visivo (°)")).changed();
                                        changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.hearing_radius, 3.0..=35.0).text("Raggio Udito (m)")).changed();
                                        changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.preferred_attack_range, 0.8..=12.0).text("Distanza Attacco (m)")).changed();
                                        changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.attack_cooldown, 0.3..=4.0).text("Pausa tra Attacchi (s)")).changed();
                                        if changed {
                                            z_rig.sync_props_to_entity(ent);
                                        }
                                    });
                            });
                            ui.add_space(4.0);
                        }
                    }

                    // ═══ SEZIONE G: AMBIENTE GLOBALE & POST-FX (chiusa di default, aperta sulle luci cielo/sole) ═══
                    let is_sky_or_sun = ent
                        .light
                        .as_ref()
                        .is_some_and(|l| matches!(l.kind, LightKind::Directional | LightKind::SkyLight));
                    if (cat_tab == 0 || cat_tab == 2)
                        && matches_q("ambiente globale illuminazione gi sole bloom saturazione effetti video")
                    {
                        egui::CollapsingHeader::new(
                            egui::RichText::new("☀ Ambiente Globale e Effetti Visivi (Scena)").color(Color32::from_rgb(195, 205, 220)),
                        )
                        .default_open(is_sky_or_sun)
                        .show(ui, |ui| {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(20, 23, 29))
                                .rounding(egui::Rounding::same(5.0))
                                .inner_margin(egui::Margin::same(7.0))
                                .show(ui, |ui| {
                                    if let Some(r) = self.renderer.as_mut() {
                                        if ui.add(egui::Slider::new(&mut self.sun_angle, 0.0..=std::f32::consts::TAU).text("Rotazione Sole")).changed() {
                                            let new_dir =
                                                Vec3::new(self.sun_angle.cos() * 0.65, 0.75, self.sun_angle.sin() * 0.65).normalize();
                                            r.settings.sun_direction = new_dir;
                                            sync_sun_dir = Some(new_dir);
                                        }
                                        if ui.add(egui::DragValue::new(&mut r.settings.gi_intensity).range(0.0..=f32::MAX).speed(0.01).prefix("Luce indiretta (GI) ")).changed() {
                                            self.engine_settings.gi_intensity = r.settings.gi_intensity;
                                            sync_gi_intensity = Some(r.settings.gi_intensity);
                                        }
                                        if ui.add(egui::DragValue::new(&mut r.settings.bloom_intensity).range(0.0..=f32::MAX).speed(0.01).prefix("Bagliore luci (Bloom) ")).changed() {
                                            self.engine_settings.bloom_intensity = r.settings.bloom_intensity;
                                        }
                                        if ui.add(egui::DragValue::new(&mut r.settings.saturation).range(0.0..=f32::MAX).speed(0.01).prefix("Saturazione colori ")).changed() {
                                            self.engine_settings.saturation = r.settings.saturation;
                                        }
                                        ui.add_space(4.0);
                                        ui.label(egui::RichText::new("Preset Artistici Anime Cinematografici:").small().strong());
                                        ui.horizontal_wrapped(|ui| {
                                            let presets: [(&str, f32, f32, f32, f32, f32, f32); 6] = [
                                                ("Anime Daylight", 0.9, 2.45, 1.05, 0.22, 1.08, 1.06),
                                                ("Anime Sunset",   2.6, 1.85, 1.15, 0.34, 1.14, 1.04),
                                                ("Anime Night",    4.2, 0.18, 0.72, 0.38, 1.12, 1.18),
                                                ("Anime Rain",     3.7, 0.55, 0.85, 0.30, 0.98, 1.05),
                                                ("Anime Neon",     4.5, 0.12, 0.90, 0.48, 1.24, 1.22),
                                                ("Anime Concert",  4.8, 0.22, 1.10, 0.52, 1.28, 1.20),
                                            ];
                                            for (label, ang, sun_i, gi_i, bloom_i, sat_i, exp_i) in presets {
                                                if ui.small_button(label).clicked() {
                                                    self.sun_angle = ang;
                                                    let elev = if sun_i < 0.35 { 0.22 } else if sun_i < 1.9 { 0.32 } else { 0.75 };
                                                    let new_dir = Vec3::new(ang.cos() * 0.65, elev, ang.sin() * 0.65).normalize();
                                                    r.settings.sun_direction = new_dir;
                                                    sync_sun_dir = Some(new_dir);
                                                    r.settings.gi_intensity = gi_i;
                                                    self.engine_settings.gi_intensity = gi_i;
                                                    self.engine_settings.sun_intensity = sun_i;
                                                    sync_gi_intensity = Some(gi_i);
                                                    r.settings.bloom_intensity = bloom_i;
                                                    self.engine_settings.bloom_intensity = bloom_i;
                                                    r.settings.saturation = sat_i;
                                                    self.engine_settings.saturation = sat_i;
                                                    r.settings.exposure = exp_i;
                                                    self.engine_settings.exposure = exp_i;
                                                }
                                            }
                                        });
                                        egui::CollapsingHeader::new(egui::RichText::new("Effetti video").small())
                                            .default_open(false)
                                            .show(ui, |ui| {
                                                egui::Grid::new("viewport_video_effect_controls").show(ui, |ui| {
                                                    let effects = &mut self.engine_settings.video_effects;
                                                    if super::engine_settings_window::draw_video_effect_controls(ui, effects) {
                                                        r.settings.apply_video_effects(effects);
                                                    }
                                                });
                                            });
                                    }
                                });
                        });
                    }

                    // ═══ SEZIONE G2: UNIVERSAL REFLECTED GAMEPLAY COMPONENTS (Mandato 50 WS82) ═══
                    if cat_tab == 0 && matches_q("reflection dragon npc interactable trigger targeting ui component") {
                        let pdir_refl = self.current_project.project_dir();
                        let refl_reg = self.ctx.reflection.read();
                        crate::creation_wizards::draw_universal_reflected_components_inspector(
                            ui,
                            ent,
                            &refl_reg,
                            &pdir_refl,
                            &all_actor_names,
                            &mut self.creation_wizards,
                        );
                    }

                    // ═══ SEZIONE H: COMPLETE PREFAB VISUAL OVERRIDES & ANIME SHADING INSPECTOR (Mandato 50 WS84) ═══
                    if cat_tab == 0 && matches_q("prefab override variant nested compare anime toon cel shading wetness") {
                        egui::CollapsingHeader::new(
                            egui::RichText::new("🧩 Prefab Visual Overrides, Variants & Anime Shading").color(Color32::from_rgb(195, 165, 245)),
                        )
                        .default_open(false)
                        .show(ui, |ui| {
                            egui::Frame::none()
                                .fill(Color32::from_rgb(20, 23, 29))
                                .rounding(egui::Rounding::same(5.0))
                                .inner_margin(egui::Margin::same(7.0))
                                .show(ui, |ui| {
                                    let pdir_pf = self.current_project.project_dir();
                                    deferred_prefab_action = crate::creation_wizards::draw_complete_prefab_overrides_inspector(
                                        ui,
                                        ent,
                                        &pdir_pf,
                                        &mut self.creation_wizards,
                                    );
                                    if let Some(mat_name) = ent.material.clone() {
                                        let mut mats = self.ctx.materials.write();
                                        if let Some(m) = mats.get_mut(&mat_name) {
                                            ui.separator();
                                            let mut is_anime = m.shading_model == engine_core::material::MaterialShadingModel::StylizedAnime;
                                            if ui.checkbox(&mut is_anime, "Dragon Anime Cel Shading + Ink Outline").changed() {
                                                m.shading_model = if is_anime {
                                                    engine_core::material::MaterialShadingModel::StylizedAnime
                                                } else {
                                                    engine_core::material::MaterialShadingModel::DefaultLit
                                                };
                                            }
                                            ui.add(egui::Slider::new(&mut m.roughness, 0.04..=1.0).text("Roughness"));
                                            ui.add(egui::Slider::new(&mut m.physical.wetness, 0.0..=1.0).text("Wetness (Bagnato)"));
                                        }
                                    }
                                });
                        });
                    }
                });
        }

        // Capture 1 clean Undo snapshot per Details edit/drag & sync Physics transform!
        if let (Some(prev), Some(curr)) = (pre_edit_ent, w.get(sel_id)) {
            let tf_changed = (curr.transform.position - prev.transform.position).length_squared()
                > 1e-6
                || (curr.transform.rotation.dot(prev.transform.rotation)).abs() < 0.999999
                || (curr.transform.scale - prev.transform.scale).length_squared() > 1e-6;
            let prop_changed = tf_changed
                || curr.light != prev.light
                || curr.material != prev.material
                || curr.mesh != prev.mesh
                || curr.name != prev.name
                || curr.active != prev.active;
            if tf_changed {
                self.physics.set_body_transform(
                    sel_id,
                    curr.transform.position,
                    curr.transform.rotation,
                );
                self.cached_obstacles.clear();
                self.cached_obstacles_entity_count = usize::MAX;
            }
            if curr.material != prev.material {
                let response = curr
                    .material
                    .as_deref()
                    .and_then(|name| {
                        self.ctx
                            .materials
                            .read()
                            .get(name)
                            .map(|m| (m.effective_friction(), m.physical.restitution))
                    })
                    .unwrap_or((
                        RigidBodyDesc::default().friction,
                        RigidBodyDesc::default().restitution,
                    ));
                self.physics
                    .set_surface_response(sel_id, response.0, response.1);
            }
            if prop_changed {
                let already_pushed = ui
                    .ctx()
                    .data(|d| d.get_temp::<bool>(undo_drag_id).unwrap_or(false));
                if !already_pushed {
                    self.ctx
                        .undo
                        .write()
                        .push_entity_edit(&w, prev, pre_edit_revision);
                    if ui.input(|i| i.pointer.any_down()) {
                        ui.ctx().data_mut(|d| d.insert_temp(undo_drag_id, true));
                    }
                }
            }
        }
        if let Some(new_ent) = deferred_spawn_ent {
            w.spawn(new_ent);
        }
        if let Some(pf_act) = deferred_prefab_action {
            match pf_act {
                crate::creation_wizards::DeferredPrefabWorldAction::Propagate {
                    prefab,
                    library,
                    policy,
                } => {
                    let (upd, pres) = prefab.propagate_to_world(&mut w, &library, policy);
                    self.status_toast = Some((
                        format!("📡 Prefab propagato: {upd} istanze aggiornate ({pres} override preservati)"),
                        std::time::Instant::now(),
                    ));
                }
                crate::creation_wizards::DeferredPrefabWorldAction::SpawnNestedChild {
                    parent_id,
                    child_prefab_name,
                    local_offset,
                    library,
                } => {
                    if let Some(child_pf) = library.get(&child_prefab_name).cloned() {
                        let parent_pos = w
                            .get(parent_id)
                            .map(|e| e.transform.position)
                            .unwrap_or(Vec3::ZERO);
                        let cids = child_pf.spawn_into_ex(&mut w, &library, parent_pos + local_offset, 1);
                        if let Some(&first_cid) = cids.first() {
                            if let Some(ce) = w.get_mut(first_cid) {
                                ce.parent = Some(parent_id);
                                ce.transform.position = local_offset;
                            }
                        }
                    }
                }
            }
        }
        let mut snap_result = None;
        if request_snap_floor {
            let meshes = self.ctx.asset_registry.read();
            snap_result = crate::viewport_helpers::snap_entity_to_floor(&mut w, &meshes, sel_id);
        }
        if let Some((p, r, _, _)) = &snap_result {
            self.physics.set_body_transform(sel_id, *p, *r);
        }
        if sync_sun_dir.is_some() || sync_gi_intensity.is_some() {
            for light_ent in w.entities.values_mut() {
                if let Some(ref mut lc) = light_ent.light {
                    if let Some(sdir) = sync_sun_dir {
                        if lc.kind == LightKind::Directional {
                            let fwd = (-sdir).normalize_or_zero();
                            let yaw = (-fwd.x).atan2(-fwd.z);
                            let pitch = fwd.y.clamp(-0.999, 0.999).asin();
                            light_ent.transform.rotation =
                                Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
                        }
                    }
                    if let Some(gi) = sync_gi_intensity {
                        if lc.kind == LightKind::SkyLight {
                            lc.intensity = gi;
                        }
                    }
                }
            }
        }
        drop(w);

        if let Some(is_depth) = browse_cam_image {
            let ps = "Add-Type -AssemblyName System.Windows.Forms; \
                      $d = New-Object System.Windows.Forms.OpenFileDialog; \
                      $d.Title = 'Seleziona Immagine Fondale / Depth Map (PNG/JPG)'; \
                      $d.Filter = 'Immagini (*.png;*.jpg;*.jpeg)|*.png;*.jpg;*.jpeg|Tutti i file (*.*)|*.*'; \
                      if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { [Console]::WriteLine($d.FileName) }";
            if let Ok(out) = std::process::Command::new("powershell")
                .args([
                    "-NoProfile",
                    "-STA",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    ps,
                ])
                .output()
            {
                let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !picked.is_empty() {
                    if let Some(ent) = self.ctx.world.write().get_mut(sel_id) {
                        if let Some(ref mut cam_c) = ent.camera {
                            if is_depth {
                                cam_c.depth_map_path = picked.clone();
                                toast_msg = Some("✓ Depth Map collegata alla telecamera".into());
                            } else {
                                cam_c.prerendered_plate_path = picked.clone();
                                cam_c.use_prerendered = true;
                                toast_msg = Some(
                                    "✓ Fondale pre-renderizzato collegato alla telecamera".into(),
                                );
                            }
                        }
                    }
                }
            }
        }
        if create_cam_for_trigger {
            let n = self.ctx.world.read().entities.len() + 1;
            let cam_name = format!("CameraActor_{}", n);
            let fwd = (self.camera.target - self.camera.position).normalize_or_zero();
            let rot = if fwd.length_squared() > 1e-4 {
                let yaw = (-fwd.x).atan2(-fwd.z);
                let pitch = fwd.y.clamp(-0.999, 0.999).asin();
                Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0)
            } else {
                Quat::IDENTITY
            };
            let cam_id = self.spawn_billboard_actor(
                &cam_name,
                "CameraActor",
                self.camera.position,
                rot,
                Vec3::ONE,
                "Camera",
            );
            if let Some(cam_e) = self.ctx.world.write().get_mut(cam_id) {
                if let Some(ref mut c) = cam_e.camera {
                    c.fov_degrees = self.camera.fov_degrees.clamp(20.0, 110.0);
                }
            }
            if let Some(trig_e) = self.ctx.world.write().get_mut(sel_id) {
                if let Some(ref mut t) = trig_e.trigger {
                    t.linked_camera = Some(cam_name.clone());
                }
            }
            self.selected_entity = Some(sel_id);
            toast_msg = Some(format!("✓ Creata e collegata '{}' al Trigger!", cam_name));
        }
        if let Some((cpos, crot, cfov, use_pre, plate_p, depth_p)) = preview_cam {
            let fwd = (crot * -Vec3::Z).normalize_or_zero();
            self.camera.position = cpos;
            self.camera.target = cpos + fwd * 3.5;
            self.camera.fov_degrees = cfov;
            if use_pre && !plate_p.trim().is_empty() {
                if let Some(r) = self.renderer.as_mut() {
                    let ws = crate::packager::resolve_workspace_root();
                    let pp = {
                        let p = std::path::PathBuf::from(&plate_p);
                        if p.is_absolute() {
                            p
                        } else {
                            ws.join(p)
                        }
                    };
                    let dp = if depth_p.trim().is_empty() {
                        None
                    } else {
                        let p = std::path::PathBuf::from(&depth_p);
                        Some(if p.is_absolute() { p } else { ws.join(p) })
                    };
                    r.prerendered_mode = true;
                    let _ = r.load_prerendered_plate(&pp, dp.as_deref());
                }
            } else if let Some(r) = self.renderer.as_mut() {
                r.prerendered_mode = false;
            }
            toast_msg = Some("👁 Anteprima Telecamera attiva nella Viewport".into());
        }
        if disable_prerendered_preview {
            if let Some(r) = self.renderer.as_mut() {
                r.prerendered_mode = false;
            }
            toast_msg = Some("✓ Anteprima fondale 2D disattivata".into());
        }
        if let Some(target_id) = select_entity_after {
            self.selected_entity = Some(target_id);
        }

        if let Some(msg) = toast_msg {
            self.show_toast(msg);
        }
        if let Some(bp_name) = open_bp_tab {
            self.open_editor_tab(crate::app::editor_tabs::EditorTab::Blueprint(bp_name));
        }
        if let Some(sys_opt) = open_niagara_tab {
            if let Some(sys) = sys_opt {
                self.active_niagara_system = sys;
            }
            self.open_editor_tab(crate::app::editor_tabs::EditorTab::NiagaraVfx);
        }
    }
}
