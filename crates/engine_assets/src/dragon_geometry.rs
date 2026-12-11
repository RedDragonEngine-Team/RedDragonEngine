use engine_core::dragon_geometry::GeometrySettings;
use engine_core::material::{Material, MaterialBlendMode};
use engine_core::mesh::MeshData;
use glam::Vec3;

/// Static opaque primitives. Two-sided shading is safe because traversal
/// only culls bounds; it never applies a normal cone.
pub fn fallback_reason(
    mesh: &MeshData,
    material: Option<&Material>,
    settings: GeometrySettings,
) -> Option<&'static str> {
    if !settings.is_supported() {
        Some("unsupported leaf size")
    } else if !mesh.skin_weights.is_empty()
        || !mesh.secondary_skin_weights.is_empty()
        || !mesh.morph_targets.is_empty()
    {
        Some("deforming primitive")
    } else if material
        .is_none_or(|m| m.blend_mode != MaterialBlendMode::Opaque || m.pbr_ext.transmission > 0.0)
    {
        Some("missing or unsupported material")
    } else if mesh.triangle_count() < 2 * settings.leaf_triangles as usize {
        Some("small primitive")
    } else {
        None
    }
}

/// Spatially order opaque triangles without changing any oriented triangle,
/// vertex index, seam, material or vertex attribute. Equal keys retain order.
pub fn order_triangles(mesh: &mut MeshData) -> anyhow::Result<()> {
    anyhow::ensure!(
        mesh.indices.len() % 3 == 0
            && mesh
                .indices
                .iter()
                .all(|&index| (index as usize) < mesh.vertices.len()),
        "Invalid static triangle indices"
    );
    let bounds = mesh.aabb();
    let extent = bounds.max - bounds.min;
    let inverse = Vec3::new(
        if extent.x > 0.0 {
            extent.x.recip()
        } else {
            0.0
        },
        if extent.y > 0.0 {
            extent.y.recip()
        } else {
            0.0
        },
        if extent.z > 0.0 {
            extent.z.recip()
        } else {
            0.0
        },
    );
    let spread_bits = |mut x: u32| {
        x = (x | x << 16) & 0x0300_00ff;
        x = (x | x << 8) & 0x0300_f00f;
        x = (x | x << 4) & 0x030c_30c3;
        (x | x << 2) & 0x0924_9249
    };
    let mut triangles: Vec<_> = mesh
        .indices
        .chunks_exact(3)
        .map(|triangle| {
            let v = |i: usize| {
                Vec3::from_array(mesh.vertices[triangle[i] as usize].position) - bounds.min
            };
            let cell =
                (((v(0) + v(1) + v(2)) / 3.0) * inverse).clamp(Vec3::ZERO, Vec3::ONE) * 1023.0;
            let key = spread_bits(cell.x as u32)
                | spread_bits(cell.y as u32) << 1
                | spread_bits(cell.z as u32) << 2;
            (key, [triangle[0], triangle[1], triangle[2]])
        })
        .collect();
    triangles.sort_by_key(|(key, _)| *key);
    for (out, (_, triangle)) in mesh.indices.chunks_exact_mut(3).zip(triangles) {
        out.copy_from_slice(&triangle);
    }
    Ok(())
}
