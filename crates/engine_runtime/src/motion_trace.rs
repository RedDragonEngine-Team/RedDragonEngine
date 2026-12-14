//! Opt-in per-frame capture diagnostics from the final pose and camera.
use super::{StandaloneGame, PLAYER_HEIGHT, PLAYER_RADIUS};
use engine_animation::{procedural_ik::compute_world_bone_matrices, BoneTransform};
use glam::{Mat4, Vec3};
use serde_json::json;

impl StandaloneGame {
    pub(super) fn trace_motion(&self, frame: u64, actor: Mat4, pose: &[BoneTransform]) {
        let (Some(rig), Some(state)) = (&self.remy_skel, &self.remy_sm) else {
            return;
        };
        let Some(clip) = state
            .state_clips
            .get(&state.current_state)
            .and_then(|key| self.remy_clips.get(key))
        else {
            return;
        };
        let t = if clip.looping && clip.duration > 0.0 {
            state.current_time.rem_euclid(clip.duration)
        } else {
            state.current_time.min(clip.duration)
        };
        let world = compute_world_bone_matrices(rig, pose, actor);
        let project = |p| self.camera.project_to_screen(p, 1920.0, 1080.0);
        let joints: Vec<_> = world
            .iter()
            .zip(&rig.bones)
            .map(|(matrix, bone)| {
                let p = matrix.w_axis.truncate();
                json!([bone.name, bone.parent, p.to_array(), project(p)])
            })
            .collect();
        let legs: Vec<_> = self.player_foot_ik.iter().flat_map(|ik| &ik.legs).map(|leg| {
            let lock = leg.locked_world_xz;
            json!({"index":leg.chain.end_idx,"lock":lock,
                   "target":leg.last_target_world.to_array(),"screen":project(leg.last_target_world),
                   "sole":leg.bind_ankle_height_m*self.player_rig_scale})
        }).collect();
        let side = (self.camera.target - self.camera.position)
            .cross(Vec3::Y)
            .normalize_or_zero();
        let capsule =
            |a: Vec3, b: Vec3, r: f32| json!([project(a), project(b), project(a + side * r)]);
        let standing = |p: Vec3, h: f32, r: f32| capsule(p + Vec3::Y * r, p + Vec3::Y * (h - r), r);
        let root = actor.w_axis.truncate();
        let hurt: Vec<_> = self
            .m50_session
            .iter()
            .flat_map(|s| s.collect_target_candidates(true))
            .filter(|c| c.position.distance_squared(root) < 100.0)
            .map(|c| standing(c.position, c.hurtbox_height_m, c.hurtbox_radius_m))
            .collect();
        let swing = self
            .m50_session
            .as_ref()
            .and_then(|s| s.active_swept_window.as_ref())
            .and_then(|w| {
                Some(json!({"active":w.is_active(),"tag":w.attack_id,
                "volume":capsule(w.prev_socket_start?,w.prev_socket_tip?,w.weapon_radius_m)}))
            });
        let events: Vec<_> = clip
            .notifies
            .iter()
            .map(|n| json!([n.time, n.hook_name]))
            .collect();
        println!(
            "MOTION {}",
            json!({"frame":frame,"state":state.current_state,"time":t,
            "duration":clip.duration,"root":root.to_array(),"joints":joints,"feet":legs,
            "grounded":self.player_ctrl.grounded,"events":events,"hurt":hurt,"swing":swing,
            "combo":self.m50_session.as_ref().map(|s| s.combo_hits),
            "weapon":self.m50_session.as_ref().and_then(|s| s.weapons.get(s.active_weapon_idx)).map(|w| format!("{:?}",w.state)),
            "body":standing(root,PLAYER_HEIGHT,PLAYER_RADIUS),"origin":project(root)})
        );
    }
}
