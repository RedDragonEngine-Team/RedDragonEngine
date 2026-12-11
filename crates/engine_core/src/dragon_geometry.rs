//! Lossless hierarchy over a static primitive's original index stream.

use crate::mesh::{Aabb, Vertex};
use glam::{Mat4, Vec3, Vec4};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GeometrySettings {
    pub leaf_triangles: u32,
}

impl GeometrySettings {
    pub fn is_supported(self) -> bool {
        matches!(self.leaf_triangles, 32 | 64 | 128)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ClusterNode {
    pub first_index: u32,
    pub index_count: u32,
    pub parent: Option<u32>,
    /// First node after this subtree. The first child, if any, follows this node.
    pub subtree_end: u32,
    pub bounds: Aabb,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClusterHierarchy {
    pub settings: GeometrySettings,
    pub nodes: Vec<ClusterNode>,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ClusterSelection {
    pub draws: u32,
    pub submitted_triangles: u64,
    pub visited_nodes: u32,
}

impl ClusterHierarchy {
    pub fn build(settings: GeometrySettings, vertices: &[Vertex], indices: &[u32]) -> Option<Self> {
        if !settings.is_supported()
            || indices.is_empty()
            || indices.len() % 3 != 0
            || indices.len() > u32::MAX as usize
        {
            return None;
        }
        let leaf_size = 3 * settings.leaf_triangles as usize;
        let mut nodes = Vec::with_capacity(indices.len().div_ceil(leaf_size) * 2 - 1);
        Self::build_range(&mut nodes, vertices, indices, leaf_size, 0, None)?;
        Some(Self { settings, nodes })
    }

    fn build_range(
        nodes: &mut Vec<ClusterNode>,
        vertices: &[Vertex],
        indices: &[u32],
        leaf_size: usize,
        first_index: u32,
        parent: Option<u32>,
    ) -> Option<Aabb> {
        let id = nodes.len();
        nodes.push(ClusterNode {
            first_index,
            index_count: indices.len() as u32,
            parent,
            subtree_end: 0,
            bounds: Aabb::empty(),
        });
        let bounds = if indices.len() <= leaf_size {
            let mut bounds = Aabb::empty();
            for &index in indices {
                let p = Vec3::from_array(vertices.get(index as usize)?.position);
                if !p.is_finite() {
                    return None;
                }
                bounds.expand(p);
            }
            bounds
        } else {
            let split = (indices.len().div_ceil(leaf_size) / 2) * leaf_size;
            let (left, right) = indices.split_at(split);
            let (a, b) = (
                Self::build_range(
                    nodes,
                    vertices,
                    left,
                    leaf_size,
                    first_index,
                    Some(id as u32),
                )?,
                Self::build_range(
                    nodes,
                    vertices,
                    right,
                    leaf_size,
                    first_index + split as u32,
                    Some(id as u32),
                )?,
            );
            Aabb {
                min: a.min.min(b.min),
                max: a.max.max(b.max),
            }
        };
        nodes[id].bounds = bounds;
        nodes[id].subtree_end = nodes.len() as u32;
        Some(bounds)
    }

    /// Conservative frustum selection. A wholly accepted parent submits its exact
    /// descendants once. Adjacent accepted ranges are merged without reordering.
    pub fn select(
        &self,
        planes: &[Vec4; 6],
        model: Mat4,
        mut draw: impl FnMut(u32, u32),
    ) -> ClusterSelection {
        let local_planes = planes.map(|plane| model.transpose() * plane);
        let mut selection = ClusterSelection::default();
        let mut pending: Option<(u32, u32)> = None;
        let mut cursor = 0;
        while let Some(node) = self.nodes.get(cursor) {
            selection.visited_nodes += 1;
            let mut contained = true;
            let mut rejected = false;
            for p in local_planes {
                let n = p.truncate();
                // Positive and negative supporting vertices, without forming
                // a midpoint that can overflow for large finite coordinates.
                let positive = n.max(Vec3::ZERO);
                let negative = n.min(Vec3::ZERO);
                let max = positive.dot(node.bounds.max) + negative.dot(node.bounds.min) + p.w;
                if max < -0.001 {
                    rejected = true;
                    break;
                }
                let min = positive.dot(node.bounds.min) + negative.dot(node.bounds.max) + p.w;
                contained &= min >= -0.001;
            }
            if !rejected {
                if !contained && node.subtree_end as usize > cursor + 1 {
                    cursor += 1;
                    continue;
                }
                selection.submitted_triangles += u64::from(node.index_count / 3);
                if let Some((first, count)) = &mut pending {
                    if *first + *count == node.first_index {
                        *count += node.index_count;
                        cursor = node.subtree_end as usize;
                        continue;
                    }
                    draw(*first, *count);
                    selection.draws += 1;
                }
                pending = Some((node.first_index, node.index_count));
            }
            cursor = node.subtree_end as usize;
        }
        if let Some((first, count)) = pending {
            draw(first, count);
            selection.draws += 1;
        }
        selection
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtree_rejection_and_acceptance_preserve_exact_disjoint_ranges() {
        let vertices = [-3.0, 2.0, -2.0, 3.0].map(|x| Vertex {
            position: [x, 0.0, 0.0],
            ..Vertex::default()
        });
        let indices: Vec<u32> = (0..4).flat_map(|i| [i; 96]).collect();
        let settings = GeometrySettings { leaf_triangles: 32 };
        let hierarchy = ClusterHierarchy::build(settings, &vertices, &indices).unwrap();
        assert_eq!(hierarchy.nodes.len(), 7);
        let mut runs = Vec::new();
        let visible = hierarchy.select(&[Vec4::X; 6], Mat4::IDENTITY, |f, n| runs.push((f, n)));
        assert_eq!(runs, [(96, 96), (288, 96)]);
        assert_eq!(visible.submitted_triangles, 64);
        let mirrored = hierarchy.select(
            &[Vec4::X; 6],
            Mat4::from_scale(Vec3::new(-2.0, 3.0, 1.0)),
            |_, _| {},
        );
        assert_eq!(mirrored.submitted_triangles, 64);
        let all = hierarchy.select(&[Vec4::W; 6], Mat4::IDENTITY, |f, n| {
            assert_eq!((f, n), (0, 384))
        });
        assert_eq!(all.visited_nodes, 1);
        assert_eq!(all.submitted_triangles, 128);
        assert!(ClusterHierarchy::build(settings, &vertices, &[4, 0, 1]).is_none());
    }
}
