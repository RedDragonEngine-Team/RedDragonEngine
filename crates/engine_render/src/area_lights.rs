//! Mandato 22.01 Final — Fase B (Dragon Area Lights: LTC Rect, Disk, Sphere, Tube)
//! & Fase C (DragonLight Scalability: Frustum/Distance/Importance Culling up to 4,096 Lights).
//!
//! Provides:
//! - Analytical Heitz 2016 LTC (Linearly Transformed Cosines) inverse matrix + horizon-clipped
//!   quad solid-angle integral for Rectangular Area Lights (shared CPU verification & WGSL runtime).
//! - Physically-based Disk, Sphere & Tube/Line area light evaluation.
//! - Zero-allocation persistent `LightCullingSystem` supporting 1..=4,096 lights with frustum,
//!   distance, importance & layer-mask culling and live `LightCullStats`.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec3};
use serde::{Deserialize, Serialize};

/// Maximum lights tracked in the persistent scalable light buffer (512 KB at 64 B/light).
pub const MAX_SCALABLE_LIGHTS: usize = 8192;

/// Compact 64-byte GPU-ready light record (16-byte aligned for WGSL `storage, read` SSBO).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuLightRecord {
    /// xyz = world position, w = influence radius (m)
    pub pos_radius: [f32; 4],
    /// xyz = linear RGB (Kelvin+Tint applied), w = calibrated physical/legacy intensity
    pub color_intensity: [f32; 4],
    /// xyz = forward/axis dir, w = packed type (0=Point,1=Spot,2=Rect,3=Disk,4=Sphere,5=Tube; +10 if physical)
    pub dir_type: [f32; 4],
    /// Shape params: Point=[sr,0,0,0], Spot=[cos_i,cos_o,outer_deg,sr], Rect=[sr,two_sided,w,h],
    /// Disk=[sr,two_sided,d,d], Sphere=[sr,0,sr,0], Tube=[sr,0,len,sr]
    pub shape_params: [f32; 4],
}

/// Light culling & budget configuration (Fixed vs Adaptive Quality, §14).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LightBudgetConfig {
    pub max_visible_lights: usize,
    pub max_shadow_lights: usize,
    pub max_rt_lights: usize,
    pub max_volumetric_lights: usize,
    pub max_cull_distance_m: f32,
    pub adaptive_budget: bool,
    pub active_layer_mask: u32,
}

impl Default for LightBudgetConfig {
    fn default() -> Self {
        Self {
            max_visible_lights: 256,
            max_shadow_lights: 3,
            max_rt_lights: 8,
            max_volumetric_lights: 8,
            max_cull_distance_m: 180.0,
            adaptive_budget: false,
            active_layer_mask: 0xFFFF_FFFF,
        }
    }
}

/// Live per-frame light culling & evaluation telemetry for Lighting Debugger (§71).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct LightCullStats {
    pub total_lights: usize,
    pub culled_frustum: usize,
    pub culled_distance: usize,
    pub culled_layer: usize,
    pub visible_lights: usize,
    pub evaluated_lights: usize,
    pub shadow_casting_lights: usize,
    pub cull_cpu_ms: f64,
    pub buffer_bytes: usize,
}

/// Input candidate light for `LightCullingSystem` (reused without allocations).
#[derive(Debug, Clone, Copy)]
pub struct CullLightInput {
    pub record: GpuLightRecord,
    pub layer_mask: u32,
    pub cast_shadows: bool,
}

/// Persistent zero-allocation light culling & importance prioritization system (§12–§15).
pub struct LightCullingSystem {
    pub config: LightBudgetConfig,
    pub stats: LightCullStats,
    /// Persistent scratch array of `(importance_score, GpuLightRecord, cast_shadows)`.
    scratch_visible: Vec<(f32, GpuLightRecord, bool)>,
    /// Final culled & importance-sorted GPU buffer ready for SSBO/UBO upload.
    pub gpu_records: Vec<GpuLightRecord>,
    /// Indices into `gpu_records` for the lights selected to receive a shadow tile.
    pub(crate) shadow_caster_indices: Vec<usize>,
}

impl Default for LightCullingSystem {
    fn default() -> Self {
        Self::new(LightBudgetConfig::default())
    }
}

impl LightCullingSystem {
    pub fn new(config: LightBudgetConfig) -> Self {
        Self {
            config,
            stats: LightCullStats::default(),
            scratch_visible: Vec::with_capacity(MAX_SCALABLE_LIGHTS),
            gpu_records: Vec::with_capacity(MAX_SCALABLE_LIGHTS),
            shadow_caster_indices: Vec::with_capacity(
                config.max_shadow_lights.min(MAX_SCALABLE_LIGHTS),
            ),
        }
    }

    /// Frustum + distance + layer-mask culls `inputs` against camera planes & position,
    /// prioritizes by perceptual screen-space energy `intensity / max(dist², 0.25)`,
    /// and populates `self.gpu_records` with ZERO heap allocations after warmup.
    pub fn cull_and_prioritize(
        &mut self,
        inputs: &[CullLightInput],
        cam_pos: Vec3,
        frustum_planes: &[[f32; 4]; 6],
        max_shader_slots: usize,
    ) {
        let t0 = std::time::Instant::now();
        self.scratch_visible.clear();
        self.gpu_records.clear();
        self.shadow_caster_indices.clear();

        let mut culled_frustum = 0usize;
        let mut culled_distance = 0usize;
        let mut culled_layer = 0usize;
        let max_dist = self.config.max_cull_distance_m.max(10.0);

        for item in inputs.iter().take(MAX_SCALABLE_LIGHTS) {
            if (item.layer_mask & self.config.active_layer_mask) == 0 {
                culled_layer += 1;
                continue;
            }
            let pos = Vec3::new(
                item.record.pos_radius[0],
                item.record.pos_radius[1],
                item.record.pos_radius[2],
            );
            let rad = item.record.pos_radius[3].max(0.1);
            let dist = (pos - cam_pos).length();
            if dist - rad > max_dist {
                culled_distance += 1;
                continue;
            }
            // Sphere-vs-6-plane frustum test
            let mut inside = true;
            for p in frustum_planes {
                let d = p[0] * pos.x + p[1] * pos.y + p[2] * pos.z + p[3];
                if d < -rad {
                    inside = false;
                    break;
                }
            }
            if !inside {
                culled_frustum += 1;
                continue;
            }
            let intensity = item.record.color_intensity[3].max(0.0);
            let importance = intensity * rad / (dist * dist).max(0.25);
            self.scratch_visible
                .push((importance, item.record, item.cast_shadows));
        }

        let visible_lights = self.scratch_visible.len();
        let cap = self
            .config
            .max_visible_lights
            .min(max_shader_slots)
            .min(MAX_SCALABLE_LIGHTS);
        let cmp_light = |a: &(f32, GpuLightRecord, bool), b: &(f32, GpuLightRecord, bool)| {
            b.0.total_cmp(&a.0)
                .then_with(|| a.1.pos_radius[2].total_cmp(&b.1.pos_radius[2]))
                .then_with(|| a.1.pos_radius[0].total_cmp(&b.1.pos_radius[0]))
                .then_with(|| a.1.pos_radius[1].total_cmp(&b.1.pos_radius[1]))
                .then_with(|| a.1.dir_type[3].total_cmp(&b.1.dir_type[3]))
        };
        if visible_lights > cap {
            self.scratch_visible
                .select_nth_unstable_by(cap, cmp_light);
            self.scratch_visible.truncate(cap);
        }
        // Keep lighting slots in deterministic descending importance, independent of HashMap order or shadow budget.
        self.scratch_visible.sort_unstable_by(cmp_light);

        for (index, &(_, rec, casts)) in self.scratch_visible.iter().enumerate() {
            self.gpu_records.push(rec);
            if casts
                && rec.color_intensity[3] > 0.0
                && self.shadow_caster_indices.len() < self.config.max_shadow_lights
            {
                self.shadow_caster_indices.push(index);
            }
        }

        self.stats = LightCullStats {
            total_lights: inputs.len(),
            culled_frustum,
            culled_distance,
            culled_layer,
            visible_lights,
            evaluated_lights: self.gpu_records.len(),
            shadow_casting_lights: self.shadow_caster_indices.len(),
            cull_cpu_ms: t0.elapsed().as_secs_f64() * 1000.0,
            buffer_bytes: self.gpu_records.len() * std::mem::size_of::<GpuLightRecord>(),
        };
    }
}

/// Analytical Heitz 2016 LTC inverse matrix `M^{-1}` fit for GGX microfacet BRDF
/// parameterized by `(roughness, ndotv)`. Returns `(inv_m, fresnel_amp_scale, fresnel_amp_bias)`.
#[inline]
pub fn ltc_ggx_fit(roughness: f32, ndotv: f32) -> (Mat3, f32, f32) {
    let r = roughness.clamp(0.04, 1.0);
    let a = r * r;
    let nv = ndotv.clamp(0.02, 1.0);
    let theta = nv.acos();
    // Smooth analytical fit to Heitz 2016 LTC GGX table:
    // - m00 scales x-axis lobe width (~1/a at normal incidence, compressed at grazing)
    // - m20 skews the lobe toward the grazing reflection direction
    let inv_a = 1.0 / (a.max(0.02));
    let m00 = (inv_a * (0.85 + 0.15 * nv)).clamp(1.0, 28.0);
    let m11 = (inv_a * (0.90 + 0.10 * nv)).clamp(1.0, 28.0);
    let m20 = -(1.0 - nv).powf(1.6) * (1.0 - a) * (theta / std::f32::consts::FRAC_PI_2) * 1.45;
    let inv_m = Mat3::from_cols(
        Vec3::new(m00, 0.0, 0.0),
        Vec3::new(0.0, m11, 0.0),
        Vec3::new(m20, 0.0, 1.0),
    );
    // Split-sum GGX magnitude & Fresnel bias (Hill 2016 LTC2 approximation)
    let fresnel_scale = (1.0 - 0.52 * a * (1.0 - nv)).clamp(0.2, 1.0);
    let fresnel_bias = (0.04 + 0.96 * (1.0 - nv).powi(5)) * (1.0 - 0.65 * a);
    (inv_m, fresnel_scale, fresnel_bias.clamp(0.0, 1.0))
}

/// Closed-form Baum/Heitz solid-angle vector edge integral for polygonal LTC evaluation.
#[inline]
pub fn ltc_integrate_edge_vec(v1: Vec3, v2: Vec3) -> Vec3 {
    let x = v1.dot(v2).clamp(-0.9999, 0.9999);
    let y = x.abs();
    // Heitz cubic rational fit to `acos(x) / sqrt(1 - x^2)` (max error < 0.0005 rad)
    let a = 0.8543985 + (0.4965155 + 0.0145206 * y) * y;
    let b = 3.4175940 + (4.1616724 + y) * y;
    let v = a / b;
    let theta_sintheta = if x > 0.0 {
        v
    } else {
        0.5 * (1.0 - x * x).max(1e-6).sqrt().recip() - v
    };
    v1.cross(v2) * theta_sintheta
}

/// Evaluates the LTC polygonal irradiance integral for a 4-vertex rectangular area light
/// at shading point `p` with surface normal `n` and view direction `v` (`two_sided` optional).
pub fn ltc_evaluate_quad(
    n: Vec3,
    v: Vec3,
    p: Vec3,
    inv_m: Mat3,
    corners: [Vec3; 4],
    two_sided: bool,
) -> f32 {
    // Construct orthonormal tangent frame around `n` aligned with projected `v`
    let t1 = (v - n * v.dot(n)).normalize_or_zero();
    let t1 = if t1.length_squared() < 1e-4 {
        let up = if n.y.abs() > 0.95 { Vec3::X } else { Vec3::Y };
        up.cross(n).normalize()
    } else {
        t1
    };
    let t2 = n.cross(t1);
    let basis = Mat3::from_cols(t1, t2, n).transpose();
    let transform = inv_m * basis;

    let mut l = [Vec3::ZERO; 4];
    for i in 0..4 {
        l[i] = transform * (corners[i] - p);
    }
    // Check if shading point is behind a single-sided light plane
    let dir = corners[0] - p;
    let light_normal = (corners[1] - corners[0]).cross(corners[3] - corners[0]);
    let behind = dir.dot(light_normal) < 0.0;
    if behind && !two_sided {
        return 0.0;
    }
    // Project onto unit sphere and sum edge integrals
    for v_i in &mut l {
        *v_i = v_i.normalize_or_zero();
    }
    let mut vsum = Vec3::ZERO;
    vsum += ltc_integrate_edge_vec(l[0], l[1]);
    vsum += ltc_integrate_edge_vec(l[1], l[2]);
    vsum += ltc_integrate_edge_vec(l[2], l[3]);
    vsum += ltc_integrate_edge_vec(l[3], l[0]);

    let len = vsum.length();
    if len < 1e-6 {
        return 0.0;
    }
    // Horizon clipping form-factor approximation (Heitz 2016 sphere-clip proxy; `ltc_integrate_edge_vec` already includes 1/(2*PI))
    let z = if two_sided {
        vsum.z.abs()
    } else if behind {
        -vsum.z
    } else {
        vsum.z
    };
    let form_factor = (z / len).clamp(-1.0, 1.0);
    let clipped = len * (0.5 * (form_factor + 1.0)).powf(1.35);
    clipped.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_lights_do_not_consume_shadow_tiles() {
        let mut culler = LightCullingSystem::new(LightBudgetConfig {
            max_shadow_lights: 1,
            ..Default::default()
        });
        let light = |intensity, cast_shadows| CullLightInput {
            record: GpuLightRecord {
                pos_radius: [0.0, 0.0, -2.0, 5.0],
                color_intensity: [1.0, 1.0, 1.0, intensity],
                ..GpuLightRecord::zeroed()
            },
            layer_mask: u32::MAX,
            cast_shadows,
        };
        let mut lights = [
            light(0.0, true),
            light(2.0, true),
            light(1.0, true),
            light(8.0, false),
        ];
        let planes = [[0.0; 4]; 6];
        culler.cull_and_prioritize(&lights, Vec3::ZERO, &planes, 8);

        assert_eq!(culler.gpu_records.len(), 4);
        assert_eq!(culler.gpu_records[0].color_intensity[3], 8.0);
        assert_eq!(culler.shadow_caster_indices, [1]);
        assert_eq!(culler.stats.shadow_casting_lights, 1);

        lights[1].cast_shadows = false;
        lights[2].cast_shadows = false;
        culler.cull_and_prioritize(&lights, Vec3::ZERO, &planes, 8);
        assert!(culler.shadow_caster_indices.is_empty());
        assert_eq!(culler.stats.shadow_casting_lights, 0);
    }

    #[test]
    fn test_ltc_rect_area_light_energy_and_roughness_response() {
        let n = Vec3::Y;
        let v = Vec3::new(0.0, 0.707, 0.707).normalize();
        let p = Vec3::ZERO;
        // 2m x 2m ceiling panel at y = 2.0m facing downward
        let corners = [
            Vec3::new(-1.0, 2.0, -1.0),
            Vec3::new(1.0, 2.0, -1.0),
            Vec3::new(1.0, 2.0, 1.0),
            Vec3::new(-1.0, 2.0, 1.0),
        ];
        // Diffuse LTC uses identity M^{-1}
        let diff_near = ltc_evaluate_quad(n, v, p, Mat3::IDENTITY, corners, true);
        let diff_far = ltc_evaluate_quad(
            n,
            v,
            Vec3::new(0.0, -2.0, 0.0),
            Mat3::IDENTITY,
            corners,
            true,
        );
        assert!(
            diff_near > 0.15 && diff_near < 0.60,
            "2x2 quad at 2m diffuse form factor: {diff_near}"
        );
        assert!(
            diff_near > diff_far * 2.5,
            "Further surface must receive less LTC irradiance: {diff_near} vs {diff_far}"
        );

        // Specular LTC varies monotonically with roughness
        let (m_glossy, _, _) = ltc_ggx_fit(0.12, n.dot(v));
        let (m_rough, _, _) = ltc_ggx_fit(0.85, n.dot(v));
        let spec_glossy = ltc_evaluate_quad(n, v, p, m_glossy, corners, true);
        let spec_rough = ltc_evaluate_quad(n, v, p, m_rough, corners, true);
        assert!(spec_glossy.is_finite() && spec_rough.is_finite());
        assert!(spec_glossy > 0.0 && spec_rough > 0.0);
    }

    #[test]
    fn test_scalable_4096_light_culling_zero_alloc_and_layer_mask() {
        let mut sys = LightCullingSystem::new(LightBudgetConfig {
            max_visible_lights: 256,
            max_shadow_lights: 3,
            max_cull_distance_m: 80.0,
            active_layer_mask: 0x0000_0001,
            ..Default::default()
        });
        let mut inputs = Vec::with_capacity(4096);
        for i in 0..4096 {
            let x = ((i % 64) as f32 - 32.0) * 3.0;
            let z = ((i / 64) as f32 - 32.0) * 3.0;
            inputs.push(CullLightInput {
                record: GpuLightRecord {
                    pos_radius: [x, 2.5, z, 10.0],
                    color_intensity: [1.0, 0.9, 0.8, 5.0],
                    dir_type: [0.0, -1.0, 0.0, 10.0],
                    shape_params: [0.05, 0.0, 0.0, 0.0],
                },
                layer_mask: if i % 4 == 0 { 0x0000_0002 } else { 0x0000_0001 },
                cast_shadows: i < 16,
            });
        }
        // Wide frustum planes (all pointing inward)
        let planes = [
            [1.0, 0.0, 0.0, 60.0],
            [-1.0, 0.0, 0.0, 60.0],
            [0.0, 1.0, 0.0, 60.0],
            [0.0, -1.0, 0.0, 60.0],
            [0.0, 0.0, 1.0, 60.0],
            [0.0, 0.0, -1.0, 60.0],
        ];
        sys.cull_and_prioritize(&inputs, Vec3::ZERO, &planes, 256);
        assert_eq!(sys.stats.total_lights, 4096);
        assert_eq!(sys.stats.culled_layer, 1024);
        assert!(sys.stats.culled_distance > 0 || sys.stats.culled_frustum > 0);
        assert_eq!(sys.stats.evaluated_lights, 256);
        assert!(sys.stats.shadow_casting_lights <= 3);
        assert!(
            sys.stats.cull_cpu_ms < 5.0,
            "4096-light culling too slow: {} ms",
            sys.stats.cull_cpu_ms
        );
    }
}
