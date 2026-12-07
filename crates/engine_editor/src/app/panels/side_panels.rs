//! UE5 Modular Side Panels: Place Actors (Left), World Outliner (Far-Right) & Details Inspector (Inner-Right).

use crate::{theme, ue5_panels, DetachablePanel, EditorApp, EditorMode};
use egui::Color32;
use engine_core::prefab::Prefab;
use engine_core::world::{Entity, EntityId, LightComponent, LightKind, Transform};
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use engine_world::blockout::{bevel_polygon_2d, extrude_polygon, round_mesh_vertices};
use engine_world::geo_lidar::{import_geojson_city, import_lidar_xyz_to_terrain, sample_palermo_geojson, GeoOrigin};
use engine_world::terrain::TerrainBrush;
use glam::{Quat, Vec3};
use serde_json::json;

impl EditorApp {
    pub(crate) fn draw_side_panels(&mut self, ui_ctx: &egui::Context, level_name: &str) {
            // 4. LEFT PANEL: UE5 "Place Actors" (Modular: Docked, Floating, OS Pop-Out, or Hidden!)
            if self.show_place_actors && !self.is_panel_external(DetachablePanel::PlaceActors) {
                let is_floating = self.place_actors_floating;
                let mut pop_os = false;
                let mut draw_place_actors = |ui: &mut egui::Ui| {
                    let title = if self.editor_mode == EditorMode::Landscape { "Landscape" } else { "Place Actors" };
                    if ue5_panels::draw_modular_panel_header(ui, title, &mut self.place_actors_floating, &mut self.show_place_actors) {
                        pop_os = true;
                    }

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
                            self.ctx.meshes.write().insert(name.clone(), mesh);
                            self.spawn_actor(&name, &name, "rock", Vec3::new(5.0, 0.0, -4.0), "Blockout");
                        }
                        if ui.button("◯ Round / Smooth Selected Mesh").clicked() {
                            if let Some(sel) = self.selected_entity {
                                let mesh_name = self.ctx.world.read().get(sel).and_then(|e| e.mesh.clone());
                                if let Some(mn) = mesh_name {
                                    if let Some(m) = self.ctx.meshes.write().get_mut(&mn) {
                                        round_mesh_vertices(m, 2, 0.35);
                                    }
                                    if let Some(r) = self.renderer.as_mut() {
                                        r.invalidate_mesh(&mn);
                                    }
                                }
                            }
                        }
                        if ui.button("⛰ Import LiDAR Cloud (Sample)").clicked() {
                            let sample_lidar = "0 0.2 0\n8 1.5 0\n16 0.4 0\n0 0.8 8\n8 3.6 8\n16 1.2 8\n0 0.3 16\n8 1.4 16\n16 0.5 16\n";
                            if let Ok((_, lmesh)) = import_lidar_xyz_to_terrain("LiDAR_MontePellegrino", sample_lidar, 16) {
                                self.ctx.meshes.write().insert("lidar_mesh".into(), lmesh);
                                self.spawn_actor("LiDAR_Scan", "lidar_mesh", "rock", Vec3::new(-9.0, 0.0, -8.0), "LiDAR");
                            }
                        }
                        if ui.button("⚡ Generate Auto-LODs (Selected)").clicked() {
                            if let Some(sel) = self.selected_entity {
                                let mesh_name = self.ctx.world.read().get(sel).and_then(|e| e.mesh.clone());
                                if let Some(mn) = mesh_name {
                                    if let Some(m) = self.ctx.meshes.write().get_mut(&mn) {
                                        let lod0 = m.triangle_count();
                                        engine_assets::mesh_opt::optimize_mesh_topology(m);
                                        engine_assets::mesh_opt::generate_qem_lods(m, &[(15.0, 0.50), (35.0, 0.22)]);
                                        let lod1 = m.lod_meshes.first().map(|(_, i)| i.len() / 3).unwrap_or(0);
                                        let lod2 = m.lod_meshes.get(1).map(|(_, i)| i.len() / 3).unwrap_or(0);
                                        self.lod_report = format!("{}: LOD0={}t -> LOD1={}t -> LOD2={}t (QEM)", mn, lod0, lod1, lod2);
                                        self.ctx.logger.info("Optimizer", self.lod_report.clone());
                                    }
                                    if let Some(r) = self.renderer.as_mut() {
                                        r.invalidate_mesh(&mn);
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
                            ui.selectable_value(&mut self.brush_kind, TerrainBrush::Flatten { target_height: 0 }, "Flatten");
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
                            egui::TextEdit::singleline(&mut self.place_search).hint_text("Search actor types..."),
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
                                let btn = egui::Button::new(
                                    egui::RichText::new(lbl)
                                        .size(10.5)
                                        .color(if selected { Color32::WHITE } else { theme::UE5_TEXT_MUTED }),
                                )
                                .fill(if selected { theme::UE5_ACCENT } else { theme::UE5_HEADER })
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
                        ui.label(egui::RichText::new(cat_header).size(10.0).color(theme::UE5_TEXT_MUTED));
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
                            if matches(3, "Camera Actor", "Cinema / Fixed Camera Actor")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::Camera,
                                    Color32::from_rgb(76, 174, 248),
                                    "Camera Actor",
                                    "Spawn a Scene / Cinema Camera Actor",
                                )
                            {
                                let n = self.ctx.world.read().entities.len() + 1;
                                self.spawn_actor(&format!("CameraActor_{}", n), "cube", "metal", Vec3::new(0.0, 2.2, 4.5), "CameraActor");
                            }
                            if matches(3, "Trigger Volume", "Overlap / Event Trigger Volume")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::Volume,
                                    Color32::from_rgb(168, 120, 246),
                                    "Trigger Volume",
                                    "Spawn an Overlap / Gameplay Trigger Volume",
                                )
                            {
                                let n = self.ctx.world.read().entities.len() + 1;
                                self.spawn_actor(&format!("TriggerVolume_{}", n), "cube", "plastic", Vec3::new(0.0, 1.2, 2.0), "TriggerVolume");
                            }
                            if matches(3, "Player Start", "UE5 Player Spawn Point (PIE)")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::PlayerStart,
                                    theme::UE5_PLAY_GREEN,
                                    "Player Start",
                                    "Player Spawn Point for Play-In-Editor (PIE)",
                                )
                            {
                                let id = self.spawn_player_start(Vec3::new(0.0, 0.0, 1.5), Quat::IDENTITY);
                                self.selected_entity = Some(id);
                            }
                            if self.current_project.template == "SurvivalHorror"
                                && matches(3, "BP_ZombieEnemy", "Reusable Animated Zombie AI Enemy")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::Enemy,
                                    theme::UE5_BRAND_RED,
                                    "BP_ZombieEnemy",
                                    "Reusable Animated Zombie AI Enemy",
                                )
                            {
                                let offset_x = ((self.zombie_enemies.len() % 3) as f32 - 1.0) * 1.8;
                                let offset_z = -3.0 - (self.zombie_enemies.len() / 3) as f32 * 1.5;
                                if let Some(id) = self.spawn_zombie_enemy_at(Vec3::new(offset_x, 0.0, offset_z)) {
                                    self.selected_entity = Some(id);
                                }
                            }
                            if matches(1, "Static Mesh (Cube)", "Static Mesh Primitive Cube")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::Cube,
                                    Color32::from_rgb(205, 210, 220),
                                    "Static Mesh (Cube)",
                                    "Spawn a Static Mesh Cube Primitive",
                                )
                            {
                                self.spawn_actor("SM_Cube", "cube", "plastic", Vec3::new(0.0, 1.5, 2.0), "StaticMesh");
                            }
                            if matches(1, "Sphere", "PBR Metal Sphere")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::Sphere,
                                    theme::UE5_ASSET_MESH,
                                    "Sphere",
                                    "Spawn a PBR Metallic Sphere",
                                )
                            {
                                self.spawn_actor("SM_Sphere", "sphere", "metal", Vec3::new(1.5, 1.5, 2.0), "StaticMesh");
                            }
                            if matches(1, "Blockout Stairs", "Level Prototyping Stairs")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::Stairs,
                                    Color32::from_rgb(170, 178, 192),
                                    "Blockout Stairs",
                                    "Level Prototyping Stairs Brush",
                                )
                            {
                                self.spawn_actor("Blockout_Stairs", "stairs", "iron", Vec3::new(-3.5, 0.0, 3.0), "Blockout");
                            }
                            if matches(2, "Directional Light", "Sun Moon Shadows")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::DirectionalLight,
                                    Color32::from_rgb(245, 205, 72),
                                    "Directional Light",
                                    "Sun / Moon Directional Light with Shadows",
                                )
                            {
                                let n = self.ctx.world.read().entities.len() + 1;
                                let rot = Quat::from_euler(glam::EulerRot::YXZ, 0.6, -0.8, 0.0);
                                let id = self.spawn_light_actor(&format!("DirectionalLight_{}", n), Vec3::new(0.0, 10.0, 0.0), rot, LightComponent::directional());
                                self.selected_entity = Some(id);
                            }
                            if matches(2, "Point Light", "Omni Dynamic Light")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::PointLight,
                                    Color32::from_rgb(248, 192, 68),
                                    "Point Light",
                                    "Omnidirectional Dynamic Point Light",
                                )
                            {
                                let n = self.ctx.world.read().entities.len() + 1;
                                let id = self.spawn_light_actor(&format!("PointLight_{}", n), Vec3::new(0.0, 3.0, 1.5), Quat::IDENTITY, LightComponent::point([1.0, 0.86, 0.65], 3.0, 10.0));
                                self.selected_entity = Some(id);
                            }
                            if matches(2, "Spot Light", "Cone Flashlight Stage")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::SpotLight,
                                    Color32::from_rgb(245, 175, 80),
                                    "Spot Light",
                                    "Cone Flashlight / Stage Spot Light",
                                )
                            {
                                let n = self.ctx.world.read().entities.len() + 1;
                                let rot = Quat::from_euler(glam::EulerRot::YXZ, 0.0, -0.75, 0.0);
                                let id = self.spawn_light_actor(&format!("SpotLight_{}", n), Vec3::new(0.0, 4.5, 2.5), rot, LightComponent::spot([1.0, 0.94, 0.82], 5.0, 14.0, 20.0, 36.0));
                                self.selected_entity = Some(id);
                            }
                            if matches(2, "Rect Light", "Studio Window Area Light")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::RectLight,
                                    Color32::from_rgb(138, 198, 245),
                                    "Rect Light",
                                    "Studio / Window Area Light",
                                )
                            {
                                let n = self.ctx.world.read().entities.len() + 1;
                                let rot = Quat::from_euler(glam::EulerRot::YXZ, 0.0, -0.45, 0.0);
                                let id = self.spawn_light_actor(&format!("RectLight_{}", n), Vec3::new(0.0, 3.5, 3.0), rot, LightComponent::rect([0.92, 0.96, 1.0], 3.5, 12.0, 2.5, 1.4));
                                self.selected_entity = Some(id);
                            }
                            if matches(2, "Sky Light", "Hemisphere GI Sky")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::SkyLight,
                                    Color32::from_rgb(96, 178, 246),
                                    "Sky Light",
                                    "Hemisphere Dynamic GI Sky Light",
                                )
                            {
                                let n = self.ctx.world.read().entities.len() + 1;
                                let id = self.spawn_light_actor(&format!("SkyLight_{}", n), Vec3::new(0.0, 12.0, 0.0), Quat::IDENTITY, LightComponent::sky_light([0.34, 0.54, 0.84], 0.85));
                                self.selected_entity = Some(id);
                            }
                            if matches(4, "Niagara Emitter", "GPU CPU Particle VFX")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::Niagara,
                                    theme::UE5_ASSET_VFX,
                                    "Niagara Emitter",
                                    "GPU/CPU Modular Particle VFX System",
                                )
                            {
                                let name = format!("NS_Emitter_{}", self.niagara.emitters.len() + 1);
                                self.spawn_niagara_actor(name, Vec3::new(1.5, 1.0, 1.5), None);
                            }
                            if matches(4, "Palermo GeoJSON", "Data-Driven 3D City")
                                && ue5_panels::draw_place_actor_card_v2(
                                    ui,
                                    ue5_panels::ActorIconKind::GeoCity,
                                    theme::UE5_ASSET_PROP,
                                    "Palermo GeoJSON",
                                    "Generate Data-Driven 3D City from GeoJSON",
                                )
                            {
                                let _ = import_geojson_city(&sample_palermo_geojson(), GeoOrigin::palermo(), 0.35, &self.ctx);
                                self.quests.notify_event("geojson_imported", 1, &self.ctx);
                            }
                        });
                    }
                };

                let (pa_t, pa_frame) = ue5_panels::animate_window_open(ui_ctx, "place_actors_float", is_floating);
                if is_floating {
                    egui::Window::new("Place Actors")
                        .frame(pa_frame)
                        .default_size([230.0, 420.0])
                        .resizable(true)
                        .show(ui_ctx, |ui| {
                            ui.multiply_opacity(pa_t);
                            draw_place_actors(ui);
                        });
                } else {
                    egui::SidePanel::left("ue5_place_actors")
                        .default_width(225.0)
                        .min_width(185.0)
                        .max_width(340.0)
                        .frame(
                            egui::Frame::none()
                                .fill(theme::UE5_PANEL)
                                .stroke(egui::Stroke::new(1.0_f32, theme::UE5_BORDER))
                                .inner_margin(egui::Margin::same(4.0)),
                        )
                        .show(ui_ctx, draw_place_actors);
                }
                if pop_os {
                    self.pending_popouts.push(DetachablePanel::PlaceActors);
                }
            }

            // 5 & 6. UNIFIED RIGHT DOCK: Outliner (Top) + Details (Bottom), matching UE5 / OrangeEngine!
            let show_ol = self.show_outliner && !self.is_panel_external(DetachablePanel::Outliner);
            let show_dt = self.show_details && !self.is_panel_external(DetachablePanel::Details);
            let dock_ol = show_ol && !self.outliner_floating;
            let dock_dt = show_dt && !self.details_floating;

            let mut ol_pop_os = false;
            let mut dt_pop_os = false;

            if dock_ol || dock_dt {
                egui::SidePanel::right("ue5_right_dock")
                    .default_width(305.0)
                    .min_width(250.0)
                    .max_width(480.0)
                    .frame(
                        egui::Frame::none()
                            .fill(theme::UE5_PANEL)
                            .stroke(egui::Stroke::new(1.0_f32, theme::UE5_BORDER))
                            .inner_margin(egui::Margin::same(4.0)),
                    )
                    .show(ui_ctx, |ui| {
                        let avail = ui.available_size();
                        if dock_ol && dock_dt {
                            let top_h = (avail.y * 0.42).clamp(150.0, (avail.y - 180.0).max(150.0));
                            ui.allocate_ui_with_layout(
                                egui::vec2(avail.x, top_h),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_clip_rect(ui.max_rect());
                                    self.draw_outliner_contents(ui, level_name, &mut ol_pop_os);
                                },
                            );
                            // Crisp dark horizontal splitter bar between Outliner and Details
                            let (div_rect, _) = ui.allocate_exact_size(egui::vec2(avail.x, 4.0), egui::Sense::hover());
                            ui.painter().rect_filled(div_rect, 0.0, theme::UE5_BG_DARKEST);
                            ui.allocate_ui_with_layout(
                                egui::vec2(avail.x, ui.available_height().max(80.0)),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    ui.set_clip_rect(ui.max_rect());
                                    self.draw_details_contents(ui, &mut dt_pop_os);
                                },
                            );
                        } else if dock_ol {
                            self.draw_outliner_contents(ui, level_name, &mut ol_pop_os);
                        } else if dock_dt {
                            self.draw_details_contents(ui, &mut dt_pop_os);
                        }
                    });
            }

            if show_ol && self.outliner_floating {
                let (ol_t, ol_frame) = ue5_panels::animate_window_open(ui_ctx, "outliner_float", true);
                egui::Window::new("Outliner")
                    .frame(ol_frame)
                    .default_size([280.0, 400.0])
                    .resizable(true)
                    .show(ui_ctx, |ui| {
                        ui.multiply_opacity(ol_t);
                        self.draw_outliner_contents(ui, level_name, &mut ol_pop_os);
                    });
            }

            if show_dt && self.details_floating {
                let (dt_t, dt_frame) = ue5_panels::animate_window_open(ui_ctx, "details_float", true);
                egui::Window::new("Details")
                    .frame(dt_frame)
                    .default_size([300.0, 460.0])
                    .resizable(true)
                    .show(ui_ctx, |ui| {
                        ui.multiply_opacity(dt_t);
                        self.draw_details_contents(ui, &mut dt_pop_os);
                    });
            }

            if ol_pop_os {
                self.pending_popouts.push(DetachablePanel::Outliner);
            }
            if dt_pop_os {
                self.pending_popouts.push(DetachablePanel::Details);
            }
    }

    fn draw_outliner_contents(&mut self, ui: &mut egui::Ui, level_name: &str, pop_os: &mut bool) {
                    if ue5_panels::draw_modular_panel_header(ui, "Outliner", &mut self.outliner_floating, &mut self.show_outliner) {
                        *pop_os = true;
                    }
                    ui.add_sized(
                        [ui.available_width(), 22.0],
                        egui::TextEdit::singleline(&mut self.outliner_search).hint_text("Search..."),
                    );
                    egui::Frame::none()
                        .fill(theme::UE5_BG_DARK)
                        .inner_margin(egui::Margin::symmetric(4.0, 2.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (er, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                                ue5_panels::paint_ui_icon(ui.painter(), er, ue5_panels::UiIconKind::EyeOpen, theme::UE5_TEXT_MUTED);
                                ui.label(egui::RichText::new("Item Label").size(10.5).color(theme::UE5_TEXT_MUTED));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(egui::RichText::new("Type").size(10.5).color(theme::UE5_TEXT_MUTED));
                                });
                            });
                        });

                    let q = self.outliner_search.to_lowercase();
                    let mut entities: Vec<(EntityId, String, bool, String, ue5_panels::ActorIconKind, Color32)> = {
                        let w = self.ctx.world.read();
                        w.entities
                            .values()
                            .filter(|e| !e.tags.contains("RemyPart") && !e.tags.contains("ZombiePart") && !e.tags.contains("ImportedPart"))
                            .filter(|e| q.is_empty() || e.name.to_lowercase().contains(&q) || e.class_name.to_lowercase().contains(&q))
                            .map(|e| {
                                let (icon, col) = if let Some(ref lc) = e.light {
                                    match lc.kind {
                                        LightKind::Directional => (ue5_panels::ActorIconKind::DirectionalLight, Color32::from_rgb(245, 205, 72)),
                                        LightKind::Point => (ue5_panels::ActorIconKind::PointLight, Color32::from_rgb(248, 192, 68)),
                                        LightKind::Spot => (ue5_panels::ActorIconKind::SpotLight, Color32::from_rgb(245, 175, 80)),
                                        LightKind::Rect => (ue5_panels::ActorIconKind::RectLight, Color32::from_rgb(138, 198, 245)),
                                        LightKind::SkyLight => (ue5_panels::ActorIconKind::SkyLight, Color32::from_rgb(96, 178, 246)),
                                    }
                                } else if e.class_name == "NiagaraActor" {
                                    (ue5_panels::ActorIconKind::Niagara, theme::UE5_ASSET_VFX)
                                } else if e.class_name == "PlayerStart" {
                                    (ue5_panels::ActorIconKind::PlayerStart, theme::UE5_PLAY_GREEN)
                                } else if e.class_name == "BP_ZombieEnemy" {
                                    (ue5_panels::ActorIconKind::Enemy, theme::UE5_BRAND_RED)
                                } else if e.class_name.contains("Character") {
                                    (ue5_panels::ActorIconKind::Character, theme::UE5_ACCENT)
                                } else if e.class_name.contains("Camera") {
                                    (ue5_panels::ActorIconKind::Camera, Color32::from_rgb(76, 174, 248))
                                } else if e.class_name.contains("Volume") || e.class_name.contains("Trigger") {
                                    (ue5_panels::ActorIconKind::Volume, Color32::from_rgb(168, 120, 246))
                                } else if e.class_name.contains("Foliage") || e.tags.contains("Foliage") {
                                    (ue5_panels::ActorIconKind::Foliage, Color32::from_rgb(74, 188, 96))
                                } else if e.mesh.as_deref() == Some("sphere") {
                                    (ue5_panels::ActorIconKind::Sphere, theme::UE5_ASSET_MESH)
                                } else if e.mesh.as_deref() == Some("stairs") {
                                    (ue5_panels::ActorIconKind::Stairs, Color32::from_rgb(175, 182, 196))
                                } else {
                                    (ue5_panels::ActorIconKind::Cube, Color32::from_rgb(185, 192, 206))
                                };
                                (e.id, e.name.clone(), e.active, e.class_name.clone(), icon, col)
                            })
                            .collect()
                    };
                    entities.sort_by_key(|a| a.1.to_lowercase());
                    let total_count = entities.len();

                    let list_h = (ui.available_height() - 22.0).max(60.0);
                    egui::ScrollArea::vertical()
                        .id_salt("outliner_tree_scroll")
                        .max_height(list_h)
                        .show(ui, |ui| {
                            egui::CollapsingHeader::new(
                                egui::RichText::new(level_name).strong().color(Color32::from_rgb(235, 210, 130)),
                            )
                            .default_open(true)
                            .show(ui, |ui| {
                                for (id, name, active, typ, icon, col) in entities {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        if ue5_panels::draw_eye_toggle_button(ui, active) {
                                            let mut w = self.ctx.world.write();
                                            let new_active = !active;
                                            if let Some(e) = w.get_mut(id) {
                                                e.active = new_active;
                                            }
                                            for child in w.entities.values_mut() {
                                                if child.parent == Some(id) {
                                                    child.active = new_active;
                                                }
                                            }
                                        }
                                        ue5_panels::draw_inline_actor_icon(ui, icon, col);
                                        let sel = self.selected_entity == Some(id);
                                        let row_w = ui.available_width();
                                        let name_w = (row_w - 78.0).max(64.0);
                                        let resp = ui.add_sized(
                                            [name_w, 18.0],
                                            egui::SelectableLabel::new(
                                                sel,
                                                egui::RichText::new(&name).size(11.5),
                                            ),
                                        );
                                        if resp.clicked() {
                                            self.selected_entity = Some(id);
                                        }
                                        if resp.double_clicked() {
                                            self.selected_entity = Some(id);
                                            let w = self.ctx.world.read();
                                            let _ = crate::viewport_helpers::focus_camera_on_entity(&mut self.camera, &w, id);
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let short_typ = if typ.len() > 12 { format!("{}…", &typ[..11]) } else { typ };
                                            ui.label(egui::RichText::new(short_typ).size(10.0).color(theme::UE5_TEXT_MUTED));
                                        });
                                    });
                                }
                            });
                        });

                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "{} actors ({} selected)",
                            total_count,
                            if self.selected_entity.is_some() { 1 } else { 0 }
                        ))
                        .size(10.5)
                        .color(theme::UE5_TEXT_MUTED),
                    );
    }

    fn draw_details_contents(&mut self, ui: &mut egui::Ui, pop_os: &mut bool) {
                    if ue5_panels::draw_modular_panel_header(ui, "Details", &mut self.details_floating, &mut self.show_details) {
                        *pop_os = true;
                    }

                    if let Some(sel_id) = self.selected_entity {
                        let mut sync_sun_dir: Option<Vec3> = None;
                        let mut sync_gi_intensity: Option<f32> = None;
                        let undo_drag_id = egui::Id::new("details_undo_pushed_this_drag");
                        if !ui.input(|i| i.pointer.any_down()) {
                            ui.ctx().data_mut(|d| d.insert_temp(undo_drag_id, false));
                        }
                        let mut w = self.ctx.world.write();
                        let pre_edit_ent = w.get(sel_id).cloned();
                        if let Some(ent) = w.get_mut(sel_id) {
                                ui.horizontal(|ui| {
                                    ui.strong(&ent.name);
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add(egui::Button::new("+ Prefab").fill(theme::UE5_ADD_GREEN)).clicked() {
                                            let pf_name = format!("PF_{}", ent.name);
                                            self.ctx.prefabs.write().insert(Prefab::from_entity(&pf_name, "Custom", ent));
                                            self.ctx.logger.info("Prefab", format!("Saved reusable Prefab '{}'", pf_name));
                                        }
                                    });
                                });
                            let chain = self.ctx.classes.read().inheritance_chain(&ent.class_name);
                            egui::Frame::none()
                                .fill(Color32::from_rgb(38, 72, 118))
                                .rounding(egui::Rounding::same(4.0))
                                .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                                .show(ui, |ui| {
                                    ui.colored_label(egui::Color32::WHITE, format!("▪ {} ({})", ent.name, ent.class_name));
                                    ui.small(format!("Inherits: {}", chain.join(" -> ")));
                                });
                            let linked_bp = {
                                let bps = self.blueprints.read();
                                if bps.graphs.contains_key(&ent.class_name) {
                                    Some(ent.class_name.clone())
                                } else if ent.name == "Remy_Player" && bps.graphs.contains_key("BP_ThirdPersonCharacter") {
                                    Some("BP_ThirdPersonCharacter".to_string())
                                } else {
                                    None
                                }
                            };
                            if let Some(bp_name) = linked_bp {
                                ui.add_space(4.0);
                                let bp_btn = egui::Button::new(format!("🔧 Edit Blueprint ({})", bp_name))
                                    .fill(Color32::from_rgb(32, 108, 205));
                                if ui.add_sized([ui.available_width(), 24.0], bp_btn).clicked() {
                                    self.active_blueprint_name = bp_name;
                                    self.show_blueprint_window = true;
                                }
                            }
                            if ent.class_name == "NiagaraActor" {
                                ui.add_space(4.0);
                                let ng_btn = egui::Button::new("✨ Open in Niagara VFX Editor")
                                    .fill(Color32::from_rgb(176, 92, 34));
                                if ui.add_sized([ui.available_width(), 24.0], ng_btn).clicked() {
                                    if let Some(sys) = ent.components.get("niagara_system").and_then(|v| v.as_str()) {
                                        self.active_niagara_system = sys.to_string();
                                    }
                                    let tab = crate::app::editor_tabs::EditorTab::NiagaraVfx;
                                    if !self.open_tabs.contains(&tab) {
                                        self.open_tabs.push(tab.clone());
                                    }
                                    self.active_tab = tab;
                                }
                            }
                            ui.add_space(4.0);
                            ui.add_sized(
                                [ui.available_width(), 20.0],
                                egui::TextEdit::singleline(&mut self.details_search).hint_text("Search Details"),
                            );
                            ui.horizontal_wrapped(|ui| {
                                for pill in ["General", "Actor", "Physics", "Rendering"] {
                                    let _ = ui.small_button(pill);
                                }
                                let _ = ui.add(egui::Button::new("All").fill(theme::UE5_ACCENT));
                            });
                            ui.separator();

                            egui::ScrollArea::vertical().show(ui, |ui| {
                                // UE5 Dedicated Visual Inspector for Pre-Rendered Level Manager & Fixed Camera Zones (pinned at TOP of Details!)
                                let mut open_pre_bp: Option<String> = None;
                                if ent.class_name == "BP_PreRenderedLevelManager"
                                    || ent.name == "BP_PreRenderedLevelManager"
                                {
                                    egui::CollapsingHeader::new("🎬 Pre-Rendered Level Manager")
                                        .default_open(true)
                                        .show(ui, |ui| {
                                            if ui
                                                .checkbox(
                                                    &mut self.prerendered_bg.enabled,
                                                    "Fondali Pre-Renderizzati Attivi (GC/RE)",
                                                )
                                                .changed()
                                            {
                                                if let Some(r) = self.renderer.as_mut() {
                                                    r.prerendered_mode = self.prerendered_bg.enabled;
                                                }
                                            }
                                            ui.separator();
                                            ui.small(format!(
                                                "Inquadrature Fisse nel Livello ({}):",
                                                self.prerendered_bg.zones.len()
                                            ));
                                            let mut preview_idx: Option<usize> = None;
                                            let mut remove_idx: Option<usize> = None;
                                            for (zi, z) in self.prerendered_bg.zones.iter().enumerate() {
                                                let is_act = self.prerendered_bg.active_zone_id.as_deref()
                                                    == Some(z.id.as_str());
                                                ui.horizontal(|ui| {
                                                    let lbl = if is_act {
                                                        format!("● {}", z.id)
                                                    } else {
                                                        z.id.clone()
                                                    };
                                                    ui.label(
                                                        egui::RichText::new(lbl)
                                                            .small()
                                                            .strong()
                                                            .color(if is_act {
                                                                Color32::from_rgb(125, 235, 160)
                                                            } else {
                                                                Color32::from_rgb(205, 212, 224)
                                                            }),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(egui::Align::Center),
                                                        |ui| {
                                                            if ui.small_button("✕").on_hover_text("Rimuovi zona").clicked() {
                                                                remove_idx = Some(zi);
                                                            }
                                                            if ui
                                                                .small_button("👁 Anteprima")
                                                                .on_hover_text("Mostra questa inquadratura nella Viewport")
                                                                .clicked()
                                                            {
                                                                preview_idx = Some(zi);
                                                            }
                                                        },
                                                    );
                                                });
                                            }
                                            if let Some(zi) = preview_idx {
                                                if let Some(z) = self.prerendered_bg.zones.get(zi).cloned() {
                                                    self.prerendered_bg.active_zone_id = Some(z.id.clone());
                                                    self.camera.position = z.camera_pos;
                                                    self.camera.target = z.camera_target;
                                                    self.camera.fov_degrees = z.fov_degrees;
                                                    let ws = crate::packager::resolve_workspace_root();
                                                    let plate = ws.join(&z.background_plate_path);
                                                    let depth = z.depth_mask_path.as_ref().map(|d| ws.join(d));
                                                    if let Some(r) = self.renderer.as_mut() {
                                                        r.prerendered_mode = true;
                                                        let _ = r.load_prerendered_plate(&plate, depth.as_deref());
                                                    }
                                                    self.status_toast = Some((format!("👁 Anteprima: {}", z.display_title), std::time::Instant::now()));
                                                }
                                            }
                                            if let Some(zi) = remove_idx {
                                                if zi < self.prerendered_bg.zones.len() {
                                                    self.prerendered_bg.zones.remove(zi);
                                                }
                                            }
                                            ui.add_space(4.0);
                                            if ui
                                                .add(
                                                    egui::Button::new("+ Nuova Inquadratura (Vista Attuale)")
                                                        .fill(theme::UE5_ADD_GREEN),
                                                )
                                                .clicked()
                                            {
                                                let n = self.prerendered_bg.zones.len() + 1;
                                                let zid = format!("cam{:02}_custom", n);
                                                let mut nz = plugin_prerendered_bg::PreRenderedCameraZone {
                                                    id: zid.clone(),
                                                    room_name: self.ctx.world.read().level_name.clone(),
                                                    display_title: format!("Inquadratura Fissa {:02}", n),
                                                    camera_pos: self.camera.position,
                                                    camera_target: self.camera.target,
                                                    fov_degrees: self.camera.fov_degrees,
                                                    trigger_min: self.camera.target - Vec3::new(3.0, 1.0, 3.0),
                                                    trigger_max: self.camera.target + Vec3::new(3.0, 4.0, 3.0),
                                                    ..Default::default()
                                                };
                                                if let Some(first) = self.prerendered_bg.zones.first() {
                                                    nz.background_plate_path = first.background_plate_path.clone();
                                                }
                                                let c = (nz.trigger_min + nz.trigger_max) * 0.5;
                                                self.prerendered_bg.zones.push(nz);
                                                self.ctx.world.write().spawn(
                                                    engine_core::world::Entity::new(format!(
                                                        "BP_PreRenderedCameraZone_{:02}_{}",
                                                        n, zid
                                                    ))
                                                    .with_class("BP_PreRenderedCameraZone")
                                                    .with_transform(engine_core::world::Transform::from_xyz(c.x, 1.5, c.z))
                                                    .with_tag("CameraZone"),
                                                );
                                                self.status_toast = Some((format!("✓ Aggiunta zona telecamera '{}'", zid), std::time::Instant::now()));
                                            }
                                            if ui.small_button("🧩 Apri Blueprint Graph").clicked() {
                                                open_pre_bp = Some("BP_PreRenderedLevelManager".into());
                                            }
                                        });
                                } else if ent.class_name == "BP_PreRenderedCameraZone"
                                    || ent.name.starts_with("BP_PreRenderedCameraZone")
                                {
                                    let zone_idx = self
                                        .prerendered_bg
                                        .zones
                                        .iter()
                                        .position(|z| ent.name.ends_with(&z.id))
                                        .or_else(|| (!self.prerendered_bg.zones.is_empty()).then_some(0));
                                    if let Some(zi) = zone_idx {
                                        egui::CollapsingHeader::new("📷 Impostazioni Camera Fissa & Fondale")
                                            .default_open(true)
                                            .show(ui, |ui| {
                                                let z = &mut self.prerendered_bg.zones[zi];
                                                ui.horizontal(|ui| {
                                                    ui.small("Titolo:");
                                                    ui.text_edit_singleline(&mut z.display_title);
                                                });
                                                ui.horizontal(|ui| {
                                                    ui.small("Fondale 2D:");
                                                    ui.add(
                                                        egui::TextEdit::singleline(&mut z.background_plate_path)
                                                            .desired_width(130.0),
                                                    );
                                                    if ui.small_button("🖼").on_hover_text("Scegli immagine fondale (.png/.jpg)").clicked() {
                                                        if let Some(p) = crate::packager::pick_icon_file_windows() {
                                                            z.background_plate_path = p;
                                                        }
                                                    }
                                                });
                                                let mut dpath = z.depth_mask_path.clone().unwrap_or_default();
                                                ui.horizontal(|ui| {
                                                    ui.small("Depth Mask:");
                                                    if ui
                                                        .add(
                                                            egui::TextEdit::singleline(&mut dpath)
                                                                .desired_width(130.0)
                                                                .hint_text("(opzionale)"),
                                                        )
                                                        .changed()
                                                    {
                                                        z.depth_mask_path = if dpath.trim().is_empty() {
                                                            None
                                                        } else {
                                                            Some(dpath.clone())
                                                        };
                                                    }
                                                    if ui.small_button("🖼").on_hover_text("Scegli maschera Z-Depth").clicked() {
                                                        if let Some(p) = crate::packager::pick_icon_file_windows() {
                                                            z.depth_mask_path = Some(p);
                                                        }
                                                    }
                                                });
                                                ue5_panels::draw_ue5_vec3_row(ui, "CamPos", &mut z.camera_pos, 0.1);
                                                ue5_panels::draw_ue5_vec3_row(ui, "CamTgt", &mut z.camera_target, 0.1);
                                                ui.add(egui::Slider::new(&mut z.fov_degrees, 25.0..=85.0).text("FOV"));
                                                ue5_panels::draw_ue5_vec3_row(ui, "TrigMin", &mut z.trigger_min, 0.1);
                                                ue5_panels::draw_ue5_vec3_row(ui, "TrigMax", &mut z.trigger_max, 0.1);
                                                ui.add(
                                                    egui::Slider::new(&mut z.shadow_catcher_opacity, 0.0..=1.0)
                                                        .text("Ombre"),
                                                );

                                                let mut do_preview = false;
                                                ui.horizontal(|ui| {
                                                    if ui
                                                        .small_button("📷 Usa Vista Viewport")
                                                        .on_hover_text("Copia posizione, target e FOV della Viewport in questa zona")
                                                        .clicked()
                                                    {
                                                        z.camera_pos = self.camera.position;
                                                        z.camera_target = self.camera.target;
                                                        z.fov_degrees = self.camera.fov_degrees;
                                                    }
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                egui::RichText::new("👁 Testa Ora").small().color(Color32::WHITE),
                                                            )
                                                            .fill(theme::UE5_ACCENT),
                                                        )
                                                        .clicked()
                                                    {
                                                        do_preview = true;
                                                    }
                                                });
                                                if ui.small_button("🧩 Apri Blueprint Graph").clicked() {
                                                    open_pre_bp = Some("BP_PreRenderedCameraZone".into());
                                                }

                                                if do_preview {
                                                    let zsnap = self.prerendered_bg.zones[zi].clone();
                                                    self.prerendered_bg.enabled = true;
                                                    self.prerendered_bg.active_zone_id = Some(zsnap.id.clone());
                                                    self.camera.position = zsnap.camera_pos;
                                                    self.camera.target = zsnap.camera_target;
                                                    self.camera.fov_degrees = zsnap.fov_degrees;
                                                    let ws = crate::packager::resolve_workspace_root();
                                                    let plate = if std::path::Path::new(&zsnap.background_plate_path).is_absolute() {
                                                        std::path::PathBuf::from(&zsnap.background_plate_path)
                                                    } else {
                                                        ws.join(&zsnap.background_plate_path)
                                                    };
                                                    let depth = zsnap.depth_mask_path.as_ref().map(|d| {
                                                        if std::path::Path::new(d).is_absolute() {
                                                            std::path::PathBuf::from(d)
                                                        } else {
                                                            ws.join(d)
                                                        }
                                                    });
                                                    if let Some(r) = self.renderer.as_mut() {
                                                        r.prerendered_mode = true;
                                                        let _ = r.load_prerendered_plate(&plate, depth.as_deref());
                                                    }
                                                    self.status_toast = Some((format!("👁 Inquadratura attiva: {}", zsnap.display_title), std::time::Instant::now()));
                                                }
                                            });
                                    }
                                }
                                if let Some(bp_to_open) = open_pre_bp {
                                    self.active_blueprint_name = bp_to_open.clone();
                                    let tab = crate::app::editor_tabs::EditorTab::Blueprint(bp_to_open);
                                    if !self.open_tabs.contains(&tab) {
                                        self.open_tabs.push(tab.clone());
                                    }
                                    self.active_tab = tab;
                                }

                                egui::CollapsingHeader::new("Transform").default_open(true).show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ue5_panels::draw_ue5_vec3_row(ui, "Location", &mut ent.transform.position, 0.1);
                                        if ui.small_button("↺").on_hover_text("Reset Location to (0, 0, 0)").clicked() {
                                            ent.transform.position = Vec3::ZERO;
                                        }
                                    });
                                    // UE5 Rotation in Degrees (Pitch / Yaw / Roll) + Reset
                                    let (yaw, pitch, roll) = ent.transform.rotation.to_euler(glam::EulerRot::YXZ);
                                    let mut rot_deg = Vec3::new(pitch.to_degrees(), yaw.to_degrees(), roll.to_degrees());
                                    let prev_rot = rot_deg;
                                    ui.horizontal(|ui| {
                                        ue5_panels::draw_ue5_vec3_row(ui, "Rotation°", &mut rot_deg, 1.0);
                                        if ui.small_button("↺").on_hover_text("Reset Rotation to (0°, 0°, 0°)").clicked() {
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
                                        ue5_panels::draw_ue5_vec3_row(ui, "Scale", &mut ent.transform.scale, 0.05);
                                        if ui.small_button("↺").on_hover_text("Reset Scale to (1, 1, 1)").clicked() {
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
                                    ui.horizontal(|ui| {
                                        ui.checkbox(&mut self.uniform_scale_lock, "Lock Scale");
                                        if ui.small_button("Snap to Floor (End)").clicked() {
                                            ent.transform.position.y = 0.0;
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.add_sized([68.0, 20.0], egui::Label::new("Mobility"));
                                        for (idx, lbl) in ["Static", "Stationary", "Movable"].iter().enumerate() {
                                            ui.selectable_value(&mut self.mobility_idx, idx, *lbl);
                                        }
                                    });
                                });

                                egui::CollapsingHeader::new("Static Mesh & Material").default_open(true).show(ui, |ui| {
                                    let current_mat = ent.material.clone().unwrap_or_else(|| "default".into());
                                    let mat_names: Vec<String> = self
                                        .ctx
                                        .materials
                                        .read()
                                        .list()
                                        .into_iter()
                                        .map(|m| m.name.clone())
                                        .collect();
                                    egui::ComboBox::from_label("Surface Material")
                                        .selected_text(&current_mat)
                                        .show_ui(ui, |ui| {
                                            for mn in &mat_names {
                                                if ui.selectable_label(current_mat == *mn, mn).clicked() {
                                                    ent.material = Some(mn.clone());
                                                }
                                            }
                                        });
                                    if let Some(mat) = self.ctx.materials.read().get(&current_mat) {
                                        ui.small(format!(
                                            "{:?} | {:.0} kg/m³ | Friction {:.2} | Flamm {:.2}",
                                            mat.physical.surface_type,
                                            mat.physical.density_kg_m3,
                                            mat.effective_friction(),
                                            mat.physical.flammability
                                        ));
                                    }
                                });

                                egui::CollapsingHeader::new("Actor Components").default_open(true).show(ui, |ui| {
                                    let comp_keys: Vec<String> = ent
                                        .components
                                        .keys()
                                        .filter(|k| !k.starts_with('_'))
                                        .cloned()
                                        .collect();
                                    for ck in &comp_keys {
                                        ui.small(format!("  + {}", ck));
                                    }
                                    if comp_keys.is_empty() {
                                        ui.small("  (SceneComponent)");
                                    }
                                    let avail_comps: Vec<String> = self
                                        .ctx
                                        .classes
                                        .read()
                                        .classes
                                        .values()
                                        .filter(|c| c.is_component)
                                        .map(|c| c.name.clone())
                                        .collect();
                                    ui.menu_button("+ Add Component", |ui| {
                                        for cname in &avail_comps {
                                            if ui.button(cname).clicked() {
                                                ent.components.entry(cname.clone()).or_insert_with(|| json!({ "active": true }));
                                                ui.close_menu();
                                            }
                                        }
                                    });
                                });

                                if let Some(serde_json::Value::Object(prop_map)) = ent.components.get_mut("_Properties") {
                                    if !prop_map.is_empty() {
                                        egui::CollapsingHeader::new("Class Properties (Inherited)").default_open(true).show(ui, |ui| {
                                            let keys: Vec<String> = prop_map.keys().cloned().collect();
                                            for k in keys {
                                                if let Some(val) = prop_map.get_mut(&k) {
                                                    ui.horizontal(|ui| {
                                                        ui.add_sized([125.0, 18.0], egui::Label::new(egui::RichText::new(&k).small()));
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
                                                                ui.add_sized([110.0, 18.0], egui::TextEdit::singleline(s));
                                                            }
                                                            _ => {
                                                                ui.small(val.to_string());
                                                            }
                                                        }
                                                    });
                                                }
                                            }
                                        });
                                    }
                                }

                                // Per-Instance Unique Enemy Settings (Health, Damage, AI Config — independent per actor!)
                                if let Some(z_rig) = self.zombie_enemies.iter_mut().find(|z| z.entity_id == sel_id) {
                                    egui::CollapsingHeader::new("Enemy Instance (Unique Settings)")
                                        .default_open(true)
                                        .show(ui, |ui| {
                                            let hp_frac = (z_rig.hp / z_rig.max_hp.max(1.0)).clamp(0.0, 1.0);
                                            ui.add(
                                                egui::ProgressBar::new(hp_frac)
                                                    .text(format!("HP: {:.0} / {:.0} ({})", z_rig.hp, z_rig.max_hp, if z_rig.alive { "Alive" } else { "Dead" })),
                                            );
                                            let mut changed = false;
                                            ui.horizontal_wrapped(|ui| {
                                                ui.small("Preset:");
                                                if ui.small_button("Zombie").clicked() {
                                                    z_rig.max_hp = 100.0;
                                                    z_rig.hp = 100.0;
                                                    z_rig.attack_damage = 15.0;
                                                    z_rig.ai.config = engine_gameplay::enemy_ai::EnemyAIConfig::melee_zombie();
                                                    changed = true;
                                                }
                                                if ui.small_button("Runner").clicked() {
                                                    z_rig.max_hp = 65.0;
                                                    z_rig.hp = 65.0;
                                                    z_rig.attack_damage = 12.0;
                                                    z_rig.ai.config = engine_gameplay::enemy_ai::EnemyAIConfig::melee_zombie();
                                                    z_rig.ai.config.chase_speed = 3.8;
                                                    z_rig.ai.config.sight_radius = 18.0;
                                                    changed = true;
                                                }
                                                if ui.small_button("Brute").clicked() {
                                                    z_rig.max_hp = 260.0;
                                                    z_rig.hp = 260.0;
                                                    z_rig.attack_damage = 32.0;
                                                    z_rig.ai.config = engine_gameplay::enemy_ai::EnemyAIConfig::melee_zombie();
                                                    z_rig.ai.config.chase_speed = 1.1;
                                                    z_rig.ai.config.attack_cooldown = 1.9;
                                                    changed = true;
                                                }
                                            });
                                            if ui.add(egui::Slider::new(&mut z_rig.max_hp, 20.0..=500.0).text("Max Health")).changed() {
                                                if !self.pie_active {
                                                    z_rig.hp = z_rig.max_hp;
                                                } else {
                                                    z_rig.hp = z_rig.hp.min(z_rig.max_hp);
                                                }
                                                changed = true;
                                            }
                                            changed |= ui.add(egui::Slider::new(&mut z_rig.attack_damage, 1.0..=80.0).text("Attack Damage")).changed();
                                            changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.chase_speed, 0.5..=8.0).text("Chase Speed")).changed();
                                            changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.walk_speed, 0.2..=4.0).text("Walk Speed")).changed();
                                            if ui.add(egui::Slider::new(&mut z_rig.ai.config.sight_radius, 3.0..=35.0).text("Sight Radius")).changed() {
                                                z_rig.ai.config.lose_sight_radius = z_rig.ai.config.sight_radius + 3.5;
                                                changed = true;
                                            }
                                            changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.sight_fov_deg, 40.0..=360.0).text("Sight FOV°")).changed();
                                            changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.hearing_radius, 3.0..=35.0).text("Hearing Radius")).changed();
                                            changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.preferred_attack_range, 0.8..=12.0).text("Attack Range")).changed();
                                            changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.attack_cooldown, 0.3..=4.0).text("Attack Cooldown")).changed();
                                            changed |= ui.add(egui::Slider::new(&mut z_rig.ai.config.retreat_hp_ratio, 0.0..=0.8).text("Retreat HP %")).changed();
                                            if changed {
                                                z_rig.sync_props_to_entity(ent);
                                            }
                                        });
                                }

                                egui::CollapsingHeader::new("Physics (Rapier3D)").default_open(true).show(ui, |ui| {
                                    if self.physics.has_body(sel_id) {
                                        let spd = self.physics.velocity(sel_id).map(|v| v.length()).unwrap_or(0.0);
                                        ui.small(format!("Active RigidBody | Speed: {:.2} m/s", spd));
                                        ui.horizontal_wrapped(|ui| {
                                            if ui.small_button("Launch +Y").clicked() {
                                                self.physics.apply_impulse(sel_id, Vec3::new(0.0, 95.0, 0.0));
                                            }
                                            if ui.small_button("Spin").clicked() {
                                                self.physics.apply_torque_impulse(sel_id, Vec3::new(0.0, 28.0, 12.0));
                                            }
                                            if ui.small_button("Stop").clicked() {
                                                self.physics.set_velocity(sel_id, Vec3::ZERO);
                                            }
                                            if ui.small_button("CCD On").clicked() {
                                                self.physics.set_ccd_enabled(sel_id, true);
                                            }
                                            if ui.small_button("Remove").clicked() {
                                                self.physics.remove_body(sel_id);
                                            }
                                        });
                                    } else {
                                        ui.small("No RigidBody attached.");
                                        let pos = ent.transform.position;
                                        let rot = ent.transform.rotation;
                                        let scl = ent.transform.scale;
                                        let mat_name = ent.material.clone().unwrap_or_else(|| "default".into());
                                        let mesh_name = ent.mesh.clone();
                                        ui.horizontal_wrapped(|ui| {
                                            if ui.small_button("+ Dynamic Body").clicked() {
                                                let shape = ColliderShapeDesc::Box { half_extents: (scl * 0.5).max(Vec3::splat(0.2)).to_array() };
                                                let desc = self.ctx.materials.read().get(&mat_name)
                                                    .map(|m| RigidBodyDesc::from_material(m, BodyKind::Dynamic, shape.clone()))
                                                    .unwrap_or(RigidBodyDesc { kind: BodyKind::Dynamic, shape, ..Default::default() });
                                                self.physics.add_body(sel_id, pos, rot, &desc);
                                            }
                                            if ui.small_button("+ Static Collider").clicked() {
                                                let shape = ColliderShapeDesc::Box { half_extents: (scl * 0.5).max(Vec3::splat(0.2)).to_array() };
                                                self.physics.add_body(sel_id, pos, rot, &RigidBodyDesc { kind: BodyKind::Static, shape, ..Default::default() });
                                            }
                                            if ui.small_button("+ TriMesh").clicked() {
                                                if let Some(mn) = &mesh_name {
                                                    if let Some(mdata) = self.ctx.meshes.read().get(mn) {
                                                        self.physics.add_trimesh_collider(sel_id, pos, rot, scl, mdata, 0.7, 0.15);
                                                    }
                                                }
                                            }
                                            if ui.small_button("+ Sensor").clicked() {
                                                let shape = ColliderShapeDesc::Box { half_extents: (scl * 0.5).max(Vec3::splat(0.3)).to_array() };
                                                self.physics.add_body(sel_id, pos, rot, &RigidBodyDesc { kind: BodyKind::Static, is_sensor: true, shape, ..Default::default() });
                                            }
                                        });
                                    }
                                });

                                // UE5 Light Component Inspector (Directional, Point, Spot, Rect, SkyLight!)
                                if let Some(ref mut lc) = ent.light {
                                    egui::CollapsingHeader::new(format!("{} Light ({})", lc.kind.icon(), lc.kind.label()))
                                        .default_open(true)
                                        .show(ui, |ui| {
                                            egui::ComboBox::from_id_salt("details_light_kind")
                                                .selected_text(lc.kind.label())
                                                .show_ui(ui, |ui| {
                                                    for k in LightKind::ALL {
                                                        if ui.selectable_value(&mut lc.kind, k, k.label()).changed() {
                                                            ent.class_name = k.class_name().into();
                                                        }
                                                    }
                                                });
                                            ui.horizontal(|ui| {
                                                ui.small("Light Color:");
                                                ui.color_edit_button_rgb(&mut lc.color);
                                            });
                                            ui.add(egui::Slider::new(&mut lc.intensity, 0.0..=15.0).text("Intensity"));
                                            if matches!(lc.kind, LightKind::Point | LightKind::Spot | LightKind::Rect) {
                                                ui.add(egui::Slider::new(&mut lc.radius, 1.0..=40.0).text("Attenuation Radius"));
                                            }
                                            if lc.kind == LightKind::Spot {
                                                ui.add(egui::Slider::new(&mut lc.inner_cone_deg, 1.0..=80.0).text("Inner Cone°"));
                                                ui.add(egui::Slider::new(&mut lc.outer_cone_deg, 2.0..=88.0).text("Outer Cone°"));
                                            }
                                            if lc.kind == LightKind::Rect {
                                                ui.add(egui::Slider::new(&mut lc.rect_width, 0.2..=12.0).text("Source Width"));
                                                ui.add(egui::Slider::new(&mut lc.rect_height, 0.2..=12.0).text("Source Height"));
                                            }
                                            ui.checkbox(&mut lc.cast_shadows, "Cast Shadows");
                                            if matches!(lc.kind, LightKind::Directional | LightKind::Spot | LightKind::Rect) {
                                                let (mut yaw, mut pitch, _) = ent.transform.rotation.to_euler(glam::EulerRot::YXZ);
                                                let mut y_deg = yaw.to_degrees();
                                                let mut p_deg = pitch.to_degrees();
                                                let c1 = ui.add(egui::Slider::new(&mut y_deg, -180.0..=180.0).text("Aim Yaw°")).changed();
                                                let c2 = ui.add(egui::Slider::new(&mut p_deg, -89.0..=89.0).text("Aim Pitch°")).changed();
                                                if c1 || c2 {
                                                    yaw = y_deg.to_radians();
                                                    pitch = p_deg.to_radians();
                                                    ent.transform.rotation = Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
                                                }
                                            }
                                        });
                                }

                                egui::CollapsingHeader::new("Lumen / GI & Post-FX").default_open(true).show(ui, |ui| {
                                    if let Some(r) = self.renderer.as_mut() {
                                        if ui.add(egui::Slider::new(&mut self.sun_angle, 0.0..=std::f32::consts::TAU).text("Sun Yaw")).changed() {
                                            let new_dir =
                                                Vec3::new(self.sun_angle.cos() * 0.65, 0.75, self.sun_angle.sin() * 0.65).normalize();
                                            r.settings.sun_direction = new_dir;
                                            sync_sun_dir = Some(new_dir);
                                        }
                                        if ui.add(egui::Slider::new(&mut r.settings.gi_intensity, 0.0..=2.0).text("GI Bounce")).changed() {
                                            sync_gi_intensity = Some(r.settings.gi_intensity);
                                        }
                                        ui.add(egui::Slider::new(&mut r.settings.bloom_intensity, 0.0..=1.2).text("Bloom"));
                                        ui.add(egui::Slider::new(&mut r.settings.saturation, 0.0..=2.0).text("Saturation"));
                                        ui.add(egui::Slider::new(&mut r.settings.crt_scanlines, 0.0..=0.8).text("CRT Scanlines"));
                                        ui.add(egui::Slider::new(&mut r.settings.ps1_vertex_snap, 0.0..=240.0).text("PS1 Snap"));
                                        ui.add(egui::Slider::new(&mut r.settings.ps1_color_levels, 0.0..=64.0).text("PS1 Dither"));
                                    }
                                });
                            });
                        }
                        // Capture 1 clean Undo snapshot per Details edit/drag & sync Physics transform!
                        if let (Some(prev), Some(curr)) = (pre_edit_ent, w.get(sel_id)) {
                            let tf_changed = (curr.transform.position - prev.transform.position).length_squared() > 1e-6
                                || (curr.transform.rotation.dot(prev.transform.rotation)).abs() < 0.999999
                                || (curr.transform.scale - prev.transform.scale).length_squared() > 1e-6;
                            let prop_changed = tf_changed
                                || curr.material != prev.material
                                || curr.active != prev.active;
                            if tf_changed {
                                self.physics.set_body_transform(sel_id, curr.transform.position, curr.transform.rotation);
                                self.cached_obstacles.clear();
                                self.cached_obstacles_entity_count = usize::MAX;
                            }
                            if prop_changed {
                                let already_pushed = ui.ctx().data(|d| d.get_temp::<bool>(undo_drag_id).unwrap_or(false));
                                if !already_pushed {
                                    let mut snap = w.clone();
                                    snap.entities.insert(sel_id, prev);
                                    self.ctx.undo.write().push_snapshot(&snap);
                                    if ui.input(|i| i.pointer.any_down()) {
                                        ui.ctx().data_mut(|d| d.insert_temp(undo_drag_id, true));
                                    }
                                }
                            }
                        }
                        if sync_sun_dir.is_some() || sync_gi_intensity.is_some() {
                            // Keep World Light Actors in sync so they don't overwrite the slider next frame!
                            for light_ent in w.entities.values_mut() {
                                if let Some(ref mut lc) = light_ent.light {
                                    if let Some(sdir) = sync_sun_dir {
                                        if lc.kind == LightKind::Directional {
                                            let fwd = (-sdir).normalize_or_zero();
                                            let yaw = (-fwd.x).atan2(-fwd.z);
                                            let pitch = fwd.y.clamp(-0.999, 0.999).asin();
                                            light_ent.transform.rotation = Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.0);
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
                    } else {
                        ui.label(egui::RichText::new("Select an actor to inspect its Details.").size(11.5).color(theme::UE5_TEXT_MUTED));
                    }
    }
}
