//! GPU Skeletal Skinning Buffer (`GpuSkinningUniform` + `GpuSkinningSystem`).
//! Four-influence compute LBS shared by the Vulkan viewport and numerical tests.

use bytemuck::{Pod, Zeroable};
use glam::Mat4;

pub const MAX_SKIN_BONES: usize = 64;
pub const MAX_GPU_MORPH_TARGETS: usize = 4;
pub(crate) const SKIN_POSITION_STRIDE: u32 = std::mem::size_of::<[f32; 3]>() as u32;

/// Storage stride 20: four byte-sized indices into the compact palette and FP32 weights.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct PackedSkinWeight {
    pub joints: u32,
    pub weights: [f32; 4],
}

/// GPU 4-bone Linear Blend Skinning (LBS) compute shader (Mandato 11B §8).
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
    flags: vec4<u32>, // skin enabled, bone count, vertex count, morph count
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
        if u_skin.flags.x != 0u || u_skin.flags.w != 0u {
            let current = skin_matrix(primary, secondary, has_secondary, false);
            let pos = current * vec4<f32>(morphed(v.pos, idx, false, 0u), 1.0);
            dst.pos = array<f32, 3>(pos.x, pos.y, pos.z);
            let normal = skin_normal(current, morphed(v.normal, idx, false, 3u));
            dst.normal = array<f32, 3>(normal.x, normal.y, normal.z);
        }
        out_verts[idx] = dst;
        let previous = skin_matrix(primary, secondary, has_secondary, true) * vec4<f32>(morphed(v.pos, idx, true, 0u), 1.0);
        previous_positions[idx] = array<f32, 3>(previous.x, previous.y, previous.z);
    }
}
"#;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct GpuSkinningUniform {
    pub bones: [[[f32; 4]; 4]; MAX_SKIN_BONES],
    /// Low bit of `flags[0]` enables skinning; bit 1 adds the secondary influence set.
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
    use glam::Vec3;

    #[test]
    fn test_gpu_skinning_uniform_packing_and_size() {
        let mats = vec![Mat4::from_translation(Vec3::new(0.0, 2.0, 0.0)); 12];
        let u = GpuSkinningUniform::from_matrices(&mats, true);
        assert_eq!(u.flags[0], 1);
        assert_eq!(u.flags[1], 12);
        assert_eq!(std::mem::size_of::<GpuSkinningUniform>(), 64 * 64 + 32);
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
