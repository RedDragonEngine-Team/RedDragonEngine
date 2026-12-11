//! Repeatable Release-Mode Character Controller, Locomotion, IK, Ragdoll & Crowd LOD Benchmark (`engine-cli bench-locomotion`) — Mandate §10, §11.
//!
//! Benchmarks:
//! 1. 24-bone synthetic & real 67-bone Mixamo (`Remy.glb` + `FastRun.glb`) character scaling (`1, 10, 50, 100, 500, 1_000` characters)
//! 2. Quantized `CompressedAnimationClip` RAM ratio and reconstruction accuracy (`<0.25°` max angular error)
//! 3. 4-Tier Animation LOD + Update Rate Optimization (URO) + Core-Bone Reduction + Parallel Crowd Batch Skinning (`evaluate_and_skin_crowd_parallel`)
//! 4. Procedural IK (`FootPlacementIkSolver` + `apply_hand_ik`) & 15-node XPBD `ArticulatedRagdoll` step throughput
//! 5. 600-frame crowd stability simulation (`p50`, `p95`, `p99` frame times in milliseconds)

use anyhow::Result;
use engine_animation::compression::CompressedAnimationClip;
use engine_animation::lod_scheduler::{
    build_core_bone_lod_mask, evaluate_and_skin_crowd_parallel, AnimLodConfig,
    CharacterAnimLodCache, CrowdAnimTaskInput,
};
use engine_animation::motion_ai::generate_clip_from_prompt;
use engine_animation::procedural_ik::{apply_hand_ik, FootGroundContact, FootPlacementIkSolver};
use engine_animation::{apply_cpu_skinning_vertices, AnimationClip, Bone, BoneTransform, Skeleton};
use engine_core::mesh::{MeshData, SkinWeight, Vertex};
use engine_physics::ragdoll::ArticulatedRagdoll;
use glam::{Mat4, Quat, Vec3};
use serde_json::{json, Value};
use std::path::Path;
use std::time::Instant;

fn run_metadata() -> Value {
    json!({
        "build_profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        "os": std::env::consts::OS,
        "architecture": std::env::consts::ARCH,
        "logical_processors_available": std::thread::available_parallelism().map(|n| n.get()).ok(),
        "processor_identifier_env": std::env::var("PROCESSOR_IDENTIFIER").ok(),
        "rayon_num_threads_override": std::env::var("RAYON_NUM_THREADS").ok(),
        "unix_time_seconds": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).ok(),
    })
}

fn synthetic_24_bone_skeleton() -> Skeleton {
    let mut bones = Vec::with_capacity(24);
    for i in 0..24 {
        bones.push(Bone {
            name: if i == 0 {
                "Hips".into()
            } else {
                format!("Bone_{i}")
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

fn load_real_67_bone_or_fallback() -> (Skeleton, AnimationClip, &'static str) {
    let remy_dir = Path::new("assets/characters/remy");
    let glb = remy_dir.join("Remy.glb");
    if glb.exists() {
        if let Ok(bundle) = engine_assets::import_gltf(&glb) {
            if let Some(skel) = bundle.skeletons.into_iter().next() {
                let run_p = remy_dir.join("FastRun.glb");
                if run_p.exists() {
                    if let Ok(clips) =
                        engine_assets::import_gltf_animations_for_skeleton(&run_p, &skel)
                    {
                        if let Some(c) = clips.into_iter().next() {
                            return (skel, c, "Remy.glb + FastRun.glb assets");
                        }
                    }
                }
                let fallback_clip = generate_clip_from_prompt(&skel, "run forward", 1.2, 30.0);
                return (
                    skel,
                    fallback_clip,
                    "Remy.glb asset + procedural run clip fallback",
                );
            }
        }
    }
    let skel = synthetic_24_bone_skeleton();
    let clip = generate_clip_from_prompt(&skel, "run forward", 1.5, 30.0);
    (
        skel,
        clip,
        "synthetic 24-bone fallback; Remy assets unavailable",
    )
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

pub fn run_locomotion_benchmarks(out_path: Option<&Path>) -> Result<Value> {
    // 1. Direct comparison against baseline 24-bone 1,000-character test (`bench-anim` parity)
    let skel24 = synthetic_24_bone_skeleton();
    let clip24 = generate_clip_from_prompt(&skel24, "run forward", 1.5, 30.0);
    let mut mesh_lod0 = MeshData::sphere(0.5, 12, 16);
    mesh_lod0.skin_weights = vec![
        SkinWeight {
            joints: [0, 1, 2, 3],
            weights: [0.4, 0.3, 0.2, 0.1]
        };
        mesh_lod0.vertices.len()
    ];

    let mut poses_scratch = Vec::with_capacity(24);
    let t_pose24 = Instant::now();
    let mut mats24 = Vec::new();
    for c in 0..1_000usize {
        let t = ((c as f32 * 0.037) % 1.0) * clip24.duration;
        clip24.sample_pose_into(t, &skel24, &mut poses_scratch);
        mats24 = skel24.compute_skin_matrices(&poses_scratch);
    }
    let pose_eval_1000_24bone_ms = t_pose24.elapsed().as_secs_f64() * 1000.0;

    let t_lbs24 = Instant::now();
    for _ in 0..1_000usize {
        let _ = apply_cpu_skinning_vertices(&mesh_lod0, &mats24);
    }
    let adaptive_lbs_1000_ms = t_lbs24.elapsed().as_secs_f64() * 1000.0;

    // 2. Real 67-bone Mixamo Skeleton (`Remy.glb`) Compression, Core-Bone Mask & 1,000-Crowd Parallel LOD/URO
    let (skel67, clip67, skel67_source) = load_real_67_bone_or_fallback();
    let compressed67 = CompressedAnimationClip::from_clip(&clip67, 0.0008, 0.12);
    let comp_stats = compressed67.measure_stats(&clip67);
    let core_mask = build_core_bone_lod_mask(&skel67);
    let core_bone_count = core_mask.iter().filter(|&&b| b).count();

    let mut mesh_lod1 = MeshData::sphere(0.5, 8, 12);
    mesh_lod1.skin_weights = vec![
        SkinWeight {
            joints: [0, 1, 2, 3],
            weights: [0.4, 0.3, 0.2, 0.1]
        };
        mesh_lod1.vertices.len()
    ];
    let mut mesh_lod2 = MeshData::sphere(0.5, 6, 8);
    mesh_lod2.skin_weights = vec![
        SkinWeight {
            joints: [0, 1, 2, 3],
            weights: [0.5, 0.3, 0.2, 0.0]
        };
        mesh_lod2.vertices.len()
    ];

    let lod_cfg = AnimLodConfig::default();
    let mut crowd_scaling = Vec::new();
    for &crowd_n in &[1usize, 10, 50, 100, 500, 1_000] {
        let mut caches: Vec<CharacterAnimLodCache> = (0..crowd_n)
            .map(|i| CharacterAnimLodCache::new(&skel67, i as u32))
            .collect();
        let mut out_verts: Vec<Vec<Vertex>> = (0..crowd_n)
            .map(|_| Vec::with_capacity(mesh_lod0.vertices.len()))
            .collect();
        let inputs: Vec<CrowdAnimTaskInput> = (0..crowd_n)
            .map(|i| {
                // Realistic urban crowd distribution: 10% near (<14m), 25% mid (14..30m), 35% far (30..65m), 30% culled/behind
                let bucket = i % 20;
                let (dist, frustum) = if i == 0 {
                    (3.0, true)
                } else if bucket < 2 {
                    (8.0 + (bucket as f32) * 2.0, true)
                } else if bucket < 7 {
                    (16.0 + (bucket as f32) * 1.8, true)
                } else if bucket < 14 {
                    (34.0 + (bucket as f32) * 2.0, true)
                } else {
                    (78.0, bucket % 2 == 0)
                };
                CrowdAnimTaskInput {
                    distance_m: dist,
                    in_frustum: frustum,
                    is_hero: i == 0,
                    anim_time_s: (i as f32 * 0.041) % clip67.duration.max(0.1),
                }
            })
            .collect();

        // Warmup 1 frame so staggered URO caches settle into steady-state stride
        let lod_meshes = [&mesh_lod0, &mesh_lod1, &mesh_lod2];
        let _ = evaluate_and_skin_crowd_parallel(
            &skel67,
            &compressed67,
            &core_mask,
            &lod_cfg,
            &lod_meshes,
            &inputs,
            &mut caches,
            &mut out_verts,
            1.0 / 60.0,
        );

        // Measure a small steady-state window rather than allowing one scheduler/OS
        // interruption to dominate each crowd-size result.
        let mut crowd_frame_times_ms = Vec::with_capacity(15);
        let mut stats = None;
        for _ in 0..15 {
            let t_crowd = Instant::now();
            stats = Some(evaluate_and_skin_crowd_parallel(
                &skel67,
                &compressed67,
                &core_mask,
                &lod_cfg,
                &lod_meshes,
                &inputs,
                &mut caches,
                &mut out_verts,
                1.0 / 60.0,
            ));
            crowd_frame_times_ms.push(t_crowd.elapsed().as_secs_f64() * 1000.0);
        }
        crowd_frame_times_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let stats = stats.expect("at least one crowd sample");
        let total_ms = percentile(&crowd_frame_times_ms, 0.50);
        crowd_scaling.push(json!({
            "characters": crowd_n,
            "skeleton_bones": skel67.bones.len(),
            "core_lod2_bones": core_bone_count,
            "parallel_eval_and_skin_ms": total_ms,
            "sample_count": crowd_frame_times_ms.len(),
            "p95_parallel_eval_and_skin_ms": percentile(&crowd_frame_times_ms, 0.95),
            "lod0_full_60hz": stats.lod0_full,
            "lod1_medium_30hz": stats.lod1_medium,
            "lod2_reduced_15hz": stats.lod2_reduced,
            "lod3_culled": stats.lod3_culled,
            "poses_evaluated_this_frame": stats.poses_evaluated_this_frame,
        }));
    }

    // 3. 600-Frame Stability Simulation (250 67-bone characters at 60 FPS -> p50 / p95 / p99 frame time)
    let stability_n = 250usize;
    let mut stab_caches: Vec<CharacterAnimLodCache> = (0..stability_n)
        .map(|i| CharacterAnimLodCache::new(&skel67, i as u32))
        .collect();
    let mut stab_verts: Vec<Vec<Vertex>> = (0..stability_n)
        .map(|_| Vec::with_capacity(mesh_lod0.vertices.len()))
        .collect();
    let lod_meshes = [&mesh_lod0, &mesh_lod1, &mesh_lod2];
    let mut frame_times_ms = Vec::with_capacity(600);
    for frame in 0..600usize {
        let sim_t = frame as f32 * (1.0 / 60.0);
        let inputs: Vec<CrowdAnimTaskInput> = (0..stability_n)
            .map(|i| {
                let bucket = i % 20;
                let dist = if i == 0 {
                    3.5
                } else if bucket < 3 {
                    10.0
                } else if bucket < 9 {
                    22.0
                } else if bucket < 15 {
                    46.0
                } else {
                    75.0
                };
                CrowdAnimTaskInput {
                    distance_m: dist,
                    in_frustum: bucket < 17,
                    is_hero: i == 0,
                    anim_time_s: (sim_t + i as f32 * 0.03) % clip67.duration.max(0.1),
                }
            })
            .collect();
        let tf = Instant::now();
        let _ = evaluate_and_skin_crowd_parallel(
            &skel67,
            &compressed67,
            &core_mask,
            &lod_cfg,
            &lod_meshes,
            &inputs,
            &mut stab_caches,
            &mut stab_verts,
            1.0 / 60.0,
        );
        frame_times_ms.push(tf.elapsed().as_secs_f64() * 1000.0);
    }
    frame_times_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    // 4. Procedural Foot IK + Two-Bone Hand IK + 15-node XPBD Ragdoll Throughput (1,000 iterations)
    let mut foot_ik = FootPlacementIkSolver::from_humanoid_skeleton(&skel67);
    let mut ik_poses: Vec<BoneTransform> = skel67.bones.iter().map(|b| b.local_bind_pose).collect();
    let contacts = [
        FootGroundContact {
            ground_y: 0.08,
            ground_normal: Vec3::new(0.0, 0.98, 0.18).normalize(),
            stance_phase: true,
        },
        FootGroundContact {
            ground_y: 0.0,
            ground_normal: Vec3::Y,
            stance_phase: true,
        },
    ];
    let t_ik = Instant::now();
    for _ in 0..1_000usize {
        foot_ik.solve_onto_poses(
            &skel67,
            &mut ik_poses,
            Vec3::ZERO,
            Quat::IDENTITY,
            0.01,
            true,
            &contacts,
            1.0,
            1.0 / 60.0,
        );
        let _ = apply_hand_ik(
            &skel67,
            &mut ik_poses,
            Vec3::ZERO,
            Quat::IDENTITY,
            0.01,
            true,
            Vec3::new(0.22, 1.08, 0.36),
            None,
            Vec3::new(0.35, -0.20, -0.24),
            1.0,
        );
    }
    let full_foot_plus_hand_ik_1000_ms = t_ik.elapsed().as_secs_f64() * 1000.0;

    let mut ragdoll = ArticulatedRagdoll::new_humanoid(Vec3::new(0.0, 0.5, 0.0), 1.80);
    ragdoll.activate_full_ragdoll(
        engine_physics::ragdoll::RagdollNodeId::Spine,
        Vec3::new(15.0, 20.0, -45.0),
        false,
        1.0 / 60.0,
    );
    let targets = [Vec3::Y; engine_physics::ragdoll::RagdollNodeId::COUNT];
    let t_rag = Instant::now();
    for _ in 0..1_000usize {
        let _ = ragdoll.step(&targets, 0.0, None, None, 1.0 / 60.0);
    }
    let ragdoll_1000_steps_ms = t_rag.elapsed().as_secs_f64() * 1000.0;

    let report = json!({
        "benchmark_suite": "advanced_character_controller_and_locomotion_after",
        "run_metadata": run_metadata(),
        "workload_definition": {
            "baseline_mesh": "synthetic 24-bone humanoid + 12x16 sphere mesh, ~190 vertices, same skin matrices reused for each of 1000 calls",
            "crowd_meshes": "12x16, 8x12 and 6x8 sphere LOD meshes",
            "crowd_skeleton_source": skel67_source,
            "crowd_lod_distribution": "fixed deterministic 20-agent repeating distance/frustum pattern; 10/25/35/30 percent LOD0/1/2/3",
            "stability_frames": 600,
            "crowd_scaling_samples_per_size": 15,
            "crowd_scaling_summary": "median and p95 of 15 consecutive steady-state frames after one warm-up frame",
            "stability_agents": 250,
            "explicit_thread_affinity": false
        },
        "baseline_comparison_1000_chars_24_bones": {
            "before_pose_eval_ms": 2.220,
            "after_binary_search_pose_eval_ms": pose_eval_1000_24bone_ms,
            "before_naive_rayon_cpu_lbs_ms": 18.615,
            "after_adaptive_sequential_cpu_lbs_ms": adaptive_lbs_1000_ms,
            "cpu_lbs_speedup_x": 18.615 / adaptive_lbs_1000_ms.max(0.001),
            "comparison_note": "Baseline commit 6951827 used Rayon par_iter for this small mesh; current adaptive routine takes its sequential path below 1024 vertices. The metric compares the same synthetic mesh and call count, not a full gameplay frame.",
        },
        "animation_compression_67_bone_mixamo": {
            "clip_name": clip67.name,
            "skeleton_bones": skel67.bones.len(),
            "core_structural_bones_lod2": core_bone_count,
            "raw_keyframes": comp_stats.raw_keyframes,
            "compressed_keyframes": comp_stats.compressed_keyframes,
            "raw_heap_bytes": comp_stats.raw_heap_bytes,
            "compressed_heap_bytes": comp_stats.compressed_heap_bytes,
            "ram_compression_ratio_x": comp_stats.compression_ratio,
            "compressed_key_layout_bytes": {
                "timestamp_u16": 2,
                "translation_xyz_u16": 6,
                "rotation_smallest_three_xyz_u16": 6,
                "scale_xyz_u16": 6,
                "total_key_struct_bytes_including_alignment": std::mem::size_of::<engine_animation::compression::CompressedKey>(),
                "scale_format": "three independent u16 values over [-4, 4]"
            },
            "max_rot_error_deg": comp_stats.max_rot_error_deg,
            "max_pos_error_mm": comp_stats.max_pos_error_mm,
        },
        "parallel_crowd_lod_uro_scaling_67_bones": crowd_scaling,
        "frame_time_stability_600_frames_250_chars_67_bones": {
            "p50_ms": percentile(&frame_times_ms, 0.50),
            "p95_ms": percentile(&frame_times_ms, 0.95),
            "p99_ms": percentile(&frame_times_ms, 0.99),
            "max_ms": frame_times_ms.last().copied().unwrap_or(0.0),
        },
        "procedural_ik_and_ragdoll_throughput": {
            "full_foot_plus_hand_ik_1000_solves_ms": full_foot_plus_hand_ik_1000_ms,
            "avg_foot_plus_hand_ik_us": full_foot_plus_hand_ik_1000_ms,
            "xpbd_15_node_ragdoll_1000_steps_ms": ragdoll_1000_steps_ms,
            "avg_ragdoll_step_us": ragdoll_1000_steps_ms,
        }
    });

    if let Some(p) = out_path {
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(p, serde_json::to_string_pretty(&report)?)?;
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(report)
}
