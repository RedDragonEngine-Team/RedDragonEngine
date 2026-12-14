//! Headless Locomotion Quality & Regression Suite (MANDATO MARCO-A01).
//! Measures final solved FK foot pose metrics (sliding, ground penetration, foot-surface distance,
//! speed synchronization error, pose continuity, pelvis stability, joint stability, CPU cost)
//! across controlled surfaces (flat, slope, step, moving platform) at 30, 60, and 120 Hz.

use engine_animation::procedural_ik::{
    apply_directional_turn_warping, apply_orientation_warping, apply_stride_warping,
    apply_stride_warping_directional, compute_stride_and_play_rate, compute_world_bone_matrices,
    DirectionalTurnWarpConfig, FootGroundContact, FootPlacementIkSolver, StrideWarpConfig,
};
use engine_animation::root_motion::{
    compute_clip_natural_stride_speed, lock_root_bone_in_place, blend_locomotion_pose,
};
use engine_animation::runtime_graph::{
    resolve_directional_turn_clip, resolve_jump_landing_state, DirectionalTurnProfile,
    JumpLandingProfile,
};
use engine_animation::skinning::{apply_dual_quaternion_skinning_vertices, validate_skeleton};
use engine_animation::{
    apply_cpu_skinning_sequential, AnimStateMachine, AnimationClip, BoneTransform, Skeleton,
};
use engine_gameplay::camera::Camera;
use engine_gameplay::player_controller::{PlayerController, PlayerInput};
use glam::{Mat4, Quat, Vec2, Vec3};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

fn workspace_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

struct LoadedRig {
    name: String,
    skeleton: Skeleton,
    rig_scale: f32,
    bind_min_y: f32,
    clips: HashMap<String, AnimationClip>,
    first_mesh: Option<engine_core::mesh::MeshData>,
}

fn load_rig_and_locomotion_clips(name: &str, rel_glb: &str) -> Option<LoadedRig> {
    let mut rig = load_raw_locomotion(name, rel_glb)?;
    for (tag, clip) in &mut rig.clips {
        engine_animation::wrist::prepare_locomotion(&rig.skeleton, tag, clip);
    }
    Some(rig)
}

fn load_raw_locomotion(name: &str, rel_glb: &str) -> Option<LoadedRig> {
    let root = workspace_root();
    let glb_path = root.join(rel_glb);
    if !glb_path.exists() {
        return None;
    }
    let bundle = engine_assets::import_gltf(&glb_path).ok()?;
    let skeleton = bundle.skeletons.first()?.clone();
    validate_skeleton(&skeleton).ok()?;

    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for m in &bundle.meshes {
        let aabb = m.aabb();
        min_y = min_y.min(aabb.min.y);
        max_y = max_y.max(aabb.max.y);
    }
    let raw_h = (max_y - min_y).max(0.25);
    let rig_scale = (1.78 / raw_h).clamp(0.45, 2.25);

    let mut clips: HashMap<String, AnimationClip> = HashMap::new();
    let anim_root = root.join("assets/animations/mixamo");
    let proj_salvo = root.join("projects/MetallariVsTruzzi/Content/Animations/Salvo");
    let proj_m56 = root.join("projects/MetallariVsTruzzi/Content/Animations/MixamoM56");

    let candidates: &[(&str, &[PathBuf])] = &[
        ("RunStop", &[proj_salvo.join("stop_from_run.fbx")]),
        ("Idle", &[anim_root.join("Idle.fbx"), anim_root.join("Idle2.fbx")]),
        (
            "Walk",
            &[
                anim_root.join("Standard Walk.fbx"),
                proj_m56.join("Strut Walking.fbx"),
            ],
        ),
        (
            "Sprint",
            &[
                proj_salvo.join("run_sprint.fbx"),
                anim_root.join("Local_Salvo_run_sprint.fbx"),
            ],
        ),
        (
            "WalkBack",
            &[
                proj_salvo.join("walk_backward.fbx"),
                anim_root.join("Walking Backwards.fbx"),
            ],
        ),
        (
            "RunBack",
            &[
                proj_salvo.join("run_backward.fbx"),
                anim_root.join("Slow Jog Backwards.fbx"),
            ],
        ),
        (
            "WalkStrafeL",
            &[
                proj_salvo.join("walk_strafe_left.fbx"),
                anim_root.join("Local_Salvo_walk_strafe_left.fbx"),
            ],
        ),
        (
            "WalkStrafeR",
            &[
                proj_salvo.join("walk_strafe_right.fbx"),
                anim_root.join("Local_Salvo_walk_strafe_right.fbx"),
            ],
        ),
        (
            "RunStrafeL",
            &[
                proj_salvo.join("run_strafe_left.fbx"),
                anim_root.join("Local_Salvo_run_strafe_left.fbx"),
            ],
        ),
        (
            "RunStrafeR",
            &[
                proj_salvo.join("run_strafe_right.fbx"),
                anim_root.join("Local_Salvo_run_strafe_right.fbx"),
            ],
        ),
        (
            "TurnLeft",
            &[
                proj_salvo.join("turn_left_90.fbx"),
                anim_root.join("Local_Salvo_turn_left_90.fbx"),
            ],
        ),
        (
            "TurnRight",
            &[anim_root.join("Right Turn.fbx")],
        ),
        (
            "Turn180",
            &[
                proj_salvo.join("turn_180.fbx"),
                anim_root.join("Local_Salvo_turn_180.fbx"),
            ],
        ),
        (
            "ChangeDirection",
            &[anim_root.join("Change Direction.fbx")],
        ),
        (
            "Jump",
            &[
                anim_root.join("Jump.fbx"),
                root.join("projects/MetallariVsTruzzi/Content/Animations/Mixamo/Jumping.fbx"),
            ],
        ),
        (
            "JumpDown",
            &[
                anim_root.join("Jumping Down.fbx"),
                proj_m56.join("Falling To Landing.fbx"),
            ],
        ),
        (
            "Landing",
            &[
                proj_m56.join("Landing.fbx"),
                anim_root.join("Landing.fbx"),
            ],
        ),
        (
            "LandSoft",
            &[
                proj_salvo.join("land_soft.fbx"),
                anim_root.join("Local_Salvo_land_soft.fbx"),
            ],
        ),
        (
            "HardLanding",
            &[
                proj_m56.join("Hard Landing.fbx"),
                anim_root.join("Hard Landing.fbx"),
            ],
        ),
    ];

    for (tag, paths) in candidates {
        let is_looping = !matches!(
            *tag,
            "TurnLeft" | "TurnRight" | "Turn180" | "ChangeDirection" | "Jump" | "JumpDown" | "Landing" | "LandSoft" | "HardLanding"
        );
        for p in *paths {
            if p.exists() {
                if let Ok((_, mut clip, rep)) =
                    engine_assets::fbx_binary_anim::import_binary_fbx_animation(
                        p,
                        Some(tag),
                        Some(&skeleton),
                    )
                {
                    if rep.retargeted_tracks > 0 && clip.duration > 0.05 {
                        clip.name = (*tag).to_string();
                        clip.looping = is_looping;
                        clips.insert((*tag).to_string(), clip);
                        break;
                    }
                }
            }
        }
    }

    // Load Run from Remy FastRun.glb retargeted onto target skeleton (matching engine_runtime)
    let remy_run = root.join("assets/characters/remy/FastRun.glb");
    if remy_run.exists() {
        if let Ok(mut v) = engine_assets::import_gltf_animations_for_skeleton(&remy_run, &skeleton)
        {
            if let Some(mut c) = v.pop() {
                c.name = "Run".to_string();
                c.looping = true;
                let mut sprint_alias = c.clone();
                sprint_alias.name = "Sprint".to_string();
                clips.insert("Run".to_string(), c);
                // Runtime binds protagonist Sprint to FastRun (nat ~4.87 m/s) rather than slow Salvo jog (~1.99 m/s).
                clips.insert("Sprint".to_string(), sprint_alias);
            }
        }
    }

    Some(LoadedRig {
        name: name.to_string(),
        skeleton,
        rig_scale,
        bind_min_y: if min_y.is_finite() { min_y } else { 0.0 },
        clips,
        first_mesh: bundle.meshes.into_iter().next(),
    })
}

#[derive(Clone, Copy)]
enum SurfaceKind<'a> {
    Palermo(&'a engine_world::world_doc_m66::TerrainSurfaceM66),
    Flat,
    Slope { grade: f32 },
    Step { step_z: f32, step_h: f32 },
    MovingPlatform { vel_xz: Vec2 },
}

fn sample_surface(kind: SurfaceKind<'_>, x: f32, z: f32) -> (f32, Vec3) {
    match kind {
        SurfaceKind::Palermo(terrain) => {
            let y = |x, z| terrain.sample_local_y(x, z);
            let normal = Vec3::new(y(x - 0.1, z) - y(x + 0.1, z), 0.2,
                                   y(x, z - 0.1) - y(x, z + 0.1)).normalize();
            (y(x, z), normal)
        }
        SurfaceKind::Flat | SurfaceKind::MovingPlatform { .. } => (0.0, Vec3::Y),
        SurfaceKind::Slope { grade } => {
            let y = z * grade;
            let n = Vec3::new(0.0, 1.0, -grade).normalize();
            (y, n)
        }
        SurfaceKind::Step { step_z, step_h } => {
            let y = if z >= step_z { step_h } else { 0.0 };
            (y, Vec3::Y)
        }
    }
}

#[derive(Default, Debug)]
struct ScenarioMetrics {
    name: String,
    slip_samples_mm: Vec<f32>,
    penetration_samples_mm: Vec<f32>,
    stance_dist_samples_mm: Vec<f32>,
    speed_errors_pct: Vec<f32>,
    max_pelvis_step_mm: f32,
    max_bone_jump_deg: f32,
    nan_count: usize,
    avg_cpu_us: f64,
}

fn percentile(vals: &[f32], p: f32) -> f32 {
    if vals.is_empty() {
        return 0.0;
    }
    let mut s = vals.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let idx = ((s.len() as f32 * p) as usize).min(s.len() - 1);
    s[idx]
}

impl ScenarioMetrics {
    fn summary_line(&self) -> String {
        format!(
            "{:<24} | slipP95={:6.2}mm | penP95={:5.2}mm | distP95={:5.2}mm | spdErr={:5.1}% | pelvMax={:5.1}mm | boneJmp={:5.1}deg | NaN={} | cpu={:6.1}us",
            self.name,
            percentile(&self.slip_samples_mm, 0.95),
            percentile(&self.penetration_samples_mm, 0.95),
            percentile(&self.stance_dist_samples_mm, 0.95),
            percentile(&self.speed_errors_pct, 0.50),
            self.max_pelvis_step_mm,
            self.max_bone_jump_deg,
            self.nan_count,
            self.avg_cpu_us,
        )
    }
}

/// Runs the CURRENT (baseline) runtime locomotion pipeline to measure exact "before" metrics.
fn run_baseline_scenario(
    rig: &LoadedRig,
    scenario_name: &str,
    hz: f32,
    duration_s: f32,
    surface: SurfaceKind,
    motion_fn: impl Fn(f32) -> (Vec3, f32, &'static str, bool), // returns (vel_xz, yaw, state, strafe_locked)
) -> ScenarioMetrics {
    let dt = 1.0 / hz;
    let steps = (duration_s * hz).round() as usize;
    let skel = &rig.skeleton;
    let mut sm = AnimStateMachine::new("Idle");
    for k in rig.clips.keys() {
        sm.state_clips.insert(k.clone(), k.clone());
    }
    let mut fik = FootPlacementIkSolver::from_humanoid_skeleton(skel);
    let mut stride_speeds: HashMap<String, f32> = HashMap::new();
    let mut pos = Vec3::ZERO;
    let mut platform_offset = Vec2::ZERO;
    let mut prev_foot_world: Vec<Option<Vec3>> = vec![None; fik.legs.len()];
    let mut prev_pelvis_y: Option<f32> = None;
    let mut prev_pose: Option<Vec<BoneTransform>> = None;
    let mut metrics = ScenarioMetrics {
        name: format!("{}@{}Hz", scenario_name, hz as u32),
        ..Default::default()
    };

    let t_start = Instant::now();
    for step in 0..steps {
        let t = step as f32 * dt;
        let (vel_world, yaw, target_state, strafe_locked) = motion_fn(t);
        let plat_vel = match surface {
            SurfaceKind::MovingPlatform { vel_xz } => vel_xz,
            _ => Vec2::ZERO,
        };
        let plat_delta = plat_vel * dt;
        platform_offset += plat_delta;
        let delta = Vec3::new(vel_world.x * dt + plat_delta.x, 0.0, vel_world.z * dt + plat_delta.y);
        pos += delta;
        let (gy_center, _) = sample_surface(surface, pos.x, pos.z);
        pos.y = gy_center;
        let speed = Vec2::new(vel_world.x, vel_world.z).length();
        let actor_rot = Quat::from_rotation_y(yaw);

        // Baseline state machine transition (matching engine_runtime/src/main.rs)
        if rig.clips.contains_key(target_state) && sm.current_state != target_state {
            let start = if matches!(sm.current_state.as_str(), "Run" | "Sprint")
                && matches!(target_state, "Run" | "Sprint")
            {
                rig.clips
                    .get(&sm.current_state)
                    .filter(|c| c.duration > 0.0)
                    .map_or(0.0, |c| {
                        (sm.current_time / c.duration).fract() * rig.clips[target_state].duration
                    })
            } else {
                0.0
            };
            sm.transition_to(target_state, 0.16, start);
        }

        let clip = rig
            .clips
            .get(&sm.current_state)
            .or_else(|| rig.clips.get("Idle"))
            .unwrap();
        let sl = sm.current_state.to_ascii_lowercase();
        let nat = *stride_speeds
            .entry(sm.current_state.clone())
            .or_insert_with(|| {
                compute_clip_natural_stride_speed(skel, clip, rig.rig_scale).unwrap_or(
                    if sl.contains("sprint") {
                        6.40
                    } else if sl.contains("run") {
                        4.35
                    } else {
                        1.52
                    },
                )
            });
        let loco_rate = if sl.contains("walk") || sl.contains("run") || sl == "sprint" {
            (speed / nat.max(0.5)).clamp(0.45, 1.75)
        } else {
            1.0
        };
        sm.current_time += dt * loco_rate;
        let sample_t = if clip.looping && clip.duration > 0.0 {
            sm.current_time % clip.duration
        } else {
            sm.current_time.min(clip.duration)
        };
        let mut pose = Vec::with_capacity(skel.bones.len());
        clip.sample_pose_cyclic_into(sample_t, skel, &mut pose, 0.08);
        if let Some(ref prev_st) = sm.blend_from_state {
            sm.blend_elapsed += dt;
            let alpha = (sm.blend_elapsed / sm.blend_duration.max(0.01)).clamp(0.0, 1.0);
            if alpha < 1.0 {
                if let Some(pclip) = rig.clips.get(prev_st) {
                    let pt = (sm.blend_from_time + sm.blend_elapsed) % pclip.duration.max(0.01);
                    let mut p_from = Vec::with_capacity(skel.bones.len());
                    pclip.sample_pose_cyclic_into(pt, skel, &mut p_from, 0.08);
                    for (dst, src) in pose.iter_mut().zip(p_from.iter()) {
                        *dst = src.lerp(*dst, alpha);
                    }
                }
            } else {
                sm.blend_from_state = None;
            }
        }
        lock_root_bone_in_place(skel, &mut pose, true, false);

        // Baseline hardcoded stride warping
        let stride_scale = if sl.contains("sprint") {
            1.12
        } else {
            1.0
        };
        if sl.contains("walk") || sl.contains("run") || sl.contains("sprint") {
            apply_stride_warping(skel, &mut pose, stride_scale);
            if strafe_locked {
                apply_orientation_warping(skel, &mut pose, 0.30);
            }
        }

        // Measure speed error in steady locomotion (after initial 0.4s)
        if t > 0.4 && speed > 0.3 && (sl.contains("walk") || sl.contains("run") || sl.contains("sprint")) {
            let eff_anim_speed = nat * loco_rate * stride_scale;
            let err_pct = ((eff_anim_speed - speed).abs() / speed) * 100.0;
            metrics.speed_errors_pct.push(err_pct);
        }

        // Baseline Foot IK contact detection (matching engine_runtime/src/main.rs)
        let actor_world =
            Mat4::from_scale_rotation_translation(Vec3::splat(rig.rig_scale), actor_rot, pos);
        let wm = compute_world_bone_matrices(skel, &pose, actor_world);
        let mut raw_contacts = Vec::with_capacity(fik.legs.len());
        let mut min_clearance = f32::INFINITY;
        for leg in &fik.legs {
            let f_world = wm[leg.chain.end_idx].transform_point3(Vec3::ZERO);
            let (gy, gn) = sample_surface(surface, f_world.x, f_world.z);
            let sole_h = leg.bind_ankle_height_m * rig.rig_scale;
            let clearance = f_world.y - (gy + sole_h);
            min_clearance = min_clearance.min(clearance);
            raw_contacts.push((gy, gn, clearance));
        }
        let hover_base = if speed < 2.8 && min_clearance > 0.0 && min_clearance < 0.14 {
            let taper = (1.0 - ((min_clearance - 0.08).max(0.0) / 0.06)).clamp(0.0, 1.0);
            min_clearance * taper
        } else {
            0.0
        };
        let mut contacts = Vec::with_capacity(fik.legs.len());
        for (leg, (gy, gn, clearance)) in fik.legs.iter_mut().zip(raw_contacts) {
            leg.release_speed_m_s = Some((speed * 2.4).max(3.9));
            let rel_clearance = clearance - hover_base;
            let mut stance = rel_clearance < if leg.locked_world_xz.is_some() { 0.055 } else { 0.038 };
            if stance && speed > 0.3 {
                let hip = wm[leg.chain.root_idx].w_axis.truncate();
                let knee = wm[leg.chain.mid_idx].w_axis.truncate();
                let ankle = wm[leg.chain.end_idx].w_axis.truncate();
                let reach = hip.distance(knee) + knee.distance(ankle);
                let anchor = leg.locked_world_xz.unwrap_or([ankle.x, ankle.z]);
                let target = Vec3::new(anchor[0], gy + leg.bind_ankle_height_m * rig.rig_scale, anchor[1]);
                let offset = target - (hip + Vec3::Y * fik.pelvis_offset_y);
                let travel = Vec3::new(delta.x, 0.0, delta.z).normalize_or_zero();
                if offset.dot(travel) < -0.08 {
                    stance = leg.locked_world_xz.is_some() && offset.length() <= reach;
                }
                let drift = (target - ankle).with_y(0.0);
                stance &= drift.length() <= 0.19 && leg.release_remaining_s <= 0.0;
            }
            contacts.push(FootGroundContact {
                ground_y: gy,
                ground_normal: gn,
                stance_phase: stance,
            });
        }

        fik.solve_onto_poses(skel, &mut pose, pos, actor_rot, rig.rig_scale, true, &contacts, 0.92, dt);

        // MEASURE FINAL FK POSE (not internal IK target!)
        let final_wm = compute_world_bone_matrices(skel, &pose, actor_world);
        for b in &pose {
            if !b.translation.is_finite() || !b.rotation.is_finite() || !b.scale.is_finite() {
                metrics.nan_count += 1;
            }
        }
        if let Some(p_idx) = fik.pelvis_idx {
            let py = final_wm[p_idx].w_axis.y;
            if let Some(prev_py) = prev_pelvis_y {
                metrics.max_pelvis_step_mm = metrics.max_pelvis_step_mm.max((py - prev_py).abs() * 1000.0);
            }
            prev_pelvis_y = Some(py);
        }
        if let Some(ref pp) = prev_pose {
            for (a, b) in pp.iter().zip(pose.iter()) {
                let d = a.rotation.angle_between(b.rotation).to_degrees();
                if d.is_finite() {
                    metrics.max_bone_jump_deg = metrics.max_bone_jump_deg.max(d);
                }
            }
        }
        prev_pose = Some(pose.clone());

        for (li, leg) in fik.legs.iter().enumerate() {
            let foot_w = final_wm[leg.chain.end_idx].transform_point3(Vec3::ZERO);
            let (gy, _) = sample_surface(surface, foot_w.x, foot_w.z);
            let sole_h = leg.bind_ankle_height_m * rig.rig_scale;
            let signed_dist = foot_w.y - (gy + sole_h);
            if contacts[li].stance_phase {
                metrics.stance_dist_samples_mm.push(signed_dist.abs() * 1000.0);
                metrics.penetration_samples_mm.push((-signed_dist).max(0.0) * 1000.0);
                if let Some(prev_fw) = prev_foot_world[li] {
                    // Relative to platform!
                    let rel_move = Vec2::new(foot_w.x - prev_fw.x - plat_delta.x, foot_w.z - prev_fw.z - plat_delta.y);
                    metrics.slip_samples_mm.push(rel_move.length() * 1000.0);
                }
                prev_foot_world[li] = Some(foot_w);
            } else {
                prev_foot_world[li] = None;
            }
        }
    }
    let elapsed = t_start.elapsed().as_secs_f64() * 1e6;
    metrics.avg_cpu_us = elapsed / steps.max(1) as f64;
    metrics
}

#[test]
fn baseline_locomotion_metrics_lorenzo() {
    let rig = load_rig_and_locomotion_clips(
        "Lorenzo",
        "projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Meshy75.glb",
    )
    .expect("Lorenzo_Meshy75.glb must be present");
    println!(
        "\n=== BASELINE METRICS: {} (bones={}, scale={:.3}, clips={}) ===",
        rig.name,
        rig.skeleton.bones.len(),
        rig.rig_scale,
        rig.clips.len()
    );

    let scenarios: Vec<(&str, SurfaceKind, Box<dyn Fn(f32) -> (Vec3, f32, &'static str, bool)>)> = vec![
        ("1_Walk_Flat", SurfaceKind::Flat, Box::new(|_| (Vec3::new(0.0, 0.0, 1.6), 0.0, "Walk", false))),
        ("2_Run_Flat", SurfaceKind::Flat, Box::new(|_| (Vec3::new(0.0, 0.0, 4.2), 0.0, "Run", false))),
        ("3_Sprint_Flat", SurfaceKind::Flat, Box::new(|_| (Vec3::new(0.0, 0.0, 6.8), 0.0, "Sprint", false))),
        ("4_WalkBack", SurfaceKind::Flat, Box::new(|_| (Vec3::new(0.0, 0.0, -1.3), 0.0, "WalkBack", true))),
        ("5_Strafe_L", SurfaceKind::Flat, Box::new(|_| (Vec3::new(-1.5, 0.0, 0.0), 0.0, "WalkStrafeL", true))),
        ("6_Diagonal", SurfaceKind::Flat, Box::new(|_| (Vec3::new(1.1, 0.0, 1.1), 0.0, "Walk", true))),
        ("7_Accel_0_to_6", SurfaceKind::Flat, Box::new(|t| {
            let v = (t / 2.0).clamp(0.0, 1.0) * 6.0;
            let st = if v < 0.2 { "Idle" } else if v < 2.8 { "Walk" } else if v < 5.0 { "Run" } else { "Sprint" };
            (Vec3::new(0.0, 0.0, v), 0.0, st, false)
        })),
        ("8_Stop_Run_Idle", SurfaceKind::Flat, Box::new(|t| {
            let v = if t < 1.0 { 4.2 } else { (4.2 * (1.0 - (t - 1.0) / 0.6)).max(0.0) };
            let st = if v > 2.5 { "Run" } else if v > 0.2 { "Walk" } else { "Idle" };
            (Vec3::new(0.0, 0.0, v), 0.0, st, false)
        })),
        ("9_Direction_Change", SurfaceKind::Flat, Box::new(|t| {
            if t < 1.2 { (Vec3::new(0.0, 0.0, 3.8), 0.0, "Run", false) }
            else { (Vec3::new(0.0, 0.0, -3.8), std::f32::consts::PI, "Run", false) }
        })),
        ("10_Slope_Up", SurfaceKind::Slope { grade: 0.22 }, Box::new(|_| (Vec3::new(0.0, 0.0, 1.8), 0.0, "Walk", false))),
        ("11_Step_Up", SurfaceKind::Step { step_z: 1.5, step_h: 0.22 }, Box::new(|_| (Vec3::new(0.0, 0.0, 1.6), 0.0, "Walk", false))),
        ("12_Idle_Walk_Run_Xfade", SurfaceKind::Flat, Box::new(|t| {
            let phase = (t as usize) % 3;
            match phase {
                0 => (Vec3::ZERO, 0.0, "Idle", false),
                1 => (Vec3::new(0.0, 0.0, 1.6), 0.0, "Walk", false),
                _ => (Vec3::new(0.0, 0.0, 4.2), 0.0, "Run", false),
            }
        })),
        ("13_Moving_Platform", SurfaceKind::MovingPlatform { vel_xz: Vec2::new(2.0, 0.0) }, Box::new(|_| (Vec3::new(0.0, 0.0, 1.5), 0.0, "Walk", false))),
    ];

    for (name, surf, f) in &scenarios {
        let m = run_baseline_scenario(&rig, name, 60.0, 2.5, *surf, |t| f(t));
        println!("{}", m.summary_line());
    }
    // Also check 30 Hz and 120 Hz on Walk_Flat
    for hz in [30.0, 120.0] {
        let m = run_baseline_scenario(&rig, "1_Walk_Flat", hz, 2.5, SurfaceKind::Flat, |_| (Vec3::new(0.0, 0.0, 1.6), 0.0, "Walk", false));
        println!("{}", m.summary_line());
    }
}

/// Runs the REFINED (MANDATO MARCO-A01) locomotion pipeline with:
/// - `transition_to_phase_matched` + interruptible pose snapshot + C1 smoothstep crossfade
/// - `compute_stride_and_play_rate` + geometric `apply_stride_warping_directional`
/// - `FootPlacementIkSolver` with moving-platform anchor carry, step pelvis continuity,
///   reach-guaranteed pelvis lowering, smooth progressive lock release, and zero-penetration clamp.
fn run_refined_scenario(
    rig: &LoadedRig,
    scenario_name: &str,
    hz: f32,
    duration_s: f32,
    surface: SurfaceKind,
    motion_fn: impl Fn(f32) -> (Vec3, f32, &'static str, bool, bool), // (vel_world, yaw, state, strafe_locked, grounded)
) -> ScenarioMetrics {
    let dt = 1.0 / hz;
    let steps = (duration_s * hz).round() as usize;
    let skel = &rig.skeleton;
    let mut sm = AnimStateMachine::new("Idle");
    for k in rig.clips.keys() {
        sm.state_clips.insert(k.clone(), k.clone());
    }
    let mut fik = FootPlacementIkSolver::from_humanoid_skeleton(skel);
    fik.calibrate_sole_heights_from_mesh_min_y(skel, rig.bind_min_y);
    let mut stride_speeds: HashMap<String, f32> = HashMap::new();
    let mut pos = Vec3::ZERO;
    let mut prev_foot_world: Vec<Option<Vec3>> = vec![None; fik.legs.len()];
    let mut prev_pelvis_y: Option<f32> = None;
    let mut prev_pose: Option<Vec<BoneTransform>> = None;
    let mut metrics = ScenarioMetrics {
        name: format!("{}@{}Hz", scenario_name, hz as u32),
        ..Default::default()
    };

    let t_start = Instant::now();
    for step in 0..steps {
        let t = step as f32 * dt;
        let (vel_world, yaw, target_state, strafe_locked, grounded) = motion_fn(t);
        let plat_vel = match surface {
            SurfaceKind::MovingPlatform { vel_xz } => vel_xz,
            _ => Vec2::ZERO,
        };
        let plat_delta = plat_vel * dt;
        if plat_delta.length_squared() > 1e-10 {
            fik.advance_platform_anchors(plat_delta);
        }
        let delta = Vec3::new(
            vel_world.x * dt + plat_delta.x,
            0.0,
            vel_world.z * dt + plat_delta.y,
        );
        pos += delta;
        let (gy_center, _) = sample_surface(surface, pos.x, pos.z);
        pos.y = if grounded { gy_center } else { gy_center + 0.65 };
        let speed = Vec2::new(vel_world.x, vel_world.z).length();
        let actor_rot = Quat::from_rotation_y(yaw);

        // Refined phase-matched, interruptible transition
        if rig.clips.contains_key(target_state) && sm.current_state != target_state {
            sm.transition_to_phase_matched(target_state, 0.16, &rig.clips, prev_pose.as_deref());
        }

        let clip = rig
            .clips
            .get(&sm.current_state)
            .or_else(|| rig.clips.get("Idle"))
            .unwrap();
        let sl = sm.current_state.to_ascii_lowercase();
        let nat = *stride_speeds
            .entry(sm.current_state.clone())
            .or_insert_with(|| {
                compute_clip_natural_stride_speed(skel, clip, rig.rig_scale).unwrap_or(
                    if sl.contains("sprint") {
                        6.40
                    } else if sl.contains("run") {
                        4.35
                    } else {
                        1.52
                    },
                )
            });
        let (loco_rate, stride_scale) =
            if sl.contains("walk") || sl.contains("run") || sl.contains("sprint") || sl.contains("strafe") {
                compute_stride_and_play_rate(speed, nat, StrideWarpConfig::default())
            } else {
                (1.0, 1.0)
            };
        sm.current_time += dt * loco_rate;
        let sample_t = if clip.looping && clip.duration > 0.0 {
            sm.current_time % clip.duration
        } else {
            sm.current_time.min(clip.duration)
        };
        let mut pose = Vec::with_capacity(skel.bones.len());
        clip.sample_pose_cyclic_into(sample_t, skel, &mut pose, 0.08);
        if sm.blend_from_state.is_some() || sm.blend_from_pose.is_some() {
            sm.blend_elapsed += dt;
            let raw_alpha = (sm.blend_elapsed / sm.blend_duration.max(0.01)).clamp(0.0, 1.0);
            let alpha = sm.blend_alpha();
            if raw_alpha < 1.0 {
                if let Some(ref snap) = sm.blend_from_pose {
                    for (dst, src) in pose.iter_mut().zip(snap.iter()) {
                        *dst = src.lerp(*dst, alpha);
                    }
                } else if let Some(ref prev_st) = sm.blend_from_state {
                    if let Some(pclip) = rig.clips.get(prev_st) {
                        let pt = (sm.blend_from_time + sm.blend_elapsed) % pclip.duration.max(0.01);
                        let mut p_from = Vec::with_capacity(skel.bones.len());
                        pclip.sample_pose_cyclic_into(pt, skel, &mut p_from, 0.08);
                        for (dst, src) in pose.iter_mut().zip(p_from.iter()) {
                            *dst = src.lerp(*dst, alpha);
                        }
                    }
                }
            } else {
                sm.blend_from_state = None;
                sm.blend_from_pose = None;
            }
        }
        lock_root_bone_in_place(skel, &mut pose, true, !grounded);

        // Refined geometric directional Stride Warping + Orientation Warping
        if grounded && (sl.contains("walk") || sl.contains("run") || sl.contains("sprint") || sl.contains("strafe")) {
            let local_travel = (actor_rot.inverse() * Vec3::new(vel_world.x, 0.0, vel_world.z))
                .try_normalize()
                .unwrap_or(Vec3::Z);
            apply_stride_warping_directional(skel, &mut pose, stride_scale, local_travel);
            if strafe_locked {
                let yaw_delta = local_travel.x.atan2(local_travel.z);
                if yaw_delta.abs() > 0.05 && yaw_delta.abs() < 1.2 {
                    apply_orientation_warping(skel, &mut pose, yaw_delta * 0.55);
                }
            }
        }

        // Measure speed error in steady locomotion (after initial 0.4s)
        if grounded
            && t > 0.4
            && speed > 0.3
            && (sl.contains("walk") || sl.contains("run") || sl.contains("sprint") || sl.contains("strafe"))
        {
            let eff_anim_speed = nat * loco_rate * stride_scale;
            let err_pct = ((eff_anim_speed - speed).abs() / speed) * 100.0;
            metrics.speed_errors_pct.push(err_pct);
        }

        // Refined Foot IK contact detection & solve
        let actor_world =
            Mat4::from_scale_rotation_translation(Vec3::splat(rig.rig_scale), actor_rot, pos);
        let wm = compute_world_bone_matrices(skel, &pose, actor_world);
        let ground_samples: Vec<(f32, Vec3)> = fik
            .legs
            .iter()
            .enumerate()
            .map(|(li, leg)| {
                let fw = wm[leg.chain.end_idx].transform_point3(Vec3::ZERO);
                let [qx, qz] = fik.ground_query_xz(li, fw);
                sample_surface(surface, qx, qz)
            })
            .collect();
        let contacts = if grounded {
            fik.detect_stance_contacts(
                skel,
                &pose,
                pos,
                actor_rot,
                rig.rig_scale,
                speed,
                Vec3::new(vel_world.x, 0.0, vel_world.z),
                &ground_samples,
            )
        } else {
            Vec::new()
        };

        fik.solve_onto_poses(
            skel,
            &mut pose,
            pos,
            actor_rot,
            rig.rig_scale,
            grounded,
            &contacts,
            if grounded { 0.95 } else { 0.0 },
            dt,
        );

        // MEASURE FINAL FK POSE (never internal IK targets!)
        let final_wm = compute_world_bone_matrices(skel, &pose, actor_world);
        for b in &pose {
            if !b.translation.is_finite() || !b.rotation.is_finite() || !b.scale.is_finite() {
                metrics.nan_count += 1;
            }
        }
        if let Some(p_idx) = fik.pelvis_idx {
            let py = final_wm[p_idx].w_axis.y;
            if let Some(prev_py) = prev_pelvis_y {
                metrics.max_pelvis_step_mm =
                    metrics.max_pelvis_step_mm.max((py - prev_py).abs() * 1000.0);
            }
            prev_pelvis_y = Some(py);
        }
        if let Some(ref pp) = prev_pose {
            for (a, b) in pp.iter().zip(pose.iter()) {
                let d = a.rotation.angle_between(b.rotation).to_degrees();
                if d.is_finite() {
                    metrics.max_bone_jump_deg = metrics.max_bone_jump_deg.max(d);
                }
            }
        }
        prev_pose = Some(pose.clone());

        if grounded {
            for (li, leg) in fik.legs.iter().enumerate() {
                let foot_w = final_wm[leg.chain.end_idx].transform_point3(Vec3::ZERO);
                let (gy, _) = sample_surface(surface, foot_w.x, foot_w.z);
                let sole_h = leg.bind_ankle_height_m * rig.rig_scale;
                let signed_dist = foot_w.y - (gy + sole_h);
                if contacts[li].stance_phase {
                    metrics.stance_dist_samples_mm.push(signed_dist.abs() * 1000.0);
                    metrics
                        .penetration_samples_mm
                        .push((-signed_dist).max(0.0) * 1000.0);
                    if let Some(prev_fw) = prev_foot_world[li] {
                        let rel_move = Vec2::new(
                            foot_w.x - prev_fw.x - plat_delta.x,
                            foot_w.z - prev_fw.z - plat_delta.y,
                        );
                        metrics.slip_samples_mm.push(rel_move.length() * 1000.0);
                    }
                    prev_foot_world[li] = Some(foot_w);
                } else {
                    prev_foot_world[li] = None;
                }
            }
        } else {
            // Verify Foot Lock is NEVER held while airborne!
            assert!(
                fik.legs.iter().all(|l| l.locked_world_xz.is_none()),
                "Foot lock must be released during airborne phase!"
            );
            for slot in &mut prev_foot_world {
                *slot = None;
            }
        }
    }
    let elapsed = t_start.elapsed().as_secs_f64() * 1e6;
    metrics.avg_cpu_us = elapsed / steps.max(1) as f64;
    metrics
}

#[test]
fn refined_locomotion_suite_lorenzo_all_scenarios_and_tick_rates() {
    let rig = load_rig_and_locomotion_clips(
        "Lorenzo",
        "projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Meshy75.glb",
    )
    .expect("Lorenzo_Meshy75.glb must be present");
    println!(
        "\n=== REFINED METRICS (AFTER): {} (bones={}, scale={:.3}, clips={}) ===",
        rig.name,
        rig.skeleton.bones.len(),
        rig.rig_scale,
        rig.clips.len()
    );

    let scenarios: Vec<(
        &str,
        SurfaceKind,
        Box<dyn Fn(f32) -> (Vec3, f32, &'static str, bool, bool)>,
    )> = vec![
        ("1_Walk_Flat", SurfaceKind::Flat, Box::new(|_| (Vec3::new(0.0, 0.0, 1.6), 0.0, "Walk", false, true))),
        ("2_Run_Flat", SurfaceKind::Flat, Box::new(|_| (Vec3::new(0.0, 0.0, 4.2), 0.0, "Run", false, true))),
        ("3_Sprint_Flat", SurfaceKind::Flat, Box::new(|_| (Vec3::new(0.0, 0.0, 6.8), 0.0, "Sprint", false, true))),
        ("4_WalkBack", SurfaceKind::Flat, Box::new(|_| (Vec3::new(0.0, 0.0, -1.3), 0.0, "WalkBack", true, true))),
        ("5_Strafe_L", SurfaceKind::Flat, Box::new(|_| (Vec3::new(-1.5, 0.0, 0.0), 0.0, "WalkStrafeL", true, true))),
        ("6_Diagonal", SurfaceKind::Flat, Box::new(|_| (Vec3::new(1.1, 0.0, 1.1), 0.0, "Walk", true, true))),
        ("7_Accel_0_to_6", SurfaceKind::Flat, Box::new(|t| {
            let v = (t / 2.0).clamp(0.0, 1.0) * 6.0;
            let st = if v < 0.2 { "Idle" } else if v < 2.8 { "Walk" } else if v < 5.0 { "Run" } else { "Sprint" };
            (Vec3::new(0.0, 0.0, v), 0.0, st, false, true)
        })),
        ("8_Stop_Run_Idle", SurfaceKind::Flat, Box::new(|t| {
            let v = if t < 1.0 { 4.2 } else { (4.2 * (1.0 - (t - 1.0) / 0.6)).max(0.0) };
            let st = if v > 2.5 { "Run" } else if v > 0.2 { "Walk" } else { "Idle" };
            (Vec3::new(0.0, 0.0, v), 0.0, st, false, true)
        })),
        ("9_Direction_Change", SurfaceKind::Flat, Box::new(|t| {
            if t < 1.2 { (Vec3::new(0.0, 0.0, 3.8), 0.0, "Run", false, true) }
            else { (Vec3::new(0.0, 0.0, -3.8), std::f32::consts::PI, "Run", false, true) }
        })),
        ("10_Slope_Up", SurfaceKind::Slope { grade: 0.22 }, Box::new(|_| (Vec3::new(0.0, 0.0, 1.8), 0.0, "Walk", false, true))),
        ("11_Step_Up", SurfaceKind::Step { step_z: 1.5, step_h: 0.22 }, Box::new(|_| (Vec3::new(0.0, 0.0, 1.6), 0.0, "Walk", false, true))),
        ("12_Idle_Walk_Run_Xfade", SurfaceKind::Flat, Box::new(|t| {
            let phase = (t as usize) % 3;
            match phase {
                0 => (Vec3::ZERO, 0.0, "Idle", false, true),
                1 => (Vec3::new(0.0, 0.0, 1.6), 0.0, "Walk", false, true),
                _ => (Vec3::new(0.0, 0.0, 4.2), 0.0, "Run", false, true),
            }
        })),
        ("13_Moving_Platform", SurfaceKind::MovingPlatform { vel_xz: Vec2::new(2.0, 0.0) }, Box::new(|_| (Vec3::new(0.0, 0.0, 1.5), 0.0, "Walk", false, true))),
        ("14_Airborne_Release", SurfaceKind::Flat, Box::new(|t| {
            let grounded = t < 0.8 || t > 1.4;
            (Vec3::new(0.0, 0.0, 2.5), 0.0, "Run", false, grounded)
        })),
    ];

    let mut failures = Vec::new();
    for (name, surf, f) in &scenarios {
        let m = run_refined_scenario(&rig, name, 60.0, 2.5, *surf, |t| f(t));
        println!("{}", m.summary_line());
        if m.nan_count != 0 {
            failures.push(format!("{} had {} NaN transforms", m.name, m.nan_count));
        }
        let slip_p95 = percentile(&m.slip_samples_mm, 0.95);
        let pen_p95 = percentile(&m.penetration_samples_mm, 0.95);
        if slip_p95 >= 5.0 {
            failures.push(format!("{} slip P95 {:.2}mm >= 5.0mm", m.name, slip_p95));
        }
        if pen_p95 >= 3.0 {
            failures.push(format!("{} penetration P95 {:.2}mm >= 3.0mm", m.name, pen_p95));
        }
        if !matches!(*name, "7_Accel_0_to_6" | "8_Stop_Run_Idle" | "12_Idle_Walk_Run_Xfade" | "14_Airborne_Release") {
            let spd_err = percentile(&m.speed_errors_pct, 0.50);
            if spd_err >= 3.0 {
                failures.push(format!("{} speed error {:.2}% >= 3.0%", m.name, spd_err));
            }
        }
    }
    for (k, c) in &rig.clips {
        let nat = compute_clip_natural_stride_speed(&rig.skeleton, c, rig.rig_scale);
        println!("  clip {:<14} dur={:.3}s nat={:?}", k, c.duration, nat);
    }
    assert!(failures.is_empty(), "Scenario target failures:\n{}", failures.join("\n"));

    // Verify 30 Hz and 120 Hz tick-rate invariance on Walk_Flat & Moving_Platform
    for hz in [30.0, 120.0] {
        let m = run_refined_scenario(&rig, "1_Walk_Flat", hz, 2.5, SurfaceKind::Flat, |_| (Vec3::new(0.0, 0.0, 1.6), 0.0, "Walk", false, true));
        println!("{}", m.summary_line());
        assert_eq!(m.nan_count, 0);
        assert!(percentile(&m.slip_samples_mm, 0.95) < 5.0);
        assert!(percentile(&m.penetration_samples_mm, 0.95) < 3.0);

        let mp = run_refined_scenario(&rig, "13_Moving_Platform", hz, 2.5, SurfaceKind::MovingPlatform { vel_xz: Vec2::new(2.0, 0.0) }, |_| (Vec3::new(0.0, 0.0, 1.5), 0.0, "Walk", false, true));
        println!("{}", mp.summary_line());
        assert_eq!(mp.nan_count, 0);
        assert!(percentile(&mp.slip_samples_mm, 0.95) < 5.0);
    }

    // Verify LBS & DQS CPU skinning produce zero NaNs on Lorenzo's real mesh
    if let Some(ref mesh) = rig.first_mesh {
        let bind_pose: Vec<BoneTransform> = rig.skeleton.bones.iter().map(|b| b.local_bind_pose).collect();
        let skin_mats = rig.skeleton.compute_skin_matrices(&bind_pose);
        let mut lbs_out = Vec::with_capacity(mesh.vertices.len());
        apply_cpu_skinning_sequential(mesh, &skin_mats, &mut lbs_out);
        assert!(lbs_out.iter().all(|v| v.position.iter().all(|c| c.is_finite())));
        let dqs_out = apply_dual_quaternion_skinning_vertices(mesh, &skin_mats);
        assert!(dqs_out.iter().all(|v| v.position.iter().all(|c| c.is_finite())));
    }
}

const CHARACTER_RIGS: [(&str, &str); 12] = [
        ("Lorenzo", "projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Meshy75.glb"),
        ("Lorenzo_Rig", "projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Rig.glb"),
        ("Band_Bassista", "projects/MetallariVsTruzzi/Content/Characters/Band/Band_Bassista.glb"),
        ("Band_Batterista", "projects/MetallariVsTruzzi/Content/Characters/Band/Band_Batterista.glb"),
        ("Band_Chitarrista", "projects/MetallariVsTruzzi/Content/Characters/Band/Band_Chitarrista.glb"),
        ("Salvo_Ironclad", "projects/MetallariVsTruzzi/Content/Characters/Salvo/Salvo_Ironclad.glb"),
        ("Salvo_Meshy75", "projects/MetallariVsTruzzi/Content/Characters/Salvo_M75/Salvo_Meshy75.glb"),
        ("Nicolo_Boss", "projects/MetallariVsTruzzi/Content/Characters/Nicolo/Nicolo_Boss.glb"),
        ("Persona_Civilian", "projects/MetallariVsTruzzi/Content/Characters/Civilians/Persona_Civilian.glb"),
        ("Metalhead_Friend", "projects/MetallariVsTruzzi/Content/Characters/Metalheads/Metalhead_Friend.glb"),
        ("Truzzo_01", "projects/MetallariVsTruzzi/Content/Characters/Truzzi/Truzzo_01.glb"),
        ("Truzzo_02", "projects/MetallariVsTruzzi/Content/Characters/Truzzi/Truzzo_02.glb"),
    ];

#[test]
fn refined_locomotion_multi_rig_validation() {
    let rigs = CHARACTER_RIGS;

    println!("\n=== MULTI-RIG VALIDATION (Walk + Slope + Moving Platform + DQS/LBS Skinning) ===");
    let mut validated = 0usize;
    for (name, path) in rigs {
        let Some(rig) = load_rig_and_locomotion_clips(name, path) else {
            println!("SKIP {} (not found at {})", name, path);
            continue;
        };
        let m_walk = run_refined_scenario(&rig, &format!("{name}:Walk"), 60.0, 2.0, SurfaceKind::Flat, |_| (Vec3::new(0.0, 0.0, 1.6), 0.0, "Walk", false, true));
        let m_slope = run_refined_scenario(&rig, &format!("{name}:Slope"), 60.0, 2.0, SurfaceKind::Slope { grade: 0.20 }, |_| (Vec3::new(0.0, 0.0, 1.8), 0.0, "Walk", false, true));
        let m_plat = run_refined_scenario(&rig, &format!("{name}:Platform"), 60.0, 2.0, SurfaceKind::MovingPlatform { vel_xz: Vec2::new(2.0, 0.0) }, |_| (Vec3::new(0.0, 0.0, 1.5), 0.0, "Walk", false, true));
        println!("{} | bones={} scale={:.3}", m_walk.summary_line(), rig.skeleton.bones.len(), rig.rig_scale);
        println!("{} | bones={} scale={:.3}", m_slope.summary_line(), rig.skeleton.bones.len(), rig.rig_scale);
        println!("{} | bones={} scale={:.3}", m_plat.summary_line(), rig.skeleton.bones.len(), rig.rig_scale);

        for m in [&m_walk, &m_slope, &m_plat] {
            assert_eq!(m.nan_count, 0, "{} had NaNs", m.name);
            assert!(percentile(&m.slip_samples_mm, 0.95) < 5.0, "{} slip P95 >= 5mm", m.name);
            assert!(percentile(&m.penetration_samples_mm, 0.95) < 3.0, "{} pen P95 >= 3mm", m.name);
            assert!(percentile(&m.speed_errors_pct, 0.50) < 3.0, "{} speed error >= 3%", m.name);
        }

        // Verify LBS & DQS skinning preserve finite geometry on every rig
        if let Some(ref mesh) = rig.first_mesh {
            let bind_pose: Vec<BoneTransform> = rig.skeleton.bones.iter().map(|b| b.local_bind_pose).collect();
            let skin_mats = rig.skeleton.compute_skin_matrices(&bind_pose);
            let mut lbs_out = Vec::with_capacity(mesh.vertices.len());
            apply_cpu_skinning_sequential(mesh, &skin_mats, &mut lbs_out);
            assert!(lbs_out.iter().all(|v| v.position.iter().all(|c| c.is_finite())));
            let dqs_out = apply_dual_quaternion_skinning_vertices(mesh, &skin_mats);
            assert!(dqs_out.iter().all(|v| v.position.iter().all(|c| c.is_finite())));
        }
        validated += 1;
    }
    assert!(validated >= 8, "Expected at least 8 character rigs validated, got {validated}");
}

// ============================================================================
// MARCO-A02: PELVIS STABILIZATION, JUMP & LANDING, DIRECTIONAL TRANSITIONS
// ============================================================================

#[derive(Default, Debug)]
struct A02Metrics {
    name: String,
    slip_samples_mm: Vec<f32>,
    penetration_samples_mm: Vec<f32>,
    stance_dist_samples_mm: Vec<f32>,
    speed_errors_pct: Vec<f32>,
    clip_step_mm: f32,
    root_correction_mm: f32,
    ik_offset_mm: f32,
    contact_step_mm: f32,
    gap_ms: f32,
    contact_stance: usize,
    contact_slip_samples: usize,
    impacts: Vec<f32>,
    pelvis_steps_mm: Vec<f32>,
    pelvis_vel_m_s: Vec<f32>,
    pelvis_accel_m_s2: Vec<f32>,
    max_bone_jump_deg: f32,
    stance_samples: usize,
    airborne_samples: usize,
    landing_samples: usize,
    premature_locks: usize,
    landing_contact_delay_ms: Option<f32>,
    nan_count: usize,
    avg_cpu_us: f64,
}

impl A02Metrics {
    fn summary_line(&self) -> String {
        format!(
            "{:<26} | slipP95={:5.2}mm | penP95={:4.2}mm | distP95={:5.2}mm | pelvP95={:5.1}mm pelvMax={:5.1}mm | vMax={:4.2}m/s aMax={:5.1}m/s2 | spdErr={:4.1}% | st={} air={} land={} premLock={} | contact={:.2} clipStep={:.1} blendRootOff={:.1} ikOff={:.1} D50/99/max={:.2}/{:.2}/{:.2} gapMs={:.1} | NaN={} | cpu={:5.1}us",
            self.name,
            percentile(&self.slip_samples_mm, 0.95),
            percentile(&self.penetration_samples_mm, 0.95),
            percentile(&self.stance_dist_samples_mm, 0.95),
            percentile(&self.pelvis_steps_mm, 0.95),
            self.pelvis_steps_mm.iter().copied().fold(0.0_f32, f32::max),
            self.pelvis_vel_m_s.iter().copied().fold(0.0_f32, f32::max),
            self.pelvis_accel_m_s2.iter().copied().fold(0.0_f32, f32::max),
            percentile(&self.speed_errors_pct, 0.50),
            self.stance_samples,
            self.airborne_samples,
            self.landing_samples,
            self.premature_locks,
            self.contact_step_mm, self.clip_step_mm, self.root_correction_mm, self.ik_offset_mm,
            percentile(&self.stance_dist_samples_mm, 0.5),
            percentile(&self.stance_dist_samples_mm, 0.99),
            percentile(&self.stance_dist_samples_mm, 1.0), self.gap_ms,
            self.nan_count,
            self.avg_cpu_us,
        )
    }
}

fn run_a02_physics_scenario(
    rig: &LoadedRig,
    scenario_name: &str,
    hz: f32,
    duration_s: f32,
    surface: SurfaceKind,
    start_pos: Vec3,
    start_vel_y: f32,
    driver_fn: impl Fn(f32, &mut PlayerController, &mut Camera) -> (PlayerInput, bool),
) -> A02Metrics {
    let dt = 1.0 / hz;
    let steps = (duration_s * hz).round() as usize;
    let skel = &rig.skeleton;
    let mut sm = AnimStateMachine::new("Idle");
    for k in rig.clips.keys() {
        sm.state_clips.insert(k.clone(), k.clone());
    }
    let mut fik = FootPlacementIkSolver::from_humanoid_skeleton(skel);
    fik.calibrate_sole_heights_from_mesh_min_y(skel, rig.bind_min_y);
    let mut stride_speeds: HashMap<String, f32> = HashMap::new();

    let mut ctrl = PlayerController::default();
    ctrl.position = start_pos;
    ctrl.velocity_y = start_vel_y;
    ctrl.grounded = start_vel_y == 0.0
        && (start_pos.y - sample_surface(surface, start_pos.x, start_pos.z).0).abs() < 0.05;
    ctrl.use_flat_ground_clamp = false;
    let mut cam = Camera::default();
    cam.position = start_pos + Vec3::new(0.0, 2.0, -4.5);
    cam.target = start_pos + Vec3::new(0.0, 1.0, 0.0);

    let mut last_clip: Option<(&AnimationClip, f32)> = None;
    let mut gaps = vec![0.0_f32; fik.legs.len()];
    let mut previous_pre_ik: Option<Vec<BoneTransform>> = None;
    let mut prev_grounded = ctrl.grounded;
    let mut landing_elapsed_s = 10.0_f32;
    let mut contact_time_s: Option<f32> = None;
    let mut prev_foot_world: Vec<Option<Vec3>> = vec![None; fik.legs.len()];
    let mut prev_pelvis_y: Option<f32> = None;
    let mut prev_pelvis_vel_y: Option<f32> = None;
    let mut prev_pose: Option<Vec<BoneTransform>> = None;
    let mut prev_yaw = ctrl.yaw;
    let mut metrics = A02Metrics {
        name: format!("{}@{}Hz", scenario_name, hz as u32),
        ..Default::default()
    };

    let t_start = Instant::now();
    for step in 0..steps {
        let t = step as f32 * dt;
        let prev_pos = ctrl.position;
        let (inp, strafe_locked) = driver_fn(t, &mut ctrl, &mut cam);
        ctrl.update(inp, dt, &mut cam);

        // Controlled surface collision (flat, slope, or step)
        let (surf_y, _) = sample_surface(surface, ctrl.position.x, ctrl.position.z);
        ctrl.ground_y = surf_y;
        let supported = ctrl.position.y <= surf_y + 0.002 && ctrl.velocity_y <= 0.05;
        let clamped_pos = if supported {
            Vec3::new(ctrl.position.x, surf_y, ctrl.position.z)
        } else {
            ctrl.position
        };
        ctrl.apply_collision_result(clamped_pos, supported);

        if !prev_grounded && ctrl.grounded {
            landing_elapsed_s = 0.0;
            contact_time_s = Some(t);
            metrics.impacts.push(ctrl.last_landing_impact_speed);
            fik.trigger_landing_compression(ctrl.last_landing_impact_speed, 0.11);
        } else if ctrl.grounded {
            landing_elapsed_s = (landing_elapsed_s + dt).min(10.0);
        } else {
            landing_elapsed_s = 0.0;
        }
        prev_grounded = ctrl.grounded;

        let delta = ctrl.position - prev_pos;
        let speed = Vec2::new(delta.x, delta.z).length() / dt.max(1e-5);
        let actor_rot = Quat::from_rotation_y(ctrl.yaw);

        let mut yaw_delta = ctrl.yaw - prev_yaw;
        while yaw_delta > std::f32::consts::PI {
            yaw_delta -= std::f32::consts::TAU;
        }
        while yaw_delta < -std::f32::consts::PI {
            yaw_delta += std::f32::consts::TAU;
        }
        prev_yaw = ctrl.yaw;
        let yaw_rate_deg = (yaw_delta / dt).to_degrees();

        let jump_decision = resolve_jump_landing_state(
            ctrl.grounded,
            ctrl.velocity_y,
            ctrl.last_landing_impact_speed,
            landing_elapsed_s,
            speed,
            &rig.clips,
            JumpLandingProfile::default(),
        );

        let target_state = if let Some(jd) = jump_decision {
            if let Some(ct) = contact_time_s {
                if !jd.is_airborne && metrics.landing_contact_delay_ms.is_none() {
                    metrics.landing_contact_delay_ms = Some((t - ct) * 1000.0);
                }
            }
            if !jd.is_airborne {
                metrics.landing_samples += 1;
            }
            jd.clip_tag
        } else if speed > 5.2 && inp.sprint && rig.clips.contains_key("Sprint") {
            "Sprint"
        } else if speed > 3.1 && rig.clips.contains_key("Run") {
            "Run"
        } else if speed > 0.15 {
            if strafe_locked && inp.right < -0.5 && rig.clips.contains_key("WalkStrafeL") {
                "WalkStrafeL"
            } else if strafe_locked && inp.right > 0.5 && rig.clips.contains_key("WalkStrafeR") {
                "WalkStrafeR"
            } else if strafe_locked && inp.forward < -0.5 && rig.clips.contains_key("WalkBack") {
                "WalkBack"
            } else {
                "Walk"
            }
        } else if let Some((turn_tag, _)) = resolve_directional_turn_clip(
            speed,
            yaw_rate_deg * dt * 8.0,
            &rig.clips,
            DirectionalTurnProfile::default(),
        ) {
            turn_tag
        } else {
            "Idle"
        };

        let xfade = jump_decision.map_or(0.16, |d| d.blend_duration_s);
        if rig.clips.contains_key(target_state) && sm.current_state != target_state {
            sm.transition_to_phase_matched(target_state, xfade, &rig.clips, previous_pre_ik.as_deref());
        }

        let clip = rig
            .clips
            .get(&sm.current_state)
            .or_else(|| rig.clips.get("Idle"))
            .unwrap();
        let sl = sm.current_state.to_ascii_lowercase();
        let nat = *stride_speeds
            .entry(sm.current_state.clone())
            .or_insert_with(|| {
                compute_clip_natural_stride_speed(skel, clip, rig.rig_scale).unwrap_or(
                    if sl.contains("sprint") {
                        6.40
                    } else if sl.contains("run") {
                        4.35
                    } else {
                        1.52
                    },
                )
            });
        let (loco_rate, stride_scale) =
            if sl.contains("walk") || sl.contains("run") || sl.contains("sprint") || sl.contains("strafe") {
                compute_stride_and_play_rate(speed, nat, StrideWarpConfig::default())
            } else {
                (1.0, 1.0)
            };
        sm.current_time += dt * loco_rate;
        let sample_t = if clip.looping && clip.duration > 0.0 {
            sm.current_time % clip.duration
        } else {
            sm.current_time.min(clip.duration)
        };
        let mut pose = Vec::with_capacity(skel.bones.len());
        clip.sample_pose_cyclic_into(sample_t, skel, &mut pose, 0.08);
        let hip = fik.pelvis_idx.expect("missing pelvis");
        // Only the hip ancestry is needed for the unwarped clip height.
        let mut point = pose[hip].translation;
        let mut parent = skel.bones[hip].parent;
        while let Some(index) = parent {
            point = pose[index].to_mat4().transform_point3(point);
            parent = skel.bones[index].parent;
        }
        let raw_y = skel.root_transform.transform_point3(point).y * rig.rig_scale;
        if let Some((state, last)) = &last_clip {
            if std::ptr::eq(*state, clip) {
                metrics.clip_step_mm = metrics.clip_step_mm.max((raw_y - last).abs() * 1000.0);
            }
        }
        last_clip = Some((clip, raw_y));
        let outgoing = sm.blend_from_state.as_ref().and_then(|s| rig.clips.get(s));
        blend_locomotion_pose(
            skel, &mut pose, &mut sm, outgoing, previous_pre_ik.as_deref(),
            !ctrl.grounded || jump_decision.is_some(), dt,
        );
        previous_pre_ik.get_or_insert_with(Vec::new).clone_from(&pose);
        engine_animation::player_skin::preserve_limb_lengths(skel, &mut pose);

        if ctrl.grounded && (sl.contains("walk") || sl.contains("run") || sl.contains("sprint") || sl.contains("strafe")) {
            let local_travel = (actor_rot.inverse() * Vec3::new(delta.x, 0.0, delta.z))
                .try_normalize()
                .unwrap_or(Vec3::Z);
            apply_stride_warping_directional(skel, &mut pose, stride_scale, local_travel);
            if strafe_locked {
                let yd = local_travel.x.atan2(local_travel.z);
                if yd.abs() > 0.05 && yd.abs() < 1.2 {
                    apply_orientation_warping(skel, &mut pose, yd * 0.55);
                }
            } else if yaw_delta.abs() > 0.015 {
                apply_directional_turn_warping(
                    skel,
                    &mut pose,
                    (yaw_delta * 2.5).clamp(-0.55, 0.55),
                    DirectionalTurnWarpConfig::default(),
                );
            }
        }

        if ctrl.grounded && t > 0.4 && speed > 0.3 && (sl.contains("walk") || sl.contains("run") || sl.contains("sprint") || sl.contains("strafe")) {
            let eff_anim_speed = nat * loco_rate * stride_scale;
            metrics.speed_errors_pct.push(((eff_anim_speed - speed).abs() / speed) * 100.0);
        }

        let actor_world =
            Mat4::from_scale_rotation_translation(Vec3::splat(rig.rig_scale), actor_rot, ctrl.position);
        let wm = compute_world_bone_matrices(skel, &pose, actor_world);
        let ground_samples: Vec<(f32, Vec3)> = fik
            .legs
            .iter()
            .enumerate()
            .map(|(li, leg)| {
                let fw = wm[leg.chain.end_idx].transform_point3(Vec3::ZERO);
                let [qx, qz] = fik.ground_query_xz(li, fw);
                sample_surface(surface, qx, qz)
            })
            .collect();
        let contacts = if ctrl.grounded {
            fik.detect_stance_contacts(
                skel,
                &pose,
                ctrl.position,
                actor_rot,
                rig.rig_scale,
                speed,
                Vec3::new(delta.x, 0.0, delta.z),
                &ground_samples,
            )
        } else {
            Vec::new()
        };

        fik.solve_onto_poses(
            skel,
            &mut pose,
            ctrl.position,
            actor_rot,
            rig.rig_scale,
            ctrl.grounded,
            &contacts,
            if ctrl.grounded { 0.92 } else { 0.0 },
            dt,
        );

        let final_wm = compute_world_bone_matrices(skel, &pose, actor_world);
        for b in &pose {
            if !b.translation.is_finite() || !b.rotation.is_finite() || !b.scale.is_finite() {
                metrics.nan_count += 1;
            }
        }
        if let Some(p_idx) = fik.pelvis_idx {
            // Measure pelvis in model space (relative to physics capsule root) during airborne/landing
            // so ballistic capsule trajectory isn't conflated with skeletal animation pops.
            let py = final_wm[p_idx].w_axis.y - ctrl.position.y;
            let pre_ik = wm[p_idx].w_axis.y - ctrl.position.y;
            metrics.root_correction_mm = metrics.root_correction_mm.max((raw_y - pre_ik).abs() * 1000.0);
            metrics.ik_offset_mm = metrics.ik_offset_mm.max((py - pre_ik).abs() * 1000.0);
            if let Some(prev_py) = prev_pelvis_y {
                let step_m = (py - prev_py).abs();
                let vel_y = (py - prev_py) / dt;
                if contact_time_s.is_some_and(|ct| t - ct <= 0.55) {
                    metrics.contact_step_mm = metrics.contact_step_mm.max(step_m * 1000.0);
                }
                metrics.pelvis_steps_mm.push(step_m * 1000.0);
                metrics.pelvis_vel_m_s.push(vel_y.abs());
                if let Some(pv) = prev_pelvis_vel_y {
                    metrics.pelvis_accel_m_s2.push(((vel_y - pv) / dt).abs());
                }
                prev_pelvis_vel_y = Some(vel_y);
            }
            prev_pelvis_y = Some(py);
        }
        if let Some(ref pp) = prev_pose {
            for (a, b) in pp.iter().zip(pose.iter()) {
                let d = a.rotation.angle_between(b.rotation).to_degrees();
                if d.is_finite() {
                    metrics.max_bone_jump_deg = metrics.max_bone_jump_deg.max(d);
                }
            }
        }
        prev_pose = Some(pose.clone());

        if ctrl.grounded {
            for (li, leg) in fik.legs.iter().enumerate() {
                let foot_w = final_wm[leg.chain.end_idx].transform_point3(Vec3::ZERO);
                let (gy, _) = sample_surface(surface, foot_w.x, foot_w.z);
                let sole_h = leg.bind_ankle_height_m * rig.rig_scale;
                let signed_dist = foot_w.y - (gy + sole_h);
                // Use the pre-solve stance decision even if the solver released its anchor.
                gaps[li] = if contacts[li].stance_phase && signed_dist > 0.005 {
                    gaps[li] + dt * 1000.0
                } else { 0.0 };
                metrics.gap_ms = metrics.gap_ms.max(gaps[li]);
                if contacts[li].stance_phase {
                    if contact_time_s.is_some_and(|ct| t - ct <= 0.55) {
                        metrics.contact_stance += 1;
                        metrics.contact_slip_samples += usize::from(prev_foot_world[li].is_some());
                    }
                    metrics.stance_samples += 1;
                    metrics.stance_dist_samples_mm.push(signed_dist.abs() * 1000.0);
                    metrics.penetration_samples_mm.push((-signed_dist).max(0.0) * 1000.0);
                    if let Some(prev_fw) = prev_foot_world[li] {
                        let rel_move = Vec2::new(foot_w.x - prev_fw.x, foot_w.z - prev_fw.z);
                        metrics.slip_samples_mm.push(rel_move.length() * 1000.0);
                    }
                    prev_foot_world[li] = Some(foot_w);
                } else {
                    prev_foot_world[li] = None;
                }
            }
        } else {
            gaps.fill(0.0);
            metrics.airborne_samples += 1;
            if fik.legs.iter().any(|l| l.locked_world_xz.is_some()) {
                metrics.premature_locks += 1;
            }
            for slot in &mut prev_foot_world {
                *slot = None;
            }
        }
    }
    metrics.avg_cpu_us = t_start.elapsed().as_secs_f64() * 1e6 / steps.max(1) as f64;
    metrics
}

#[test]
fn a02_advanced_locomotion_lorenzo_suite() {
    let rig = load_rig_and_locomotion_clips(
        "Lorenzo",
        "projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Meshy75.glb",
    )
    .expect("Lorenzo_Meshy75.glb must be present");
    println!(
        "\n=== MARCO-A02 SUITE: {} (bones={}, scale={:.3}, clips={}) ===",
        rig.name,
        rig.skeleton.bones.len(),
        rig.rig_scale,
        rig.clips.len()
    );

    let mut all_metrics = Vec::new();
    // Jumps from Idle, Walk, Run, Sprint + Heavy Landing + Slope Landing
    all_metrics.push(run_a02_physics_scenario(
        &rig, "J1_Jump_Idle", 60.0, 2.2, SurfaceKind::Flat, Vec3::ZERO, 0.0,
        |t, _, _| (PlayerInput { jump: (0.25..0.45).contains(&t), ..Default::default() }, false),
    ));
    all_metrics.push(run_a02_physics_scenario(
        &rig, "J2_Jump_Walk", 60.0, 2.2, SurfaceKind::Flat, Vec3::ZERO, 0.0,
        |t, c, _| { c.walk_speed = 1.6; (PlayerInput { forward: 1.0, jump: (0.45..0.65).contains(&t), ..Default::default() }, false) },
    ));
    all_metrics.push(run_a02_physics_scenario(
        &rig, "J3_Jump_Run", 60.0, 3.0, SurfaceKind::Flat, Vec3::ZERO, 0.0,
        |t, c, _| {
            if t < 0.6 {
                c.walk_speed = 1.6;
                (PlayerInput { forward: 1.0, ..Default::default() }, false)
            } else {
                c.walk_speed = 4.5;
                (PlayerInput { forward: 1.0, jump: (0.95..1.15).contains(&t), ..Default::default() }, false)
            }
        },
    ));
    all_metrics.push(run_a02_physics_scenario(
        &rig, "J4_Jump_Sprint", 60.0, 3.0, SurfaceKind::Flat, Vec3::ZERO, 0.0,
        |t, c, _| {
            if t < 0.6 {
                c.walk_speed = 1.6;
                (PlayerInput { forward: 1.0, ..Default::default() }, false)
            } else {
                c.walk_speed = 4.5;
                (PlayerInput { forward: 1.0, sprint: true, jump: (0.95..1.15).contains(&t), ..Default::default() }, false)
            }
        },
    ));
    all_metrics.push(run_a02_physics_scenario(
        &rig, "J5_Heavy_Landing", 60.0, 1.8, SurfaceKind::Flat, Vec3::new(0.0, 3.4, 0.0), -8.5,
        |_, _, _| (PlayerInput::default(), false),
    ));
    all_metrics.push(run_a02_physics_scenario(
        &rig, "J6_Slope_Landing", 60.0, 2.2, SurfaceKind::Slope { grade: 0.22 }, Vec3::new(0.0, 1.5, 0.0), -2.5,
        |_, _, _| (PlayerInput { forward: 0.6, ..Default::default() }, false),
    ));
    // Directional transitions: Turn in place (45/90/135/180), 90 deg cut, 180 pivot, combined sequence
    all_metrics.push(run_a02_physics_scenario(
        &rig, "D1_TurnInPlace_90_180", 60.0, 2.5, SurfaceKind::Flat, Vec3::ZERO, 0.0,
        |t, c, _| {
            if t > 0.3 && t < 0.7 { c.yaw += 0.04; }
            else if t >= 1.0 && t < 1.5 { c.yaw -= 0.09; }
            (PlayerInput::default(), false)
        },
    ));
    all_metrics.push(run_a02_physics_scenario(
        &rig, "D2_Cut_90deg_Run", 60.0, 2.8, SurfaceKind::Flat, Vec3::ZERO, 0.0,
        |t, c, _| {
            c.walk_speed = 2.6;
            if t < 1.2 { (PlayerInput { forward: 1.0, ..Default::default() }, false) }
            else { (PlayerInput { right: 1.0, ..Default::default() }, false) }
        },
    ));
    all_metrics.push(run_a02_physics_scenario(
        &rig, "D3_Pivot_180deg_Run", 60.0, 2.8, SurfaceKind::Flat, Vec3::ZERO, 0.0,
        |t, c, _| {
            c.walk_speed = 2.6;
            if t < 1.2 { (PlayerInput { forward: 1.0, ..Default::default() }, false) }
            else { (PlayerInput { forward: -1.0, ..Default::default() }, false) }
        },
    ));
    all_metrics.push(run_a02_physics_scenario(
        &rig, "C1_Run_Jump_Land_Turn", 60.0, 3.5, SurfaceKind::Flat, Vec3::ZERO, 0.0,
        |t, c, _| {
            if t < 0.5 {
                c.walk_speed = 1.6;
                (PlayerInput { forward: 1.0, ..Default::default() }, false)
            } else if t < 2.0 {
                c.walk_speed = 4.5;
                (PlayerInput { forward: 1.0, jump: (0.80..1.00).contains(&t), ..Default::default() }, false)
            } else {
                c.walk_speed = 1.8;
                (PlayerInput { right: 1.0, ..Default::default() }, false)
            }
        },
    ));
    // 30 Hz and 120 Hz verification on Jump + Combined sequence
    for hz in [30.0, 120.0] {
        all_metrics.push(run_a02_physics_scenario(
            &rig, "C1_Run_Jump_Land_Turn", hz, 3.5, SurfaceKind::Flat, Vec3::ZERO, 0.0,
            |t, c, _| {
                if t < 0.5 {
                    c.walk_speed = 1.6;
                    (PlayerInput { forward: 1.0, ..Default::default() }, false)
                } else if t < 2.0 {
                    c.walk_speed = 4.5;
                    (PlayerInput { forward: 1.0, jump: (0.80..1.00).contains(&t), ..Default::default() }, false)
                } else {
                    c.walk_speed = 1.8;
                    (PlayerInput { right: 1.0, ..Default::default() }, false)
                }
            },
        ));
    }

    for m in &all_metrics {
        println!("{}", m.summary_line());
        assert_eq!(m.nan_count, 0, "{} had NaNs", m.name);
        assert_eq!(m.premature_locks, 0, "{} had premature airborne Foot Locks!", m.name);
        assert!(percentile(&m.slip_samples_mm, 0.95) < 5.0, "{} slip P95 >= 5mm", m.name);
        assert!(percentile(&m.penetration_samples_mm, 0.95) < 3.0, "{} pen P95 >= 3mm", m.name);
        if m.name.starts_with('J') || m.name.starts_with("C1") {
            assert!(m.airborne_samples > 5, "{} missing airborne samples", m.name);
            assert!(m.landing_samples > 0, "{} missing landing samples", m.name);
        }
        assert!(m.stance_samples > 10, "{} missing stance samples", m.name);
    }
}

fn combo(rig: &LoadedRig, hz: f32) -> A02Metrics {
    run_a02_physics_scenario(
        rig,
        &format!("{}:Combo", rig.name),
        hz,
        4.2,
        SurfaceKind::Flat,
        Vec3::ZERO,
        0.0,
        |t, c, _| {
            if t < 1.2 {
                c.walk_speed = 1.6;
                (
                    PlayerInput {
                        forward: 1.0,
                        ..Default::default()
                    },
                    false,
                )
            } else if t < 2.4 {
                c.walk_speed = 4.5;
                (
                    PlayerInput {
                        forward: 1.0,
                        jump: (1.35..1.55).contains(&t),
                        ..Default::default()
                    },
                    false,
                )
            } else {
                c.walk_speed = 1.6;
                (
                    PlayerInput {
                        forward: -1.0,
                        ..Default::default()
                    },
                    false,
                )
            }
        },
    )
}

#[test]
fn a02_bis_landings() {
    let mut failures = Vec::new();
    for (name, path) in [
        ("Nicolo_Boss", "Nicolo/Nicolo_Boss.glb"),
        ("Lorenzo", "Lorenzo/Lorenzo_Meshy75.glb"),
    ] {
        let rig = load_rig_and_locomotion_clips(
            name,
            &format!("projects/MetallariVsTruzzi/Content/Characters/{path}"),
        )
        .unwrap();
        for hz in [60., 30., 120.] {
            let mut cases = vec![combo(&rig, hz)];
            for case in [
                "Idle", "Walk", "Run", "Sprint", "Light", "Normal", "Hard", "Uphill", "Downhill",
                "Stop", "Turn90", "Pivot180", "Repeat",
            ] {
                let surface = match case {
                    "Uphill" => SurfaceKind::Slope { grade: 0.18 },
                    "Downhill" => SurfaceKind::Slope { grade: -0.18 },
                    _ => SurfaceKind::Flat,
                };
                cases.push(run_a02_physics_scenario(
                    &rig,
                    &format!("{name}:{case}"),
                    hz,
                    3.2,
                    surface,
                    Vec3::ZERO,
                    0.0,
                    |t, c, _| {
                        c.walk_speed =
                            if matches!(case, "Run" | "Sprint") && (0.35..2.2).contains(&t) {
                                4.5
                            } else {
                                1.6
                            };
                        c.jump_speed = match case {
                            "Light" => 3.6,
                            "Hard" => 10.5,
                            _ => 6.8,
                        };
                        let after = t >= 1.45;
                        let forward = match case {
                            "Idle" | "Light" | "Normal" | "Hard" => 0.0,
                            "Stop" | "Turn90" if after => 0.0,
                            "Sprint" | "Run" if t >= 2.5 => 0.0,
                            "Pivot180" if after => -1.0,
                            _ => 1.0,
                        };
                        (
                            PlayerInput {
                                forward,
                                right: if case == "Turn90" && after { 1.0 } else { 0.0 },
                                sprint: case == "Sprint" && (0.35..2.2).contains(&t),
                                jump: (0.8..0.9).contains(&t)
                                    || (case == "Repeat" && (1.42..1.55).contains(&t)),
                                ..Default::default()
                            },
                            false,
                        )
                    },
                ));
            }
            for m in cases {
                println!(
                    "{} support={} slipN={} contactSlipN={}",
                    m.summary_line(),
                    m.contact_stance,
                    m.slip_samples_mm.len(),
                    m.contact_slip_samples
                );
                let profile = JumpLandingProfile::default();
                let valid = m.impacts.iter().any(|&v| {
                    if m.name.contains(":Light") {
                        (1.5..profile.light_landing_max_speed_m_s).contains(&v)
                    } else if m.name.contains(":Normal") {
                        (profile.light_landing_max_speed_m_s..profile.hard_landing_min_speed_m_s)
                            .contains(&v)
                    } else if m.name.contains(":Hard") {
                        v >= profile.hard_landing_min_speed_m_s
                    } else {
                        v >= 1.5
                    }
                });
                if !valid
                    || (m.name.contains(":Repeat") && m.impacts.len() < 2)
                    || m.contact_stance == 0
                    || m.stance_samples == 0
                    || m.slip_samples_mm.is_empty()
                    || m.landing_samples == 0
                    || m.airborne_samples == 0
                    || m.premature_locks + m.nan_count > 0
                    || percentile(&m.slip_samples_mm, 0.95) >= 5.0
                    || percentile(&m.penetration_samples_mm, 0.95) >= 3.0
                    || percentile(&m.speed_errors_pct, 0.50) >= 3.0
                    || percentile(&m.stance_dist_samples_mm, 0.95) > 5.0
                    || percentile(&m.pelvis_steps_mm, 1.0) > 1500.0 / hz
                {
                    failures.push(m.name);
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn a02_multi_rig_jump_landing_turn_suite() {
    let rigs = [
        ("Lorenzo", "projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Meshy75.glb"),
        ("Band_Bassista", "projects/MetallariVsTruzzi/Content/Characters/Band/Band_Bassista.glb"),
        ("Band_Batterista", "projects/MetallariVsTruzzi/Content/Characters/Band/Band_Batterista.glb"),
        ("Band_Chitarrista", "projects/MetallariVsTruzzi/Content/Characters/Band/Band_Chitarrista.glb"),
        ("Salvo_Ironclad", "projects/MetallariVsTruzzi/Content/Characters/Salvo/Salvo_Ironclad.glb"),
        ("Salvo_Meshy75", "projects/MetallariVsTruzzi/Content/Characters/Salvo_M75/Salvo_Meshy75.glb"),
        ("Nicolo_Boss", "projects/MetallariVsTruzzi/Content/Characters/Nicolo/Nicolo_Boss.glb"),
        ("Persona_Civilian", "projects/MetallariVsTruzzi/Content/Characters/Civilians/Persona_Civilian.glb"),
        ("Metalhead_Friend", "projects/MetallariVsTruzzi/Content/Characters/Metalheads/Metalhead_Friend.glb"),
        ("Truzzo_01", "projects/MetallariVsTruzzi/Content/Characters/Truzzi/Truzzo_01.glb"),
        ("Truzzo_02", "projects/MetallariVsTruzzi/Content/Characters/Truzzi/Truzzo_02.glb"),
    ];
    println!("\n=== MARCO-A02 MULTI-RIG JUMP/LANDING/PIVOT VALIDATION ===");
    let mut count = 0usize;
    for (name, path) in rigs {
        let Some(rig) = load_rig_and_locomotion_clips(name, path) else { continue };
        let m = combo(&rig, 60.0);
        println!("{}", m.summary_line());
        assert_eq!(m.nan_count, 0, "{} had NaNs", m.name);
        assert_eq!(m.premature_locks, 0, "{} had premature locks", m.name);
        assert!(percentile(&m.slip_samples_mm, 0.95) < 5.0, "{} slip P95 >= 5mm", m.name);
        assert!(percentile(&m.penetration_samples_mm, 0.95) < 3.0, "{} pen P95 >= 3mm", m.name);
        assert!(m.airborne_samples > 5 && m.landing_samples > 0 && m.stance_samples > 10);
        assert!(m.contact_stance > 0 && !m.slip_samples_mm.is_empty());
        assert!(percentile(&m.pelvis_steps_mm, 1.0) <= 25.0);
        assert!(percentile(&m.stance_dist_samples_mm, 1.0) <= 5.0);
        count += 1;
    }
    assert!(count >= 11, "Expected 11 rigs validated, got {count}");
}

#[test]
fn a02_palermo_production_world_materialize_and_lorenzo_smoke() {
    use engine_world::world_doc_m66::EditableWorldDocument;
    let world_path = workspace_root()
        .join("projects/MetallariVsTruzzi/Content/Data/palermo_production_world.rde_world.json");
    assert!(
        world_path.exists(),
        "Production world missing at {} (no legacy fallback allowed)",
        world_path.display()
    );
    let doc = EditableWorldDocument::load_from_disk(&world_path)
        .expect("Failed to load regenerated palermo_production_world.rde_world.json");
    assert_eq!(doc.buildings.len(), 4079, "Expected 4079 buildings");
    assert_eq!(doc.roads.len(), 553, "Expected 553 roads");
    assert_eq!([doc.terrain.grid_w, doc.terrain.grid_d], [128, 128], "Expected 128x128 LiDAR terrain");
    let audit = doc.elevation_audit.as_ref().expect("Missing M67-B elevation_audit");
    assert!(audit.observed_lidar_count >= 4000);

    let mat = doc.materialize_around([0.0, 0.0], 320.0, 180, 65);
    assert!(!mat.buildings.is_empty(), "materialize_around returned 0 buildings");
    assert!(mat.total_components > 0 && mat.total_triangles > 0);
    assert!(mat
        .buildings
        .iter()
        .all(|b| b.local_translation.iter().all(|v| v.is_finite())));
    let align = doc.audit_terrain_alignment();
    assert_eq!(align.floating_buildings, 0);
    assert_eq!(align.underground_buildings, 0);

    let rig = load_rig_and_locomotion_clips(
        "Lorenzo",
        "projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Meshy75.glb",
    )
    .expect("Lorenzo_Meshy75.glb must load");
    let gy = doc.terrain.sample_local_y(0.0, 0.0);
    let m = run_a02_physics_scenario(
        &rig,
        "Palermo_Lorenzo_Smoke",
        60.0,
        1.5,
        SurfaceKind::Palermo(&doc.terrain),
        Vec3::new(0.0, gy, 0.0),
        0.0,
        |t, c, _| {
            c.walk_speed = 1.6;
            (
                PlayerInput {
                    forward: 1.0,
                    jump: (0.45..0.60).contains(&t),
                    ..Default::default()
                },
                false,
            )
        },
    );
    println!(
        "[Palermo Smoke] buildings={}, roads={}, mat_buildings={}, comps={}, tris={}, lorenzo={}",
        doc.buildings.len(),
        doc.roads.len(),
        mat.buildings.len(),
        mat.total_components,
        mat.total_triangles,
        m.summary_line()
    );
    assert_eq!(m.nan_count, 0);
    assert_eq!(m.premature_locks, 0);
    assert!(m.contact_stance > 0 && !m.slip_samples_mm.is_empty());
    assert!(percentile(&m.slip_samples_mm, 0.95) < 5.0);
    assert!(percentile(&m.penetration_samples_mm, 0.95) < 3.0);
}

#[test]
fn ws02_ws03_lorenzo_clip_and_pipeline_audit() {
    use engine_animation::procedural_ik::{
        apply_stride_warping_directional, apply_twist_and_anatomical_constraints,
        compute_stride_and_play_rate, compute_world_bone_matrices, FootPlacementIkSolver,
        StrideWarpConfig,
    };
    use engine_animation::root_motion::{
        compute_clip_natural_stride_speed, find_pelvis_or_root_bone,
    };
    let rig = load_rig_and_locomotion_clips(
        "Lorenzo",
        "projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Meshy75.glb",
    )
    .expect("Lorenzo rig");
    let skel = &rig.skeleton;
    let scl = rig.rig_scale;
    let hips = find_pelvis_or_root_bone(skel).unwrap_or(0);
    let fl = skel.find_socket_bone("LeftFoot").unwrap();
    let fr = skel.find_socket_bone("RightFoot").unwrap();
    let kl = skel.find_socket_bone("LeftLeg").unwrap();
    let hl = skel.find_socket_bone("LeftUpLeg").unwrap();

    // Check bind-pose orientation & leg geometry
    let bind_pose: Vec<_> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
    let bind_g = skel.compute_global_bone_matrices(&bind_pose);
    let p_h = bind_g[hl].w_axis.truncate() * scl;
    let p_k = bind_g[kl].w_axis.truncate() * scl;
    let p_f = bind_g[fl].w_axis.truncate() * scl;
    println!("\n=== WS02 LORENZO BIND POSE (scale={scl:.4}, bones={}) ===", skel.bones.len());
    println!("  LeftUpLeg={p_h:?}  LeftLeg(knee)={p_k:?}  LeftFoot={p_f:?}");
    println!("  Hips={:?}  RightFoot={:?}", bind_g[hips].w_axis.truncate() * scl, bind_g[fr].w_axis.truncate() * scl);

    println!("\n=== WS02 CLIP AUDIT (Lorenzo_Meshy75.glb) ===");
    let tags = [
        "Idle", "IdleRelaxed", "IdleAlert", "CombatIdle",
        "Walk", "WalkStandard", "WalkTired", "WalkBack", "WalkStrafeL", "WalkStrafeR",
        "Run", "Sprint", "SprintStart", "RunStop", "RunBack", "RunStrafeL", "RunStrafeR",
        "TurnLeft90", "TurnRight", "Turn180", "ChangeDirection",
        "Jump", "JumpDown", "FallingToLanding", "Landing", "LandSoft", "HardLanding",
    ];
    for tag in tags {
        let Some(clip) = rig.clips.get(tag) else {
            println!("  {tag:18}: NOT IN rig.clips");
            continue;
        };
        let nat = compute_clip_natural_stride_speed(skel, clip, scl);
        let n = 60usize;
        let mut pose0 = Vec::new();
        let mut pose1 = Vec::new();
        clip.sample_pose_into(0.0, skel, &mut pose0);
        clip.sample_pose_into(clip.duration, skel, &mut pose1);
        let seam_deg = pose0
            .iter()
            .zip(pose1.iter())
            .map(|(a, b)| a.rotation.angle_between(b.rotation).to_degrees())
            .fold(0.0_f32, f32::max);
        let mut min_ly = f32::INFINITY;
        let mut max_ly = f32::NEG_INFINITY;
        let mut min_ry = f32::INFINITY;
        let mut max_ry = f32::NEG_INFINITY;
        let mut min_lz = f32::INFINITY;
        let mut max_lz = f32::NEG_INFINITY;
        let mut h0 = Vec3::ZERO;
        let mut h1 = Vec3::ZERO;
        let mut knee_min_deg = 180.0_f32;
        let mut knee_max_deg = 0.0_f32;
        let mut pose = Vec::new();
        for i in 0..=n {
            let t = clip.duration * (i as f32 / n as f32);
            clip.sample_pose_into(t, skel, &mut pose);
            let g = skel.compute_global_bone_matrices(&pose);
            let lf = g[fl].w_axis.truncate() * scl;
            let rf = g[fr].w_axis.truncate() * scl;
            let hp = g[hips].w_axis.truncate() * scl;
            let hu = g[hl].w_axis.truncate() * scl;
            let kn = g[kl].w_axis.truncate() * scl;
            if i == 0 { h0 = hp; }
            if i == n { h1 = hp; }
            min_ly = min_ly.min(lf.y); max_ly = max_ly.max(lf.y);
            min_ry = min_ry.min(rf.y); max_ry = max_ry.max(rf.y);
            min_lz = min_lz.min(lf.z - hp.z); max_lz = max_lz.max(lf.z - hp.z);
            let v1 = (hu - kn).normalize_or_zero();
            let v2 = (lf - kn).normalize_or_zero();
            let kdeg = v1.dot(v2).clamp(-1.0, 1.0).acos().to_degrees();
            knee_min_deg = knee_min_deg.min(kdeg);
            knee_max_deg = knee_max_deg.max(kdeg);
        }
        let rm_xz = Vec3::new(h1.x - h0.x, 0.0, h1.z - h0.z).length();
        let (r_w, s_w) = compute_stride_and_play_rate(1.55, nat.unwrap_or(1.52), StrideWarpConfig::default());
        let (r_r, s_r) = compute_stride_and_play_rate(4.35, nat.unwrap_or(4.35), StrideWarpConfig::default());
        let (r_s, s_s) = compute_stride_and_play_rate(6.60, nat.unwrap_or(6.40), StrideWarpConfig::default());
        println!(
            "  {tag:18} dur={:.2}s trk={:2} rmXZ={:.3}m nat={:?} seam={:5.1}deg L_Y=[{:.3},{:.3}] lift={:.3}m strideZ={:.3}m knee=[{:.0},{:.0}]deg | @1.55:({:.2}x,{:.2}s) @4.35:({:.2}x,{:.2}s) @6.60:({:.2}x,{:.2}s)",
            clip.duration, clip.tracks.len(), rm_xz, nat.map(|v| (v * 100.0).round() / 100.0),
            seam_deg, min_ly, max_ly, max_ly - min_ly, max_lz - min_lz,
            knee_min_deg, knee_max_deg, r_w, s_w, r_r, s_r, r_s, s_s
        );
    }

    // Check alternative clips: Strut Walking.fbx & FastRun.glb
    println!("\n=== WS02 ALTERNATIVE CLIPS AUDIT (Lorenzo_Meshy75.glb) ===");
    let strut_path = workspace_root().join("projects/MetallariVsTruzzi/Content/Animations/MixamoM56/Strut Walking.fbx");
    if let Ok((_, clip, _)) = engine_assets::fbx_binary_anim::import_binary_fbx_animation(&strut_path, Some("StrutWalking"), Some(skel)) {
        let nat = compute_clip_natural_stride_speed(skel, &clip, scl);
        let mut min_ly = f32::INFINITY; let mut max_ly = f32::NEG_INFINITY;
        let mut pose = Vec::new();
        for i in 0..=60 {
            clip.sample_pose_into(clip.duration * i as f32 / 60.0, skel, &mut pose);
            let g = skel.compute_global_bone_matrices(&pose);
            let lf = g[fl].w_axis.truncate() * scl;
            min_ly = min_ly.min(lf.y); max_ly = max_ly.max(lf.y);
        }
        println!("  StrutWalking (M56) dur={:.2}s trk={} nat={:?} L_Y=[{:.3},{:.3}] lift={:.3}m", clip.duration, clip.tracks.len(), nat, min_ly, max_ly, max_ly - min_ly);
    }
    let fastrun_path = workspace_root().join("assets/characters/remy/FastRun.glb");
    if let Ok(extra) = engine_assets::import_gltf_animations_for_skeleton(&fastrun_path, skel) {
        if let Some(clip) = extra.into_iter().next() {
            let nat = compute_clip_natural_stride_speed(skel, &clip, scl);
            let mut min_ly = f32::INFINITY; let mut max_ly = f32::NEG_INFINITY;
            let mut pelv_min = f32::INFINITY; let mut pelv_max = f32::NEG_INFINITY;
            let mut pose = Vec::new();
            for i in 0..=60 {
                clip.sample_pose_into(clip.duration * i as f32 / 60.0, skel, &mut pose);
                let g = skel.compute_global_bone_matrices(&pose);
                let lf = g[fl].w_axis.truncate() * scl;
                let hp = g[hips].w_axis.truncate() * scl;
                min_ly = min_ly.min(lf.y); max_ly = max_ly.max(lf.y);
                pelv_min = pelv_min.min(hp.y); pelv_max = pelv_max.max(hp.y);
            }
            println!("  FastRun.glb (Remy) dur={:.2}s trk={} nat={:?} L_Y=[{:.3},{:.3}] lift={:.3}m pelvY=[{:.3},{:.3}] (rng={:.1}mm)",
                clip.duration, clip.tracks.len(), nat, min_ly, max_ly, max_ly - min_ly, pelv_min, pelv_max, (pelv_max - pelv_min) * 1000.0);
        }
    }

    // WS03: 7-stage isolated pipeline diagnostic WITH horizontal root lock on Walk@1.55, Run@4.35, Sprint@6.60
    println!("\n=== WS03 ISOLATED PIPELINE AUDIT (60 Hz, 2.0s flat ground, root-locked) ===");
    for (label, clip_tag, speed) in [
        ("Walk@1.55", "Walk", 1.55_f32),
        ("Run@4.35", "Run", 4.35_f32),
        ("Sprint@6.60", "Sprint", 6.60_f32),
    ] {
        let clip = rig.clips.get(clip_tag).expect("clip");
        let nat = compute_clip_natural_stride_speed(skel, clip, scl).unwrap_or(speed);
        let (play_rate, stride_scale) = compute_stride_and_play_rate(speed, nat, StrideWarpConfig::default());
        println!("  --- {label} (clip={clip_tag}, nat={nat:.2}m/s, rate={play_rate:.2}x, stride={stride_scale:.2}) ---");
        for stage in 0..7 {
            let stage_name = match stage {
                0 => "1_RawClip",
                1 => "2_RootLocked",
                2 => "3_Cyclic",
                3 => "4_PreserveLimbs",
                4 => "5_StrideWarp",
                5 => "6_FootIK",
                _ => "7_AnatConstraints",
            };
            let mut fik = FootPlacementIkSolver::from_humanoid_skeleton(skel);
            let dt = 1.0 / 60.0;
            let mut pos = Vec3::ZERO;
            let mut t_clip = 0.0_f32;
            let mut max_slip_mm = 0.0_f32;
            let mut max_pen_mm = 0.0_f32;
            let mut min_knee = 180.0_f32;
            let mut max_knee = 0.0_f32;
            let mut pelv_min_y = f32::INFINITY;
            let mut pelv_max_y = f32::NEG_INFINITY;
            let mut foot_min_y = f32::INFINITY;
            let mut stance_hits = 0usize;
            let mut prev_lf: Option<Vec3> = None;
            let mut max_foot_jump_mm = 0.0_f32;
            let mut pose = Vec::new();
            for step in 0..120 {
                let delta = Vec3::new(0.0, 0.0, speed * dt);
                pos += delta;
                t_clip = (t_clip + dt * play_rate) % clip.duration.max(0.05);
                if stage < 2 {
                    clip.sample_pose_into(t_clip, skel, &mut pose);
                } else {
                    clip.sample_pose_cyclic_into(t_clip, skel, &mut pose, 0.08);
                }
                if stage >= 1 {
                    lock_root_bone_in_place(skel, &mut pose, true, false);
                }
                if stage >= 3 {
                    engine_animation::player_skin::preserve_limb_lengths(skel, &mut pose);
                }
                if stage >= 4 {
                    apply_stride_warping_directional(skel, &mut pose, stride_scale, Vec3::Z);
                }
                if stage >= 5 {
                    let contacts = fik.detect_stance_contacts(
                        skel, &pose, pos, Quat::IDENTITY, scl, speed, delta,
                        &[(0.0, Vec3::Y); 2],
                    );
                    stance_hits += contacts.iter().filter(|c| c.stance_phase).count();
                    fik.solve_onto_poses(skel, &mut pose, pos, Quat::IDENTITY, scl, true, &contacts, 0.92, dt);
                }
                if stage >= 6 {
                    apply_twist_and_anatomical_constraints(skel, &mut pose);
                }
                let aw = glam::Mat4::from_scale_rotation_translation(Vec3::splat(scl), Quat::IDENTITY, pos);
                let wm = compute_world_bone_matrices(skel, &pose, aw);
                let lf = wm[fl].w_axis.truncate();
                let kn = wm[kl].w_axis.truncate();
                let hu = wm[hl].w_axis.truncate();
                let hp = wm[hips].w_axis.truncate();
                pelv_min_y = pelv_min_y.min(hp.y);
                pelv_max_y = pelv_max_y.max(hp.y);
                foot_min_y = foot_min_y.min(lf.y);
                let sole_y = lf.y - (bind_g[fl].w_axis.y * scl);
                if sole_y < 0.0 { max_pen_mm = max_pen_mm.max(-sole_y * 1000.0); }
                let v1 = (hu - kn).normalize_or_zero();
                let v2 = (lf - kn).normalize_or_zero();
                let kdeg = v1.dot(v2).clamp(-1.0, 1.0).acos().to_degrees();
                min_knee = min_knee.min(kdeg);
                max_knee = max_knee.max(kdeg);
                if step > 10 {
                    if let Some(plf) = prev_lf {
                        let d_mm = (lf - plf).length() * 1000.0;
                        max_foot_jump_mm = max_foot_jump_mm.max(d_mm);
                        if sole_y < 0.045 {
                            max_slip_mm = max_slip_mm.max(Vec3::new(lf.x - plf.x, 0.0, lf.z - plf.z).length() * 1000.0);
                        }
                    }
                }
                prev_lf = Some(lf);
            }
            println!(
                "    {stage_name:18}: stance={:3} footMinY={:.3}m maxSlip={:6.2}mm maxPen={:5.2}mm footJmp={:6.2}mm pelvY=[{:.3},{:.3}] (rng={:.1}mm) knee=[{:3.0},{:3.0}]deg",
                stance_hits, foot_min_y, max_slip_mm, max_pen_mm, max_foot_jump_mm, pelv_min_y, pelv_max_y, (pelv_max_y - pelv_min_y) * 1000.0, min_knee, max_knee
            );
        }
    }

    // WS08: Verify CPU LBS vs DQS skinning on Lorenzo's real mesh during Walk & Run (zero NaN, finite bounds)
    if let Some(ref base_mesh) = rig.first_mesh {
        for tag in ["Walk", "Run", "Sprint"] {
            let clip = rig.clips.get(tag).expect("clip");
            let mut pose = Vec::new();
            clip.sample_pose_cyclic_into(clip.duration * 0.35, skel, &mut pose, 0.08);
            lock_root_bone_in_place(skel, &mut pose, true, false);
            engine_animation::player_skin::preserve_limb_lengths(skel, &mut pose);
            let mats = skel.compute_skin_matrices(&pose);
            let mut lbs_verts = base_mesh.vertices.clone();
            let mut dqs_verts = base_mesh.vertices.clone();
            engine_animation::skin_vertices_into(base_mesh, &mats, &mut lbs_verts);
            engine_animation::skinning::skin_vertices_dqs_into(base_mesh, &mats, &mut dqs_verts);
            assert!(lbs_verts.iter().all(|v| v.position.iter().all(|c| c.is_finite())));
            assert!(dqs_verts.iter().all(|v| v.position.iter().all(|c| c.is_finite())));
            let max_diff_mm = lbs_verts
                .iter()
                .zip(dqs_verts.iter())
                .map(|(a, b)| Vec3::from_array(a.position).distance(Vec3::from_array(b.position)) * 1000.0)
                .fold(0.0_f32, f32::max);
            println!("  [WS08 Skinning] Lorenzo {tag}: verts={}, LBS/DQS max_diff={max_diff_mm:.2}mm, NaN=0", base_mesh.vertices.len());
        }
    }
}

#[test]
fn upper_body_locomotion_two_cycles() {
    use engine_animation::wrist::{prepare_locomotion, WristProfile};
    for (name, path) in CHARACTER_RIGS {
        let Some(rig) = load_raw_locomotion(name, path) else {
            assert!(!workspace_root().join(path).exists(), "invalid {name}");
            continue;
        };
        let s = &rig.skeleton;
        let mut count = 0;
        for (tag, raw) in &rig.clips {
            let Some(_) = WristProfile::locomotion(tag, false) else {
                continue;
            };
            let mut corrected = raw.clone();
            prepare_locomotion(s, tag, &mut corrected);
            count += 1;
            for side in ["Left", "Right"] {
                let h = s.find_socket_bone(&format!("{side}Hand")).unwrap();
                let a = s.find_socket_bone(&format!("{side}ForeArm")).unwrap();
                let bind = s.bones[h].local_bind_pose;
                let axis = bind.translation.normalize();
                let articulated = s.bones.iter().filter(|b| b.parent == Some(h)).count() > 1;
                let profile = WristProfile::locomotion(tag, articulated).unwrap();
                for hz in [30., 60., 120.] {
                    let mut stats = [[0f32; 6]; 2];
                    let frames = (hz * raw.duration).ceil() as usize;
                    for (clip, peak) in [raw, &corrected].into_iter().zip(&mut stats) {
                        let mut prev = None;
                        let mut pose = Vec::new();
                        for frame in 0..2 * frames {
                            if !clip.looping && frame == frames {
                                prev = None;
                            }
                            let time = (frame % frames) as f32 / hz;
                            clip.sample_pose_cyclic_into(time, s, &mut pose, 0.08);
                            let delta = pose[h].rotation * bind.rotation.inverse();
                            let arm = pose[a].rotation;
                            let rel = s.bones[a].local_bind_pose.rotation.inverse() * arm;
                            let twist = |q: Quat| 2. * q.xyz().dot(axis).abs().atan2(q.w.abs());
                            let (old_hand, old_arm) = prev.unwrap_or((pose[h].rotation, arm));
                            let values = [
                                axis.angle_between(delta * axis),
                                twist(delta),
                                twist(rel),
                                old_hand.angle_between(pose[h].rotation),
                                old_arm.angle_between(arm),
                                axis.angle_between(rel * axis),
                            ];
                            for (v, p) in values.into_iter().zip(&mut *peak) {
                                assert!(v.is_finite());
                                *p = p.max(v.to_degrees());
                            }
                            assert!(pose[h].translation.distance(bind.translation) < 1e-4);
                            prev = Some((pose[h].rotation, arm));
                        }
                    }
                    if name == "Lorenzo"
                        || stats[1][3] > stats[0][3] + 1.
                        || stats[1][4] > stats[0][4] + 15.
                    {
                        println!("WRIST {name} {tag} {side} {hz} swing/twist/roll/step/elbow_step/flex {:.2?}",stats);
                    }
                    // A small tolerance covers interpolation between constrained keys.
                    assert!(
                        stats[1][0] <= profile.max_swing.to_degrees() + 0.5,
                        "{name} {tag} {side} {stats:?}"
                    );
                    assert!(
                        stats[1][1] <= profile.max_twist.to_degrees() + 0.5,
                        "{name} {tag} {side} {stats:?}"
                    );
                    assert!(
                        (stats[0][5] - stats[1][5]).abs() < 1.0,
                        "{name} {tag} {side} {stats:?}"
                    );
                    assert!(
                        stats[1][3] <= stats[0][3] + 2.
                            && stats[1][4] <= stats[0][4] + stats[0][3] + 2.,
                        "{name} {tag} {side} {stats:?}"
                    );
                }
            }
        }
        assert!(count >= 10, "{name} missing clips");
        println!("UPPER {name} {count}");
    }
}

#[test]
fn lorenzo_rig_embedded_vs_external_clip_audit() {
    let root = workspace_root();
    let glb_path = root.join("projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Rig.glb");
    assert!(glb_path.exists(), "Lorenzo_Rig.glb must exist in project");
    let bundle = engine_assets::import_gltf(&glb_path).expect("import Lorenzo_Rig.glb");
    let skel = &bundle.skeletons[0];
    println!(
        "\n=== WS06 LORENZO_RIG EMBEDDED CLIPS AUDIT ({} bones, {} clips) ===",
        skel.bones.len(),
        bundle.animations.len()
    );
    assert_eq!(bundle.animations.len(), 11, "expected 11 embedded clips");
    for clip in &bundle.animations {
        let nat = engine_animation::root_motion::compute_clip_natural_stride_speed(skel, clip, 1.0);
        let ch = engine_animation::rig_standard::diagnose_clip_channels(skel, clip);
        println!(
            "  EMBEDDED {:<18} dur={:.3}s tracks={:>2} fingers={:>2} twists={:>2} nat_stride={:?}",
            clip.name, clip.duration, ch.total_tracks, ch.finger_tracks_present, ch.twist_tracks_present, nat
        );
        assert!(clip.duration > 0.0);
        assert!(!clip.tracks.is_empty());
    }

    let fast_run = root.join("assets/characters/remy/FastRun.glb");
    if fast_run.exists() {
        let extra = engine_assets::import_gltf_animations_for_skeleton(&fast_run, skel).unwrap();
        for c in extra {
            let nat = engine_animation::root_motion::compute_clip_natural_stride_speed(skel, &c, 1.0);
            let ch = engine_animation::rig_standard::diagnose_clip_channels(skel, &c);
            println!(
                "  EXT_GLB  {:<18} dur={:.3}s tracks={:>2} fingers={:>2} twists={:>2} nat_stride={:?}",
                c.name, c.duration, ch.total_tracks, ch.finger_tracks_present, ch.twist_tracks_present, nat
            );
        }
    }

    for (tag, rel) in [
        ("Ext_Idle", "projects/MetallariVsTruzzi/Content/Animations/EngineMixamo/Idle.fbx"),
        ("Ext_Walk", "projects/MetallariVsTruzzi/Content/Animations/EngineMixamo/Standard Walk.fbx"),
        ("Ext_SalvoSprint", "projects/MetallariVsTruzzi/Content/Animations/Salvo/run_sprint.fbx"),
        ("Ext_Jump", "projects/MetallariVsTruzzi/Content/Animations/EngineMixamo/Jump.fbx"),
    ] {
        let p = root.join(rel);
        let fallback_p = if !p.exists() && rel.contains("EngineMixamo/") {
            root.join("assets/animations/mixamo").join(rel.split("EngineMixamo/").nth(1).unwrap())
        } else {
            p
        };
        if fallback_p.exists() {
            let (_, clip, rep) =
                engine_assets::fbx_binary_anim::import_binary_fbx_animation(&fallback_p, Some(tag), Some(skel)).unwrap();
            let nat = engine_animation::root_motion::compute_clip_natural_stride_speed(skel, &clip, 1.0);
            let ch = engine_animation::rig_standard::diagnose_clip_channels(skel, &clip);
            println!(
                "  EXT_FBX  {:<18} dur={:.3}s retargeted={:>2} fingers={:>2} twists={:>2} nat_stride={:?}",
                tag, clip.duration, rep.retargeted_tracks, ch.finger_tracks_present, ch.twist_tracks_present, nat
            );
            assert!(rep.retargeted_tracks >= 20, "{tag} retargeted only {}", rep.retargeted_tracks);
        }
    }
}

#[test]
fn lorenzo_rig_startup_idle_stability_no_bent_knees() {
    use engine_animation::procedural_ik::{FootGroundContact, FootPlacementIkSolver};
    let root = workspace_root();
    let glb_path = root.join("projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Rig.glb");
    let bundle = engine_assets::import_gltf(&glb_path).unwrap();
    let skel = &bundle.skeletons[0];
    let min_y = bundle
        .meshes
        .iter()
        .map(|m| m.aabb().min.y)
        .fold(f32::INFINITY, f32::min);
    let mut solver = FootPlacementIkSolver::from_humanoid_skeleton(skel);
    solver.calibrate_sole_heights_from_mesh_min_y(skel, min_y);

    let mut pose = Vec::new();
    let pelvis = solver.pelvis_idx.expect("pelvis_idx");
    let base_hips_y = skel.bones[pelvis].local_bind_pose.translation.y;
    let contacts = [
        FootGroundContact {
            ground_y: 0.0,
            ground_normal: Vec3::Y,
            stance_phase: true,
        },
        FootGroundContact {
            ground_y: 0.0,
            ground_normal: Vec3::Y,
            stance_phase: true,
        },
    ];

    for (clip_label, clip) in [
        (
            "Embedded_Idle",
            bundle
                .animations
                .iter()
                .find(|c| c.name == "Idle")
                .expect("embedded Idle clip")
                .clone(),
        ),
        (
            "PlayerClips_EngineMixamo_Idle",
            {
                let mut p = root.join("projects/MetallariVsTruzzi/Content/Animations/EngineMixamo/Idle.fbx");
                if !p.exists() {
                    p = root.join("assets/animations/mixamo/Idle.fbx");
                }
                engine_assets::fbx_binary_anim::import_binary_fbx_animation(&p, Some("Idle"), Some(skel))
                    .expect("EngineMixamo/Idle.fbx")
                    .1
            },
        ),
    ] {
        solver.reset_runtime_state();
        let mut raw_worst_hips_drop = 0.0_f32;
        let mut raw_min_knee_deg = f32::INFINITY;
        let mut worst_hips_drop = 0.0_f32;
        let mut min_knee_angle_deg = f32::INFINITY;
        let mut frame0_ik_knee_deg = f32::INFINITY;
        let mut drift_after_frame0 = 0.0_f32;
        let mut first_hips_y = None;
        for frame in 0..120 {
            let t = frame as f32 / 60.0;
            clip.sample_pose_cyclic_into(t, skel, &mut pose, 0.08);
            raw_worst_hips_drop = raw_worst_hips_drop.max(base_hips_y - pose[pelvis].translation.y);
            let raw_globals = skel.compute_global_bone_matrices(&pose);
            for side in [("LeftUpLeg", "LeftLeg", "LeftFoot"), ("RightUpLeg", "RightLeg", "RightFoot")] {
                let u = raw_globals[skel.find_socket_bone(side.0).unwrap()].w_axis.truncate();
                let k = raw_globals[skel.find_socket_bone(side.1).unwrap()].w_axis.truncate();
                let f = raw_globals[skel.find_socket_bone(side.2).unwrap()].w_axis.truncate();
                raw_min_knee_deg = raw_min_knee_deg.min((u - k).normalize().angle_between((f - k).normalize()).to_degrees());
            }
            solver.solve_onto_poses(
                skel,
                &mut pose,
                Vec3::new(0.0, 0.02, 0.0),
                Quat::IDENTITY,
                1.0,
                true,
                &contacts,
                1.0,
                1.0 / 60.0,
            );
            let hy = pose[pelvis].translation.y;
            let f0 = *first_hips_y.get_or_insert(hy);
            drift_after_frame0 = drift_after_frame0.max((hy - f0).abs());
            worst_hips_drop = worst_hips_drop.max(base_hips_y - hy);

            let globals = skel.compute_global_bone_matrices(&pose);
            for side in [("LeftUpLeg", "LeftLeg", "LeftFoot"), ("RightUpLeg", "RightLeg", "RightFoot")] {
                let u = globals[skel.find_socket_bone(side.0).unwrap()].w_axis.truncate();
                let k = globals[skel.find_socket_bone(side.1).unwrap()].w_axis.truncate();
                let f = globals[skel.find_socket_bone(side.2).unwrap()].w_axis.truncate();
                let deg = (u - k).normalize().angle_between((f - k).normalize()).to_degrees();
                if frame == 0 {
                    frame0_ik_knee_deg = frame0_ik_knee_deg.min(deg);
                }
                min_knee_angle_deg = min_knee_angle_deg.min(deg);
            }
        }
        println!(
            "  [WS02 Startup {clip_label}] sole_h={:.4}m raw_drop={raw_worst_hips_drop:.4}m raw_knee={raw_min_knee_deg:.2}deg | ik_pelvis_off={:.4}m ik_drop={worst_hips_drop:.4}m frame0_knee={frame0_ik_knee_deg:.2}deg ik_knee={min_knee_angle_deg:.2}deg drift={drift_after_frame0:.4}m",
            solver.foot_sole_height_m,
            solver.pelvis_offset_y,
        );
        // Runtime/IK must NEVER progressively bend the knee or double-drop pelvis beyond raw clip + hover compensation.
        assert!(
            min_knee_angle_deg >= raw_min_knee_deg - 4.0,
            "{clip_label}: IK bent knee beyond authored clip ({min_knee_angle_deg:.1} vs raw {raw_min_knee_deg:.1})"
        );
    }
}

#[test]
fn lorenzo_rig_fingers_distal_twist_and_optional_channels() {
    use engine_animation::procedural_ik::apply_twist_and_anatomical_constraints;
    use engine_animation::rig_standard::{
        apply_optional_finger_fallback, validate_dragon_humanoid_rig, DragonHumanoidProfile,
        NeutralHandPose,
    };
    let root = workspace_root();
    let new_path = root.join("projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Rig.glb");
    let old_path = root.join("projects/MetallariVsTruzzi/Content/Characters/Lorenzo/Lorenzo_Meshy75.glb");

    let new_bundle = engine_assets::import_gltf_preserving_inverse_bind_matrices(&new_path).unwrap();
    let old_bundle = engine_assets::import_gltf_preserving_inverse_bind_matrices(&old_path).unwrap();

    // Validator accepts Advanced Lorenzo_Rig and Basic Lorenzo_Meshy75 without error.
    let rep_new = validate_dragon_humanoid_rig(
        &new_bundle.skeletons[0],
        &new_bundle.meshes,
        &new_bundle.animations,
        Some(DragonHumanoidProfile::Advanced),
    );
    assert!(rep_new.passes_profile(), "Lorenzo_Rig validation failed: {:?}", rep_new.findings);
    assert_eq!(rep_new.weighted_finger_bone_count, 30);
    assert_eq!(rep_new.weighted_twist_bone_count, 2);

    let rep_old_basic = validate_dragon_humanoid_rig(
        &old_bundle.skeletons[0],
        &old_bundle.meshes,
        &old_bundle.animations,
        Some(DragonHumanoidProfile::Basic),
    );
    assert!(rep_old_basic.passes_profile(), "Legacy Basic validation failed: {:?}", rep_old_basic.findings);

    let skel = &new_bundle.skeletons[0];
    // Fist_Test curls finger phalanges noticeably vs Relaxed_Pose.
    let fist = new_bundle.animations.iter().find(|c| c.name == "Fist_Test").unwrap();
    let relaxed = new_bundle.animations.iter().find(|c| c.name == "Relaxed_Pose").unwrap();
    let idx2 = skel.find_socket_bone("LeftHandIndex2").unwrap();
    let mut fist_pose = Vec::new();
    let mut rel_pose = Vec::new();
    fist.sample_pose_cyclic_into(fist.duration * 0.5, skel, &mut fist_pose, 0.08);
    relaxed.sample_pose_cyclic_into(0.0, skel, &mut rel_pose, 0.08);
    let fist_delta_deg = fist_pose[idx2].rotation.angle_between(rel_pose[idx2].rotation).to_degrees();
    assert!(fist_delta_deg > 20.0, "Fist_Test did not curl LeftHandIndex2 ({fist_delta_deg:.1} deg)");

    // Forearm_Twist_Test is keyed for LeftForeArmTwist -> runtime must NOT double-twist it.
    let twist_clip = new_bundle
        .animations
        .iter()
        .find(|c| c.name == "Forearm_Twist_Test")
        .unwrap();
    let l_twist = skel.find_socket_bone("LeftForeArmTwist").unwrap();
    let r_twist = skel.find_socket_bone("RightForeArmTwist").unwrap();
    assert!(twist_clip.tracks.get(&l_twist).is_some_and(|k| !k.is_empty()));
    let mut twist_pose = Vec::new();
    twist_clip.sample_pose_cyclic_into(twist_clip.duration * 0.4, skel, &mut twist_pose, 0.08);
    let before = twist_pose[l_twist].rotation;
    apply_twist_and_anatomical_constraints(skel, &mut twist_pose);
    assert!(
        twist_pose[l_twist].rotation.angle_between(before).to_degrees() < 0.05,
        "Double twist detected on keyed Forearm_Twist_Test!"
    );

    // On a clip WITHOUT twist or finger tracks, both optional finger fallback and distal twist follow activate cleanly.
    let mut synthetic_unkeyed = engine_animation::AnimationClip {
        name: "Idle".into(),
        duration: 1.0,
        looping: true,
        tracks: std::collections::HashMap::new(),
        notifies: Vec::new(),
    };
    let d_new = apply_optional_finger_fallback(skel, &mut synthetic_unkeyed, NeutralHandPose::Relaxed);
    assert!(d_new.neutral_finger_fallback_applied);
    assert_eq!(d_new.finger_tracks_present, 30);

    let mut synthetic_old = engine_animation::AnimationClip {
        name: "Idle".into(),
        duration: 1.0,
        looping: true,
        tracks: std::collections::HashMap::new(),
        notifies: Vec::new(),
    };
    let d_old = apply_optional_finger_fallback(&old_bundle.skeletons[0], &mut synthetic_old, NeutralHandPose::Relaxed);
    assert!(!d_old.neutral_finger_fallback_applied);
    assert!(synthetic_old.tracks.is_empty());

    let mut unkeyed_pose: Vec<_> = skel.bones.iter().map(|b| b.local_bind_pose).collect();
    let r_hand = skel.find_socket_bone("RightHand").unwrap();
    let r_arm = skel.find_socket_bone("RightForeArm").unwrap();
    let axis = unkeyed_pose[r_hand].translation.normalize();
    unkeyed_pose[r_hand].rotation = Quat::from_axis_angle(axis, 0.7) * unkeyed_pose[r_hand].rotation;
    apply_twist_and_anatomical_constraints(skel, &mut unkeyed_pose);
    let twist_applied_deg = unkeyed_pose[r_twist]
        .rotation
        .angle_between(skel.bones[r_twist].local_bind_pose.rotation)
        .to_degrees();
    assert!(twist_applied_deg > 10.0, "Unkeyed distal twist follow did not rotate RightForeArmTwist ({twist_applied_deg:.1} deg)");
    assert!(r_arm != r_twist);
}
