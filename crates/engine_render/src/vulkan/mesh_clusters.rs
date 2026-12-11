use engine_core::mesh::Vertex;
use glam::{Mat4, Vec3, Vec4};

use super::GpuLodRange;

/// Route authored static primitives through the exact hierarchy only for LOD0.
pub(super) fn draw_mesh_ranges(
    mesh: &super::GpuMesh,
    range: GpuLodRange,
    planes: &[Vec4; 6],
    model: Mat4,
    cull: bool,
    telemetry: &mut engine_core::dragon_geometry::ClusterSelection,
    draw: impl FnMut(u32, u32),
) -> (u32, u64) {
    if cull && range.first_index == 0 {
        if let Some(hierarchy) = &mesh.hierarchy {
            let result = hierarchy.select(planes, model, draw);
            telemetry.draws = telemetry.draws.saturating_add(result.draws);
            telemetry.submitted_triangles += result.submitted_triangles;
            telemetry.visited_nodes = telemetry.visited_nodes.saturating_add(result.visited_nodes);
            return (result.draws, result.submitted_triangles);
        }
    }
    visible_runs(
        if cull { &mesh.clusters } else { &[] },
        range,
        planes,
        model,
        draw,
    )
}

/// Consecutive index ranges preserve vertex sharing and triangle order.
pub(super) struct MeshCluster {
    first: u32,
    count: u32,
    center: Vec3,
    extent: Vec3,
}

pub(super) fn build(vertices: &[Vertex], indices: &[u32]) -> Vec<MeshCluster> {
    if indices.len() < 3 * 8192 {
        return Vec::new();
    }
    let size = 3 * 512;
    let mut clusters = Vec::with_capacity(indices.len().div_ceil(size));
    for (i, chunk) in indices.chunks(size).enumerate() {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for &idx in chunk {
            let Some(vertex) = vertices.get(idx as usize) else {
                return Vec::new();
            };
            let p = Vec3::from_array(vertex.position);
            if !p.is_finite() {
                return Vec::new();
            }
            min = min.min(p);
            max = max.max(p);
        }
        clusters.push(MeshCluster {
            first: (i * size) as u32,
            count: chunk.len() as u32,
            center: (min + max) * 0.5,
            extent: (max - min) * 0.5,
        });
    }
    clusters
}

/// Emits contiguous visible runs. Coarser authored LODs keep their own full range.
pub(super) fn visible_runs(
    clusters: &[MeshCluster],
    range: GpuLodRange,
    planes: &[Vec4; 6],
    model: Mat4,
    mut draw: impl FnMut(u32, u32),
) -> (u32, u64) {
    if clusters.is_empty() || range.first_index != 0 {
        draw(range.first_index, range.index_count);
        return (1, (range.index_count / 3) as u64);
    }
    // Transform the planes once per instance, including nonuniform and negative scales.
    let local_planes = planes.map(|plane| model.transpose() * plane);
    let mut calls = 0;
    let mut indices = 0u64;
    let mut first = 0;
    let mut count = 0;
    for cluster in clusters {
        let visible = local_planes.iter().all(|p| {
            let n = p.truncate();
            n.dot(cluster.center) + p.w + n.abs().dot(cluster.extent) >= -0.001
        });
        if visible {
            if count == 0 {
                first = cluster.first;
            }
            count += cluster.count;
            indices += u64::from(cluster.count);
        } else if count > 0 {
            draw(first, count);
            calls += 1;
            count = 0;
        }
    }
    if count > 0 {
        draw(first, count);
        calls += 1;
    }
    (calls, indices / 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adjacent_visible_clusters_merge_and_crossing_triangles_survive() {
        let clusters = [-4.0, -0.5, 1.0, -5.0, 3.0].map(|x| MeshCluster {
            first: 0,
            count: 3,
            center: Vec3::new(x, 0.0, 0.0),
            extent: Vec3::ONE,
        });
        let mut clusters = clusters;
        for (i, c) in clusters.iter_mut().enumerate() {
            c.first = i as u32 * 3;
        }
        let planes = [Vec4::X; 6];
        let range = GpuLodRange {
            first_index: 0,
            index_count: 15,
            threshold: 0.0,
        };
        let mut runs = Vec::new();
        let counts = visible_runs(&clusters, range, &planes, Mat4::IDENTITY, |f, n| {
            runs.push((f, n))
        });
        assert_eq!(runs, [(3, 6), (12, 3)]);
        assert_eq!(counts, (2, 3));
        runs.clear();
        let moved = Mat4::from_translation(Vec3::X * 10.0);
        assert_eq!(
            visible_runs(&clusters, range, &planes, moved, |f, n| runs.push((f, n))),
            (1, 5)
        );
        assert_eq!(runs, [(0, 15)]);
    }
}
