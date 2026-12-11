//! Interchange Pipeline, Smart Asset Analyzer, Automated Repair, Texture Classifier & Security Guards (`engine_assets::interchange`).
//!
//! Provides:
//! - Coordinate system & linear unit normalization (Right/Left-Handed, Y-up/Z-up, m/cm/mm/in)
//! - Smart Mesh Analyzer (bounds, NaN/Inf, out-of-bounds indices, degenerate triangles, zero normals, non-manifold edges, memory estimate)
//! - Automated Mesh Repair with dry-run & structured `MeshRepairReport`
//! - Texture PBR semantic & color-space auto-classifier (BaseColor, Normal, Roughness, Metallic, AO, ORM, Emissive, Height, Opacity)
//! - Security Guards against path traversal (`..`, absolute/UNC/drive paths), archive decompression bombs & oversized payloads

use anyhow::{bail, Result};
use engine_core::mesh::MeshData;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Coordinate convention of an external DCC tool or 3D file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoordinateSystem {
    /// Engine canonical convention (glTF 2.0, Vulkan/glam RH Y-Up).
    RightHandedYUp,
    /// Blender native / CAD Z-Up.
    RightHandedZUp,
    /// DirectX / Unity LH Y-Up.
    LeftHandedYUp,
    /// Unreal Engine LH Z-Up.
    LeftHandedZUp,
}

/// Linear measurement units used by external authoring tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LinearUnit {
    Meters,
    Centimeters,
    Millimeters,
    Inches,
}

impl LinearUnit {
    pub fn to_meters_factor(self) -> f32 {
        match self {
            Self::Meters => 1.0,
            Self::Centimeters => 0.01,
            Self::Millimeters => 0.001,
            Self::Inches => 0.0254,
        }
    }
}

/// Normalizes a `MeshData` from any external DCC coordinate system & linear unit into RedDragonEngine canonical RH Y-Up meters.
pub fn normalize_mesh_coordinates(
    mesh: &mut MeshData,
    src_coords: CoordinateSystem,
    src_unit: LinearUnit,
) {
    let scale = src_unit.to_meters_factor();
    let flip_winding = matches!(
        src_coords,
        CoordinateSystem::LeftHandedYUp | CoordinateSystem::LeftHandedZUp
    );

    let transform_vec = |v: [f32; 3], apply_scale: bool| -> [f32; 3] {
        let s = if apply_scale { scale } else { 1.0 };
        let (x, y, z) = (v[0] * s, v[1] * s, v[2] * s);
        match src_coords {
            CoordinateSystem::RightHandedYUp => [x, y, z],
            CoordinateSystem::RightHandedZUp => [x, z, -y],
            CoordinateSystem::LeftHandedYUp => [x, y, -z],
            CoordinateSystem::LeftHandedZUp => [x, z, y],
        }
    };

    for v in &mut mesh.vertices {
        v.position = transform_vec(v.position, true);
        let n = Vec3::from_array(transform_vec(v.normal, false)).normalize_or_zero();
        v.normal = if n.length_squared() > 1e-6 {
            n.to_array()
        } else {
            [0.0, 1.0, 0.0]
        };
    }

    if flip_winding {
        for tri in mesh.indices.chunks_exact_mut(3) {
            tri.swap(1, 2);
        }
    }
    mesh.recalculate_bounds();
}

/// Detailed diagnostic report produced by the Smart Asset Analyzer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshValidationReport {
    pub mesh_name: String,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub aabb_min: [f32; 3],
    pub aabb_max: [f32; 3],
    pub extent_meters: [f32; 3],
    pub non_finite_vertices: usize,
    pub out_of_bounds_indices: usize,
    pub degenerate_triangles: usize,
    pub zero_length_normals: usize,
    pub non_manifold_edges: usize,
    pub uv_out_of_unit_square: usize,
    #[serde(default)]
    pub invalid_skin_weights: usize,
    #[serde(default)]
    pub invalid_bone_influences: usize,
    #[serde(default)]
    pub degenerate_tangent_frames: usize,
    #[serde(default)]
    pub non_unit_normals: usize,
    #[serde(default)]
    pub tangent_stream_mismatch: bool,
    #[serde(default)]
    pub non_finite_tangents: usize,
    #[serde(default)]
    pub invalid_tangent_handedness: usize,
    #[serde(default)]
    pub non_orthogonal_tangents: usize,
    #[serde(default)]
    pub uv1_stream_mismatch: bool,
    #[serde(default)]
    pub non_finite_uv1: usize,
    #[serde(default)]
    pub morph_target_stream_mismatches: usize,
    #[serde(default)]
    pub non_finite_morph_deltas: usize,
    #[serde(default)]
    pub trailing_indices: usize,
    #[serde(default)]
    pub stale_bounds: bool,
    pub estimated_ram_bytes: usize,
    pub recommended_lod_levels: usize,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

impl MeshValidationReport {
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Inspects any `MeshData` for geometric, topological, and numeric issues without mutating it.
pub fn analyze_mesh(mesh: &MeshData) -> MeshValidationReport {
    analyze_mesh_with_bone_count(mesh, None)
}

/// When a skin binding is known, validate each active joint against its palette.
pub fn analyze_mesh_with_bone_count(
    mesh: &MeshData,
    bone_count: Option<usize>,
) -> MeshValidationReport {
    let vcount = mesh.vertices.len();
    let mut non_finite = 0usize;
    let mut zero_normals = 0usize;
    let mut uv_oob = 0usize;
    let mut non_unit_normals = 0usize;
    let tangent_stream_mismatch = !mesh.tangents.is_empty() && mesh.tangents.len() != vcount;
    let mut non_finite_tangents = 0usize;
    let mut invalid_tangent_handedness = 0usize;
    let mut non_orthogonal_tangents = 0usize;
    for (tangent, vertex) in mesh.tangents.iter().zip(&mesh.vertices) {
        if !tangent.iter().all(|component| component.is_finite()) {
            non_finite_tangents += 1;
            continue;
        }
        if (tangent[3].abs() - 1.0).abs() > 0.02 {
            invalid_tangent_handedness += 1;
        }
        let tangent_xyz = Vec3::from_array([tangent[0], tangent[1], tangent[2]]);
        let normal = Vec3::from_array(vertex.normal);
        if tangent_xyz.length_squared() < 1e-8
            || (normal.length_squared() > 1e-8
                && tangent_xyz.normalize().dot(normal.normalize()).abs() > 0.02)
        {
            non_orthogonal_tangents += 1;
        }
    }
    let uv1_stream_mismatch = !mesh.uv1.is_empty() && mesh.uv1.len() != vcount;
    let non_finite_uv1 = mesh
        .uv1
        .iter()
        .filter(|uv| !uv.iter().all(|component| component.is_finite()))
        .count();
    let mut morph_target_stream_mismatches = 0usize;
    let mut non_finite_morph_deltas = 0usize;
    for target in &mesh.morph_targets {
        if (!target.position_deltas.is_empty() && target.position_deltas.len() != vcount)
            || (!target.normal_deltas.is_empty() && target.normal_deltas.len() != vcount)
            || (!target.tangent_deltas.is_empty() && target.tangent_deltas.len() != vcount)
        {
            morph_target_stream_mismatches += 1;
        }
        non_finite_morph_deltas += target
            .position_deltas
            .iter()
            .chain(&target.normal_deltas)
            .chain(&target.tangent_deltas)
            .filter(|delta| !delta.iter().all(|component| component.is_finite()))
            .count();
    }
    let mut min_p = Vec3::splat(f32::INFINITY);
    let mut max_p = Vec3::splat(f32::NEG_INFINITY);

    for v in &mesh.vertices {
        let p = Vec3::from_array(v.position);
        let n = Vec3::from_array(v.normal);
        let uv_ok = v.uv.iter().all(|c| c.is_finite());
        if !p.is_finite() || !n.is_finite() || !uv_ok || !v.color.iter().all(|c| c.is_finite()) {
            non_finite += 1;
        }
        if p.is_finite() {
            min_p = min_p.min(p);
            max_p = max_p.max(p);
        }
        if n.is_finite() {
            let length = n.length_squared();
            if length < 1e-4 {
                zero_normals += 1;
            } else if (length - 1.0).abs() > 0.02 {
                non_unit_normals += 1;
            }
        }
        if uv_ok && v.uv.iter().any(|&uv| !(0.0..=1.0).contains(&uv)) {
            uv_oob += 1;
        }
    }

    if !min_p.is_finite() || !max_p.is_finite() {
        min_p = Vec3::ZERO;
        max_p = Vec3::ZERO;
    }

    let mut oob_indices = 0usize;
    let mut degenerate_tris = 0usize;
    let mut degenerate_tangent_frames = 0usize;
    let mut edge_counts: HashMap<(u32, u32), u32> = HashMap::new();

    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        if a as usize >= vcount || b as usize >= vcount || c as usize >= vcount {
            oob_indices += 1;
            continue;
        }
        let [va, vb, vc] = [a, b, c].map(|index| &mesh.vertices[index as usize]);
        if triangle_is_degenerate(va, vb, vc) {
            degenerate_tris += 1;
            continue;
        }
        let [ua, ub, uc] = [va, vb, vc].map(|v| glam::Vec2::from_array(v.uv).as_dvec2());
        if ua.is_finite() && ub.is_finite() && uc.is_finite() {
            let u = ub - ua;
            let v = uc - ua;
            let uv_scale_sq = u.length_squared().max(v.length_squared());
            if u.perp_dot(v).abs() <= 1e-8 * uv_scale_sq {
                degenerate_tangent_frames += 1;
            }
        }
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let key = if u < v { (u, v) } else { (v, u) };
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }

    let non_manifold_edges = edge_counts.values().filter(|&&cnt| cnt > 2).count();
    let tri_count = mesh.indices.len() / 3;
    let extent = max_p - min_p;
    let bounds = mesh.aabb();
    let bounds_tolerance = extent.max_element().max(1.0) * 1e-5;
    let stale_bounds = vcount != 0
        && (!bounds.min.is_finite()
            || !bounds.max.is_finite()
            || (bounds.min - min_p).abs().max_element() > bounds_tolerance
            || (bounds.max - max_p).abs().max_element() > bounds_tolerance);
    let trailing_indices = mesh.indices.len() % 3;
    let mut invalid_skin_weights = 0;
    let invalid_bone_influences =
        bone_count.map_or(0, |count| count_invalid_bone_influences(mesh, count));
    for (i, skin) in mesh.skin_weights.iter().enumerate() {
        let weights = skin.weights.iter().chain(
            mesh.secondary_skin_weights
                .get(i)
                .into_iter()
                .flat_map(|set| &set.weights),
        );
        let sum: f32 = weights.clone().sum();
        if weights
            .clone()
            .any(|&weight| !weight.is_finite() || !(0.0..=1.0).contains(&weight))
            || (sum - 1.0).abs() > 0.01
        {
            invalid_skin_weights += 1;
        }
    }

    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    if vcount == 0 || tri_count == 0 {
        errors.push("Mesh contains zero vertices or zero triangles".into());
    }
    if non_finite > 0 {
        errors.push(format!(
            "{} vertices contain NaN or Infinity coordinates/attributes",
            non_finite
        ));
    }
    if tangent_stream_mismatch {
        errors.push(format!(
            "Tangent stream has {} values for {vcount} vertices",
            mesh.tangents.len()
        ));
    }
    if non_finite_tangents > 0 {
        errors.push(format!(
            "{non_finite_tangents} tangent values contain NaN or Infinity"
        ));
    }
    if invalid_tangent_handedness > 0 {
        warnings.push(format!(
            "{invalid_tangent_handedness} tangents have handedness outside approximately -1 or +1"
        ));
    }
    if non_orthogonal_tangents > 0 {
        warnings.push(format!(
            "{non_orthogonal_tangents} tangents are zero length or not orthogonal to their normals"
        ));
    }
    if uv1_stream_mismatch {
        errors.push(format!(
            "UV1 stream has {} values for {vcount} vertices",
            mesh.uv1.len()
        ));
    }
    if non_finite_uv1 > 0 {
        errors.push(format!(
            "{non_finite_uv1} UV1 values contain NaN or Infinity"
        ));
    }
    if morph_target_stream_mismatches > 0 {
        errors.push(format!(
            "{morph_target_stream_mismatches} morph targets have delta streams that do not match {vcount} vertices"
        ));
    }
    if non_finite_morph_deltas > 0 {
        errors.push(format!(
            "{non_finite_morph_deltas} morph-target deltas contain NaN or Infinity"
        ));
    }
    if oob_indices > 0 {
        errors.push(format!(
            "{} triangles reference out-of-bounds vertex indices",
            oob_indices
        ));
    }
    if degenerate_tris > 0 {
        warnings.push(format!(
            "{} degenerate / zero-area triangles detected",
            degenerate_tris
        ));
    }
    if tri_count != 0 && oob_indices + degenerate_tris == tri_count {
        errors.push("No usable base triangles remain".into());
    }
    if zero_normals > 0 {
        warnings.push(format!(
            "{} vertices have zero-length normals (recompute recommended)",
            zero_normals
        ));
    }
    if non_manifold_edges > 0 {
        warnings.push(format!(
            "{} non-manifold edges (>2 incident faces) detected",
            non_manifold_edges
        ));
    }
    if extent.max_element() > 500.0 {
        warnings.push(format!(
            "Mesh extent {:.1}m is unusually large — verify cm/mm unit scaling",
            extent.max_element()
        ));
    }
    if uv_oob > 0 {
        warnings.push(format!(
            "{} vertices have UV coordinates outside [0, 1] (verify tiling/lightmap UVs)",
            uv_oob
        ));
    }

    if trailing_indices != 0 {
        errors.push(format!(
            "{trailing_indices} trailing indices do not form a triangle"
        ));
    }
    if stale_bounds {
        warnings.push(
            "Effective bounds differ from finite vertex positions; rebuild bounds before culling"
                .into(),
        );
    }
    if non_unit_normals > 0 {
        warnings.push(format!(
            "{non_unit_normals} vertex normals are not unit length"
        ));
    }
    if degenerate_tangent_frames > 0 {
        warnings.push(format!("{degenerate_tangent_frames} triangles have collapsed UV frames; normal mapping needs a fallback"));
    }
    if !mesh.skin_weights.is_empty() && mesh.skin_weights.len() != vcount {
        errors.push(format!(
            "Skin weights have {} rows for {vcount} vertices",
            mesh.skin_weights.len()
        ));
    }
    if !mesh.secondary_skin_weights.is_empty()
        && (mesh.secondary_skin_weights.len() != vcount || mesh.skin_weights.len() != vcount)
    {
        errors.push("Secondary skin set requires one row of each set per vertex".into());
    }
    if !mesh.default_morph_weights.is_empty()
        && (mesh.default_morph_weights.len() != mesh.morph_targets.len()
            || mesh
                .default_morph_weights
                .iter()
                .any(|weight| !weight.is_finite()))
    {
        errors.push("Default morph weights must be finite and match target count".into());
    }
    if invalid_skin_weights > 0 {
        errors.push(format!(
            "{invalid_skin_weights} skin rows contain invalid weights or do not sum to one"
        ));
    }
    if invalid_bone_influences > 0 {
        errors.push(format!(
            "{invalid_bone_influences} active influences reference joints outside the bound skin"
        ));
    }
    let mut last_distance = 0.0;
    let mut last_triangles = tri_count;
    for (level, (distance, indices)) in mesh.lod_meshes.iter().enumerate() {
        let lod = level + 1;
        if !distance.is_finite() || *distance <= last_distance {
            errors.push(format!(
                "LOD {lod} must have a finite, positive threshold after the preceding threshold"
            ));
        }
        if distance.is_finite() {
            last_distance = *distance;
        }
        let count = indices.len() / 3;
        if indices.is_empty() || indices.len() % 3 != 0 {
            errors.push(format!(
                "LOD {lod} index list is empty or does not consist of complete triangles"
            ));
        }
        if indices.iter().any(|&index| index as usize >= vcount) {
            errors.push(format!(
                "LOD {lod} references vertices outside the base vertex stream"
            ));
        }
        let lod_degenerate = indices
            .chunks_exact(3)
            .filter(|tri| {
                let get = |index: u32| mesh.vertices.get(index as usize);
                match (get(tri[0]), get(tri[1]), get(tri[2])) {
                    (Some(a), Some(b), Some(c)) => triangle_is_degenerate(a, b, c),
                    _ => false,
                }
            })
            .count();
        if lod_degenerate > 0 {
            warnings.push(format!(
                "LOD {lod} contains {lod_degenerate} degenerate triangles"
            ));
        }
        if count > last_triangles {
            warnings.push(format!(
                "LOD {lod} has more triangles than the preceding level"
            ));
        }
        last_triangles = count;
    }

    let recommended_lod_levels = if tri_count >= 50_000 {
        4
    } else if tri_count >= 10_000 {
        3
    } else if tri_count >= 2_000 {
        2
    } else {
        0
    };

    let estimated_ram_bytes = engine_core::asset_registry::AssetRegistry::estimate_mesh_bytes(mesh);

    MeshValidationReport {
        mesh_name: mesh.name.clone(),
        vertex_count: vcount,
        triangle_count: tri_count,
        aabb_min: min_p.to_array(),
        aabb_max: max_p.to_array(),
        extent_meters: extent.to_array(),
        non_finite_vertices: non_finite,
        out_of_bounds_indices: oob_indices,
        degenerate_triangles: degenerate_tris,
        zero_length_normals: zero_normals,
        non_manifold_edges,
        uv_out_of_unit_square: uv_oob,
        invalid_skin_weights,
        invalid_bone_influences,
        degenerate_tangent_frames,
        non_unit_normals,
        tangent_stream_mismatch,
        non_finite_tangents,
        invalid_tangent_handedness,
        non_orthogonal_tangents,
        uv1_stream_mismatch,
        non_finite_uv1,
        morph_target_stream_mismatches,
        non_finite_morph_deltas,
        trailing_indices,
        stale_bounds,
        estimated_ram_bytes,
        recommended_lod_levels,
        warnings,
        errors,
    }
}

pub(crate) fn count_invalid_bone_influences(mesh: &MeshData, bone_count: usize) -> usize {
    mesh.skin_weights
        .iter()
        .chain(&mesh.secondary_skin_weights)
        .flat_map(|skin| skin.joints.into_iter().zip(skin.weights))
        .filter(|&(joint, weight)| weight > 0.0 && usize::from(joint) >= bone_count)
        .count()
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportedAssetValidationReport {
    pub source: String,
    pub meshes: Vec<MeshValidationReport>,
    pub unresolved_material_slots: Vec<String>,
    pub unresolved_texture_dependencies: Vec<String>,
    pub import_warnings: Vec<String>,
    pub skeleton_warnings: Vec<String>,
    #[serde(default)]
    pub skin_bind_pose_warnings: Vec<String>,
    pub animation_warnings: Vec<String>,
    pub animation_errors: Vec<String>,
    pub valid: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkinBindPoseMeasurement {
    pub p95_displacement_m: f32,
    pub max_displacement_m: f32,
    pub tolerance_m: f32,
}

/// Measures how far a bound skinned mesh moves when evaluated at its skeleton's bind pose.
pub fn measure_skin_bind_pose(
    mesh: &MeshData,
    skeleton: &engine_animation::Skeleton,
) -> Option<SkinBindPoseMeasurement> {
    if mesh.skin_weights.is_empty() || mesh.skin_weights.len() != mesh.vertices.len() {
        return None;
    }
    let bind_pose: Vec<_> = skeleton
        .bones
        .iter()
        .map(|bone| bone.local_bind_pose)
        .collect();
    let matrices = skeleton.compute_skin_matrices(&bind_pose);
    let deformed = engine_animation::apply_cpu_skinning_vertices(mesh, &matrices);
    let mut offsets: Vec<f32> = mesh
        .vertices
        .iter()
        .zip(deformed)
        .filter_map(|(source, skinned)| {
            let offset =
                (Vec3::from_array(source.position) - Vec3::from_array(skinned.position)).length();
            offset.is_finite().then_some(offset)
        })
        .collect();
    if offsets.is_empty() {
        return None;
    }
    let max_displacement_m = offsets.iter().copied().fold(0.0, f32::max);
    let p95_index = ((offsets.len() - 1) * 95) / 100;
    offsets.select_nth_unstable_by(p95_index, f32::total_cmp);
    let p95_displacement_m = offsets[p95_index];
    let bounds = mesh.aabb();
    let tolerance_m = ((bounds.max - bounds.min).length() * 0.01).max(0.005);
    Some(SkinBindPoseMeasurement {
        p95_displacement_m,
        max_displacement_m,
        tolerance_m,
    })
}

fn validate_skin_bind_poses(bundle: &crate::ImportedAssetBundle) -> Vec<String> {
    let mut warnings = Vec::new();
    for mesh in &bundle.meshes {
        if mesh.skin_weights.is_empty() || mesh.skin_weights.len() != mesh.vertices.len() {
            continue;
        }
        let Some(skeleton) = bound_mesh_skeleton(bundle, mesh) else {
            warnings.push(format!(
                "Mesh '{}' has skin weights without a resolved mesh-to-skeleton binding",
                mesh.name
            ));
            continue;
        };
        let Some(measurement) = measure_skin_bind_pose(mesh, skeleton) else {
            continue;
        };
        if measurement.p95_displacement_m > measurement.tolerance_m {
            warnings.push(format!(
                "Mesh '{}' bind-pose skinning moves at least 5% of vertices by over tolerance (p95={:.4}m, max={:.4}m, tolerance={:.4}m); verify mesh bind pose, joint palette and inverse bind matrices",
                mesh.name,
                measurement.p95_displacement_m,
                measurement.max_displacement_m,
                measurement.tolerance_m
            ));
        }
    }
    warnings
}

/// Uses explicit associations first, with a fallback for older single-rig bundles.
pub(crate) fn validation_skeleton(
    skeletons: &[engine_animation::Skeleton],
    binding: Option<usize>,
) -> Option<&engine_animation::Skeleton> {
    match binding {
        Some(index) => skeletons.get(index),
        None if skeletons.len() == 1 => skeletons.first(),
        None => None,
    }
}

fn bound_mesh_skeleton<'a>(
    bundle: &'a crate::ImportedAssetBundle,
    mesh: &MeshData,
) -> Option<&'a engine_animation::Skeleton> {
    let binding = bundle.mesh_skeleton_bindings.get(&mesh.name).copied();
    if binding.is_none() && bundle.gltf_diagnostics.is_some() {
        return None;
    }
    validation_skeleton(&bundle.skeletons, binding)
}

/// Audit the source bundle without changing the model or any project content.
pub fn validate_imported_bundle(
    bundle: &crate::ImportedAssetBundle,
    project_root: Option<&Path>,
) -> ImportedAssetValidationReport {
    let meshes: Vec<_> = bundle
        .meshes
        .iter()
        .map(|mesh| {
            let skeleton = bound_mesh_skeleton(bundle, mesh);
            analyze_mesh_with_bone_count(mesh, skeleton.map(|rig| rig.bones.len()))
        })
        .collect();
    let local_materials: std::collections::HashSet<_> =
        bundle.materials.iter().map(|m| m.name.as_str()).collect();
    let unresolved_material_slots: Vec<_> = bundle
        .meshes
        .iter()
        .filter(|mesh| {
            mesh.material_name != "default"
                && !local_materials.contains(mesh.material_name.as_str())
        })
        .map(|mesh| format!("{}: {}", mesh.name, mesh.material_name))
        .collect();
    let mut unresolved_texture_dependencies = Vec::new();
    for material in &bundle.materials {
        for (semantic, path) in [
            ("base color", &material.albedo_texture),
            ("normal", &material.normal_texture),
            ("metallic/roughness", &material.metallic_roughness_texture),
            ("emissive", &material.emissive_texture),
        ] {
            if let Some(path) = path {
                if let Err(error) =
                    crate::texture_path::resolve_material_texture_path(path, project_root)
                {
                    unresolved_texture_dependencies
                        .push(format!("{} ({semantic}): {error}", material.name));
                }
            }
        }
    }
    let skeleton_warnings: Vec<String> = bundle
        .skeletons
        .iter()
        .flat_map(|skeleton| validate_skeleton(skeleton, 256))
        .collect();
    let skin_bind_pose_warnings = validate_skin_bind_poses(bundle);
    let (animation_warnings, animation_errors) = validate_animation_clips(
        &bundle.animations,
        &bundle.skeletons,
        &bundle.animation_skeleton_bindings,
    );
    let animation_binding_resolved = bundle.animations.iter().enumerate().all(|(index, clip)| {
        clip.tracks.is_empty()
            || validation_skeleton(
                &bundle.skeletons,
                bundle.animation_skeleton_bindings.get(index).copied(),
            )
            .is_some()
    });
    let valid =
        (!meshes.is_empty() || !bundle.animations.is_empty() || !bundle.skeletons.is_empty())
            && meshes.iter().all(MeshValidationReport::is_valid)
            && skeleton_warnings.is_empty()
            && skin_bind_pose_warnings.is_empty()
            && animation_errors.is_empty()
            && animation_binding_resolved
            && unresolved_material_slots.is_empty()
            && unresolved_texture_dependencies.is_empty()
            && !bundle
                .warnings
                .iter()
                .any(|message| message.contains("] ERROR: "));
    ImportedAssetValidationReport {
        source: bundle.source_path.clone(),
        meshes,
        unresolved_material_slots,
        unresolved_texture_dependencies,
        import_warnings: bundle.warnings.clone(),
        skeleton_warnings,
        skin_bind_pose_warnings,
        animation_warnings,
        animation_errors,
        valid,
    }
}

/// Checks clip timing and transform data without changing any source keyframes.
pub(crate) fn validate_animation_clips(
    clips: &[engine_animation::AnimationClip],
    skeletons: &[engine_animation::Skeleton],
    bindings: &[usize],
) -> (Vec<String>, Vec<String>) {
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    if bindings.len() > clips.len() {
        errors.push(format!(
            "{} animation skeleton bindings for {} clips",
            bindings.len(),
            clips.len()
        ));
    }

    for (clip_index, clip) in clips.iter().enumerate() {
        let label = if clip.name.is_empty() {
            format!("animation clip {clip_index}")
        } else {
            format!("animation clip '{}'", clip.name)
        };
        let binding = bindings.get(clip_index).copied();
        let bone_count =
            validation_skeleton(skeletons, binding).map(|skeleton| skeleton.bones.len());
        if bone_count.is_none() {
            if let Some(index) = binding {
                errors.push(format!("{label} references missing skeleton {index}"));
            } else if !clip.tracks.is_empty() {
                warnings.push(format!(
                    "{label} bone indices cannot be validated without an explicit clip-to-skeleton binding ({} skeletons)",
                    skeletons.len()
                ));
            }
        }
        if !clip.duration.is_finite() || clip.duration <= 0.0 {
            errors.push(format!("{label} has an invalid duration"));
        }
        if clip.tracks.is_empty() {
            warnings.push(format!("{label} has no bone tracks"));
        }

        let mut track_indices: Vec<_> = clip.tracks.keys().copied().collect();
        track_indices.sort_unstable();
        for bone_index in track_indices {
            let keys = &clip.tracks[&bone_index];
            if let Some(count) = bone_count.filter(|&count| bone_index >= count) {
                errors.push(format!(
                    "{label} track references bone index {bone_index} outside its {count}-bone skeleton"
                ));
            }
            if keys.is_empty() {
                warnings.push(format!("{label} bone track {bone_index} has no keyframes"));
                continue;
            }
            let mut previous_time = None;
            let mut invalid_times = 0;
            let mut unordered_times = 0;
            let mut out_of_range_times = 0;
            let mut invalid_transforms = 0;
            let mut invalid_quaternions = 0;
            for key in keys {
                if !key.time.is_finite() || key.time < 0.0 {
                    invalid_times += 1;
                } else {
                    if previous_time.is_some_and(|previous| key.time <= previous) {
                        unordered_times += 1;
                    }
                    if clip.duration.is_finite() && key.time > clip.duration + 1e-4 {
                        out_of_range_times += 1;
                    }
                    previous_time = Some(key.time);
                }
                let transform = key.transform;
                if !transform.translation.is_finite() || !transform.scale.is_finite() {
                    invalid_transforms += 1;
                }
                let rotation_length = transform.rotation.length_squared();
                if !transform.rotation.is_finite()
                    || !rotation_length.is_finite()
                    || (rotation_length - 1.0).abs() > 0.02
                {
                    invalid_quaternions += 1;
                }
            }
            if invalid_times > 0 {
                errors.push(format!(
                    "{label} bone track {bone_index} has {invalid_times} negative or non-finite key times"
                ));
            }
            if unordered_times > 0 {
                errors.push(format!(
                    "{label} bone track {bone_index} has {unordered_times} duplicate or descending key times"
                ));
            }
            if out_of_range_times > 0 {
                errors.push(format!(
                    "{label} bone track {bone_index} has {out_of_range_times} key times beyond clip duration"
                ));
            }
            if invalid_transforms > 0 {
                errors.push(format!(
                    "{label} bone track {bone_index} has {invalid_transforms} non-finite translation/scale transforms"
                ));
            }
            if invalid_quaternions > 0 {
                errors.push(format!(
                    "{label} bone track {bone_index} has {invalid_quaternions} non-finite or non-normalized quaternions"
                ));
            }
        }

        let invalid_notifies = clip
            .notifies
            .iter()
            .filter(|notify| {
                !notify.time.is_finite()
                    || notify.time < 0.0
                    || !clip.duration.is_finite()
                    || notify.time > clip.duration + 1e-4
            })
            .count();
        if invalid_notifies > 0 {
            errors.push(format!(
                "{label} has {invalid_notifies} notifies outside its duration or at invalid times"
            ));
        }
    }
    (warnings, errors)
}

fn triangle_is_degenerate(
    a: &engine_core::mesh::Vertex,
    b: &engine_core::mesh::Vertex,
    c: &engine_core::mesh::Vertex,
) -> bool {
    // Repeated indices are degenerate even if the vertex positions are invalid.
    if std::ptr::eq(a, b) || std::ptr::eq(b, c) || std::ptr::eq(c, a) {
        return true;
    }
    let [a, b, c] = [a, b, c].map(|v| Vec3::from_array(v.position).as_dvec3());
    if !a.is_finite() || !b.is_finite() || !c.is_finite() {
        return false;
    }
    let ab = b - a;
    let ac = c - a;
    let edge_sq = ab
        .length_squared()
        .max(ac.length_squared())
        .max((c - b).length_squared());
    ab.cross(ac).length_squared() <= edge_sq * edge_sq * 1e-16
}

/// Remove degenerate base triangles without changing vertex streams, LODs, or
/// skinning. Keep the original indices if removal would empty the mesh.
pub fn remove_degenerate_triangles(mesh: &mut MeshData) -> usize {
    if mesh.indices.len() % 3 != 0 {
        return 0;
    }
    let indices: Vec<_> = mesh
        .indices
        .chunks_exact(3)
        .filter(|tri| {
            let get = |index: u32| mesh.vertices.get(index as usize);
            match (get(tri[0]), get(tri[1]), get(tri[2])) {
                (Some(a), Some(b), Some(c)) => !triangle_is_degenerate(a, b, c),
                _ => true,
            }
        })
        .flatten()
        .copied()
        .collect();
    if indices.is_empty() {
        return 0;
    }
    let removed = (mesh.indices.len() - indices.len()) / 3;
    mesh.indices = indices;
    removed
}

/// Summary of repairs applied (or previewed in dry-run mode) by `repair_mesh_with_report`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MeshRepairReport {
    pub dry_run: bool,
    pub sanitized_non_finite_vertices: usize,
    pub removed_oob_triangles: usize,
    pub removed_degenerate_triangles: usize,
    pub recomputed_normals: bool,
}

/// Repairs non-finite vertex attributes, drops out-of-bounds & degenerate triangles, and fixes zero normals.
pub fn repair_mesh_with_report(mesh: &mut MeshData, dry_run: bool) -> MeshRepairReport {
    if dry_run {
        let mut copy = mesh.clone();
        let mut report = repair_mesh_with_report(&mut copy, false);
        report.dry_run = true;
        return report;
    }
    let mut report = MeshRepairReport {
        dry_run,
        ..Default::default()
    };

    let vcount = mesh.vertices.len();
    let mut needs_normals = false;

    for v in &mut mesh.vertices {
        let mut bad = false;
        for c in &mut v.position {
            if !c.is_finite() {
                bad = true;
                *c = 0.0;
            }
        }
        for c in &mut v.normal {
            if !c.is_finite() {
                bad = true;
                *c = 0.0;
            }
        }
        for c in &mut v.uv {
            if !c.is_finite() {
                bad = true;
                *c = 0.0;
            }
        }
        for c in &mut v.color {
            if !c.is_finite() {
                bad = true;
                *c = 1.0;
            }
        }
        if bad {
            report.sanitized_non_finite_vertices += 1;
        }
        if Vec3::from_array(v.normal).length_squared() < 1e-4 {
            needs_normals = true;
        }
    }

    let mut clean_indices = Vec::with_capacity(mesh.indices.len());
    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        if a as usize >= vcount || b as usize >= vcount || c as usize >= vcount {
            report.removed_oob_triangles += 1;
            continue;
        }
        if triangle_is_degenerate(
            &mesh.vertices[a as usize],
            &mesh.vertices[b as usize],
            &mesh.vertices[c as usize],
        ) {
            report.removed_degenerate_triangles += 1;
            continue;
        }
        clean_indices.extend_from_slice(&[a, b, c]);
    }

    mesh.indices = clean_indices;
    if needs_normals {
        mesh.recalculate_normals();
        report.recomputed_normals = true;
    }
    mesh.recalculate_bounds();

    report
}

/// PBR texture semantic classification derived from naming conventions (UE5 / Substance / PolyHaven / Fab).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextureSemantic {
    BaseColor,
    Normal,
    Roughness,
    Metallic,
    AmbientOcclusion,
    PackedOrm,
    HeightDisplacement,
    OpacityAlpha,
    Emissive,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextureClassification {
    pub semantic: TextureSemantic,
    pub is_srgb: bool,
    pub recommended_bcn: &'static str,
}

/// Classifies a texture filename by PBR naming convention and returns recommended color space & BCn target.
pub fn classify_texture_semantic(filename: &str) -> TextureClassification {
    let lower = filename.to_lowercase();
    let semantic = if lower.contains("_orm")
        || lower.contains("_arm")
        || lower.contains("occlusionroughnessmetallic")
    {
        TextureSemantic::PackedOrm
    } else if lower.contains("normal")
        || lower.contains("_nrm")
        || lower.contains("_nor")
        || lower.ends_with("_n.png")
        || lower.ends_with("_n.tga")
    {
        TextureSemantic::Normal
    } else if lower.contains("rough") || lower.contains("_rgh") {
        TextureSemantic::Roughness
    } else if lower.contains("metal") || lower.contains("_met") {
        TextureSemantic::Metallic
    } else if lower.contains("ambient") || lower.contains("_ao") || lower.contains("occlusion") {
        TextureSemantic::AmbientOcclusion
    } else if lower.contains("height") || lower.contains("disp") || lower.contains("bump") {
        TextureSemantic::HeightDisplacement
    } else if lower.contains("opacity") || lower.contains("alpha") || lower.contains("mask") {
        TextureSemantic::OpacityAlpha
    } else if lower.contains("emissive") || lower.contains("glow") {
        TextureSemantic::Emissive
    } else if lower.contains("albedo")
        || lower.contains("basecolor")
        || lower.contains("base_color")
        || lower.contains("diffuse")
        || lower.contains("_col")
        || lower.contains("_bc")
    {
        TextureSemantic::BaseColor
    } else {
        TextureSemantic::Unknown
    };

    let is_srgb = matches!(
        semantic,
        TextureSemantic::BaseColor | TextureSemantic::Emissive
    );
    let recommended_bcn = match semantic {
        TextureSemantic::Normal => "BC5_UNORM",
        TextureSemantic::Roughness
        | TextureSemantic::Metallic
        | TextureSemantic::AmbientOcclusion
        | TextureSemantic::HeightDisplacement => "BC4_UNORM",
        TextureSemantic::OpacityAlpha => "BC3_UNORM",
        TextureSemantic::BaseColor | TextureSemantic::Emissive => "BC1_SRGB",
        TextureSemantic::PackedOrm | TextureSemantic::Unknown => "BC1_UNORM",
    };

    TextureClassification {
        semantic,
        is_srgb,
        recommended_bcn,
    }
}

/// Security policy enforcing hard limits on untrusted asset imports & Content Packs.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AssetSecurityPolicy {
    pub max_file_bytes: u64,
    pub max_uncompressed_bytes: u64,
    pub max_compression_ratio: f64,
    pub max_vertices_per_mesh: usize,
    pub allow_executable_payloads: bool,
}

impl Default for AssetSecurityPolicy {
    fn default() -> Self {
        Self {
            max_file_bytes: 512 * 1024 * 1024,          // 512 MiB
            max_uncompressed_bytes: 1024 * 1024 * 1024, // 1 GiB
            max_compression_ratio: 100.0,               // Reject zip/LZ4 bombs > 100:1
            max_vertices_per_mesh: 5_000_000,
            allow_executable_payloads: false,
        }
    }
}

/// Rejects path traversal (`..`), absolute paths, Windows drive/UNC prefixes, and null bytes.
pub fn validate_safe_relative_path(raw_path: &str) -> Result<String> {
    if raw_path.is_empty() {
        bail!("Security violation: empty asset path");
    }
    if raw_path.contains('\0') {
        bail!("Security violation: null byte in asset path");
    }
    let normalized = raw_path.replace('\\', "/");
    if normalized.starts_with('/') || normalized.starts_with("//") {
        bail!(
            "Security violation: absolute or UNC path rejected: '{}'",
            raw_path
        );
    }
    if normalized.len() >= 2 && normalized.as_bytes()[1] == b':' {
        bail!(
            "Security violation: Windows drive prefix rejected: '{}'",
            raw_path
        );
    }
    for segment in normalized.split('/') {
        if segment == ".." {
            bail!(
                "Security violation: parent directory traversal ('..') rejected: '{}'",
                raw_path
            );
        }
    }
    Ok(normalized)
}

/// Guards against decompression bombs & oversized payloads before allocating memory.
pub fn validate_archive_entry_limits(
    entry_path: &str,
    compressed_bytes: u64,
    uncompressed_bytes: u64,
    policy: &AssetSecurityPolicy,
) -> Result<()> {
    let clean = validate_safe_relative_path(entry_path)?;
    if !policy.allow_executable_payloads {
        let lower = clean.to_lowercase();
        for bad_ext in [
            ".exe", ".dll", ".bat", ".cmd", ".ps1", ".sh", ".so", ".dylib",
        ] {
            if lower.ends_with(bad_ext) {
                bail!(
                    "Security violation: executable payload '{}' blocked in content pack",
                    clean
                );
            }
        }
    }
    if compressed_bytes > policy.max_file_bytes {
        bail!(
            "Security violation: compressed payload '{}' ({} B) exceeds limit ({} B)",
            clean,
            compressed_bytes,
            policy.max_file_bytes
        );
    }
    if uncompressed_bytes > policy.max_uncompressed_bytes {
        bail!(
            "Security violation: uncompressed payload '{}' ({} B) exceeds limit ({} B)",
            clean,
            uncompressed_bytes,
            policy.max_uncompressed_bytes
        );
    }
    if compressed_bytes > 0 {
        let ratio = uncompressed_bytes as f64 / compressed_bytes as f64;
        if ratio > policy.max_compression_ratio {
            bail!(
                "Security violation: decompression bomb detected in '{}' (ratio {:.1}:1 > {:.1}:1)",
                clean,
                ratio,
                policy.max_compression_ratio
            );
        }
    }
    Ok(())
}

/// Reads a file from disk only if its size is within `policy.max_file_bytes`.
pub fn safe_read_bounded_file(path: &Path, policy: &AssetSecurityPolicy) -> Result<Vec<u8>> {
    let meta = std::fs::metadata(path)?;
    if meta.len() > policy.max_file_bytes {
        bail!(
            "Security violation: file '{}' ({} B) exceeds max_file_bytes ({} B)",
            path.display(),
            meta.len(),
            policy.max_file_bytes
        );
    }
    Ok(std::fs::read(path)?)
}

/// Validates a skeletal rig hierarchy (root presence, cycle detection, bone limits) (`§2`).
pub fn validate_skeleton(skel: &engine_animation::Skeleton, max_bones: usize) -> Vec<String> {
    let mut warnings = Vec::new();
    if skel.bones.is_empty() {
        warnings.push(format!("Skeleton '{}' has 0 bones", skel.name));
        return warnings;
    }
    if skel.bones.len() > max_bones {
        warnings.push(format!(
            "Skeleton '{}' has {} bones (exceeds recommended limit of {})",
            skel.name,
            skel.bones.len(),
            max_bones
        ));
    }
    let root_count = skel.bones.iter().filter(|b| b.parent.is_none()).count();
    if root_count == 0 {
        warnings.push(format!(
            "Skeleton '{}' has no root bone (cyclic or detached hierarchy)",
            skel.name
        ));
    }
    if root_count > 1 {
        warnings.push(format!(
            "Skeleton '{}' has {root_count} root bones; verify that the hierarchy is intentional",
            skel.name
        ));
    }
    if !skel
        .root_transform
        .to_cols_array()
        .iter()
        .all(|v| v.is_finite())
    {
        warnings.push(format!(
            "Skeleton '{}' root transform contains NaN or Infinity",
            skel.name
        ));
    }
    let mut names = std::collections::HashSet::new();
    for (idx, b) in skel.bones.iter().enumerate() {
        if b.name.trim().is_empty() {
            warnings.push(format!(
                "Skeleton '{}' bone {idx} has an empty name",
                skel.name
            ));
        } else if !names.insert(b.name.to_lowercase()) {
            warnings.push(format!(
                "Skeleton '{}' contains duplicate bone name '{}' (case-insensitive)",
                skel.name, b.name
            ));
        }
        let transform = b.local_bind_pose;
        if !transform.translation.is_finite()
            || !transform.rotation.is_finite()
            || !transform.scale.is_finite()
        {
            warnings.push(format!(
                "Skeleton '{}' bone '{}' bind pose contains NaN or Infinity",
                skel.name, b.name
            ));
        }
        if transform.scale.is_finite() {
            let scale = transform.scale;
            let absolute_scale = scale.abs();
            if absolute_scale.min_element() <= 1e-6 {
                warnings.push(format!(
                    "Skeleton '{}' bone '{}' has a near-zero bind scale component",
                    skel.name, b.name
                ));
            }
            if scale.min_element() < -1e-6 {
                warnings.push(format!(
                    "Skeleton '{}' bone '{}' has negative bind scale; verify mirrored transforms and winding",
                    skel.name, b.name
                ));
            }
            let max_scale = absolute_scale.max_element();
            if max_scale > 1e-6 && max_scale - absolute_scale.min_element() > max_scale * 0.01 {
                warnings.push(format!(
                    "Skeleton '{}' bone '{}' has non-uniform bind scale; verify runtime skinning and IK assumptions",
                    skel.name, b.name
                ));
            }
        }
        let rotation_len = transform.rotation.length_squared();
        if rotation_len.is_finite() && (rotation_len - 1.0).abs() > 0.02 {
            warnings.push(format!(
                "Skeleton '{}' bone '{}' bind rotation is not normalized",
                skel.name, b.name
            ));
        }
        let inverse_bind = b.inverse_bind_matrix.to_cols_array();
        if !inverse_bind.iter().all(|v| v.is_finite()) {
            warnings.push(format!(
                "Skeleton '{}' bone '{}' inverse bind matrix contains NaN or Infinity",
                skel.name, b.name
            ));
        } else if b.inverse_bind_matrix.determinant().abs() < 1e-10 {
            warnings.push(format!(
                "Skeleton '{}' bone '{}' inverse bind matrix is singular",
                skel.name, b.name
            ));
        }
        if let Some(p) = b.parent {
            if p >= skel.bones.len() || p == idx {
                warnings.push(format!(
                    "Skeleton '{}' bone '{}' has invalid parent index {}",
                    skel.name, b.name, p
                ));
            }
        }
        let mut current = b.parent;
        let mut visited = std::collections::HashSet::new();
        while let Some(parent) = current {
            if parent >= skel.bones.len() {
                break;
            }
            if !visited.insert(parent) || parent == idx {
                warnings.push(format!(
                    "Skeleton '{}' hierarchy cycle reaches bone '{}'",
                    skel.name, b.name
                ));
                break;
            }
            current = skel.bones[parent].parent;
        }
    }
    warnings
}

/// Reusable Import Preset (`§2`) saved/loaded per project or pipeline profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportPreset {
    pub name: String,
    pub coordinate_system: CoordinateSystem,
    pub linear_unit: LinearUnit,
    pub auto_repair_mesh: bool,
    pub generate_lods: bool,
    pub compress_textures: bool,
}

impl Default for ImportPreset {
    fn default() -> Self {
        Self {
            name: "Standard_glTF_Meters_YUp".into(),
            coordinate_system: CoordinateSystem::RightHandedYUp,
            linear_unit: LinearUnit::Meters,
            auto_repair_mesh: true,
            generate_lods: true,
            compress_textures: true,
        }
    }
}

impl ImportPreset {
    pub fn blender_zup_cm() -> Self {
        Self {
            name: "Blender_ZUp_Centimeters".into(),
            coordinate_system: CoordinateSystem::RightHandedZUp,
            linear_unit: LinearUnit::Centimeters,
            auto_repair_mesh: true,
            generate_lods: true,
            compress_textures: true,
        }
    }

    pub fn save_to_file(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn load_from_file(path: &Path) -> Result<Self> {
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_bundle_validator_detects_bind_pose_skinning_offset() {
        use engine_animation::{Bone, BoneTransform, Skeleton};
        use engine_core::mesh::SkinWeight;
        use glam::Mat4;

        let mut mesh = MeshData::cube(1.0);
        let mesh_name = mesh.name.clone();
        mesh.skin_weights = vec![
            SkinWeight {
                joints: [0; 4],
                weights: [1.0, 0.0, 0.0, 0.0],
            };
            mesh.vertices.len()
        ];
        let skeleton = Skeleton {
            name: "offset-rig".into(),
            bones: vec![Bone {
                name: "root".into(),
                parent: None,
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::from_translation(Vec3::new(0.1, 0.0, 0.0)),
            }],
            root_transform: Mat4::IDENTITY,
        };
        let bundle = crate::ImportedAssetBundle {
            source_path: "offset.glb".into(),
            meshes: vec![mesh],
            materials: vec![],
            skeletons: vec![skeleton],
            animations: vec![],
            warnings: vec![],
            gltf_diagnostics: None,
            mesh_skeleton_bindings: std::collections::HashMap::from([(mesh_name, 0)]),
            animation_skeleton_bindings: vec![],
            morph_animations: Default::default(),
            node_instances: vec![],
            punctual_lights: vec![],
        };

        let report = validate_imported_bundle(&bundle, None);
        assert!(!report.valid);
        assert_eq!(report.skin_bind_pose_warnings.len(), 1);
        assert!(report.skin_bind_pose_warnings[0].contains("p95="));
        assert!(report.skin_bind_pose_warnings[0].contains("inverse bind matrices"));
        let mut without_binding = bundle;
        without_binding.mesh_skeleton_bindings.clear();
        let legacy = validate_imported_bundle(&without_binding, None);
        assert!(!legacy.valid);
        assert!(legacy.skin_bind_pose_warnings[0].contains("p95="));
        without_binding.gltf_diagnostics = Some(Default::default());
        let gltf = validate_imported_bundle(&without_binding, None);
        assert!(!gltf.valid);
        assert!(
            gltf.skin_bind_pose_warnings[0].contains("without a resolved mesh-to-skeleton binding")
        );
    }

    #[test]
    fn imported_bundle_validation_checks_skin_palette_and_animation_data_without_mutation() {
        use engine_animation::{
            AnimNotify, AnimationClip, Bone, BoneTransform, Keyframe, Skeleton,
        };
        use engine_core::mesh::SkinWeight;
        use glam::{Mat4, Quat, Vec3};
        use std::collections::HashMap;

        let mut mesh = MeshData::cube(1.0);
        mesh.skin_weights = vec![
            SkinWeight {
                joints: [2, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            };
            mesh.vertices.len()
        ];
        let original_skin_weights = mesh.skin_weights.clone();
        let skeleton = Skeleton {
            name: "one-bone".into(),
            bones: vec![Bone {
                name: "root".into(),
                parent: None,
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            }],
            root_transform: Mat4::IDENTITY,
        };
        let clip = AnimationClip {
            name: "broken-keys".into(),
            duration: 0.25,
            looping: false,
            tracks: HashMap::from([(
                3,
                vec![
                    Keyframe {
                        time: 0.3,
                        transform: BoneTransform {
                            translation: Vec3::splat(f32::NAN),
                            rotation: Quat::from_xyzw(0.0, 0.0, 0.0, 2.0),
                            ..BoneTransform::default()
                        },
                    },
                    Keyframe {
                        time: 0.2,
                        transform: BoneTransform::default(),
                    },
                ],
            )]),
            notifies: vec![AnimNotify {
                time: 0.5,
                hook_name: "late".into(),
                payload: serde_json::Value::Null,
            }],
        };
        let bundle = crate::ImportedAssetBundle {
            source_path: "test.fbx".into(),
            meshes: vec![mesh],
            materials: vec![],
            skeletons: vec![skeleton],
            animations: vec![clip],
            warnings: vec![],
            gltf_diagnostics: None,
            mesh_skeleton_bindings: Default::default(),
            animation_skeleton_bindings: Default::default(),
            morph_animations: Default::default(),
            node_instances: vec![],
            punctual_lights: vec![],
        };

        let report = validate_imported_bundle(&bundle, None);
        assert!(!report.valid);
        assert_eq!(
            report.meshes[0].invalid_bone_influences,
            original_skin_weights.len()
        );
        assert!(report
            .animation_errors
            .iter()
            .any(|error| error.contains("outside its 1-bone skeleton")));
        assert!(report
            .animation_errors
            .iter()
            .any(|error| error.contains("duplicate or descending key times")));
        assert!(report
            .animation_errors
            .iter()
            .any(|error| error.contains("beyond clip duration")));
        assert!(report
            .animation_errors
            .iter()
            .any(|error| error.contains("non-finite translation/scale")));
        assert!(report
            .animation_errors
            .iter()
            .any(|error| error.contains("non-normalized quaternions")));
        assert!(report
            .animation_errors
            .iter()
            .any(|error| error.contains("notifies outside")));
        assert_eq!(
            bundle.meshes[0]
                .skin_weights
                .iter()
                .map(|skin| (skin.joints, skin.weights))
                .collect::<Vec<_>>(),
            original_skin_weights
                .iter()
                .map(|skin| (skin.joints, skin.weights))
                .collect::<Vec<_>>()
        );
        assert_eq!(bundle.animations[0].tracks[&3][0].time, 0.3);
    }

    #[test]
    fn imported_animation_only_bundle_can_validate_successfully() {
        use engine_animation::{AnimationClip, Bone, BoneTransform, Keyframe, Skeleton};
        use glam::{Mat4, Vec3};
        use std::collections::HashMap;

        let rig = Skeleton {
            name: "rig".into(),
            bones: vec![Bone {
                name: "root".into(),
                parent: None,
                local_bind_pose: BoneTransform::default(),
                inverse_bind_matrix: Mat4::IDENTITY,
            }],
            root_transform: Mat4::IDENTITY,
        };
        let bundle = crate::ImportedAssetBundle {
            source_path: "walk.fbx".into(),
            meshes: vec![],
            materials: vec![],
            skeletons: vec![rig.clone()],
            animations: vec![AnimationClip {
                name: "walk".into(),
                duration: 1.0,
                looping: true,
                tracks: HashMap::from([(
                    0,
                    vec![Keyframe {
                        time: 0.0,
                        transform: BoneTransform {
                            translation: Vec3::ZERO,
                            ..BoneTransform::default()
                        },
                    }],
                )]),
                notifies: vec![],
            }],
            warnings: vec![],
            gltf_diagnostics: None,
            mesh_skeleton_bindings: Default::default(),
            animation_skeleton_bindings: Default::default(),
            morph_animations: Default::default(),
            node_instances: vec![],
            punctual_lights: vec![],
        };

        let report = validate_imported_bundle(&bundle, None);
        assert!(report.valid, "{:?}", report.animation_errors);
        assert!(report.animation_errors.is_empty());

        let mut ambiguous_bundle = bundle;
        ambiguous_bundle.skeletons.push(rig);
        let ambiguous_report = validate_imported_bundle(&ambiguous_bundle, None);
        assert!(!ambiguous_report.valid);
        assert!(ambiguous_report
            .animation_warnings
            .iter()
            .any(|warning| warning.contains("explicit clip-to-skeleton binding")));

        let extended_rig = &mut ambiguous_bundle.skeletons[1];
        extended_rig.bones.push(Bone {
            name: "child".into(),
            parent: Some(0),
            ..extended_rig.bones[0].clone()
        });
        let clip = &mut ambiguous_bundle.animations[0];
        let keys = clip.tracks.remove(&0).unwrap();
        clip.tracks.insert(1, keys);
        let mut mesh = MeshData::cube(1.0);
        mesh.skin_weights = vec![
            engine_core::mesh::SkinWeight {
                joints: [1, 0, 0, 0],
                weights: [1.0, 0.0, 0.0, 0.0],
            };
            mesh.vertices.len()
        ];
        ambiguous_bundle
            .mesh_skeleton_bindings
            .insert(mesh.name.clone(), 1);
        ambiguous_bundle.meshes.push(mesh);
        ambiguous_bundle.animation_skeleton_bindings = vec![1];

        let bound_report = validate_imported_bundle(&ambiguous_bundle, None);
        assert!(bound_report.valid);
        assert!(bound_report.animation_warnings.is_empty());
        assert_eq!(bound_report.meshes[0].invalid_bone_influences, 0);

        let mesh_name = &ambiguous_bundle.meshes[0].name;
        ambiguous_bundle
            .mesh_skeleton_bindings
            .insert(mesh_name.clone(), 0);
        ambiguous_bundle.animation_skeleton_bindings[0] = 0;
        let wrong_rig = validate_imported_bundle(&ambiguous_bundle, None);
        assert!(!wrong_rig.valid);
        assert!(wrong_rig.meshes[0].invalid_bone_influences > 0);
        assert!(wrong_rig.animation_errors[0].contains("outside its 1-bone skeleton"));

        // An explicitly invalid association must never use the legacy single-rig fallback.
        ambiguous_bundle.skeletons.truncate(1);
        ambiguous_bundle.animation_skeleton_bindings[0] = 10;
        let missing_rig = validate_imported_bundle(&ambiguous_bundle, None);
        assert!(!missing_rig.valid);
        assert!(missing_rig.animation_errors[0].contains("references missing skeleton 10"));
    }

    #[test]
    fn skeleton_validation_reports_cycles_duplicate_names_and_non_finite_bind_data() {
        use engine_animation::{Bone, BoneTransform, Skeleton};
        use glam::{Mat4, Quat, Vec3};

        let bone = |name: &str, parent| Bone {
            name: name.into(),
            parent,
            local_bind_pose: BoneTransform {
                translation: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
            inverse_bind_matrix: Mat4::IDENTITY,
        };
        let mut skeleton = Skeleton {
            name: "broken-rig".into(),
            bones: vec![bone("Root", Some(1)), bone("root", Some(0))],
            root_transform: Mat4::IDENTITY,
        };
        skeleton.bones[1].inverse_bind_matrix.x_axis.x = f32::NAN;
        skeleton.bones[0].local_bind_pose.scale = Vec3::new(-1.0, 1.0, 1.0);
        skeleton.bones[1].local_bind_pose.scale = Vec3::new(1.0, 0.5, 1.0);

        let warnings = validate_skeleton(&skeleton, 256);
        assert!(warnings.iter().any(|w| w.contains("duplicate bone name")));
        assert!(warnings.iter().any(|w| w.contains("hierarchy cycle")));
        assert!(warnings
            .iter()
            .any(|w| w.contains("inverse bind matrix contains NaN")));
        assert!(warnings.iter().any(|w| w.contains("no root bone")));
        assert!(warnings.iter().any(|w| w.contains("negative bind scale")));
        assert!(warnings
            .iter()
            .any(|w| w.contains("non-uniform bind scale")));
    }

    #[test]
    fn test_coordinate_normalization_blender_zup_cm_to_rh_yup_m() {
        let mut mesh = MeshData::cube(100.0); // 100cm = 1m
        normalize_mesh_coordinates(
            &mut mesh,
            CoordinateSystem::RightHandedZUp,
            LinearUnit::Centimeters,
        );
        let report = analyze_mesh(&mesh);
        assert!(report.is_valid());
        assert!((report.extent_meters[0] - 1.0).abs() < 1e-3);
        assert!((report.extent_meters[1] - 1.0).abs() < 1e-3);
        assert!((report.extent_meters[2] - 1.0).abs() < 1e-3);
    }

    #[test]
    fn test_mesh_analyzer_and_auto_repair_fixes_corrupt_geometry() {
        let mut mesh = MeshData::cube(1.0);
        // Inject NaN vertex, zero normal, degenerate triangle, and out-of-bounds index
        mesh.vertices[0].position[0] = f32::NAN;
        mesh.vertices[1].normal = [0.0, 0.0, 0.0];
        mesh.indices.extend_from_slice(&[0, 0, 1]); // degenerate
        mesh.indices.extend_from_slice(&[0, 1, 9999]); // OOB

        let before = analyze_mesh(&mesh);
        assert!(!before.is_valid());
        assert_eq!(before.non_finite_vertices, 1);
        assert_eq!(before.out_of_bounds_indices, 1);
        assert!(before.degenerate_triangles >= 1);

        let dry = repair_mesh_with_report(&mut mesh, true);
        assert!(dry.dry_run);
        assert_eq!(dry.removed_oob_triangles, 1);
        assert_eq!(
            analyze_mesh(&mesh).out_of_bounds_indices,
            1,
            "dry-run must not mutate"
        );

        let applied = repair_mesh_with_report(&mut mesh, false);
        assert_eq!(applied.sanitized_non_finite_vertices, 1);
        assert_eq!(applied.removed_oob_triangles, 1);
        assert!(applied.recomputed_normals);

        let after = analyze_mesh(&mesh);
        assert!(
            after.is_valid(),
            "Repaired mesh must pass validation: {:?}",
            after.errors
        );
    }

    #[test]
    fn mesh_validation_reports_lod_skin_bounds_and_uv_issues_without_rewriting_streams() {
        use engine_core::mesh::{SkinWeight, Vertex};
        let vertex = |position| Vertex {
            position,
            normal: [0.0, 0.0, 2.0],
            uv: [0.0, 0.0],
            color: [1.0; 4],
        };
        let mut mesh = MeshData::new(
            "tiny",
            vec![
                vertex([0.0; 3]),
                vertex([1e-5, 0.0, 0.0]),
                vertex([0.0, 1e-5, 0.0]),
            ],
            vec![0, 1, 2, 0, 0, 1],
        );
        // Make the old bounds observably stale without making the triangle degenerate.
        mesh.vertices[1].position[0] = 1e-4;
        mesh.skin_weights = vec![SkinWeight {
            joints: [4, 500, 0, 0],
            weights: [0.5, 0.0, 0.0, 0.0],
        }];
        mesh.lod_meshes = vec![(5.0, vec![0, 1, 7]), (3.0, vec![0, 1])];
        let report = analyze_mesh_with_bone_count(&mesh, Some(4));
        assert_eq!(report.degenerate_triangles, 1);
        assert_eq!(report.degenerate_tangent_frames, 1);
        assert_eq!(report.invalid_skin_weights, 1);
        assert_eq!(report.invalid_bone_influences, 1);
        assert_eq!(report.non_unit_normals, 3);
        assert!(report.stale_bounds);
        assert!(report
            .errors
            .iter()
            .any(|message| message.starts_with("LOD 1 references")));
        assert!(report
            .errors
            .iter()
            .any(|message| message.starts_with("LOD 2 must")));
        let lods = mesh.lod_meshes.clone();
        assert_eq!(remove_degenerate_triangles(&mut mesh), 1);
        assert_eq!(mesh.indices, [0, 1, 2]);
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.lod_meshes, lods);
        assert_eq!(mesh.skin_weights.len(), 1);
    }

    #[test]
    fn mesh_validation_reports_tangent_uv1_and_morph_stream_corruption() {
        use engine_core::mesh::MorphTargetDelta;

        let mut mesh = MeshData::cube(1.0);
        mesh.compute_mikkt_tangents();
        assert_eq!(mesh.tangents.len(), mesh.vertices.len());
        mesh.tangents.pop();
        mesh.tangents[0][0] = f32::NAN;
        mesh.tangents[1][3] = 0.25;
        mesh.tangents[2] = [0.0; 4];
        mesh.uv1 = vec![[f32::NAN, 0.0]];
        mesh.morph_targets.push(MorphTargetDelta {
            name: "broken".into(),
            position_deltas: vec![[0.0, f32::INFINITY, 0.0]],
            normal_deltas: Vec::new(),
            tangent_deltas: Vec::new(),
        });

        let report = analyze_mesh(&mesh);
        assert!(report.tangent_stream_mismatch);
        assert_eq!(report.non_finite_tangents, 1);
        assert!(report.invalid_tangent_handedness >= 1);
        assert!(report.non_orthogonal_tangents >= 1);
        assert!(report.uv1_stream_mismatch);
        assert_eq!(report.non_finite_uv1, 1);
        assert_eq!(report.morph_target_stream_mismatches, 1);
        assert_eq!(report.non_finite_morph_deltas, 1);
        assert!(!report.is_valid());
    }

    #[test]
    fn test_texture_pbr_classifier() {
        let bc = classify_texture_semantic("BrickWall_BaseColor_4K.png");
        assert_eq!(bc.semantic, TextureSemantic::BaseColor);
        assert!(bc.is_srgb);

        let nrm = classify_texture_semantic("BrickWall_Normal_DX.tga");
        assert_eq!(nrm.semantic, TextureSemantic::Normal);
        assert!(!nrm.is_srgb);
        assert_eq!(nrm.recommended_bcn, "BC5_UNORM");

        let orm = classify_texture_semantic("Crate_ORM.png");
        assert_eq!(orm.semantic, TextureSemantic::PackedOrm);
        assert!(!orm.is_srgb);
    }

    #[test]
    fn test_security_guards_reject_traversal_bombs_and_executables() {
        let policy = AssetSecurityPolicy::default();
        assert!(validate_safe_relative_path("../../Windows/System32/cmd.exe").is_err());
        assert!(validate_safe_relative_path("/etc/passwd").is_err());
        assert!(validate_safe_relative_path("C:\\evil\\file.glb").is_err());
        assert!(validate_safe_relative_path("textures/wood_albedo.png").is_ok());

        // Decompression bomb: 1 KB compressed -> 200 MB uncompressed (200,000:1)
        assert!(validate_archive_entry_limits(
            "meshes/bomb.emesh",
            1024,
            200 * 1024 * 1024,
            &policy
        )
        .is_err());
        // Executable payload inside Content Pack
        assert!(
            validate_archive_entry_limits("scripts/installer.exe", 1024, 2048, &policy).is_err()
        );
        // Clean asset
        assert!(
            validate_archive_entry_limits("meshes/chair.emesh", 64_000, 128_000, &policy).is_ok()
        );
    }

    #[test]
    fn test_degenerate_empty_mesh_detection() {
        let mut empty = MeshData::cube(1.0);
        empty.indices.clear();
        assert!(!analyze_mesh(&empty).is_valid());
    }
}
