//! UE5-Style Landscape Sculpting & Foliage Painting Module.
//!
//! - Live Viewport Terrain Sculpting (`Raise`, `Lower`, `Smooth`, `Flatten`, `Extrude`)
//! - Live Viewport Foliage Painting (`Pine Tree`, `Bush`, `Boulder`) with procedural stylized meshes
//! - Clean modular window & toolbar integration for `engine_editor`.

use crate::theme;
use engine_core::mesh::{MeshData, Vertex};
use engine_core::world::{Entity, Transform};
use engine_core::EngineContext;
use engine_world::terrain::{Terrain, TerrainBrush};
use glam::{Quat, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LandscapeMode {
    Off,
    Sculpt,
    Foliage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoliageKind {
    PineTree,
    Bush,
    Boulder,
}

pub struct LandscapeToolState {
    pub mode: LandscapeMode,
    pub brush: TerrainBrush,
    pub radius: f32,
    pub strength: f32,
    pub foliage_kind: FoliageKind,
    pub foliage_density: usize,
    pub foliage_scale: f32,
    pub seed_counter: u64,
}

impl Default for LandscapeToolState {
    fn default() -> Self {
        Self {
            mode: LandscapeMode::Off,
            brush: TerrainBrush::Raise,
            radius: 3.5,
            strength: 0.45,
            foliage_kind: FoliageKind::PineTree,
            foliage_density: 3,
            foliage_scale: 1.0,
            seed_counter: 1,
        }
    }
}

/// Registers procedural Foliage meshes (`foliage_pine`, `foliage_bush`, `foliage_boulder`) into `EngineContext`.
pub fn register_foliage_meshes(ctx: &EngineContext) {
    if !ctx.contains_mesh("foliage_pine") {
        ctx.insert_mesh("foliage_pine", make_pine_tree_mesh());
    }
    if !ctx.contains_mesh("foliage_bush") {
        ctx.insert_mesh("foliage_bush", make_bush_mesh());
    }
    if !ctx.contains_mesh("foliage_boulder") {
        ctx.insert_mesh("foliage_boulder", make_boulder_mesh());
    }
}

fn push_cone(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    base_y: f32,
    height: f32,
    radius: f32,
    segs: usize,
    color: [f32; 4],
) {
    let start = verts.len() as u32;
    let tip_idx = start;
    verts.push(Vertex {
        position: [0.0, base_y + height, 0.0],
        normal: [0.0, 1.0, 0.0],
        uv: [0.5, 1.0],
        color,
    });
    for i in 0..segs {
        let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let (s, c) = a.sin_cos();
        verts.push(Vertex {
            position: [c * radius, base_y, s * radius],
            normal: [c, 0.35, s],
            uv: [i as f32 / segs as f32, 0.0],
            color,
        });
    }
    for i in 0..segs {
        let a = start + 1 + i as u32;
        let b = start + 1 + ((i + 1) % segs) as u32;
        indices.extend_from_slice(&[tip_idx, b, a]);
    }
}

fn make_pine_tree_mesh() -> MeshData {
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    // Trunk + 3 layered evergreen cones
    push_cone(
        &mut verts,
        &mut indices,
        0.0,
        1.4,
        0.22,
        6,
        [0.36, 0.24, 0.14, 1.0],
    );
    push_cone(
        &mut verts,
        &mut indices,
        0.8,
        1.5,
        1.15,
        7,
        [0.16, 0.42, 0.20, 1.0],
    );
    push_cone(
        &mut verts,
        &mut indices,
        1.65,
        1.35,
        0.88,
        7,
        [0.18, 0.48, 0.22, 1.0],
    );
    push_cone(
        &mut verts,
        &mut indices,
        2.4,
        1.15,
        0.58,
        7,
        [0.22, 0.54, 0.25, 1.0],
    );
    let mut m = MeshData::new("foliage_pine", verts, indices);
    m.material_name = "wood".into();
    m.recalculate_normals();
    m
}

fn make_bush_mesh() -> MeshData {
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    push_cone(
        &mut verts,
        &mut indices,
        0.0,
        0.75,
        0.72,
        7,
        [0.20, 0.48, 0.20, 1.0],
    );
    push_cone(
        &mut verts,
        &mut indices,
        0.35,
        0.55,
        0.48,
        7,
        [0.25, 0.56, 0.24, 1.0],
    );
    let mut m = MeshData::new("foliage_bush", verts, indices);
    m.material_name = "wood".into();
    m.recalculate_normals();
    m
}

fn make_boulder_mesh() -> MeshData {
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    push_cone(
        &mut verts,
        &mut indices,
        0.0,
        0.85,
        0.92,
        6,
        [0.48, 0.48, 0.50, 1.0],
    );
    let mut m = MeshData::new("foliage_boulder", verts, indices);
    m.material_name = "rock".into();
    m.recalculate_normals();
    m
}

/// Applies the active Sculpt or Foliage brush at world `(wx, wz)` and returns `true` if the terrain mesh needs GPU re-upload.
pub fn apply_viewport_brush(
    state: &mut LandscapeToolState,
    terrain: &mut Terrain,
    ctx: &EngineContext,
    wx: f32,
    wz: f32,
) -> bool {
    match state.mode {
        LandscapeMode::Off => false,
        LandscapeMode::Sculpt => {
            terrain.apply_brush(state.brush, wx, wz, state.radius, state.strength);
            let new_mesh = terrain.to_mesh();
            ctx.insert_mutable_mesh("terrain", new_mesh);
            true
        }
        LandscapeMode::Foliage => {
            register_foliage_meshes(ctx);
            let (mesh_name, mat_name, prefix) = match state.foliage_kind {
                FoliageKind::PineTree => ("foliage_pine", "wood", "Foliage_Pine"),
                FoliageKind::Bush => ("foliage_bush", "wood", "Foliage_Bush"),
                FoliageKind::Boulder => ("foliage_boulder", "rock", "Foliage_Boulder"),
            };
            let mut w = ctx.world.write();
            for i in 0..state.foliage_density.clamp(1, 8) {
                state.seed_counter = state
                    .seed_counter
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let ang = ((state.seed_counter & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                let rad =
                    (((state.seed_counter >> 16) & 0xFFFF) as f32 / 65535.0).sqrt() * state.radius;
                let px = wx + ang.cos() * rad;
                let pz = wz + ang.sin() * rad;
                let py = terrain.sample_height(px, pz);
                let sc = state.foliage_scale
                    * (0.75 + (((state.seed_counter >> 32) & 0xFF) as f32 / 255.0) * 0.55);
                let name = format!("{}_{}_{}", prefix, state.seed_counter & 0xFFF, i);
                w.spawn(
                    Entity::new(name)
                        .with_class("FoliageActor")
                        .with_transform(Transform {
                            position: Vec3::new(px, py, pz),
                            rotation: Quat::from_rotation_y(ang),
                            scale: Vec3::splat(sc),
                        })
                        .with_mesh(mesh_name, mat_name)
                        .with_tag("Foliage"),
                );
            }
            false
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy)]
enum ModeIcon {
    Select,
    Sculpt,
    Foliage,
    Raise,
    Lower,
    Smooth,
    Flatten,
    Pine,
    Bush,
    Boulder,
}

fn draw_mode_pill(
    ui: &mut egui::Ui,
    icon: ModeIcon,
    label: &str,
    active: bool,
    active_bg: egui::Color32,
    icon_accent: egui::Color32,
    tooltip: &str,
) -> bool {
    let font = egui::FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        font,
        if active {
            egui::Color32::WHITE
        } else {
            egui::Color32::from_rgb(206, 210, 218)
        },
    );
    let total_w = 16.0 + 4.0 + galley.size().x + 12.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(total_w, 21.0), egui::Sense::click());
    let bg = if active {
        active_bg
    } else if resp.hovered() {
        egui::Color32::from_rgb(52, 55, 64)
    } else {
        egui::Color32::from_rgb(34, 36, 42)
    };
    let border = if active {
        active_bg.linear_multiply(1.25)
    } else if resp.hovered() {
        egui::Color32::from_rgb(84, 88, 100)
    } else {
        egui::Color32::from_rgb(52, 54, 62)
    };
    let p = ui.painter();
    p.rect_filled(rect, egui::Rounding::same(4.0), bg);
    p.rect_stroke(
        rect,
        egui::Rounding::same(4.0),
        egui::Stroke::new(1.0_f32, border),
    );

    let ic = egui::pos2(rect.left() + 11.0, rect.center().y);
    let fg = if active {
        egui::Color32::WHITE
    } else {
        icon_accent
    };
    let st = egui::Stroke::new(1.4_f32, fg);
    match icon {
        ModeIcon::Select => {
            let pts = vec![
                egui::pos2(ic.x - 3.5, ic.y - 5.5),
                egui::pos2(ic.x + 4.0, ic.y + 1.0),
                egui::pos2(ic.x + 0.5, ic.y + 1.6),
                egui::pos2(ic.x - 1.5, ic.y + 5.5),
            ];
            p.add(egui::Shape::convex_polygon(pts, fg, egui::Stroke::NONE));
        }
        ModeIcon::Sculpt => {
            // Twin mountain peaks
            let m1 = vec![
                egui::pos2(ic.x - 6.0, ic.y + 5.0),
                egui::pos2(ic.x - 1.2, ic.y - 5.0),
                egui::pos2(ic.x + 3.5, ic.y + 5.0),
            ];
            let m2 = vec![
                egui::pos2(ic.x - 0.5, ic.y + 5.0),
                egui::pos2(ic.x + 3.2, ic.y - 2.2),
                egui::pos2(ic.x + 6.5, ic.y + 5.0),
            ];
            p.add(egui::Shape::convex_polygon(
                m2,
                fg.linear_multiply(0.7),
                egui::Stroke::NONE,
            ));
            p.add(egui::Shape::convex_polygon(m1, fg, egui::Stroke::NONE));
        }
        ModeIcon::Foliage | ModeIcon::Pine => {
            let crown = vec![
                egui::pos2(ic.x, ic.y - 5.8),
                egui::pos2(ic.x + 5.0, ic.y + 2.2),
                egui::pos2(ic.x - 5.0, ic.y + 2.2),
            ];
            p.add(egui::Shape::convex_polygon(crown, fg, egui::Stroke::NONE));
            p.rect_filled(
                egui::Rect::from_center_size(egui::pos2(ic.x, ic.y + 4.2), egui::vec2(2.2, 3.2)),
                0.5,
                if active {
                    egui::Color32::from_rgb(235, 220, 200)
                } else {
                    egui::Color32::from_rgb(156, 112, 72)
                },
            );
        }
        ModeIcon::Raise => {
            p.line_segment(
                [
                    egui::pos2(ic.x - 5.5, ic.y + 4.5),
                    egui::pos2(ic.x, ic.y - 2.0),
                ],
                st,
            );
            p.line_segment(
                [
                    egui::pos2(ic.x, ic.y - 2.0),
                    egui::pos2(ic.x + 5.5, ic.y + 4.5),
                ],
                st,
            );
            p.line_segment(
                [egui::pos2(ic.x, ic.y + 2.5), egui::pos2(ic.x, ic.y - 5.5)],
                st,
            );
        }
        ModeIcon::Lower => {
            p.line_segment(
                [
                    egui::pos2(ic.x - 5.5, ic.y - 3.5),
                    egui::pos2(ic.x, ic.y + 3.5),
                ],
                st,
            );
            p.line_segment(
                [
                    egui::pos2(ic.x, ic.y + 3.5),
                    egui::pos2(ic.x + 5.5, ic.y - 3.5),
                ],
                st,
            );
            p.line_segment(
                [egui::pos2(ic.x, ic.y - 5.0), egui::pos2(ic.x, ic.y + 4.5)],
                st,
            );
        }
        ModeIcon::Smooth => {
            p.line_segment(
                [
                    egui::pos2(ic.x - 5.5, ic.y + 2.0),
                    egui::pos2(ic.x - 2.0, ic.y - 2.5),
                ],
                st,
            );
            p.line_segment(
                [
                    egui::pos2(ic.x - 2.0, ic.y - 2.5),
                    egui::pos2(ic.x + 2.0, ic.y + 2.5),
                ],
                st,
            );
            p.line_segment(
                [
                    egui::pos2(ic.x + 2.0, ic.y + 2.5),
                    egui::pos2(ic.x + 5.5, ic.y - 2.0),
                ],
                st,
            );
        }
        ModeIcon::Flatten => {
            p.line_segment(
                [
                    egui::pos2(ic.x - 5.5, ic.y + 1.5),
                    egui::pos2(ic.x + 5.5, ic.y + 1.5),
                ],
                egui::Stroke::new(2.0_f32, fg),
            );
            p.line_segment(
                [egui::pos2(ic.x, ic.y - 5.0), egui::pos2(ic.x, ic.y - 0.5)],
                st,
            );
        }
        ModeIcon::Bush => {
            p.circle_filled(
                egui::pos2(ic.x - 2.5, ic.y + 1.5),
                3.3,
                fg.linear_multiply(0.85),
            );
            p.circle_filled(
                egui::pos2(ic.x + 2.5, ic.y + 1.5),
                3.3,
                fg.linear_multiply(0.85),
            );
            p.circle_filled(egui::pos2(ic.x, ic.y - 1.5), 3.8, fg);
        }
        ModeIcon::Boulder => {
            let rock = vec![
                egui::pos2(ic.x - 5.0, ic.y + 4.2),
                egui::pos2(ic.x - 4.0, ic.y - 2.5),
                egui::pos2(ic.x + 1.0, ic.y - 4.8),
                egui::pos2(ic.x + 5.2, ic.y - 0.8),
                egui::pos2(ic.x + 4.4, ic.y + 4.2),
            ];
            p.add(egui::Shape::convex_polygon(rock, fg, egui::Stroke::NONE));
        }
    }

    p.galley(
        egui::pos2(rect.left() + 21.0, rect.center().y - galley.size().y * 0.5),
        galley,
        egui::Color32::WHITE,
    );
    resp.on_hover_text(tooltip).clicked()
}

/// Draws the polished UE5.9 Landscape & Foliage Mode bar inside the Viewport header.
pub fn draw_landscape_controls(
    ui: &mut egui::Ui,
    state: &mut LandscapeToolState,
    terrain: &mut Terrain,
    ctx: &EngineContext,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        if state.mode == LandscapeMode::Sculpt {
            let brush_col = egui::Color32::from_rgb(52, 146, 212);
            if draw_mode_pill(
                ui,
                ModeIcon::Raise,
                "Raise",
                state.brush == TerrainBrush::Raise,
                brush_col,
                egui::Color32::from_rgb(112, 204, 255),
                "Raise Terrain Brush",
            ) {
                state.brush = TerrainBrush::Raise;
            }
            if draw_mode_pill(
                ui,
                ModeIcon::Lower,
                "Lower",
                state.brush == TerrainBrush::Lower,
                brush_col,
                egui::Color32::from_rgb(245, 148, 96),
                "Lower Terrain Brush",
            ) {
                state.brush = TerrainBrush::Lower;
            }
            if draw_mode_pill(
                ui,
                ModeIcon::Smooth,
                "Smooth",
                state.brush == TerrainBrush::Smooth,
                brush_col,
                egui::Color32::from_rgb(168, 196, 232),
                "Smooth Terrain Brush",
            ) {
                state.brush = TerrainBrush::Smooth;
            }
            if draw_mode_pill(
                ui,
                ModeIcon::Flatten,
                "Flatten",
                matches!(state.brush, TerrainBrush::Flatten { .. }),
                brush_col,
                egui::Color32::from_rgb(232, 204, 108),
                "Flatten Terrain Brush",
            ) {
                state.brush = TerrainBrush::Flatten { target_height: 0 };
            }
            ui.add(
                egui::DragValue::new(&mut state.radius)
                    .speed(0.2)
                    .range(0.5..=14.0)
                    .prefix("R:"),
            );
            ui.add(
                egui::DragValue::new(&mut state.strength)
                    .speed(0.05)
                    .range(0.05..=2.0)
                    .prefix("Str:"),
            );
            if ui
                .small_button("Flat")
                .on_hover_text("Reset Terrain Flat")
                .clicked()
            {
                terrain.heights.fill(0.0);
                ctx.insert_mutable_mesh("terrain", terrain.to_mesh());
            }
            ui.separator();
        } else if state.mode == LandscapeMode::Foliage {
            let fol_col = theme::UE5_ADD_GREEN;
            if draw_mode_pill(
                ui,
                ModeIcon::Pine,
                "Pine",
                state.foliage_kind == FoliageKind::PineTree,
                fol_col,
                egui::Color32::from_rgb(88, 212, 112),
                "Paint Evergreen Pine Trees",
            ) {
                state.foliage_kind = FoliageKind::PineTree;
            }
            if draw_mode_pill(
                ui,
                ModeIcon::Bush,
                "Bush",
                state.foliage_kind == FoliageKind::Bush,
                fol_col,
                egui::Color32::from_rgb(122, 224, 118),
                "Paint Stylized Bushes",
            ) {
                state.foliage_kind = FoliageKind::Bush;
            }
            if draw_mode_pill(
                ui,
                ModeIcon::Boulder,
                "Boulder",
                state.foliage_kind == FoliageKind::Boulder,
                egui::Color32::from_rgb(98, 106, 120),
                egui::Color32::from_rgb(186, 192, 204),
                "Paint Rock Boulders",
            ) {
                state.foliage_kind = FoliageKind::Boulder;
            }
            ui.add(
                egui::DragValue::new(&mut state.radius)
                    .speed(0.2)
                    .range(0.5..=14.0)
                    .prefix("R:"),
            );
            ui.add(
                egui::DragValue::new(&mut state.foliage_density)
                    .range(1..=8)
                    .prefix("N:"),
            );
            ui.add(
                egui::DragValue::new(&mut state.foliage_scale)
                    .speed(0.05)
                    .range(0.3..=3.0)
                    .prefix("S:"),
            );
        }
    });
}
