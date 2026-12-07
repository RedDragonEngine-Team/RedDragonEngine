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
    let mut meshes = ctx.meshes.write();
    meshes.entry("foliage_pine".into()).or_insert_with(make_pine_tree_mesh);
    meshes.entry("foliage_bush".into()).or_insert_with(make_bush_mesh);
    meshes.entry("foliage_boulder".into()).or_insert_with(make_boulder_mesh);
}

fn push_cone(verts: &mut Vec<Vertex>, indices: &mut Vec<u32>, base_y: f32, height: f32, radius: f32, segs: usize, color: [f32; 4]) {
    let start = verts.len() as u32;
    let tip_idx = start;
    verts.push(Vertex { position: [0.0, base_y + height, 0.0], normal: [0.0, 1.0, 0.0], uv: [0.5, 1.0], color });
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
    push_cone(&mut verts, &mut indices, 0.0, 1.4, 0.22, 6, [0.36, 0.24, 0.14, 1.0]);
    push_cone(&mut verts, &mut indices, 0.8, 1.5, 1.15, 7, [0.16, 0.42, 0.20, 1.0]);
    push_cone(&mut verts, &mut indices, 1.65, 1.35, 0.88, 7, [0.18, 0.48, 0.22, 1.0]);
    push_cone(&mut verts, &mut indices, 2.4, 1.15, 0.58, 7, [0.22, 0.54, 0.25, 1.0]);
    let mut m = MeshData::new("foliage_pine", verts, indices);
    m.material_name = "wood".into();
    m.recalculate_normals();
    m
}

fn make_bush_mesh() -> MeshData {
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    push_cone(&mut verts, &mut indices, 0.0, 0.75, 0.72, 7, [0.20, 0.48, 0.20, 1.0]);
    push_cone(&mut verts, &mut indices, 0.35, 0.55, 0.48, 7, [0.25, 0.56, 0.24, 1.0]);
    let mut m = MeshData::new("foliage_bush", verts, indices);
    m.material_name = "wood".into();
    m.recalculate_normals();
    m
}

fn make_boulder_mesh() -> MeshData {
    let mut verts = Vec::new();
    let mut indices = Vec::new();
    push_cone(&mut verts, &mut indices, 0.0, 0.85, 0.92, 6, [0.48, 0.48, 0.50, 1.0]);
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
            ctx.meshes.write().insert("terrain".into(), new_mesh);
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
                state.seed_counter = state.seed_counter.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let ang = ((state.seed_counter & 0xFFFF) as f32 / 65535.0) * std::f32::consts::TAU;
                let rad = (((state.seed_counter >> 16) & 0xFFFF) as f32 / 65535.0).sqrt() * state.radius;
                let px = wx + ang.cos() * rad;
                let pz = wz + ang.sin() * rad;
                let py = terrain.sample_height(px, pz);
                let sc = state.foliage_scale * (0.75 + (((state.seed_counter >> 32) & 0xFF) as f32 / 255.0) * 0.55);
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

/// Draws the compact UE5 Landscape & Foliage Mode bar inside the Editor.
pub fn draw_landscape_controls(ui: &mut egui::Ui, state: &mut LandscapeToolState, terrain: &mut Terrain, ctx: &EngineContext) {
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(theme::UE5_PLAY_GREEN, egui::RichText::new("Landscape:").strong().small());
        ui.selectable_value(&mut state.mode, LandscapeMode::Off, "Select");
        ui.selectable_value(&mut state.mode, LandscapeMode::Sculpt, "Sculpt");
        ui.selectable_value(&mut state.mode, LandscapeMode::Foliage, "Foliage");

        if state.mode == LandscapeMode::Sculpt {
            ui.separator();
            ui.selectable_value(&mut state.brush, TerrainBrush::Raise, "Raise");
            ui.selectable_value(&mut state.brush, TerrainBrush::Lower, "Lower");
            ui.selectable_value(&mut state.brush, TerrainBrush::Smooth, "Smooth");
            ui.selectable_value(&mut state.brush, TerrainBrush::Flatten { target_height: 0 }, "Flatten");
            ui.add(egui::DragValue::new(&mut state.radius).speed(0.2).range(0.5..=14.0).prefix("R:"));
            ui.add(egui::DragValue::new(&mut state.strength).speed(0.05).range(0.05..=2.0).prefix("Str:"));
            if ui.small_button("Reset Flat").clicked() {
                terrain.heights.fill(0.0);
                ctx.meshes.write().insert("terrain".into(), terrain.to_mesh());
            }
        } else if state.mode == LandscapeMode::Foliage {
            ui.separator();
            ui.selectable_value(&mut state.foliage_kind, FoliageKind::PineTree, "Pine");
            ui.selectable_value(&mut state.foliage_kind, FoliageKind::Bush, "Bush");
            ui.selectable_value(&mut state.foliage_kind, FoliageKind::Boulder, "Boulder");
            ui.add(egui::DragValue::new(&mut state.radius).speed(0.2).range(0.5..=14.0).prefix("R:"));
            ui.add(egui::DragValue::new(&mut state.foliage_density).range(1..=8).prefix("Count:"));
            ui.add(egui::DragValue::new(&mut state.foliage_scale).speed(0.05).range(0.3..=3.0).prefix("Scale:"));
        }
    });
}
