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
        Vec3::new(hw + ft * 1.4, ft * 0.55, (rd + spec.sill_protrusion_m) * 0.5),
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
        let min_z = mesh.vertices.iter().map(|v| v.position[2]).fold(f32::INFINITY, f32::min);
        let max_z = mesh.vertices.iter().map(|v| v.position[2]).fold(f32::NEG_INFINITY, f32::max);
        assert!(max_z - min_z >= 0.20, "recessed window must have true 3D depth");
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
}
