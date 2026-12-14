//! Unreal-style Animation & Rigging System.
//! Supports Skeletons, Rigs, Keyframe Animation Clips, Skeletal Skinning,
//! Animation State Machines with smooth cross-fade blending, Notifies (hooks),
//! Object/Transform animations, and UE5 Animation Blueprints (`abp`).

pub mod abp;
pub mod player_skin;
pub mod instrument_grip;
pub mod character_systems;
pub mod combat_reactions;
pub mod compression;
pub mod contract_validator;
pub mod horror_locomotion;
pub mod ik_blend;
pub mod lod_scheduler;
pub mod morph;
pub mod motion_ai;
pub mod procedural_ik;
pub mod retarget;
pub mod rig_standard;
pub mod root_motion;
pub mod runtime_graph;
pub mod secondary_motion;
pub mod shared_library;
pub mod skinning;
pub mod wrist;
#[cfg(test)]
mod tests_advanced;

use engine_core::mesh::MeshData;
use engine_core::EngineContext;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub local_bind_pose: BoneTransform,
    pub inverse_bind_matrix: Mat4,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BoneTransform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Default for BoneTransform {
    fn default() -> Self {
        Self {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }
    }
}

impl BoneTransform {
    pub fn to_mat4(self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            translation: self.translation.lerp(other.translation, t),
            rotation: self.rotation.slerp(other.rotation, t),
            scale: self.scale.lerp(other.scale, t),
        }
    }
}

fn identity_mat4() -> Mat4 {
    Mat4::IDENTITY
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skeleton {
    pub name: String,
    pub bones: Vec<Bone>,
    /// World transform of the skeleton's parent node (e.g. Mixamo/Blender `Armature` scale 0.01 + rot X 90°).
    #[serde(default = "identity_mat4")]
    pub root_transform: Mat4,
}

impl Skeleton {
    pub fn find_bone(&self, name: &str) -> Option<usize> {
        self.bones.iter().position(|b| b.name == name)
    }

    /// Resolve a socket name against exact bone names first, then names with a
    /// rig-specific prefix (for example `mixamorig:RightHand`).
    pub fn find_socket_bone(&self, name: &str) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        self.bones
            .iter()
            .position(|b| b.name.eq_ignore_ascii_case(name))
            .or_else(|| {
                self.bones.iter().position(|b| {
                    b.name
                        .get(b.name.len().saturating_sub(name.len())..)
                        .is_some_and(|suffix| suffix.eq_ignore_ascii_case(name))
                })
            })
    }

    /// Compute global model-space bone matrices (`global_pose`) for all bones in any parent ordering.
    /// Ideal for attaching weapons/props to skeletal sockets (e.g. `RightHand` pistol attachment).
    pub fn compute_global_bone_matrices(&self, local_poses: &[BoneTransform]) -> Vec<Mat4> {
        let n = self.bones.len();
        let mut globals: Vec<Option<Mat4>> = vec![None; n];

        fn resolve_global(
            idx: usize,
            bones: &[Bone],
            local_poses: &[BoneTransform],
            root_transform: Mat4,
            globals: &mut [Option<Mat4>],
            depth: usize,
        ) -> Mat4 {
            if let Some(m) = globals[idx] {
                return m;
            }
            let local = local_poses
                .get(idx)
                .copied()
                .unwrap_or(bones[idx].local_bind_pose)
                .to_mat4();
            let g = if depth < 128 {
                if let Some(p) = bones[idx].parent {
                    if p < bones.len() && p != idx {
                        resolve_global(p, bones, local_poses, root_transform, globals, depth + 1)
                            * local
                    } else {
                        root_transform * local
                    }
                } else {
                    root_transform * local
                }
            } else {
                root_transform * local
            };
            globals[idx] = Some(g);
            g
        }

        for i in 0..n {
            resolve_global(
                i,
                &self.bones,
                local_poses,
                self.root_transform,
                &mut globals,
                0,
            );
        }

        globals
            .into_iter()
            .map(|g| g.unwrap_or(Mat4::IDENTITY))
            .collect()
    }

    /// Compute global skinning matrices (`global_pose * inverse_bind_matrix`) for all bones
    /// in any parent ordering (supports Mixamo/Blender glTF skeletons where parent index may be > child index).
    pub fn compute_skin_matrices(&self, local_poses: &[BoneTransform]) -> Vec<Mat4> {
        self.compute_global_bone_matrices(local_poses)
            .into_iter()
            .zip(self.bones.iter())
            .map(|(g, b)| g * b.inverse_bind_matrix)
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keyframe {
    pub time: f32,
    pub transform: BoneTransform,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimNotify {
    pub time: f32,
    pub hook_name: String,
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimationClip {
    pub name: String,
    pub duration: f32,
    pub looping: bool,
    /// Map of bone index -> sorted keyframes.
    pub tracks: HashMap<usize, Vec<Keyframe>>,
    pub notifies: Vec<AnimNotify>,
}

impl AnimationClip {
    /// `O(log K)` binary-search keyframe sampling (`partition_point`) instead of `O(K)` linear scan.
    pub fn sample_bone(
        &self,
        bone_idx: usize,
        time: f32,
        fallback: BoneTransform,
    ) -> BoneTransform {
        let Some(keys) = self.tracks.get(&bone_idx) else {
            return fallback;
        };
        if keys.is_empty() {
            return fallback;
        }
        if keys.len() == 1 || time <= keys[0].time {
            return keys[0].transform;
        }
        let last = keys.last().unwrap();
        if time >= last.time {
            return last.transform;
        }
        let upper = keys.partition_point(|k| k.time <= time);
        let i1 = upper.min(keys.len() - 1);
        let i0 = i1.saturating_sub(1);
        let k0 = &keys[i0];
        let k1 = &keys[i1];
        let span = (k1.time - k0.time).max(1e-5);
        let alpha = ((time - k0.time) / span).clamp(0.0, 1.0);
        k0.transform.lerp(k1.transform, alpha)
    }

    /// Zero-allocation pose sampling directly into `out_poses`.
    pub fn sample_pose_into(
        &self,
        time: f32,
        skeleton: &Skeleton,
        out_poses: &mut Vec<BoneTransform>,
    ) {
        out_poses.resize(skeleton.bones.len(), BoneTransform::default());
        for (bi, b) in skeleton.bones.iter().enumerate() {
            out_poses[bi] = self.sample_bone(bi, time, b.local_bind_pose);
        }
    }

    /// Samples a pose with smooth cyclic boundary crossfading (`seam_blend_s`) when `self.looping`
    /// is true so raw motion-capture takes never snap across the loop seam.
    pub fn sample_pose_cyclic_into(
        &self,
        time: f32,
        skeleton: &Skeleton,
        out_poses: &mut Vec<BoneTransform>,
        seam_blend_s: f32,
    ) {
        self.sample_pose_into(time, skeleton, out_poses);
        if !self.looping || seam_blend_s <= 1e-4 || self.duration <= seam_blend_s * 3.0 {
            return;
        }
        let t = time.rem_euclid(self.duration);
        let seam_start = self.duration - seam_blend_s;
        if t > seam_start {
            let alpha = ((t - seam_start) / seam_blend_s).clamp(0.0, 1.0);
            for (bi, b) in skeleton.bones.iter().enumerate() {
                let start_tf = self.sample_bone(bi, 0.0, b.local_bind_pose);
                // Preserve pelvis vertical/horizontal trajectory while smoothing rotations seamlessly.
                let mut blended = out_poses[bi].lerp(start_tf, alpha);
                if skeleton.bones[bi].parent.is_none()
                    || b.name.to_ascii_lowercase().contains("hips")
                    || b.name.to_ascii_lowercase().contains("pelvis")
                {
                    blended.translation.x = out_poses[bi].translation.x;
                    blended.translation.z = out_poses[bi].translation.z;
                }
                out_poses[bi] = blended;
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimTransition {
    pub from_state: String,
    pub to_state: String,
    pub condition_param: String,
    pub threshold: f32,
    pub greater_than: bool,
    pub blend_duration: f32,
}

/// Unreal-style Animation State Machine with smooth cross-fading, interruptible pose snapshots,
/// phase matching across cyclic locomotion states, and parameter triggers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimStateMachine {
    pub current_state: String,
    pub state_clips: HashMap<String, String>,
    pub transitions: Vec<AnimTransition>,
    pub float_params: HashMap<String, f32>,
    pub current_time: f32,
    pub blend_from_state: Option<String>,
    #[serde(default)]
    pub blend_from_time: f32,
    pub blend_elapsed: f32,
    pub blend_duration: f32,
    /// Optional frozen pose snapshot captured when interrupting an active crossfade (eliminates pop).
    #[serde(skip)]
    pub blend_from_pose: Option<Vec<BoneTransform>>,
    /// When `true` (default), uses C1-continuous cubic smoothstep (`3t^2 - 2t^3`) for crossfades.
    #[serde(default = "default_smoothstep_true")]
    pub use_smoothstep_blend: bool,
    #[serde(skip)]
    pub last_fired_events: Vec<String>,
}

fn default_smoothstep_true() -> bool {
    true
}

/// Map-agnostic lookup for clip duration (supports both `HashMap` and `BTreeMap` clip stores).
pub trait ClipDurationLookup {
    fn clip_duration_s(&self, key: &str) -> Option<f32>;
}

impl ClipDurationLookup for HashMap<String, AnimationClip> {
    fn clip_duration_s(&self, key: &str) -> Option<f32> {
        self.get(key).map(|c| c.duration)
    }
}

impl ClipDurationLookup for std::collections::BTreeMap<String, AnimationClip> {
    fn clip_duration_s(&self, key: &str) -> Option<f32> {
        self.get(key).map(|c| c.duration)
    }
}

/// Returns true if a state name represents a cyclic locomotion gait eligible for normalized phase matching.
pub fn is_cyclic_locomotion_state(state: &str) -> bool {
    let s = state.to_ascii_lowercase();
    s.contains("walk") || s.contains("run") || s.contains("sprint") || s.contains("strafe") || s.contains("jog")
}

impl AnimStateMachine {
    pub fn new(initial_state: impl Into<String>) -> Self {
        Self {
            current_state: initial_state.into(),
            state_clips: HashMap::new(),
            transitions: Vec::new(),
            float_params: HashMap::new(),
            current_time: 0.0,
            blend_from_state: None,
            blend_from_time: 0.0,
            blend_elapsed: 0.0,
            blend_duration: 0.0,
            blend_from_pose: None,
            use_smoothstep_blend: true,
            last_fired_events: Vec::new(),
        }
    }

    pub fn set_param(&mut self, name: impl Into<String>, value: f32) {
        self.float_params.insert(name.into(), value);
    }

    /// Evaluates the current crossfade blend alpha in `[0.0, 1.0]` (cubic smoothstep when enabled).
    pub fn blend_alpha(&self) -> f32 {
        let raw = (self.blend_elapsed / self.blend_duration.max(0.01)).clamp(0.0, 1.0);
        if self.use_smoothstep_blend {
            raw * raw * (3.0 - 2.0 * raw)
        } else {
            raw
        }
    }

    /// Smoothly transitions to `target_state` over `blend_duration_s` while preserving `blend_from_time`.
    pub fn transition_to(
        &mut self,
        target_state: impl Into<String>,
        blend_duration_s: f32,
        start_time_s: f32,
    ) {
        let tgt = target_state.into();
        if self.current_state == tgt {
            return;
        }
        self.blend_from_pose = None;
        self.blend_from_state = Some(self.current_state.clone());
        self.blend_from_time = self.current_time;
        self.current_state = tgt;
        self.blend_elapsed = 0.0;
        self.blend_duration = blend_duration_s.max(0.01);
        self.current_time = start_time_s;
    }

    /// Interruptible, phase-matched transition:
    /// - Preserves normalized foot-cycle phase across all cyclic locomotion states (`Walk`, `Run`, `Sprint`,
    ///   `WalkBack`, `RunBack`, `WalkStrafeL/R`, `RunStrafeL/R`, `CrouchWalk`).
    /// - When interrupting an in-progress crossfade (or when `last_pose` is supplied), snapshots the current
    ///   blended pose so rapid state reversals (`Idle -> Walk -> Idle`, `Walk -> Run -> Walk`) never pop!
    pub fn transition_to_phase_matched<C: ClipDurationLookup>(
        &mut self,
        target_state: impl Into<String>,
        blend_duration_s: f32,
        clips: &C,
        last_pose: Option<&[BoneTransform]>,
    ) {
        let tgt = target_state.into();
        if self.current_state == tgt {
            return;
        }
        let start_time = if is_cyclic_locomotion_state(&self.current_state)
            && is_cyclic_locomotion_state(&tgt)
        {
            let cur_key = self
                .state_clips
                .get(&self.current_state)
                .map(String::as_str)
                .unwrap_or(self.current_state.as_str());
            let tgt_key = self
                .state_clips
                .get(&tgt)
                .map(String::as_str)
                .unwrap_or(tgt.as_str());
            match (clips.clip_duration_s(cur_key), clips.clip_duration_s(tgt_key)) {
                (Some(cur_dur), Some(tgt_dur)) if cur_dur > 1e-4 && tgt_dur > 1e-4 => {
                    let norm_phase = (self.current_time / cur_dur).rem_euclid(1.0);
                    norm_phase * tgt_dur
                }
                _ => 0.0,
            }
        } else {
            0.0
        };
        let interrupting = self.blend_from_state.is_some() || self.blend_from_pose.is_some();
        self.blend_from_state = Some(self.current_state.clone());
        self.blend_from_time = self.current_time;
        self.blend_from_pose = if interrupting {
            last_pose.map(|p| p.to_vec())
        } else {
            None
        };
        self.current_state = tgt;
        self.blend_elapsed = 0.0;
        self.blend_duration = blend_duration_s.max(0.01);
        self.current_time = start_time;
    }

    /// Transitions to `target_state` even if already active (used when re-triggering hit reactions).
    pub fn restart_state(&mut self, target_state: impl Into<String>, blend_duration_s: f32) {
        let tgt = target_state.into();
        self.blend_from_pose = None;
        self.blend_from_state = Some(self.current_state.clone());
        self.blend_from_time = self.current_time;
        self.current_state = tgt;
        self.blend_elapsed = 0.0;
        self.blend_duration = blend_duration_s.max(0.01);
        self.current_time = 0.0;
    }

    pub fn update(
        &mut self,
        dt: f32,
        clips: &HashMap<String, AnimationClip>,
        skeleton: &Skeleton,
        ctx: Option<&EngineContext>,
    ) -> Vec<BoneTransform> {
        let mut prev_time = self.current_time;
        self.current_time += dt;
        self.last_fired_events.clear();

        // Evaluate transitions (preserving `blend_from_time` so cross-fades never snap `from_clip` back to t=0!)
        for tr in &self.transitions {
            if tr.from_state == self.current_state {
                let val = self
                    .float_params
                    .get(&tr.condition_param)
                    .copied()
                    .unwrap_or(0.0);
                let ok = if tr.greater_than {
                    val > tr.threshold
                } else {
                    val < tr.threshold
                };
                if ok {
                    self.blend_from_state = Some(self.current_state.clone());
                    self.blend_from_time = prev_time;
                    self.current_state = tr.to_state.clone();
                    self.blend_elapsed = 0.0;
                    self.blend_duration = tr.blend_duration.max(0.01);
                    self.current_time = 0.0;
                    prev_time = 0.0;
                    break;
                }
            }
        }

        let current_clip = self
            .state_clips
            .get(&self.current_state)
            .and_then(|c| clips.get(c))
            .or_else(|| self.state_clips.get("Idle").and_then(|c| clips.get(c)))
            .or_else(|| clips.get("Idle"))
            .or_else(|| clips.values().next());

        if let Some(clip) = current_clip {
            let mut looped_wrap = false;
            if clip.duration > 0.0 {
                if clip.looping {
                    if self.current_time >= clip.duration {
                        self.current_time %= clip.duration;
                        looped_wrap = true;
                    }
                } else {
                    self.current_time = self.current_time.min(clip.duration);
                }
            }
            // Fire animation notifies (supporting loop wrap-around cleanly!)
            if dt > 0.0 {
                for n in &clip.notifies {
                    let crossed = if looped_wrap {
                        n.time > prev_time || n.time <= self.current_time
                    } else {
                        n.time > prev_time && n.time <= self.current_time
                    };
                    if crossed {
                        self.last_fired_events
                            .push(format!("{}@{}", n.hook_name, clip.name));
                        if let Some(ctx) = ctx {
                            ctx.hooks.do_action(
                                &n.hook_name,
                                "engine_animation",
                                &json!({ "clip": clip.name, "payload": n.payload }),
                            );
                        }
                    }
                }
            }
        }

        let mut poses: Vec<BoneTransform> = skeleton
            .bones
            .iter()
            .enumerate()
            .map(|(i, b)| {
                current_clip
                    .map(|c| c.sample_bone(i, self.current_time, b.local_bind_pose))
                    .unwrap_or(b.local_bind_pose)
            })
            .collect();

        // Cross-fade blend if transitioning, advancing `blend_from_time` smoothly (or blending from
        // an interrupted snapshot pose) with C1 smoothstep alpha!
        if self.blend_from_state.is_some() || self.blend_from_pose.is_some() {
            self.blend_elapsed += dt;
            self.blend_from_time += dt;
            let raw_alpha = (self.blend_elapsed / self.blend_duration.max(0.01)).clamp(0.0, 1.0);
            let alpha = self.blend_alpha();
            if let Some(ref snap) = self.blend_from_pose {
                for (pose, from_pose) in poses.iter_mut().zip(snap.iter()) {
                    *pose = from_pose.lerp(*pose, alpha);
                }
            } else if let Some(ref from_state) = self.blend_from_state {
                if let Some(from_clip) = self.state_clips.get(from_state).and_then(|c| clips.get(c)) {
                    let ft = if from_clip.duration > 0.0 {
                        if from_clip.looping {
                            self.blend_from_time % from_clip.duration
                        } else {
                            self.blend_from_time.min(from_clip.duration)
                        }
                    } else {
                        0.0
                    };
                    for (i, pose) in poses.iter_mut().enumerate() {
                        let from_pose = from_clip.sample_bone(i, ft, skeleton.bones[i].local_bind_pose);
                        *pose = from_pose.lerp(*pose, alpha);
                    }
                }
            }
            if raw_alpha >= 1.0 {
                self.blend_from_state = None;
                self.blend_from_pose = None;
            }
        }

        poses
    }
}

/// Fast sequential 4-joint Linear Blend Skinning into a reusable output buffer `out_vertices` (zero thread-wake overhead).
pub fn apply_cpu_skinning_sequential(
    base_mesh: &MeshData,
    skin_matrices: &[Mat4],
    out_vertices: &mut Vec<engine_core::mesh::Vertex>,
) {
    out_vertices.clear();
    if base_mesh.skin_weights.len() != base_mesh.vertices.len() || skin_matrices.is_empty() {
        out_vertices.extend_from_slice(&base_mesh.vertices);
    } else {
        out_vertices.extend(
            base_mesh
                .vertices
                .iter()
                .zip(&base_mesh.skin_weights)
                .enumerate()
                .map(|(i, (vertex, weight))| {
                    skin_vertex(
                        vertex,
                        weight,
                        base_mesh.secondary_skin_weights.get(i),
                        skin_matrices,
                    )
                }),
        );
    }
}

fn skin_vertex(
    vertex: &engine_core::mesh::Vertex,
    weight: &engine_core::mesh::SkinWeight,
    secondary: Option<&engine_core::mesh::SkinWeight>,
    matrices: &[Mat4],
) -> engine_core::mesh::Vertex {
    let mut mat = Mat4::ZERO;
    for set in std::iter::once(weight).chain(secondary) {
        for (&joint, &w) in set.joints.iter().zip(&set.weights) {
            if w > 0.0 {
                if let Some(bone) = matrices.get(joint as usize) {
                    mat += *bone * w;
                }
            }
        }
    }
    let x = mat.x_axis.truncate();
    let y = mat.y_axis.truncate();
    let z = mat.z_axis.truncate();
    let cx = y.cross(z);
    let cy = z.cross(x);
    let cz = x.cross(y);
    let rest_normal = Vec3::from_array(vertex.normal);
    let mut normal = cx * rest_normal.x + cy * rest_normal.y + cz * rest_normal.z;
    if x.dot(cx) < 0.0 {
        normal = -normal;
    }
    if normal.length_squared() == 0.0 {
        normal = mat.transform_vector3(rest_normal);
    }
    engine_core::mesh::Vertex {
        position: mat
            .transform_point3(Vec3::from_array(vertex.position))
            .to_array(),
        normal: normal.normalize_or_zero().to_array(),
        ..*vertex
    }
}

/// Evaluate ground-contact height without allocating or uploading a deformed mesh.
pub fn min_skinned_vertex_height(mesh: &MeshData, matrices: &[Mat4]) -> f32 {
    if mesh.skin_weights.len() != mesh.vertices.len() || matrices.is_empty() {
        return mesh
            .vertices
            .iter()
            .map(|point| point.position[1])
            .fold(f32::INFINITY, f32::min);
    }
    mesh.vertices
        .iter()
        .zip(&mesh.skin_weights)
        .enumerate()
        .map(|(i, (vertex, weight))| {
            skin_vertex(vertex, weight, mesh.secondary_skin_weights.get(i), matrices).position[1]
        })
        .fold(f32::INFINITY, f32::min)
}

/// Write one complete pose directly into the caller's existing vertex buffer.
pub fn skin_vertices_into(
    base: &MeshData,
    matrices: &[Mat4],
    output: &mut [engine_core::mesh::Vertex],
) {
    use rayon::prelude::*;
    assert_eq!(output.len(), base.vertices.len());
    if base.skin_weights.len() != base.vertices.len() || matrices.is_empty() {
        output.copy_from_slice(&base.vertices);
    } else if output.len() < 1_024 {
        for (i, ((out, vertex), weight)) in output
            .iter_mut()
            .zip(&base.vertices)
            .zip(&base.skin_weights)
            .enumerate()
        {
            *out = skin_vertex(vertex, weight, base.secondary_skin_weights.get(i), matrices);
        }
    } else {
        output
            .par_iter_mut()
            .zip(&base.vertices)
            .zip(&base.skin_weights)
            .enumerate()
            .for_each(|(i, ((out, vertex), weight))| {
                *out = skin_vertex(vertex, weight, base.secondary_skin_weights.get(i), matrices);
            });
    }
}

/// CPU fallback/reference for morphs in mesh space before linear blend skinning.
pub fn skin_morphed_vertices_into(
    base: &MeshData,
    matrices: &[Mat4],
    morph_weights: &[f32],
    output: &mut [engine_core::mesh::Vertex],
) {
    assert_eq!(output.len(), base.vertices.len());
    for (index, (&vertex, out)) in base.vertices.iter().zip(output).enumerate() {
        let mut morphed = vertex;
        let mut position = Vec3::from_array(vertex.position);
        let mut normal = Vec3::from_array(vertex.normal);
        for (target, &weight) in base
            .morph_targets
            .iter()
            .zip(morph_weights)
            .filter(|(_, weight)| **weight != 0.0)
        {
            if let Some(&delta) = target.position_deltas.get(index) {
                position += weight * Vec3::from_array(delta);
            }
            if let Some(&delta) = target.normal_deltas.get(index) {
                normal += weight * Vec3::from_array(delta);
            }
        }
        morphed.position = position.to_array();
        morphed.normal = normal.to_array();
        if let Some(weight) = base
            .skin_weights
            .get(index)
            .filter(|_| !matrices.is_empty())
        {
            *out = skin_vertex(
                &morphed,
                weight,
                base.secondary_skin_weights.get(index),
                matrices,
            );
        } else {
            morphed.normal = normal.normalize_or_zero().to_array();
            *out = morphed;
        }
    }
}

pub fn apply_cpu_skinning_vertices(
    base_mesh: &MeshData,
    skin_matrices: &[Mat4],
) -> Vec<engine_core::mesh::Vertex> {
    use rayon::prelude::*;
    if base_mesh.vertices.len() < 1_024
        || skin_matrices.is_empty()
        || base_mesh.skin_weights.len() != base_mesh.vertices.len()
    {
        let mut out = Vec::with_capacity(base_mesh.vertices.len());
        apply_cpu_skinning_sequential(base_mesh, skin_matrices, &mut out);
        return out;
    }
    base_mesh
        .vertices
        .par_iter()
        .zip(&base_mesh.skin_weights)
        .enumerate()
        .map(|(i, (vertex, weight))| {
            skin_vertex(
                vertex,
                weight,
                base_mesh.secondary_skin_weights.get(i),
                skin_matrices,
            )
        })
        .collect()
}

/// Apply CPU linear-blend skinning to a `MeshData` given computed bone skin matrices.
pub fn apply_cpu_skinning(base_mesh: &MeshData, skin_matrices: &[Mat4]) -> MeshData {
    let mut out = base_mesh.clone();
    out.vertices = apply_cpu_skinning_vertices(base_mesh, skin_matrices);
    out.recalculate_bounds();
    out
}

/// 1D Locomotion BlendSpace (e.g. Idle @ 0.0 -> Walk @ 1.5 -> Run @ 4.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendSpace1D {
    pub name: String,
    pub param_name: String,
    pub samples: Vec<(f32, String)>,
}

impl BlendSpace1D {
    pub fn new(name: impl Into<String>, param_name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            param_name: param_name.into(),
            samples: Vec::new(),
        }
    }

    pub fn add_sample(&mut self, value: f32, clip_name: impl Into<String>) {
        self.samples.push((value, clip_name.into()));
        self.samples
            .sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    }

    pub fn evaluate(
        &self,
        param_value: f32,
        normalized_time: f32,
        clips: &HashMap<String, AnimationClip>,
        skeleton: &Skeleton,
    ) -> Vec<BoneTransform> {
        if self.samples.is_empty() {
            return skeleton.bones.iter().map(|b| b.local_bind_pose).collect();
        }
        if self.samples.len() == 1 || param_value <= self.samples[0].0 {
            return sample_clip_normalized(
                clips.get(&self.samples[0].1),
                normalized_time,
                skeleton,
            );
        }
        let last = self.samples.last().unwrap();
        if param_value >= last.0 {
            return sample_clip_normalized(clips.get(&last.1), normalized_time, skeleton);
        }
        for w in self.samples.windows(2) {
            if param_value >= w[0].0 && param_value <= w[1].0 {
                let alpha = ((param_value - w[0].0) / (w[1].0 - w[0].0).max(1e-5)).clamp(0.0, 1.0);
                let pose_a = sample_clip_normalized(clips.get(&w[0].1), normalized_time, skeleton);
                let pose_b = sample_clip_normalized(clips.get(&w[1].1), normalized_time, skeleton);
                return pose_a
                    .into_iter()
                    .zip(pose_b)
                    .map(|(a, b)| a.lerp(b, alpha))
                    .collect();
            }
        }
        skeleton.bones.iter().map(|b| b.local_bind_pose).collect()
    }
}

pub fn sample_clip_normalized(
    clip: Option<&AnimationClip>,
    normalized_time: f32,
    skeleton: &Skeleton,
) -> Vec<BoneTransform> {
    let t = clip
        .map(|c| (normalized_time.fract().abs()) * c.duration.max(0.01))
        .unwrap_or(0.0);
    skeleton
        .bones
        .iter()
        .enumerate()
        .map(|(i, b)| {
            clip.map(|c| c.sample_bone(i, t, b.local_bind_pose))
                .unwrap_or(b.local_bind_pose)
        })
        .collect()
}

/// Blends an upper-body action pose on top of a base locomotion pose using per-bone mask weights (`0.0..=1.0`).
pub fn blend_layered_pose(
    base: &[BoneTransform],
    overlay: &[BoneTransform],
    bone_weights: &[f32],
    global_weight: f32,
) -> Vec<BoneTransform> {
    let gw = global_weight.clamp(0.0, 1.0);
    base.iter()
        .enumerate()
        .map(|(i, &b)| {
            let w = bone_weights.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0) * gw;
            if w > 0.001 {
                if let Some(&ov) = overlay.get(i) {
                    return b.lerp(ov, w);
                }
            }
            b
        })
        .collect()
}

/// Builds an upper-body mask from the skeleton hierarchy, independently of bone order.
/// Descendants of named torso/shoulder/head bones inherit the mask; malformed
/// parent cycles are bounded by the number of bones.
pub fn upper_body_bone_mask(skeleton: &Skeleton) -> Vec<f32> {
    let anchors: Vec<bool> = skeleton
        .bones
        .iter()
        .map(|bone| {
            let name = bone.name.to_ascii_lowercase();
            ["spine", "chest", "shoulder", "clavicle", "neck", "head"]
                .iter()
                .any(|part| name.contains(part))
        })
        .collect();
    (0..skeleton.bones.len())
        .map(|index| {
            let mut current = Some(index);
            for _ in 0..skeleton.bones.len() {
                let Some(i) = current.filter(|&i| i < skeleton.bones.len()) else {
                    break;
                };
                if anchors[i] {
                    return 1.0;
                }
                current = skeleton.bones[i].parent;
            }
            0.0
        })
        .collect()
}

/// Analytical 2-Bone Inverse Kinematics solver (delegates to unified `ik_blend::solve_two_bone_ik`).
pub fn solve_two_bone_ik(a: Vec3, b: Vec3, c: Vec3, target: Vec3, pole_hint: Vec3) -> (Vec3, Vec3) {
    ik_blend::solve_two_bone_ik(a, b, c, target, pole_hint)
}

/// Build a ready-to-animate procedural skinned character (5-bone rig + Idle/Walk/Run/Jump/Attack clips + AnimNotifies + State Machine).
pub fn create_demo_mannequin_rig() -> (
    MeshData,
    Skeleton,
    HashMap<String, AnimationClip>,
    AnimStateMachine,
) {
    let mut base = MeshData::cube(1.0);
    base.name = "SK_Mannequin".into();
    base.material_name = "plastic".into();
    let mut weights = Vec::with_capacity(base.vertices.len());
    for v in &mut base.vertices {
        v.position[0] *= 0.55;
        v.position[1] = (v.position[1] + 0.5) * 1.8;
        v.position[2] *= 0.40;
        let upper = (v.position[1] / 1.8).clamp(0.0, 1.0);
        weights.push(engine_core::mesh::SkinWeight {
            joints: [0, 1, 2, 0],
            weights: [
                (1.0 - upper).max(0.0),
                (upper * 0.5).max(0.0),
                (upper * 0.5).max(0.0),
                0.0,
            ],
        });
    }
    base.skin_weights = weights;

    let skeleton = Skeleton {
        name: "MannequinRig".into(),
        root_transform: Mat4::IDENTITY,
        bones: vec![
            Bone {
                name: "Pelvis".into(),
                parent: None,
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "Spine".into(),
                parent: Some(0),
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "Chest".into(),
                parent: Some(1),
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "Head".into(),
                parent: Some(2),
                local_bind_pose: BoneTransform {
                    translation: Vec3::new(0.0, 0.25, 0.0),
                    ..Default::default()
                },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
            Bone {
                name: "RightArm".into(),
                parent: Some(2),
                local_bind_pose: BoneTransform {
                    translation: Vec3::new(0.35, 0.1, 0.0),
                    ..Default::default()
                },
                inverse_bind_matrix: Mat4::IDENTITY,
            },
        ],
    };

    let mut idle_tracks = HashMap::new();
    idle_tracks.insert(
        2,
        vec![
            Keyframe {
                time: 0.0,
                transform: BoneTransform::default(),
            },
            Keyframe {
                time: 1.0,
                transform: BoneTransform {
                    translation: Vec3::new(0.0, 0.05, 0.0),
                    rotation: Quat::from_rotation_z(0.04),
                    scale: Vec3::new(1.02, 1.02, 1.02),
                },
            },
            Keyframe {
                time: 2.0,
                transform: BoneTransform::default(),
            },
        ],
    );

    let mut walk_tracks = HashMap::new();
    walk_tracks.insert(
        0,
        vec![
            Keyframe {
                time: 0.0,
                transform: BoneTransform {
                    translation: Vec3::ZERO,
                    rotation: Quat::from_rotation_y(-0.15),
                    scale: Vec3::ONE,
                },
            },
            Keyframe {
                time: 0.35,
                transform: BoneTransform {
                    translation: Vec3::new(0.0, 0.12, 0.0),
                    rotation: Quat::from_rotation_y(0.15),
                    scale: Vec3::ONE,
                },
            },
            Keyframe {
                time: 0.70,
                transform: BoneTransform {
                    translation: Vec3::ZERO,
                    rotation: Quat::from_rotation_y(-0.15),
                    scale: Vec3::ONE,
                },
            },
        ],
    );
    walk_tracks.insert(
        2,
        vec![
            Keyframe {
                time: 0.0,
                transform: BoneTransform {
                    translation: Vec3::ZERO,
                    rotation: Quat::from_rotation_x(0.10),
                    scale: Vec3::ONE,
                },
            },
            Keyframe {
                time: 0.35,
                transform: BoneTransform {
                    translation: Vec3::ZERO,
                    rotation: Quat::from_rotation_x(-0.06),
                    scale: Vec3::ONE,
                },
            },
            Keyframe {
                time: 0.70,
                transform: BoneTransform {
                    translation: Vec3::ZERO,
                    rotation: Quat::from_rotation_x(0.10),
                    scale: Vec3::ONE,
                },
            },
        ],
    );

    let mut run_tracks = HashMap::new();
    run_tracks.insert(
        0,
        vec![
            Keyframe {
                time: 0.0,
                transform: BoneTransform {
                    translation: Vec3::ZERO,
                    rotation: Quat::from_rotation_x(0.22),
                    scale: Vec3::ONE,
                },
            },
            Keyframe {
                time: 0.25,
                transform: BoneTransform {
                    translation: Vec3::new(0.0, 0.18, 0.0),
                    rotation: Quat::from_rotation_x(0.28),
                    scale: Vec3::ONE,
                },
            },
            Keyframe {
                time: 0.50,
                transform: BoneTransform {
                    translation: Vec3::ZERO,
                    rotation: Quat::from_rotation_x(0.22),
                    scale: Vec3::ONE,
                },
            },
        ],
    );

    let mut jump_tracks = HashMap::new();
    jump_tracks.insert(
        0,
        vec![
            Keyframe {
                time: 0.0,
                transform: BoneTransform {
                    translation: Vec3::new(0.0, -0.1, 0.0),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(1.06, 0.92, 1.06),
                },
            },
            Keyframe {
                time: 0.35,
                transform: BoneTransform {
                    translation: Vec3::new(0.0, 0.45, 0.0),
                    rotation: Quat::from_rotation_x(-0.12),
                    scale: Vec3::new(0.94, 1.08, 0.94),
                },
            },
            Keyframe {
                time: 0.75,
                transform: BoneTransform::default(),
            },
        ],
    );

    let mut attack_tracks = HashMap::new();
    attack_tracks.insert(
        2,
        vec![
            Keyframe {
                time: 0.0,
                transform: BoneTransform {
                    translation: Vec3::ZERO,
                    rotation: Quat::from_rotation_y(-0.55),
                    scale: Vec3::ONE,
                },
            },
            Keyframe {
                time: 0.22,
                transform: BoneTransform {
                    translation: Vec3::new(0.0, 0.04, 0.12),
                    rotation: Quat::from_rotation_y(0.65),
                    scale: Vec3::new(1.05, 1.0, 1.05),
                },
            },
            Keyframe {
                time: 0.55,
                transform: BoneTransform::default(),
            },
        ],
    );

    let mut clips = HashMap::new();
    clips.insert(
        "Idle".into(),
        AnimationClip {
            name: "Idle".into(),
            duration: 2.0,
            looping: true,
            tracks: idle_tracks,
            notifies: Vec::new(),
        },
    );
    clips.insert(
        "Walk".into(),
        AnimationClip {
            name: "Walk".into(),
            duration: 0.70,
            looping: true,
            tracks: walk_tracks,
            notifies: vec![
                AnimNotify {
                    time: 0.18,
                    hook_name: "anim.footstep".into(),
                    payload: json!({"foot": "L"}),
                },
                AnimNotify {
                    time: 0.52,
                    hook_name: "anim.footstep".into(),
                    payload: json!({"foot": "R"}),
                },
            ],
        },
    );
    clips.insert(
        "Run".into(),
        AnimationClip {
            name: "Run".into(),
            duration: 0.50,
            looping: true,
            tracks: run_tracks,
            notifies: vec![
                AnimNotify {
                    time: 0.12,
                    hook_name: "anim.footstep".into(),
                    payload: json!({"foot": "L", "run": true}),
                },
                AnimNotify {
                    time: 0.37,
                    hook_name: "anim.footstep".into(),
                    payload: json!({"foot": "R", "run": true}),
                },
            ],
        },
    );
    clips.insert(
        "Jump".into(),
        AnimationClip {
            name: "Jump".into(),
            duration: 0.75,
            looping: false,
            tracks: jump_tracks,
            notifies: vec![AnimNotify {
                time: 0.05,
                hook_name: "anim.jump_takeoff".into(),
                payload: json!({}),
            }],
        },
    );
    clips.insert(
        "Attack_Slash".into(),
        AnimationClip {
            name: "Attack_Slash".into(),
            duration: 0.55,
            looping: true,
            tracks: attack_tracks,
            notifies: vec![AnimNotify {
                time: 0.22,
                hook_name: "anim.attack_hit".into(),
                payload: json!({"damage": 25}),
            }],
        },
    );

    let mut sm = AnimStateMachine::new("Idle");
    sm.state_clips.insert("Idle".into(), "Idle".into());
    sm.state_clips.insert("Walk".into(), "Walk".into());
    sm.state_clips.insert("Run".into(), "Run".into());
    sm.state_clips.insert("Jump".into(), "Jump".into());
    sm.state_clips
        .insert("Attack_Slash".into(), "Attack_Slash".into());
    sm.transitions.push(AnimTransition {
        from_state: "Idle".into(),
        to_state: "Walk".into(),
        condition_param: "Speed".into(),
        threshold: 0.4,
        greater_than: true,
        blend_duration: 0.25,
    });
    sm.transitions.push(AnimTransition {
        from_state: "Walk".into(),
        to_state: "Idle".into(),
        condition_param: "Speed".into(),
        threshold: 0.3,
        greater_than: false,
        blend_duration: 0.25,
    });
    sm.transitions.push(AnimTransition {
        from_state: "Walk".into(),
        to_state: "Run".into(),
        condition_param: "Speed".into(),
        threshold: 3.2,
        greater_than: true,
        blend_duration: 0.2,
    });
    sm.transitions.push(AnimTransition {
        from_state: "Run".into(),
        to_state: "Walk".into(),
        condition_param: "Speed".into(),
        threshold: 2.8,
        greater_than: false,
        blend_duration: 0.2,
    });

    (base, skeleton, clips, sm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skinning_into_reused_output_preserves_attributes_and_bind_pose_fallbacks() {
        use engine_core::mesh::{SkinWeight, Vertex};

        let vertex = Vertex {
            position: [1.0, 0.0, 0.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.25, 0.75],
            color: [0.2, 0.4, 0.7, 1.0],
        };
        let matrices = [
            Mat4::from_translation(Vec3::Y),
            Mat4::from_rotation_z(std::f32::consts::FRAC_PI_2),
        ];
        for count in [1_023, 1_024] {
            let mut mesh = MeshData::new("pose", vec![vertex; count], Vec::new());
            mesh.skin_weights = vec![
                SkinWeight {
                    joints: [0, 1, 0, 0],
                    weights: [0.5, 0.5, 0.0, 0.0]
                };
                count
            ];
            let mut out = mesh.vertices.clone();
            skin_vertices_into(&mesh, &matrices, &mut out);
            for v in &out {
                assert!(Vec3::from_array(v.position).abs_diff_eq(Vec3::new(0.5, 1.0, 0.0), 1e-5));
                assert!(Vec3::from_array(v.normal)
                    .abs_diff_eq(Vec3::new(-1.0, 1.0, 0.0).normalize(), 1e-5));
                assert_eq!(v.uv, vertex.uv);
                assert_eq!(v.color, vertex.color);
            }
            skin_vertices_into(&mesh, &[], &mut out);
            assert!(out.iter().all(|v| v.position == vertex.position));
            mesh.skin_weights.pop();
            out[0].normal = [0.0; 3];
            skin_vertices_into(&mesh, &matrices, &mut out);
            assert!(out.iter().all(|v| v.normal == vertex.normal));
        }
    }

    #[test]
    fn upper_body_mask_includes_descendants_beyond_first_five_bones() {
        let bone = |name: &str, parent| Bone {
            name: name.into(),
            parent,
            local_bind_pose: BoneTransform::default(),
            inverse_bind_matrix: Mat4::IDENTITY,
        };
        // Parent indices intentionally do not follow traversal order.
        let skeleton = Skeleton {
            name: "reordered".into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![
                bone("Hips", None),
                bone("Leg", Some(0)),
                bone("Foot", Some(1)),
                bone("Root", None),
                bone("Spine", Some(0)),
                bone("Chest", Some(4)),
                bone("Hand", Some(8)),
                bone("Finger", Some(6)),
                bone("UpperArm", Some(5)),
                bone("Head", Some(5)),
            ],
        };
        let mask = upper_body_bone_mask(&skeleton);
        assert_eq!(mask, vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]);
        let base = vec![BoneTransform::default(); skeleton.bones.len()];
        let overlay = vec![
            BoneTransform {
                translation: Vec3::X,
                ..Default::default()
            };
            skeleton.bones.len()
        ];
        let blended = blend_layered_pose(&base, &overlay, &mask, 1.0);
        assert_eq!(blended[2].translation, Vec3::ZERO);
        assert_eq!(blended[7].translation, Vec3::X);
    }

    #[test]
    fn socket_lookup_prefers_exact_bones_and_handles_rig_prefixes() {
        let bone = |name: &str| Bone {
            name: name.into(),
            parent: None,
            local_bind_pose: BoneTransform::default(),
            inverse_bind_matrix: Mat4::IDENTITY,
        };
        let skeleton = Skeleton {
            name: "sockets".into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![
                bone("mixamorig:RightHandIndex1"),
                bone("mixamorig:RightHand"),
                bone("RightHand"),
                bone("mixamorigLeftFoot"),
                bone("mixamorig:RightFoot"),
                bone("mixamorig:LeftHand"),
            ],
        };
        assert_eq!(skeleton.find_socket_bone("righthand"), Some(2));
        assert_eq!(skeleton.find_socket_bone("LeftFoot"), Some(3));
        assert_eq!(skeleton.find_socket_bone("RightFoot"), Some(4));
        assert_eq!(skeleton.find_socket_bone("LeftHand"), Some(5));
        assert_eq!(skeleton.find_socket_bone("LeftElbow"), None);
        assert_eq!(skeleton.find_socket_bone(""), None);
    }

    #[test]
    fn test_blendspace1d_ik_and_layered_blending() {
        let (_, skel, clips, _) = create_demo_mannequin_rig();
        assert_eq!(skel.bones.len(), 5);
        assert!(clips.contains_key("Run"));
        assert!(clips.contains_key("Attack_Slash"));

        let mut bs = BlendSpace1D::new("Locomotion", "Speed");
        bs.add_sample(0.0, "Idle");
        bs.add_sample(2.0, "Walk");
        bs.add_sample(5.0, "Run");
        let mid_pose = bs.evaluate(3.5, 0.5, &clips, &skel);
        assert_eq!(mid_pose.len(), 5);

        let attack_pose = sample_clip_normalized(clips.get("Attack_Slash"), 0.4, &skel);
        let layered = blend_layered_pose(&mid_pose, &attack_pose, &[0.0, 0.0, 1.0, 1.0, 1.0], 1.0);
        assert_eq!(layered.len(), 5);

        let a = Vec3::new(0.0, 1.0, 0.0);
        let b = Vec3::new(0.0, 0.5, 0.0);
        let c = Vec3::new(0.0, 0.0, 0.0);
        let target = Vec3::new(0.4, 0.3, 0.0);
        let (nb, nc) = solve_two_bone_ik(a, b, c, target, Vec3::new(0.0, 0.5, 1.0));
        assert!(
            (nc - target).length() < 1e-3,
            "End effector should reach target"
        );
        assert!(
            ((nb - a).length() - 0.5).abs() < 1e-3,
            "Upper limb length preserved"
        );
        assert!(
            ((nc - nb).length() - 0.5).abs() < 1e-3,
            "Lower limb length preserved"
        );
    }

    #[test]
    fn test_jump_state_and_missing_state_never_tpose() {
        let (_, skel, clips, mut sm) = create_demo_mannequin_rig();
        sm.current_state = "Jump".into();
        let jump_poses = sm.update(0.25, &clips, &skel, None);
        assert!(
            jump_poses
                .iter()
                .zip(skel.bones.iter())
                .any(|(p, b)| p.translation != b.local_bind_pose.translation
                    || p.rotation != b.local_bind_pose.rotation),
            "Jump state must evaluate an animated pose, never T-pose"
        );
        sm.current_state = "NonExistentState".into();
        let fallback_poses = sm.update(0.1, &clips, &skel, None);
        assert_eq!(fallback_poses.len(), skel.bones.len());
    }
}
