use engine_animation::{player_skin, skinning};
use engine_assets::{fbx_binary_anim, import_gltf, player_clips};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let content = PathBuf::from(args.next().expect("Content directory"));
    let bundle = import_gltf(&content.join(args.next().expect("relative model path")))?;
    let rig = &bundle.skeletons[0];
    let mesh = bundle
        .meshes
        .iter()
        .find(|m| !m.skin_weights.is_empty())
        .unwrap();
    let mut repaired = mesh.clone();
    skinning::repair_humanoid_torso_shoulder_weights(&mut repaired, rig);
    let mut smooth = mesh.clone();
    player_skin::smooth_weights(&mut smooth, 2);
    let mut more = mesh.clone();
    player_skin::smooth_weights(&mut more, 5);
    let mut isolated = mesh.clone();
    let count = player_skin::separate_hands_from_legs(&mut isolated, rig);
    eprintln!("isolated {count} vertices");
    player_skin::smooth_weights(&mut isolated, 5);
    // Use the same authored palm vertices in each variant. With other joints
    // fixed, translating a thigh by a metre moves a vertex by its thigh weight.
    for side in ["Left", "Right"] {
        let (Some(hand), Some(thigh)) = (
            rig.find_socket_bone(&format!("{side}Hand")),
            rig.find_socket_bone(&format!("{side}UpLeg")),
        ) else {
            continue;
        };
        for (label, variant) in [("source", mesh), ("smooth", &more), ("isolated", &isolated)] {
            let mut peak = 0f32;
            let mut affected = 0;
            for (original, current) in mesh.skin_weights.iter().zip(&variant.skin_weights) {
                let strongest = (0..4)
                    .max_by(|&a, &b| original.weights[a].total_cmp(&original.weights[b]))
                    .unwrap();
                if original.joints[strongest] as usize != hand {
                    continue;
                }
                let influence: f32 = current
                    .joints
                    .iter()
                    .zip(&current.weights)
                    .filter(|(j, _)| **j as usize == thigh)
                    .map(|(_, w)| *w)
                    .sum();
                peak = peak.max(influence);
                affected += usize::from(influence > 0.001);
            }
            eprintln!("{side} palm {label}: {affected} vertices above 0.1%, peak thigh influence {peak:.5}");
        }
    }
    let mut clips = bundle.animations;
    for (tag, rel) in player_clips::selected(&content).map_err(anyhow::Error::msg)? {
        let path = player_clips::resolve_clip_source(&content, &rel).map_err(anyhow::Error::msg)?;
        let (_, clip, _) =
            fbx_binary_anim::import_binary_fbx_animation(&path, Some(&tag), Some(rig))?;
        clips.push(clip);
    }
    let mut pose = Vec::new();
    let mut out = mesh.vertices.clone();
    let mut limiter = player_skin::StrainLimiter::new(&more);
    println!("clip,linear_repaired,smooth2,smooth5,limited,isolated");
    let mut timings = Vec::new();
    for clip in clips {
        let mut totals = [0; 5];
        for i in 0..8 {
            clip.sample_pose_into(i as f32 * clip.duration / 8., rig, &mut pose);
            for (method, total) in totals.iter_mut().enumerate() {
                if method > 0 {
                    player_skin::preserve_limb_lengths(rig, &mut pose);
                }
                let matrices = rig.compute_skin_matrices(&pose);
                match method {
                    0 => engine_animation::skin_vertices_into(&repaired, &matrices, &mut out),
                    1 => engine_animation::skin_vertices_into(&smooth, &matrices, &mut out),
                    2 => engine_animation::skin_vertices_into(&more, &matrices, &mut out),
                    _ => {
                        engine_animation::skin_vertices_into(
                            if method == 3 { &more } else { &isolated },
                            &matrices,
                            &mut out,
                        );
                        let start = std::time::Instant::now();
                        limiter.apply(&mut out);
                        if method == 4 {
                            timings.push(start.elapsed().as_secs_f64() * 1000.);
                        }
                    }
                }
                assert!(out.iter().all(|v| v.position.iter().all(|x| x.is_finite())));
                *total += skinning::inspect_mesh_deformation(mesh, &out).extreme_stretched_edges;
            }
        }
        println!(
            "{},{},{},{},{},{}",
            clip.name, totals[0], totals[1], totals[2], totals[3], totals[4]
        );
    }
    timings.sort_by(f64::total_cmp);
    if !timings.is_empty() {
        eprintln!(
            "strain pass ({} poses) median {:.3} ms, p95 {:.3} ms",
            timings.len(),
            timings[timings.len() / 2],
            timings[timings.len() * 95 / 100]
        );
    }
    Ok(())
}
