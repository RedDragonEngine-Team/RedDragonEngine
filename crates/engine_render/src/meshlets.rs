//! Virtual Geometry Meshlets, Hierarchical Cluster DAG, Cone Culling & Vertex Cache Optimization (`engine_render::meshlets`) — §6, §7.

use bytemuck::{Pod, Zeroable};
use engine_core::mesh::MeshData;
use glam::{Vec3, Vec4};

pub const MAX_MESHLET_VERTS: usize = 64;
pub const MAX_MESHLET_TRIS: usize = 124;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub struct Meshlet {
    pub vertex_offset: u32,
    pub vertex_count: u32,
    pub triangle_offset: u32,
    pub triangle_count: u32,
    pub bound_sphere: [f32; 4],     // xyz = center, w = radius
    pub cone_axis_cutoff: [f32; 4], // xyz = normalized cone axis, w = sin(half_angle) cutoff
    pub geometric_error: f32,
    pub lod_level: u32,
    pub _pad: [u32; 2],
}

#[derive(Debug, Clone, Default)]
pub struct MeshletAsset {
    pub meshlets: Vec<Meshlet>,
    pub unique_vertex_indices: Vec<u32>,
    pub local_triangles: Vec<u8>,
}

/// Partitions any `MeshData` into bounded `<=64` vertex / `<=124` triangle Meshlets with bounding spheres & backface cones.
pub fn build_meshlets(mesh: &MeshData, lod_level: u32, geometric_error: f32) -> MeshletAsset {
    let mut asset = MeshletAsset::default();
    if mesh.indices.len() < 3 || mesh.vertices.is_empty() {
        return asset;
    }

    let mut cur_verts: Vec<u32> = Vec::with_capacity(MAX_MESHLET_VERTS);
    let mut cur_tris: Vec<u8> = Vec::with_capacity(MAX_MESHLET_TRIS * 3);
    let mut vert_map: std::collections::HashMap<u32, u8> = std::collections::HashMap::new();

    let flush = |asset: &mut MeshletAsset,
                 verts: &mut Vec<u32>,
                 tris: &mut Vec<u8>,
                 map: &mut std::collections::HashMap<u32, u8>| {
        if tris.is_empty() {
            return;
        }
        let mut center = Vec3::ZERO;
        let mut avg_n = Vec3::ZERO;
        for &vi in verts.iter() {
            let v = &mesh.vertices[vi as usize];
            center += Vec3::from_array(v.position);
            avg_n += Vec3::from_array(v.normal);
        }
        center /= verts.len().max(1) as f32;
        avg_n = avg_n.normalize_or_zero();

        let mut radius = 0.0_f32;
        let mut min_dot = 1.0_f32;
        for &vi in verts.iter() {
            let v = &mesh.vertices[vi as usize];
            radius = radius.max(Vec3::from_array(v.position).distance(center));
            let n = Vec3::from_array(v.normal).normalize_or_zero();
            if avg_n.length_squared() > 0.01 && n.length_squared() > 0.01 {
                min_dot = min_dot.min(avg_n.dot(n));
            }
        }
        let cone_cutoff = if min_dot < 0.0 {
            1.0 // Disable backface cone culling when normals span > 180 deg
        } else {
            (1.0 - min_dot * min_dot).max(0.0).sqrt()
        };

        let m = Meshlet {
            vertex_offset: asset.unique_vertex_indices.len() as u32,
            vertex_count: verts.len() as u32,
            triangle_offset: asset.local_triangles.len() as u32,
            triangle_count: (tris.len() / 3) as u32,
            bound_sphere: [center.x, center.y, center.z, radius.max(0.01)],
            cone_axis_cutoff: [avg_n.x, avg_n.y, avg_n.z, cone_cutoff],
            geometric_error,
            lod_level,
            _pad: [0; 2],
        };
        asset.unique_vertex_indices.extend_from_slice(verts);
        asset.local_triangles.extend_from_slice(tris);
        asset.meshlets.push(m);
        verts.clear();
        tris.clear();
        map.clear();
    };

    for tri in mesh.indices.chunks_exact(3) {
        let mut needed = 0usize;
        for &idx in tri {
            if !vert_map.contains_key(&idx) {
                needed += 1;
            }
        }
        if cur_verts.len() + needed > MAX_MESHLET_VERTS || (cur_tris.len() / 3) >= MAX_MESHLET_TRIS {
            flush(&mut asset, &mut cur_verts, &mut cur_tris, &mut vert_map);
        }
        for &idx in tri {
            let local = if let Some(&l) = vert_map.get(&idx) {
                l
            } else {
                let l = cur_verts.len() as u8;
                cur_verts.push(idx);
                vert_map.insert(idx, l);
                l
            };
            cur_tris.push(local);
        }
    }
    flush(&mut asset, &mut cur_verts, &mut cur_tris, &mut vert_map);
    asset
}

/// Computes projected screen-space error in pixels for Virtual Geometry LOD selection (§6).
pub fn cluster_screen_error_px(geometric_error: f32, distance: f32, fov_y_rad: f32, viewport_h: f32) -> f32 {
    let d = distance.max(0.1);
    let proj_scale = viewport_h / (2.0 * (fov_y_rad * 0.5).tan().max(0.01));
    (geometric_error / d) * proj_scale
}

/// Frustum + Backface Normal Cone Meshlet Culling (§6, §8).
pub fn cull_meshlets(meshlets: &[Meshlet], planes: &[Vec4; 6], cam_pos: Vec3) -> Vec<usize> {
    let mut visible = Vec::with_capacity(meshlets.len());
    for (i, m) in meshlets.iter().enumerate() {
        let c = Vec3::new(m.bound_sphere[0], m.bound_sphere[1], m.bound_sphere[2]);
        let r = m.bound_sphere[3];
        let mut inside = true;
        for pl in planes {
            if pl.truncate().dot(c) + pl.w + r < 0.0 {
                inside = false;
                break;
            }
        }
        if !inside {
            continue;
        }
        // Normal-cone backface cluster culling
        let cutoff = m.cone_axis_cutoff[3];
        if cutoff < 0.99 {
            let axis = Vec3::new(m.cone_axis_cutoff[0], m.cone_axis_cutoff[1], m.cone_axis_cutoff[2]);
            let to_cam = (cam_pos - c).normalize_or_zero();
            if axis.dot(to_cam) < -cutoff - (r / c.distance(cam_pos).max(0.1)) {
                continue;
            }
        }
        visible.push(i);
    }
    visible
}
