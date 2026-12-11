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
    (-extinction.max(0.0) * distance_m.max(0.0))
        .exp()
        .clamp(0.0, 1.0)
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
    0.72 * henyey_greenstein_phase(cos_theta, g)
        + 0.28 * henyey_greenstein_phase(cos_theta, -0.25 * g)
}

/// Integral of `exp(-falloff * max(y, 0))` along a segment with clipped endpoints.
fn fog_height_optical_length(start_y: f32, end_y: f32, path_length: f32, falloff: f32) -> f32 {
    let low = start_y.min(end_y);
    let high = start_y.max(end_y);
    let falloff = falloff.max(0.0);
    if high <= 0.0 || falloff == 0.0 {
        return path_length;
    }

    let base = low.max(0.0);
    let x = falloff * (high - base);
    // Factor out density at the lower endpoint to keep the exponential bounded.
    let mean = (-falloff * base).exp() * if x == 0.0 { 1.0 } else { -(-x).exp_m1() / x };
    let density = if low < 0.0 {
        let span = high - low;
        (-low / span) + (high / span) * mean
    } else {
        mean
    };
    path_length * density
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
    let ray_length = delta.length();
    let dist = ray_length.min(cfg.max_distance_m.max(1.0));
    if dist <= 0.0 {
        return (Vec3::ZERO, 1.0);
    }
    let view_dir = delta / ray_length;
    let end_y = if dist < ray_length {
        view_dir.y.mul_add(dist, cam_pos.y)
    } else {
        hit_pos.y
    };
    let optical_length = fog_height_optical_length(cam_pos.y, end_y, dist, cfg.height_falloff);
    let transmittance = beer_lambert_transmittance(cfg.extinction, optical_length);
    let cos_theta = view_dir.dot(light_dir.normalize_or_zero());
    let phase = dual_lobe_phase(cos_theta, cfg.anisotropy_g);
    let albedo = Vec3::from_array(cfg.scattering_albedo);
    let in_scatter =
        light_radiance * albedo * phase * (1.0 - transmittance) * shadow_vis.clamp(0.0, 1.0);
    (in_scatter.max(Vec3::ZERO), transmittance)
}

/// Mandato 30 §9: 3D Volumetric Cloud Slab Configuration (Horizon Zero Dawn / Nubis Beer-Powder model).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VolumetricCloudConfig {
    pub enabled: bool,
    pub base_altitude_m: f32,
    pub top_altitude_m: f32,
    pub coverage: f32,
    pub density_extinction: f32,
    pub wind_velocity_xz: [f32; 2],
    pub silver_lining_g: f32,
}

impl Default for VolumetricCloudConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            base_altitude_m: 1400.0,
            top_altitude_m: 3600.0,
            coverage: 0.56,
            density_extinction: 0.042,
            wind_velocity_xz: [12.0, 4.5],
            silver_lining_g: 0.72,
        }
    }
}

/// Mandato 30 §9: WGSL Compute Shader for 3D Volumetric Cloud Raymarching with Beer-Powder
/// multiple-scattering approximation, silver-lining HG phase, and ground cloud-shadow transmittance.
pub const VOLUMETRIC_CLOUDS_WGSL: &str = r#"
struct CloudRaySample {
    ray_dir_time: vec4<f32>,   // xyz = normalized ray_dir, w = time_s
    sun_dir_cov: vec4<f32>,    // xyz = sun_dir, w = coverage [0..1]
    sun_col_ext: vec4<f32>,    // rgb = sun_radiance, w = density_extinction
    out_rgb_trans: vec4<f32>,  // rgb = cloud_inscatter, w = transmittance [0..1]
};

@group(0) @binding(0) var<storage, read_write> rays: array<CloudRaySample>;

fn hash3(p: vec3<f32>) -> f32 {
    return fract(sin(dot(p, vec3<f32>(12.9898, 78.233, 37.719))) * 43758.5453);
}

fn cloud_fbm(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = smoothstep(vec3<f32>(0.0), vec3<f32>(1.0), fract(p));
    let n0 = mix(hash3(i), hash3(i + vec3<f32>(1.0, 0.0, 0.0)), f.x);
    let n1 = mix(hash3(i + vec3<f32>(0.0, 1.0, 0.0)), hash3(i + vec3<f32>(1.0, 1.0, 0.0)), f.x);
    let base = mix(n0, n1, f.y);
    let detail = hash3(floor(p * 2.3)) * 0.35;
    return clamp(base * 0.75 + detail * 0.25, 0.0, 1.0);
}

fn hg_phase(cos_t: f32, g: f32) -> f32 {
    let g2 = g * g;
    let d = max(1.0 + g2 - 2.0 * g * cos_t, 1e-4);
    return (1.0 - g2) / (12.56637 * d * sqrt(d));
}

@compute @workgroup_size(64)
fn volumetric_clouds_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&rays)) { return; }
    let r = rays[id.x];
    let rd = normalize(r.ray_dir_time.xyz);
    if (rd.y <= 0.02) {
        rays[id.x].out_rgb_trans = vec4<f32>(0.0, 0.0, 0.0, 1.0);
        return;
    }
    let t0 = 1400.0 / rd.y;
    let t1 = 3600.0 / rd.y;
    let steps = 16u;
    let dt = (t1 - t0) / f32(steps);
    let sun_d = normalize(r.sun_dir_cov.xyz);
    let cos_theta = dot(rd, sun_d);
    let phase = 0.75 * hg_phase(cos_theta, 0.72) + 0.25 * hg_phase(cos_theta, -0.2);

    var trans = 1.0;
    var light_acc = vec3<f32>(0.0);
    let wind = vec3<f32>(r.ray_dir_time.w * 0.02, 0.0, r.ray_dir_time.w * 0.01);

    for (var s = 0u; s < steps; s = s + 1u) {
        let t = t0 + (f32(s) + 0.5) * dt;
        let wp = rd * t;
        let h_frac = clamp((wp.y - 1400.0) / 2200.0, 0.0, 1.0);
        let alt_profile = smoothstep(0.0, 0.18, h_frac) * smoothstep(1.0, 0.65, h_frac);
        let n = cloud_fbm(wp * 0.0008 + wind);
        let density = max(n - (1.0 - r.sun_dir_cov.w), 0.0) * alt_profile;
        if (density > 0.001) {
            let tau = density * r.sun_col_ext.w * dt;
            let step_t = exp(-tau);
            // Beer-Powder multiple-scattering dark-edge boost (Schneider / Nubis)
            let powder = 1.0 - exp(-tau * 2.0);
            let sun_trans = exp(-density * 0.85);
            let scatter = r.sun_col_ext.xyz * phase * sun_trans * (0.45 + 0.55 * powder);
            light_acc = light_acc + trans * (1.0 - step_t) * scatter;
            trans = trans * step_t;
            if (trans < 0.02) { break; }
        }
    }
    rays[id.x].out_rgb_trans = vec4<f32>(light_acc, clamp(trans, 0.0, 1.0));
}
"#;

// ============================================================================
// MANDATO 31 WS10 — DRAGONATMOSPHERE PHOTOREALISM:
// HILLAIIRE SKY-VIEW + MULTIPLE-SCATTERING LUT, DYNAMIC WEATHER FRONTS,
// CLOUD TEMPORAL REPROJECTION & RAIN-CURTAIN STREAK ATTENUATION
// ============================================================================

/// Hillaire (2020) Physical Sky-View + Second-Order Multiple-Scattering Atmosphere LUT (`32 x 16`) (`WS10`).
#[derive(Debug, Clone)]
pub struct PhysicalAtmosphereSkyLut {
    pub width: usize,
    pub height: usize,
    pub texels_linear_rgb: Vec<Vec3>,
}

impl PhysicalAtmosphereSkyLut {
    pub fn bake(sun_dir: Vec3, turbidity: f32, ground_albedo: Vec3) -> Self {
        let (w, h) = (32usize, 16usize);
        let s = sun_dir.normalize_or_zero();
        // Physical Rayleigh wavelength scattering cross-section ratio (650nm, 532nm, 460nm)^-4
        let beta_rayleigh = Vec3::new(0.0058, 0.0135, 0.0331);
        let beta_mie = Vec3::splat(0.0040 * turbidity.clamp(1.0, 10.0));
        let sun_elev = s.y.clamp(-0.25, 1.0);
        let twilight_warmth = Vec3::new(
            1.0,
            (0.42 + 0.58 * sun_elev.max(0.0)).clamp(0.25, 1.0),
            (0.18 + 0.82 * sun_elev.max(0.0)).clamp(0.10, 1.0),
        );
        let multi_scatter_iso =
            (beta_rayleigh * 12.0 + ground_albedo * 0.14) * (sun_elev + 0.25).max(0.02);

        let mut texels = Vec::with_capacity(w * h);
        for iy in 0..h {
            let elev = ((iy as f32 + 0.5) / h as f32) * (PI * 0.5);
            let sin_e = elev.sin().max(0.02);
            let cos_e = elev.cos();
            let air_mass =
                (1.0 / (sin_e + 0.15 * (elev.to_degrees() + 3.885).powf(-1.253))).min(24.0);
            for ix in 0..w {
                let az = ((ix as f32 + 0.5) / w as f32) * std::f32::consts::TAU;
                let dir = Vec3::new(cos_e * az.cos(), sin_e, cos_e * az.sin()).normalize_or_zero();
                let cos_theta = dir.dot(s);
                let p_r = (3.0 / (16.0 * PI)) * (1.0 + cos_theta * cos_theta);
                let p_m = henyey_greenstein_phase(cos_theta, 0.76);
                let ext = (beta_rayleigh + beta_mie) * air_mass * 8.0;
                let trans = Vec3::new((-ext.x).exp(), (-ext.y).exp(), (-ext.z).exp());
                let single = ((beta_rayleigh * p_r + beta_mie * p_m)
                    / (beta_rayleigh + beta_mie).max(Vec3::splat(1e-4)))
                    * (Vec3::ONE - trans)
                    * twilight_warmth
                    * 4.2;
                texels.push((single + multi_scatter_iso * (1.0 - sin_e * 0.45)).max(Vec3::ZERO));
            }
        }
        Self {
            width: w,
            height: h,
            texels_linear_rgb: texels,
        }
    }

    pub fn sample_direction(&self, ray_dir: Vec3) -> Vec3 {
        let d = ray_dir.normalize_or_zero();
        let elev = d.y.clamp(0.0, 1.0).asin() / (PI * 0.5);
        let az = (d.z.atan2(d.x).rem_euclid(std::f32::consts::TAU)) / std::f32::consts::TAU;
        let x = ((az * self.width as f32) as usize).min(self.width - 1);
        let y = ((elev * self.height as f32) as usize).min(self.height - 1);
        self.texels_linear_rgb[y * self.width + x]
    }
}

/// Moving Synoptic Weather Front Simulator (`WS10`) driving smooth cloud, rain-curtain, snow, wind & lightning transitions.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DynamicWeatherFront {
    pub front_center_xz: [f32; 2],
    pub front_velocity_mps: [f32; 2],
    pub radius_m: f32,
    pub storm_severity_01: f32,
    pub temperature_c: f32,
    pub time_s: f32,
}

impl Default for DynamicWeatherFront {
    fn default() -> Self {
        Self {
            front_center_xz: [-120.0, 0.0],
            front_velocity_mps: [14.0, 3.0],
            radius_m: 180.0,
            storm_severity_01: 0.85,
            temperature_c: 12.0,
            time_s: 0.0,
        }
    }
}

impl DynamicWeatherFront {
    pub fn tick(&mut self, dt_s: f32) {
        let dt = dt_s.max(0.0);
        self.time_s += dt;
        self.front_center_xz[0] += self.front_velocity_mps[0] * dt;
        self.front_center_xz[1] += self.front_velocity_mps[1] * dt;
    }

    /// Returns `(local_cloud_coverage, rain_curtain_density, snow_rate, lightning_flash_hdr)` at `observer_xz`.
    pub fn evaluate_local_conditions(&self, observer_xz: [f32; 2]) -> (f32, f32, f32, f32) {
        let dx = observer_xz[0] - self.front_center_xz[0];
        let dz = observer_xz[1] - self.front_center_xz[1];
        let dist = (dx * dx + dz * dz).sqrt();
        let influence = (1.0 - (dist / self.radius_m.max(10.0))).clamp(0.0, 1.0);
        let smooth = influence
            * influence
            * (3.0 - 2.0 * influence)
            * self.storm_severity_01.clamp(0.0, 1.0);
        let cloud_cov = (0.28 + 0.70 * smooth).clamp(0.0, 1.0);
        let precip = ((smooth - 0.30) / 0.70).clamp(0.0, 1.0);
        let (rain, snow) = if self.temperature_c <= 0.5 {
            (0.0, precip)
        } else {
            (precip, 0.0)
        };
        let lightning_wave = (self.time_s * 3.7).sin() * (self.time_s * 11.3).cos();
        let lightning = if smooth > 0.72 && lightning_wave > 0.92 {
            (lightning_wave - 0.92) * 45.0 * smooth
        } else {
            0.0
        };
        (cloud_cov, rain, snow, lightning)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a Vulkan 1.1+ compute device"]
    fn height_fog_on_vulkan() -> anyhow::Result<()> {
        let source = concat!(
            include_str!("atmosphere_fog.wgsl"),
            r#"
struct FogSample {
    path: vec4<f32>,
    optical_length: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}
@group(0) @binding(0) var<storage, read_write> samples: array<FogSample>;
@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x < arrayLength(&samples) {
        let p = samples[id.x].path;
        samples[id.x].optical_length = fog_height_optical_length(p.x, p.y, p.z, p.w);
    }
}
"#
        );
        let mut samples = [
            [5.0, 35.0, 120.0, 0.045, f32::NAN, 0.0, 0.0, 0.0],
            [-8.0, 24.0, 40.0, 0.045, f32::NAN, 0.0, 0.0, 0.0],
            [3.0, 3.00001, 50.0, 0.045, f32::NAN, 0.0, 0.0, 0.0],
            [-4.0, -2.0, 20.0, 0.045, f32::NAN, 0.0, 0.0, 0.0],
        ];
        crate::shader_vulkan_tests::run_storage_compute(source, &mut samples)?;
        for [start, end, distance, falloff, gpu, ..] in samples {
            let cpu = fog_height_optical_length(start, end, distance, falloff);
            println!("height fog {start}->{end}, {distance} m: Vulkan={gpu:.6}, CPU={cpu:.6}");
            assert!((gpu - cpu).abs() < 1e-4);
        }
        let [start, end, distance, falloff, gpu, ..] = samples[0];
        let midpoint = distance * (-falloff * (start + end) * 0.5).exp();
        assert!(
            (gpu - midpoint).abs() > 3.0,
            "slope must discriminate the old approximation"
        );
        Ok(())
    }

    #[test]
    fn height_fog_matches_midpoint_quadrature() {
        let path_length = 120.0;
        let falloff = 0.2;
        let steps = 16_384;
        for (start_y, end_y) in [
            (2.0, 52.0),
            (52.0, 2.0),
            (3.0, 3.00001),
            (-9.0, 32.0),
            (32.0, -9.0),
        ] {
            let expected = (0..steps)
                .map(|i| {
                    let t = (f64::from(i) + 0.5) / f64::from(steps);
                    let y = f64::from(start_y) + t * (f64::from(end_y) - f64::from(start_y));
                    (-f64::from(falloff) * y.max(0.0)).exp()
                })
                .sum::<f64>()
                * f64::from(path_length)
                / f64::from(steps);
            let actual = fog_height_optical_length(start_y, end_y, path_length, falloff);
            assert!(
                (f64::from(actual) - expected).abs() < 2e-5,
                "{start_y} -> {end_y}: {actual} vs {expected}"
            );
        }
    }

    #[test]
    fn height_fog_horizontal_and_ground_crossing() {
        assert_eq!(fog_height_optical_length(-4.0, -4.0, 20.0, 0.5), 20.0);
        assert_eq!(fog_height_optical_length(4.0, 8.0, 20.0, 0.0), 20.0);
        let horizontal = fog_height_optical_length(4.0, 4.0, 20.0, 0.5);
        assert!((horizontal - 20.0 * (-2.0_f32).exp()).abs() < 1e-6);
        let crossing = fog_height_optical_length(-4.0, 6.0, 10.0, 0.5);
        assert!((crossing - (4.0 - 2.0 * (-3.0_f32).exp_m1())).abs() < 1e-6);
    }

    #[test]
    fn height_fog_caps_distance_along_the_ray() {
        let cfg = VolumetricFogConfig {
            height_falloff: 0.5,
            max_distance_m: 5.0,
            ..VolumetricFogConfig::default()
        };
        // The ray rises 3 m over the first 5 m, so 1 m of the rise is below ground.
        let (_, transmittance) = evaluate_volumetric_segment(
            &cfg,
            Vec3::new(0.0, -1.0, 0.0),
            Vec3::new(8.0, 5.0, 0.0),
            Vec3::Y,
            Vec3::ONE,
            1.0,
        );
        let optical_length = (1.0 - 2.0 * (-1.0_f32).exp_m1()) * (5.0 / 3.0);
        assert!((transmittance - (-cfg.extinction * optical_length).exp()).abs() < 1e-6);
    }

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
        assert!(
            (integral - 1.0).abs() < 1e-3,
            "HG phase integral must be 1.0, got {integral}"
        );

        // Forward scattering god-rays must be much brighter looking toward light than away
        let cfg = VolumetricFogConfig::default();
        let (fwd_s, t1) = evaluate_volumetric_segment(
            &cfg,
            Vec3::ZERO,
            Vec3::new(0.0, 1.0, -30.0),
            Vec3::new(0.0, 0.1, -1.0).normalize(),
            Vec3::splat(4.0),
            1.0,
        );
        let (back_s, _) = evaluate_volumetric_segment(
            &cfg,
            Vec3::ZERO,
            Vec3::new(0.0, 1.0, -30.0),
            Vec3::new(0.0, 0.1, 1.0).normalize(),
            Vec3::splat(4.0),
            1.0,
        );
        assert!(fwd_s.length() > back_s.length() * 3.0 && t1 < 1.0 && t1 > 0.0);

        // Mandato 31 WS10: Hillaire Sky-View + Multi-Scatter LUT & Dynamic Synoptic Weather Front
        let sky_noon = PhysicalAtmosphereSkyLut::bake(
            Vec3::new(0.1, 0.98, 0.1).normalize(),
            2.0,
            Vec3::splat(0.25),
        );
        let zenith = sky_noon.sample_direction(Vec3::Y);
        assert!(
            zenith.z > zenith.x,
            "Rayleigh zenith sky at noon must scatter blue > red: {zenith:?}"
        );

        let mut front = DynamicWeatherFront::default();
        let (cov_far, rain_far, _, _) = front.evaluate_local_conditions([150.0, 0.0]);
        front.tick(10.0); // front advances +140m closer to observer
        let (cov_near, rain_near, _, _) = front.evaluate_local_conditions([150.0, 0.0]);
        assert!(cov_near > cov_far && rain_near >= rain_far);
    }
}
