//! Virtual Camera Stack, Interruptible Priority Blending, Camera Zones,
//! Automated Cinematic Director (Rule of Thirds, 180-Degree Rule, Shot Scoring),
//! and Offline Local Shot-List Generator.

use crate::cinematic::optics::{CameraPose, CineLensSpec};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlendCurve {
    Cut,
    Linear,
    SmoothStep,
    EaseIn,
    EaseOut,
    EaseInOutCubic,
}

impl BlendCurve {
    pub fn evaluate(&self, t: f32) -> f32 {
        let x = t.clamp(0.0, 1.0);
        match self {
            Self::Cut => 1.0,
            Self::Linear => x,
            Self::SmoothStep => x * x * (3.0 - 2.0 * x),
            Self::EaseIn => x * x * x,
            Self::EaseOut => 1.0 - (1.0 - x).powi(3),
            Self::EaseInOutCubic => {
                if x < 0.5 {
                    4.0 * x * x * x
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
                }
            }
        }
    }
}

/// A named virtual camera participating in the priority camera stack.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirtualCamera {
    pub id: u32,
    pub name: String,
    pub priority: i32,
    pub active: bool,
    pub blend_in_s: f32,
    pub blend_curve: BlendCurve,
    pub pose: CameraPose,
}

impl VirtualCamera {
    pub fn new(id: u32, name: impl Into<String>, priority: i32, pose: CameraPose) -> Self {
        Self {
            id,
            name: name.into(),
            priority,
            active: true,
            blend_in_s: 0.45,
            blend_curve: BlendCurve::SmoothStep,
            pose,
        }
    }
}

/// Spatial trigger volume that activates a target virtual camera when the subject enters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraZone {
    pub name: String,
    pub camera_id: u32,
    pub min: Vec3,
    pub max: Vec3,
    pub priority: i32,
    pub blend_margin_m: f32,
}

impl CameraZone {
    pub fn contains(&self, point: Vec3) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
            && point.z >= self.min.z
            && point.z <= self.max.z
    }

    /// Normalized weight in `0.0..=1.0` smoothly ramping across `blend_margin_m`.
    pub fn weight_at(&self, point: Vec3) -> f32 {
        let clamped = point.clamp(self.min, self.max);
        let dist = point.distance(clamped);
        if dist <= 1e-5 {
            1.0
        } else if self.blend_margin_m > 1e-4 && dist < self.blend_margin_m {
            1.0 - (dist / self.blend_margin_m)
        } else {
            0.0
        }
    }
}

/// Active interruptible transition between the snapshot pose and the newly selected virtual camera.
#[derive(Debug, Clone)]
struct ActiveBlend {
    from_pose: CameraPose,
    to_cam_id: u32,
    duration_s: f32,
    elapsed_s: f32,
    curve: BlendCurve,
}

/// Manages all virtual cameras, spatial zones, priority resolution, and interruptible blending.
#[derive(Debug, Clone, Default)]
pub struct CameraStack {
    pub cameras: Vec<VirtualCamera>,
    pub zones: Vec<CameraZone>,
    active_cam_id: Option<u32>,
    current_pose: CameraPose,
    blend: Option<ActiveBlend>,
}

impl CameraStack {
    pub fn add_camera(&mut self, cam: VirtualCamera) {
        self.cameras.push(cam);
    }

    pub fn get_camera_mut(&mut self, id: u32) -> Option<&mut VirtualCamera> {
        self.cameras.iter_mut().find(|c| c.id == id)
    }

    pub fn active_camera_id(&self) -> Option<u32> {
        self.active_cam_id
    }

    pub fn is_blending(&self) -> bool {
        self.blend.is_some()
    }

    /// Update spatial zone activations for a world subject position, resolve the highest-priority
    /// active virtual camera, and advance any interruptible blend.
    pub fn evaluate(&mut self, subject_pos: Option<Vec3>, dt: f32) -> CameraPose {
        if let Some(pos) = subject_pos {
            for z in &self.zones {
                let inside = z.contains(pos);
                if let Some(c) = self.cameras.iter_mut().find(|c| c.id == z.camera_id) {
                    c.active = inside;
                    if inside {
                        c.priority = z.priority;
                    }
                }
            }
        }

        let best = self
            .cameras
            .iter()
            .filter(|c| c.active)
            .max_by_key(|c| (c.priority, c.id));

        let Some(target_cam) = best.cloned() else {
            return self.current_pose;
        };

        if self.active_cam_id != Some(target_cam.id) {
            if self.active_cam_id.is_none()
                || target_cam.blend_in_s <= 1e-4
                || target_cam.blend_curve == BlendCurve::Cut
            {
                self.current_pose = target_cam.pose;
                self.blend = None;
            } else {
                // Interruptible blend: start smoothly from the exact current interpolated pose.
                self.blend = Some(ActiveBlend {
                    from_pose: self.current_pose,
                    to_cam_id: target_cam.id,
                    duration_s: target_cam.blend_in_s,
                    elapsed_s: 0.0,
                    curve: target_cam.blend_curve,
                });
            }
            self.active_cam_id = Some(target_cam.id);
        }

        if let Some(mut b) = self.blend.take() {
            b.elapsed_s += dt.max(0.0);
            let target_pose = self
                .cameras
                .iter()
                .find(|c| c.id == b.to_cam_id)
                .map(|c| c.pose)
                .unwrap_or(target_cam.pose);
            if b.elapsed_s >= b.duration_s {
                self.current_pose = target_pose;
            } else {
                let t = b.curve.evaluate(b.elapsed_s / b.duration_s.max(1e-5));
                self.current_pose = b.from_pose.lerp(&target_pose, t);
                self.blend = Some(b);
            }
        } else {
            self.current_pose = target_cam.pose;
        }

        self.current_pose
    }
}

/// Classical cinematography shot framing categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShotType {
    Establishing,
    Wide,
    Medium,
    CloseUp,
    OverTheShoulder,
    LowAngle,
    DutchAngle,
}

/// Candidate camera shot evaluated by the Automated Director.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectorCandidate {
    pub camera_id: u32,
    pub shot_type: ShotType,
    pub pose: CameraPose,
    /// `0.0` = completely unobstructed, `1.0` = completely occluded.
    pub occlusion_factor: f32,
    pub composition_priority: f32,
}

/// Scoring weights & cinematic grammar constraints for `AutoDirector`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DirectorConfig {
    pub min_hold_time_s: f32,
    pub weight_visibility: f32,
    pub weight_rule_of_thirds: f32,
    pub weight_distance_ideal: f32,
    pub weight_180_rule: f32,
    pub weight_composition: f32,
    pub ideal_subject_distance_m: f32,
}

impl Default for DirectorConfig {
    fn default() -> Self {
        Self {
            min_hold_time_s: 1.5,
            weight_visibility: 3.0,
            weight_rule_of_thirds: 1.5,
            weight_distance_ideal: 1.2,
            weight_180_rule: 4.0,
            weight_composition: 1.0,
            ideal_subject_distance_m: 6.0,
        }
    }
}

/// Automated Cinematic Director enforcing Rule of Thirds, Visibility, 180-Degree Line of Action,
/// and Minimum Hold Duration to prevent jarring cut spam.
#[derive(Debug, Clone, Default)]
pub struct AutoDirector {
    pub config: DirectorConfig,
    pub active_camera_id: Option<u32>,
    pub time_since_last_cut_s: f32,
    /// Signed side (+1.0 or -1.0) of the 180-degree line of action between primary & secondary subject.
    pub locked_action_side: Option<f32>,
}

impl AutoDirector {
    pub fn new(config: DirectorConfig) -> Self {
        Self {
            config,
            active_camera_id: None,
            time_since_last_cut_s: 999.0,
            locked_action_side: None,
        }
    }

    /// Compute signed side of `cam_pos` relative to the horizontal line from `subject_a` to `subject_b`.
    pub fn line_of_action_side(subject_a: Vec3, subject_b: Vec3, cam_pos: Vec3) -> f32 {
        let ab = Vec2::new(subject_b.x - subject_a.x, subject_b.z - subject_a.z);
        let ac = Vec2::new(cam_pos.x - subject_a.x, cam_pos.z - subject_a.z);
        let cross = ab.x * ac.y - ab.y * ac.x;
        if cross >= 0.0 {
            1.0
        } else {
            -1.0
        }
    }

    /// Score a single candidate shot in `[0, ~10+]` using visibility, Rule of Thirds alignment,
    /// ideal distance, and 180-degree continuity.
    pub fn score_candidate(
        &self,
        cand: &DirectorCandidate,
        subject_a: Vec3,
        subject_b: Option<Vec3>,
        viewport_aspect: f32,
    ) -> f32 {
        let vis = (1.0 - cand.occlusion_factor.clamp(0.0, 1.0)) * self.config.weight_visibility;

        // Project primary subject into NDC (-1..1) and measure proximity to Rule of Thirds intersections (+/- 1/3).
        let vp = cand.pose.lens.projection_matrix_vulkan(viewport_aspect) * cand.pose.view_matrix();
        let clip = vp * subject_a.extend(1.0);
        let thirds_score = if clip.w > 0.05 {
            let ndc = Vec2::new(clip.x / clip.w, clip.y / clip.w);
            if ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0 {
                let dx = (ndc.x.abs() - (1.0 / 3.0)).abs();
                let dy = (ndc.y.abs() - (1.0 / 3.0)).abs();
                let dist = (dx * dx + dy * dy).sqrt();
                (1.0 - (dist / 1.414)).clamp(0.0, 1.0) * self.config.weight_rule_of_thirds
            } else {
                -2.0
            }
        } else {
            -4.0
        };

        let dist_m = cand.pose.position.distance(subject_a);
        let dist_err = (dist_m - self.config.ideal_subject_distance_m).abs()
            / self.config.ideal_subject_distance_m.max(1.0);
        let dist_score = (1.0 - dist_err).clamp(0.0, 1.0) * self.config.weight_distance_ideal;

        let continuity_score = match (subject_b, self.locked_action_side) {
            (Some(sb), Some(locked)) => {
                let side = Self::line_of_action_side(subject_a, sb, cand.pose.position);
                if (side - locked).abs() < 0.5 {
                    self.config.weight_180_rule
                } else {
                    -self.config.weight_180_rule * 1.5
                }
            }
            _ => self.config.weight_180_rule * 0.5,
        };

        vis + thirds_score
            + dist_score
            + continuity_score
            + cand.composition_priority * self.config.weight_composition
    }

    /// Evaluate all candidates and return the chosen `camera_id`, respecting `min_hold_time_s`
    /// unless the active camera becomes severely occluded (`occlusion_factor > 0.8`).
    pub fn choose_camera(
        &mut self,
        candidates: &[DirectorCandidate],
        subject_a: Vec3,
        subject_b: Option<Vec3>,
        viewport_aspect: f32,
        dt: f32,
    ) -> Option<u32> {
        self.time_since_last_cut_s += dt.max(0.0);
        if candidates.is_empty() {
            return self.active_camera_id;
        }

        let current_occluded = self
            .active_camera_id
            .and_then(|id| candidates.iter().find(|c| c.camera_id == id))
            .is_some_and(|c| c.occlusion_factor > 0.8);

        if self.active_camera_id.is_some()
            && self.time_since_last_cut_s < self.config.min_hold_time_s
            && !current_occluded
        {
            return self.active_camera_id;
        }

        let mut best_id = candidates[0].camera_id;
        let mut best_score = f32::NEG_INFINITY;
        let mut best_pos = candidates[0].pose.position;

        for c in candidates {
            let s = self.score_candidate(c, subject_a, subject_b, viewport_aspect);
            if s > best_score {
                best_score = s;
                best_id = c.camera_id;
                best_pos = c.pose.position;
            }
        }

        if self.active_camera_id != Some(best_id) {
            self.active_camera_id = Some(best_id);
            self.time_since_last_cut_s = 0.0;
            if let (Some(sb), None) = (subject_b, self.locked_action_side) {
                self.locked_action_side = Some(Self::line_of_action_side(subject_a, sb, best_pos));
            }
        }
        self.active_camera_id
    }
}

/// Offline deterministic prompt-to-shotlist generator (local heuristic, zero external network calls).
pub fn generate_shot_list_from_prompt(prompt: &str, subject_center: Vec3) -> Vec<VirtualCamera> {
    let lower = prompt.to_ascii_lowercase();
    let mut shots = Vec::new();
    let mut id = 1_u32;

    if lower.contains("establish")
        || lower.contains("wide")
        || lower.contains("city")
        || lower.contains("reveal")
    {
        let mut lens = CineLensSpec::preset_24mm_wide();
        lens.focus_distance_m = 14.0;
        shots.push(VirtualCamera::new(
            id,
            "Establishing_24mm",
            10,
            CameraPose::look_at(
                subject_center + Vec3::new(10.0, 5.0, 12.0),
                subject_center,
                Vec3::Y,
                lens,
            ),
        ));
        id += 1;
    }

    if lower.contains("dialogue") || lower.contains("ots") || lower.contains("talk") {
        let lens = CineLensSpec::preset_50mm_standard();
        shots.push(VirtualCamera::new(
            id,
            "OTS_SpeakerA_50mm",
            20,
            CameraPose::look_at(
                subject_center + Vec3::new(1.8, 1.6, 2.6),
                subject_center + Vec3::Y * 1.5,
                Vec3::Y,
                lens,
            ),
        ));
        id += 1;
        shots.push(VirtualCamera::new(
            id,
            "CloseUp_SpeakerB_85mm",
            20,
            CameraPose::look_at(
                subject_center + Vec3::new(-1.5, 1.65, 2.2),
                subject_center + Vec3::Y * 1.55,
                Vec3::Y,
                CineLensSpec::preset_85mm_portrait(),
            ),
        ));
        id += 1;
    }

    if lower.contains("hero")
        || lower.contains("boss")
        || lower.contains("dramatic")
        || lower.contains("low")
    {
        let mut lens = CineLensSpec::preset_35mm();
        lens.anamorphic_squeeze = 2.0;
        shots.push(VirtualCamera::new(
            id,
            "Hero_LowAngle_35mm_Anamorphic",
            30,
            CameraPose::look_at(
                subject_center + Vec3::new(2.2, 0.45, 3.8),
                subject_center + Vec3::Y * 1.8,
                Vec3::Y,
                lens,
            ),
        ));
        id += 1;
    }

    if shots.is_empty() {
        shots.push(VirtualCamera::new(
            id,
            "Master_35mm",
            10,
            CameraPose::look_at(
                subject_center + Vec3::new(4.0, 2.2, 6.0),
                subject_center + Vec3::Y * 1.2,
                Vec3::Y,
                CineLensSpec::preset_35mm(),
            ),
        ));
    }
    shots
}
