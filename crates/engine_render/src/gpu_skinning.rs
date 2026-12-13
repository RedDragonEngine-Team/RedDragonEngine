//! GPU Skeletal Skinning Buffer (`GpuSkinningUniform` + `GpuSkinningSystem`).
//! Four/eight-influence compute LBS and volume-preserving Dual Quaternion Skinning (DQS)
//! shared by the Vulkan viewport and numerical tests.

use bytemuck::{Pod, Zeroable};
use glam::Mat4;

pub const MAX_SKIN_BONES: usize = 64;
pub const MAX_GPU_MORPH_TARGETS: usize = 4;
/// Flag bit 2 in `GpuSkinningUniform.flags[0]`: enable volume-preserving GPU Dual Quaternion Skinning (DQS).
pub const SKIN_FLAG_DQS: u32 = 4;
pub(crate) const SKIN_POSITION_STRIDE: u32 = std::mem::size_of::<[f32; 3]>() as u32;

/// Storage stride 20: four byte-sized indices into the compact palette and FP32 weights.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct PackedSkinWeight {
    pub joints: u32,
    pub weights: [f32; 4],
}

/// GPU 4/8-bone Linear Blend Skinning (LBS) & Dual Quaternion Skinning (DQS) compute shader.
/// The scalar arrays match `engine_core::mesh::Vertex` without WGSL vec3 padding.
pub const GPU_SKINNING_COMPUTE_WGSL: &str = r#"
struct Vertex {
    pos: array<f32, 3>,
    normal: array<f32, 3>,
    uv: array<f32, 2>,
    color: array<f32, 4>,
};

struct SkinWeight {
    joints: u32,
    weights: array<f32, 4>,
};

struct SkinUniform {
    bones: array<mat4x4<f32>, 64>,
    flags: vec4<u32>, // bit0=skin, bit1=secondary8, bit2=DQS; y=bone_count; z=vertex_count; w=morph_count
    morph_weights: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u_skin: SkinUniform;
@group(0) @binding(1) var<storage, read> rest_verts: array<Vertex>;
// Five words per influence set (packed joint IDs + four FP32 weights), followed by
// target-major six-word morph records (position and normal deltas).
@group(0) @binding(2) var<storage, read> skin_data: array<u32>;
@group(0) @binding(3) var<storage, read_write> out_verts: array<Vertex>;
@group(0) @binding(4) var<uniform> previous_skin: SkinUniform;
@group(0) @binding(5) var<storage, read_write> previous_positions: array<array<f32, 3>>;

fn skin_matrix(primary: SkinWeight, secondary: SkinWeight, has_secondary: bool, history: bool) -> mat4x4<f32> {
    var flags = u_skin.flags;
    if history {
        flags = previous_skin.flags;
    }
    if (flags.x & 1u) == 0u {
        return mat4x4<f32>(
            vec4<f32>(1.0, 0.0, 0.0, 0.0), vec4<f32>(0.0, 1.0, 0.0, 0.0),
            vec4<f32>(0.0, 0.0, 1.0, 0.0), vec4<f32>(0.0, 0.0, 0.0, 1.0),
        );
    }
    let count = min(flags.y, 64u);
    let result = skin_four(primary, history, count);
    if has_secondary {
        return result + skin_four(secondary, history, count);
    }
    return result;
}

fn read_weights(base: u32) -> SkinWeight {
    return SkinWeight(skin_data[base], array<f32, 4>(
        bitcast<f32>(skin_data[base + 1u]), bitcast<f32>(skin_data[base + 2u]),
        bitcast<f32>(skin_data[base + 3u]), bitcast<f32>(skin_data[base + 4u]),
    ));
}

fn skin_four(sw: SkinWeight, history: bool, count: u32) -> mat4x4<f32> {
    var m = mat4x4<f32>();
    for (var influence = 0u; influence < 4u; influence++) {
        let joint = (sw.joints >> (influence * 8u)) & 255u;
        let weight = sw.weights[influence];
        if weight > 0.0 && joint < count {
            if history {
                m += previous_skin.bones[joint] * weight;
            } else {
                m += u_skin.bones[joint] * weight;
            }
        }
    }
    return m;
}

fn delta_vec3(base: u32) -> vec3<f32> {
    return vec3<f32>(bitcast<f32>(skin_data[base]),
                     bitcast<f32>(skin_data[base + 1u]),
                     bitcast<f32>(skin_data[base + 2u]));
}

struct DualQuat {
    real: vec4<f32>, // (x, y, z, w)
    dual: vec4<f32>,
};

fn quat_mul(a: vec4<f32>, b: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(
        a.w * b.x + a.x * b.w + a.y * b.z - a.z * b.y,
        a.w * b.y - a.x * b.z + a.y * b.w + a.z * b.x,
        a.w * b.z + a.x * b.y - a.y * b.x + a.z * b.w,
        a.w * b.w - a.x * b.x - a.y * b.y - a.z * b.z,
    );
}

fn mat4_to_dq(m: mat4x4<f32>) -> DualQuat {
    let m00 = m[0].x; let m01 = m[1].x; let m02 = m[2].x;
    let m10 = m[0].y; let m11 = m[1].y; let m12 = m[2].y;
    let m20 = m[0].z; let m21 = m[1].z; let m22 = m[2].z;
    let trace = m00 + m11 + m22;
    var q = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    if trace > 0.0 {
        let s = sqrt(trace + 1.0) * 2.0;
        q = vec4<f32>((m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s);
    } else if m00 > m11 && m00 > m22 {
        let s = sqrt(max(1.0 + m00 - m11 - m22, 1e-8)) * 2.0;
        q = vec4<f32>(0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s);
    } else if m11 > m22 {
        let s = sqrt(max(1.0 + m11 - m00 - m22, 1e-8)) * 2.0;
        q = vec4<f32>((m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s);
    } else {
        let s = sqrt(max(1.0 + m22 - m00 - m11, 1e-8)) * 2.0;
        q = vec4<f32>((m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s);
    }
    let q_len = length(q);
    if q_len > 1e-6 {
        q = q / q_len;
    } else {
        q = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let t = vec4<f32>(m[3].x, m[3].y, m[3].z, 0.0);
    let dual = quat_mul(t, q) * 0.5;
    return DualQuat(q, dual);
}

fn blend_dq(primary: SkinWeight, secondary: SkinWeight, has_secondary: bool, history: bool) -> DualQuat {
    var flags = u_skin.flags;
    if history {
        flags = previous_skin.flags;
    }
    let count = min(flags.y, 64u);
    var sum_r = vec4<f32>(0.0);
    var sum_d = vec4<f32>(0.0);
    var ref_r = vec4<f32>(0.0, 0.0, 0.0, 1.0);
    var has_ref = false;

    for (var set_idx = 0u; set_idx < 2u; set_idx++) {
        if set_idx == 1u && !has_secondary {
            break;
        }
        var sw = primary;
        if set_idx == 1u {
            sw = secondary;
        }
        for (var influence = 0u; influence < 4u; influence++) {
            let joint = (sw.joints >> (influence * 8u)) & 255u;
            let weight = sw.weights[influence];
            if weight > 0.0 && joint < count {
                var m = u_skin.bones[joint];
                if history {
                    m = previous_skin.bones[joint];
                }
                let dq = mat4_to_dq(m);
                var r = dq.real;
                var d = dq.dual;
                if !has_ref {
                    ref_r = r;
                    has_ref = true;
                } else if dot(r, ref_r) < 0.0 {
                    r = -r;
                    d = -d;
                }
                sum_r += r * weight;
                sum_d += d * weight;
            }
        }
    }
    let norm = length(sum_r);
    if norm > 1e-6 {
        let inv = 1.0 / norm;
        return DualQuat(sum_r * inv, sum_d * inv);
    }
    return DualQuat(vec4<f32>(0.0, 0.0, 0.0, 1.0), vec4<f32>(0.0));
}

fn dq_transform_pos(dq: DualQuat, p: vec3<f32>) -> vec3<f32> {
    let q = dq.real.xyz;
    let w = dq.real.w;
    let rot_p = p + 2.0 * cross(q, cross(q, p) + w * p);
    let t = 2.0 * (w * dq.dual.xyz - dq.dual.w * q + cross(q, dq.dual.xyz));
    return rot_p + t;
}

fn dq_transform_dir(dq: DualQuat, n: vec3<f32>) -> vec3<f32> {
    let q = dq.real.xyz;
    let w = dq.real.w;
    let rot_n = n + 2.0 * cross(q, cross(q, n) + w * n);
    let len2 = dot(rot_n, rot_n);
    if len2 > 0.0 {
        return rot_n * inverseSqrt(len2);
    }
    return vec3<f32>(0.0);
}

// Cofactor columns give the inverse-transpose up to determinant magnitude.
// Keep the sign for mirrored transforms, without dividing by a small value.
fn skin_normal(m: mat4x4<f32>, normal: vec3<f32>) -> vec3<f32> {
    let x = m[0].xyz;
    let y = m[1].xyz;
    let z = m[2].xyz;
    let cx = cross(y, z);
    let cy = cross(z, x);
    let cz = cross(x, y);
    let determinant = dot(x, cx);
    var result = mat3x3<f32>(cx, cy, cz) * normal;
    if determinant < 0.0 {
        result = -result;
    }
    if dot(result, result) == 0.0 {
        result = (m * vec4<f32>(normal, 0.0)).xyz;
    }
    if dot(result, result) > 0.0 {
        return normalize(result);
    }
    return vec3<f32>(0.0);
}

fn morphed(value: array<f32, 3>, vertex: u32, history: bool, channel: u32) -> vec3<f32> {
    var flags = u_skin.flags;
    var factors = u_skin.morph_weights;
    if history {
        flags = previous_skin.flags;
        factors = previous_skin.morph_weights;
    }
    var result = vec3<f32>(value[0], value[1], value[2]);
    for (var shape = 0u; shape < min(flags.w, 4u); shape++) {
        let weight = factors[shape];
        if weight != 0.0 {
            let stride = select(5u, 10u, (flags.x & 2u) != 0u);
            let base = stride * flags.z + 6u * (shape * flags.z + vertex);
            result += weight * delta_vec3(base + channel);
        }
    }
    return result;
}

@compute @workgroup_size(64, 1, 1)
fn cs_skin_mesh(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if idx < u_skin.flags.z {
        let v = rest_verts[idx];
        // Joint IDs and weights belong to the mesh, not the pose's time sample.
        // Decode once and reuse the records for both current and history.
        let has_secondary = (u_skin.flags.x & 2u) != 0u;
        let base = idx * select(5u, 10u, has_secondary);
        let primary = read_weights(base);
        var secondary = SkinWeight();
        if has_secondary {
            secondary = read_weights(base + 5u);
        }
        var dst = v;
        let use_dqs = (u_skin.flags.x & 4u) != 0u;
        let use_prev_dqs = (previous_skin.flags.x & 4u) != 0u;
        if u_skin.flags.x != 0u || u_skin.flags.w != 0u {
            let mp = morphed(v.pos, idx, false, 0u);
            let mn = morphed(v.normal, idx, false, 3u);
            if use_dqs {
                let dq = blend_dq(primary, secondary, has_secondary, false);
                let pos = dq_transform_pos(dq, mp);
                dst.pos = array<f32, 3>(pos.x, pos.y, pos.z);
                let normal = dq_transform_dir(dq, mn);
                dst.normal = array<f32, 3>(normal.x, normal.y, normal.z);
            } else {
                let current = skin_matrix(primary, secondary, has_secondary, false);
                let pos = current * vec4<f32>(mp, 1.0);
                dst.pos = array<f32, 3>(pos.x, pos.y, pos.z);
                let normal = skin_normal(current, mn);
                dst.normal = array<f32, 3>(normal.x, normal.y, normal.z);
            }
        }
        out_verts[idx] = dst;
        let prev_mp = morphed(v.pos, idx, true, 0u);
        if use_prev_dqs {
            let prev_dq = blend_dq(primary, secondary, has_secondary, true);
            let previous = dq_transform_pos(prev_dq, prev_mp);
            previous_positions[idx] = array<f32, 3>(previous.x, previous.y, previous.z);
        } else {
            let previous = skin_matrix(primary, secondary, has_secondary, true) * vec4<f32>(prev_mp, 1.0);
            previous_positions[idx] = array<f32, 3>(previous.x, previous.y, previous.z);
        }
    }
}
"#;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct GpuSkinningUniform {
    pub bones: [[[f32; 4]; 4]; MAX_SKIN_BONES],
    /// Bit 0 enables skinning; bit 1 adds secondary influence set; bit 2 enables GPU DQS.
    pub flags: [u32; 4],
    pub morph_weights: [f32; MAX_GPU_MORPH_TARGETS],
}

impl Default for GpuSkinningUniform {
    fn default() -> Self {
        Self::identity()
    }
}

impl GpuSkinningUniform {
    pub fn identity() -> Self {
        Self {
            bones: [Mat4::IDENTITY.to_cols_array_2d(); MAX_SKIN_BONES],
            flags: [0, 0, 0, 0],
            morph_weights: [0.0; MAX_GPU_MORPH_TARGETS],
        }
    }

    /// Pack up to 64 computed bone skinning matrices into the GPU uniform block.
    pub fn from_matrices(mats: &[Mat4], enabled: bool) -> Self {
        let mut out = Self::identity();
        let count = mats.len().min(MAX_SKIN_BONES);
        for (i, m) in mats.iter().take(count).enumerate() {
            out.bones[i] = m.to_cols_array_2d();
        }
        out.flags[0] = if enabled && count > 0 { 1 } else { 0 };
        out.flags[1] = count as u32;
        out
    }

    /// Pack a single compute dispatch. The caller must compact larger rigs or use CPU skinning.
    pub fn for_compute(mats: &[Mat4], vertex_count: u32) -> anyhow::Result<Self> {
        anyhow::ensure!(
            mats.len() <= MAX_SKIN_BONES,
            "skinning palette contains {} matrices; compute limit is {MAX_SKIN_BONES}",
            mats.len()
        );
        let mut uniform = Self::from_matrices(mats, true);
        uniform.flags[2] = vertex_count;
        Ok(uniform)
    }

    /// Enables GPU Dual Quaternion Skinning (`SKIN_FLAG_DQS`) when every matrix in `mats`
    /// is a valid right-handed rigid transform (positive determinant ~ 1.0, unit axes).
    /// Mirrored or non-uniformly scaled rigs automatically remain on LBS.
    pub fn enable_dqs_if_rigid(&mut self, mats: &[Mat4]) -> bool {
        let count = mats.len().min(MAX_SKIN_BONES);
        if count == 0 {
            return false;
        }
        let all_rigid = mats.iter().take(count).all(|m| {
            let x = m.x_axis.truncate();
            let y = m.y_axis.truncate();
            let z = m.z_axis.truncate();
            let det = x.dot(y.cross(z));
            (det - 1.0).abs() < 0.08
                && (x.length_squared() - 1.0).abs() < 0.08
                && (y.length_squared() - 1.0).abs() < 0.08
                && (z.length_squared() - 1.0).abs() < 0.08
        });
        if all_rigid {
            self.flags[0] |= SKIN_FLAG_DQS;
        }
        all_rigid
    }
}

/// Generic multi-character bone palette SSBO packer (Mandato 11D §12).
/// Allows N independent skeletons (characters, NPCs, crowds) to share one contiguous GPU bone buffer
/// indexed via `GpuObjectData::skin_offset`, removing the single-character global UBO bottleneck.
#[derive(Debug, Default, Clone)]
pub struct MultiCharacterBonePalette {
    pub matrices: Vec<[[f32; 4]; 4]>,
    pub character_offsets: Vec<(u64, u32, u32)>, // (character_id, bone_offset, bone_count)
}

impl MultiCharacterBonePalette {
    pub fn clear(&mut self) {
        self.matrices.clear();
        self.character_offsets.clear();
    }

    /// Appends a character's bone palette and returns its `skin_offset` (index into `matrices`).
    pub fn push_character(&mut self, character_id: u64, mats: &[Mat4]) -> u32 {
        let offset = self.matrices.len() as u32;
        let count = mats.len().min(MAX_SKIN_BONES);
        self.matrices.reserve(count);
        for m in mats.iter().take(count) {
            self.matrices.push(m.to_cols_array_2d());
        }
        self.character_offsets
            .push((character_id, offset, count as u32));
        offset
    }

    pub fn byte_len(&self) -> usize {
        self.matrices.len() * std::mem::size_of::<[[f32; 4]; 4]>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Quat, Vec3};

    #[test]
    fn test_gpu_skinning_uniform_packing_and_size() {
        let mats = vec![Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0)); 12];
        let u = GpuSkinningUniform::from_matrices(&mats, true);
        assert_eq!(u.flags[0], 1);
        assert_eq!(u.flags[1], 12);
        assert_eq!(std::mem::size_of::<GpuSkinningUniform>(), 64 * 64 + 32);
    }

    #[test]
    fn test_gpu_dqs_flag_enabled_for_rigid_and_rejected_for_mirrored() {
        let rigid = vec![
            Mat4::from_rotation_translation(Quat::from_rotation_y(0.75), Vec3::new(1.0, 0.2, -0.5));
            8
        ];
        let mut u_rigid = GpuSkinningUniform::for_compute(&rigid, 100).unwrap();
        assert!(u_rigid.enable_dqs_if_rigid(&rigid));
        assert_ne!(u_rigid.flags[0] & SKIN_FLAG_DQS, 0);

        let mirrored = vec![Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))];
        let mut u_mir = GpuSkinningUniform::for_compute(&mirrored, 100).unwrap();
        assert!(!u_mir.enable_dqs_if_rigid(&mirrored));
        assert_eq!(u_mir.flags[0] & SKIN_FLAG_DQS, 0);
    }

    #[test]
    fn test_multi_character_bone_palette_scales_to_250_independent_skeletons() {
        let mut palette = MultiCharacterBonePalette::default();
        let pose = vec![Mat4::from_translation(Vec3::new(0.0, 1.0, 0.0)); 48];
        for id in 0..250u64 {
            let off = palette.push_character(id, &pose);
            assert_eq!(off, (id as u32) * 48);
        }
        assert_eq!(palette.character_offsets.len(), 250);
        assert_eq!(palette.matrices.len(), 250 * 48);
        assert_eq!(palette.byte_len(), 250 * 48 * 64);
    }

    #[test]
    fn test_gpu_skinning_compute_shader_compiles_to_spirv() {
        let spv = crate::shaders::compile_wgsl_to_spirv(
            GPU_SKINNING_COMPUTE_WGSL,
            "cs_skin_mesh",
            naga::ShaderStage::Compute,
        )
        .expect("GPU skinning compute shader must compile to SPIR-V");
        assert!(!spv.is_empty());
        assert_eq!(spv[0], 0x0723_0203);
    }
}
