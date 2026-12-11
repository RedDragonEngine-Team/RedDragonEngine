//! GPU Skeletal Skinning Buffer (`GpuSkinningUniform` + `GpuSkinningSystem`).
//! Contains a four-influence compute kernel and palette packing. Scene playback still
//! uses CPU deformation until compute output is connected to the render passes.

use bytemuck::{Pod, Zeroable};
use glam::Mat4;

pub const MAX_SKIN_BONES: usize = 64;

/// GPU 4-bone Linear Blend Skinning (LBS) compute shader (Mandato 11B §8).
/// Transforms positions and normals in the compute storage layout.
pub const GPU_SKINNING_COMPUTE_WGSL: &str = r#"
struct Vertex {
    pos: vec3<f32>,
    _pad0: f32,
    normal: vec3<f32>,
    _pad1: f32,
    uv: vec2<f32>,
    color_rg: vec2<f32>,
    color_ba: vec2<f32>,
};

struct SkinWeight {
    joints: vec4<u32>,
    weights: vec4<f32>,
};

struct SkinUniform {
    bones: array<mat4x4<f32>, 64>,
    flags: vec4<u32>, // x = enabled, y = bone_count, z = vertex_count
};

@group(0) @binding(0) var<uniform> u_skin: SkinUniform;
@group(0) @binding(1) var<storage, read> rest_verts: array<Vertex>;
@group(0) @binding(2) var<storage, read> weights: array<SkinWeight>;
@group(0) @binding(3) var<storage, read_write> out_verts: array<Vertex>;

@compute @workgroup_size(64, 1, 1)
fn cs_skin_mesh(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if idx >= u_skin.flags.z {
        return;
    }
    let v = rest_verts[idx];
    if u_skin.flags.x == 0u {
        out_verts[idx] = v;
        return;
    }
    let sw = weights[idx];
    var m = mat4x4<f32>();
    let count = min(u_skin.flags.y, 64u);
    for (var influence = 0u; influence < 4u; influence++) {
        let joint = sw.joints[influence];
        let weight = sw.weights[influence];
        if weight > 0.0 && joint < count {
            m += u_skin.bones[joint] * weight;
        }
    }
    var dst = v;
    dst.pos = (m * vec4<f32>(v.pos, 1.0)).xyz;
    let normal = (m * vec4<f32>(v.normal, 0.0)).xyz;
    dst.normal = vec3<f32>(0.0);
    if dot(normal, normal) > 0.0 {
        dst.normal = normalize(normal);
    }
    out_verts[idx] = dst;
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct GpuSkinningUniform {
    pub bones: [[[f32; 4]; 4]; MAX_SKIN_BONES],
    /// `flags[0] = 1` when GPU skinning is active for the current draw call; `0` for static meshes.
    pub flags: [u32; 4],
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
        assert_eq!(std::mem::size_of::<GpuSkinningUniform>(), 64 * 64 + 16);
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
