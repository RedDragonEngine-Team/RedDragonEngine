//! MANDATO 40 — Checkpoint 40-A: Linear HDR Correctness, Physical Direct Lighting,
//! DDGI Visibility / Spatial Radiance Cache, DragonShadows PCSS & Multi-Bounce GTAO (WS01–WS05).

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::PI;

// ─── 1. WS01: Linear HDR Pipeline & Mathematical Correctness ─────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinearHdrPipelineAudit {
    pub scene_linear_verified: bool,
    pub single_exposure_pass: bool,
    pub single_tonemap_pass: bool,
    pub fp16_max_safe_luminance: f32,
    pub nan_inf_clamped: u64,
}

/// Sanitizes a linear HDR pixel to finite FP16-safe range `[0.0, 65000.0]`.
#[inline]
pub fn sanitize_hdr_linear(rgb: Vec3) -> (Vec3, bool) {
    let bad = !rgb.x.is_finite() || !rgb.y.is_finite() || !rgb.z.is_finite();
    let clean = Vec3::new(
        if rgb.x.is_finite() { rgb.x.clamp(0.0, 65_000.0) } else { 0.0 },
        if rgb.y.is_finite() { rgb.y.clamp(0.0, 65_000.0) } else { 0.0 },
        if rgb.z.is_finite() { rgb.z.clamp(0.0, 65_000.0) } else { 0.0 },
    );
    (clean, bad)
}

/// Exact IEC 61966-2-1 sRGB -> Linear conversion (matches `material_brdf.wgsl` & `tonemap.wgsl`).
#[inline]
pub fn srgb_to_linear_exact(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

/// Exact IEC 61966-2-1 Linear -> sRGB conversion.
#[inline]
pub fn linear_to_srgb_exact(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

/// Premultiplied alpha linear HDR compositing (`src_premul + dst * (1 - src_alpha)`).
#[inline]
pub fn composite_premultiplied_linear(src_rgb: Vec3, src_alpha: f32, dst_rgb: Vec3) -> Vec3 {
    let a = src_alpha.clamp(0.0, 1.0);
    src_rgb + dst_rgb * (1.0 - a)
}

// ─── 2. WS02: Physical Light Units, Blackbody, IES & LTC Area Lights ─────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicalLightShape {
    Directional,
    Point,
    Spot,
    RectArea,
    DiskArea,
    SphereArea,
    TubeArea,
}

/// Converts luminous flux (lumens) to candela (Point/Spot) or nits (Area).
pub fn lumens_to_radiant_intensity(shape: PhysicalLightShape, lumens: f32, area_or_angle: f32) -> f32 {
    let lm = lumens.max(0.0);
    match shape {
        PhysicalLightShape::Directional => lm, // lux directly
        PhysicalLightShape::Point => lm / (4.0 * PI),
        PhysicalLightShape::Spot => {
            let half_angle = area_or_angle.clamp(0.02, PI * 0.5);
            let solid_angle = 2.0 * PI * (1.0 - half_angle.cos()).max(1e-4);
            lm / solid_angle
        }
        PhysicalLightShape::RectArea
        | PhysicalLightShape::DiskArea
        | PhysicalLightShape::SphereArea
        | PhysicalLightShape::TubeArea => lm / (PI * area_or_angle.max(1e-4)),
    }
}

/// Analytical LTC-style solid-angle irradiance approximation for a rectangular area light.
pub fn eval_rect_area_light_irradiance(
    p: Vec3,
    n: Vec3,
    light_center: Vec3,
    light_normal: Vec3,
    width: f32,
    height: f32,
    nits: f32,
) -> f32 {
    let to_light = light_center - p;
    let dist_sq = to_light.length_squared().max(0.04);
    let l_dir = to_light / dist_sq.sqrt();
    let ndl = n.dot(l_dir).max(0.0);
    let ldl = (-l_dir).dot(light_normal).max(0.0);
    let area = (width * height).max(1e-4);
    let solid_angle = (area * ldl) / (dist_sq + area / PI);
    nits * ndl * solid_angle
}

/// Photometric IES 1D vertical candela profile (normalized 0..180 deg).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IesProfile {
    pub name: String,
    pub samples: Vec<f32>,
}

impl IesProfile {
    pub fn sample(&self, cos_theta: f32) -> f32 {
        if self.samples.is_empty() {
            return 1.0;
        }
        let deg = cos_theta.clamp(-1.0, 1.0).acos().to_degrees();
        let u = (deg / 180.0).clamp(0.0, 1.0) * (self.samples.len() - 1) as f32;
        let i0 = (u.floor() as usize).min(self.samples.len() - 1);
        let i1 = (i0 + 1).min(self.samples.len() - 1);
        let f = u - i0 as f32;
        self.samples[i0] * (1.0 - f) + self.samples[i1] * f
    }
}

// ─── 3. WS03: DDGI Chebyshev Visibility & Spatial Hashed Radiance Cache ──────

/// Majercik et al. (JCGT 2019) Chebyshev upper-bound visibility preventing DDGI light leaking.
pub fn ddgi_chebyshev_visibility(dist: f32, mean_depth: f32, mean_depth_sq: f32) -> f32 {
    if dist <= mean_depth {
        return 1.0;
    }
    let variance = (mean_depth_sq - mean_depth * mean_depth).max(1e-5);
    let diff = dist - mean_depth;
    let p_max = variance / (variance + diff * diff);
    // Crush weak tail to suppress residual leaking through thin walls
    ((p_max - 0.15) / 0.85).clamp(0.0, 1.0).powi(3)
}

/// Spatial Hashed Radiance Cache (inspired by SHARC) for multi-bounce indirect radiance reuse.
#[derive(Debug, Default)]
pub struct SpatialHashedRadianceCache {
    cell_size_m: f32,
    entries: HashMap<(i32, i32, i32, i8), (Vec3, u32)>,
}

impl SpatialHashedRadianceCache {
    pub fn new(cell_size_m: f32) -> Self {
        Self {
            cell_size_m: cell_size_m.max(0.1),
            entries: HashMap::new(),
        }
    }

    fn key(&self, pos: Vec3, normal: Vec3) -> (i32, i32, i32, i8) {
        let inv = 1.0 / self.cell_size_m;
        let ax = normal.x.abs();
        let ay = normal.y.abs();
        let az = normal.z.abs();
        let face: i8 = if ax >= ay && ax >= az {
            if normal.x >= 0.0 { 1 } else { -1 }
        } else if ay >= ax && ay >= az {
            if normal.y >= 0.0 { 2 } else { -2 }
        } else if normal.z >= 0.0 {
            3
        } else {
            -3
        };
        (
            (pos.x * inv).floor() as i32,
            (pos.y * inv).floor() as i32,
            (pos.z * inv).floor() as i32,
            face,
        )
    }

    pub fn accumulate(&mut self, pos: Vec3, normal: Vec3, radiance: Vec3) {
        let k = self.key(pos, normal);
        let entry = self.entries.entry(k).or_insert((Vec3::ZERO, 0));
        let count = (entry.1 + 1).min(64);
        let alpha = 1.0 / count as f32;
        entry.0 = entry.0.lerp(radiance, alpha);
        entry.1 = count;
    }

    pub fn query(&self, pos: Vec3, normal: Vec3) -> Option<Vec3> {
        self.entries.get(&self.key(pos, normal)).map(|(r, _)| *r)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

// ─── 4. WS04: DragonShadows Ultimate (Normal Bias & Cascade Texel Snapping) ──

/// Receiver-plane normal-offset bias eliminating shadow acne & peter panning.
pub fn normal_offset_shadow_bias(ndl: f32, texel_world_size: f32) -> f32 {
    let sin_theta = (1.0 - ndl.clamp(0.0, 1.0).powi(2)).max(0.0).sqrt();
    (texel_world_size * (0.5 + 1.5 * sin_theta)).clamp(0.0005, texel_world_size * 3.0)
}

/// Stabilizes directional CSM frustum center to exact shadow-map texel increments (eliminates swimming).
pub fn snap_shadow_center_to_texels(center_ls: Vec3, world_units_per_texel: f32) -> Vec3 {
    let t = world_units_per_texel.max(1e-5);
    Vec3::new(
        (center_ls.x / t).floor() * t,
        (center_ls.y / t).floor() * t,
        center_ls.z,
    )
}

// ─── 5. WS05: Direct vs Ambient AO Composition (Zero Double-Darkening) ───────

/// Combines direct lighting (unoccluded by SSAO/GTAO!) with multi-bounce GTAO-modulated indirect IBL.
pub fn compose_ao_without_double_darkening(
    direct_radiance: Vec3,
    indirect_diffuse: Vec3,
    gtao_multibounce: Vec3,
) -> Vec3 {
    direct_radiance + indirect_diffuse * gtao_multibounce
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ws01_to_ws05_linear_hdr_lighting_ddgi_shadows_and_ao_invariants() {
        // WS01: Exact sRGB round-trip < 1e-5 & NaN sanitization
        for i in 0..=10 {
            let s = i as f32 / 10.0;
            let rt = linear_to_srgb_exact(srgb_to_linear_exact(s));
            assert!((rt - s).abs() < 1e-5);
        }
        let (clean, had_nan) = sanitize_hdr_linear(Vec3::new(f32::NAN, 100_000.0, -5.0));
        assert!(had_nan);
        assert_eq!(clean, Vec3::new(0.0, 65_000.0, 0.0));

        // WS02: Physical units & LTC area light
        let cd = lumens_to_radiant_intensity(PhysicalLightShape::Point, 1256.637, 0.0);
        assert!((cd - 100.0).abs() < 0.1);
        let irr = eval_rect_area_light_irradiance(
            Vec3::ZERO, Vec3::Y, Vec3::new(0.0, 2.0, 0.0), -Vec3::Y, 2.0, 1.0, 500.0,
        );
        assert!(irr > 100.0);

        // WS03: DDGI Chebyshev blocks leaked probe behind wall & SHRC caches radiance
        assert_eq!(ddgi_chebyshev_visibility(2.0, 3.0, 9.0), 1.0);
        assert!(ddgi_chebyshev_visibility(5.0, 2.0, 4.01) < 0.01);
        let mut shrc = SpatialHashedRadianceCache::new(0.5);
        shrc.accumulate(Vec3::new(1.1, 0.2, 0.3), Vec3::Y, Vec3::new(0.8, 0.2, 0.1));
        assert!(shrc.query(Vec3::new(1.2, 0.3, 0.4), Vec3::Y).is_some());

        // WS04: Normal-offset bias & cascade snapping
        assert!(normal_offset_shadow_bias(0.1, 0.02) > normal_offset_shadow_bias(0.95, 0.02));
        let snapped = snap_shadow_center_to_texels(Vec3::new(1.27, -0.83, 5.0), 0.25);
        assert_eq!(snapped, Vec3::new(1.25, -1.0, 5.0));

        // WS05: Direct sunlight is never darkened by ambient GTAO
        let composed = compose_ao_without_double_darkening(
            Vec3::splat(10.0), Vec3::splat(1.0), Vec3::splat(0.2),
        );
        assert!((composed.x - 10.2).abs() < 1e-5);
    }
}
