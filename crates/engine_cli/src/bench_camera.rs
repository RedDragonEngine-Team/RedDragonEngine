//! Repeatable Release Benchmark Suite for the Advanced Camera, Cinematic,
//! Director, Spline, Sequencer & Replay Engine (`engine-cli bench-camera`).

use engine_gameplay::cinematic::*;
use glam::{Quat, Vec3};
use std::time::Instant;

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

pub fn run_camera_benchmark() {
    println!("=== ADVANCED CAMERA, CINEMATIC, DIRECTOR & SEQUENCER BENCHMARK ===");
    println!("Target: Windows x86_64 | Pure Rust | Vulkan 1.3 Right-Handed Math\n");

    // 1. Virtual Camera Stack Scaling: 10 / 100 / 1,000 Virtual Cameras
    println!("--- 1. Virtual Camera Stack + SpringArm + Shake + Vulkan Projection Scaling ---");
    for &cam_count in &[10_usize, 100, 1_000] {
        let mut stack = CameraStack::default();
        for i in 0..cam_count {
            let pos = Vec3::new((i % 32) as f32 * 2.0, 2.5, (i / 32) as f32 * 2.0);
            let mut vc = VirtualCamera::new(
                i as u32 + 1,
                format!("VCam_{i}"),
                (i % 20) as i32,
                CameraPose::look_at(pos, Vec3::ZERO, Vec3::Y, CineLensSpec::preset_35mm()),
            );
            vc.blend_in_s = 0.5;
            stack.add_camera(vc);
        }
        let mut rig = SpringArmRig::default();
        let mut shakes = CameraShakeStack::default();
        shakes.add_explosion_impulse(0.6);

        let frames = 200;
        let mut times_us = Vec::with_capacity(frames);
        let mut checksum = 0.0_f32;
        for f in 0..frames {
            let t0 = Instant::now();
            if let Some(c) = stack.get_camera_mut(((f % cam_count) + 1) as u32) {
                c.priority = 100 + (f as i32 % 5);
            }
            let mut pose = stack.evaluate(Some(Vec3::new(f as f32 * 0.05, 1.0, 0.0)), 1.0 / 60.0);
            let rig_pose = rig.step(
                Vec3::new(f as f32 * 0.1, 0.0, 0.0),
                Vec3::new(3.0, 0.0, 0.0),
                0.2,
                -0.15,
                1.0 / 60.0,
                pose.lens,
                None::<fn(Vec3, Vec3, f32) -> Vec3>,
            );
            pose = pose.lerp(&rig_pose, 0.5);
            shakes.apply_and_step(&mut pose, 1.0 / 60.0);
            let vp = pose.lens.projection_matrix_vulkan(16.0 / 9.0) * pose.view_matrix();
            checksum += vp.w_axis.w;
            times_us.push(t0.elapsed().as_secs_f64() * 1_000_000.0);
        }
        times_us.sort_by(|a, b| a.total_cmp(b));
        println!(
            "  Cameras={cam_count:>4} | P50={:.2} us | P95={:.2} us | P99={:.2} us | check={:.1}",
            percentile(&times_us, 0.50),
            percentile(&times_us, 0.95),
            percentile(&times_us, 0.99),
            checksum
        );
    }

    // 2. Multi-Track Sequencer Evaluation (5,000 Keyframes across 50 tracks)
    println!("\n--- 2. Multi-Track Cinematic Sequencer (5,000 Keyframes, 50 Tracks) ---");
    let mut seq = CinematicSequence::new("MasterCutscene_Bench", FrameRate::Fps60, 120.0);
    for c in 0..24 {
        seq.camera_cuts.push(CameraCutSegment {
            start_s: c as f32 * 5.0,
            end_s: (c + 1) as f32 * 5.0,
            camera_id: c + 1,
        });
    }
    for tr in 0..25 {
        let mut fkeys = Vec::with_capacity(100);
        let mut tkeys = Vec::with_capacity(100);
        for k in 0..100 {
            let t = k as f32 * 1.2;
            fkeys.push(FloatKeyframe {
                time_s: t,
                value: (t * 0.1).sin(),
                in_tangent: 0.1,
                out_tangent: 0.1,
                interp: CurveInterpolation::CubicHermite,
            });
            tkeys.push(TransformKeyframe {
                time_s: t,
                position: Vec3::new(t, (t * 0.2).sin(), tr as f32),
                rotation: Quat::from_rotation_y(t * 0.05),
                scale: Vec3::ONE,
            });
        }
        seq.float_tracks.push(FloatTrack {
            property_name: format!("Prop_{tr}"),
            keyframes: fkeys,
        });
        seq.transform_tracks.push(TransformTrack {
            entity_name: format!("Actor_{tr}"),
            keyframes: tkeys,
        });
    }
    let mut player = SequencePlayer::default();
    player.play();
    let mut seq_us = Vec::with_capacity(500);
    let mut eval_sum = 0.0_f32;
    for _ in 0..500 {
        let t0 = Instant::now();
        let out = player.step(&seq, 1.0 / 60.0);
        eval_sum += out.float_values.len() as f32 + out.transforms.len() as f32;
        seq_us.push(t0.elapsed().as_secs_f64() * 1_000_000.0);
    }
    seq_us.sort_by(|a, b| a.total_cmp(b));
    println!(
        "  5,000 Keyframes (50 tracks) | P50={:.2} us | P95={:.2} us | P99={:.2} us | sum={:.0}",
        percentile(&seq_us, 0.50),
        percentile(&seq_us, 0.95),
        percentile(&seq_us, 0.99),
        eval_sum
    );

    // 3. Arc-Length Spline Queries (1,000 Constant-Speed Samples)
    println!("\n--- 3. Arc-Length Spline Path (1,000 Constant-Speed Pose Samples) ---");
    let pts: Vec<SplineControlPoint> = (0..16)
        .map(|i| {
            let a = i as f32 * 0.4;
            SplineControlPoint {
                position: Vec3::new(a.cos() * 15.0, (a * 2.0).sin() * 3.0 + 4.0, a.sin() * 15.0),
                bank_deg: (a * 1.5).sin() * 12.0,
                focal_length_mm: 35.0 + (a.sin() * 15.0),
            }
        })
        .collect();
    let spline = CameraSplinePath::new("OrbitRail", pts, true);
    let t0 = Instant::now();
    let mut spline_acc = 0.0_f32;
    for i in 0..1_000 {
        let d = spline.total_length_m() * (i as f32 / 1_000.0);
        let p = spline.sample_pose_at_distance(d, Some(Vec3::ZERO), CineLensSpec::preset_35mm());
        spline_acc += p.position.x;
    }
    let spline_total_us = t0.elapsed().as_secs_f64() * 1_000_000.0;
    println!(
        "  1,000 Arc-Length Poses | total={:.2} us | per-query={:.3} us | len={:.2} m | acc={:.1}",
        spline_total_us,
        spline_total_us / 1_000.0,
        spline.total_length_m(),
        spline_acc
    );

    // 4. Automated Director Shot Scoring (100 Candidate Cameras)
    println!(
        "\n--- 4. Automated Cinematic Director (100 Candidate Shots, Rule of Thirds + 180-deg) ---"
    );
    let candidates: Vec<DirectorCandidate> = (0..100)
        .map(|i| {
            let a = i as f32 * 0.0628;
            let pos = Vec3::new(a.cos() * 6.0, 1.8 + (i % 5) as f32 * 0.4, a.sin() * 6.0);
            DirectorCandidate {
                camera_id: i as u32 + 1,
                shot_type: ShotType::Medium,
                pose: CameraPose::look_at(
                    pos,
                    Vec3::new(0.0, 1.5, 0.0),
                    Vec3::Y,
                    CineLensSpec::preset_50mm_standard(),
                ),
                occlusion_factor: (i % 10) as f32 * 0.05,
                composition_priority: 1.0,
            }
        })
        .collect();
    let mut director = AutoDirector::new(DirectorConfig::default());
    let mut dir_us = Vec::with_capacity(200);
    let mut chosen_last = 0_u32;
    for _ in 0..200 {
        let t0 = Instant::now();
        chosen_last = director
            .choose_camera(
                &candidates,
                Vec3::new(-1.5, 1.5, 0.0),
                Some(Vec3::new(1.5, 1.5, 0.0)),
                16.0 / 9.0,
                2.0,
            )
            .unwrap_or(0);
        dir_us.push(t0.elapsed().as_secs_f64() * 1_000_000.0);
    }
    dir_us.sort_by(|a, b| a.total_cmp(b));
    println!(
        "  100 Candidates | P50={:.2} us | P95={:.2} us | P99={:.2} us | chosen_cam={chosen_last}",
        percentile(&dir_us, 0.50),
        percentile(&dir_us, 0.95),
        percentile(&dir_us, 0.99),
    );

    // 5. Replay Ring-Buffer Recording & Seek (10,000 Entity Snapshots)
    println!(
        "\n--- 5. Replay Recorder Ring-Buffer (500 Frames x 20 Entities = 10,000 Snapshots) ---"
    );
    let mut replay = ReplayRecorder::new(500);
    let t_rec = Instant::now();
    for f in 0..500 {
        let entities = (0..20)
            .map(|e| ReplayEntityState {
                entity_id: e as u64,
                position: Vec3::new(f as f32 * 0.1, 0.0, e as f32),
                rotation: Quat::IDENTITY,
            })
            .collect();
        replay.record_frame(ReplayFrame {
            time_s: f as f32 * (1.0 / 60.0),
            original_camera: CameraPose::default(),
            entities,
        });
    }
    let rec_ms = t_rec.elapsed().as_secs_f64() * 1_000.0;
    let alt_cam = CameraPose::look_at(
        Vec3::new(0.0, 20.0, 15.0),
        Vec3::ZERO,
        Vec3::Y,
        CineLensSpec::preset_24mm_wide(),
    );
    let t_seek = Instant::now();
    let mut hits = 0_usize;
    for i in 0..500 {
        if let Some(fr) = replay.sample_at(i as f32 * 0.015, Some(alt_cam)) {
            hits += fr.entities.len();
        }
    }
    let seek_us = t_seek.elapsed().as_secs_f64() * 1_000_000.0 / 500.0;
    println!(
        "  Record 10,000 snapshots={rec_ms:.3} ms | Avg alt-camera seek={seek_us:.2} us | hits={hits}"
    );
}
