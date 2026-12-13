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
    if passes == 0
        || mesh.skin_weights.len() != mesh.vertices.len()
        || !mesh.secondary_skin_weights.is_empty()
    {
        return;
    }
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
            if adj.is_empty() {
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
