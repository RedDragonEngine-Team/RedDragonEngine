use super::{BoneTransform, Skeleton};
use engine_core::mesh::{MeshData, SkinWeight};
use glam::Vec3;
use std::collections::{BTreeMap, BTreeSet};

pub fn preserve_limb_lengths(skeleton: &Skeleton, pose: &mut [BoneTransform]) {
    for (bone, local) in skeleton.bones.iter().zip(pose) {
        if bone.parent.is_none() {
            continue;
        }
        local.scale = bone.local_bind_pose.scale;
        let name = bone.name.rsplit(':').next().unwrap_or_default();
        if !name.eq_ignore_ascii_case("hips") && !name.eq_ignore_ascii_case("pelvis") {
            local.translation = bone.local_bind_pose.translation;
        }
    }
}

/// Diffuse influences along welded triangle edges. Coincident UV copies share
/// a neighbourhood. Disconnected surfaces that merely pass nearby do not.
pub fn smooth_weights(mesh: &mut MeshData, passes: u8) {
    smooth_weights_internal(mesh, None, passes);
}

/// Smooths body/garment skin weights along welded mesh edges while protecting
/// finger phalanx and twist-bone vertices from cross-finger weight bleeding.
pub fn smooth_weights_preserving_fingers(mesh: &mut MeshData, skeleton: &Skeleton, passes: u8) {
    smooth_weights_internal(mesh, Some(skeleton), passes);
}

fn smooth_weights_internal(mesh: &mut MeshData, skeleton: Option<&Skeleton>, passes: u8) {
    if passes == 0
        || mesh.skin_weights.len() != mesh.vertices.len()
        || !mesh.secondary_skin_weights.is_empty()
    {
        return;
    }
    let protected_bones: Vec<bool> = skeleton
        .map(|skel| {
            skel.bones
                .iter()
                .map(|b| {
                    let nl = b.name.to_ascii_lowercase();
                    ["thumb", "index", "middle", "ring", "pinky", "finger", "twist", "roll"]
                        .iter()
                        .any(|k| nl.contains(k))
                })
                .collect()
        })
        .unwrap_or_default();
    let is_protected_vertex = |w: &SkinWeight| -> bool {
        if protected_bones.is_empty() {
            return false;
        }
        let mut prot = 0.0_f32;
        for (&j, &wt) in w.joints.iter().zip(&w.weights) {
            if wt > 0.0 && protected_bones.get(j as usize).copied().unwrap_or(false) {
                prot += wt;
            }
        }
        prot > 0.05
    };
    let mut ids = BTreeMap::new();
    let mut points = Vec::new();
    let mut weights = Vec::new();
    let mut remap = Vec::new();
    for (v, w) in mesh.vertices.iter().zip(&mesh.skin_weights) {
        let id = *ids.entry(v.position.map(f32::to_bits)).or_insert_with(|| {
            points.push(Vec3::from_array(v.position));
            weights.push(*w);
            points.len() - 1
        });
        remap.push(id);
    }
    let mut graph = vec![BTreeSet::new(); points.len()];
    for tri in mesh.indices.chunks_exact(3) {
        for k in 0..3 {
            let Some(&a) = remap.get(tri[k] as usize) else {
                return;
            };
            let Some(&b) = remap.get(tri[(k + 1) % 3] as usize) else {
                return;
            };
            if a != b {
                graph[a].insert(b);
                graph[b].insert(a);
            }
        }
    }
    for _ in 0..passes.min(6) {
        let mut next = weights.clone();
        for (i, adj) in graph.iter().enumerate() {
            if adj.is_empty() || is_protected_vertex(&weights[i]) {
                continue;
            }
            let gain = |j: usize| points[i].distance(points[j]).max(1e-6).recip();
            let norm = adj.iter().map(|&j| gain(j)).sum::<f32>();
            let mut merged = BTreeMap::new();
            for (j, f) in
                std::iter::once((i, 0.45)).chain(adj.iter().map(|&j| (j, 0.55 * gain(j) / norm)))
            {
                let w = weights[j];
                for (id, mass) in w.joints.into_iter().zip(w.weights) {
                    if mass > 0. {
                        *merged.entry(id).or_insert(0f32) += mass * f;
                    }
                }
            }
            let mut sorted: Vec<_> = merged.into_iter().collect();
            sorted.sort_by(|a, b| b.1.total_cmp(&a.1));
            let sum = sorted.iter().take(4).map(|p| p.1).sum::<f32>();
            if sum > 0. {
                let mut w = SkinWeight {
                    joints: [0; 4],
                    weights: [0.; 4],
                };
                for (k, (id, mass)) in sorted.into_iter().take(4).enumerate() {
                    w.joints[k] = id;
                    w.weights[k] = mass / sum;
                }
                next[i] = w;
            }
        }
        weights = next;
    }
    for (w, i) in mesh.skin_weights.iter_mut().zip(remap) {
        *w = weights[i];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::mesh::Vertex;

    #[test]
    fn uv_duplicates_share_normalized_weights_without_moving_geometry() {
        let vertices = [
            [0., 0., 0.],
            [1., 0., 0.],
            [0., 1., 0.],
            [0., 0., 0.],
            [-1., 0., 0.],
        ]
        .map(|position| Vertex {
            position,
            normal: [0., 0., 1.],
            uv: [0.; 2],
            color: [1.; 4],
        });
        let mut mesh = MeshData::new("seam", vertices.to_vec(), vec![0, 1, 2, 3, 2, 4]);
        mesh.skin_weights = [0, 1, 0, 0, 2]
            .map(|id| SkinWeight {
                joints: [id, 0, 0, 0],
                weights: [1., 0., 0., 0.],
            })
            .to_vec();
        smooth_weights(&mut mesh, 5);
        assert_eq!(mesh.skin_weights[0].joints, mesh.skin_weights[3].joints);
        assert_eq!(mesh.skin_weights[0].weights, mesh.skin_weights[3].weights);
        assert!(mesh.skin_weights[0].weights[2] > 0.);
        for (i, w) in mesh.skin_weights.iter().enumerate() {
            assert!((w.weights.iter().sum::<f32>() - 1.).abs() < 1e-5);
            assert_eq!(mesh.vertices[i].position, vertices[i].position);
        }
    }
}

/// Short-range edge constraints for skinned characters. Rest topology is built
/// once. The solver is stateless across animation frames, including seeks.
pub struct StrainLimiter {
    remap: Vec<usize>,
    edges: Vec<(usize, usize, f32)>,
    positions: Vec<Vec3>,
    initial: Vec<Vec3>,
    limit: f32,
}

impl StrainLimiter {
    pub fn new(mesh: &MeshData) -> Self {
        let mut ids = BTreeMap::new();
        let mut positions = Vec::new();
        let mut remap = Vec::new();
        for v in &mesh.vertices {
            let id = *ids.entry(v.position.map(f32::to_bits)).or_insert_with(|| {
                positions.push(Vec3::from_array(v.position));
                positions.len() - 1
            });
            remap.push(id);
        }
        let mut pairs = BTreeSet::new();
        for tri in mesh.indices.chunks_exact(3) {
            for i in 0..3 {
                if let (Some(&a), Some(&b)) = (
                    remap.get(tri[i] as usize),
                    remap.get(tri[(i + 1) % 3] as usize),
                ) {
                    if a != b {
                        pairs.insert((a.min(b), a.max(b)));
                    }
                }
            }
        }
        let edges = pairs
            .into_iter()
            .map(|(a, b)| (a, b, positions[a].distance(positions[b])))
            .collect();
        let bounds = mesh.aabb();
        let limit = (bounds.max - bounds.min).max_element() * 0.01;
        Self {
            edges,
            remap,
            initial: positions.clone(),
            positions,
            limit,
        }
    }

    pub fn apply(&mut self, vertices: &mut [engine_core::mesh::Vertex]) {
        if vertices.len() != self.remap.len() {
            return;
        }
        for (&id, v) in self.remap.iter().zip(vertices.iter()) {
            self.initial[id] = Vec3::from_array(v.position);
        }
        self.positions.copy_from_slice(&self.initial);
        for _ in 0..3 {
            for &(a, b, rest) in &self.edges {
                let delta = self.positions[b] - self.positions[a];
                let d2 = delta.length_squared();
                if d2 < 1e-14 || (d2 >= 0.25 * rest * rest && d2 <= 3.24 * rest * rest) {
                    continue;
                }
                let distance = d2.sqrt();
                let target = distance.clamp(0.5 * rest, 1.8 * rest);
                let correction = delta * (0.4 * (1. - target / distance));
                for (id, shift) in [(a, correction), (b, -correction)] {
                    let offset = self.positions[id] - self.initial[id] + shift;
                    self.positions[id] = self.initial[id] + offset.clamp_length_max(self.limit);
                }
            }
        }
        for (&id, v) in self.remap.iter().zip(vertices) {
            v.position = self.positions[id].to_array();
        }
    }
}

/// Reject accidental hand/forearm-to-thigh couplings on auto-rigged humanoids whose palms
/// rest beside the legs. Preserves the dominant limb, wrist blend, and smooth crotch seam.
pub fn separate_hands_from_legs(mesh: &mut MeshData, skeleton: &Skeleton) -> usize {
    if !mesh.secondary_skin_weights.is_empty() {
        return 0;
    }
    let mut groups = vec![0u8; skeleton.bones.len()];
    for side in ["Left", "Right"] {
        for (part, group) in [("Hand", 1), ("ForeArm", 1), ("UpLeg", 2), ("Leg", 2)] {
            if let Some(i) = skeleton.find_socket_bone(&format!("{side}{part}")) {
                groups[i] = group;
            }
        }
    }
    for (i, b) in skeleton.bones.iter().enumerate() {
        let nl = b.name.to_ascii_lowercase();
        if ["thumb", "index", "middle", "ring", "pinky", "finger", "forearmtwist"]
            .iter()
            .any(|k| nl.contains(k))
        {
            groups[i] = 1;
        }
    }
    let group = |id: u16| groups.get(id as usize).copied().unwrap_or_default();
    let mut changed = 0;
    for sw in &mut mesh.skin_weights {
        let strongest = (0..4)
            .max_by(|&a, &b| sw.weights[a].total_cmp(&sw.weights[b]))
            .unwrap();
        let limb = group(sw.joints[strongest]);
        if limb == 0 {
            continue;
        }
        let mut removed = false;
        for (joint, w) in sw.joints.iter().zip(&mut sw.weights) {
            let other = group(*joint);
            if other != 0 && other != limb && *w > 0. {
                *w = 0.;
                removed = true;
            }
        }
        if removed {
            let sum = sw.weights.iter().sum::<f32>();
            if sum > 0. {
                for w in &mut sw.weights {
                    *w /= sum;
                }
            }
            changed += 1;
        }
    }
    changed
}

/// Generic long-garment / coat-hem cross-leg relaxation (`WS14`):
/// When an auto-rigged humanoid wears a long coat or skirt, vertices between the thighs often
/// carry strong weights from BOTH left and right legs simultaneously, causing extreme stretching
/// during sprints and high kicks. This pass redirects a controlled fraction of the minor opposing-leg
/// weight smoothly onto `Hips` (the garment's natural anchor) without creating a hard crotch seam.
pub fn relax_long_garment_cross_leg_weights(mesh: &mut MeshData, skeleton: &Skeleton) -> usize {
    if !mesh.secondary_skin_weights.is_empty() || mesh.skin_weights.len() != mesh.vertices.len() {
        return 0;
    }
    let Some(hips_idx) = crate::root_motion::find_pelvis_or_root_bone(skeleton) else {
        return 0;
    };
    let mut leg_side = vec![0u8; skeleton.bones.len()]; // 1 = Left leg, 2 = Right leg
    for (side, tag) in [("Left", 1u8), ("Right", 2u8)] {
        for part in ["UpLeg", "Leg", "Foot"] {
            if let Some(i) = skeleton.find_socket_bone(&format!("{side}{part}")) {
                leg_side[i] = tag;
            }
        }
    }
    let side_of = |j: u16| leg_side.get(j as usize).copied().unwrap_or(0);
    let mut relaxed = 0usize;
    for sw in &mut mesh.skin_weights {
        let mut left_w = 0.0_f32;
        let mut right_w = 0.0_f32;
        for (&j, &w) in sw.joints.iter().zip(&sw.weights) {
            match side_of(j) {
                1 => left_w += w,
                2 => right_w += w,
                _ => {}
            }
        }
        // Only act on vertices with significant simultaneous cross-leg conflict (> 18% each leg)
        let minor_w = left_w.min(right_w);
        if minor_w < 0.18 {
            continue;
        }
        let minor_side = if left_w <= right_w { 1u8 } else { 2u8 };
        let mut transferred = 0.0_f32;
        for (&j, w) in sw.joints.iter().zip(&mut sw.weights) {
            if side_of(j) == minor_side && *w > 0.0 {
                let take = *w * 0.65;
                *w -= take;
                transferred += take;
            }
        }
        if transferred > 0.0 {
            // Deposit transferred mass onto Hips (reuse existing Hips slot or weakest slot)
            if let Some(pos) = sw.joints.iter().position(|&j| j as usize == hips_idx) {
                sw.weights[pos] += transferred;
            } else {
                let weakest = (0..4)
                    .min_by(|&a, &b| sw.weights[a].total_cmp(&sw.weights[b]))
                    .unwrap_or(3);
                sw.joints[weakest] = hips_idx as u16;
                sw.weights[weakest] = transferred;
            }
            let sum: f32 = sw.weights.iter().sum();
            if sum > 1e-6 {
                for w in &mut sw.weights {
                    *w /= sum;
                }
            }
            relaxed += 1;
        }
    }
    relaxed
}
