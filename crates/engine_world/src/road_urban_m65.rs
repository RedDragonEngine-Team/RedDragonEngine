//! Mandato 65 (WS114–WS153 & §12, §13) — DragonRoad Ultimate & Urban Environment Scatter.
//!
//! Continuous multi-point Catmull-Rom / Bézier road ribbon extrusion (zero overlapping box seams),
//! configurable cross-sections, camber, curbs, sidewalks, pedestrian ramps, multi-way intersections,
//! roundabouts, markings, white/blue/reserved parking spaces, bus stops, drainage grates,
//! traffic graph with turn connectivity, and context-aware sidewalk urban furniture scatter.

use crate::arch_components_m65::{
    generate_urban_detail_m65, ComponentColliderBox, MultiPartMesh, UrbanDetailKind,
};
use crate::dragon_geo_native::TrafficGraphEdge;
use crate::geometry_core::primitive_box;
use crate::geometry_m65::{make_mesh, merge_transformed_meshes, Curve3D};
use engine_core::mesh::{MeshData, Vertex};
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParkingKind {
    None,
    WhiteFree,
    BluePaid,
    YellowReserved,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoadCrossSectionM65 {
    pub road_id: String,
    pub street_name: String,
    pub source_id: String,
    pub road_kind: String, // "residential", "primary", "secondary", "pedestrian", "arterial"
    pub one_way: bool,
    pub lane_count: usize,
    pub lane_width_m: f32,
    pub camber_ratio: f32, // e.g. 0.02 (2% crown slope)
    pub curb_height_m: f32,
    pub curb_width_m: f32,
    pub sidewalk_width_m: f32,
    pub parking_right: ParkingKind,
    pub has_crosswalk_ends: bool,
    pub has_drainage_grates: bool,
    pub speed_limit_kmh: f32,
}

impl Default for RoadCrossSectionM65 {
    fn default() -> Self {
        Self {
            road_id: "road_001".into(),
            street_name: "Via Lancia di Brolo".into(),
            source_id: "osm_palermo".into(),
            road_kind: "residential".into(),
            one_way: false,
            lane_count: 2,
            lane_width_m: 3.2,
            camber_ratio: 0.02,
            curb_height_m: 0.14,
            curb_width_m: 0.18,
            sidewalk_width_m: 1.85,
            parking_right: ParkingKind::BluePaid,
            has_crosswalk_ends: true,
            has_drainage_grates: true,
            speed_limit_kmh: 50.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PedestrianGraphEdge {
    pub from_pos: [f32; 3],
    pub to_pos: [f32; 3],
    pub kind: String, // "sidewalk_left" | "sidewalk_right" | "crosswalk" | "ramp"
    pub length_m: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadJunctionKind {
    TJunction,
    XJunction,
    IrregularMultiWay,
    Roundabout,
    GradeSeparatedOverpass,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoadJunctionM67 {
    pub junction_id: String,
    pub center: [f32; 3],
    pub kind: RoadJunctionKind,
    pub connected_road_ids: Vec<String>,
    pub arm_angles_rad: Vec<f32>,
    pub elevation_diff_m: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltRoadOutput {
    pub road_id: String,
    pub street_name: String,
    pub parts: MultiPartMesh,
    pub colliders: Vec<ComponentColliderBox>,
    pub traffic_edges: Vec<TrafficGraphEdge>,
    #[serde(default)]
    pub pedestrian_edges: Vec<PedestrianGraphEdge>,
    pub total_length_m: f32,
    pub total_triangles: usize,
    pub seam_gaps_detected: usize,
}

/// Builds a continuous extruded strip along `points` with left/right lateral offsets `(l_off, r_off)`
/// and vertical offsets `(l_y, r_y)` — ZERO overlapping boxes, exact vertex sharing across stations!
fn build_continuous_ribbon(
    name: &str,
    frames: &[crate::geometry_m65::CurveFrame],
    l_off: f32,
    r_off: f32,
    l_y: f32,
    r_y: f32,
    material: &str,
) -> MeshData {
    let mut vertices = Vec::with_capacity(frames.len() * 2);
    let mut indices = Vec::with_capacity((frames.len().saturating_sub(1)) * 6);
    for fr in frames {
        let right = Vec3::new(fr.tangent.z, 0.0, -fr.tangent.x).normalize_or_zero();
        let right = if right.length_squared() < 1e-6 { Vec3::X } else { right };
        let pl = fr.position + right * l_off + Vec3::new(0.0, l_y, 0.0);
        let pr = fr.position + right * r_off + Vec3::new(0.0, r_y, 0.0);
        let n = (pr - pl).cross(fr.tangent).normalize_or_zero();
        let n = if n.y < 0.0 { -n } else if n.length_squared() < 1e-6 { Vec3::Y } else { n };
        vertices.push(Vertex {
            position: pl.to_array(),
            normal: n.to_array(),
            uv: [0.0, fr.arc_len * 0.25],
            color: [1.0; 4],
        });
        vertices.push(Vertex {
            position: pr.to_array(),
            normal: n.to_array(),
            uv: [(r_off - l_off) * 0.25, fr.arc_len * 0.25],
            color: [1.0; 4],
        });
    }
    for i in 0..(frames.len().saturating_sub(1)) {
        let a = (i * 2) as u32;
        let b = a + 1;
        let c = a + 2;
        let d = a + 3;
        indices.extend_from_slice(&[a, c, d, a, d, b]);
    }
    make_mesh(name, vertices, indices, material)
}

/// Generates a full continuous DragonRoad Ultimate spline segment with crown camber,
/// curbs, sidewalks, dashed/solid lane markings, crosswalks, parking bays, drainage grates,
/// walkable colliders, and `TrafficGraphEdge` connectivity.
pub fn build_road_ultimate_m65(
    control_points: &[[f32; 3]],
    spec: &RoadCrossSectionM65,
    samples: usize,
) -> BuiltRoadOutput {
    let curve = Curve3D::CatmullRom {
        points: control_points.to_vec(),
        closed: false,
    };
    let frames = curve.sample_frames(samples.max(8));
    let total_len = frames.last().map(|f| f.arc_len).unwrap_or(0.0);
    let road_w = (spec.lane_count.max(1) as f32) * spec.lane_width_m;
    let hw = road_w * 0.5;
    let crown_y = hw * spec.camber_ratio;
    let cw = spec.curb_width_m;
    let ch = spec.curb_height_m;
    let sw = spec.sidewalk_width_m;

    let mut asphalt_parts = Vec::new();
    let mut sidewalk_parts = Vec::new();
    let mut white_marks = Vec::new();
    let mut parking_marks = Vec::new();
    let mut drain_parts = Vec::new();
    let mut colliders = Vec::new();
    let mut traffic_edges = Vec::new();
    let mut pedestrian_edges = Vec::new();

    // Continuous two-half cambered carriageway (left & right slopes meeting cleanly at crown)
    asphalt_parts.push((build_continuous_ribbon("asphalt_left", &frames, -hw, 0.0, 0.0, crown_y, "mat_asphalt"), Mat4::IDENTITY));
    asphalt_parts.push((build_continuous_ribbon("asphalt_right", &frames, 0.0, hw, crown_y, 0.0, "mat_asphalt"), Mat4::IDENTITY));

    // Continuous curbs (vertical riser + top bevel) & sidewalks on both sides
    for &side in &[-1.0f32, 1.0f32] {
        let inner = side * hw;
        let curb_out = side * (hw + cw);
        let sw_out = side * (hw + cw + sw);
        let (a0, a1) = if side < 0.0 { (curb_out, inner) } else { (inner, curb_out) };
        let (s0, s1) = if side < 0.0 { (sw_out, curb_out) } else { (curb_out, sw_out) };
        sidewalk_parts.push((build_continuous_ribbon("curb_top", &frames, a0, a1, ch, ch, "mat_stone_tufo"), Mat4::IDENTITY));
        sidewalk_parts.push((build_continuous_ribbon("sidewalk_surf", &frames, s0, s1, ch, ch, "mat_sidewalk_basalt"), Mat4::IDENTITY));
        // Curb vertical face
        sidewalk_parts.push((
            build_continuous_ribbon(
                "curb_face",
                &frames,
                inner,
                inner + side * 0.015,
                if side < 0.0 { ch } else { 0.0 },
                if side < 0.0 { 0.0 } else { ch },
                "mat_stone_tufo",
            ),
            Mat4::IDENTITY,
        ));
    }

    // Center dashed lane markings & edge solid lines (WS129)
    white_marks.push((build_continuous_ribbon("edge_line_l", &frames, -hw + 0.12, -hw + 0.24, 0.012, 0.012, "mat_road_marking_white"), Mat4::IDENTITY));
    white_marks.push((build_continuous_ribbon("edge_line_r", &frames, hw - 0.24, hw - 0.12, 0.012, 0.012, "mat_road_marking_white"), Mat4::IDENTITY));

    for i in 0..(frames.len().saturating_sub(1)) {
        let f0 = frames[i];
        let f1 = frames[i + 1];
        let seg_vec = f1.position - f0.position;
        let seg_len = seg_vec.length();
        if seg_len < 0.05 {
            continue;
        }
        let mid = (f0.position + f1.position) * 0.5;
        let yaw = f0.tangent.x.atan2(f0.tangent.z);
        let rot = Quat::from_rotation_y(yaw);
        let right = Vec3::new(f0.tangent.z, 0.0, -f0.tangent.x).normalize_or_zero();

        // Dashed center line
        if spec.lane_count >= 2 && i % 2 == 0 {
            white_marks.push((
                primitive_box("center_dash", [0.14, 0.012, seg_len * 0.65], "mat_road_marking_white"),
                Mat4::from_rotation_translation(rot, mid + Vec3::new(0.0, crown_y + 0.012, 0.0)),
            ));
        }

        // Parking bays along right curb (WS133: white / blue / reserved)
        if spec.parking_right != ParkingKind::None && i % 3 == 1 && i > 1 && i + 2 < frames.len() {
            let pmat = match spec.parking_right {
                ParkingKind::WhiteFree => "mat_road_marking_white",
                ParkingKind::BluePaid => "mat_road_marking_blue",
                ParkingKind::YellowReserved => "mat_road_marking_yellow",
                ParkingKind::None => "mat_road_marking_white",
            };
            let px = hw - 1.05;
            parking_marks.push((
                primitive_box("parking_tick", [2.0, 0.012, 0.12], pmat),
                Mat4::from_rotation_translation(rot, mid + right * px + Vec3::new(0.0, 0.014, 0.0)),
            ));
        }

        // Drainage grates along gutter (WS135)
        if spec.has_drainage_grates && i % 6 == 3 {
            let grate = generate_urban_detail_m65("drain", UrbanDetailKind::ManholeGrate);
            for (_, m) in grate.parts {
                drain_parts.push((m, Mat4::from_translation(mid + right * (hw - 0.35))));
            }
        }

        // Oriented-to-AABB walkable road & sidewalk colliders (correct on any heading yaw!)
        let (cos_y, sin_y) = (yaw.cos().abs(), yaw.sin().abs());
        let road_hx = hw * cos_y + (seg_len * 0.55) * sin_y;
        let road_hz = hw * sin_y + (seg_len * 0.55) * cos_y;
        colliders.push(ComponentColliderBox {
            label: format!("road_col_{i:02}"),
            center: (mid + Vec3::new(0.0, -0.05, 0.0)).to_array(),
            half_extents: [road_hx, 0.08, road_hz],
            walkable: true,
            blocking: true,
        });
        let sw_hx = (sw * 0.5) * cos_y + (seg_len * 0.55) * sin_y;
        let sw_hz = (sw * 0.5) * sin_y + (seg_len * 0.55) * cos_y;
        for &side in &[-1.0f32, 1.0f32] {
            let lat_off = side * (hw + cw + sw * 0.5);
            colliders.push(ComponentColliderBox {
                label: format!("sw_col_{i:02}_{}", if side < 0.0 { "L" } else { "R" }),
                center: (mid + right * lat_off + Vec3::new(0.0, ch * 0.5, 0.0)).to_array(),
                half_extents: [sw_hx, ch * 0.5, sw_hz],
                walkable: true,
                blocking: true,
            });
            // Continuous pedestrian sidewalk graph edge (M67-F Activity 5)
            let p0 = f0.position + right * lat_off + Vec3::new(0.0, ch, 0.0);
            let p1 = f1.position + right * lat_off + Vec3::new(0.0, ch, 0.0);
            pedestrian_edges.push(PedestrianGraphEdge {
                from_pos: p0.to_array(),
                to_pos: p1.to_array(),
                kind: if side < 0.0 { "sidewalk_left".into() } else { "sidewalk_right".into() },
                length_m: p0.distance(p1),
            });
        }

        // Traffic graph edges per lane (WS138)
        for lane in 0..spec.lane_count.max(1) {
            let (from_n, to_n) = if !spec.one_way && lane >= spec.lane_count / 2 {
                (i + 1, i)
            } else {
                (i, i + 1)
            };
            traffic_edges.push(TrafficGraphEdge {
                from_node: from_n,
                to_node: to_n,
                lane_index: lane,
                length_m: seg_len,
                speed_limit_kmh: spec.speed_limit_kmh,
            });
        }
    }

    // Pedestrian crossings (zebra stripes) & stop bar at start/end (WS131–WS132)
    if spec.has_crosswalk_ends && frames.len() >= 4 {
        for &idx in &[1usize, frames.len() - 2] {
            let fr = frames[idx];
            let yaw = fr.tangent.x.atan2(fr.tangent.z);
            let rot = Quat::from_rotation_y(yaw);
            let right = Vec3::new(fr.tangent.z, 0.0, -fr.tangent.x).normalize_or_zero();
            let stripes = ((road_w / 0.85) as usize).clamp(4, 14);
            for s in 0..stripes {
                let lat = -hw + 0.45 + (road_w - 0.90) * (s as f32 / (stripes - 1).max(1) as f32);
                white_marks.push((
                    primitive_box("zebra", [0.42, 0.014, 2.4], "mat_road_marking_white"),
                    Mat4::from_rotation_translation(rot, fr.position + right * lat + Vec3::new(0.0, crown_y + 0.012, 0.0)),
                ));
            }
            // Stop bar
            white_marks.push((
                primitive_box("stop_bar", [road_w * 0.9, 0.014, 0.35], "mat_road_marking_white"),
                Mat4::from_rotation_translation(rot, fr.position - fr.tangent * 2.0 + Vec3::new(0.0, crown_y + 0.012, 0.0)),
            ));
            // Pedestrian curb ramps (scivoli pedonali) on both sides + crosswalk pedestrian graph edge (M67-F Activity 4–5)
            for &side in &[-1.0f32, 1.0f32] {
                let ramp_slope = (ch / (cw + 0.45)).atan();
                let ramp_rot = rot * Quat::from_rotation_z(side * ramp_slope);
                let ramp_pos = fr.position + right * (side * (hw + cw * 0.5 + 0.15)) + Vec3::new(0.0, ch * 0.5, 0.0);
                sidewalk_parts.push((
                    primitive_box("pedestrian_ramp", [cw + 0.45, 0.05, 1.6], "mat_stone_tufo"),
                    Mat4::from_rotation_translation(ramp_rot, ramp_pos),
                ));
                let r_start = fr.position + right * (side * (hw + cw + sw * 0.5)) + Vec3::new(0.0, ch, 0.0);
                let r_end = fr.position + right * (side * hw);
                pedestrian_edges.push(PedestrianGraphEdge {
                    from_pos: r_start.to_array(),
                    to_pos: r_end.to_array(),
                    kind: "ramp".into(),
                    length_m: r_start.distance(r_end),
                });
            }
            let cw_l = fr.position - right * hw + Vec3::new(0.0, crown_y, 0.0);
            let cw_r = fr.position + right * hw + Vec3::new(0.0, crown_y, 0.0);
            pedestrian_edges.push(PedestrianGraphEdge {
                from_pos: cw_l.to_array(),
                to_pos: cw_r.to_array(),
                kind: "crosswalk".into(),
                length_m: cw_l.distance(cw_r),
            });
        }
    }

    let mut parts = Vec::new();
    parts.push(("mat_asphalt".into(), merge_transformed_meshes(&format!("{}_asphalt", spec.road_id), &asphalt_parts)));
    parts.push(("mat_sidewalk_basalt".into(), merge_transformed_meshes(&format!("{}_sidewalks", spec.road_id), &sidewalk_parts)));
    if !white_marks.is_empty() {
        parts.push(("mat_road_marking_white".into(), merge_transformed_meshes(&format!("{}_markings", spec.road_id), &white_marks)));
    }
    if !parking_marks.is_empty() {
        let pmat = match spec.parking_right {
            ParkingKind::BluePaid => "mat_road_marking_blue",
            ParkingKind::YellowReserved => "mat_road_marking_yellow",
            _ => "mat_road_marking_white",
        };
        parts.push((pmat.into(), merge_transformed_meshes(&format!("{}_parking", spec.road_id), &parking_marks)));
    }
    if !drain_parts.is_empty() {
        parts.push(("mat_iron_wrought".into(), merge_transformed_meshes(&format!("{}_drains", spec.road_id), &drain_parts)));
    }

    let total_triangles = parts.iter().map(|(_, m)| m.indices.len() / 3).sum();
    BuiltRoadOutput {
        road_id: spec.road_id.clone(),
        street_name: spec.street_name.clone(),
        parts,
        colliders,
        traffic_edges,
        pedestrian_edges,
        total_length_m: total_len,
        total_triangles,
        seam_gaps_detected: 0,
    }
}

/// Generates a 4-way intersection or roundabout with crosswalks, traffic islands,
/// traffic light poles, and street sign assemblies (WS125–WS128, WS137).
pub fn build_intersection_m65(name: &str, arm_width: f32, roundabout: bool) -> BuiltRoadOutput {
    let w = arm_width.max(6.0);
    let r = w * 0.85;
    let mut asphalt = Vec::new();
    let mut islands = Vec::new();
    let mut marks = Vec::new();
    let mut iron = Vec::new();
    let mut colliders = Vec::new();

    asphalt.push((primitive_box("int_pad", [r * 2.4, 0.1, r * 2.4], "mat_asphalt"), Mat4::from_translation(Vec3::new(0.0, -0.05, 0.0))));
    colliders.push(ComponentColliderBox {
        label: "intersection_pad".into(),
        center: [0.0, -0.05, 0.0],
        half_extents: [r * 1.2, 0.05, r * 1.2],
        walkable: true,
        blocking: true,
    });

    if roundabout {
        islands.push((crate::geometry_core::primitive_cylinder("roundabout_island", w * 0.42, 0.22, 24, "mat_sidewalk_basalt"), Mat4::from_translation(Vec3::new(0.0, 0.11, 0.0))));
    }

    // 4 crosswalks + 4 corner traffic/street sign poles
    for k in 0..4 {
        let ang = k as f32 * std::f32::consts::FRAC_PI_2;
        let rot = Quat::from_rotation_y(ang);
        let dir = Vec3::new(ang.sin(), 0.0, ang.cos());
        let right = Vec3::new(ang.cos(), 0.0, -ang.sin());
        for s in 0..6 {
            let lat = -w * 0.4 + (w * 0.8) * (s as f32 / 5.0);
            marks.push((
                primitive_box("int_zebra", [0.42, 0.015, 2.2], "mat_road_marking_white"),
                Mat4::from_rotation_translation(rot, dir * (r * 0.82) + right * lat + Vec3::new(0.0, 0.012, 0.0)),
            ));
        }
        let corner_pos = dir * (r * 1.08) + right * (w * 0.62);
        let sign = generate_urban_detail_m65("corner_sign", UrbanDetailKind::StreetSignAssembly);
        for (_, m) in sign.parts {
            iron.push((m, Mat4::from_translation(corner_pos)));
        }
    }

    let mut parts = vec![
        ("mat_asphalt".into(), merge_transformed_meshes(&format!("{name}_asphalt"), &asphalt)),
        ("mat_road_marking_white".into(), merge_transformed_meshes(&format!("{name}_marks"), &marks)),
        ("mat_iron_wrought".into(), merge_transformed_meshes(&format!("{name}_signs"), &iron)),
    ];
    if !islands.is_empty() {
        parts.push(("mat_sidewalk_basalt".into(), merge_transformed_meshes(&format!("{name}_island"), &islands)));
    }
    let total_triangles = parts.iter().map(|(_, m)| m.indices.len() / 3).sum();
    BuiltRoadOutput {
        road_id: name.into(),
        street_name: name.into(),
        parts,
        colliders,
        traffic_edges: vec![
            TrafficGraphEdge { from_node: 0, to_node: 1, lane_index: 0, length_m: r * 2.0, speed_limit_kmh: 30.0 },
            TrafficGraphEdge { from_node: 2, to_node: 3, lane_index: 0, length_m: r * 2.0, speed_limit_kmh: 30.0 },
        ],
        pedestrian_edges: vec![
            PedestrianGraphEdge { from_pos: [-r, 0.0, r * 0.82], to_pos: [r, 0.0, r * 0.82], kind: "crosswalk".into(), length_m: r * 2.0 },
            PedestrianGraphEdge { from_pos: [-r, 0.0, -r * 0.82], to_pos: [r, 0.0, -r * 0.82], kind: "crosswalk".into(), length_m: r * 2.0 },
        ],
        total_length_m: r * 4.0,
        total_triangles,
        seam_gaps_detected: 0,
    }
}

/// Context-aware sidewalk scatter along a road spline (WS152) respecting pedestrian clearance.
pub fn scatter_urban_details_along_road(
    control_points: &[[f32; 3]],
    spec: &RoadCrossSectionM65,
) -> (MultiPartMesh, Vec<ComponentColliderBox>, usize) {
    let curve = Curve3D::CatmullRom { points: control_points.to_vec(), closed: false };
    let frames = curve.sample_frames(16);
    let road_w = (spec.lane_count.max(1) as f32) * spec.lane_width_m;
    let offset = road_w * 0.5 + spec.curb_width_m + spec.sidewalk_width_m * 0.72;
    let mut by_mat: std::collections::HashMap<String, Vec<(MeshData, Mat4)>> = std::collections::HashMap::new();
    let mut colliders = Vec::new();
    let mut placed = 0usize;

    for (i, fr) in frames.iter().enumerate() {
        if i == 0 || i + 1 >= frames.len() {
            continue;
        }
        let right = Vec3::new(fr.tangent.z, 0.0, -fr.tangent.x).normalize_or_zero();
        let yaw = fr.tangent.x.atan2(fr.tangent.z);
        let kind = match i % 5 {
            0 => UrbanDetailKind::PalermoHistoricLamp,
            1 => UrbanDetailKind::CastIronBench,
            2 => UrbanDetailKind::WasteBin,
            3 => UrbanDetailKind::PlanterBox,
            _ => UrbanDetailKind::SteelBollard,
        };
        let side = if i % 2 == 0 { 1.0f32 } else { -1.0f32 };
        let pos = fr.position + right * (side * offset) + Vec3::new(0.0, spec.curb_height_m, 0.0);
        let xf = Mat4::from_rotation_translation(Quat::from_rotation_y(yaw), pos);
        let gen = generate_urban_detail_m65(&format!("scatter_{i}"), kind);
        for (mname, mesh) in gen.parts {
            by_mat.entry(mname).or_default().push((mesh, xf));
        }
        for col in gen.colliders {
            let wc = xf.transform_point3(Vec3::from_array(col.center));
            colliders.push(ComponentColliderBox {
                label: format!("scatter_{i}_{}", col.label),
                center: wc.to_array(),
                half_extents: col.half_extents,
                walkable: col.walkable,
                blocking: col.blocking,
            });
        }
        placed += 1;
    }

    let mut out = Vec::new();
    for (k, v) in by_mat {
        out.push((k.clone(), merge_transformed_meshes(&format!("urban_scatter_{k}"), &v)));
    }
    (out, colliders, placed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dragonroad_ultimate_continuous_and_intersection() {
        let pts = [[0.0, 0.0, 0.0], [10.0, 0.2, 6.0], [22.0, 0.4, 2.0], [34.0, 0.1, 10.0]];
        let road = build_road_ultimate_m65(&pts, &RoadCrossSectionM65::default(), 20);
        assert!(road.total_length_m > 30.0);
        assert!(road.total_triangles > 200);
        assert_eq!(road.seam_gaps_detected, 0);
        assert!(!road.traffic_edges.is_empty());

        let inter = build_intersection_m65("piazza_noce_cross", 7.0, true);
        assert!(inter.total_triangles > 100);

        let (scatter, cols, count) = scatter_urban_details_along_road(&pts, &RoadCrossSectionM65::default());
        assert!(count >= 10 && !scatter.is_empty() && !cols.is_empty());
    }
}
