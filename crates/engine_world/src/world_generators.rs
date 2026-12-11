//! Procedural Buildings (+ Interiors), Articulated Vehicles, Parametric Objects,
//! Layered Road Networks (Bridges/Overpasses) & Editor-First World Builder with Manual Overrides (`engine_world::world_generators`).
//!
//! Covers §15–§29:
//! - `generate_building`: footprint -> floors, balconies, roof (Flat/Gable/Hip/Pyramid), optional Interior rooms, semantic metadata, collision & LOD
//! - `generate_vehicle`: chassis, cabin, 4 articulated wheels with exact pivots & sockets, doors, physics mass & collider
//! - `generate_parametric_object`: Chair / Table / StreetLamp / Bench from JSON spec
//! - `generate_road_network`: visual mesh + separate logical traffic graph respecting elevation layers (bridges != intersections!)
//! - `WorldBuilderProject`: 13 independent layers + Editor-first generation (NO Play required!) + Manual Override preservation on dataset updates

use crate::geometry_core::{primitive_box, primitive_cylinder, primitive_pyramid};
use crate::parametric::{extrude_profile_with_holes, merge_transformed_meshes};
use crate::procedural_graph::{
    ParametricObjectKind, ProceduralBuildingSpec, ProceduralObjectSpec, ProceduralVehicleSpec,
    RoofType,
};
use anyhow::{bail, Result};
use engine_core::mesh::MeshData;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

// ============================================================================
// 1. PROCEDURAL BUILDING GENERATOR (+ OPTIONAL INTERIORS & SEMANTICS) (§15–§16, §28)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteriorRoom {
    pub name: String,
    pub floor_index: u32,
    pub center: [f32; 3],
    pub size: [f32; 3],
    pub is_estimated_procedural: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingSemantics {
    pub stable_id: String,
    pub floors: u32,
    pub total_height_m: f32,
    pub footprint_area_m2: f32,
    pub has_interiors: bool,
    pub provenance: String,
}

#[derive(Debug, Clone)]
pub struct GeneratedBuilding {
    pub mesh: MeshData,
    pub collision_aabb_min: [f32; 3],
    pub collision_aabb_max: [f32; 3],
    pub interiors: Vec<InteriorRoom>,
    pub semantics: BuildingSemantics,
}

pub fn generate_building(spec: &ProceduralBuildingSpec) -> Result<GeneratedBuilding> {
    if spec.footprint.len() < 3 {
        bail!(
            "Building '{}' footprint requires at least 3 vertices",
            spec.name
        );
    }
    let floors = spec.floors.clamp(1, 120);
    let fh = spec.floor_height.clamp(2.2, 8.0);
    let total_h = floors as f32 * fh;

    // 1. Main extruded building shell
    let shell = extrude_profile_with_holes(&spec.name, &spec.footprint, &[], 0.0, total_h);
    let aabb = shell.aabb();
    let center = aabb.center();
    let ext = aabb.max - aabb.min;

    let mut owned_parts: Vec<(MeshData, Mat4)> = vec![(shell, Mat4::IDENTITY)];

    // 2. Optional balconies per upper floor
    if spec.balconies_enabled && floors > 1 {
        let b_depth = spec.balcony_depth.clamp(0.4, 3.0);
        let slab = primitive_box(
            "balcony_slab",
            [ext.x * 0.45, 0.18, b_depth],
            &spec.wall_material,
        );
        for fl in 1..floors {
            let y = fl as f32 * fh;
            let pos = Vec3::new(center.x, y, aabb.max.z + b_depth * 0.5);
            owned_parts.push((slab.clone(), Mat4::from_translation(pos)));
        }
    }

    // 3. Roof geometry
    match spec.roof_type {
        RoofType::Flat => {
            let parapet = primitive_box(
                "parapet",
                [ext.x + 0.2, 0.45, ext.z + 0.2],
                &spec.wall_material,
            );
            owned_parts.push((
                parapet,
                Mat4::from_translation(Vec3::new(center.x, total_h + 0.22, center.z)),
            ));
        }
        RoofType::Pyramid | RoofType::Hip | RoofType::Gable => {
            let rh = spec.roof_height.clamp(0.5, 12.0);
            let roof = primitive_pyramid("roof", ext.x + 0.3, ext.z + 0.3, rh, "roof_tiles");
            owned_parts.push((
                roof,
                Mat4::from_translation(Vec3::new(center.x, total_h, center.z)),
            ));
        }
    }

    // 4. Optional procedural interiors (marked explicitly as estimated §16)
    let mut interiors = Vec::new();
    if spec.generate_interiors {
        for fl in 0..floors {
            let y = fl as f32 * fh + fh * 0.5;
            interiors.push(InteriorRoom {
                name: format!("Room_F{}_Main", fl),
                floor_index: fl,
                center: [center.x, y, center.z],
                size: [(ext.x - 0.7).max(1.0), fh - 0.3, (ext.z - 0.7).max(1.0)],
                is_estimated_procedural: true,
            });
            // Interior floor slab
            let floor_slab = primitive_box(
                "interior_floor",
                [(ext.x - 0.5).max(1.0), 0.15, (ext.z - 0.5).max(1.0)],
                "wood",
            );
            owned_parts.push((
                floor_slab,
                Mat4::from_translation(Vec3::new(center.x, fl as f32 * fh + 0.08, center.z)),
            ));
        }
    }

    let refs: Vec<(&MeshData, Mat4)> = owned_parts.iter().map(|(m, t)| (m, *t)).collect();
    let mut merged = merge_transformed_meshes(&spec.name, &refs);
    merged.material_name = spec.wall_material.clone();
    merged.recalculate_bounds();
    let final_aabb = merged.aabb();

    // Shoelace polygon area
    let mut area2 = 0.0f32;
    for i in 0..spec.footprint.len() {
        let a = spec.footprint[i];
        let b = spec.footprint[(i + 1) % spec.footprint.len()];
        area2 += a[0] * b[1] - b[0] * a[1];
    }

    Ok(GeneratedBuilding {
        mesh: merged,
        collision_aabb_min: final_aabb.min.to_array(),
        collision_aabb_max: final_aabb.max.to_array(),
        interiors,
        semantics: BuildingSemantics {
            stable_id: spec.name.clone(),
            floors,
            total_height_m: total_h,
            footprint_area_m2: (area2 * 0.5).abs(),
            has_interiors: spec.generate_interiors,
            provenance: format!("procedural_building::seed_{}", spec.seed),
        },
    })
}

// ============================================================================
// 2. PROCEDURAL OBJECT GENERATOR (CHAIR, TABLE, LAMP, BENCH) (§18)
// ============================================================================

pub fn generate_parametric_object(spec: &ProceduralObjectSpec) -> MeshData {
    let w = spec.width_m.clamp(0.1, 20.0);
    let h = spec.height_m.clamp(0.1, 20.0);
    let d = spec.depth_m.clamp(0.1, 20.0);
    let mat = &spec.material;

    let mut parts: Vec<(MeshData, Mat4)> = Vec::new();
    match spec.kind {
        ParametricObjectKind::Chair => {
            let seat_y = h * 0.48;
            let leg_r = (w.min(d) * 0.05).clamp(0.015, 0.06);
            let seat = primitive_box("seat", [w, 0.05, d], mat);
            let back = primitive_box("backrest", [w, h - seat_y, 0.05], mat);
            let leg = primitive_cylinder("leg", leg_r, seat_y, 10, mat);
            parts.push((seat, Mat4::from_translation(Vec3::new(0.0, seat_y, 0.0))));
            parts.push((
                back,
                Mat4::from_translation(Vec3::new(0.0, seat_y + (h - seat_y) * 0.5, -d * 0.45)),
            ));
            for sx in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    parts.push((
                        leg.clone(),
                        Mat4::from_translation(Vec3::new(
                            sx * w * 0.42,
                            seat_y * 0.5,
                            sz * d * 0.42,
                        )),
                    ));
                }
            }
        }
        ParametricObjectKind::Table => {
            let top = primitive_box("tabletop", [w, 0.06, d], mat);
            let leg = primitive_box("leg", [0.07, h - 0.06, 0.07], mat);
            parts.push((top, Mat4::from_translation(Vec3::new(0.0, h - 0.03, 0.0))));
            for sx in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    parts.push((
                        leg.clone(),
                        Mat4::from_translation(Vec3::new(
                            sx * w * 0.44,
                            (h - 0.06) * 0.5,
                            sz * d * 0.44,
                        )),
                    ));
                }
            }
        }
        ParametricObjectKind::StreetLamp => {
            let pole = primitive_cylinder("pole", 0.08, h, 12, mat);
            let arm = primitive_box("arm", [0.08, 0.08, d.max(0.8)], mat);
            let head = primitive_box("lamp_head", [0.28, 0.14, 0.42], "emissive_lamp");
            parts.push((pole, Mat4::from_translation(Vec3::new(0.0, h * 0.5, 0.0))));
            parts.push((
                arm,
                Mat4::from_translation(Vec3::new(0.0, h - 0.1, d.max(0.8) * 0.5)),
            ));
            parts.push((
                head,
                Mat4::from_translation(Vec3::new(0.0, h - 0.2, d.max(0.8))),
            ));
        }
        ParametricObjectKind::Bench => {
            let seat = primitive_box("bench_seat", [w, 0.06, d], mat);
            let back = primitive_box("bench_back", [w, h * 0.45, 0.05], mat);
            let leg = primitive_box("bench_leg", [0.08, h * 0.48, d * 0.85], "iron");
            parts.push((seat, Mat4::from_translation(Vec3::new(0.0, h * 0.48, 0.0))));
            parts.push((
                back,
                Mat4::from_translation(Vec3::new(0.0, h * 0.72, -d * 0.45)),
            ));
            parts.push((
                leg.clone(),
                Mat4::from_translation(Vec3::new(-w * 0.42, h * 0.24, 0.0)),
            ));
            parts.push((
                leg,
                Mat4::from_translation(Vec3::new(w * 0.42, h * 0.24, 0.0)),
            ));
        }
    }

    let refs: Vec<(&MeshData, Mat4)> = parts.iter().map(|(m, t)| (m, *t)).collect();
    let mut merged = merge_transformed_meshes(&spec.name, &refs);
    merged.material_name = spec.material.clone();
    merged.recalculate_bounds();
    merged
}

// ============================================================================
// 3. ARTICULATED PROCEDURAL VEHICLE GENERATOR (PARTS + PIVOTS + SOCKETS) (§19)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleSocket {
    pub name: String,
    pub local_pos: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct GeneratedVehicle {
    pub name: String,
    pub body_mesh: MeshData,
    pub wheel_meshes: Vec<(String, MeshData, [f32; 3])>, // (name, mesh, pivot_pos)
    pub door_pivots: Vec<(String, [f32; 3])>,
    pub sockets: Vec<VehicleSocket>,
    pub mass_kg: f32,
    pub collider_half_extents: [f32; 3],
}

pub fn generate_vehicle(spec: &ProceduralVehicleSpec) -> GeneratedVehicle {
    let l = spec.length_m.clamp(1.8, 18.0);
    let w = spec.width_m.clamp(0.8, 3.5);
    let h = spec.height_m.clamp(0.9, 4.5);
    let wr = spec.wheel_radius_m.clamp(0.2, 0.9);
    let ww = spec.wheel_width_m.clamp(0.12, 0.5);

    let lower_body = primitive_box("chassis", [w, h * 0.42, l], &spec.body_material);
    let cabin = primitive_box("cabin", [w * 0.88, h * 0.36, l * 0.52], "glass");
    let parts = vec![
        (
            &lower_body,
            Mat4::from_translation(Vec3::new(0.0, wr + h * 0.21, 0.0)),
        ),
        (
            &cabin,
            Mat4::from_translation(Vec3::new(0.0, wr + h * 0.58, -l * 0.04)),
        ),
    ];
    let mut body_mesh = merge_transformed_meshes(&format!("{}_Body", spec.name), &parts);
    body_mesh.material_name = spec.body_material.clone();

    let wheel_base = primitive_cylinder("wheel", wr, ww, 20, "rubber");
    // Rotate cylinder from +Y axis to +X axle
    let mut wheel_oriented = wheel_base.clone();
    let rot_axle = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
    for v in &mut wheel_oriented.vertices {
        v.position = (rot_axle * Vec3::from_array(v.position)).to_array();
    }
    wheel_oriented.recalculate_normals();
    wheel_oriented.recalculate_bounds();

    let wheel_coords = [
        ("Wheel_FL", [-w * 0.48, wr, l * 0.32]),
        ("Wheel_FR", [w * 0.48, wr, l * 0.32]),
        ("Wheel_RL", [-w * 0.48, wr, -l * 0.32]),
        ("Wheel_RR", [w * 0.48, wr, -l * 0.32]),
    ];
    let wheel_meshes = wheel_coords
        .iter()
        .map(|(n, p)| ((*n).to_string(), wheel_oriented.clone(), *p))
        .collect();

    let mut door_pivots = vec![
        ("Door_FL".into(), [-w * 0.5, wr + h * 0.35, l * 0.14]),
        ("Door_FR".into(), [w * 0.5, wr + h * 0.35, l * 0.14]),
    ];
    if spec.door_count >= 4 {
        door_pivots.push(("Door_RL".into(), [-w * 0.5, wr + h * 0.35, -l * 0.14]));
        door_pivots.push(("Door_RR".into(), [w * 0.5, wr + h * 0.35, -l * 0.14]));
    }

    let sockets = vec![
        VehicleSocket {
            name: "Headlight_L".into(),
            local_pos: [-w * 0.36, wr + h * 0.25, l * 0.5],
        },
        VehicleSocket {
            name: "Headlight_R".into(),
            local_pos: [w * 0.36, wr + h * 0.25, l * 0.5],
        },
        VehicleSocket {
            name: "DriverSeat".into(),
            local_pos: [-w * 0.22, wr + h * 0.38, 0.0],
        },
    ];

    GeneratedVehicle {
        name: spec.name.clone(),
        body_mesh,
        wheel_meshes,
        door_pivots,
        sockets,
        mass_kg: spec.mass_kg.max(100.0),
        collider_half_extents: [w * 0.5, h * 0.5, l * 0.5],
    }
}

// ============================================================================
// 4. ROAD NETWORK WITH ELEVATION LAYERS (BRIDGES != INTERSECTIONS) (§17)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoadSegmentSpec {
    pub id: String,
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub width_m: f32,
    pub lanes: u8,
    /// Elevation layer: `0` = ground, `1` = bridge/overpass, `-1` = tunnel/underpass.
    pub elevation_layer: i8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoadLogicalIntersection {
    pub position: [f32; 3],
    pub elevation_layer: i8,
    pub connected_roads: Vec<String>,
}

/// Detects true same-layer intersections while guaranteeing a bridge (`layer=1`) over a ground road (`layer=0`)
/// is NEVER falsely merged into an intersection (§17)!
pub fn build_road_logical_graph(segments: &[RoadSegmentSpec]) -> Vec<RoadLogicalIntersection> {
    let mut intersections = Vec::new();
    for i in 0..segments.len() {
        for j in (i + 1)..segments.len() {
            let a = &segments[i];
            let b = &segments[j];
            if a.elevation_layer != b.elevation_layer {
                continue; // Bridge / overpass / tunnel: strictly NOT an intersection!
            }
            if let Some(pt) = seg_2d_intersect(
                [a.start[0], a.start[2]],
                [a.end[0], a.end[2]],
                [b.start[0], b.start[2]],
                [b.end[0], b.end[2]],
            ) {
                let y = (a.start[1] + a.end[1] + b.start[1] + b.end[1]) * 0.25;
                intersections.push(RoadLogicalIntersection {
                    position: [pt[0], y, pt[1]],
                    elevation_layer: a.elevation_layer,
                    connected_roads: vec![a.id.clone(), b.id.clone()],
                });
            }
        }
    }
    intersections
}

fn seg_2d_intersect(p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], p4: [f32; 2]) -> Option<[f32; 2]> {
    let d1 = [p2[0] - p1[0], p2[1] - p1[1]];
    let d2 = [p4[0] - p3[0], p4[1] - p3[1]];
    let denom = d1[0] * d2[1] - d1[1] * d2[0];
    if denom.abs() < 1e-6 {
        return None;
    }
    let t = ((p3[0] - p1[0]) * d2[1] - (p3[1] - p1[1]) * d2[0]) / denom;
    let u = ((p3[0] - p1[0]) * d1[1] - (p3[1] - p1[1]) * d1[0]) / denom;
    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
        Some([p1[0] + t * d1[0], p1[1] + t * d1[1]])
    } else {
        None
    }
}

// ============================================================================
// 5. EDITOR-FIRST WORLD BUILDER LAYERS & MANUAL OVERRIDE PRESERVATION (§21–§22, §29)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WorldLayerKind {
    Terrain,
    Buildings,
    Roads,
    Infrastructure,
    Water,
    Vegetation,
    StreetFurniture,
    Landmarks,
    Interiors,
    Navigation,
    Collision,
    Gameplay,
    ManualOverrides,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldFeatureRecord {
    pub stable_id: String,
    pub layer: WorldLayerKind,
    pub position: [f32; 3],
    pub material: String,
    pub floors: u32,
    pub dataset_version: u32,
    pub manually_edited: bool,
}

/// Editor-First World Builder managing 13 layers, incremental dataset updates & manual override protection (§29).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorldBuilderProject {
    pub name: String,
    pub features: BTreeMap<String, WorldFeatureRecord>,
    pub manual_overrides: HashMap<String, WorldFeatureRecord>,
    pub hidden_layers: Vec<WorldLayerKind>,
    pub locked_layers: Vec<WorldLayerKind>,
}

impl WorldBuilderProject {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Default::default()
        }
    }

    /// Records a manual artist/editor edit on a feature (e.g. `Teatro Massimo`), protecting it from future dataset refreshes.
    pub fn apply_manual_override(
        &mut self,
        stable_id: &str,
        new_material: &str,
        new_floors: u32,
    ) -> Result<()> {
        let feat = self.features.get_mut(stable_id).ok_or_else(|| {
            anyhow::anyhow!("Feature '{}' not found in WorldBuilderProject", stable_id)
        })?;
        feat.material = new_material.to_string();
        feat.floors = new_floors;
        feat.manually_edited = true;
        self.manual_overrides
            .insert(stable_id.to_string(), feat.clone());
        Ok(())
    }

    /// Incrementally applies an updated geographic dataset: updates unchanged features while
    /// strictly preserving all `manual_overrides` and reporting `(updated, preserved_overrides)` (§29, Test I)!
    pub fn apply_incremental_dataset_update(
        &mut self,
        incoming: Vec<WorldFeatureRecord>,
    ) -> (usize, usize) {
        let mut updated = 0usize;
        let mut preserved = 0usize;
        for rec in incoming {
            if let Some(ov) = self.manual_overrides.get(&rec.stable_id) {
                self.features.insert(rec.stable_id.clone(), ov.clone());
                preserved += 1;
            } else {
                self.features.insert(rec.stable_id.clone(), rec);
                updated += 1;
            }
        }
        (updated, preserved)
    }
}
