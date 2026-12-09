//! Mandato 22.01 — DragonLighting Ultimate: Physically Coherent Light Evaluation,
//! Photometric Units (Lux/Lumen/Candela/Nits), Kelvin Temperature & Smooth Inverse-Square Attenuation.

use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PhotometricUnit {
    #[default]
    Unitless,
    Lux,
    Lumen,
    Candela,
    Nits,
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
    let to_lin = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    [to_lin(r), to_lin(g), to_lin(b)]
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

/// Smoothly windowed inverse-square attenuation (Karis 2013 / Frostbite):
/// `1 / max(d^2, r_min^2) * clamp(1 - (d/R)^4, 0, 1)^2` — zero singularity at d=0 and C1-smooth at d=R.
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
        let d65 = kelvin_to_linear_rgb(6500.0);
        let cool = kelvin_to_linear_rgb(10000.0);
        assert!(warm[0] > warm[2] * 2.0, "2800K must be warm amber: {warm:?}");
        assert!((d65[0] - d65[2]).abs() < 0.12, "6500K must be near neutral: {d65:?}");
        assert!(cool[2] > cool[0], "10000K must be cool blue: {cool:?}");

        // Inverse-square law: doubling distance quarters intensity (away from radius window)
        let a1 = smooth_inverse_square_attenuation(2.0, 100.0, 0.05);
        let a2 = smooth_inverse_square_attenuation(4.0, 100.0, 0.05);
        let ratio = a1 / a2;
        assert!((ratio - 4.0).abs() < 0.05, "1/d^2 ratio must be ~4.0, got {ratio}");
        assert_eq!(smooth_inverse_square_attenuation(100.0, 100.0, 0.05), 0.0);
        assert!(a1.is_finite() && a2.is_finite());

        // Photometric units
        let cd = photometric_to_candela(1256.637, PhotometricUnit::Lumen, 1.0);
        assert!((cd - 100.0).abs() < 0.1, "1256.6 lm == 100 cd, got {cd}");
    }
}
