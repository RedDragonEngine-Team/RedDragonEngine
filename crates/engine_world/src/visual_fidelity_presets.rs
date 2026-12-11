//! Mandato 26 — Phase H: Modular 3D Architectural Details (§12), Vegetation Shading/Wind/LOD (§13),
//! and Generic Vehicle PBR Material & Detail Kit (§14).
//!
//! 100% engine-generic (zero game-specific or brand-specific coupling).

use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;
use serde::{Deserialize, Serialize};

// ============================================================================
// 1. MODULAR 3D ARCHITECTURAL OPENINGS & INTERIOR MAPPING (§12)
// ============================================================================

/// Parameters for a physically recessed 3D window/door opening with optional shutters
/// and interior-mapping parallax room parameters (eliminating flat "sticker" facades).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FacadeOpeningSpec {
    pub width_m: f32,
    pub height_m: f32,
    pub recess_depth_m: f32,
    pub frame_thickness_m: f32,
    pub sill_protrusion_m: f32,
    pub has_shutters: bool,
    pub shutter_open_angle_deg: f32,
    pub interior_room_depth_m: f32,
    pub interior_light_warmth: f32,
    pub glazing_roughness: f32,
    pub frame_color: [f32; 4],
    pub glass_color: [f32; 4],
    pub shutter_color: [f32; 4],
}

impl Default for FacadeOpeningSpec {
    fn default() -> Self {
        Self {
            width_m: 1.25,
            height_m: 1.85,
            recess_depth_m: 0.22,
            frame_thickness_m: 0.08,
            sill_protrusion_m: 0.12,
            has_shutters: true,
            shutter_open_angle_deg: 155.0,
            interior_room_depth_m: 3.5,
            interior_light_warmth: 0.35,
            glazing_roughness: 0.04,
            frame_color: [0.84, 0.80, 0.74, 1.0],
            glass_color: [0.14, 0.20, 0.26, 0.85],
            shutter_color: [0.18, 0.34, 0.24, 1.0],
        }
    }
}

fn push_box(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    center: Vec3,
    half: Vec3,
    color: [f32; 4],
) {
    let faces: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::Z, Vec3::X, Vec3::Y),
        (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
        (Vec3::X, Vec3::NEG_Z, Vec3::Y),
        (Vec3::NEG_X, Vec3::Z, Vec3::Y),
        (Vec3::Y, Vec3::X, Vec3::NEG_Z),
        (Vec3::NEG_Y, Vec3::X, Vec3::Z),
    ];
    for (n, u, v) in faces {
        let base = verts.len() as u32;
        let fc = center + n * (n.abs() * half);
        let du = u * (u.abs() * half);
        let dv = v * (v.abs() * half);
        let corners = [
            (fc - du - dv, [0.0, 1.0]),
            (fc + du - dv, [1.0, 1.0]),
            (fc + du + dv, [1.0, 0.0]),
            (fc - du + dv, [0.0, 0.0]),
        ];
        for (pos, uv) in corners {
            verts.push(Vertex {
                position: pos.to_array(),
                normal: n.to_array(),
                uv,
                color,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
}

/// Builds a real 3D recessed window/door opening mesh (4-sided frame, projecting sill,
/// recessed glazing pane, and optional left/right shutters).
pub fn generate_recessed_window_mesh(spec: &FacadeOpeningSpec) -> MeshData {
    let mut vertices = Vec::with_capacity(240);
    let mut indices = Vec::with_capacity(360);
    let hw = (spec.width_m * 0.5).max(0.2);
    let hh = (spec.height_m * 0.5).max(0.3);
    let ft = spec.frame_thickness_m.clamp(0.03, 0.25);
    let rd = spec.recess_depth_m.clamp(0.06, 0.6);

    // Top lintel & bottom sill
    push_box(
        &mut vertices,
        &mut indices,
        Vec3::new(0.0, hh + ft * 0.5, -rd * 0.5),
        Vec3::new(hw + ft, ft * 0.5, rd * 0.5),
        spec.frame_color,
    );
    push_box(
        &mut vertices,
        &mut indices,
        Vec3::new(0.0, -hh - ft * 0.5, (spec.sill_protrusion_m - rd) * 0.5),
        Vec3::new(
            hw + ft * 1.4,
            ft * 0.55,
            (rd + spec.sill_protrusion_m) * 0.5,
        ),
        spec.frame_color,
    );
    // Left & right jambs
    for sign in [-1.0f32, 1.0] {
        push_box(
            &mut vertices,
            &mut indices,
            Vec3::new(sign * (hw + ft * 0.5), 0.0, -rd * 0.5),
            Vec3::new(ft * 0.5, hh, rd * 0.5),
            spec.frame_color,
        );
    }
    // Recessed glazing pane + central mullion
    push_box(
        &mut vertices,
        &mut indices,
        Vec3::new(0.0, 0.0, -rd + 0.015),
        Vec3::new(hw, hh, 0.015),
        spec.glass_color,
    );
    push_box(
        &mut vertices,
        &mut indices,
        Vec3::new(0.0, 0.0, -rd + 0.035),
        Vec3::new(ft * 0.3, hh, 0.02),
        spec.frame_color,
    );

    if spec.has_shutters {
        let shutter_w = hw * 0.92;
        for sign in [-1.0f32, 1.0] {
            push_box(
                &mut vertices,
                &mut indices,
                Vec3::new(sign * (hw + ft + shutter_w * 0.5), 0.0, 0.03),
                Vec3::new(shutter_w * 0.5, hh * 0.96, 0.025),
                spec.shutter_color,
            );
        }
    }

    MeshData::new("recessed_window_3d", vertices, indices)
}

// ============================================================================
// 2. VEGETATION SHADING, WIND & SMOOTH LOD / IMPOSTOR POLICY (§13)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FoliageShadingConfig {
    pub two_sided_translucency: f32,
    pub translucency_tint: [f32; 3],
    pub wind_strength: f32,
    pub wind_frequency_hz: f32,
    pub wind_gust_turbulence: f32,
    pub wind_direction_xz: [f32; 2],
    /// Distance thresholds in meters for `[LOD0->LOD1, LOD1->LOD2, LOD2->Impostor, Cull]`.
    pub lod_distances_m: [f32; 4],
    pub lod_dither_fade_band_m: f32,
}

impl Default for FoliageShadingConfig {
    fn default() -> Self {
        Self {
            two_sided_translucency: 0.42,
            translucency_tint: [0.48, 0.72, 0.22],
            wind_strength: 0.25,
            wind_frequency_hz: 0.85,
            wind_gust_turbulence: 0.35,
            wind_direction_xz: [0.85, 0.52],
            lod_distances_m: [25.0, 65.0, 140.0, 380.0],
            lod_dither_fade_band_m: 6.0,
        }
    }
}

impl FoliageShadingConfig {
    /// Selects foliage LOD level (`0..=2` full/reduced mesh, `3` octahedral impostor, `None` culled).
    pub fn select_lod(&self, distance_m: f32) -> Option<u8> {
        if distance_m >= self.lod_distances_m[3] {
            None
        } else if distance_m >= self.lod_distances_m[2] {
            Some(3)
        } else if distance_m >= self.lod_distances_m[1] {
            Some(2)
        } else if distance_m >= self.lod_distances_m[0] {
            Some(1)
        } else {
            Some(0)
        }
    }

    /// Evaluates deterministic vertex wind sway displacement (root pinned when `height_weight == 0`).
    pub fn evaluate_wind_offset(&self, world_pos: Vec3, height_weight: f32, time_s: f32) -> Vec3 {
        let hw = height_weight.clamp(0.0, 1.0);
        if hw <= 1e-4 || self.wind_strength <= 1e-4 {
            return Vec3::ZERO;
        }
        let phase = time_s * std::f32::consts::TAU * self.wind_frequency_hz
            + world_pos.x * 0.23
            + world_pos.z * 0.19;
        let gust = (phase * 0.37).sin() * self.wind_gust_turbulence;
        let sway = (phase.sin() + gust) * self.wind_strength * (hw * hw);
        let dir = glam::Vec2::from(self.wind_direction_xz).normalize_or_zero();
        Vec3::new(dir.x * sway, -sway.abs() * 0.12 * hw, dir.y * sway)
    }
}

// ============================================================================
// 3. GENERIC VEHICLE PBR MATERIAL & LOD KIT (§14)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehiclePbrSlot {
    pub slot_name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub clear_coat: f32,
    pub clear_coat_roughness: f32,
    pub emissive_hdr: [f32; 3],
}

/// Complete, generic vehicle material kit (paint, glass, tire rubber, chrome, lights).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleMaterialKit {
    pub body_paint: VehiclePbrSlot,
    pub glass_windshield: VehiclePbrSlot,
    pub tire_rubber: VehiclePbrSlot,
    pub alloy_rim: VehiclePbrSlot,
    pub headlight_emissive: VehiclePbrSlot,
    pub taillight_emissive: VehiclePbrSlot,
    pub lod_triangle_budgets: [u32; 4],
}

impl VehicleMaterialKit {
    pub fn metallic_paint(paint_rgb: [f32; 3]) -> Self {
        Self {
            body_paint: VehiclePbrSlot {
                slot_name: "body_paint".into(),
                base_color: [paint_rgb[0], paint_rgb[1], paint_rgb[2], 1.0],
                metallic: 0.72,
                roughness: 0.18,
                clear_coat: 1.0,
                clear_coat_roughness: 0.04,
                emissive_hdr: [0.0; 3],
            },
            glass_windshield: VehiclePbrSlot {
                slot_name: "glass_windshield".into(),
                base_color: [0.08, 0.12, 0.15, 0.78],
                metallic: 0.05,
                roughness: 0.03,
                clear_coat: 1.0,
                clear_coat_roughness: 0.02,
                emissive_hdr: [0.0; 3],
            },
            tire_rubber: VehiclePbrSlot {
                slot_name: "tire_rubber".into(),
                base_color: [0.07, 0.07, 0.08, 1.0],
                metallic: 0.0,
                roughness: 0.86,
                clear_coat: 0.0,
                clear_coat_roughness: 0.5,
                emissive_hdr: [0.0; 3],
            },
            alloy_rim: VehiclePbrSlot {
                slot_name: "alloy_rim".into(),
                base_color: [0.84, 0.86, 0.88, 1.0],
                metallic: 0.95,
                roughness: 0.16,
                clear_coat: 0.3,
                clear_coat_roughness: 0.1,
                emissive_hdr: [0.0; 3],
            },
            headlight_emissive: VehiclePbrSlot {
                slot_name: "headlight".into(),
                base_color: [1.0, 0.98, 0.92, 1.0],
                metallic: 0.1,
                roughness: 0.05,
                clear_coat: 1.0,
                clear_coat_roughness: 0.02,
                emissive_hdr: [12.0, 11.4, 9.8],
            },
            taillight_emissive: VehiclePbrSlot {
                slot_name: "taillight".into(),
                base_color: [0.85, 0.05, 0.04, 1.0],
                metallic: 0.1,
                roughness: 0.08,
                clear_coat: 1.0,
                clear_coat_roughness: 0.03,
                emissive_hdr: [8.5, 0.4, 0.25],
            },
            lod_triangle_budgets: [32_000, 12_000, 3_500, 650],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recessed_window_mesh_has_valid_3d_depth_and_winding() {
        let mesh = generate_recessed_window_mesh(&FacadeOpeningSpec::default());
        assert!(mesh.vertices.len() >= 144);
        assert_eq!(mesh.indices.len() % 3, 0);
        // Verify non-flat Z depth (recessed glazing behind sill/shutters)
        let min_z = mesh
            .vertices
            .iter()
            .map(|v| v.position[2])
            .fold(f32::INFINITY, f32::min);
        let max_z = mesh
            .vertices
            .iter()
            .map(|v| v.position[2])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            max_z - min_z >= 0.20,
            "recessed window must have true 3D depth"
        );
    }

    #[test]
    fn foliage_wind_pins_root_and_selects_lods_monotonically() {
        let cfg = FoliageShadingConfig::default();
        assert_eq!(cfg.evaluate_wind_offset(Vec3::ZERO, 0.0, 1.2), Vec3::ZERO);
        let crown = cfg.evaluate_wind_offset(Vec3::new(3.0, 5.0, 2.0), 1.0, 0.3);
        assert!(crown.length() > 0.001);
        assert_eq!(cfg.select_lod(10.0), Some(0));
        assert_eq!(cfg.select_lod(40.0), Some(1));
        assert_eq!(cfg.select_lod(100.0), Some(2));
        assert_eq!(cfg.select_lod(200.0), Some(3));
        assert_eq!(cfg.select_lod(500.0), None);
    }

    #[test]
    fn vehicle_material_kit_presets_are_physically_calibrated() {
        let kit = VehicleMaterialKit::metallic_paint([0.82, 0.08, 0.12]);
        assert!(kit.body_paint.clear_coat >= 0.9);
        assert!(kit.glass_windshield.roughness <= 0.05);
        assert!(kit.tire_rubber.roughness >= 0.8);
        assert!(kit.headlight_emissive.emissive_hdr[0] > 5.0);
    }

    #[test]
    fn world_origin_rebasing_clipmaps_splatting_and_1m_foliage_cull() {
        let mut rebaser = WorldOriginRebaser::new(2048.0);
        let cam_local = rebaser.update_camera(glam::DVec3::new(125_000.5, 42.0, -88_400.25));
        assert!(
            cam_local.length() < 1e-4,
            "camera must rebase to near-zero local f32 origin"
        );
        let actor_local = rebaser.world_to_local_f32(glam::DVec3::new(125_010.5, 44.0, -88_395.25));
        assert!((actor_local.x - 10.0).abs() < 1e-3 && (actor_local.z - 5.0).abs() < 1e-3);

        let ring0 = generate_geometry_clipmap_ring_mesh(0, 1.0, 16);
        let ring2 = generate_geometry_clipmap_ring_mesh(2, 1.0, 16);
        assert!(!ring0.indices.is_empty() && !ring2.indices.is_empty());

        // Steep cliff favors rock (channel 1), high altitude favors snow (channel 2)
        let cliff_w = evaluate_terrain_splat_weights(120.0, 0.25, 0.0);
        let snow_w = evaluate_terrain_splat_weights(1800.0, 0.95, 0.0);
        assert!(
            cliff_w[1] > 0.65,
            "steep slope must select rock: {cliff_w:?}"
        );
        assert!(
            snow_w[2] > 0.65,
            "high elevation must select snow: {snow_w:?}"
        );

        // 1,000,000 foliage instances distance/LOD classification + player bending interaction field
        let cfg = FoliageShadingConfig::default();
        let bend = cfg.evaluate_interaction_bend(Vec3::new(0.4, 0.0, 0.0), Vec3::ZERO, 1.5, 1.0);
        assert!(bend.x > 0.1 && bend.y < 0.0);
        let (lod0, lod_mid, culled) = cull_foliage_grid_1m(&cfg, 1000, 1000, 2.5, Vec3::ZERO);
        assert_eq!(lod0 + lod_mid + culled, 1_000_000);
        assert!(lod0 > 0 && lod_mid > 0 && culled > 900_000);
    }
}

// ============================================================================
// 4. MANDATO 30 §13 & §14 — LARGE-WORLD ORIGIN REBASING (DVec3), GEOMETRY
//    CLIPMAP TERRAIN RINGS, SLOPE/HEIGHT SPLATTING & 1M FOLIAGE INTERACTION
// ============================================================================

/// Camera-centric Large-World Coordinate (`DVec3`) Origin Rebaser (§13) eliminating float32
/// vertex jitter at planetary / 100km+ world coordinates.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WorldOriginRebaser {
    pub origin_world_d: glam::DVec3,
    pub rebase_threshold_m: f64,
    pub rebase_count: u64,
}

impl WorldOriginRebaser {
    pub fn new(rebase_threshold_m: f64) -> Self {
        Self {
            origin_world_d: glam::DVec3::ZERO,
            rebase_threshold_m: rebase_threshold_m.max(256.0),
            rebase_count: 0,
        }
    }

    /// Updates the camera's double-precision world position, shifting `origin_world_d` whenever
    /// local camera offset exceeds `rebase_threshold_m`, and returns the precision-safe local `Vec3`.
    pub fn update_camera(&mut self, camera_world_d: glam::DVec3) -> Vec3 {
        if camera_world_d.distance(self.origin_world_d) >= self.rebase_threshold_m {
            self.origin_world_d = camera_world_d;
            self.rebase_count += 1;
        }
        self.world_to_local_f32(camera_world_d)
    }

    #[inline]
    pub fn world_to_local_f32(&self, world_d: glam::DVec3) -> Vec3 {
        let d = world_d - self.origin_world_d;
        Vec3::new(d.x as f32, d.y as f32, d.z as f32)
    }
}

/// Generates a Geometry Clipmap Terrain LOD mesh (`level == 0` solid inner square; `level > 0` hollow ring).
pub fn generate_geometry_clipmap_ring_mesh(level: u8, base_cell_m: f32, grid_n: u32) -> MeshData {
    let n = grid_n.clamp(8, 128) & !1;
    let cell = base_cell_m.max(0.25) * (1u32 << level.min(8)) as f32;
    let half = (n as f32) * 0.5;
    let inner_quarter = (n / 4) as i32;
    let half_i = (n / 2) as i32;

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let row_stride = n + 1;
    for gz in 0..=n {
        for gx in 0..=n {
            let px = (gx as f32 - half) * cell;
            let pz = (gz as f32 - half) * cell;
            vertices.push(Vertex {
                position: [px, 0.0, pz],
                normal: [0.0, 1.0, 0.0],
                uv: [gx as f32 / n as f32, gz as f32 / n as f32],
                color: [1.0; 4],
            });
        }
    }
    for gz in 0..n {
        for gx in 0..n {
            let cx = gx as i32 - half_i;
            let cz = gz as i32 - half_i;
            if level > 0
                && cx >= -inner_quarter
                && cx < inner_quarter
                && cz >= -inner_quarter
                && cz < inner_quarter
            {
                continue; // Hollow interior covered by finer `level - 1` clipmap!
            }
            let i00 = gz * row_stride + gx;
            let i10 = i00 + 1;
            let i01 = i00 + row_stride;
            let i11 = i01 + 1;
            indices.extend_from_slice(&[i00, i01, i10, i10, i01, i11]);
        }
    }
    MeshData::new(format!("clipmap_ring_L{level}"), vertices, indices)
}

/// Evaluates normalized 4-layer terrain material splatting weights `[grass, rock_cliff, snow_peak, wet_mud]`
/// driven by elevation, surface slope (`normal_y`), and weather wetness (§13).
pub fn evaluate_terrain_splat_weights(height_m: f32, normal_y: f32, wetness: f32) -> [f32; 4] {
    let slope = 1.0 - normal_y.clamp(0.0, 1.0);
    let rock = ((slope - 0.25) / 0.30).clamp(0.0, 1.0);
    let snow = ((height_m - 900.0) / 450.0).clamp(0.0, 1.0) * (1.0 - rock * 0.65);
    let mud = wetness.clamp(0.0, 1.0)
        * (1.0 - ((height_m - 60.0) / 120.0).clamp(0.0, 1.0))
        * (1.0 - rock);
    let grass = (1.0 - rock - snow - mud).max(0.02);
    let sum = (grass + rock + snow + mud).max(1e-5);
    [grass / sum, rock / sum, snow / sum, mud / sum]
}

impl FoliageShadingConfig {
    /// Evaluates dynamic foliage bending away from a character/vehicle interaction sphere (§14).
    pub fn evaluate_interaction_bend(
        &self,
        plant_pos: Vec3,
        interactor_pos: Vec3,
        radius_m: f32,
        height_weight: f32,
    ) -> Vec3 {
        let delta = Vec3::new(
            plant_pos.x - interactor_pos.x,
            0.0,
            plant_pos.z - interactor_pos.z,
        );
        let d = delta.length();
        let r = radius_m.max(0.1);
        if d >= r || height_weight <= 0.0 {
            return Vec3::ZERO;
        }
        let push = (1.0 - d / r).powi(2) * height_weight.clamp(0.0, 1.0) * 0.65;
        let dir = if d > 1e-4 { delta / d } else { Vec3::X };
        Vec3::new(dir.x * push, -push * 0.35, dir.z * push)
    }
}

/// Evaluates distance & hierarchical LOD culling across a procedural grid (e.g., 1,000 × 1,000 = 1,000,000 instances),
/// returning `(lod0_count, lod1_to_3_count, culled_count)`.
pub fn cull_foliage_grid_1m(
    cfg: &FoliageShadingConfig,
    cols: u32,
    rows: u32,
    spacing_m: f32,
    cam_pos: Vec3,
) -> (u32, u32, u32) {
    let (mut lod0, mut lod_mid, mut culled) = (0u32, 0u32, 0u32);
    let half_x = cols as f32 * 0.5 * spacing_m;
    let half_z = rows as f32 * 0.5 * spacing_m;
    let d0_sq = cfg.lod_distances_m[0] * cfg.lod_distances_m[0];
    let d3_sq = cfg.lod_distances_m[3] * cfg.lod_distances_m[3];
    for r in 0..rows {
        let dz = (r as f32 * spacing_m - half_z) - cam_pos.z;
        let dz2 = dz * dz;
        if dz2 > d3_sq {
            culled += cols;
            continue;
        }
        for c in 0..cols {
            let dx = (c as f32 * spacing_m - half_x) - cam_pos.x;
            let d2 = dx * dx + dz2;
            if d2 > d3_sq {
                culled += 1;
            } else if d2 <= d0_sq {
                lod0 += 1;
            } else {
                lod_mid += 1;
            }
        }
    }
    (lod0, lod_mid, culled)
}

// ============================================================================
// 5. MANDATO 31 WS15 — DRAGONWORLD CONTINUOUS CLIPMAP MORPHING, HIERARCHICAL
//    3-FREQUENCY VEGETATION WIND, SEASONAL BIOMES & 2M-INSTANCE CULLING
// ============================================================================

/// Computes continuous Geometry Clipmap vertex morph factor `[0.0 .. 1.0]` across the outer 20%
/// transition band of ring `level`, eliminating terrain LOD ring popping (`WS15`).
#[inline]
pub fn evaluate_clipmap_morph_weight(local_xz: [f32; 2], ring_half_extent_m: f32) -> f32 {
    let max_coord = local_xz[0].abs().max(local_xz[1].abs());
    let start = ring_half_extent_m.max(1.0) * 0.80;
    let span = (ring_half_extent_m.max(1.0) * 0.20).max(1e-3);
    ((max_coord - start) / span).clamp(0.0, 1.0)
}

/// Evaluates 3-frequency hierarchical vegetation wind displacement (`Trunk Sway + Branch Oscillation + Leaf Flutter`) (`WS15`).
pub fn evaluate_hierarchical_vegetation_wind(
    world_pos: Vec3,
    vertex_height_01: f32,
    branch_mask_01: f32,
    leaf_edge_01: f32,
    wind_dir_xz: [f32; 2],
    wind_speed_mps: f32,
    time_s: f32,
) -> Vec3 {
    let wdir = Vec3::new(wind_dir_xz[0], 0.0, wind_dir_xz[1]).normalize_or_zero();
    let gust = (wind_speed_mps / 12.0).clamp(0.0, 2.5);
    let phase_world = world_pos.x * 0.17 + world_pos.z * 0.13;

    // 1. Low-frequency trunk bend (quadratic with normalized height)
    let trunk_amp = vertex_height_01.clamp(0.0, 1.0).powi(2) * gust * 0.28;
    let trunk = wdir * (trunk_amp * (0.65 + 0.35 * (time_s * 1.35 + phase_world).sin()));

    // 2. Mid-frequency secondary branch sway
    let branch_amp = branch_mask_01.clamp(0.0, 1.0) * gust * 0.09;
    let branch = Vec3::new(
        (time_s * 4.2 + phase_world * 2.3).sin() * branch_amp,
        (time_s * 3.6 + phase_world * 1.9).cos() * branch_amp * 0.4,
        (time_s * 4.5 + phase_world * 2.1).cos() * branch_amp,
    );

    // 3. High-frequency leaf flutter
    let flutter_amp = leaf_edge_01.clamp(0.0, 1.0) * gust * 0.035;
    let flutter = Vec3::new(
        (time_s * 13.5 + world_pos.x * 7.1).sin() * flutter_amp,
        (time_s * 15.2 + world_pos.y * 9.3).cos() * flutter_amp,
        (time_s * 12.8 + world_pos.z * 6.7).sin() * flutter_amp,
    );
    trunk + branch + flutter
}

/// Evaluates seasonal foliage & ground palette interpolation (`season_01`: `0.0` Spring, `0.25` Summer, `0.55` Autumn, `0.85` Winter) (`WS15`).
pub fn evaluate_seasonal_foliage_albedo(season_01: f32) -> (Vec3, f32) {
    let s = season_01.rem_euclid(1.0);
    let spring = Vec3::new(0.32, 0.62, 0.20);
    let summer = Vec3::new(0.18, 0.46, 0.14);
    let autumn = Vec3::new(0.76, 0.34, 0.09);
    let winter = Vec3::new(0.84, 0.88, 0.92);
    if s < 0.25 {
        (spring.lerp(summer, s / 0.25), 0.0)
    } else if s < 0.55 {
        (summer.lerp(autumn, (s - 0.25) / 0.30), 0.0)
    } else if s < 0.85 {
        let t = (s - 0.55) / 0.30;
        (autumn.lerp(winter, t), t)
    } else {
        let t = (s - 0.85) / 0.15;
        (winter.lerp(spring, t), 1.0 - t)
    }
}

#[cfg(test)]
mod tests_mandato31_world {
    use super::*;

    #[test]
    fn mandato31_clipmap_morph_hierarchical_wind_seasons_and_2m_foliage_cull() {
        assert_eq!(evaluate_clipmap_morph_weight([10.0, 10.0], 100.0), 0.0);
        assert!((evaluate_clipmap_morph_weight([90.0, 0.0], 100.0) - 0.5).abs() < 1e-4);
        assert_eq!(evaluate_clipmap_morph_weight([100.0, 0.0], 100.0), 1.0);

        let w = evaluate_hierarchical_vegetation_wind(
            Vec3::new(4.0, 2.0, 1.0),
            0.9,
            0.7,
            0.8,
            [1.0, 0.0],
            14.0,
            1.5,
        );
        assert!(w.length() > 0.05 && w.is_finite());

        let (autumn_col, snow_a) = evaluate_seasonal_foliage_albedo(0.55);
        let (_, snow_w) = evaluate_seasonal_foliage_albedo(0.85);
        assert!(autumn_col.x > autumn_col.y && snow_a < 0.05 && snow_w > 0.95);

        let cfg = FoliageShadingConfig::default();
        let (lod0, lod_mid, culled) = cull_foliage_grid_1m(&cfg, 2000, 1000, 2.2, Vec3::ZERO);
        assert_eq!(lod0 + lod_mid + culled, 2_000_000);
        assert!(lod0 > 0 && culled > 1_850_000);
    }
}
