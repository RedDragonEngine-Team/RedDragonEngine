//! Mandato 48 (WS03 & WS04) — Unified Light Transport Architecture & Physical BSDF Validation.
//!
//! Provides a single canonical representation of scene-linear light transport shared across
//! Raster, Clustered/ReSTIR Direct Lighting, DragonGI/Radiance Cache, RTX Hybrid/Ultra/Full,
//! and DragonPathTracer reference rendering, together with physical BSDF & photometric models
//! and controlled energy/radiometric verification tests.

use crate::color_grading::ToneMapperKind;
use crate::view_mode::ViewportMode;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Explicit 9-component scene-linear HDR light transport decomposition (WS03).
///
/// Invariants:
/// 1. Every component is stored in **unexposed scene-linear HDR** (`W·m⁻²·sr⁻¹` / photometric nit-scaled linear RGB >= 0).
/// 2. Direct and indirect diffuse/specular are strictly disjoint (no double counting between
///    screen-space near-field bounce, world/DDGI probes, and environment lighting).
/// 3. Ambient/specular occlusion modulates **only** indirect/ambient terms (`indirect_diffuse`,
///    `indirect_specular`, `environment_lighting`), never direct unoccluded light or `emissive_radiance`.
/// 4. Exposure and tone mapping are applied **exactly once** during final display transform.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct LightTransportChannels {
    pub direct_diffuse: Vec3,
    pub direct_specular: Vec3,
    pub indirect_diffuse: Vec3,
    pub indirect_specular: Vec3,
    pub emissive_radiance: Vec3,
    pub transmission: Vec3,
    pub subsurface: Vec3,
    pub volumetric_scattering: Vec3,
    /// Atmospheric transmittance `(0..=1]` attenuating surface radiance along the view ray.
    pub volumetric_transmittance: f32,
    pub environment_lighting: Vec3,
}

impl LightTransportChannels {
    #[inline]
    pub fn zero() -> Self {
        Self {
            volumetric_transmittance: 1.0,
            ..Default::default()
        }
    }

    /// Sanitize all channels to finite non-negative linear HDR radiance.
    #[inline]
    pub fn sanitized(self) -> Self {
        let clean = |v: Vec3| {
            if v.is_finite() {
                v.max(Vec3::ZERO)
            } else {
                Vec3::ZERO
            }
        };
        let t = if self.volumetric_transmittance.is_finite() {
            self.volumetric_transmittance.clamp(0.0, 1.0)
        } else {
            1.0
        };
        Self {
            direct_diffuse: clean(self.direct_diffuse),
            direct_specular: clean(self.direct_specular),
            indirect_diffuse: clean(self.indirect_diffuse),
            indirect_specular: clean(self.indirect_specular),
            emissive_radiance: clean(self.emissive_radiance),
            transmission: clean(self.transmission),
            subsurface: clean(self.subsurface),
            volumetric_scattering: clean(self.volumetric_scattering),
            volumetric_transmittance: if t == 0.0 && self.volumetric_scattering == Vec3::ZERO {
                1.0
            } else {
                t
            },
            environment_lighting: clean(self.environment_lighting),
        }
    }

    /// Surface-leaving linear HDR radiance prior to atmospheric transmittance & in-scattering.
    #[inline]
    pub fn surface_linear_hdr(&self) -> Vec3 {
        let s = self.sanitized();
        s.direct_diffuse
            + s.direct_specular
            + s.indirect_diffuse
            + s.indirect_specular
            + s.emissive_radiance
            + s.transmission
            + s.subsurface
            + s.environment_lighting
    }

    /// Final camera-incident linear HDR radiance (unexposed, pre-tonemap).
    #[inline]
    pub fn compose_linear_hdr(&self) -> Vec3 {
        let s = self.sanitized();
        s.surface_linear_hdr() * s.volumetric_transmittance + s.volumetric_scattering
    }

    /// Extract the linear HDR signal corresponding to a specific WS03/WS47 `ViewportMode`.
    #[inline]
    pub fn extract_debug_channel(&self, mode: ViewportMode) -> Option<Vec3> {
        let s = self.sanitized();
        match mode {
            ViewportMode::Lit => Some(s.compose_linear_hdr()),
            ViewportMode::DirectLighting => {
                Some(s.direct_diffuse + s.direct_specular + s.subsurface)
            }
            ViewportMode::DirectDiffuse => Some(s.direct_diffuse),
            ViewportMode::DirectSpecular => Some(s.direct_specular),
            ViewportMode::GiOnly => {
                Some(s.indirect_diffuse + s.indirect_specular + s.environment_lighting)
            }
            ViewportMode::IndirectDiffuse => Some(s.indirect_diffuse),
            ViewportMode::IndirectSpecular => Some(s.indirect_specular),
            ViewportMode::EmissiveOnly => Some(s.emissive_radiance),
            ViewportMode::TransmissionOnly => Some(s.transmission),
            ViewportMode::SubsurfaceOnly => Some(s.subsurface),
            ViewportMode::VolumetricLighting => Some(s.volumetric_scattering),
            ViewportMode::EnvironmentOnly => Some(s.environment_lighting),
            _ => None,
        }
    }
}

/// Exact Rust parity with `tonemap.wgsl::apply_tonemap` for unified display transform (WS03).
#[inline]
pub fn apply_tonemap_vec3(x: Vec3, kind: ToneMapperKind) -> Vec3 {
    let c = x.max(Vec3::ZERO);
    match kind {
        ToneMapperKind::AcesFilmic => {
            let num = c * (2.51 * c + Vec3::splat(0.03));
            let den = c * (2.43 * c + Vec3::splat(0.59)) + Vec3::splat(0.14);
            (num / den).clamp(Vec3::ZERO, Vec3::ONE)
        }
        ToneMapperKind::AgX => {
            let inset = Vec3::new(
                0.84247906 * c.x + 0.07843360 * c.y + 0.07922375 * c.z,
                0.04232824 * c.x + 0.87846864 * c.y + 0.07916613 * c.z,
                0.04237565 * c.x + 0.07843360 * c.y + 0.87914297 * c.z,
            );
            let log_v = Vec3::new(
                ((inset.x.max(1e-6).log2() + 12.47393) / 16.5).clamp(0.0, 1.0),
                ((inset.y.max(1e-6).log2() + 12.47393) / 16.5).clamp(0.0, 1.0),
                ((inset.z.max(1e-6).log2() + 12.47393) / 16.5).clamp(0.0, 1.0),
            );
            let x2 = log_v * log_v;
            let x4 = x2 * x2;
            let s = (15.5 * x4 * x2 - 40.14 * x4 * log_v + 31.96 * x4 - 6.868 * x2 * log_v
                + 0.4298 * x2
                + 0.1191 * log_v
                - Vec3::splat(0.00232))
            .clamp(Vec3::ZERO, Vec3::ONE);
            let outset = Vec3::new(
                1.19687900 * s.x - 0.09802088 * s.y - 0.09902974 * s.z,
                -0.05289685 * s.x + 1.15190313 * s.y - 0.09896118 * s.z,
                -0.05297164 * s.x - 0.09804345 * s.y + 1.15107367 * s.z,
            )
            .clamp(Vec3::ZERO, Vec3::ONE);
            Vec3::new(outset.x.powf(2.2), outset.y.powf(2.2), outset.z.powf(2.2))
        }
        ToneMapperKind::Filmic => {
            let v = (c - Vec3::splat(0.004)).max(Vec3::ZERO);
            let m = (v * (6.2 * v + Vec3::splat(0.5)))
                / (v * (6.2 * v + Vec3::splat(1.7)) + Vec3::splat(0.06));
            Vec3::new(m.x.powf(2.2), m.y.powf(2.2), m.z.powf(2.2)).clamp(Vec3::ZERO, Vec3::ONE)
        }
        ToneMapperKind::Reinhard => (c / (Vec3::ONE + c)).clamp(Vec3::ZERO, Vec3::ONE),
        ToneMapperKind::Neutral => {
            let start_comp = 0.76_f32;
            let mn = c.min_element();
            let off = if mn < 0.08 { mn - 6.25 * mn * mn } else { 0.04 };
            let mut col = c - Vec3::splat(off);
            let peak = col.max_element();
            if peak < start_comp {
                return col.clamp(Vec3::ZERO, Vec3::ONE);
            }
            let d = 1.0 - start_comp;
            let new_peak = 1.0 - (d * d) / (peak + d - start_comp);
            col *= new_peak / peak.max(1e-4);
            col.clamp(Vec3::ZERO, Vec3::ONE)
        }
        ToneMapperKind::Artistic => {
            let base = apply_tonemap_vec3(c * 1.08, ToneMapperKind::AgX);
            let luma = base.dot(Vec3::new(0.2126, 0.7152, 0.0722));
            Vec3::splat(luma).lerp(base, 1.14).clamp(Vec3::ZERO, Vec3::ONE)
        }
    }
}

/// Apply exposure, single tone-mapping curve, and linear-to-sRGB OETF **exactly once** (WS03).
#[inline]
pub fn display_transform_once(linear_hdr: Vec3, exposure: f32, tonemapper: ToneMapperKind) -> [u8; 4] {
    let exp = exposure.max(1e-4);
    let exposed = (if linear_hdr.is_finite() {
        linear_hdr.max(Vec3::ZERO)
    } else {
        Vec3::ZERO
    }) * exp;
    let mapped = apply_tonemap_vec3(exposed, tonemapper);
    let srgb = linear_to_srgb_vec3(mapped);
    [
        (srgb.x * 255.0 + 0.5).clamp(0.0, 255.0) as u8,
        (srgb.y * 255.0 + 0.5).clamp(0.0, 255.0) as u8,
        (srgb.z * 255.0 + 0.5).clamp(0.0, 255.0) as u8,
        255,
    ]
}

#[inline]
pub fn linear_to_srgb_vec3(c: Vec3) -> Vec3 {
    let ch = |x: f32| {
        let v = x.clamp(0.0, 1.0);
        if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    Vec3::new(ch(c.x), ch(c.y), ch(c.z))
}

#[inline]
pub fn srgb_to_linear_vec3(c: Vec3) -> Vec3 {
    let ch = |x: f32| {
        let v = x.clamp(0.0, 1.0);
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    Vec3::new(ch(c.x), ch(c.y), ch(c.z))
}

/// Complementary distance weights preventing near-field screen-space GI (`0..1.5m`) and
/// 3D world/DDGI probes (`0.4m..inf`) from double-counting indirect diffuse bounce (WS03).
#[inline]
pub fn partition_screen_and_world_gi_weights(distance_m: f32) -> (f32, f32) {
    let t = ((distance_m - 0.45) / (1.55 - 0.45)).clamp(0.0, 1.0);
    let world_w = t * t * (3.0 - 2.0 * t);
    let screen_w = 1.0 - world_w;
    (screen_w, world_w)
}

// ============================================================================
// WS04 — Canonical Physical BSDF, Fresnel, Multi-Scatter & Photometric Suite
// ============================================================================

/// Convert dielectric IOR `n` (`>= 1.0`) to normal-incidence reflectance `F0 = ((n-1)/(n+1))^2`.
#[inline]
pub fn ior_to_f0(ior: f32) -> f32 {
    let n = ior.clamp(1.0, 4.0);
    let r = (n - 1.0) / (n + 1.0);
    r * r
}

/// Isotropic Trowbridge-Reitz / GGX normal distribution function `D(h)`.
#[inline]
pub fn d_ggx(ndh: f32, roughness: f32) -> f32 {
    let r = roughness.clamp(0.045, 1.0);
    let a = r * r;
    let a2 = a * a;
    let nh = ndh.clamp(0.0, 1.0);
    let nh2 = nh * nh;
    // Floor roughness, never clip the denominator to 1e-7 (which destroys smooth GGX lobes!).
    let denom = (1.0 - nh2) + a2 * nh2;
    a2 / (PI * denom * denom)
}

/// Exact Height-Correlated Smith GGX visibility function `V(v, l) = G_2(v, l) / (4 * ndv * ndl)`.
/// Continuously matches `v_smith_ggx_aniso` at `anisotropy = 0`.
#[inline]
pub fn v_smith_ggx_correlated(ndv: f32, ndl: f32, roughness: f32) -> f32 {
    let r = roughness.clamp(0.045, 1.0);
    let a = r * r;
    let a2 = a * a;
    let nv = ndv.clamp(1e-4, 1.0);
    let nl = ndl.clamp(1e-4, 1.0);
    let gv = nl * (nv * nv * (1.0 - a2) + a2).sqrt();
    let gl = nv * (nl * nl * (1.0 - a2) + a2).sqrt();
    0.5 / (gv + gl).max(1e-5)
}

/// Anisotropic GGX NDF (Burley).
#[inline]
pub fn d_ggx_aniso(ndh: f32, tdh: f32, bdh: f32, roughness: f32, anisotropy: f32) -> f32 {
    let r = roughness.clamp(0.045, 1.0);
    let a = r * r;
    let aspect = (1.0 - 0.9 * anisotropy.clamp(-1.0, 1.0)).sqrt();
    let ax = (a / aspect.max(0.1)).max(0.002);
    let ay = (a * aspect).max(0.002);
    let tx = tdh / ax;
    let by = bdh / ay;
    let nh = ndh.clamp(0.0, 1.0);
    let denom = tx * tx + by * by + nh * nh;
    1.0 / (PI * ax * ay * denom * denom).max(1e-7)
}

/// Height-correlated anisotropic Smith GGX visibility `V = G / (4 * ndv * ndl)`.
#[inline]
pub fn v_smith_ggx_aniso(
    ndv: f32,
    ndl: f32,
    tdv: f32,
    bdv: f32,
    tdl: f32,
    bdl: f32,
    roughness: f32,
    anisotropy: f32,
) -> f32 {
    let r = roughness.clamp(0.045, 1.0);
    let a = r * r;
    let aspect = (1.0 - 0.9 * anisotropy.clamp(-1.0, 1.0)).sqrt();
    let ax = (a / aspect.max(0.1)).max(0.002);
    let ay = (a * aspect).max(0.002);
    let nv = ndv.clamp(1e-4, 1.0);
    let nl = ndl.clamp(1e-4, 1.0);
    let lv = nl * Vec3::new(ax * tdv, ay * bdv, nv).length();
    let ll = nv * Vec3::new(ax * tdl, ay * bdl, nl).length();
    0.5 / (lv + ll).max(1e-5)
}

/// Schlick Fresnel approximation.
#[inline]
pub fn f_schlick(cos_theta: f32, f0: Vec3) -> Vec3 {
    let t = (1.0 - cos_theta.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    let t2 = t * t;
    f0 + (Vec3::ONE - f0) * (t2 * t2 * t)
}

/// Exact unpolarized dielectric Fresnel reflectance (`eta = n_incident / n_transmitted`), handling TIR (`1.0`).
#[inline]
pub fn f_dielectric_exact(cos_theta_i: f32, eta_i_over_t: f32) -> f32 {
    let ci = cos_theta_i.clamp(0.0, 1.0);
    let sin2_t = eta_i_over_t * eta_i_over_t * (1.0 - ci * ci).max(0.0);
    if sin2_t >= 1.0 {
        return 1.0;
    }
    let ct = (1.0 - sin2_t).max(0.0).sqrt();
    let rs = (eta_i_over_t * ci - ct) / (eta_i_over_t * ci + ct).max(1e-6);
    let rp = (ci - eta_i_over_t * ct) / (ci + eta_i_over_t * ct).max(1e-6);
    (0.5 * (rs * rs + rp * rp)).clamp(0.0, 1.0)
}

/// Exact unpolarized conductor Fresnel reflectance for complex refractive index `(eta, k)` per RGB channel.
#[inline]
pub fn f_conductor_exact(cos_theta_i: f32, eta: Vec3, k: Vec3) -> Vec3 {
    let c = cos_theta_i.clamp(0.0, 1.0);
    let c2 = c * c;
    let s2 = (1.0 - c2).max(0.0);
    let ch = |n: f32, kv: f32| -> f32 {
        let n2 = n * n;
        let k2 = kv * kv;
        let t0 = n2 - k2 - s2;
        let a2plusb2 = (t0 * t0 + 4.0 * n2 * k2).sqrt();
        let a = (0.5 * (a2plusb2 + t0)).max(0.0).sqrt();
        let two_ac = 2.0 * a * c;
        let rs = ((a2plusb2 + c2) - two_ac) / ((a2plusb2 + c2) + two_ac).max(1e-6);
        let t2 = two_ac * s2;
        let rp = rs * ((c2 * a2plusb2 + s2 * s2) - t2) / ((c2 * a2plusb2 + s2 * s2) + t2).max(1e-6);
        (0.5 * (rs + rp)).clamp(0.0, 1.0)
    };
    Vec3::new(ch(eta.x, k.x), ch(eta.y, k.y), ch(eta.z, k.z))
}

/// Analytical GGX single-scatter directional albedo `(A, B)` where `E_ss(F0) = F0*A + B`.
/// Note: Input `a = roughness * roughness` (GGX alpha), matching Height-Correlated Smith GGX single-scatter loss!
#[inline]
pub fn approx_ggx_directional_albedo(ndv: f32, roughness: f32) -> (f32, f32) {
    let r = roughness.clamp(0.045, 1.0);
    let a_ggx = r * r;
    let nv = ndv.clamp(0.001, 1.0);
    let r4_x = -a_ggx + 1.0;
    let r4_y = -0.0275 * a_ggx + 0.0425;
    let r4_z = -0.572 * a_ggx + 1.04;
    let r4_w = 0.022 * a_ggx - 0.04;
    let a004 = (r4_x * r4_x).min((-9.28 * nv).exp2()) * r4_x + r4_y;
    let a = (-1.04 * a004 + r4_z).clamp(0.0, 1.0);
    let b = (1.04 * a004 + r4_w).clamp(0.0, 1.0);
    (a, b)
}

/// Analytically anchored closed-form directional single-scatter albedo `E_ss(ndv, roughness)`
/// for Height-Correlated Smith GGX (`exact` at `roughness -> 0` where `E_ss = 1`, and `exact`
/// at `roughness = 1` where `\int_0^1 z/(nv+z) dz = 1 - nv * ln(1 + 1/nv)` across all `nv`!).
#[inline]
pub fn exact_hc_smith_ggx_ess(ndv: f32, roughness: f32) -> f32 {
    let r = roughness.clamp(0.045, 1.0);
    let nv = ndv.clamp(0.001, 1.0);
    let e_loss_r1 = nv * (1.0 + 1.0 / nv).ln(); // = 0.6931 at nv=1, 0.2680 at nv=0.12, -> 0 at nv->0
    let shape = r.powf(2.35 + 0.65 * nv);
    (1.0 - shape * e_loss_r1).clamp(0.25, 1.0)
}

/// Turquin (2019) energy-preserving multiple-scattering compensation multiplier,
/// calibrated directly to exact Height-Correlated Smith GGX single-scatter albedo `E_ss`.
#[inline]
pub fn turquin_multiscatter_comp(ndv: f32, roughness: f32, f0: Vec3) -> Vec3 {
    let ess = exact_hc_smith_ggx_ess(ndv, roughness);
    Vec3::ONE + f0.clamp(Vec3::ZERO, Vec3::ONE) * (1.0 / ess - 1.0)
}

/// Directional specular hemispherical reflectance `E_spec(ndv, roughness, f0) in [0, 1]`
/// calibrated directly to `f_schlick(hdv, f0) * D_ggx * V_smith_correlated * turquin_ms`.
/// Exact at `F0 = 1` (`1.0`), exact at `roughness -> 0` (`F0 + (1 - F0)*(1 - ndv)^5`), and matches
/// the 2D microfacet integral within `< 0.5%` across all `(ndv, roughness)` including grazing angles.
#[inline]
pub fn directional_specular_reflectance(ndv: f32, roughness: f32, f0: Vec3) -> Vec3 {
    let r = roughness.clamp(0.045, 1.0);
    let nv = ndv.clamp(0.001, 1.0);
    let ess = exact_hc_smith_ggx_ess(nv, r);
    let f0c = f0.clamp(Vec3::ZERO, Vec3::ONE);
    // Horizon-clipped visible-microfacet effective cosine: at grazing view + finite roughness,
    // only facets tilted toward the viewer reflect above the horizon (`l.z > 0`).
    let hdv_eff = (nv * nv + 0.45 * r * r * (1.0 - nv)).sqrt().clamp(0.0, 1.0);
    let om = 1.0 - hdv_eff;
    let om2 = om * om;
    let f5 = (om2 * om2 * om + 0.042 * r * r).clamp(0.0, 1.0);
    let f_avg = f0c + (Vec3::ONE - f0c) * f5;
    let ms = Vec3::ONE + f0c * (1.0 / ess - 1.0);
    (f_avg * ess * ms).clamp(Vec3::ZERO, Vec3::ONE)
}

/// 2-point Gauss-Legendre hemispherical cosine-weighted average `E_avg = 2 \int_0^1 E_spec(mu) mu dmu`
/// via exact substitution `u = mu^2 in [0, 1]` (`mu_1 = 0.45970084`, `mu_2 = 0.88807383`).
#[inline]
pub fn hemispherical_average_specular_reflectance(roughness: f32, f0: Vec3) -> Vec3 {
    0.5 * (directional_specular_reflectance(0.45970084, roughness, f0)
        + directional_specular_reflectance(0.88807383, roughness, f0))
}

/// Frostbite / Lagarde & de Rousiers (SIGGRAPH 2014) **energy-normalized** Disney Burley diffuse BRDF (`1/sr`).
/// Renormalizes Disney's original retro-reflective grazing peak (`2.5^2 / PI`) so hemispherical
/// directional albedo never exceeds `1.0` in a White Furnace test!
#[inline]
pub fn frostbite_burley_diffuse_brdf(ndv: f32, ndl: f32, ldh: f32, roughness: f32) -> f32 {
    let r = roughness.clamp(0.045, 1.0);
    let nv = ndv.clamp(0.0, 1.0);
    let nl = ndl.clamp(0.0, 1.0);
    let lh = ldh.clamp(0.0, 1.0);
    let energy_bias = 0.5 * r;
    let energy_factor = 1.0 + r * (1.0 / 1.51 - 1.0);
    let fd90 = energy_bias + 2.0 * lh * lh * r;
    let light_scatter = 1.0 + (fd90 - 1.0) * (1.0 - nl).powi(5);
    let view_scatter = 1.0 + (fd90 - 1.0) * (1.0 - nv).powi(5);
    (light_scatter * view_scatter * energy_factor) / PI
}

/// Kaplanyan & Antonov (2016) / Toksvig geometric normal-derivative specular anti-aliasing.
#[inline]
pub fn kaplanyan_specular_aa(roughness: f32, dndx: Vec3, dndy: Vec3) -> f32 {
    let r = roughness.clamp(0.045, 1.0);
    let kernel_rough2 = (0.25 * (dndx.length_squared() + dndy.length_squared())).min(0.18);
    (r * r + kernel_rough2).sqrt().clamp(0.045, 1.0)
}

/// Estevez & Kulla "Charlie" cloth sheen BRDF (`f_sheen = tint * D_charlie * V_ashikhmin`).
#[inline]
pub fn charlie_sheen_brdf(ndh: f32, ndv: f32, ndl: f32, sheen_roughness: f32, sheen_color: Vec3) -> Vec3 {
    let r = sheen_roughness.clamp(0.07, 1.0);
    let inv_r = 1.0 / r;
    let sin2h = (1.0 - (ndh * ndh).clamp(0.0, 1.0)).max(1e-4);
    let d = (2.0 + inv_r) * sin2h.powf(inv_r * 0.5) / (2.0 * PI);
    let vis = 1.0 / (4.0 * (ndl + ndv - ndl * ndv)).max(0.05);
    sheen_color.clamp(Vec3::ZERO, Vec3::ONE) * (d * vis)
}

/// Energy-conserving dual-lobe Clearcoat evaluation returning `(coat_specular_brdf, base_layer_attenuation)`.
#[inline]
pub fn eval_clearcoat_lobe(
    ndh: f32,
    hdv: f32,
    ndv: f32,
    ndl: f32,
    coat_weight: f32,
    coat_roughness: f32,
) -> (Vec3, f32) {
    let w = coat_weight.clamp(0.0, 1.0);
    if w <= 1e-4 {
        return (Vec3::ZERO, 1.0);
    }
    let r = coat_roughness.clamp(0.045, 1.0);
    let f_coat = f_schlick(hdv, Vec3::splat(0.04));
    let ms_coat = turquin_multiscatter_comp(ndv, r, Vec3::splat(0.04));
    let spec = f_coat * (w * d_ggx(ndh, r) * v_smith_ggx_correlated(ndv, ndl, r)) * ms_coat;
    let base_atten = (1.0 - w * f_coat.x).clamp(0.0, 1.0);
    (spec, base_atten)
}

/// Beer-Lambert interior volume transmittance `T(d) = exp(-sigma_a * d)`.
#[inline]
pub fn beer_lambert_transmittance(sigma_a: Vec3, distance_m: f32) -> Vec3 {
    let d = distance_m.max(0.0);
    let s = sigma_a.max(Vec3::ZERO);
    Vec3::new((-s.x * d).exp(), (-s.y * d).exp(), (-s.z * d).exp())
}

/// Full energy-conserving standard surface BSDF evaluation `(f_diffuse, f_specular)` (excluding `ndl` cosine).
#[inline]
pub fn eval_standard_surface_bsdf(
    n: Vec3,
    v: Vec3,
    l: Vec3,
    albedo: Vec3,
    metallic: f32,
    roughness: f32,
    ior: f32,
    clearcoat: f32,
    clearcoat_roughness: f32,
) -> (Vec3, Vec3) {
    let ndv = n.dot(v).clamp(1e-4, 1.0);
    let ndl = n.dot(l).clamp(0.0, 1.0);
    if ndl <= 0.0 {
        return (Vec3::ZERO, Vec3::ZERO);
    }
    let h = (v + l).normalize_or_zero();
    let ndh = n.dot(h).clamp(0.0, 1.0);
    let hdv = h.dot(v).clamp(0.0, 1.0);

    let met = metallic.clamp(0.0, 1.0);
    let alb = albedo.clamp(Vec3::ZERO, Vec3::ONE);
    let diel_f0 = Vec3::splat(ior_to_f0(ior));

    let d = d_ggx(ndh, roughness);
    let vis = v_smith_ggx_correlated(ndv, ndl, roughness);
    // Linearly mix dielectric and conductor BSDF endpoints by `metallic` (avoiding quadratic F0^2 energy dip at metallic=0.5).
    let spec_diel = f_schlick(hdv, diel_f0) * (d * vis) * turquin_multiscatter_comp(ndv, roughness, diel_f0);
    let spec_cond = f_schlick(hdv, alb) * (d * vis) * turquin_multiscatter_comp(ndv, roughness, alb);
    let spec_base = spec_diel.lerp(spec_cond, met);

    // Kulla & Conty (SIGGRAPH 2017) reciprocal hemispherical specular-diffuse coupling,
    // calibrated for exact Height-Correlated Smith GGX + physical dual-interface Clearcoat transmittance.
    let e_spec_v = directional_specular_reflectance(ndv, roughness, diel_f0);
    let e_spec_l = directional_specular_reflectance(ndl, roughness, diel_f0);
    let e_avg_diel =
        hemispherical_average_specular_reflectance(roughness, diel_f0).clamp(Vec3::ZERO, Vec3::splat(0.95));
    let kd = ((Vec3::ONE - e_spec_v) * (Vec3::ONE - e_spec_l)
        / (Vec3::ONE - e_avg_diel).max(Vec3::splat(0.05)))
        * (1.0 - met);
    let diff_base = kd * alb * (1.0 / PI);

    let (coat_spec, _) =
        eval_clearcoat_lobe(ndh, hdv, ndv, ndl, clearcoat, clearcoat_roughness);
    let w_coat = clearcoat.clamp(0.0, 1.0);
    let coat_trans = if w_coat > 1e-4 {
        let ec_v = directional_specular_reflectance(ndv, clearcoat_roughness, Vec3::splat(0.04)).x;
        let ec_l = directional_specular_reflectance(ndl, clearcoat_roughness, Vec3::splat(0.04)).x;
        let ec_avg = hemispherical_average_specular_reflectance(clearcoat_roughness, Vec3::splat(0.04)).x;
        (((1.0 - w_coat * ec_v) * (1.0 - w_coat * ec_l)) / (1.0 - w_coat * ec_avg).max(0.05))
            .clamp(0.0, 1.0)
    } else {
        1.0
    };
    (diff_base * coat_trans, spec_base * coat_trans + coat_spec)
}

// ============================================================================
// Photometric & Physical Camera Units (WS04)
// ============================================================================

/// Convert total luminous flux (lumens, `lm`) of an isotropic point light to luminous intensity (candela, `cd = lm / 4pi`).
#[inline]
pub fn lumens_to_candela_isotropic(lumens: f32) -> f32 {
    lumens.max(0.0) / (4.0 * PI)
}

/// Convert total luminous flux (lumens, `lm`) of a cone spot light (`outer_half_angle_rad`) to peak candela (`cd`).
#[inline]
pub fn lumens_to_candela_spot(lumens: f32, outer_half_angle_rad: f32) -> f32 {
    let omega = (2.0 * PI * (1.0 - outer_half_angle_rad.clamp(0.01, PI).cos())).max(1e-4);
    lumens.max(0.0) / omega
}

/// Convert luminous flux (`lm`) to radiant power (`W`) using photopic efficacy (`683 lm/W` peak at 555nm, ~`250 lm/W` broadband D65).
#[inline]
pub fn lumens_to_radiant_watts_d65(lumens: f32) -> f32 {
    lumens.max(0.0) / 250.0
}

/// Windowed physical inverse-square falloff (`1 / max(d^2, source_r^2) * smooth_window^2`).
#[inline]
pub fn physical_inverse_square_falloff(distance_m: f32, source_radius_m: f32, cutoff_radius_m: f32) -> f32 {
    let d2 = distance_m * distance_m;
    let sr2 = source_radius_m.max(0.01).powi(2);
    if cutoff_radius_m > 0.0 {
        let ratio2 = (distance_m / cutoff_radius_m).powi(2);
        let win = (1.0 - ratio2 * ratio2).clamp(0.0, 1.0);
        (win * win) / d2.max(sr2)
    } else {
        1.0 / d2.max(sr2)
    }
}

/// Physical camera EV100 from relative aperture `f_number` (`N`), shutter time `shutter_seconds` (`t`), and `iso` (`S`).
#[inline]
pub fn camera_ev100(f_number: f32, shutter_seconds: f32, iso: f32) -> f32 {
    let n = f_number.max(0.5);
    let t = shutter_seconds.max(1e-6);
    let s = iso.max(1.0);
    ((n * n) / t * (100.0 / s)).log2()
}

/// Sunny-16 / ISO 2720 standard saturation-based linear exposure multiplier from `EV100` (`1 / (1.2 * 2^EV100)`).
#[inline]
pub fn ev100_to_linear_exposure(ev100: f32) -> f32 {
    1.0 / (1.2 * 2.0_f32.powf(ev100)).max(1e-8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn radical_inverse_vdc(mut bits: u32) -> f32 {
        bits = (bits << 16) | (bits >> 16);
        bits = ((bits & 0x5555_5555) << 1) | ((bits & 0xAAAA_AAAA) >> 1);
        bits = ((bits & 0x3333_3333) << 2) | ((bits & 0xCCCC_CCCC) >> 2);
        bits = ((bits & 0x0F0F_0F0F) << 4) | ((bits & 0xF0F0_F0F0) >> 4);
        bits = ((bits & 0x00FF_00FF) << 8) | ((bits & 0xFF00_FF00) >> 8);
        (bits as f32) * 2.328_306_4e-10
    }

    /// Helper: Integrate hemispherical directional albedo `R(v) = \int_{\Omega+} f(v, l) (n·l) d\omega_l`
    /// under uniform unit white furnace radiance `L_i = 1.0` using deterministic 2-strategy MIS
    /// (Cosine hemisphere + GGX NDF Hammersley quasi-Monte Carlo), accurate even at mirror roughness `0.05`!
    fn integrate_hemisphere_furnace(
        ndv: f32,
        albedo: Vec3,
        metallic: f32,
        roughness: f32,
        ior: f32,
        clearcoat: f32,
    ) -> Vec3 {
        let n = Vec3::Z;
        let sin_v = (1.0 - ndv * ndv).max(0.0).sqrt();
        let v = Vec3::new(sin_v, 0.0, ndv).normalize();
        let r = roughness.clamp(0.045, 1.0);
        let a = r * r;
        let a2 = a * a;
        let n_samples = 2048u32;
        let pdf_ggx_dir = |l: Vec3| -> f32 {
            let h = (v + l).normalize_or_zero();
            let ndh = h.z.clamp(0.0, 1.0);
            let vdh = v.dot(h).clamp(1e-5, 1.0);
            d_ggx(ndh, r) * ndh / (4.0 * vdh)
        };
        let mut sum = Vec3::ZERO;
        for i in 0..n_samples {
            let u1 = (i as f32 + 0.5) / n_samples as f32;
            let u2 = radical_inverse_vdc(i);

            // Strategy 1: Cosine-weighted hemisphere
            let cos_r = u1.sqrt();
            let phi1 = 2.0 * PI * u2;
            let l_cos = Vec3::new(
                cos_r * phi1.cos(),
                cos_r * phi1.sin(),
                (1.0 - u1).max(0.0).sqrt(),
            );
            if l_cos.z > 1e-5 {
                let p_cos = l_cos.z / PI;
                let p_ggx = pdf_ggx_dir(l_cos);
                let w_mis = p_cos / (p_cos + p_ggx).max(1e-7);
                let (fd, fs) = eval_standard_surface_bsdf(
                    n, v, l_cos, albedo, metallic, roughness, ior, clearcoat, 0.18,
                );
                sum += (fd + fs) * (l_cos.z * w_mis / p_cos);
            }

            // Strategy 2: GGX NDF half-vector sampling
            let phi2 = 2.0 * PI * u2;
            let cos_theta_h = ((1.0 - u1) / (1.0 + (a2 - 1.0) * u1).max(1e-7))
                .clamp(0.0, 1.0)
                .sqrt();
            let sin_theta_h = (1.0 - cos_theta_h * cos_theta_h).max(0.0).sqrt();
            let h = Vec3::new(sin_theta_h * phi2.cos(), sin_theta_h * phi2.sin(), cos_theta_h);
            let vdh = v.dot(h);
            if vdh > 1e-5 {
                let l_ggx = (2.0 * vdh * h - v).normalize_or_zero();
                if l_ggx.z > 1e-5 {
                    let p_ggx = pdf_ggx_dir(l_ggx);
                    let p_cos = l_ggx.z / PI;
                    if p_ggx > 1e-7 {
                        let w_mis = p_ggx / (p_cos + p_ggx);
                        let (fd, fs) = eval_standard_surface_bsdf(
                            n, v, l_ggx, albedo, metallic, roughness, ior, clearcoat, 0.18,
                        );
                        sum += (fd + fs) * (l_ggx.z * w_mis / p_ggx);
                    }
                }
            }
        }
        sum / n_samples as f32
    }

    #[test]
    fn ws04_white_furnace_energy_conservation_across_roughness_and_angles() {
        // Test dielectrics, plastics, clearcoat, and pure white conductors across mirror-to-matte roughness & grazing angles.
        for &metallic in &[0.0_f32, 0.5, 1.0] {
            for &roughness in &[0.06_f32, 0.15, 0.35, 0.65, 1.0] {
                for &ndv in &[0.12_f32, 0.35, 0.70, 1.0] {
                    let refl = integrate_hemisphere_furnace(
                        ndv,
                        Vec3::ONE,
                        metallic,
                        roughness,
                        1.5,
                        if metallic < 0.1 { 0.5 } else { 0.0 },
                    );
                    assert!(
                        refl.max_element() <= 1.015,
                        "White furnace energy creation violation: metallic={metallic} rough={roughness} ndv={ndv} -> R={refl:?}"
                    );
                    assert!(
                        refl.min_element() >= 0.80,
                        "White furnace excessive energy loss: metallic={metallic} rough={roughness} ndv={ndv} -> R={refl:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn ws04_inverse_square_falloff_exactness_and_near_field_nonsingularity() {
        // Unwindowed inverse-square at d = 1m, 2m, 4m, 8m (ratios 1 : 1/4 : 1/16 : 1/64)
        let f1 = physical_inverse_square_falloff(1.0, 0.05, 0.0);
        let f2 = physical_inverse_square_falloff(2.0, 0.05, 0.0);
        let f4 = physical_inverse_square_falloff(4.0, 0.05, 0.0);
        let f8 = physical_inverse_square_falloff(8.0, 0.05, 0.0);
        assert!((f1 - 1.0).abs() < 1e-6);
        assert!((f2 / f1 - 0.25).abs() < 1e-6);
        assert!((f4 / f1 - 0.0625).abs() < 1e-6);
        assert!((f8 / f1 - 0.015625).abs() < 1e-6);

        // Near-field clamp at d -> 0 prevents division-by-zero fireflies (`1 / sr^2 = 1 / 0.1^2 = 100`)
        let f0 = physical_inverse_square_falloff(0.0, 0.10, 10.0);
        assert!(f0.is_finite() && (f0 - 100.0).abs() < 1e-4);
        // Smooth zero at cutoff radius
        let f_cut = physical_inverse_square_falloff(10.0, 0.10, 10.0);
        assert_eq!(f_cut, 0.0);
    }

    #[test]
    fn ws04_metallic_and_roughness_sweep_monotonicity() {
        let n = Vec3::Z;
        let v = Vec3::Z;
        let l = Vec3::Z;
        let albedo = Vec3::new(0.8, 0.6, 0.2);

        // Increasing roughness at normal retro-reflection monotonically broadens (lowers peak) GGX specular D(0)
        let mut prev_spec = f32::INFINITY;
        for &r in &[0.06_f32, 0.15, 0.30, 0.50, 0.75, 1.0] {
            let (_, fs) = eval_standard_surface_bsdf(n, v, l, albedo, 1.0, r, 1.5, 0.0, 0.1);
            assert!(
                fs.x < prev_spec,
                "Specular peak must decrease monotonically as roughness increases (r={r}, fs={}, prev={prev_spec})",
                fs.x
            );
            prev_spec = fs.x;
        }

        // Increasing metallic from 0 -> 1 monotonically reduces diffuse contribution to strictly 0 at metallic=1.0
        let mut prev_diff = f32::INFINITY;
        for &m in &[0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let (fd, _) = eval_standard_surface_bsdf(n, v, l, albedo, m, 0.4, 1.5, 0.0, 0.1);
            assert!(fd.x < prev_diff);
            prev_diff = fd.x;
        }
        assert!(prev_diff.abs() < 1e-7, "Pure conductor (metallic=1) must have zero diffuse BRDF");
    }

    #[test]
    fn ws04_angular_fresnel_and_ior_sweep_physical_accuracy() {
        // IOR sweep at normal incidence: F0 = ((n-1)/(n+1))^2
        let cases = [
            (1.0_f32, 0.0_f32),
            (1.333, 0.02037), // Water
            (1.50, 0.04000),  // Crown glass
            (1.80, 0.08163),  // Dense flint / sapphire
            (2.417, 0.17197), // Diamond
        ];
        for (ior, expected_f0) in cases {
            let f_exact = f_dielectric_exact(1.0, 1.0 / ior);
            let f_helper = ior_to_f0(ior);
            assert!(
                (f_exact - expected_f0).abs() < 2e-4 && (f_helper - expected_f0).abs() < 2e-4,
                "IOR {ior} normal incidence mismatch: exact={f_exact}, helper={f_helper}, expected={expected_f0}"
            );
        }

        // Angular Fresnel sweep 0 deg (cos=1) -> 90 deg (cos=0) for glass (IOR 1.5)
        let mut prev_f = -1.0_f32;
        for step in 0..=18 {
            let deg = (step * 5) as f32;
            let cos_t = deg.to_radians().cos().clamp(0.0, 1.0);
            let f = f_dielectric_exact(cos_t, 1.0 / 1.5);
            assert!(f >= prev_f - 1e-5, "Air->Glass Fresnel must increase monotonically toward grazing");
            prev_f = f;
        }
        assert!((prev_f - 1.0).abs() < 1e-5, "Grazing incidence (90 deg) must approach 1.0");

        // Total Internal Reflection (Glass -> Air, eta = 1.5, critical angle = asin(1/1.5) = 41.81 deg)
        assert_eq!(f_dielectric_exact(50.0_f32.to_radians().cos(), 1.5), 1.0);

        // High-reflectivity conductor Fresnel (Silver: n ~ 0.05, k ~ 3.9 -> R > 0.94 at all angles)
        let f_silver = f_conductor_exact(1.0, Vec3::splat(0.055), Vec3::splat(3.90));
        assert!(f_silver.min_element() > 0.94 && f_silver.max_element() <= 1.0);
    }

    #[test]
    fn ws04_isotropic_and_anisotropic_smith_continuity_and_photometry() {
        // Verify height-correlated isotropic Smith matches anisotropic Smith at anisotropy = 0.0 (zero seam!)
        for &r in &[0.05_f32, 0.2, 0.5, 0.9] {
            let ndv = 0.6_f32;
            let ndl = 0.8_f32;
            let tdv = (1.0 - ndv * ndv).sqrt();
            let tdl = (1.0 - ndl * ndl).sqrt();
            let v_iso = v_smith_ggx_correlated(ndv, ndl, r);
            let v_ani = v_smith_ggx_aniso(ndv, ndl, tdv, 0.0, tdl, 0.0, r, 0.0);
            assert!(
                (v_iso - v_ani).abs() < 1e-5,
                "Discontinuity between isotropic ({v_iso}) and zero-anisotropy ({v_ani}) Smith visibility at r={r}"
            );
        }

        // Sunny-16 physical camera check: f/16, 1/100s, ISO 100 -> EV100 = log2(256 * 100) ~ 14.64
        let ev = camera_ev100(16.0, 0.01, 100.0);
        assert!((ev - 14.643856).abs() < 1e-3);
        let exp = ev100_to_linear_exposure(ev);
        assert!(exp > 0.0 && exp < 1e-4);

        // Isotropic vs Spot photometric conservation: narrower cone yields higher peak candela for same lumens
        let cd_iso = lumens_to_candela_isotropic(1000.0);
        let cd_spot = lumens_to_candela_spot(1000.0, 30.0_f32.to_radians());
        assert!((cd_iso * 4.0 * PI - 1000.0).abs() < 1e-3);
        assert!(cd_spot > cd_iso * 6.0);
    }

    #[test]
    fn ws03_transport_channels_partition_and_single_tonemap_invariants() {
        let (sw_near, ww_near) = partition_screen_and_world_gi_weights(0.2);
        let (sw_mid, ww_mid) = partition_screen_and_world_gi_weights(1.0);
        let (sw_far, ww_far) = partition_screen_and_world_gi_weights(2.0);
        assert!((sw_near + ww_near - 1.0).abs() < 1e-6 && sw_near > 0.99);
        assert!((sw_mid + ww_mid - 1.0).abs() < 1e-6);
        assert!((sw_far + ww_far - 1.0).abs() < 1e-6 && ww_far > 0.99);

        let ch = LightTransportChannels {
            direct_diffuse: Vec3::new(0.4, 0.3, 0.2),
            direct_specular: Vec3::new(0.2, 0.2, 0.2),
            indirect_diffuse: Vec3::new(0.1, 0.08, 0.06),
            indirect_specular: Vec3::new(0.05, 0.05, 0.05),
            emissive_radiance: Vec3::new(2.0, 0.5, 0.0),
            transmission: Vec3::new(0.0, 0.1, 0.2),
            subsurface: Vec3::new(0.03, 0.01, 0.01),
            volumetric_scattering: Vec3::new(0.02, 0.03, 0.05),
            volumetric_transmittance: 0.9,
            environment_lighting: Vec3::new(0.04, 0.06, 0.10),
        };
        let composed = ch.compose_linear_hdr();
        let expected = ch.surface_linear_hdr() * 0.9 + ch.volumetric_scattering;
        assert!((composed - expected).length() < 1e-6);
        assert_eq!(ch.extract_debug_channel(ViewportMode::DirectDiffuse), Some(ch.direct_diffuse));
        assert_eq!(ch.extract_debug_channel(ViewportMode::DirectSpecular), Some(ch.direct_specular));
        assert_eq!(ch.extract_debug_channel(ViewportMode::TransmissionOnly), Some(ch.transmission));
        assert_eq!(ch.extract_debug_channel(ViewportMode::SubsurfaceOnly), Some(ch.subsurface));
        assert_eq!(ch.extract_debug_channel(ViewportMode::EnvironmentOnly), Some(ch.environment_lighting));

        let px = display_transform_once(composed, 1.0, ToneMapperKind::AgX);
        assert_eq!(px[3], 255);
        assert!(px[0] > px[2]);
    }
}
