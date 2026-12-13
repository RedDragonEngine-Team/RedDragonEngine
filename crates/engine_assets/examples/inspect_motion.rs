//! Compare model-space hip trajectories before and after the canonical FBX import.
use anyhow::{ensure, Context, Result};
use engine_animation::retarget::{
    classify_semantic_joint, retarget_clip, RetargetProfile, SemanticJoint,
};
use engine_assets::{
    fbx_binary_anim::import_binary_fbx_animation, import_gltf, interchange::measure_skin_bind_pose,
};
use serde_json::json;
use std::path::PathBuf;

fn strain(
    skeleton: &engine_animation::Skeleton,
    clip: &engine_animation::AnimationClip,
    meshes: &[engine_core::mesh::MeshData],
) -> Result<serde_json::Value> {
    use engine_animation::skinning::{
        apply_dual_quaternion_skinning_vertices, inspect_mesh_deformation,
    };
    let mut peaks = [0usize; 2];
    let mut worst_time = [0f32; 2];
    let mut pose = vec![];
    let mut linear = vec![];
    for frame in 0..=24 {
        let t = clip.duration * frame as f32 / 24.0;
        clip.sample_pose_into(t, skeleton, &mut pose);
        let matrices = skeleton.compute_skin_matrices(&pose);
        ensure!(matrices.iter().all(|m| m.is_finite()));
        let mut counts = [0usize; 2];
        for mesh in meshes.iter().filter(|m| !m.skin_weights.is_empty()) {
            linear.resize_with(mesh.vertices.len(), || mesh.vertices[0]);
            engine_animation::skin_vertices_into(mesh, &matrices, &mut linear);
            let dual = apply_dual_quaternion_skinning_vertices(mesh, &matrices);
            for (method, vertices) in [&linear, &dual].into_iter().enumerate() {
                ensure!(vertices.len() == mesh.vertices.len());
                ensure!(vertices
                    .iter()
                    .all(|v| v.position.iter().all(|x| x.is_finite())));
                counts[method] += inspect_mesh_deformation(mesh, vertices).extreme_stretched_edges;
            }
        }
        for i in 0..2 {
            if counts[i] > peaks[i] {
                peaks[i] = counts[i];
                worst_time[i] = t;
            }
        }
    }
    Ok(json!({"samples":25,"peak_edges_lbs_dqs":peaks,"peak_time_s_lbs_dqs":worst_time}))
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let config = args.next().context("expected motion audit manifest")?;
    let output = args.next().context("expected output JSON")?;
    let base = config.parent().unwrap();
    #[derive(serde::Deserialize)]
    struct Matrix {
        models: Vec<PathBuf>,
        clips: Vec<PathBuf>,
    }
    let matrix: Matrix = serde_json::from_slice(&std::fs::read(&config)?)?;
    ensure!(!matrix.models.is_empty() && !matrix.clips.is_empty());
    let mut rows = vec![];
    for model in matrix.models {
        let mut bundle = import_gltf(&base.join(&model))?;
        let dst = bundle.skeletons.first().context("missing skin")?;
        let bind = dst.compute_global_bone_matrices(
            &dst.bones
                .iter()
                .map(|b| b.local_bind_pose)
                .collect::<Vec<_>>(),
        );
        let errors: Vec<_> = bundle
            .meshes
            .iter()
            .filter_map(|m| measure_skin_bind_pose(m, dst))
            .map(|m| m.max_displacement_m)
            .collect();
        ensure!(!errors.is_empty());
        let passes = std::env::var("RDE_AUDIT_SMOOTH_PASSES")
            .unwrap_or_else(|_| "0".into())
            .parse::<u8>()?;
        for mesh in &mut bundle.meshes {
            engine_animation::player_skin::separate_hands_from_legs(mesh, dst);
            engine_animation::player_skin::smooth_weights(mesh, passes);
        }
        for native in &bundle.animations {
            rows.push(
                json!({"model":model,"native":native.name,"smooth_passes":passes,
                "strain":strain(dst,native,&bundle.meshes)?}),
            );
        }
        for path in &matrix.clips {
            let (src, clip, _) = import_binary_fbx_animation(&base.join(path), None, None)?;
            let profile = RetargetProfile::build_auto(&src, dst);
            let hip = src
                .bones
                .iter()
                .position(|b| classify_semantic_joint(&b.name) == Some(SemanticJoint::Hips))
                .context("missing hips")?;
            let target = *profile.bone_map.get(&hip).context("unmapped hips")?;
            let origin = src.compute_global_bone_matrices(
                &src.bones
                    .iter()
                    .map(|b| b.local_bind_pose)
                    .collect::<Vec<_>>(),
            )[hip]
                .w_axis;
            let motion = retarget_clip(&clip, &src, dst, &profile);
            ensure!(
                motion.tracks.contains_key(&target),
                "missing pelvis track in {path:?}"
            );
            let mut max_error = 0f32;
            let mut span = [f32::INFINITY, f32::NEG_INFINITY];
            let mut pose = vec![];
            for key in &clip.tracks[&hip] {
                clip.sample_pose_into(key.time, &src, &mut pose);
                let expected = (src.compute_global_bone_matrices(&pose)[hip].w_axis - origin)
                    * profile.root_height_scale;
                motion.sample_pose_into(key.time, dst, &mut pose);
                let globals = dst.compute_global_bone_matrices(&pose);
                ensure!(
                    globals.iter().all(|m| m.is_finite()),
                    "invalid pose {model:?} {path:?}"
                );
                let actual = globals[target].w_axis - bind[target].w_axis;
                max_error = max_error.max((actual - expected).length());
                span[0] = span[0].min(actual.y);
                span[1] = span[1].max(actual.y);
            }
            ensure!(!clip.tracks[&hip].is_empty());
            rows.push(json!({"model":model,"clip":path,"keys":clip.tracks[&hip].len(),"smooth_passes":passes,
                "strain":strain(dst,&motion,&bundle.meshes)?,
                "bind_max_m": errors,"hip_parent":dst.bones[target].parent.map(|i|&dst.bones[i].name),
                "hip_error_m":max_error,"hip_range_y_m":span[1]-span[0],"tracks":motion.tracks.len()}));
        }
    }
    std::fs::write(output, serde_json::to_vec_pretty(&rows)?)?;
    Ok(())
}
