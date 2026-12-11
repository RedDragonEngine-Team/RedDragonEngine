//! Mandato 29 §4 — DragonLighting: 3D Froxel Clustered Light Grid (16x9x24) &
//! ReSTIR-Lite Direct Illumination Reservoir Sampling (CPU + Vulkan Compute WGSL).

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, Serialize, Deserialize)]
pub struct ClusteredLightPod {
    pub pos_radius: [f32; 4],      // xyz = world_pos, w = radius_m
    pub color_intensity: [f32; 4], // rgb = linear color, w = intensity
}

/// 3D Froxel Clustered Light Grid configuration (Doom 2016 / UE5 Clustered Deferred style).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ClusteredLightGridConfig {
    pub tiles_x: u32,
    pub tiles_y: u32,
    pub slices_z: u32,
    pub z_near: f32,
    pub z_far: f32,
    pub max_lights_per_cluster: u32,
}

impl Default for ClusteredLightGridConfig {
    fn default() -> Self {
        Self {
            tiles_x: 16,
            tiles_y: 9,
            slices_z: 24,
            z_near: 0.1,
            z_far: 250.0,
            max_lights_per_cluster: 64,
        }
    }
}

impl ClusteredLightGridConfig {
    pub fn total_clusters(&self) -> usize {
        (self.tiles_x * self.tiles_y * self.slices_z) as usize
    }

    /// Maps linear view-space depth `z` into logarithmic Z-slice index `0..slices_z`.
    pub fn depth_to_slice(&self, view_z: f32) -> u32 {
        let z = view_z.clamp(self.z_near, self.z_far);
        let ratio = (self.z_far / self.z_near.max(1e-4)).ln();
        let norm = (z / self.z_near.max(1e-4)).ln() / ratio.max(1e-4);
        ((norm * self.slices_z as f32).floor() as u32).min(self.slices_z.saturating_sub(1))
    }

    /// Assigns lights to logarithmic depth slices, returning total active light-cluster assignments.
    pub fn assign_lights_by_depth_slices(&self, lights_view_z: &[(f32, f32)]) -> Vec<Vec<u32>> {
        let mut slices = vec![Vec::new(); self.slices_z as usize];
        for (idx, &(vz, rad)) in lights_view_z.iter().enumerate() {
            let z_min = (vz - rad).max(self.z_near);
            let z_max = (vz + rad).min(self.z_far);
            if z_max < self.z_near || z_min > self.z_far {
                continue;
            }
            let s0 = self.depth_to_slice(z_min);
            let s1 = self.depth_to_slice(z_max);
            for s in s0..=s1 {
                if (slices[s as usize].len() as u32) < self.max_lights_per_cluster {
                    slices[s as usize].push(idx as u32);
                }
            }
        }
        slices
    }
}

/// ReSTIR-Lite Direct Illumination Weighted Reservoir (Bitterli et al. 2020).
#[derive(Debug, Clone, Copy, Default)]
pub struct LightReservoir {
    pub selected_light: u32,
    pub weight_sum: f32,
    pub m_samples: u32,
    pub target_pdf: f32,
}

impl LightReservoir {
    /// Updates reservoir with candidate light `light_idx`, weight `w`, and uniform random `u in [0, 1)`.
    pub fn update(&mut self, light_idx: u32, weight: f32, target_pdf: f32, u: f32) {
        self.m_samples += 1;
        if weight <= 0.0 {
            return;
        }
        self.weight_sum += weight;
        if u * self.weight_sum < weight {
            self.selected_light = light_idx;
            self.target_pdf = target_pdf;
        }
    }

    /// Combines another temporal/spatial neighbor reservoir into `self`.
    pub fn combine(&mut self, other: &Self, neighbor_target_pdf: f32, u: f32) {
        let w_other = neighbor_target_pdf * other.unbiased_weight() * other.m_samples as f32;
        let prev_m = self.m_samples;
        self.update(other.selected_light, w_other, neighbor_target_pdf, u);
        self.m_samples = prev_m + other.m_samples;
    }

    /// Final unbiased contribution weight `W = weight_sum / (M * p_hat)`.
    pub fn unbiased_weight(&self) -> f32 {
        if self.m_samples == 0 || self.target_pdf <= 1e-6 {
            0.0
        } else {
            self.weight_sum / (self.m_samples as f32 * self.target_pdf)
        }
    }

    /// Mandato 30 §4: Clamps temporal history confidence `M <= max_m` (typically `20`) so
    /// moving/toggled lights react immediately without multi-second temporal lag!
    pub fn clamp_history_m(&mut self, max_m: u32) {
        if self.m_samples > max_m && max_m > 0 {
            let scale = max_m as f32 / self.m_samples as f32;
            self.weight_sum *= scale;
            self.m_samples = max_m;
        }
    }

    /// Mandato 31 WS03: Reservoir visibility validation — zeroes reused temporal/spatial reservoir
    /// weight when a shadow ray between receiver and selected sample/light becomes occluded,
    /// eliminating ReSTIR light leaking across thin walls and moving doors!
    pub fn validate_visibility(&mut self, is_unoccluded: bool) {
        if !is_unoccluded {
            self.weight_sum = 0.0;
            self.target_pdf = 0.0;
        }
    }
}

/// Mandato 31 WS03: ReSTIR GI Indirect Sample Reservoir storing hit position, normal, and outgoing radiance.
#[derive(Debug, Clone, Copy, Default)]
pub struct GiIndirectReservoir {
    pub sample_pos: Vec3,
    pub sample_normal: Vec3,
    pub sample_radiance: Vec3,
    pub weight_sum: f32,
    pub m_samples: u32,
    pub target_pdf: f32,
}

impl GiIndirectReservoir {
    pub fn update(
        &mut self,
        pos: Vec3,
        normal: Vec3,
        radiance: Vec3,
        receiver_pos: Vec3,
        receiver_n: Vec3,
        u: f32,
    ) {
        self.m_samples += 1;
        let wi = (pos - receiver_pos).normalize_or_zero();
        let cos_r = receiver_n.normalize_or_zero().dot(wi).max(0.0);
        let lum = 0.2126 * radiance.x + 0.7152 * radiance.y + 0.0722 * radiance.z;
        let p_hat = lum * cos_r;
        if p_hat <= 1e-6 {
            return;
        }
        self.weight_sum += p_hat;
        if u * self.weight_sum < p_hat {
            self.sample_pos = pos;
            self.sample_normal = normal;
            self.sample_radiance = radiance;
            self.target_pdf = p_hat;
        }
    }

    pub fn validate_visibility(&mut self, visible: bool) {
        if !visible {
            self.weight_sum = 0.0;
            self.target_pdf = 0.0;
            self.sample_radiance = Vec3::ZERO;
        }
    }

    pub fn evaluate_indirect_diffuse(&self, receiver_pos: Vec3, receiver_n: Vec3) -> Vec3 {
        if self.m_samples == 0 || self.target_pdf <= 1e-6 {
            return Vec3::ZERO;
        }
        let wi = (self.sample_pos - receiver_pos).normalize_or_zero();
        let cos_r = receiver_n.normalize_or_zero().dot(wi).max(0.0);
        let w = self.weight_sum / (self.m_samples as f32 * self.target_pdf);
        self.sample_radiance * (cos_r * w / std::f32::consts::PI)
    }
}

/// Evaluates bent-normal directional ambient occlusion specular/diffuse gating (§4).
pub fn evaluate_bent_normal_ao(shading_normal: Vec3, bent_normal: Vec3, ao: f32) -> (f32, f32) {
    let n = shading_normal.normalize_or_zero();
    let bn = bent_normal.normalize_or_zero();
    let alignment = n.dot(bn).clamp(0.0, 1.0);
    let diffuse_ao = ao.clamp(0.0, 1.0);
    // Specular occlusion (Lagarde / Jiménez) tightens when bent normal diverges from shading normal
    let spec_ao =
        (diffuse_ao.powf(1.5 - 0.5 * alignment) * (0.5 + 0.5 * alignment)).clamp(0.0, 1.0);
    (diffuse_ao, spec_ao)
}

/// Evaluates target PDF (unshadowed luminance contribution) of a point light at `world_pos`.
pub fn light_target_pdf(light: &ClusteredLightPod, world_pos: Vec3, normal: Vec3) -> f32 {
    let lpos = Vec3::new(
        light.pos_radius[0],
        light.pos_radius[1],
        light.pos_radius[2],
    );
    let radius = light.pos_radius[3].max(0.1);
    let to_l = lpos - world_pos;
    let dist_sq = to_l.length_squared();
    if dist_sq >= radius * radius {
        return 0.0;
    }
    let dist = dist_sq.sqrt().max(0.05);
    let ndl = normal.normalize_or_zero().dot(to_l / dist).max(0.0);
    let atten = (1.0 - (dist / radius)).clamp(0.0, 1.0).powi(2) / (dist_sq + 0.25);
    let lum = 0.2126 * light.color_intensity[0]
        + 0.7152 * light.color_intensity[1]
        + 0.0722 * light.color_intensity[2];
    lum * light.color_intensity[3] * ndl * atten
}

/// WGSL compute shader for ReSTIR-Lite Direct Illumination reservoir evaluation (validated via naga).
pub const CLUSTERED_RESTIR_WGSL: &str = r#"
struct RestirSample {
    pos_seed: vec4<f32>,    // xyz = world_pos, w = seed
    normal_pad: vec4<f32>,  // xyz = normal
    light0_pr: vec4<f32>,   // xyz = pos, w = radius
    light0_ci: vec4<f32>,   // rgb = color, w = intensity
    light1_pr: vec4<f32>,   // xyz = pos, w = radius
    light1_ci: vec4<f32>,   // rgb = color, w = intensity
    out_res: vec4<f32>,     // x = selected_light_f32, y = weight_sum, z = unbiased_W, w = radiance_luma
};

@group(0) @binding(0) var<storage, read_write> samples: array<RestirSample>;

fn eval_pdf(lpr: vec4<f32>, lci: vec4<f32>, p: vec3<f32>, n: vec3<f32>) -> f32 {
    let dvec = lpr.xyz - p;
    let d2 = dot(dvec, dvec);
    let r = max(lpr.w, 0.1);
    if (d2 >= r * r) { return 0.0; }
    let dist = max(sqrt(d2), 0.05);
    let ndl = max(dot(n, dvec / dist), 0.0);
    let fall = clamp(1.0 - dist / r, 0.0, 1.0);
    let atten = (fall * fall) / (d2 + 0.25);
    let lum = dot(lci.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    return lum * lci.w * ndl * atten;
}

@compute @workgroup_size(64)
fn clustered_restir_main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= arrayLength(&samples)) { return; }
    let s = samples[id.x];
    let p = s.pos_seed.xyz;
    let n = normalize(s.normal_pad.xyz);
    let u = fract(s.pos_seed.w);

    let p0 = eval_pdf(s.light0_pr, s.light0_ci, p, n);
    let p1 = eval_pdf(s.light1_pr, s.light1_ci, p, n);
    let wsum = p0 + p1;
    var sel = 0.0;
    var sel_pdf = p0;
    if (wsum > 1e-6 && u * wsum >= p0) {
        sel = 1.0;
        sel_pdf = p1;
    }
    let w_unbiased = select(0.0, wsum / max(2.0 * sel_pdf, 1e-6), sel_pdf > 1e-6);
    samples[id.x].out_res = vec4<f32>(sel, wsum, w_unbiased, sel_pdf * w_unbiased);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::{compile_wgsl_to_spirv, ShaderStage};

    #[test]
    fn clustered_grid_and_restir_reservoir_compile_and_conserve_expectation() {
        let spv = compile_wgsl_to_spirv(
            CLUSTERED_RESTIR_WGSL,
            "clustered_restir_main",
            ShaderStage::Compute,
        )
        .expect("CLUSTERED_RESTIR_WGSL must compile via naga");
        assert!(!spv.is_empty());

        let grid = ClusteredLightGridConfig::default();
        assert_eq!(grid.total_clusters(), 16 * 9 * 24);
        let assigned =
            grid.assign_lights_by_depth_slices(&[(2.0, 1.5), (45.0, 8.0), (180.0, 20.0)]);
        assert!(assigned.iter().any(|s| s.contains(&0)));
        assert!(assigned.iter().any(|s| s.contains(&2)));

        let mut r1 = LightReservoir::default();
        r1.update(0, 1.2, 1.2, 0.1);
        r1.update(1, 3.8, 3.8, 0.5);
        assert_eq!(r1.selected_light, 1);
        assert!((r1.unbiased_weight() * r1.target_pdf - 2.5).abs() < 1e-4);
    }
}
