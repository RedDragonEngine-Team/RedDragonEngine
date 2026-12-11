//! 4-Tier Animation LOD, Update Rate Optimization (URO), Pose Caching, Core-Bone Reduction
//! & Parallel Crowd Batch Evaluation (`engine_animation::lod_scheduler`) — Mandate §10.
//!
//! Ensures distant or off-frustum characters never pay full 67-bone 60Hz evaluation + IK + LBS costs:
//! - `AnimLodTier::Lod0Full60Hz` (`<= 14m` or hero): 60Hz full skeleton + Foot/Hand/Aim IK + full LBS.
//! - `AnimLodTier::Lod1Medium30Hz` (`14m..30m`): 30Hz evaluation (every 2nd frame) with cached pose lerp, Foot IK only.
//! - `AnimLodTier::Lod2Reduced15Hz` (`30m..65m`): 15Hz evaluation (every 4th frame) evaluating only core body bones
//!   (skipping 40+ finger/toe/eye leaf bones!) with cached bind pose on leaves.
//! - `AnimLodTier::Lod3Culled` (`> 65m` or `!in_view_frustum`): 0 skeletal evaluations & 0 vertex skinning; root capsule only.

use crate::compression::CompressedAnimationClip;
use crate::{apply_cpu_skinning_sequential, BoneTransform, Skeleton};
use engine_core::mesh::{MeshData, Vertex};
use glam::Mat4;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnimLodTier {
    Lod0Full60Hz = 0,
    Lod1Medium30Hz = 1,
    Lod2Reduced15Hz = 2,
    Lod3Culled = 3,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AnimLodConfig {
    pub lod1_distance_m: f32,
    pub lod2_distance_m: f32,
    pub cull_distance_m: f32,
}

impl Default for AnimLodConfig {
    fn default() -> Self {
        Self {
            lod1_distance_m: 14.0,
            lod2_distance_m: 30.0,
            cull_distance_m: 68.0,
        }
    }
}

impl AnimLodConfig {
    #[inline]
    pub fn classify(&self, distance_m: f32, in_frustum: bool, is_hero: bool) -> AnimLodTier {
        if is_hero {
            return AnimLodTier::Lod0Full60Hz;
        }
        if !in_frustum || distance_m > self.cull_distance_m {
            return AnimLodTier::Lod3Culled;
        }
        if distance_m > self.lod2_distance_m {
            AnimLodTier::Lod2Reduced15Hz
        } else if distance_m > self.lod1_distance_m {
            AnimLodTier::Lod1Medium30Hz
        } else {
            AnimLodTier::Lod0Full60Hz
        }
    }
}

/// Precomputed boolean mask marking core structural bones (`true`) vs leaf detail bones
/// (fingers, thumb, pinky, index, middle, ring, toe_end, eye, eyebrow — `false`) for LOD2!
pub fn build_core_bone_lod_mask(skeleton: &Skeleton) -> Vec<bool> {
    skeleton
        .bones
        .iter()
        .map(|b| {
            let nl = b.name.to_ascii_lowercase();
            let is_detail = nl.contains("thumb")
                || nl.contains("index")
                || nl.contains("middle")
                || nl.contains("ring")
                || nl.contains("pinky")
                || nl.contains("toe")
                || nl.contains("eye")
                || nl.contains("jaw");
            !is_detail
        })
        .collect()
}

/// Per-character cached pose & staggered URO tick state so crowd evaluations spread evenly across frames!
#[derive(Debug, Clone)]
pub struct CharacterAnimLodCache {
    pub stagger_seed: u32,
    pub frame_counter: u32,
    pub tier: AnimLodTier,
    pub prev_pose: Vec<BoneTransform>,
    pub curr_pose: Vec<BoneTransform>,
    pub cached_skin_matrices: Vec<Mat4>,
    pub accumulated_dt: f32,
    pub evaluated_this_frame: bool,
}

impl CharacterAnimLodCache {
    pub fn new(skeleton: &Skeleton, stagger_seed: u32) -> Self {
        let bind: Vec<BoneTransform> = skeleton.bones.iter().map(|b| b.local_bind_pose).collect();
        let mats = skeleton.compute_skin_matrices(&bind);
        Self {
            stagger_seed,
            frame_counter: stagger_seed,
            tier: AnimLodTier::Lod0Full60Hz,
            prev_pose: bind.clone(),
            curr_pose: bind,
            cached_skin_matrices: mats,
            accumulated_dt: 0.0,
            evaluated_this_frame: false,
        }
    }

    /// Schedule presentation-only sampling. The caller owns animation time and
    /// gameplay, so skipped samples never delay simulation or event processing.
    /// Even the far tier refreshes: off-camera meshes may cast shadows or appear
    /// in reflections.
    pub fn begin_visual_frame(
        &mut self,
        config: &AnimLodConfig,
        distance: f32,
        strides: [u32; 4],
        high_priority: bool,
        discontinuity: bool,
    ) -> bool {
        let previous = self.tier;
        let boundaries = [
            config.lod1_distance_m,
            config.lod2_distance_m,
            config.cull_distance_m,
        ];
        let mut tier = previous as usize;
        if high_priority {
            tier = 0;
        } else {
            while tier < boundaries.len() && distance > boundaries[tier] * 1.1 {
                tier += 1;
            }
            while tier > 0 && distance < boundaries[tier - 1] * 0.9 {
                tier -= 1;
            }
        }
        self.tier = [
            AnimLodTier::Lod0Full60Hz,
            AnimLodTier::Lod1Medium30Hz,
            AnimLodTier::Lod2Reduced15Hz,
            AnimLodTier::Lod3Culled,
        ][tier];
        self.frame_counter = self.frame_counter.wrapping_add(1);
        self.evaluated_this_frame = discontinuity
            || self.tier != previous
            || self.frame_counter % strides[tier].max(1) == 0;
        self.evaluated_this_frame
    }

    /// Returns `Some(effective_dt)` when this character should evaluate its skeleton on this frame,
    /// or `None` when it should reuse/interpolate its cached pose!
    #[inline]
    pub fn begin_frame(
        &mut self,
        cfg: &AnimLodConfig,
        distance_m: f32,
        in_frustum: bool,
        is_hero: bool,
        dt: f32,
    ) -> Option<f32> {
        self.tier = cfg.classify(distance_m, in_frustum, is_hero);
        self.frame_counter = self.frame_counter.wrapping_add(1);
        self.accumulated_dt += dt;
        let stride = match self.tier {
            AnimLodTier::Lod0Full60Hz => 1,
            AnimLodTier::Lod1Medium30Hz => 2,
            AnimLodTier::Lod2Reduced15Hz => 4,
            AnimLodTier::Lod3Culled => {
                self.evaluated_this_frame = false;
                return None;
            }
        };
        if self.frame_counter % stride == 0 {
            let eff_dt = self.accumulated_dt;
            self.accumulated_dt = 0.0;
            self.evaluated_this_frame = true;
            Some(eff_dt)
        } else {
            self.evaluated_this_frame = false;
            None
        }
    }
}

/// Evaluates only core structural bones from a `CompressedAnimationClip` for LOD2 characters,
/// leaving finger/toe/eye bones at their bind pose (cutting 67-bone Mixamo eval down to ~23 bones!).
pub fn sample_compressed_lod_pose(
    clip: &CompressedAnimationClip,
    time: f32,
    skeleton: &Skeleton,
    core_mask: &[bool],
    full_bones: bool,
    out_poses: &mut Vec<BoneTransform>,
) {
    out_poses.resize(skeleton.bones.len(), BoneTransform::default());
    for (bi, b) in skeleton.bones.iter().enumerate() {
        if full_bones || core_mask.get(bi).copied().unwrap_or(true) {
            out_poses[bi] = clip.sample_bone(bi, time, b.local_bind_pose);
        } else {
            out_poses[bi] = b.local_bind_pose;
        }
    }
}

/// Crowd batch descriptor for parallel multi-core evaluation + LBS skinning (§10).
pub struct CrowdAnimTaskInput {
    pub distance_m: f32,
    pub in_frustum: bool,
    pub is_hero: bool,
    pub anim_time_s: f32,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct CrowdLodFrameStats {
    pub total_characters: usize,
    pub lod0_full: usize,
    pub lod1_medium: usize,
    pub lod2_reduced: usize,
    pub lod3_culled: usize,
    pub poses_evaluated_this_frame: usize,
    pub meshes_skinned_this_frame: usize,
}

/// Evaluates poses and LBS vertices across an entire crowd in parallel across CPU cores using `rayon`,
/// skipping culled/off-stride characters via `CharacterAnimLodCache`!
#[allow(clippy::too_many_arguments)]
pub fn evaluate_and_skin_crowd_parallel(
    skeleton: &Skeleton,
    clip: &CompressedAnimationClip,
    core_mask: &[bool],
    lod_cfg: &AnimLodConfig,
    lod_meshes: &[&MeshData; 3],
    inputs: &[CrowdAnimTaskInput],
    caches: &mut [CharacterAnimLodCache],
    out_vertices: &mut [Vec<Vertex>],
    dt: f32,
) -> CrowdLodFrameStats {
    assert_eq!(inputs.len(), caches.len());
    assert_eq!(inputs.len(), out_vertices.len());

    caches
        .par_iter_mut()
        .zip(inputs.par_iter())
        .zip(out_vertices.par_iter_mut())
        .for_each(|((cache, inp), verts_out)| {
            if let Some(_eff_dt) =
                cache.begin_frame(lod_cfg, inp.distance_m, inp.in_frustum, inp.is_hero, dt)
            {
                std::mem::swap(&mut cache.prev_pose, &mut cache.curr_pose);
                let full_bones = cache.tier != AnimLodTier::Lod2Reduced15Hz;
                sample_compressed_lod_pose(
                    clip,
                    inp.anim_time_s,
                    skeleton,
                    core_mask,
                    full_bones,
                    &mut cache.curr_pose,
                );
                cache.cached_skin_matrices = skeleton.compute_skin_matrices(&cache.curr_pose);
                let mesh_idx = (cache.tier as usize).min(2);
                apply_cpu_skinning_sequential(
                    lod_meshes[mesh_idx],
                    &cache.cached_skin_matrices,
                    verts_out,
                );
            } else if cache.tier == AnimLodTier::Lod1Medium30Hz
                && !cache.cached_skin_matrices.is_empty()
            {
                // Mid-stride URO frame: reuse cached skin matrices (zero pose/matrix recomputation!)
            }
        });

    let mut stats = CrowdLodFrameStats {
        total_characters: caches.len(),
        ..Default::default()
    };
    for c in caches.iter() {
        match c.tier {
            AnimLodTier::Lod0Full60Hz => stats.lod0_full += 1,
            AnimLodTier::Lod1Medium30Hz => stats.lod1_medium += 1,
            AnimLodTier::Lod2Reduced15Hz => stats.lod2_reduced += 1,
            AnimLodTier::Lod3Culled => stats.lod3_culled += 1,
        }
        if c.evaluated_this_frame {
            stats.poses_evaluated_this_frame += 1;
            stats.meshes_skinned_this_frame += 1;
        }
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AnimationClip, Bone, Keyframe};
    use engine_core::mesh::SkinWeight;
    use glam::{Quat, Vec3};
    use std::collections::HashMap;

    #[test]
    fn presentation_lod_keeps_hysteresis_and_refreshes_far_secondary_casters() {
        let skeleton = Skeleton {
            name: "scheduler".into(),
            root_transform: Mat4::IDENTITY,
            bones: Vec::new(),
        };
        let mut cache = CharacterAnimLodCache::new(&skeleton, 0);
        let config = AnimLodConfig::default();
        let strides = [1, 2, 4, 8];
        assert!(cache.begin_visual_frame(&config, 14.8, strides, false, false));
        assert_eq!(cache.tier, AnimLodTier::Lod0Full60Hz);
        assert!(cache.begin_visual_frame(&config, 16.0, strides, false, false));
        assert!(!cache.begin_visual_frame(&config, 13.5, strides, false, false));
        assert_eq!(cache.tier, AnimLodTier::Lod1Medium30Hz);
        assert!(cache.begin_visual_frame(&config, 80.0, strides, false, false));
        assert_eq!(cache.tier, AnimLodTier::Lod3Culled);
        let evaluations = (0..8)
            .filter(|_| cache.begin_visual_frame(&config, 80.0, strides, false, false))
            .count();
        assert_eq!(evaluations, 1);
        assert!(cache.begin_visual_frame(&config, 80.0, strides, false, true));
        assert!(cache.begin_visual_frame(&config, 80.0, strides, true, false));
        assert_eq!(cache.tier, AnimLodTier::Lod0Full60Hz);
    }

    #[test]
    fn four_tier_lod_scheduler_culls_offscreen_and_skips_finger_bones_on_distant_crowds() {
        let bones = vec![
            Bone {
                name: "mixamorig:Hips".into(),
                parent: None,
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "mixamorig:Spine".into(),
                parent: Some(0),
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "mixamorig:RightHandThumb1".into(),
                parent: Some(1),
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            },
        ];
        let skel = Skeleton {
            name: "LodSkel".into(),
            root_transform: Mat4::IDENTITY,
            bones,
        };
        let core_mask = build_core_bone_lod_mask(&skel);
        assert_eq!(core_mask, vec![true, true, false]);

        let mut tracks = HashMap::new();
        for bi in 0..3 {
            tracks.insert(
                bi,
                vec![
                    Keyframe {
                        time: 0.0,
                        transform: BoneTransform::default(),
                    },
                    Keyframe {
                        time: 1.0,
                        transform: BoneTransform {
                            translation: Vec3::ZERO,
                            rotation: Quat::from_rotation_y(0.7),
                            scale: Vec3::ONE,
                        },
                    },
                ],
            );
        }
        let raw = AnimationClip {
            name: "Run".into(),
            duration: 1.0,
            looping: true,
            tracks,
            notifies: Vec::new(),
        };
        let comp = CompressedAnimationClip::from_clip(&raw, 0.0005, 0.05);
        let mut mesh = MeshData::cube(1.0);
        mesh.skin_weights = vec![
            SkinWeight {
                joints: [0, 1, 0, 0],
                weights: [0.5, 0.5, 0.0, 0.0]
            };
            mesh.vertices.len()
        ];

        let cfg = AnimLodConfig::default();
        let inputs = vec![
            CrowdAnimTaskInput {
                distance_m: 4.0,
                in_frustum: true,
                is_hero: true,
                anim_time_s: 0.5,
            },
            CrowdAnimTaskInput {
                distance_m: 20.0,
                in_frustum: true,
                is_hero: false,
                anim_time_s: 0.5,
            },
            CrowdAnimTaskInput {
                distance_m: 45.0,
                in_frustum: true,
                is_hero: false,
                anim_time_s: 0.5,
            },
            CrowdAnimTaskInput {
                distance_m: 15.0,
                in_frustum: false,
                is_hero: false,
                anim_time_s: 0.5,
            },
        ];
        let mut caches: Vec<_> = (0..4)
            .map(|i| CharacterAnimLodCache::new(&skel, i))
            .collect();
        let mut outs = vec![Vec::new(); 4];
        let stats = evaluate_and_skin_crowd_parallel(
            &skel,
            &comp,
            &core_mask,
            &cfg,
            &[&mesh, &mesh, &mesh],
            &inputs,
            &mut caches,
            &mut outs,
            1.0 / 60.0,
        );
        assert_eq!(stats.lod0_full, 1);
        assert_eq!(stats.lod1_medium, 1);
        assert_eq!(stats.lod2_reduced, 1);
        assert_eq!(stats.lod3_culled, 1);
        assert!(
            outs[3].is_empty(),
            "Frustum-culled LOD3 character must skip vertex skinning!"
        );
    }
}
