//! Survival-horror weapon content assets. These meshes belong to the genre kit,
//! not to the engine's universal geometry primitives.

use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;

/// Local-space muzzle point for [`procedural_tactical_pistol_mesh`], along `+Z`.
pub const TACTICAL_PISTOL_MUZZLE_LOCAL: Vec3 = Vec3::new(0.0, 0.048, 0.168);

/// Local-space piercing tip of [`procedural_defense_dagger_mesh`], along `+Z`.
pub const DEFENSE_DAGGER_TIP_LOCAL: Vec3 = Vec3::new(0.0, 0.0, 0.275);

/// Procedural tactical handgun mesh, centered at the grip/palm anchor with barrel along `+Z`.
pub fn procedural_tactical_pistol_mesh() -> MeshData {
    let mut vertices = Vec::with_capacity(256);
    let mut indices = Vec::with_capacity(384);

    let mut push_box = |center: Vec3, half: Vec3, pitch_rad: f32, color: [f32; 4]| {
        let rot = glam::Quat::from_rotation_x(pitch_rad);
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 0.0, 1.0],
                [
                    [-half.x, -half.y, half.z],
                    [half.x, -half.y, half.z],
                    [half.x, half.y, half.z],
                    [-half.x, half.y, half.z],
                ],
            ),
            (
                [0.0, 0.0, -1.0],
                [
                    [half.x, -half.y, -half.z],
                    [-half.x, -half.y, -half.z],
                    [-half.x, half.y, -half.z],
                    [half.x, half.y, -half.z],
                ],
            ),
            (
                [1.0, 0.0, 0.0],
                [
                    [half.x, -half.y, half.z],
                    [half.x, -half.y, -half.z],
                    [half.x, half.y, -half.z],
                    [half.x, half.y, half.z],
                ],
            ),
            (
                [-1.0, 0.0, 0.0],
                [
                    [-half.x, -half.y, -half.z],
                    [-half.x, -half.y, half.z],
                    [-half.x, half.y, half.z],
                    [-half.x, half.y, -half.z],
                ],
            ),
            (
                [0.0, 1.0, 0.0],
                [
                    [-half.x, half.y, half.z],
                    [half.x, half.y, half.z],
                    [half.x, half.y, -half.z],
                    [-half.x, half.y, -half.z],
                ],
            ),
            (
                [0.0, -1.0, 0.0],
                [
                    [-half.x, -half.y, -half.z],
                    [half.x, -half.y, -half.z],
                    [half.x, -half.y, half.z],
                    [-half.x, -half.y, half.z],
                ],
            ),
        ];
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        for (normal, corners) in faces {
            let base = vertices.len() as u32;
            let normal = (rot * Vec3::from_array(normal))
                .normalize_or_zero()
                .to_array();
            for (corner, uv) in corners.iter().zip(uvs.iter()) {
                let position = center + rot * Vec3::from_array(*corner);
                vertices.push(Vertex {
                    position: position.to_array(),
                    normal,
                    uv: *uv,
                    color,
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    };

    let polymer = [0.16, 0.17, 0.19, 1.0];
    let gunmetal = [0.28, 0.30, 0.34, 1.0];
    let steel = [0.46, 0.49, 0.54, 1.0];
    let sight = [0.78, 0.92, 0.80, 1.0];

    push_box(
        Vec3::new(0.0, -0.042, -0.014),
        Vec3::new(0.015, 0.052, 0.022),
        0.24,
        polymer,
    );
    push_box(
        Vec3::new(0.0, -0.094, -0.026),
        Vec3::new(0.016, 0.008, 0.025),
        0.24,
        gunmetal,
    );
    push_box(
        Vec3::new(0.0, 0.020, 0.052),
        Vec3::new(0.015, 0.014, 0.088),
        0.0,
        polymer,
    );
    push_box(
        Vec3::new(0.0, 0.048, 0.054),
        Vec3::new(0.016, 0.018, 0.098),
        0.0,
        gunmetal,
    );
    push_box(
        Vec3::new(0.0, 0.048, 0.156),
        Vec3::new(0.0085, 0.0085, 0.012),
        0.0,
        steel,
    );
    push_box(
        Vec3::new(0.0, -0.012, 0.040),
        Vec3::new(0.007, 0.004, 0.028),
        0.0,
        polymer,
    );
    push_box(
        Vec3::new(0.0, 0.004, 0.066),
        Vec3::new(0.007, 0.015, 0.004),
        -0.18,
        polymer,
    );
    push_box(
        Vec3::new(0.0, 0.002, 0.036),
        Vec3::new(0.003, 0.011, 0.003),
        0.28,
        steel,
    );
    push_box(
        Vec3::new(0.0, 0.070, 0.140),
        Vec3::new(0.003, 0.006, 0.005),
        0.0,
        sight,
    );
    push_box(
        Vec3::new(-0.009, 0.070, -0.036),
        Vec3::new(0.0035, 0.0055, 0.005),
        0.0,
        sight,
    );
    push_box(
        Vec3::new(0.009, 0.070, -0.036),
        Vec3::new(0.0035, 0.0055, 0.005),
        0.0,
        sight,
    );

    let mut mesh = MeshData::new("TacticalPistol", vertices, indices);
    mesh.material_name = "pistol_metal".into();
    mesh
}

/// Procedural Resident Evil Remake-style Survival Defense Dagger mesh, centered at the palm grip
/// with its double-edged tapered steel blade extending along `+Z`.
pub fn procedural_defense_dagger_mesh() -> MeshData {
    let mut vertices = Vec::with_capacity(192);
    let mut indices = Vec::with_capacity(288);

    let mut push_box = |center: Vec3, half: Vec3, color: [f32; 4]| {
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            (
                [0.0, 0.0, 1.0],
                [
                    [-half.x, -half.y, half.z],
                    [half.x, -half.y, half.z],
                    [half.x, half.y, half.z],
                    [-half.x, half.y, half.z],
                ],
            ),
            (
                [0.0, 0.0, -1.0],
                [
                    [half.x, -half.y, -half.z],
                    [-half.x, -half.y, -half.z],
                    [-half.x, half.y, -half.z],
                    [half.x, half.y, -half.z],
                ],
            ),
            (
                [1.0, 0.0, 0.0],
                [
                    [half.x, -half.y, half.z],
                    [half.x, -half.y, -half.z],
                    [half.x, half.y, -half.z],
                    [half.x, half.y, half.z],
                ],
            ),
            (
                [-1.0, 0.0, 0.0],
                [
                    [-half.x, -half.y, -half.z],
                    [-half.x, -half.y, half.z],
                    [-half.x, half.y, half.z],
                    [-half.x, half.y, -half.z],
                ],
            ),
            (
                [0.0, 1.0, 0.0],
                [
                    [-half.x, half.y, half.z],
                    [half.x, half.y, half.z],
                    [half.x, half.y, -half.z],
                    [-half.x, half.y, -half.z],
                ],
            ),
            (
                [0.0, -1.0, 0.0],
                [
                    [-half.x, -half.y, -half.z],
                    [half.x, -half.y, -half.z],
                    [half.x, -half.y, half.z],
                    [-half.x, -half.y, half.z],
                ],
            ),
        ];
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        for (normal, corners) in faces {
            let base = vertices.len() as u32;
            for (corner, uv) in corners.iter().zip(uvs.iter()) {
                let position = center + Vec3::from_array(*corner);
                vertices.push(Vertex {
                    position: position.to_array(),
                    normal,
                    uv: *uv,
                    color,
                });
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    };

    let grip_col = [0.14, 0.13, 0.12, 1.0];
    let guard_col = [0.46, 0.42, 0.32, 1.0];
    let blade_col = [0.88, 0.91, 0.95, 1.0];
    let fuller_col = [0.52, 0.55, 0.60, 1.0];

    // Pommel cap + ribbed combat grip (-Z)
    push_box(
        Vec3::new(0.0, 0.0, -0.105),
        Vec3::new(0.014, 0.017, 0.010),
        guard_col,
    );
    push_box(
        Vec3::new(0.0, 0.0, -0.050),
        Vec3::new(0.011, 0.014, 0.046),
        grip_col,
    );
    // Tactical crossguard (Z = 0.0)
    push_box(
        Vec3::new(0.0, 0.0, 0.002),
        Vec3::new(0.013, 0.036, 0.006),
        guard_col,
    );
    // Double-edged steel blade + central blood fuller + tapered needle tip (+Z)
    push_box(
        Vec3::new(0.0, 0.0, 0.088),
        Vec3::new(0.0032, 0.014, 0.080),
        blade_col,
    );
    push_box(
        Vec3::new(0.0, 0.0, 0.082),
        Vec3::new(0.0040, 0.0038, 0.062),
        fuller_col,
    );
    push_box(
        Vec3::new(0.0, 0.0, 0.195),
        Vec3::new(0.0026, 0.010, 0.030),
        blade_col,
    );
    push_box(
        Vec3::new(0.0, 0.0, 0.240),
        Vec3::new(0.0019, 0.006, 0.018),
        blade_col,
    );
    push_box(
        Vec3::new(0.0, 0.0, 0.266),
        Vec3::new(0.0012, 0.0028, 0.010),
        blade_col,
    );

    let mut mesh = MeshData::new("DefenseDagger", vertices, indices);
    mesh.material_name = "dagger_steel".into();
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pistol_content_mesh_has_geometry_and_muzzle_ahead_of_grip() {
        let mesh = procedural_tactical_pistol_mesh();
        let bounds = mesh.aabb();
        assert!(!mesh.vertices.is_empty());
        assert!(!mesh.indices.is_empty());
        assert!(TACTICAL_PISTOL_MUZZLE_LOCAL.z > bounds.center().z);
        assert!(TACTICAL_PISTOL_MUZZLE_LOCAL.is_finite());
    }

    #[test]
    fn defense_dagger_mesh_has_geometry_and_tip_ahead_of_grip() {
        let mesh = procedural_defense_dagger_mesh();
        let bounds = mesh.aabb();
        assert!(!mesh.vertices.is_empty());
        assert!(!mesh.indices.is_empty());
        assert!(DEFENSE_DAGGER_TIP_LOCAL.z >= bounds.max.z - 0.01);
    }
}
