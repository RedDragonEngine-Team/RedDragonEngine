//! Repeatable Release-mode Animation Scalability Benchmark Suite (`engine-cli bench-anim`).
//! Executes Test L (1, 10, 50, 100, 500, 1,000 animated characters: Pose Eval + LBS vs DQS + IK + Motion Matching).

use anyhow::Result;
use engine_animation::ik_blend::{solve_fabrik, solve_two_bone_ik};
use engine_animation::motion_ai::{generate_clip_from_prompt, MotionDatabase, MotionFeature};
use engine_animation::skinning::apply_dual_quaternion_skinning_vertices;
use engine_animation::{apply_cpu_skinning_vertices, Bone, BoneTransform, Skeleton};
use engine_core::mesh::{MeshData, SkinWeight};
use glam::{Mat4, Quat, Vec3};
use serde_json::json;
use std::time::Instant;

fn bench_skeleton_24_bones() -> Skeleton {
    let mut bones = Vec::with_capacity(24);
    for i in 0..24 {
        bones.push(Bone {
            name: if i == 0 {
                "Hips".into()
            } else {
                format!("Bone_{}", i)
            },
            parent: if i == 0 { None } else { Some((i - 1) / 2) },
            local_bind_pose: BoneTransform {
                translation: Vec3::new(0.0, 0.15, 0.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::ONE,
            },
            inverse_bind_matrix: Mat4::IDENTITY,
        });
    }
    Skeleton {
        name: "BenchHumanoid24".into(),
        bones,
        root_transform: Mat4::IDENTITY,
    }
}

pub fn run_animation_benchmarks() -> Result<()> {
    let mut report = serde_json::Map::new();
    let skel = bench_skeleton_24_bones();
    let clip = generate_clip_from_prompt(&skel, "run forward", 1.5, 30.0);
    let mut mesh = MeshData::sphere(0.5, 12, 16); // ~200 verts per character LOD
    mesh.skin_weights = vec![
        SkinWeight {
            joints: [0, 1, 2, 3],
            weights: [0.4, 0.3, 0.2, 0.1]
        };
        mesh.vertices.len()
    ];

    // Test L: 1, 10, 50, 100, 500, 1_000 characters
    let mut scaling = Vec::new();
    for &chars in &[1usize, 10, 50, 100, 500, 1_000] {
        let t_pose = Instant::now();
        let mut last_mats = Vec::new();
        for c in 0..chars {
            let phase = (c as f32 * 0.037) % 1.0;
            let poses = engine_animation::sample_clip_normalized(Some(&clip), phase, &skel);
            last_mats = skel.compute_skin_matrices(&poses);
        }
        let pose_eval_ms = t_pose.elapsed().as_secs_f64() * 1000.0;

        let t_lbs = Instant::now();
        for _ in 0..chars {
            let _ = apply_cpu_skinning_vertices(&mesh, &last_mats);
        }
        let lbs_ms = t_lbs.elapsed().as_secs_f64() * 1000.0;

        let t_dqs = Instant::now();
        for _ in 0..chars {
            let _ = apply_dual_quaternion_skinning_vertices(&mesh, &last_mats);
        }
        let dqs_ms = t_dqs.elapsed().as_secs_f64() * 1000.0;

        let t_ik = Instant::now();
        for _ in 0..chars {
            let _ = solve_two_bone_ik(
                Vec3::Y,
                Vec3::new(0.0, 0.5, 0.0),
                Vec3::ZERO,
                Vec3::new(0.0, 0.2, 0.4),
                Vec3::Z,
            );
        }
        let ik_ms = t_ik.elapsed().as_secs_f64() * 1000.0;

        scaling.push(json!({
            "characters": chars,
            "bones_per_char": skel.bones.len(),
            "pose_eval_ms": pose_eval_ms,
            "cpu_lbs_ms": lbs_ms,
            "cpu_dqs_ms": dqs_ms,
            "two_bone_ik_ms": ik_ms,
        }));
    }
    report.insert("character_scaling_test_l".into(), json!(scaling));

    // FABRIK 1,000 solves + Motion Matching DB (5,000 poses)
    let t_fab = Instant::now();
    let mut max_fab_err_mm = 0.0f32;
    for i in 0..1_000 {
        let mut chain = [
            Vec3::ZERO,
            Vec3::new(0.0, 0.4, 0.0),
            Vec3::new(0.0, 0.8, 0.0),
            Vec3::new(0.0, 1.2, 0.0),
        ];
        let target = Vec3::new((i % 10) as f32 * 0.08, 0.6, 0.4);
        let (_, err) = solve_fabrik(&mut chain, target, 12, 0.0005);
        max_fab_err_mm = max_fab_err_mm.max(err * 1000.0);
    }
    let fabrik_1000_ms = t_fab.elapsed().as_secs_f64() * 1000.0;

    let mut db = MotionDatabase::default();
    for i in 0..5_000 {
        db.features.push(MotionFeature {
            clip_index: i % 10,
            time_s: (i as f32) * 0.033,
            root_vel: Vec3::new((i % 7) as f32, 0.0, (i % 5) as f32),
            future_pos_05s: Vec3::new(0.0, 0.0, (i % 5) as f32 * 0.5),
            left_foot_local: Vec3::ZERO,
            right_foot_local: Vec3::ZERO,
        });
    }
    let t_mm = Instant::now();
    for _ in 0..100 {
        let _ = db.query(
            Vec3::new(1.0, 0.0, 3.0),
            Vec3::new(0.0, 0.0, 1.5),
            Vec3::ZERO,
            Vec3::ZERO,
        );
    }
    let mm_query_avg_us = (t_mm.elapsed().as_secs_f64() * 1_000_000.0) / 100.0;

    report.insert(
        "ik_and_motion_matching".into(),
        json!({
            "fabrik_1000_solves_ms": fabrik_1000_ms,
            "fabrik_max_err_mm": max_fab_err_mm,
            "motion_db_poses": 5_000,
            "motion_match_query_avg_us": mm_query_avg_us,
        }),
    );

    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::Value::Object(report))?
    );
    Ok(())
}
