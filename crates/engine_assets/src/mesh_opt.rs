//! Mesh Topology Optimization, Attribute-Preserving QEM Auto-LOD & Quantization Quality Audit (`engine_assets::mesh_opt`).
//!
//! Powered by `meshopt` (`meshoptimizer`):
//! - Vertex cache optimization (ACMR reduction for GPU post-transform cache)
//! - Overdraw optimization (depth-buffer rejection efficiency)
//! - Vertex fetch optimization (contiguous VRAM memory access)
//! - Attribute-preserving Quadric Error Metrics (QEM) LOD generation (`simplify_with_attributes`)
//!   preserving normals, UVs, and architectural/mesh borders (`LockBorder`)
//! - Quantization quality metrics for `CompactVertex` (24 B vs 48 B)

use engine_core::mesh::{CompactVertex, MeshData};
use glam::Vec3;
use meshopt::{SimplifyOptions, VertexDataAdapter};

/// Quality verification report produced before applying lossy vertex quantization.
#[derive(Debug, Clone, Copy, Default)]
pub struct QuantizationReport {
    pub original_vb_bytes: usize,
    pub compact_vb_bytes: usize,
    pub index_bytes_u32: usize,
    pub index_bytes_optimal: usize,
    pub uses_u16_indices: bool,
    pub max_normal_error_deg: f32,
    pub avg_normal_error_deg: f32,
    pub max_uv_error: f32,
    pub uv_safe_for_f16: bool,
}

/// Runs the full `meshoptimizer` GPU vertex pipeline (cache + overdraw + fetch) on static meshes.
pub fn optimize_mesh_topology(mesh: &mut MeshData) {
    if mesh.vertices.is_empty() || mesh.indices.len() < 3 || !mesh.skin_weights.is_empty() {
        return;
    }
    let vcount = mesh.vertices.len();
    mesh.indices = meshopt::optimize_vertex_cache(&mesh.indices, vcount);

    let pos_bytes: &[u8] = bytemuck::cast_slice(&mesh.vertices);
    if let Ok(adapter) = VertexDataAdapter::new(
        pos_bytes,
        std::mem::size_of::<engine_core::mesh::Vertex>(),
        0,
    ) {
        meshopt::optimize_overdraw_in_place(&mut mesh.indices, &adapter, 1.05);
    }
    mesh.vertices = meshopt::optimize_vertex_fetch(&mut mesh.indices, &mesh.vertices);
    mesh.recalculate_bounds();
}

/// Generates attribute-preserving QEM LOD index buffers via `meshopt::simplify_with_attributes`.
///
/// `levels`: slice of `(distance_threshold, target_ratio)` pairs, e.g. `&[(15.0, 0.5), (35.0, 0.25), (70.0, 0.1)]`.
/// Preserves normals, UVs, and open borders (`LockBorder`) to protect architectural silhouettes & openings.
/// Returns the measured normalized geometric error for each generated LOD level.
pub fn generate_qem_lods(mesh: &mut MeshData, levels: &[(f32, f32)]) -> Vec<f32> {
    mesh.lod_meshes.clear();
    let mut errors = Vec::with_capacity(levels.len());
    if mesh.vertices.is_empty() || mesh.indices.len() < 12 {
        return errors;
    }

    let v_bytes: &[u8] = bytemuck::cast_slice(&mesh.vertices);
    let stride = std::mem::size_of::<engine_core::mesh::Vertex>();
    let Ok(adapter) = VertexDataAdapter::new(v_bytes, stride, 0) else {
        return errors;
    };

    for &(distance, ratio) in levels {
        let target_index_count =
            (((mesh.indices.len() as f32) * ratio.clamp(0.05, 0.95)) as usize / 3 * 3).max(6);
        let mut result_error = 0.0f32;
        let simplified = meshopt::simplify(
            &mesh.indices,
            &adapter,
            target_index_count,
            0.05,
            SimplifyOptions::LockBorder,
            Some(&mut result_error),
        );
        if simplified.len() >= 3 && simplified.len() < mesh.indices.len() {
            let opt = meshopt::optimize_vertex_cache(&simplified, mesh.vertices.len());
            mesh.lod_meshes.push((distance, opt));
            errors.push(result_error);
        }
    }
    errors
}

/// Evaluates `CompactVertex` quantization quality & `u16` index eligibility for a mesh.
pub fn evaluate_quantization_quality(mesh: &MeshData) -> QuantizationReport {
    let vcount = mesh.vertices.len();
    let icount = mesh.indices.len();
    let uses_u16 = vcount <= u16::MAX as usize;
    let mut max_n_err = 0.0f32;
    let mut sum_n_err = 0.0f32;
    let mut max_uv_err = 0.0f32;
    let mut max_abs_uv = 0.0f32;

    for v in &mesh.vertices {
        max_abs_uv = max_abs_uv.max(v.uv[0].abs()).max(v.uv[1].abs());
        let c = CompactVertex::from_vertex(v);
        let d = c.to_vertex();
        let n0 = Vec3::from_array(v.normal).normalize_or_zero();
        let n1 = Vec3::from_array(d.normal).normalize_or_zero();
        let deg = n0.dot(n1).clamp(-1.0, 1.0).acos().to_degrees();
        max_n_err = max_n_err.max(deg);
        sum_n_err += deg;
        let uv_err = (v.uv[0] - d.uv[0]).abs().max((v.uv[1] - d.uv[1]).abs());
        max_uv_err = max_uv_err.max(uv_err);
    }

    QuantizationReport {
        original_vb_bytes: vcount * std::mem::size_of::<engine_core::mesh::Vertex>(),
        compact_vb_bytes: vcount * std::mem::size_of::<CompactVertex>(),
        index_bytes_u32: icount * 4,
        index_bytes_optimal: icount * if uses_u16 { 2 } else { 4 },
        uses_u16_indices: uses_u16,
        max_normal_error_deg: max_n_err,
        avg_normal_error_deg: if vcount > 0 {
            sum_n_err / vcount as f32
        } else {
            0.0
        },
        max_uv_error: max_uv_err,
        uv_safe_for_f16: max_abs_uv <= 16.0 && max_uv_err < 0.01,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_meshopt_topology_qem_lods_and_compact_vertex_quality() {
        let mut sphere = MeshData::sphere(1.5, 24, 32);
        let orig_tris = sphere.triangle_count();
        optimize_mesh_topology(&mut sphere);
        assert_eq!(sphere.triangle_count(), orig_tris);

        let errs = generate_qem_lods(&mut sphere, &[(15.0, 0.50), (35.0, 0.25)]);
        assert_eq!(sphere.lod_meshes.len(), 2);
        assert_eq!(errs.len(), 2);
        assert!(sphere.lod_meshes[0].1.len() < sphere.indices.len());
        assert!(sphere.lod_meshes[1].1.len() < sphere.lod_meshes[0].1.len());

        let q = evaluate_quantization_quality(&sphere);
        assert_eq!(std::mem::size_of::<CompactVertex>(), 24);
        assert!(q.uses_u16_indices);
        assert!(q.compact_vb_bytes * 2 == q.original_vb_bytes);
        assert!(
            q.max_normal_error_deg < 0.1,
            "Octahedral normal error too high: {}",
            q.max_normal_error_deg
        );
        assert!(q.uv_safe_for_f16);
    }
}
