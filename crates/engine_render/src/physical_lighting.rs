//! Mandato 22.01 / 22.01B — DragonLighting Ultimate: Physically Coherent Light Evaluation,
//! Photometric Units (Lux/Lumen/Candela/Nits), Kelvin Temperature & Smooth Inverse-Square Attenuation.
//!
//! Runtime-integrated into both the Vulkan Raster pipeline (`shaders.rs` + `render_frame.rs`)
//! and the Hardware RTX pipeline (`rtx_production.rs`).

use engine_core::world::{LightComponent, LightKind, LightPhotometricUnit};
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Reference calibration for Directional Lux -> scene linear illuminance scale.
/// 100,000 Lux (direct midday sun) -> 4.0 scene irradiance; 50,000 Lux -> 2.0; 10,000 Lux -> 0.4.
pub const DIRECTIONAL_LUX_SCALE: f32 = 1.0 / 25_000.0;

/// Reference calibration for Candela -> scene linear luminous intensity scale.
/// 100 Candela (~1256 lm isotropic bulb) -> 1.0 scene irradiance at 1.0 m (`1/d²`).
pub const CANDELA_TO_SCENE_SCALE: f32 = 1.0 / 100.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PhotometricUnit {
    #[default]
    Unitless,
    Lux,
    Lumen,
    Candela,
    Nits,
}

impl From<LightPhotometricUnit> for PhotometricUnit {
    fn from(u: LightPhotometricUnit) -> Self {
        match u {
            LightPhotometricUnit::Unitless => Self::Unitless,
            LightPhotometricUnit::Lux => Self::Lux,
            LightPhotometricUnit::Lumen => Self::Lumen,
            LightPhotometricUnit::Candela => Self::Candela,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PhysicalLightShape {
    Directional,
    #[default]
    Point,
    Spot,
    RectArea,
    DiskArea,
    SphereArea,
    TubeArea,
}

/// Result of evaluating a `LightComponent` for GPU upload (shared by Raster and RTX).
#[derive(Debug, Clone, Copy)]
pub struct EvaluatedLight {
    /// Linear sRGB color (with Kelvin tint applied if `use_temperature == true`).
    pub linear_color: [f32; 3],
    /// sRGB-encoded color (for legacy consumers expecting sRGB input before shader decode).
    pub srgb_color: [f32; 3],
    /// Calibrated GPU intensity (raw legacy intensity if `!physical_mode`, or photometric scene intensity if `physical_mode`).
    pub intensity: f32,
    /// Whether shaders must evaluate Karis/Frostbite `smooth_inverse_square_attenuation` (`true`) or legacy (`false`).
    pub physical_mode: bool,
    /// Clamped physical source radius in meters (`>= 0.05` m).
    pub source_radius: f32,
}

#[inline]
pub fn srgb_to_linear_f32(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn linear_to_srgb_f32(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

/// Converts correlated color temperature in Kelvin `[1500K .. 15000K]` into linear sRGB multiplier
/// using Tanner Helland's Planckian locus approximation + IEC sRGB-to-linear decoding.
pub fn kelvin_to_linear_rgb(kelvin: f32) -> [f32; 3] {
    let temp = kelvin.clamp(1500.0, 15000.0) / 100.0;
    let r = if temp <= 66.0 {
        1.0
    } else {
        (329.698727446 * (temp - 60.0).powf(-0.1332047592) / 255.0).clamp(0.0, 1.0)
    };
    let g = if temp <= 66.0 {
        ((99.4708025861 * temp.ln() - 161.1195681661) / 255.0).clamp(0.0, 1.0)
    } else {
        (288.1221695283 * (temp - 60.0).powf(-0.0755148492) / 255.0).clamp(0.0, 1.0)
    };
    let b = if temp >= 66.0 {
        1.0
    } else if temp <= 19.0 {
        0.0
    } else {
        ((138.5177312231 * (temp - 10.0).ln() - 305.0447927307) / 255.0).clamp(0.0, 1.0)
    };
    [srgb_to_linear_f32(r), srgb_to_linear_f32(g), srgb_to_linear_f32(b)]
}

/// Converts directional illuminance in Lux to scene-calibrated linear radiance scale.
#[inline]
pub fn directional_lux_to_scene_intensity(lux: f32) -> f32 {
    lux.max(0.0) * DIRECTIONAL_LUX_SCALE
}

/// Converts Spot light luminous flux (Lumen) into luminous intensity (Candela)
/// using the exact solid angle of the outer cone: `Omega = 2 * PI * (1 - cos(theta_outer))`.
#[inline]
pub fn spot_lumen_to_candela(lumens: f32, outer_cone_deg: f32) -> f32 {
    let val = lumens.max(0.0);
    let cos_outer = outer_cone_deg.clamp(2.0, 89.5).to_radians().cos();
    let solid_angle = (2.0 * std::f32::consts::PI * (1.0 - cos_outer)).max(1e-4);
    val / solid_angle
}

/// Converts photometric intensity to luminous intensity (candela-equivalent) for inverse-square evaluation.
pub fn photometric_to_candela(intensity: f32, unit: PhotometricUnit, area_m2: f32) -> f32 {
    let val = intensity.max(0.0);
    match unit {
        PhotometricUnit::Unitless => val,
        PhotometricUnit::Candela => val,
        PhotometricUnit::Lumen => val / (4.0 * std::f32::consts::PI),
        PhotometricUnit::Lux => val,
        PhotometricUnit::Nits => val * area_m2.max(0.01),
    }
}

/// Evaluates a `LightComponent` into calibrated linear color & intensity for Raster and RTX shaders.
/// - When `physical_mode == false`, preserves legacy intensity unchanged (100% backwards-compatible).
/// - When `use_temperature == true`, multiplies linear RGB by `kelvin_to_linear_rgb(color_temperature_k)`
///   even in legacy mode so Kelvin editing works smoothly across all lights.
pub fn evaluate_light_component(lc: &LightComponent) -> EvaluatedLight {
    let base_lin = [
        srgb_to_linear_f32(lc.color[0]),
        srgb_to_linear_f32(lc.color[1]),
        srgb_to_linear_f32(lc.color[2]),
    ];
    let linear_color = if lc.use_temperature {
        let kt = kelvin_to_linear_rgb(lc.color_temperature_k);
        [base_lin[0] * kt[0], base_lin[1] * kt[1], base_lin[2] * kt[2]]
    } else {
        base_lin
    };
    let srgb_color = if lc.use_temperature {
        [
            linear_to_srgb_f32(linear_color[0]),
            linear_to_srgb_f32(linear_color[1]),
            linear_to_srgb_f32(linear_color[2]),
        ]
    } else {
        lc.color
    };

    let raw = lc.intensity.max(0.0);
    let intensity = if !lc.physical_mode {
        raw
    } else {
        match lc.kind {
            LightKind::Directional | LightKind::SkyLight => match lc.photometric_unit {
                LightPhotometricUnit::Lux => directional_lux_to_scene_intensity(raw),
                _ => raw,
            },
            LightKind::Point => match lc.photometric_unit {
                LightPhotometricUnit::Unitless => raw,
                LightPhotometricUnit::Candela => raw * CANDELA_TO_SCENE_SCALE,
                LightPhotometricUnit::Lumen => {
                    photometric_to_candela(raw, PhotometricUnit::Lumen, 1.0) * CANDELA_TO_SCENE_SCALE
                }
                LightPhotometricUnit::Lux => raw,
            },
            LightKind::Spot => match lc.photometric_unit {
                LightPhotometricUnit::Unitless => raw,
                LightPhotometricUnit::Candela => raw * CANDELA_TO_SCENE_SCALE,
                LightPhotometricUnit::Lumen => {
                    spot_lumen_to_candela(raw, lc.outer_cone_deg) * CANDELA_TO_SCENE_SCALE
                }
                LightPhotometricUnit::Lux => raw,
            },
            LightKind::Rect => match lc.photometric_unit {
                LightPhotometricUnit::Unitless => raw,
                LightPhotometricUnit::Candela => raw * CANDELA_TO_SCENE_SCALE,
                LightPhotometricUnit::Lumen => {
                    // Lambertian hemisphere emitter: Omega_eff = PI
                    (raw / std::f32::consts::PI) * CANDELA_TO_SCENE_SCALE
                }
                LightPhotometricUnit::Lux => raw,
            },
        }
    };

    EvaluatedLight {
        linear_color,
        srgb_color,
        intensity: if intensity.is_finite() { intensity } else { 0.0 },
        physical_mode: lc.physical_mode,
        source_radius: lc.source_radius.clamp(0.05, 5.0),
    }
}

/// Smoothly windowed inverse-square attenuation (Karis 2013 / Frostbite):
/// `1 / max(d^2, r_min^2) * clamp(1 - (d/R)^4, 0, 1)^2` — zero singularity at d=0 and C1-smooth at d=R.
/// Identical formula is implemented in WGSL in both `shaders.rs` and `rtx_production.rs`.
#[inline]
pub fn smooth_inverse_square_attenuation(distance: f32, radius: f32, source_radius: f32) -> f32 {
    let d = distance.max(0.0);
    let r = radius.max(0.05);
    if d >= r {
        return 0.0;
    }
    let ratio = d / r;
    let ratio2 = ratio * ratio;
    let window = (1.0 - ratio2 * ratio2).clamp(0.0, 1.0);
    let min_d2 = (source_radius.max(0.05)).powi(2);
    (window * window) / (d * d).max(min_d2)
}

/// Evaluates Spot light angular cone attenuation with smoothstep between outer and inner cone.
#[inline]
pub fn spot_cone_attenuation(light_to_frag_dir: Vec3, spot_forward: Vec3, inner_deg: f32, outer_deg: f32) -> f32 {
    let cos_ang = light_to_frag_dir.normalize_or_zero().dot(spot_forward.normalize_or_zero());
    let cos_inner = inner_deg.clamp(1.0, 89.0).to_radians().cos();
    let cos_outer = outer_deg.clamp(inner_deg + 0.5, 89.5).to_radians().cos();
    let t = ((cos_ang - cos_outer) / (cos_inner - cos_outer).max(1e-4)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kelvin_temperature_and_inverse_square_physics() {
        let warm = kelvin_to_linear_rgb(2800.0);
        let neutral_warm = kelvin_to_linear_rgb(4500.0);
        let d65 = kelvin_to_linear_rgb(6500.0);
        let cool = kelvin_to_linear_rgb(10000.0);
        assert!(warm[0] > warm[2] * 2.0, "2800K must be warm amber: {warm:?}");
        assert!(neutral_warm[0] > neutral_warm[2], "4500K must be slightly warm: {neutral_warm:?}");
        assert!((d65[0] - d65[2]).abs() < 0.12, "6500K must be near neutral: {d65:?}");
        assert!(cool[2] > cool[0], "10000K must be cool blue: {cool:?}");

        // Inverse-square law at 1, 2, 4, 8 meters (large radius R=200m so window ~1)
        let a1 = smooth_inverse_square_attenuation(1.0, 200.0, 0.05);
        let a2 = smooth_inverse_square_attenuation(2.0, 200.0, 0.05);
        let a4 = smooth_inverse_square_attenuation(4.0, 200.0, 0.05);
        let a8 = smooth_inverse_square_attenuation(8.0, 200.0, 0.05);
        assert!((a1 / a2 - 4.0).abs() < 0.01, "1m/2m ratio must be ~4.0, got {}", a1 / a2);
        assert!((a2 / a4 - 4.0).abs() < 0.01, "2m/4m ratio must be ~4.0, got {}", a2 / a4);
        assert!((a4 / a8 - 4.0).abs() < 0.02, "4m/8m ratio must be ~4.0, got {}", a4 / a8);

        // Continuity at radius boundary & singularity safety at d=0
        let eps_before = smooth_inverse_square_attenuation(9.999, 10.0, 0.05);
        let at_rad = smooth_inverse_square_attenuation(10.0, 10.0, 0.05);
        let at_zero = smooth_inverse_square_attenuation(0.0, 10.0, 0.05);
        assert!(eps_before < 1e-6 && at_rad == 0.0, "must be C1 continuous at radius: {eps_before}");
        assert!(at_zero.is_finite() && at_zero > 0.0, "d=0 must be finite: {at_zero}");

        // Photometric units: Point vs Spot solid angle vs Directional Lux
        let cd = photometric_to_candela(1256.637, PhotometricUnit::Lumen, 1.0);
        assert!((cd - 100.0).abs() < 0.1, "1256.6 lm isotropic == 100 cd, got {cd}");
        let spot_cd = spot_lumen_to_candela(1256.637, 30.0);
        assert!(spot_cd > cd * 5.0, "focused 30 deg spot must have much higher candela than isotropic: {spot_cd}");
        assert!((directional_lux_to_scene_intensity(100_000.0) - 4.0).abs() < 1e-4);
    }

    #[test]
    fn test_spot_cone_and_light_component_persistence_roundtrip() {
        let fwd = Vec3::NEG_Y;
        assert!((spot_cone_attenuation(Vec3::NEG_Y, fwd, 15.0, 35.0) - 1.0).abs() < 1e-5);
        let mid_dir = Vec3::new(25.0_f32.to_radians().sin(), -25.0_f32.to_radians().cos(), 0.0);
        let mid_att = spot_cone_attenuation(mid_dir, fwd, 15.0, 35.0);
        assert!(mid_att > 0.1 && mid_att < 0.9, "mid-cone must smoothly fall off: {mid_att}");
        let out_dir = Vec3::new(45.0_f32.to_radians().sin(), -45.0_f32.to_radians().cos(), 0.0);
        assert_eq!(spot_cone_attenuation(out_dir, fwd, 15.0, 35.0), 0.0);

        // Legacy JSON (without new fields) must deserialize safely with physical_mode == false
        let legacy_json = r#"{"kind":"Point","color":[1.0,0.8,0.6],"intensity":3.5,"radius":12.0,"inner_cone_deg":25.0,"outer_cone_deg":40.0,"rect_width":2.0,"rect_height":1.0,"cast_shadows":true}"#;
        let legacy_lc: LightComponent = serde_json::from_str(legacy_json).expect("legacy json deserialize");
        assert!(!legacy_lc.physical_mode);
        assert!(!legacy_lc.use_temperature);
        assert_eq!(legacy_lc.photometric_unit, LightPhotometricUnit::Unitless);
        let eval_leg = evaluate_light_component(&legacy_lc);
        assert!(!eval_leg.physical_mode);
        assert!((eval_leg.intensity - 3.5).abs() < 1e-5);

        // Physical JSON roundtrip
        let phys_lc = LightComponent::spot([1.0, 1.0, 1.0], 2000.0, 20.0, 18.0, 36.0)
            .with_physical(LightPhotometricUnit::Lumen, 2000.0)
            .with_temperature(2800.0)
            .with_source_radius(0.1);
        let ser = serde_json::to_string(&phys_lc).unwrap();
        let de: LightComponent = serde_json::from_str(&ser).unwrap();
        assert!(de.physical_mode && de.use_temperature);
        assert_eq!(de.photometric_unit, LightPhotometricUnit::Lumen);
        assert!((de.color_temperature_k - 2800.0).abs() < 1e-4);
        assert!((de.source_radius - 0.1).abs() < 1e-4);
        let eval_phys = evaluate_light_component(&de);
        assert!(eval_phys.physical_mode);
        assert!(eval_phys.linear_color[0] > eval_phys.linear_color[2] * 2.0);
        assert!(eval_phys.intensity > 0.0 && eval_phys.intensity.is_finite());
    }
}
