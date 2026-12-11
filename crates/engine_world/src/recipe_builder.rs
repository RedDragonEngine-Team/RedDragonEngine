//! Declarative `ObjectRecipe` Compiler & Assembler (`engine_world::recipe_builder`).
//!
//! Compiles any `engine_core::recipe::ObjectRecipe` (RON/JSON) into a single validated `MeshData`
//! by composing `engine_world::parametric` operators + `Repeat`, `Mirror`, and `SocketBind` modifiers.

use crate::parametric::{
    apply_box_uv, extrude_profile_with_holes, lathe_profile, merge_transformed_meshes,
    sweep_profile_along_polyline, trs_matrix, validate_mesh, MeshValidationReport,
};
use anyhow::{bail, Result};
use engine_core::mesh::MeshData;
use engine_core::recipe::{MirrorAxis, ObjectRecipe, RecipeModifier, RecipePrimitive};
use glam::{Mat4, Quat, Vec3};

/// Compiles a declarative `ObjectRecipe` into a merged, validated `MeshData`.
pub fn build_mesh_from_recipe(recipe: &ObjectRecipe) -> Result<(MeshData, MeshValidationReport)> {
    let diags = recipe.validate();
    if let Some(err) = diags.iter().find(|d| d.is_error) {
        bail!(
            "Recipe '{}' validation error in '{}': {}",
            recipe.name,
            err.part_id,
            err.message
        );
    }

    let mut owned_parts: Vec<(MeshData, Vec<Mat4>)> = Vec::with_capacity(recipe.parts.len());

    for part in &recipe.parts {
        let base_mesh = match &part.primitive {
            RecipePrimitive::Box { size } => {
                let mut m = MeshData::cube(1.0);
                for v in &mut m.vertices {
                    v.position[0] *= size[0];
                    v.position[1] *= size[1];
                    v.position[2] *= size[2];
                }
                m.recalculate_bounds();
                m
            }
            RecipePrimitive::Sphere {
                radius,
                rings,
                sectors,
            } => MeshData::sphere(*radius, *rings, *sectors),
            RecipePrimitive::Extrude2D {
                outer_xz,
                holes_xz,
                height,
            } => extrude_profile_with_holes(&part.id, outer_xz, holes_xz, 0.0, *height),
            RecipePrimitive::Lathe {
                profile_ry,
                segments,
            } => lathe_profile(&part.id, profile_ry, *segments),
            RecipePrimitive::Sweep {
                profile_2d,
                path,
                closed_profile,
            } => {
                let pts: Vec<Vec3> = path.iter().map(|p| Vec3::from_array(*p)).collect();
                sweep_profile_along_polyline(&part.id, profile_2d, &pts, *closed_profile)
            }
        };

        let base_pos = Vec3::from_array(part.position);
        let base_rot = Quat::from_euler(
            glam::EulerRot::YXZ,
            part.rotation_deg[0].to_radians(),
            part.rotation_deg[1].to_radians(),
            part.rotation_deg[2].to_radians(),
        );
        let base_scale = Vec3::from_array(part.scale);

        let mut instances = vec![trs_matrix(base_pos, base_rot, base_scale)];

        for modifier in &part.modifiers {
            match modifier {
                RecipeModifier::SocketBind { target_socket } => {
                    if let Some(sock) = recipe.sockets.find(target_socket) {
                        let sock_mat = trs_matrix(sock.local_pos(), sock.local_rot(), Vec3::ONE);
                        for inst in &mut instances {
                            *inst = sock_mat * *inst;
                        }
                    }
                }
                RecipeModifier::Repeat {
                    count,
                    step_pos,
                    step_rot_deg,
                } => {
                    let count = (*count).clamp(1, 256);
                    let mut expanded = Vec::with_capacity(instances.len() * count as usize);
                    let sp = Vec3::from_array(*step_pos);
                    for i in 0..count {
                        let fi = i as f32;
                        let step_rot = Quat::from_euler(
                            glam::EulerRot::YXZ,
                            (step_rot_deg[0] * fi).to_radians(),
                            (step_rot_deg[1] * fi).to_radians(),
                            (step_rot_deg[2] * fi).to_radians(),
                        );
                        let delta = Mat4::from_rotation_translation(step_rot, sp * fi);
                        for &inst in &instances {
                            expanded.push(delta * inst);
                        }
                    }
                    instances = expanded;
                }
                RecipeModifier::Mirror { axis } => {
                    let mirror_scale = match axis {
                        MirrorAxis::X => Vec3::new(-1.0, 1.0, 1.0),
                        MirrorAxis::Y => Vec3::new(1.0, -1.0, 1.0),
                        MirrorAxis::Z => Vec3::new(1.0, 1.0, -1.0),
                    };
                    let m_mat = Mat4::from_scale(mirror_scale);
                    let mut mirrored = Vec::with_capacity(instances.len() * 2);
                    for &inst in &instances {
                        mirrored.push(inst);
                        mirrored.push(m_mat * inst);
                    }
                    instances = mirrored;
                }
            }
        }
        owned_parts.push((base_mesh, instances));
    }

    let mut flat_refs: Vec<(&MeshData, Mat4)> = Vec::new();
    for (mesh, mats) in &owned_parts {
        for &mat in mats {
            flat_refs.push((mesh, mat));
        }
    }

    let mut combined = merge_transformed_meshes(&recipe.name, &flat_refs);
    combined.material_name = recipe.default_material.clone();
    if let Some(uv_s) = recipe.box_uv_scale {
        apply_box_uv(&mut combined, uv_s);
    }
    let report = validate_mesh(&combined);
    Ok((combined, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_compile_modular_building_and_vehicle_recipes() {
        let building = ObjectRecipe::preset_modular_building();
        let (b_mesh, b_rep) = build_mesh_from_recipe(&building).expect("build modular building");
        assert!(
            !b_rep.has_hard_errors(),
            "Building validation errors: {:?}",
            b_rep
        );
        assert!(b_mesh.triangle_count() > 200);

        let vehicle = ObjectRecipe::preset_modular_vehicle();
        let (v_mesh, v_rep) = build_mesh_from_recipe(&vehicle).expect("build modular vehicle");
        assert!(
            !v_rep.has_hard_errors(),
            "Vehicle validation errors: {:?}",
            v_rep
        );
        assert!(v_mesh.triangle_count() > 100);
    }
}
