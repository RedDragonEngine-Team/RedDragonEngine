//! Comprehensive Unit & Integration Validation Tests for the Advanced Camera,
//! Cinematography, Spline, Automated Director, Sequencer, and Replay Subsystem.

use crate::camera::Camera;
use crate::cinematic::*;
use glam::{Quat, Vec3};
use std::collections::HashMap;

#[test]
fn test_physical_lens_focal_to_fov_and_dof_ev100() {
    let mut lens = CineLensSpec::preset_50mm_standard();
    // Full frame 24mm sensor height, 50mm focal length -> 2*atan(24 / 100) = 26.9915 deg
    let expected_vfov = 2.0 * (24.0_f32 / 100.0).atan().to_degrees();
    assert!((lens.vertical_fov_deg() - expected_vfov).abs() < 1e-4);

    // Round-trip set_vertical_fov_deg -> focal_length_mm
    lens.set_vertical_fov_deg(60.0);
    assert!((lens.vertical_fov_deg() - 60.0).abs() < 1e-3);

    // EV100 sanity: f/2.0, 1/48s, ISO 100 -> log2(4 / (1/48)) = log2(192) ~ 7.585
    let cine = CineLensSpec::preset_35mm();
    assert!((cine.ev100() - 192.0_f32.log2()).abs() < 1e-3);

    // DoF range: near < focus < far
    let dof = cine.depth_of_field(5.0);
    assert!(dof.near_focus_m < cine.focus_distance_m);
    assert!(dof.far_focus_m > cine.focus_distance_m);
    assert!(dof.coc_at_distance_mm < 1e-4);

    // Dolly-zoom maintains apparent vertical subject size: f2 / d2 == f1 / d1
    let f2 = cine.dolly_zoom_focal_mm(5.0, 10.0);
    assert!((f2 - 70.0).abs() < 1e-4);

    // Reverse-Z and standard Vulkan projections produce finite non-NaN matrices
    let p_std = cine.projection_matrix_vulkan(16.0 / 9.0);
    assert!(p_std.is_finite());
    let mut rev = cine;
    rev.reverse_z = true;
    assert!(rev.projection_matrix_vulkan(16.0 / 9.0).is_finite());
    assert!(cine.validate().is_ok());

    // Invalid NaN / zero near rejected
    let mut bad = cine;
    bad.focal_length_mm = f32::NAN;
    assert!(bad.validate().is_err());
}

#[test]
fn test_quaternion_look_at_stability_and_camera_sync() {
    // Looking straight down (-Y) or straight up (+Y) must never produce NaN or gimbal lock.
    for target in [
        Vec3::new(0.0, -10.0, 0.0),
        Vec3::new(0.0, 10.0, 0.0),
        Vec3::new(5.0, 2.0, -8.0),
    ] {
        let pose = CameraPose::look_at(Vec3::ZERO, target, Vec3::Y, CineLensSpec::preset_35mm());
        assert!(pose.rotation.is_finite());
        assert!((pose.rotation.length() - 1.0).abs() < 1e-5);
        assert!(pose.view_matrix().is_finite());

        let mut engine_cam = Camera::default();
        pose.apply_to_camera(&mut engine_cam);
        assert!((engine_cam.fov_degrees - pose.lens.vertical_fov_deg()).abs() < 1e-4);
    }
}

#[test]
fn test_spline_arc_length_constant_speed_precision() {
    // Non-uniformly spaced control points; arc-length sampling must still move at constant speed.
    let pts = vec![
        SplineControlPoint::new(Vec3::new(0.0, 0.0, 0.0)),
        SplineControlPoint::new(Vec3::new(3.0, 0.5, 0.0)),
        SplineControlPoint::new(Vec3::new(12.0, 3.0, 0.0)),
        SplineControlPoint::new(Vec3::new(20.0, 0.0, 5.0)),
    ];
    let spline = CameraSplinePath::new("DollyTrack", pts, false);
    let total = spline.total_length_m();
    assert!(total > 20.0);

    let steps = 200;
    let expected_step = total / steps as f32;
    let mut prev = spline
        .sample_pose_at_distance(0.0, None, CineLensSpec::preset_35mm())
        .position;
    let mut max_err = 0.0_f32;
    for i in 1..=steps {
        let d = expected_step * i as f32;
        let p = spline
            .sample_pose_at_distance(d, None, CineLensSpec::preset_35mm())
            .position;
        let seg = p.distance(prev);
        max_err = max_err.max((seg - expected_step).abs());
        prev = p;
    }
    assert!(
        max_err < 0.005,
        "arc-length step error too high: {max_err:.4} m"
    );
}

#[test]
fn test_camera_stack_priority_interruptible_blend_and_zones() {
    let mut stack = CameraStack::default();
    let p1 = CameraPose::look_at(
        Vec3::new(0.0, 2.0, 10.0),
        Vec3::ZERO,
        Vec3::Y,
        CineLensSpec::preset_35mm(),
    );
    let p2 = CameraPose::look_at(
        Vec3::new(10.0, 4.0, 0.0),
        Vec3::ZERO,
        Vec3::Y,
        CineLensSpec::preset_50mm_standard(),
    );
    let p3 = CameraPose::look_at(
        Vec3::new(-6.0, 8.0, 6.0),
        Vec3::ZERO,
        Vec3::Y,
        CineLensSpec::preset_85mm_portrait(),
    );

    let mut c1 = VirtualCamera::new(1, "Gameplay", 10, p1);
    c1.blend_in_s = 0.0;
    let mut c2 = VirtualCamera::new(2, "ZoneCam", 20, p2);
    c2.active = false;
    c2.blend_in_s = 1.0;
    let mut c3 = VirtualCamera::new(3, "BossCam", 50, p3);
    c3.active = false;
    c3.blend_in_s = 0.5;

    stack.add_camera(c1);
    stack.add_camera(c2);
    stack.add_camera(c3);
    stack.zones.push(CameraZone {
        name: "HallwayZone".into(),
        camera_id: 2,
        min: Vec3::new(-2.0, -1.0, -2.0),
        max: Vec3::new(2.0, 4.0, 2.0),
        priority: 20,
        blend_margin_m: 1.0,
    });

    // Outside zone -> Gameplay camera 1 active
    let pose0 = stack.evaluate(Some(Vec3::new(10.0, 0.0, 0.0)), 0.016);
    assert_eq!(stack.active_camera_id(), Some(1));
    assert!(pose0.position.distance(p1.position) < 1e-4);

    // Enter zone -> begins 1.0s blend to camera 2
    let pose_mid = stack.evaluate(Some(Vec3::ZERO), 0.5);
    assert_eq!(stack.active_camera_id(), Some(2));
    assert!(stack.is_blending());
    assert!(pose_mid.position.distance(p1.position) > 1.0);
    assert!(pose_mid.position.distance(p2.position) > 1.0);

    // Interrupt mid-blend with BossCam (priority 50): must NOT pop back to p1 or p2!
    stack.get_camera_mut(3).unwrap().active = true;
    let pose_int = stack.evaluate(Some(Vec3::ZERO), 0.01);
    assert_eq!(stack.active_camera_id(), Some(3));
    assert!(pose_int.position.distance(pose_mid.position) < 0.5);
}

#[test]
fn test_spring_arm_collision_clamp_and_accessibility_shake() {
    let mut rig = SpringArmRig::default();
    let pose = rig.step(
        Vec3::ZERO,
        Vec3::ZERO,
        0.0,
        0.0,
        0.016,
        CineLensSpec::preset_35mm(),
        Some(|anchor: Vec3, _desired: Vec3, _r: f32| anchor + Vec3::new(0.0, 0.0, 1.5)),
    );
    assert!(pose.position.z < 2.0);

    // Shake with accessibility scale = 0.0 must leave camera pose completely untouched.
    let mut shakes = CameraShakeStack {
        accessibility_motion_scale: 0.0,
        ..Default::default()
    };
    shakes.add_explosion_impulse(1.5);
    let before = pose;
    let mut after = pose;
    shakes.apply_and_step(&mut after, 0.05);
    assert_eq!(before.position, after.position);
    assert_eq!(before.rotation, after.rotation);
}

#[test]
fn test_auto_director_180_degree_rule_and_min_hold() {
    let mut director = AutoDirector::new(DirectorConfig::default());
    let speaker_a = Vec3::new(-2.0, 1.5, 0.0);
    let speaker_b = Vec3::new(2.0, 1.5, 0.0);

    let cam_side_pos = DirectorCandidate {
        camera_id: 1,
        shot_type: ShotType::OverTheShoulder,
        pose: CameraPose::look_at(
            Vec3::new(0.0, 1.8, 5.0),
            speaker_a,
            Vec3::Y,
            CineLensSpec::preset_50mm_standard(),
        ),
        occlusion_factor: 0.0,
        composition_priority: 1.0,
    };
    let cam_side_neg = DirectorCandidate {
        camera_id: 2,
        shot_type: ShotType::CloseUp,
        pose: CameraPose::look_at(
            Vec3::new(0.0, 1.8, -5.0),
            speaker_a,
            Vec3::Y,
            CineLensSpec::preset_85mm_portrait(),
        ),
        occlusion_factor: 0.0,
        composition_priority: 1.5, // higher priority, but violates 180-deg once side is locked!
    };
    let cam_same_side_b = DirectorCandidate {
        camera_id: 3,
        shot_type: ShotType::Medium,
        pose: CameraPose::look_at(
            Vec3::new(1.5, 1.8, 5.5),
            speaker_a,
            Vec3::Y,
            CineLensSpec::preset_50mm_standard(),
        ),
        occlusion_factor: 0.0,
        composition_priority: 1.4,
    };

    // Lock action side using cam 1 (+Z side)
    let first = director.choose_camera(
        std::slice::from_ref(&cam_side_pos),
        speaker_a,
        Some(speaker_b),
        16.0 / 9.0,
        0.1,
    );
    assert_eq!(first, Some(1));
    assert!(director.locked_action_side.is_some());

    // After hold time elapses, director must prefer cam 3 (same side) over cam 2 (crosses 180-deg line).
    let chosen = director.choose_camera(
        &[cam_side_pos, cam_side_neg, cam_same_side_b],
        speaker_a,
        Some(speaker_b),
        16.0 / 9.0,
        2.0,
    );
    assert_eq!(chosen, Some(3));

    // Local offline prompt generator produces valid virtual cameras
    let generated = generate_shot_list_from_prompt(
        "Establishing city reveal then dramatic hero boss dialogue",
        Vec3::ZERO,
    );
    assert!(generated.len() >= 3);
}

#[test]
fn test_sequencer_cutscene_skip_cycle_guard_replay_and_ron() {
    let mut seq = CinematicSequence::new("IntroCutscene", FrameRate::Fps24, 10.0);
    seq.camera_cuts.push(CameraCutSegment {
        start_s: 0.0,
        end_s: 5.0,
        camera_id: 1,
    });
    seq.camera_cuts.push(CameraCutSegment {
        start_s: 5.0,
        end_s: 10.0,
        camera_id: 2,
    });
    seq.float_tracks.push(FloatTrack {
        property_name: "Exposure".into(),
        keyframes: vec![
            FloatKeyframe {
                time_s: 0.0,
                value: 0.0,
                in_tangent: 0.0,
                out_tangent: 0.0,
                interp: CurveInterpolation::Linear,
            },
            FloatKeyframe {
                time_s: 10.0,
                value: 2.0,
                in_tangent: 0.0,
                out_tangent: 0.0,
                interp: CurveInterpolation::Linear,
            },
        ],
    });
    seq.events.push(SequenceEvent {
        time_s: 3.0,
        event_name: "PlayAudioLine".into(),
        payload: "vo_01".into(),
        essential_on_skip: false,
    });
    seq.events.push(SequenceEvent {
        time_s: 8.5,
        event_name: "UnlockBossDoor".into(),
        payload: "door_07".into(),
        essential_on_skip: true,
    });

    // RON round-trip
    let ron_str = seq.to_ron_string().unwrap();
    let seq_rt = CinematicSequence::from_ron_str(&ron_str).unwrap();
    assert_eq!(seq_rt.name, "IntroCutscene");
    assert_eq!(seq_rt.frame_rate.format_timecode(5.5), "00:00:05:12");

    // Cutscene Skip fires essential events ONLY (UnlockBossDoor) and skips non-essential audio line
    let mut player = SequencePlayer::default();
    player.play();
    let _ = player.step(&seq_rt, 1.0);
    let skipped = player.skip_to_end(&seq_rt);
    assert!(skipped.finished);
    assert_eq!(skipped.fired_events.len(), 1);
    assert_eq!(skipped.fired_events[0].event_name, "UnlockBossDoor");

    // Nested sequence cycle guard detects A -> B -> A cycle
    let mut lib = HashMap::new();
    let mut a = CinematicSequence::new("A", FrameRate::Fps30, 5.0);
    a.nested_sequences.push("B".into());
    let mut b = CinematicSequence::new("B", FrameRate::Fps30, 5.0);
    b.nested_sequences.push("A".into());
    lib.insert("A".into(), a);
    lib.insert("B".into(), b);
    assert!(CinematicSequence::validate_no_cycles("A", &lib).is_err());

    // Replay ring-buffer + alternative playback camera
    let mut replay = ReplayRecorder::new(5);
    for i in 0..8 {
        replay.record_frame(ReplayFrame {
            time_s: i as f32 * 0.5,
            original_camera: CameraPose::default(),
            entities: vec![ReplayEntityState {
                entity_id: 42,
                position: Vec3::new(i as f32, 0.0, 0.0),
                rotation: Quat::IDENTITY,
            }],
        });
    }
    assert_eq!(replay.len(), 5);
    let alt_cam = CameraPose::look_at(
        Vec3::new(0.0, 12.0, 0.0),
        Vec3::ZERO,
        Vec3::Z,
        CineLensSpec::preset_24mm_wide(),
    );
    let sampled = replay.sample_at(2.5, Some(alt_cam)).unwrap();
    assert!((sampled.original_camera.position.y - 12.0).abs() < 1e-4);
    assert_eq!(sampled.entities[0].entity_id, 42);
}
