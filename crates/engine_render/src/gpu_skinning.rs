//! GPU Skeletal Skinning Buffer (`GpuSkinningUniform` + `GpuSkinningSystem`).
//! Supports up to 64 bone matrices per skinned character uploaded directly to Vulkan UBO/SSBO
//! so skeletal animation runs on the GPU without per-frame CPU vertex buffer re-uploads.

use bytemuck::{Pod, Zeroable};
use glam::Mat4;

pub const MAX_SKIN_BONES: usize = 64;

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
}
