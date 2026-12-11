//! Mandato 29 §15 — DragonTransparency: Weighted Blended Order-Independent Transparency
//! (McGuire & Bavoil 2013) for overlapping glass, holograms, energy shields, and smoke layers.

use glam::Vec3;

/// McGuire & Bavoil 2013 depth-weighted OIT weight function.
#[inline]
pub fn wboit_weight(alpha: f32, linear_depth_z: f32) -> f32 {
    let a = alpha.clamp(0.0, 1.0);
    let z = linear_depth_z.max(0.01);
    let w = a * (1e-2f32.max(1e3 * (1.0 - (z / 200.0).clamp(0.0, 0.99)).powi(3))).min(3e3);
    w.clamp(1e-4, 3e3)
}

/// CPU reference of Weighted Blended OIT accumulation & resolve over an unordered set of layers
/// `[(rgb, alpha, depth_z)]` composited onto `opaque_bg`.
pub fn composite_wboit_layers(layers: &[(Vec3, f32, f32)], opaque_bg: Vec3) -> Vec3 {
    let mut accum_rgb = Vec3::ZERO;
    let mut accum_w = 0.0f32;
    let mut revealage = 1.0f32;

    for &(rgb, alpha, depth_z) in layers {
        let a = alpha.clamp(0.0, 1.0);
        let w = wboit_weight(a, depth_z);
        accum_rgb += rgb * a * w;
        accum_w += a * w;
        revealage *= 1.0 - a;
    }

    if accum_w <= 1e-5 {
        return opaque_bg;
    }
    let avg_col = accum_rgb / accum_w;
    avg_col * (1.0 - revealage) + opaque_bg * revealage
}

/// Mandato 31 WS17: Colored Glass Beer-Lambert Optical Transmission + Fresnel Energy Split +
/// Rough Refraction Cone Radius + 4x4 Bayer Alpha-to-Coverage Dither Threshold.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassTransmissionSample {
    pub reflected_weight: f32,
    pub transmitted_tint: Vec3,
    pub rough_refraction_cone_rad: f32,
}

pub fn evaluate_glass_beer_lambert_transmission(
    cos_incident: f32,
    ior: f32,
    roughness: f32,
    absorption_sigma_rgb: Vec3,
    thickness_m: f32,
) -> GlassTransmissionSample {
    let eta = ior.clamp(1.0, 2.6);
    let f0 = ((1.0 - eta) / (1.0 + eta)).powi(2);
    let fresnel = (f0 + (1.0 - f0) * (1.0 - cos_incident.clamp(0.0, 1.0)).powi(5)).clamp(0.0, 1.0);
    let d = thickness_m.max(0.0);
    let beer = Vec3::new(
        (-absorption_sigma_rgb.x.max(0.0) * d).exp(),
        (-absorption_sigma_rgb.y.max(0.0) * d).exp(),
        (-absorption_sigma_rgb.z.max(0.0) * d).exp(),
    );
    let cone = roughness.clamp(0.0, 1.0).powi(2) * (eta - 1.0) * 0.65;
    GlassTransmissionSample {
        reflected_weight: fresnel,
        transmitted_tint: beer * (1.0 - fresnel),
        rough_refraction_cone_rad: cone,
    }
}

/// Deterministic 4x4 Bayer Alpha-to-Coverage threshold (`WS17`) preventing hard staircase cutout edges on foliage/hair.
#[inline]
pub fn alpha_to_coverage_bayer4x4(px: u32, py: u32, alpha: f32) -> bool {
    const BAYER: [f32; 16] = [
        0.0 / 16.0,
        8.0 / 16.0,
        2.0 / 16.0,
        10.0 / 16.0,
        12.0 / 16.0,
        4.0 / 16.0,
        14.0 / 16.0,
        6.0 / 16.0,
        3.0 / 16.0,
        11.0 / 16.0,
        1.0 / 16.0,
        9.0 / 16.0,
        15.0 / 16.0,
        7.0 / 16.0,
        13.0 / 16.0,
        5.0 / 16.0,
    ];
    let t = BAYER[((py & 3) * 4 + (px & 3)) as usize] + 0.03125;
    alpha >= t
}

/// WGSL compute shader for Weighted Blended OIT verification (validated via naga).
pub const WBOIT_RESOLVE_WGSL: &str = r#"
struct OitCase {
    layer0_rgba: vec4<f32>,
    layer1_rgba: vec4<f32>,
    depths_bg_r: vec4<f32>, // x = z0, y = z1, z = bg.r, w = bg.g
    bg_b_pad: vec4<f32>,    // x = bg.b
    out_rgb: vec4<f32>,
};

@group(0) @binding(0) var<storage, read_write> cases: array<OitCase>;

fn oit_w(a: f32, z: f32) -> f32 {
    let t = 1.0 - clamp(z / 200.0, 0.0, 0.99);
    let raw = a * clamp(1000.0 * t * t * t, 0.01, 3000.0);
    return clamp(raw, 0.0001, 3000.0);
}

@compute @workgroup_size(64)
fn wboit_resolve_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&cases)) { return; }
    let c = cases[id.x];
    let a0 = clamp(c.layer0_rgba.a, 0.0, 1.0);
    let a1 = clamp(c.layer1_rgba.a, 0.0, 1.0);
    let w0 = oit_w(a0, max(c.depths_bg_r.x, 0.01));
    let w1 = oit_w(a1, max(c.depths_bg_r.y, 0.01));
    let accum_rgb = c.layer0_rgba.rgb * a0 * w0 + c.layer1_rgba.rgb * a1 * w1;
    let accum_w = a0 * w0 + a1 * w1;
    let rev = (1.0 - a0) * (1.0 - a1);
    let bg = vec3<f32>(c.depths_bg_r.z, c.depths_bg_r.w, c.bg_b_pad.x);
    let col = select(bg, (accum_rgb / max(accum_w, 1e-5)) * (1.0 - rev) + bg * rev, accum_w > 1e-5);
    cases[id.x].out_rgb = vec4<f32>(col, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};

    #[test]
    fn wboit_is_order_independent_and_compiles_to_spirv() {
        let spv = compile_wgsl_to_spirv(
            WBOIT_RESOLVE_WGSL,
            "wboit_resolve_main",
            ShaderStage::Compute,
        )
        .expect("WBOIT_RESOLVE_WGSL must compile via naga");
        assert!(!spv.is_empty());

        let l0 = (Vec3::new(1.0, 0.2, 0.2), 0.5, 5.0);
        let l1 = (Vec3::new(0.2, 0.4, 1.0), 0.4, 12.0);
        let bg = Vec3::new(0.1, 0.1, 0.1);
        let ab = composite_wboit_layers(&[l0, l1], bg);
        let ba = composite_wboit_layers(&[l1, l0], bg);
        assert!(
            (ab - ba).length() < 1e-6,
            "WBOIT must be strictly order-independent: {ab:?} vs {ba:?}"
        );
    }
}
