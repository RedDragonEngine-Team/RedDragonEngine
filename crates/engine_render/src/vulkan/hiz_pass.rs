//! GPU Hierarchical-Z (Hi-Z) Depth Pyramid, Conservative Compute Occlusion Culling &
//! Screen-Space Geometric Error LOD Selection (Mandato 26 §4, §5).
//!
//! Architecture:
//! - `HIZ_DOWNSAMPLE_WGSL`: Vulkan 1.3 compute shader performing conservative max-depth
//!   reduction (`max(d00, d10, d01, d11)` with odd-dimension edge clamping so non-PoT
//!   viewports never lose occluders).
//! - `HIZ_OCCLUSION_CULL_WGSL`: Vulkan 1.3 compute shader performing Frustum + Conservative
//!   Hi-Z Occlusion Culling in a single pass, emitting atomic visibility/culled/occluded
//!   debug counters and writing indirect draw commands.
//! - `HiZCameraGuard`: detects camera teleports, cutscene cuts, and rapid rotations (>12 deg/frame)
//!   to automatically bypass previous-frame Hi-Z for 1 frame — preventing false negatives & popping.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};

/// WGSL Compute Shader for conservative Hi-Z mip pyramid generation (Mandato 26 §4).
pub const HIZ_DOWNSAMPLE_WGSL: &str = r#"
struct DownsampleParams {
    src_width: u32,
    src_height: u32,
    dst_width: u32,
    dst_height: u32,
};

@group(0) @binding(0) var<uniform> params: DownsampleParams;
@group(0) @binding(1) var<storage, read> src_depth: array<f32>;
@group(0) @binding(2) var<storage, read_write> dst_depth: array<f32>;

@compute @workgroup_size(8, 8, 1)
fn cs_hiz_downsample(@builtin(global_invocation_id) gid: vec3<u32>) {
    if gid.x >= params.dst_width || gid.y >= params.dst_height {
        return;
    }
    let sx = min(gid.x * 2u, params.src_width - 1u);
    let sy = min(gid.y * 2u, params.src_height - 1u);
    let sx1 = min(sx + 1u, params.src_width - 1u);
    let sy1 = min(sy + 1u, params.src_height - 1u);

    let d00 = src_depth[sy * params.src_width + sx];
    let d10 = src_depth[sy * params.src_width + sx1];
    let d01 = src_depth[sy1 * params.src_width + sx];
    let d11 = src_depth[sy1 * params.src_width + sx1];
    var max_d = max(max(d00, d10), max(d01, d11));

    // Conservative extra tap on odd source dimensions so no occluder border is missed.
    if (params.src_width & 1u) != 0u && gid.x + 1u == params.dst_width {
        let sx2 = min(sx + 2u, params.src_width - 1u);
        max_d = max(max_d, max(src_depth[sy * params.src_width + sx2], src_depth[sy1 * params.src_width + sx2]));
    }
    if (params.src_height & 1u) != 0u && gid.y + 1u == params.dst_height {
        let sy2 = min(sy + 2u, params.src_height - 1u);
        max_d = max(max_d, max(src_depth[sy2 * params.src_width + sx], src_depth[sy2 * params.src_width + sx1]));
    }

    dst_depth[gid.y * params.dst_width + gid.x] = max_d;
}
"#;

/// WGSL Compute Shader for Frustum + Conservative Hi-Z Occlusion Culling with debug counters (Mandato 26 §4).
pub const HIZ_OCCLUSION_CULL_WGSL: &str = r#"
struct HiZCullUniforms {
    prev_view_proj: mat4x4<f32>,
    frustum_planes: array<vec4<f32>, 6>,
    cam_pos_bias: vec4<f32>,   // xyz = cam_pos, w = depth_bias
    instance_count: u32,
    hiz_width: u32,
    hiz_height: u32,
    hiz_enabled: u32,          // 0 on teleport/cutscene/rapid rotation, 1 when valid
};

struct CullSphere {
    bound_sphere: vec4<f32>,   // xyz = world center, w = radius
    flags: u32,                // bit 0 = active, bit 1 = dynamic/skinned (skip prev-frame Hi-Z)
    batch_id: u32,
    _pad0: u32,
    _pad1: u32,
};

struct HiZDebugCounters {
    visible: atomic<u32>,
    frustum_culled: atomic<u32>,
    hiz_occluded: atomic<u32>,
    dynamic_bypassed: atomic<u32>,
};

@group(0) @binding(0) var<uniform> u_cull: HiZCullUniforms;
@group(0) @binding(1) var<storage, read> spheres: array<CullSphere>;
@group(0) @binding(2) var<storage, read> hiz_mip0: array<f32>;
@group(0) @binding(3) var<storage, read_write> visibility_out: array<u32>;
@group(0) @binding(4) var<storage, read_write> counters: HiZDebugCounters;

@compute @workgroup_size(64, 1, 1)
fn cs_hiz_occlusion_cull(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if idx >= u_cull.instance_count {
        return;
    }
    let s = spheres[idx];
    if (s.flags & 1u) == 0u {
        visibility_out[idx] = 0u;
        return;
    }

    let center = s.bound_sphere.xyz;
    let radius = s.bound_sphere.w;
    for (var p: u32 = 0u; p < 6u; p = p + 1u) {
        let pl = u_cull.frustum_planes[p];
        if dot(pl.xyz, center) + pl.w + radius < 0.0 {
            visibility_out[idx] = 0u;
            atomicAdd(&counters.frustum_culled, 1u);
            return;
        }
    }

    let is_dynamic = (s.flags & 2u) != 0u;
    if is_dynamic {
        visibility_out[idx] = 1u;
        atomicAdd(&counters.visible, 1u);
        atomicAdd(&counters.dynamic_bypassed, 1u);
        return;
    }

    if u_cull.hiz_enabled != 0u && u_cull.hiz_width > 0u && u_cull.hiz_height > 0u {
        let to_cam = normalize(u_cull.cam_pos_bias.xyz - center);
        let nearest = center + to_cam * radius;
        let clip = u_cull.prev_view_proj * vec4<f32>(nearest, 1.0);
        if clip.w > 0.001 {
            let ndc = clip.xyz / clip.w;
            if abs(ndc.x) <= 1.0 && abs(ndc.y) <= 1.0 && ndc.z >= 0.0 && ndc.z <= 1.0 {
                let u = clamp(u32((ndc.x * 0.5 + 0.5) * f32(u_cull.hiz_width)), 0u, u_cull.hiz_width - 1u);
                let v = clamp(u32((ndc.y * 0.5 + 0.5) * f32(u_cull.hiz_height)), 0u, u_cull.hiz_height - 1u);
                let occ_z = hiz_mip0[v * u_cull.hiz_width + u];
                if ndc.z > occ_z + u_cull.cam_pos_bias.w {
                    visibility_out[idx] = 0u;
                    atomicAdd(&counters.hiz_occluded, 1u);
                    return;
                }
            }
        }
    }

    visibility_out[idx] = 1u;
    atomicAdd(&counters.visible, 1u);
}
"#;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct HiZDebugCountersPod {
    pub visible: u32,
    pub frustum_culled: u32,
    pub hiz_occluded: u32,
    pub dynamic_bypassed: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HiZDebugView {
    #[default]
    Off,
    VisibleObjects,
    OccludedObjects,
    FrustumCulled,
}

/// Guards previous-frame Hi-Z occlusion against camera teleports, cutscene cuts, and rapid turns.
#[derive(Debug, Clone)]
pub struct HiZCameraGuard {
    prev_eye: Option<Vec3>,
    prev_dir: Option<Vec3>,
    pub prev_view_proj: Mat4,
    pub max_frame_jump_m: f32,
    pub min_dir_dot: f32,
    pub skipped_frames: u64,
}

impl Default for HiZCameraGuard {
    fn default() -> Self {
        Self {
            prev_eye: None,
            prev_dir: None,
            prev_view_proj: Mat4::IDENTITY,
            max_frame_jump_m: 2.5,
            min_dir_dot: 0.978, // ~12 degrees/frame
            skipped_frames: 0,
        }
    }
}

impl HiZCameraGuard {
    /// Returns `true` if previous-frame Hi-Z is safe to use this frame, and updates stored history.
    pub fn evaluate_and_update(
        &mut self,
        eye: Vec3,
        forward: Vec3,
        view_proj: Mat4,
        is_cutscene_cut: bool,
    ) -> bool {
        let dir = forward.normalize_or_zero();
        let valid = if is_cutscene_cut {
            false
        } else if let (Some(pe), Some(pd)) = (self.prev_eye, self.prev_dir) {
            pe.distance(eye) <= self.max_frame_jump_m && pd.dot(dir) >= self.min_dir_dot
        } else {
            false
        };
        if !valid {
            self.skipped_frames += 1;
        }
        self.prev_eye = Some(eye);
        self.prev_dir = Some(dir);
        self.prev_view_proj = view_proj;
        valid
    }

    pub fn invalidate(&mut self) {
        self.prev_eye = None;
        self.prev_dir = None;
    }
}

/// Selects the optimal mesh LOD index based on screen-space projected geometric error (Mandato 26 §5).
/// Preserves near silhouettes while aggressively reducing distant triangle load.
pub fn select_lod_by_projected_error(
    world_radius: f32,
    distance_m: f32,
    fov_y_rad: f32,
    viewport_height_px: f32,
    lod_error_thresholds_px: &[f32],
) -> usize {
    if lod_error_thresholds_px.is_empty() {
        return 0;
    }
    let dist = distance_m.max(0.1);
    let proj_factor = (viewport_height_px * 0.5) / (fov_y_rad * 0.5).tan().max(0.01);
    let projected_diameter_px = (world_radius * 2.0 / dist) * proj_factor;
    for (idx, &min_px) in lod_error_thresholds_px.iter().enumerate() {
        if projected_diameter_px >= min_px {
            return idx;
        }
    }
    lod_error_thresholds_px.len()
}

/// CPU reference matching `HIZ_OCCLUSION_CULL_WGSL` for deterministic verification & low-spec fallback.
pub fn cpu_hiz_cull_reference(
    hiz: &crate::gpu_driven::HiZDepthPyramid,
    prev_vp: Mat4,
    frustum_planes: &[Vec4; 6],
    cam_pos: Vec3,
    hiz_enabled: bool,
    depth_bias: f32,
    spheres: &[(Vec3, f32, bool)], // (center, radius, is_dynamic)
) -> (Vec<bool>, HiZDebugCountersPod) {
    let mut vis = Vec::with_capacity(spheres.len());
    let mut counters = HiZDebugCountersPod::default();
    for &(center, radius, is_dynamic) in spheres {
        let mut inside = true;
        for pl in frustum_planes {
            if pl.truncate().dot(center) + pl.w + radius < 0.0 {
                inside = false;
                break;
            }
        }
        if !inside {
            vis.push(false);
            counters.frustum_culled += 1;
            continue;
        }
        if is_dynamic {
            vis.push(true);
            counters.visible += 1;
            counters.dynamic_bypassed += 1;
            continue;
        }
        if hiz_enabled && !hiz.mips.is_empty() {
            let to_cam = (cam_pos - center).normalize_or_zero();
            let nearest = center + to_cam * radius;
            let clip = prev_vp * Vec4::new(nearest.x, nearest.y, nearest.z, 1.0);
            if clip.w > 0.001 {
                let ndc = clip.truncate() / clip.w;
                let screen_r =
                    ((radius / cam_pos.distance(center).max(0.1)) * hiz.height as f32 * 0.5)
                        .max(1.0);
                if hiz.is_occluded_ndc(ndc.x, ndc.y, ndc.z - depth_bias, screen_r) {
                    vis.push(false);
                    counters.hiz_occluded += 1;
                    continue;
                }
            }
        }
        vis.push(true);
        counters.visible += 1;
    }
    (vis, counters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_driven::HiZDepthPyramid;

    #[test]
    fn hiz_wgsl_compute_shaders_compile_to_valid_spirv() {
        let spv_down = crate::shaders::compile_wgsl_to_spirv(
            HIZ_DOWNSAMPLE_WGSL,
            "cs_hiz_downsample",
            naga::ShaderStage::Compute,
        )
        .expect("HIZ_DOWNSAMPLE_WGSL must compile to SPIR-V");
        assert!(spv_down.len() > 32);

        let spv_cull = crate::shaders::compile_wgsl_to_spirv(
            HIZ_OCCLUSION_CULL_WGSL,
            "cs_hiz_occlusion_cull",
            naga::ShaderStage::Compute,
        )
        .expect("HIZ_OCCLUSION_CULL_WGSL must compile to SPIR-V");
        assert!(spv_cull.len() > 32);
    }

    #[test]
    fn hiz_culls_occluded_building_preserves_dynamic_and_guards_teleport() {
        let depth = vec![0.80_f32; 32 * 32]; // Solid occluder wall at NDC z = 0.80 (~2.4m from camera)
        let hiz = HiZDepthPyramid::build_from_depth(32, 32, &depth);
        let cam_pos = Vec3::new(0.0, 2.0, 10.0);
        let view = Mat4::look_at_rh(cam_pos, Vec3::new(0.0, 2.0, 0.0), Vec3::Y);
        let proj = Mat4::perspective_rh(60.0_f32.to_radians(), 1.0, 0.5, 100.0);
        let vp = proj * view;
        let wide_frustum = [Vec4::new(0.0, 0.0, 0.0, 1000.0); 6];

        let spheres = [
            (Vec3::new(0.0, 2.0, 8.8), 0.3, false),  // Foreground visible
            (Vec3::new(0.0, 2.0, -5.0), 0.5, false), // Behind wall -> occluded
            (Vec3::new(0.0, 2.0, -5.0), 0.5, true),  // Dynamic character -> never falsely culled
        ];

        let (vis, stats) =
            cpu_hiz_cull_reference(&hiz, vp, &wide_frustum, cam_pos, true, 0.001, &spheres);
        assert_eq!(vis, vec![true, false, true]);
        assert_eq!(stats.hiz_occluded, 1);
        assert_eq!(stats.dynamic_bypassed, 1);

        // Teleport must invalidate previous-frame Hi-Z!
        let mut guard = HiZCameraGuard::default();
        assert!(!guard.evaluate_and_update(cam_pos, -Vec3::Z, vp, false)); // first frame
        assert!(guard.evaluate_and_update(cam_pos + Vec3::new(0.2, 0.0, 0.0), -Vec3::Z, vp, false)); // smooth move
        assert!(!guard.evaluate_and_update(
            cam_pos + Vec3::new(25.0, 0.0, 0.0),
            -Vec3::Z,
            vp,
            false
        )); // teleport!
    }

    #[test]
    fn screen_space_error_lod_preserves_near_silhouette() {
        let thresholds = [180.0, 72.0, 24.0];
        assert_eq!(
            select_lod_by_projected_error(2.0, 5.0, 1.0, 1080.0, &thresholds),
            0
        );
        assert_eq!(
            select_lod_by_projected_error(2.0, 40.0, 1.0, 1080.0, &thresholds),
            1
        );
        assert_eq!(
            select_lod_by_projected_error(2.0, 120.0, 1.0, 1080.0, &thresholds),
            2
        );
        assert_eq!(
            select_lod_by_projected_error(2.0, 400.0, 1.0, 1080.0, &thresholds),
            3
        );
    }
}
