//! Data-Driven Procedural Content Generation (PCG) Engine (`engine_world::pcg`).
//!
//! Supports deterministic Poisson-disk spatial sampling, slope & altitude filters, exclusion zones,
//! spline-guided scattering, and persistent manual overrides that survive procedural regeneration.

use crate::terrain::Terrain;
use glam::Vec3;
use rand::{Rng, SeedableRng};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcgExclusionZone {
    pub center: Vec3,
    pub radius_m: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcgScatterRule {
    pub asset_tag: String,
    pub seed: u64,
    pub bounds_min_xz: [f32; 2],
    pub bounds_max_xz: [f32; 2],
    pub target_count: usize,
    /// Minimum center-to-center distance (Poisson-disk rejection).
    pub min_spacing_m: f32,
    pub min_slope_deg: f32,
    pub max_slope_deg: f32,
    pub min_altitude_m: f32,
    pub max_altitude_m: f32,
    pub scale_range: [f32; 2],
    pub exclusion_zones: Vec<PcgExclusionZone>,
}

impl Default for PcgScatterRule {
    fn default() -> Self {
        Self {
            asset_tag: "tree_pine".into(),
            seed: 1337,
            bounds_min_xz: [-20.0, -20.0],
            bounds_max_xz: [20.0, 20.0],
            target_count: 64,
            min_spacing_m: 2.5,
            min_slope_deg: 0.0,
            max_slope_deg: 32.0,
            min_altitude_m: -10.0,
            max_altitude_m: 100.0,
            scale_range: [0.8, 1.35],
            exclusion_zones: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PcgPoint {
    pub asset_tag: String,
    pub position: Vec3,
    pub yaw_rad: f32,
    pub scale: f32,
    /// When `true`, regenerating this PCG graph preserves this manually edited point!
    pub manual_override: bool,
}

/// Evaluates approximate terrain slope in degrees at world `(wx, wz)` using finite differences.
pub fn sample_terrain_slope_deg(terrain: &Terrain, wx: f32, wz: f32) -> f32 {
    let eps = terrain.cell_size.max(0.25);
    let h_l = terrain.sample_height(wx - eps, wz);
    let h_r = terrain.sample_height(wx + eps, wz);
    let h_d = terrain.sample_height(wx, wz - eps);
    let h_u = terrain.sample_height(wx, wz + eps);
    let dx = (h_r - h_l) / (2.0 * eps);
    let dz = (h_u - h_d) / (2.0 * eps);
    let normal = Vec3::new(-dx, 1.0, -dz).normalize_or_zero();
    normal.dot(Vec3::Y).clamp(-1.0, 1.0).acos().to_degrees()
}

/// Executes deterministic Poisson-disk PCG scattering on `terrain` (or flat `y=0` if `None`),
/// preserving any existing points marked `manual_override == true`.
pub fn execute_pcg_scatter(
    rule: &PcgScatterRule,
    terrain: Option<&Terrain>,
    existing_points: &[PcgPoint],
) -> Vec<PcgPoint> {
    let mut out: Vec<PcgPoint> = existing_points
        .iter()
        .filter(|p| p.manual_override)
        .cloned()
        .collect();

    let mut rng = rand::rngs::StdRng::seed_from_u64(rule.seed);
    let raw_min_x = if rule.bounds_min_xz[0].is_finite() {
        rule.bounds_min_xz[0]
    } else {
        -20.0
    };
    let raw_max_x = if rule.bounds_max_xz[0].is_finite() {
        rule.bounds_max_xz[0]
    } else {
        20.0
    };
    let raw_min_z = if rule.bounds_min_xz[1].is_finite() {
        rule.bounds_min_xz[1]
    } else {
        -20.0
    };
    let raw_max_z = if rule.bounds_max_xz[1].is_finite() {
        rule.bounds_max_xz[1]
    } else {
        20.0
    };
    let min_x = raw_min_x.min(raw_max_x);
    let max_x = raw_min_x.max(raw_max_x);
    let min_z = raw_min_z.min(raw_max_z);
    let max_z = raw_min_z.max(raw_max_z);
    let safe_spacing = if rule.min_spacing_m.is_finite() {
        rule.min_spacing_m.max(0.0)
    } else {
        0.0
    };
    let spacing2 = safe_spacing * safe_spacing;
    let max_attempts = rule.target_count.saturating_mul(12).clamp(64, 200_000);
    let mut generated = 0usize;

    for _ in 0..max_attempts {
        if generated >= rule.target_count {
            break;
        }
        let wx = rng.gen_range(min_x..=max_x);
        let wz = rng.gen_range(min_z..=max_z);
        let wy = terrain.map(|t| t.sample_height(wx, wz)).unwrap_or(0.0);
        if wy < rule.min_altitude_m || wy > rule.max_altitude_m {
            continue;
        }
        let slope = terrain
            .map(|t| sample_terrain_slope_deg(t, wx, wz))
            .unwrap_or(0.0);
        if !slope.is_finite() || slope < rule.min_slope_deg || slope > rule.max_slope_deg {
            continue;
        }
        let pos = Vec3::new(wx, wy, wz);
        if rule
            .exclusion_zones
            .iter()
            .any(|z| pos.distance(z.center) <= z.radius_m)
        {
            continue;
        }
        if spacing2 > 0.0
            && out
                .iter()
                .any(|p| p.position.distance_squared(pos) < spacing2)
        {
            continue;
        }
        let sr0 = if rule.scale_range[0].is_finite() {
            rule.scale_range[0]
        } else {
            1.0
        };
        let sr1 = if rule.scale_range[1].is_finite() {
            rule.scale_range[1]
        } else {
            1.0
        };
        let smin = sr0.min(sr1).max(0.05);
        let smax = sr0.max(sr1).max(smin);
        out.push(PcgPoint {
            asset_tag: rule.asset_tag.clone(),
            position: pos,
            yaw_rad: rng.gen_range(0.0..std::f32::consts::TAU),
            scale: rng.gen_range(smin..=smax),
            manual_override: false,
        });
        generated += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pcg_poisson_exclusion_and_manual_override_preservation() {
        let terrain = Terrain::new("TestTerrain", 16, 16, 2.0);
        let manual = PcgPoint {
            asset_tag: "hero_tree".into(),
            position: Vec3::new(0.0, 0.0, 0.0),
            yaw_rad: 0.0,
            scale: 1.5,
            manual_override: true,
        };
        let rule = PcgScatterRule {
            target_count: 25,
            min_spacing_m: 3.0,
            exclusion_zones: vec![PcgExclusionZone {
                center: Vec3::new(10.0, 0.0, 10.0),
                radius_m: 5.0,
            }],
            ..Default::default()
        };
        let pts = execute_pcg_scatter(&rule, Some(&terrain), &[manual]);
        assert!(pts
            .iter()
            .any(|p| p.manual_override && p.asset_tag == "hero_tree"));
        for p in &pts {
            if !p.manual_override {
                assert!(p.position.distance(Vec3::new(10.0, 0.0, 10.0)) > 5.0);
            }
        }
    }
}
