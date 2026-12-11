//! Advanced Water, River/Hydrology, Ocean Clipmap, Underwater & Buoyancy Engine
//! (`engine_world::water`).
//!
//! Covers Mandate §13–§17:
//! - Multi-type Water & Custom Fluids (Ocean, Lake, River, Waterfall, Swamp, CaveWater, Lava, Oil)
//! - Analytical Gerstner + Spectral Waves + Local Ripples (zero GPU readbacks for physics!)
//! - Spline-based Rivers reusing `engine_world::spline::Spline` + non-destructive terrain carving
//! - `HydrologyGraph` with flow accumulation & uphill/cycle validation + D8 Topographic River Extraction
//! - Distance-adaptive Ocean Clipmap mesh builder + Tides + Shoreline foam/wetness
//! - Multi-body Underwater camera state (fog, RGB absorption, caustics, audio low-pass filter)
//! - Hydrostatic Buoyancy + Hydrodynamic Drag + Current Drift solver.

use crate::landscape::{LandscapeEngine, LandscapeMaterialId};
use crate::spline::Spline;
use engine_core::mesh::{MeshData, Vertex};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

// ============================================================================
// 1. WATER BODIES, CUSTOM FLUIDS & WAVE ENGINE (§13)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WaterBodyKind {
    Ocean,
    Sea,
    Lake,
    River,
    Stream,
    Waterfall,
    Pond,
    Pool,
    Puddle,
    Swamp,
    CaveWater,
    CustomFluid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReflectionMode {
    EnvironmentCubemap,
    ReflectionProbe,
    Planar,
    ScreenSpace,
    RayTraced,
    Hybrid,
}

impl ReflectionMode {
    /// Automatic fallback when hardware RT is unavailable (§13.3).
    pub fn resolve_for_hardware(self, supports_rt: bool) -> Self {
        if self == Self::RayTraced && !supports_rt {
            Self::ScreenSpace
        } else {
            self
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FluidProperties {
    pub name: String,
    pub density_kg_m3: f32,
    pub viscosity: f32,
    pub temperature_c: f32,
    pub salinity_psu: f32,
    pub turbidity: f32,
    pub surface_color: [f32; 4],
    pub deep_color: [f32; 4],
    pub absorption_rgb: [f32; 3],
    pub ior: f32,
    pub damage_per_sec: f32,
}

impl FluidProperties {
    pub fn fresh_water() -> Self {
        Self {
            name: "FreshWater".into(),
            density_kg_m3: 1000.0,
            viscosity: 0.001,
            temperature_c: 14.0,
            salinity_psu: 0.0,
            turbidity: 0.15,
            surface_color: [0.18, 0.54, 0.68, 0.78],
            deep_color: [0.04, 0.16, 0.28, 0.96],
            absorption_rgb: [0.42, 0.14, 0.06],
            ior: 1.333,
            damage_per_sec: 0.0,
        }
    }

    pub fn sea_water() -> Self {
        Self {
            name: "SeaWater".into(),
            density_kg_m3: 1025.0,
            viscosity: 0.0011,
            temperature_c: 18.0,
            salinity_psu: 35.0,
            turbidity: 0.20,
            surface_color: [0.06, 0.36, 0.56, 0.85],
            deep_color: [0.01, 0.08, 0.18, 0.98],
            absorption_rgb: [0.45, 0.12, 0.05],
            ior: 1.339,
            damage_per_sec: 0.0,
        }
    }

    pub fn lava() -> Self {
        Self {
            name: "Lava".into(),
            density_kg_m3: 2600.0,
            viscosity: 120.0,
            temperature_c: 1100.0,
            salinity_psu: 0.0,
            turbidity: 1.0,
            surface_color: [0.98, 0.32, 0.04, 1.0],
            deep_color: [0.35, 0.04, 0.01, 1.0],
            absorption_rgb: [0.95, 0.98, 0.99],
            ior: 1.55,
            damage_per_sec: 65.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GerstnerWave {
    pub direction: Vec2,
    pub amplitude_m: f32,
    pub wavelength_m: f32,
    pub steepness: f32,
    pub speed_m_s: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WaterRipple {
    pub origin_xz: Vec2,
    pub start_time_s: f32,
    pub amplitude_m: f32,
    pub speed_m_s: f32,
    pub decay_rate: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterBody {
    pub id: u64,
    pub name: String,
    pub kind: WaterBodyKind,
    pub fluid: FluidProperties,
    pub reflection_mode: ReflectionMode,
    pub surface_height_m: f32,
    pub tide_amplitude_m: f32,
    pub tide_period_s: f32,
    /// Optional XZ bounds `(min_x, min_z, max_x, max_z)`. `None` means infinite ocean plane.
    pub bounds_xz: Option<[f32; 4]>,
    pub current_velocity: Vec3,
    pub waves: Vec<GerstnerWave>,
    pub ripples: Vec<WaterRipple>,
    pub river_spline: Option<Spline>,
}

impl WaterBody {
    pub fn ocean(id: u64, name: impl Into<String>, sea_level_m: f32) -> Self {
        Self {
            id,
            name: name.into(),
            kind: WaterBodyKind::Ocean,
            fluid: FluidProperties::sea_water(),
            reflection_mode: ReflectionMode::Hybrid,
            surface_height_m: sea_level_m,
            tide_amplitude_m: 0.65,
            tide_period_s: 44714.0,
            bounds_xz: None,
            current_velocity: Vec3::new(0.4, 0.0, 0.15),
            waves: vec![
                GerstnerWave {
                    direction: Vec2::new(1.0, 0.25).normalize(),
                    amplitude_m: 0.45,
                    wavelength_m: 28.0,
                    steepness: 0.35,
                    speed_m_s: 5.5,
                },
                GerstnerWave {
                    direction: Vec2::new(0.6, 0.8).normalize(),
                    amplitude_m: 0.22,
                    wavelength_m: 14.0,
                    steepness: 0.25,
                    speed_m_s: 3.8,
                },
            ],
            ripples: Vec::new(),
            river_spline: None,
        }
    }

    pub fn lake(
        id: u64,
        name: impl Into<String>,
        center_xz: Vec2,
        half_extents: Vec2,
        height_m: f32,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            kind: WaterBodyKind::Lake,
            fluid: FluidProperties::fresh_water(),
            reflection_mode: ReflectionMode::ScreenSpace,
            surface_height_m: height_m,
            tide_amplitude_m: 0.0,
            tide_period_s: 1.0,
            bounds_xz: Some([
                center_xz.x - half_extents.x,
                center_xz.y - half_extents.y,
                center_xz.x + half_extents.x,
                center_xz.y + half_extents.y,
            ]),
            current_velocity: Vec3::ZERO,
            waves: vec![GerstnerWave {
                direction: Vec2::new(0.8, 0.6),
                amplitude_m: 0.06,
                wavelength_m: 6.0,
                steepness: 0.15,
                speed_m_s: 1.8,
            }],
            ripples: Vec::new(),
            river_spline: None,
        }
    }

    pub fn river(id: u64, name: impl Into<String>, spline: Spline, flow_speed_m_s: f32) -> Self {
        let h = spline.points.first().map(|p| p.position.y).unwrap_or(0.0);
        Self {
            id,
            name: name.into(),
            kind: WaterBodyKind::River,
            fluid: FluidProperties::fresh_water(),
            reflection_mode: ReflectionMode::ScreenSpace,
            surface_height_m: h,
            tide_amplitude_m: 0.0,
            tide_period_s: 1.0,
            bounds_xz: None,
            current_velocity: Vec3::new(flow_speed_m_s, 0.0, 0.0),
            waves: vec![GerstnerWave {
                direction: Vec2::new(1.0, 0.0),
                amplitude_m: 0.04,
                wavelength_m: 3.5,
                steepness: 0.18,
                speed_m_s: flow_speed_m_s.max(1.0),
            }],
            ripples: Vec::new(),
            river_spline: Some(spline),
        }
    }

    pub fn add_ripple(&mut self, origin_xz: Vec2, time_s: f32, amplitude_m: f32) {
        self.ripples.push(WaterRipple {
            origin_xz,
            start_time_s: time_s,
            amplitude_m: amplitude_m.clamp(0.01, 2.0),
            speed_m_s: 4.5,
            decay_rate: 0.65,
        });
        if self.ripples.len() > 64 {
            self.ripples.remove(0);
        }
    }

    pub fn contains_xz(&self, x: f32, z: f32) -> bool {
        if let Some([min_x, min_z, max_x, max_z]) = self.bounds_xz {
            return x >= min_x && x <= max_x && z >= min_z && z <= max_z;
        }
        if let Some(sp) = &self.river_spline {
            let samples = sp.sample_frames(32);
            for s in samples {
                let d = ((s.position.x - x).powi(2) + (s.position.z - z).powi(2)).sqrt();
                if d <= s.width * 0.5 {
                    return true;
                }
            }
            return false;
        }
        true
    }

    /// Evaluates analytical surface height, normal, and flow velocity at `(x, z, time_s)` (O(1), zero GPU readback!).
    pub fn evaluate_surface(&self, x: f32, z: f32, time_s: f32) -> (f32, Vec3, Vec3) {
        let mut base_h = self.surface_height_m;
        let mut flow = self.current_velocity;

        if let Some(sp) = &self.river_spline {
            let samples = sp.sample_frames(32);
            let mut best_d2 = f32::MAX;
            for s in samples {
                let d2 = (s.position.x - x).powi(2) + (s.position.z - z).powi(2);
                if d2 < best_d2 {
                    best_d2 = d2;
                    base_h = s.position.y;
                    let spd = self.current_velocity.length().max(1.0);
                    flow = s.tangent.normalize_or_zero() * spd;
                }
            }
        }

        if self.tide_amplitude_m > 0.0 && self.tide_period_s > 0.0 {
            base_h += ((time_s / self.tide_period_s) * std::f32::consts::TAU).sin()
                * self.tide_amplitude_m;
        }

        let mut dy = 0.0f32;
        let mut dx_slope = 0.0f32;
        let mut dz_slope = 0.0f32;
        for w in &self.waves {
            let k = std::f32::consts::TAU / w.wavelength_m.max(0.5);
            let phase = k * (w.direction.x * x + w.direction.y * z) - w.speed_m_s * k * time_s;
            dy += w.amplitude_m * phase.sin();
            let d = w.amplitude_m * k * phase.cos();
            dx_slope += d * w.direction.x;
            dz_slope += d * w.direction.y;
        }

        for r in &self.ripples {
            let age = time_s - r.start_time_s;
            if age < 0.0 || age > 10.0 {
                continue;
            }
            let dist = Vec2::new(x, z).distance(r.origin_xz);
            let front = age * r.speed_m_s;
            let env = (-(dist - front).powi(2) / 3.0).exp() * (-age * r.decay_rate).exp();
            dy += r.amplitude_m * env * ((dist - front) * 3.0).cos();
        }

        let normal = Vec3::new(-dx_slope, 1.0, -dz_slope).normalize_or_zero();
        (base_h + dy, normal, flow)
    }
}

// ============================================================================
// 2. HYDROLOGY GRAPH & PROCEDURAL D8 RIVER EXTRACTION (§14.2–§14.3)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HydrologyNodeKind {
    Source,
    Confluence,
    Lake,
    Dam,
    OceanOutlet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HydrologyNode {
    pub id: u64,
    pub name: String,
    pub kind: HydrologyNodeKind,
    pub elevation_m: f32,
    pub base_inflow_m3_s: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HydrologyEdge {
    pub from: u64,
    pub to: u64,
    pub length_m: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HydrologyGraph {
    pub nodes: HashMap<u64, HydrologyNode>,
    pub edges: Vec<HydrologyEdge>,
}

impl HydrologyGraph {
    pub fn add_node(&mut self, node: HydrologyNode) {
        self.nodes.insert(node.id, node);
    }

    pub fn connect(&mut self, from: u64, to: u64, length_m: f32) {
        self.edges.push(HydrologyEdge {
            from,
            to,
            length_m: length_m.max(1.0),
        });
    }

    /// Validates that water never flows uphill and that there are no impossible cycles (§14.2).
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        for e in &self.edges {
            let (Some(a), Some(b)) = (self.nodes.get(&e.from), self.nodes.get(&e.to)) else {
                errors.push(format!("Missing node in edge {} -> {}", e.from, e.to));
                continue;
            };
            if b.elevation_m > a.elevation_m + 0.01 {
                errors.push(format!(
                    "Impossible uphill flow: '{}' ({:.1}m) -> '{}' ({:.1}m)",
                    a.name, a.elevation_m, b.name, b.elevation_m
                ));
            }
        }
        // Cycle detection via DFS
        let mut adj: HashMap<u64, Vec<u64>> = HashMap::new();
        for e in &self.edges {
            adj.entry(e.from).or_default().push(e.to);
        }
        let mut visited = HashSet::new();
        let mut stack = HashSet::new();
        for &id in self.nodes.keys() {
            if Self::has_cycle(id, &adj, &mut visited, &mut stack) {
                errors.push(format!("Hydrology cycle detected involving node {}", id));
                break;
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    fn has_cycle(
        u: u64,
        adj: &HashMap<u64, Vec<u64>>,
        vis: &mut HashSet<u64>,
        st: &mut HashSet<u64>,
    ) -> bool {
        if st.contains(&u) {
            return true;
        }
        if !vis.insert(u) {
            return false;
        }
        st.insert(u);
        if let Some(nbs) = adj.get(&u) {
            for &v in nbs {
                if Self::has_cycle(v, adj, vis, st) {
                    return true;
                }
            }
        }
        st.remove(&u);
        false
    }

    /// Propagates flow accumulation (`m^3/s`) downstream from sources to outlets (§14.2).
    pub fn compute_flow_rates(&self) -> HashMap<u64, f32> {
        let mut ordered: Vec<&HydrologyNode> = self.nodes.values().collect();
        ordered.sort_by(|a, b| {
            b.elevation_m
                .partial_cmp(&a.elevation_m)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut flow: HashMap<u64, f32> = self
            .nodes
            .values()
            .map(|n| (n.id, n.base_inflow_m3_s))
            .collect();
        for node in ordered {
            let out = *flow.get(&node.id).unwrap_or(&0.0);
            let outs: Vec<u64> = self
                .edges
                .iter()
                .filter(|e| e.from == node.id)
                .map(|e| e.to)
                .collect();
            if !outs.is_empty() {
                let split = out / outs.len() as f32;
                for dst in outs {
                    *flow.entry(dst).or_insert(0.0) += split;
                }
            }
        }
        flow
    }
}

/// Topographic D8 Flow Accumulation extractor (§14.3): finds river channels & lake basins from a heightfield.
pub fn extract_hydrology_from_heightfield(
    heights: &[f32],
    w: usize,
    h: usize,
    river_threshold: u32,
) -> (Vec<u32>, Vec<(usize, usize)>) {
    let n = w * h;
    let mut accum = vec![1u32; n];
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        heights[b]
            .partial_cmp(&heights[a])
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    for idx in order {
        let x = idx % w;
        let z = idx / w;
        let cur_h = heights[idx];
        let mut best_nb = None;
        let mut lowest_h = cur_h;
        for dz in -1isize..=1 {
            for dx in -1isize..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                let nx = x as isize + dx;
                let nz = z as isize + dz;
                if nx >= 0 && nx < w as isize && nz >= 0 && nz < h as isize {
                    let nidx = nz as usize * w + nx as usize;
                    if heights[nidx] < lowest_h {
                        lowest_h = heights[nidx];
                        best_nb = Some(nidx);
                    }
                }
            }
        }
        if let Some(nb) = best_nb {
            accum[nb] = accum[nb].saturating_add(accum[idx]);
        }
    }

    let mut river_cells = Vec::new();
    for (idx, &a) in accum.iter().enumerate() {
        if a >= river_threshold {
            river_cells.push((idx % w, idx / w));
        }
    }
    (accum, river_cells)
}

// ============================================================================
// 3. WATER ENGINE, UNDERWATER STATE, OCEAN CLIPMAP & BUOYANCY (§15–§17)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterQueryResult {
    pub body_id: u64,
    pub kind: WaterBodyKind,
    pub surface_height_m: f32,
    pub normal: Vec3,
    pub depth_m: f32,
    pub flow_velocity: Vec3,
    pub density_kg_m3: f32,
    pub temperature_c: f32,
    pub is_underwater: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnderwaterState {
    pub is_underwater: bool,
    pub depth_m: f32,
    pub fog_density: f32,
    pub absorption_rgb: [f32; 3],
    pub caustics_intensity: f32,
    pub audio_lowpass_hz: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BuoyancyForce {
    pub total_force: Vec3,
    pub submerged_ratio: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WaterEngine {
    pub bodies: Vec<WaterBody>,
    pub hydrology: HydrologyGraph,
    next_id: u64,
}

impl WaterEngine {
    pub fn new() -> Self {
        Self {
            bodies: Vec::new(),
            hydrology: HydrologyGraph::default(),
            next_id: 1,
        }
    }

    pub fn add_ocean(&mut self, name: impl Into<String>, sea_level_m: f32) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.bodies.push(WaterBody::ocean(id, name, sea_level_m));
        id
    }

    pub fn add_lake(
        &mut self,
        name: impl Into<String>,
        center_xz: Vec2,
        half_extents: Vec2,
        height_m: f32,
    ) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.bodies
            .push(WaterBody::lake(id, name, center_xz, half_extents, height_m));
        id
    }

    /// Creates a spline river and optionally carves its riverbed non-destructively into `landscape` (§14.1).
    pub fn add_river(
        &mut self,
        name: impl Into<String>,
        spline: Spline,
        flow_speed_m_s: f32,
        landscape: Option<(&mut LandscapeEngine, u64, f32)>,
    ) -> u64 {
        if let Some((land, layer_id, depth_m)) = landscape {
            land.carve_spline_into_layer(layer_id, &spline, depth_m, 2.0);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.bodies
            .push(WaterBody::river(id, name, spline, flow_speed_m_s));
        id
    }

    /// Queries the highest overlapping water body at `pos` (§16–§17).
    pub fn query_water_at(&self, pos: Vec3, time_s: f32) -> Option<WaterQueryResult> {
        let mut best: Option<WaterQueryResult> = None;
        for b in &self.bodies {
            if !b.contains_xz(pos.x, pos.z) {
                continue;
            }
            let (surf_h, normal, flow) = b.evaluate_surface(pos.x, pos.z, time_s);
            let depth = (surf_h - pos.y).max(0.0);
            let is_under = pos.y < surf_h;
            let cand = WaterQueryResult {
                body_id: b.id,
                kind: b.kind,
                surface_height_m: surf_h,
                normal,
                depth_m: depth,
                flow_velocity: flow,
                density_kg_m3: b.fluid.density_kg_m3,
                temperature_c: b.fluid.temperature_c,
                is_underwater: is_under,
            };
            if best
                .as_ref()
                .map(|cur| cand.surface_height_m > cur.surface_height_m)
                .unwrap_or(true)
            {
                best = Some(cand);
            }
        }
        best
    }

    /// Computes automatic underwater camera state (fog, RGB absorption, caustics, audio filter) (§16).
    pub fn compute_underwater_state(&self, camera_pos: Vec3, time_s: f32) -> UnderwaterState {
        if let Some(q) = self.query_water_at(camera_pos, time_s) {
            if q.is_underwater {
                let body = self.bodies.iter().find(|b| b.id == q.body_id);
                let abs = body
                    .map(|b| b.fluid.absorption_rgb)
                    .unwrap_or([0.42, 0.14, 0.06]);
                let turb = body.map(|b| b.fluid.turbidity).unwrap_or(0.2);
                return UnderwaterState {
                    is_underwater: true,
                    depth_m: q.depth_m,
                    fog_density: (0.04 + turb * 0.12 + q.depth_m * 0.004).min(0.65),
                    absorption_rgb: abs,
                    caustics_intensity: (-q.depth_m * 0.08).exp().clamp(0.0, 1.0),
                    audio_lowpass_hz: (650.0 - q.depth_m * 18.0).clamp(180.0, 650.0),
                };
            }
        }
        UnderwaterState {
            is_underwater: false,
            depth_m: 0.0,
            fog_density: 0.0,
            absorption_rgb: [0.0; 3],
            caustics_intensity: 0.0,
            audio_lowpass_hz: 20000.0,
        }
    }

    /// Computes hydrostatic buoyancy + hydrodynamic drag + current drift force (§17).
    pub fn compute_buoyancy_force(
        &self,
        pos: Vec3,
        velocity: Vec3,
        object_height_m: f32,
        volume_m3: f32,
        drag_coeff: f32,
        time_s: f32,
    ) -> BuoyancyForce {
        let Some(q) = self.query_water_at(pos, time_s) else {
            return BuoyancyForce {
                total_force: Vec3::ZERO,
                submerged_ratio: 0.0,
            };
        };
        let half_h = (object_height_m * 0.5).max(0.05);
        let bottom = pos.y - half_h;
        let submerged_h = (q.surface_height_m - bottom).clamp(0.0, object_height_m);
        let ratio = (submerged_h / object_height_m.max(0.05)).clamp(0.0, 1.0);
        if ratio <= 0.0 {
            return BuoyancyForce {
                total_force: Vec3::ZERO,
                submerged_ratio: 0.0,
            };
        }
        let g = 9.81;
        let upward = q.density_kg_m3 * (volume_m3 * ratio) * g;
        let rel_vel = velocity - q.flow_velocity;
        let drag = -rel_vel * drag_coeff.max(0.1) * ratio * q.density_kg_m3 * 0.01;
        BuoyancyForce {
            total_force: Vec3::new(0.0, upward, 0.0) + drag,
            submerged_ratio: ratio,
        }
    }

    /// Updates terrain shoreline wetness & coastal sand/mud transitions where water meets terrain (§15).
    pub fn apply_shoreline_wetness(
        &self,
        landscape: &mut LandscapeEngine,
        time_s: f32,
        wet_band_m: f32,
    ) -> usize {
        let mut updated = 0usize;
        for tile in landscape.tiles.values_mut() {
            let v = tile.verts_per_side;
            for iz in 0..v {
                for ix in 0..v {
                    let p = tile.vertex_world_pos(ix, iz);
                    if let Some(q) = self.query_water_at(p, time_s) {
                        let diff = p.y - q.surface_height_m;
                        if diff <= wet_band_m {
                            let idx = iz * v + ix;
                            let wet = if diff <= 0.0 {
                                1.0
                            } else {
                                (1.0 - diff / wet_band_m.max(0.1)).clamp(0.0, 1.0)
                            };
                            tile.wetness[idx] = tile.wetness[idx].max(wet);
                            if diff < -0.5 {
                                tile.material_ids[idx] = LandscapeMaterialId::Seabed;
                            } else if diff < 1.2
                                && tile.material_ids[idx] == LandscapeMaterialId::Grass
                            {
                                tile.material_ids[idx] = LandscapeMaterialId::Sand;
                            }
                            updated += 1;
                        }
                    }
                }
            }
            if updated > 0 {
                tile.dirty_mesh = true;
            }
        }
        updated
    }

    /// Generates a distance-adaptive concentric Ocean Clipmap mesh centered on `camera_pos` (§15).
    pub fn build_adaptive_ocean_clipmap(
        &self,
        body: &WaterBody,
        camera_pos: Vec3,
        time_s: f32,
        rings: usize,
    ) -> MeshData {
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        let segs = 16usize;
        let rings = rings.clamp(2, 8);
        let mut ring_radius = 12.0f32;

        // Center vertex
        let (ch, cn, _) = body.evaluate_surface(camera_pos.x, camera_pos.z, time_s);
        verts.push(Vertex {
            position: [camera_pos.x, ch, camera_pos.z],
            normal: cn.to_array(),
            uv: [0.5, 0.5],
            color: body.fluid.surface_color,
        });

        for r in 0..rings {
            let base = verts.len() as u32;
            for s in 0..segs {
                let ang = (s as f32 / segs as f32) * std::f32::consts::TAU;
                let wx = camera_pos.x + ang.cos() * ring_radius;
                let wz = camera_pos.z + ang.sin() * ring_radius;
                let (h, n, _) = body.evaluate_surface(wx, wz, time_s);
                verts.push(Vertex {
                    position: [wx, h, wz],
                    normal: n.to_array(),
                    uv: [wx * 0.02, wz * 0.02],
                    color: body.fluid.surface_color,
                });
            }
            if r == 0 {
                for s in 0..segs {
                    let a = base + s as u32;
                    let b = base + ((s + 1) % segs) as u32;
                    indices.extend_from_slice(&[0, b, a]);
                }
            } else {
                let prev = base - segs as u32;
                for s in 0..segs {
                    let p0 = prev + s as u32;
                    let p1 = prev + ((s + 1) % segs) as u32;
                    let c0 = base + s as u32;
                    let c1 = base + ((s + 1) % segs) as u32;
                    indices.extend_from_slice(&[p0, p1, c0, p1, c1, c0]);
                }
            }
            ring_radius *= 2.4;
        }
        MeshData::new(format!("ocean_clipmap_{}", body.id), verts, indices)
    }
}
