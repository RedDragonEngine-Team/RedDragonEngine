//! Authentic Unreal Engine 5 Static Mesh Editor (`app/panels/static_mesh_editor.rs`).
//! Opens as a docked UE5 Document Tab (`🧊 SM_<MeshName>`) when double-clicking any 3D Mesh
//! in the Content Browser:
//! - Top Toolbar: Save, Reimport, Collision Menu (Box/Sphere/Capsule/Auto Convex/Remove/Show), UV, LOD Auto
//! - Left/Center: Interactive 3D Orbiting Mesh Preview Viewport + Studio Grid + Green Collision Wireframe + UE5 Stats HUD
//! - Right: `[ Details | Socket Manager ]` (Material Slots, Collision Presets/Complexity/Auto Convex, Nanite Settings, LODs, Named Sockets).

use crate::{theme, EditorApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2 as EguiVec2};
use engine_core::material::PhysicalSurfaceType;
use engine_physics::collision_system::{AutoConvexParams, CollisionComplexity, CollisionPreset};
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum SimpleColliderShape {
    Box,
    Sphere,
    Capsule,
    ConvexHull,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StaticMeshSocket {
    pub name: String,
    pub relative_location: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct StaticMeshAssetSettings {
    pub material_slot_0: String,
    pub physical_surface: PhysicalSurfaceType,
    pub collision_preset: CollisionPreset,
    pub complexity: CollisionComplexity,
    pub colliders: Vec<SimpleColliderShape>,
    pub auto_convex: AutoConvexParams,
    pub can_step_up: bool,
    pub generate_overlaps: bool,
    pub ccd_enabled: bool,
    pub sockets: Vec<StaticMeshSocket>,
}

impl Default for StaticMeshAssetSettings {
    fn default() -> Self {
        Self {
            material_slot_0: "metal".into(),
            physical_surface: PhysicalSurfaceType::Metal,
            collision_preset: CollisionPreset::BlockAll,
            complexity: CollisionComplexity::SimpleAndComplex,
            colliders: vec![SimpleColliderShape::Box],
            auto_convex: AutoConvexParams::default(),
            can_step_up: true,
            generate_overlaps: true,
            ccd_enabled: false,
            sockets: vec![StaticMeshSocket {
                name: "Socket_Root".into(),
                relative_location: [0.0, 0.5, 0.0],
            }],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SmRightTab {
    Details,
    SocketManager,
}

pub(crate) struct StaticMeshEditorState {
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub show_simple_collision: bool,
    pub show_wireframe: bool,
    pub show_sockets: bool,
    pub right_tab: SmRightTab,
    pub new_socket_name: String,
    pub asset_settings: HashMap<String, StaticMeshAssetSettings>,
}

impl Default for StaticMeshEditorState {
    fn default() -> Self {
        Self {
            yaw: 0.65,
            pitch: 0.35,
            zoom: 1.0,
            show_simple_collision: true,
            show_wireframe: false,
            show_sockets: true,
            right_tab: SmRightTab::Details,
            new_socket_name: "Socket_Grip".into(),
            asset_settings: HashMap::new(),
        }
    }
}

impl EditorApp {
    /// Draws the UE5 Static Mesh Editor for `mesh_name` inside its docked Document Tab.
    pub(crate) fn draw_static_mesh_editor_body(&mut self, ui: &mut egui::Ui, mesh_name: &str) {
        let cfg = self
            .sm_editor
            .asset_settings
            .entry(mesh_name.to_string())
            .or_default()
            .clone();
        let mut cfg = cfg;

        // 1. TOP UE5 STATIC MESH TOOLBAR
        let mut spawn_in_level = false;
        let mut save_proj = false;
        let mut run_qem_lods = false;
        let mut cook_emesh = false;
        let mut geometry_choice = None;
        let mut build_recipe_preset: Option<&'static str> = None;
        ui.horizontal(|ui| {
            if ui.button("💾 Save").clicked() {
                save_proj = true;
            }
            if ui.button("➕ Spawn in Level").clicked() {
                spawn_in_level = true;
            }
            if ui
                .button("⚡ QEM LODs")
                .on_hover_text("Run meshopt topology optimization + QEM Auto-LODs")
                .clicked()
            {
                run_qem_lods = true;
            }
            if ui
                .button("📦 Cook .emesh")
                .on_hover_text("Compile to LZ4+Blake3 binary DDC (.emesh)")
                .clicked()
            {
                cook_emesh = true;
            }
            ui.menu_button("DragonGeometry", |ui| {
                for count in [32, 64, 128] {
                    if ui.button(format!("{count} triangles per leaf")).clicked() {
                        geometry_choice = Some(Some(count));
                        ui.close_menu();
                    }
                }
                if ui.button("Use traditional geometry").clicked() {
                    geometry_choice = Some(None);
                    ui.close_menu();
                }
            });
            ui.menu_button("🏗 Recipes", |ui| {
                if ui.button("🏢 Build Modular Palazzo").clicked() {
                    build_recipe_preset = Some("building");
                    ui.close_menu();
                }
                if ui.button("🚗 Build Modular Vehicle").clicked() {
                    build_recipe_preset = Some("vehicle");
                    ui.close_menu();
                }
            });
            ui.separator();
            ui.menu_button("🛡 Collision", |ui| {
                if ui.button("Add Box Simplified Collision").clicked() {
                    cfg.colliders.push(SimpleColliderShape::Box);
                    ui.close_menu();
                }
                if ui.button("Add Sphere Simplified Collision").clicked() {
                    cfg.colliders.push(SimpleColliderShape::Sphere);
                    ui.close_menu();
                }
                if ui.button("Add Capsule Simplified Collision").clicked() {
                    cfg.colliders.push(SimpleColliderShape::Capsule);
                    ui.close_menu();
                }
                if ui.button("Auto Convex Collision (V-HACD)").clicked() {
                    cfg.colliders.push(SimpleColliderShape::ConvexHull);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("✕ Remove All Collisions").clicked() {
                    cfg.colliders.clear();
                    ui.close_menu();
                }
                ui.separator();
                ui.checkbox(
                    &mut self.sm_editor.show_simple_collision,
                    "Show Simple Collision",
                );
                ui.checkbox(&mut self.sm_editor.show_sockets, "Show Sockets");
            });
            ui.checkbox(
                &mut self.sm_editor.show_simple_collision,
                "Simple Collision",
            );
            ui.checkbox(&mut self.sm_editor.show_wireframe, "Wireframe");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.small("Perspective · Lit · LOD Auto");
            });
        });
        ui.separator();

        // Read mesh stats & vertices once from authoritative AssetRegistry (zero-copy Arc!)
        let mesh_opt = self.ctx.get_mesh_shared(mesh_name);
        let mat_names: Vec<String> = self
            .ctx
            .materials
            .read()
            .list()
            .into_iter()
            .map(|m| m.name.clone())
            .collect();

        // 2. MAIN SPLIT: Left 3D Preview Viewport (~70%) + Right Details/Socket Manager (~30%)
        let avail = ui.available_size();
        let right_w = (avail.x * 0.30).clamp(270.0, 390.0);
        let left_w = (avail.x - right_w - 14.0).max(340.0);
        let h = (avail.y - 6.0).max(320.0);

        ui.horizontal_top(|ui| {
            // LEFT: Interactive 3D Static Mesh Viewport + UE5 Stats Overlay + Green Collision Wireframe
            draw_mesh_preview_viewport(
                ui,
                &mut self.sm_editor,
                mesh_name,
                mesh_opt.as_deref(),
                &cfg,
                left_w,
                h,
            );

            ui.add_space(8.0);

            // RIGHT: [ Details | Socket Manager ] Panel
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(right_w - 16.0);
                        ui.set_max_width(right_w - 16.0);
                        ui.set_min_height((h - 16.0).max(260.0));

                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(
                                    self.sm_editor.right_tab == SmRightTab::Details,
                                    "🔍 Details",
                                )
                                .clicked()
                            {
                                self.sm_editor.right_tab = SmRightTab::Details;
                            }
                            if ui
                                .selectable_label(
                                    self.sm_editor.right_tab == SmRightTab::SocketManager,
                                    "📌 Socket Manager",
                                )
                                .clicked()
                            {
                                self.sm_editor.right_tab = SmRightTab::SocketManager;
                            }
                        });
                        ui.separator();

                        egui::ScrollArea::vertical()
                            .id_salt("sm_details_scroll")
                            .show(ui, |ui| {
                                if let Some(m) = mesh_opt.as_deref() {
                                    let vrep = engine_world::parametric::validate_mesh(m);
                                    let qrep =
                                        engine_assets::mesh_opt::evaluate_quantization_quality(m);
                                    ui.horizontal_wrapped(|ui| {
                                        let status = if vrep.has_hard_errors() {
                                            egui::RichText::new("⚠ Topology Errors")
                                                .color(Color32::from_rgb(245, 110, 90))
                                        } else {
                                            egui::RichText::new("✓ Clean Topology")
                                                .color(Color32::from_rgb(95, 225, 130))
                                        };
                                        ui.label(status);
                                        ui.small(format!(
                                        "| LODs: {} | IB: {} | CompactVB: {:.1} KB (err {:.3}°)",
                                        m.lod_meshes.len(),
                                        if qrep.uses_u16_indices { "u16 (-50%)" } else { "u32" },
                                        qrep.compact_vb_bytes as f32 / 1024.0,
                                        qrep.max_normal_error_deg
                                    ));
                                    });
                                    ui.separator();
                                }
                                match self.sm_editor.right_tab {
                                    SmRightTab::Details => {
                                        draw_sm_details(ui, &mut cfg, &mat_names)
                                    }
                                    SmRightTab::SocketManager => draw_sm_sockets(
                                        ui,
                                        &mut cfg,
                                        &mut self.sm_editor.new_socket_name,
                                    ),
                                }
                            });
                    });
                });
        });

        // Persist updated mesh settings back into EditorApp & sync any world actors using this mesh!
        self.sm_editor
            .asset_settings
            .insert(mesh_name.to_string(), cfg.clone());
        if let (Some(choice), Some(mesh)) = (geometry_choice, mesh_opt.as_ref()) {
            let settings =
                choice.map(
                    |leaf_triangles| engine_core::dragon_geometry::GeometrySettings {
                        leaf_triangles,
                    },
                );
            let reason = settings.and_then(|settings| {
                let materials = self.ctx.materials.read();
                engine_assets::dragon_geometry::fallback_reason(
                    mesh,
                    materials.get(&mesh.material_name),
                    settings,
                )
            });
            if let Some(reason) = reason {
                self.show_toast(format!("DragonGeometry unavailable: {reason}"));
            } else {
                self.ctx
                    .with_mesh_mut(mesh_name, |mesh| mesh.dragon_geometry = settings);
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.invalidate_mesh(mesh_name);
                }
            }
        }
        if save_proj {
            self.apply_static_mesh_settings_to_world(mesh_name, &cfg);
            self.save_current_project();
        }
        if run_qem_lods {
            let mut report = None;
            self.ctx.with_mesh_mut(mesh_name, |m| {
                let lod0 = m.triangle_count();
                engine_assets::mesh_opt::optimize_mesh_topology(m);
                engine_assets::mesh_opt::generate_qem_lods(
                    m,
                    &[(15.0, 0.50), (35.0, 0.22), (70.0, 0.10)],
                );
                let counts: Vec<usize> =
                    m.lod_meshes.iter().map(|(_, idx)| idx.len() / 3).collect();
                report = Some(format!(
                    "⚡ QEM LODs '{}': LOD0={}t -> {:?}t",
                    mesh_name, lod0, counts
                ));
            });
            if let Some(msg) = report {
                if let Some(r) = self.renderer.as_mut() {
                    r.invalidate_mesh(mesh_name);
                }
                self.show_toast(msg);
            }
        }
        if cook_emesh {
            let cooked_mesh = self.ctx.get_mesh_shared(mesh_name);
            if let Some(m) = cooked_mesh {
                if let Ok(bytes) = engine_assets::cooked::cook_mesh_to_bytes(&m) {
                    let ddc_dir = std::path::PathBuf::from("Saved").join("DDC");
                    let _ = std::fs::create_dir_all(&ddc_dir);
                    let out_path = ddc_dir.join(format!("{}.emesh", mesh_name));
                    if std::fs::write(&out_path, &bytes).is_ok() {
                        let raw_kb = (m.vertices.len() * 48 + m.indices.len() * 4) as f32 / 1024.0;
                        self.show_toast(format!(
                            "📦 Cooked '{}' -> {:.1} KB LZ4 (raw {:.1} KB)",
                            out_path.display(),
                            bytes.len() as f32 / 1024.0,
                            raw_kb
                        ));
                    }
                }
            }
        }
        if let Some(kind) = build_recipe_preset {
            let recipe = match kind {
                "vehicle" => engine_core::recipe::ObjectRecipe::preset_modular_vehicle(),
                _ => engine_core::recipe::ObjectRecipe::preset_modular_building(),
            };
            if let Ok((mut mesh, rep)) =
                engine_world::recipe_builder::build_mesh_from_recipe(&recipe)
            {
                engine_assets::mesh_opt::optimize_mesh_topology(&mut mesh);
                engine_assets::mesh_opt::generate_qem_lods(
                    &mut mesh,
                    &[(18.0, 0.50), (45.0, 0.20)],
                );
                let mname = recipe.name.clone();
                let sm_cfg = StaticMeshAssetSettings {
                    material_slot_0: recipe.default_material.clone(),
                    sockets: recipe
                        .sockets
                        .sockets
                        .iter()
                        .map(|s| StaticMeshSocket {
                            name: s.name.clone(),
                            relative_location: s.local_position,
                        })
                        .collect(),
                    ..Default::default()
                };
                self.sm_editor.asset_settings.insert(mname.clone(), sm_cfg);
                self.ctx
                    .register_mesh_authoritative(mname.clone(), mesh, false);
                self.open_editor_tab(crate::app::editor_tabs::EditorTab::StaticMeshEditor(
                    mname.clone(),
                ));
                self.show_toast(format!(
                    "🏗 Built Recipe '{}' ({} tris, {} sockets, clean={})",
                    mname,
                    rep.triangle_count,
                    recipe.sockets.sockets.len(),
                    !rep.has_hard_errors()
                ));
            }
        }
        if spawn_in_level {
            self.spawn_actor(
                mesh_name,
                mesh_name,
                &cfg.material_slot_0,
                Vec3::new(0.0, 1.5, 2.0),
                "StaticMeshActor",
            );
            self.open_editor_tab(crate::app::editor_tabs::EditorTab::Level);
        }
    }

    fn apply_static_mesh_settings_to_world(&self, mesh_name: &str, cfg: &StaticMeshAssetSettings) {
        let mut w = self.ctx.world.write();
        for ent in w.entities.values_mut() {
            if ent.mesh.as_deref() == Some(mesh_name) {
                ent.material = Some(cfg.material_slot_0.clone());
                ent.components.insert(
                    "collision_preset".into(),
                    serde_json::json!(format!("{:?}", cfg.collision_preset)),
                );
                ent.components.insert(
                    "collision_complexity".into(),
                    serde_json::json!(format!("{:?}", cfg.complexity)),
                );
                ent.components.insert(
                    "convex_hull_count".into(),
                    serde_json::json!(cfg.auto_convex.hull_count),
                );
            }
        }
    }
}

fn draw_sm_details(ui: &mut egui::Ui, cfg: &mut StaticMeshAssetSettings, mat_names: &[String]) {
    ui.strong("🎨 Material Slots");
    egui::ComboBox::from_id_salt("sm_mat_slot_0")
        .selected_text(&cfg.material_slot_0)
        .show_ui(ui, |ui| {
            for mn in mat_names {
                ui.selectable_value(&mut cfg.material_slot_0, mn.clone(), mn);
            }
        });
    egui::ComboBox::from_id_salt("sm_phys_mat")
        .selected_text(format!("PhysMat: {:?}", cfg.physical_surface))
        .show_ui(ui, |ui| {
            for st in [
                PhysicalSurfaceType::Metal,
                PhysicalSurfaceType::Wood,
                PhysicalSurfaceType::Rock,
                PhysicalSurfaceType::Glass,
                PhysicalSurfaceType::Flesh,
                PhysicalSurfaceType::Plastic,
                PhysicalSurfaceType::Rubber,
            ] {
                ui.selectable_value(&mut cfg.physical_surface, st, format!("{:?}", st));
            }
        });

    ui.add_space(10.0);
    ui.strong("🛡 Collision");
    egui::ComboBox::from_id_salt("sm_col_preset")
        .selected_text(format!("Preset: {:?}", cfg.collision_preset))
        .show_ui(ui, |ui| {
            for p in CollisionPreset::ALL {
                ui.selectable_value(&mut cfg.collision_preset, p, format!("{:?}", p));
            }
        });
    egui::ComboBox::from_id_salt("sm_col_complexity")
        .selected_text(format!("{:?}", cfg.complexity))
        .show_ui(ui, |ui| {
            for c in [
                CollisionComplexity::SimpleAndComplex,
                CollisionComplexity::UseSimpleAsComplex,
                CollisionComplexity::UseComplexAsSimple,
            ] {
                ui.selectable_value(&mut cfg.complexity, c, format!("{:?}", c));
            }
        });
    ui.horizontal_wrapped(|ui| {
        if ui.small_button("+ Box").clicked() {
            cfg.colliders.push(SimpleColliderShape::Box);
        }
        if ui.small_button("+ Sphere").clicked() {
            cfg.colliders.push(SimpleColliderShape::Sphere);
        }
        if ui.small_button("+ Capsule").clicked() {
            cfg.colliders.push(SimpleColliderShape::Capsule);
        }
        if ui.small_button("+ AutoConvex").clicked() {
            cfg.colliders.push(SimpleColliderShape::ConvexHull);
        }
        if ui.small_button("✕ Clear").clicked() {
            cfg.colliders.clear();
        }
    });
    ui.small(format!(
        "Simple Collision Primitives: {}",
        cfg.colliders.len()
    ));
    ui.add(egui::Slider::new(&mut cfg.auto_convex.hull_count, 1..=24).text("Hull Count"));
    ui.add(egui::Slider::new(&mut cfg.auto_convex.max_hull_verts, 6..=32).text("Max Hull Verts"));
    ui.checkbox(&mut cfg.can_step_up, "Can Character Step Up On");
    ui.checkbox(&mut cfg.generate_overlaps, "Generate Overlap Events");
    ui.checkbox(&mut cfg.ccd_enabled, "Continuous Collision (CCD)");
}

fn draw_sm_sockets(ui: &mut egui::Ui, cfg: &mut StaticMeshAssetSettings, new_name: &mut String) {
    ui.strong("📌 Mesh Sockets (Hit Zones / Weapon Grips)");
    ui.horizontal(|ui| {
        ui.add_sized([150.0, 20.0], egui::TextEdit::singleline(new_name));
        if ui.button("+ Add Socket").clicked() && !new_name.trim().is_empty() {
            cfg.sockets.push(StaticMeshSocket {
                name: new_name.trim().to_string(),
                relative_location: [0.0, 0.5, 0.0],
            });
        }
    });
    ui.separator();
    let mut remove_idx = None;
    for (i, sock) in cfg.sockets.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.strong(&sock.name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("✕").clicked() {
                    remove_idx = Some(i);
                }
            });
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::DragValue::new(&mut sock.relative_location[0])
                    .speed(0.05)
                    .prefix("X:"),
            );
            ui.add(
                egui::DragValue::new(&mut sock.relative_location[1])
                    .speed(0.05)
                    .prefix("Y:"),
            );
            ui.add(
                egui::DragValue::new(&mut sock.relative_location[2])
                    .speed(0.05)
                    .prefix("Z:"),
            );
        });
        ui.separator();
    }
    if let Some(idx) = remove_idx {
        cfg.sockets.remove(idx);
    }
}

fn draw_mesh_preview_viewport(
    ui: &mut egui::Ui,
    st: &mut StaticMeshEditorState,
    mesh_name: &str,
    mesh: Option<&engine_core::mesh::MeshData>,
    cfg: &StaticMeshAssetSettings,
    width: f32,
    height: f32,
) {
    let (rect, resp) =
        ui.allocate_exact_size(EguiVec2::new(width, height), Sense::click_and_drag());
    if resp.dragged() {
        let d = resp.drag_delta();
        st.yaw += d.x * 0.012;
        st.pitch = (st.pitch + d.y * 0.012).clamp(-1.3, 1.3);
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll.abs() > 0.1 {
            st.zoom = (st.zoom * (1.0 + scroll * 0.0015)).clamp(0.35, 3.5);
        }
    }

    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(3.0), Color32::from_rgb(28, 31, 36));
    let horizon = rect.top() + rect.height() * 0.56;
    p.rect_filled(
        Rect::from_min_max(Pos2::new(rect.left(), horizon), rect.max),
        Rounding::ZERO,
        Color32::from_rgb(44, 47, 52),
    );

    // Compute mesh bounds & projection helper
    let (bmin, bmax, verts, tris) = if let Some(m) = mesh {
        let mut mn = Vec3::splat(f32::INFINITY);
        let mut mx = Vec3::splat(f32::NEG_INFINITY);
        for v in &m.vertices {
            let vp = Vec3::from_array(v.position);
            mn = mn.min(vp);
            mx = mx.max(vp);
        }
        if !mn.is_finite() {
            mn = Vec3::splat(-0.5);
            mx = Vec3::splat(0.5);
        }
        (mn, mx, m.vertices.len(), m.indices.len() / 3)
    } else {
        (Vec3::splat(-0.5), Vec3::splat(0.5), 0, 0)
    };
    let center = (bmin + bmax) * 0.5;
    let extent = (bmax - bmin).max(Vec3::splat(0.2));
    let max_dim = extent.x.max(extent.y).max(extent.z).max(0.25);
    let scale_px = (rect.height().min(rect.width()) * 0.36 * st.zoom) / max_dim;
    let rot = Mat4::from_rotation_x(st.pitch) * Mat4::from_rotation_y(st.yaw);
    let project = |pt: Vec3| -> Pos2 {
        let v = rot.transform_point3(pt - center);
        let persp = 1.0 / (1.0 - v.z * 0.08 / max_dim).clamp(0.45, 2.5);
        Pos2::new(
            rect.center().x + v.x * scale_px * persp,
            rect.center().y - v.y * scale_px * persp,
        )
    };

    // Turntable floor grid
    let floor_y = bmin.y;
    let grid_r = max_dim * 1.6;
    for i in -5..=5 {
        let off = (i as f32 / 5.0) * grid_r;
        let col = Color32::from_rgba_unmultiplied(120, 126, 138, 65);
        p.line_segment(
            [
                project(Vec3::new(center.x - grid_r, floor_y, center.z + off)),
                project(Vec3::new(center.x + grid_r, floor_y, center.z + off)),
            ],
            Stroke::new(1.0_f32, col),
        );
        p.line_segment(
            [
                project(Vec3::new(center.x + off, floor_y, center.z - grid_r)),
                project(Vec3::new(center.x + off, floor_y, center.z + grid_r)),
            ],
            Stroke::new(1.0_f32, col),
        );
    }

    // Draw actual 3D mesh edges (subsampled cleanly for high-poly meshes so preview stays 120 FPS!)
    if let Some(m) = mesh {
        let tri_count = m.indices.len() / 3;
        let stride = (tri_count / 1200).max(1);
        let edge_col = if st.show_wireframe {
            Color32::from_rgb(70, 210, 245)
        } else {
            Color32::from_rgb(175, 185, 205)
        };
        for t in (0..tri_count).step_by(stride) {
            let i0 = m.indices[t * 3] as usize;
            let i1 = m.indices[t * 3 + 1] as usize;
            let i2 = m.indices[t * 3 + 2] as usize;
            if i0 < m.vertices.len() && i1 < m.vertices.len() && i2 < m.vertices.len() {
                let p0 = project(Vec3::from_array(m.vertices[i0].position));
                let p1 = project(Vec3::from_array(m.vertices[i1].position));
                let p2 = project(Vec3::from_array(m.vertices[i2].position));
                p.line_segment([p0, p1], Stroke::new(1.0_f32, edge_col));
                p.line_segment([p1, p2], Stroke::new(1.0_f32, edge_col));
                p.line_segment([p2, p0], Stroke::new(1.0_f32, edge_col));
            }
        }
    }

    // Draw UE5 Bright-Green Simple Collision Wireframe Overlay!
    if st.show_simple_collision && !cfg.colliders.is_empty() {
        let col_green = Color32::from_rgb(95, 235, 125);
        for shape in &cfg.colliders {
            match shape {
                SimpleColliderShape::Box | SimpleColliderShape::ConvexHull => {
                    let c = [
                        Vec3::new(bmin.x, bmin.y, bmin.z),
                        Vec3::new(bmax.x, bmin.y, bmin.z),
                        Vec3::new(bmax.x, bmax.y, bmin.z),
                        Vec3::new(bmin.x, bmax.y, bmin.z),
                        Vec3::new(bmin.x, bmin.y, bmax.z),
                        Vec3::new(bmax.x, bmin.y, bmax.z),
                        Vec3::new(bmax.x, bmax.y, bmax.z),
                        Vec3::new(bmin.x, bmax.y, bmax.z),
                    ];
                    let edges = [
                        (0, 1),
                        (1, 2),
                        (2, 3),
                        (3, 0),
                        (4, 5),
                        (5, 6),
                        (6, 7),
                        (7, 4),
                        (0, 4),
                        (1, 5),
                        (2, 6),
                        (3, 7),
                    ];
                    for (a, b) in edges {
                        p.line_segment(
                            [project(c[a]), project(c[b])],
                            Stroke::new(1.5_f32, col_green),
                        );
                    }
                }
                SimpleColliderShape::Sphere | SimpleColliderShape::Capsule => {
                    let r_px = (extent.length() * 0.5 * scale_px).max(16.0);
                    p.circle_stroke(project(center), r_px, Stroke::new(1.5_f32, col_green));
                }
            }
        }
    }

    // Draw Named Sockets as golden UE5 pins
    if st.show_sockets {
        for sock in &cfg.sockets {
            let sp = project(center + Vec3::from_array(sock.relative_location));
            p.circle_filled(sp, 4.5, Color32::from_rgb(255, 210, 60));
            p.text(
                sp + EguiVec2::new(7.0, 0.0),
                Align2::LEFT_CENTER,
                &sock.name,
                FontId::proportional(10.5),
                Color32::from_rgb(255, 225, 110),
            );
        }
    }

    // Top-Left Authentic UE5 Static Mesh Stats HUD!
    let hud_r = Rect::from_min_size(
        rect.min + EguiVec2::new(10.0, 10.0),
        EguiVec2::new(245.0, 134.0),
    );
    p.rect_filled(
        hud_r,
        Rounding::same(4.0),
        Color32::from_rgba_unmultiplied(12, 14, 18, 195),
    );
    let stats = format!(
        "Static Mesh: {}\nDragonGeometry: {}\nTriangles: {}  |  Vertices: {}\nApprox Size: {:.2} x {:.2} x {:.2} m\nUV Channels: 1\nNum Collision Primitives: {}\nComplexity: {:?}\nPhysMat: {:?}",
        mesh_name,
        mesh.and_then(|mesh| mesh.dragon_geometry)
            .map_or_else(|| "Traditional".to_owned(), |cfg| format!("{} tri/leaf", cfg.leaf_triangles)),
        tris,
        verts,
        extent.x, extent.y, extent.z,
        cfg.colliders.len(),
        cfg.complexity,
        cfg.physical_surface
    );
    p.text(
        hud_r.min + EguiVec2::new(8.0, 8.0),
        Align2::LEFT_TOP,
        stats,
        FontId::proportional(11.0),
        Color32::from_gray(230),
    );

    // Bottom-Left XYZ Gizmo
    let g = Pos2::new(rect.left() + 22.0, rect.bottom() - 20.0);
    p.line_segment(
        [g, g + EguiVec2::new(18.0, 0.0)],
        Stroke::new(1.5_f32, Color32::from_rgb(225, 65, 65)),
    );
    p.line_segment(
        [g, g + EguiVec2::new(0.0, -18.0)],
        Stroke::new(1.5_f32, Color32::from_rgb(75, 150, 245)),
    );
    p.line_segment(
        [g, g + EguiVec2::new(-11.0, -9.0)],
        Stroke::new(1.5_f32, Color32::from_rgb(80, 210, 95)),
    );
    p.rect_stroke(
        rect,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, theme::UE5_BORDER),
    );
}
