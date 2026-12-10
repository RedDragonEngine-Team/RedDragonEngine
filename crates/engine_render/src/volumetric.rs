//! Mandato 22.01 Final — Fase I (Dragon Volumetric Lighting: Beer-Lambert Transmittance,
//! Henyey-Greenstein Anisotropic Phase Function, Dual-Lobe Multiple Scattering & Local Fog Volumes).

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Global & local volumetric participating media configuration (§43–§47).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VolumetricFogConfig {
    pub enabled: bool,
    /// Extinction coefficient `sigma_t` in `m^-1` (default `0.012`).
    pub extinction: f32,
    /// Single-scattering albedo `[0..1]` (`sigma_s / sigma_t`).
    pub scattering_albedo: [f32; 3],
    /// Henyey-Greenstein anisotropy `g` in `[-0.95 .. +0.95]` (`>0` forward god-rays).
    pub anisotropy_g: f32,
    /// Height exponential falloff (`m^-1`, ground fog concentration).
    pub height_falloff: f32,
    /// Maximum volumetric ray-march distance in meters.
    pub max_distance_m: f32,
    /// Enable half-resolution / froxel temporal accumulation.
    pub half_resolution: bool,
}

impl Default for VolumetricFogConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            extinction: 0.010,
            scattering_albedo: [0.88, 0.92, 0.96],
            anisotropy_g: 0.62,
            height_falloff: 0.06,
            max_distance_m: 120.0,
            half_resolution: true,
        }
    }
}

/// Beer-Lambert optical transmittance `T(d) = exp(-sigma_t * d)`.
#[inline]
pub fn beer_lambert_transmittance(extinction: f32, distance_m: f32) -> f32 {
    (-extinction.max(0.0) * distance_m.max(0.0)).exp().clamp(0.0, 1.0)
}

/// Henyey-Greenstein anisotropic phase function `P(cos_theta, g)` (integrates to 1.0 over sphere).
#[inline]
pub fn henyey_greenstein_phase(cos_theta: f32, g: f32) -> f32 {
    let g_c = g.clamp(-0.95, 0.95);
    let g2 = g_c * g_c;
    let denom = (1.0 + g2 - 2.0 * g_c * cos_theta.clamp(-1.0, 1.0)).max(1e-4);
    (1.0 - g2) / (4.0 * PI * denom * denom.sqrt())
}

/// Dual-lobe Henyey-Greenstein multiple-scattering approximation (Oz / Frostbite):
/// blends sharp forward Mie peak (`g`) with softer backward/isotropic lobe (`-0.25*g`).
#[inline]
pub fn dual_lobe_phase(cos_theta: f32, g: f32) -> f32 {
    0.72 * henyey_greenstein_phase(cos_theta, g) + 0.28 * henyey_greenstein_phase(cos_theta, -0.25 * g)
}

/// Evaluates analytical height-modulated volumetric single+multi scattering along a ray segment
/// `(cam_pos -> hit_pos)` illuminated by a directional light with visibility `shadow_vis`.
pub fn evaluate_volumetric_segment(
    cfg: &VolumetricFogConfig,
    cam_pos: Vec3,
    hit_pos: Vec3,
    light_dir: Vec3,
    light_radiance: Vec3,
    shadow_vis: f32,
) -> (Vec3, f32) {
    if !cfg.enabled || cfg.extinction <= 1e-6 {
        return (Vec3::ZERO, 1.0);
    }
    let delta = hit_pos - cam_pos;
    let dist = delta.length().min(cfg.max_distance_m.max(1.0));
    if dist <= 1e-4 {
        return (Vec3::ZERO, 1.0);
    }
    let view_dir = delta / delta.length();
    let avg_y = ((cam_pos.y + hit_pos.y) * 0.5).max(0.0);
    let eff_ext = cfg.extinction * (-cfg.height_falloff.max(0.0) * avg_y).exp();
    let transmittance = beer_lambert_transmittance(eff_ext, dist);
    let cos_theta = view_dir.dot(light_dir.normalize_or_zero());
    let phase = dual_lobe_phase(cos_theta, cfg.anisotropy_g);
    let albedo = Vec3::from_array(cfg.scattering_albedo);
    let in_scatter = light_radiance * albedo * phase * (1.0 - transmittance) * shadow_vis.clamp(0.0, 1.0);
    (in_scatter.max(Vec3::ZERO), transmittance)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_beer_lambert_and_henyey_greenstein_conservation() {
        assert!((beer_lambert_transmittance(0.1, 0.0) - 1.0).abs() < 1e-6);
        assert!(beer_lambert_transmittance(0.1, 10.0) < 0.40);

        // Numerical sphere integral of Henyey-Greenstein phase must equal 1.0!
        let steps = 4000usize;
        let dtheta = PI / steps as f32;
        let mut integral = 0.0f64;
        for i in 0..steps {
            let th = (i as f32 + 0.5) * dtheta;
            let p = henyey_greenstein_phase(th.cos(), 0.65) as f64;
            integral += 2.0 * std::f64::consts::PI * p * (th.sin() as f64) * (dtheta as f64);
        }
        assert!((integral - 1.0).abs() < 1e-3, "HG phase integral must be 1.0, got {integral}");

        // Forward scattering god-rays must be much brighter looking toward light than away
        let cfg = VolumetricFogConfig::default();
        let (fwd_s, t1) = evaluate_volumetric_segment(&cfg, Vec3::ZERO, Vec3::new(0.0, 1.0, -30.0), Vec3::new(0.0, 0.1, -1.0).normalize(), Vec3::splat(4.0), 1.0);
        let (back_s, _) = evaluate_volumetric_segment(&cfg, Vec3::ZERO, Vec3::new(0.0, 1.0, -30.0), Vec3::new(0.0, 0.1, 1.0).normalize(), Vec3::splat(4.0), 1.0);
        assert!(fwd_s.length() > back_s.length() * 3.0 && t1 < 1.0 && t1 > 0.0);
    }
}
