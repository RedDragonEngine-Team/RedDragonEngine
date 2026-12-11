//! Camera Spline Paths (Arc-Length Parameterized Catmull-Rom), Procedural Spring-Arm Rigs,
//! Over-the-Shoulder / Chase / Lock-On / Dolly-Zoom Controllers, and Accessibility-Safe Shake.

use crate::cinematic::optics::{CameraPose, CineLensSpec};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Control point along a 3D camera rail/dolly spline.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SplineControlPoint {
    pub position: Vec3,
    /// Optional banking roll angle in degrees around the forward tangent.
    pub bank_deg: f32,
    /// Optional focal length override in mm along the path.
    pub focal_length_mm: f32,
}

impl SplineControlPoint {
    pub fn new(position: Vec3) -> Self {
        Self {
            position,
            bank_deg: 0.0,
            focal_length_mm: 35.0,
        }
    }
}

/// Arc-length parameterized Catmull-Rom 3D camera spline for constant-speed motion.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraSplinePath {
    pub name: String,
    pub closed: bool,
    pub points: Vec<SplineControlPoint>,
    /// Precomputed cumulative arc-length lookup table: `(u_global, cumulative_length_m)`.
    #[serde(skip)]
    arc_lut: Vec<(f32, f32)>,
    #[serde(skip)]
    total_length_m: f32,
}

impl CameraSplinePath {
    pub fn new(name: impl Into<String>, points: Vec<SplineControlPoint>, closed: bool) -> Self {
        let mut s = Self {
            name: name.into(),
            closed,
            points,
            arc_lut: Vec::new(),
            total_length_m: 0.0,
        };
        s.rebuild_arc_length_lut(128);
        s
    }

    pub fn total_length_m(&self) -> f32 {
        self.total_length_m
    }

    /// Rebuild the arc-length LUT (`samples_per_segment` subdivisions per spline span).
    pub fn rebuild_arc_length_lut(&mut self, samples_per_segment: usize) {
        self.arc_lut.clear();
        self.total_length_m = 0.0;
        let segs = self.segment_count();
        if segs == 0 {
            return;
        }
        let steps = (segs * samples_per_segment.max(8)).max(8);
        self.arc_lut.reserve(steps + 1);
        let mut prev = self.sample_raw(0.0).0;
        self.arc_lut.push((0.0, 0.0));
        let mut accum = 0.0_f32;
        for i in 1..=steps {
            let u = i as f32 / steps as f32;
            let p = self.sample_raw(u).0;
            accum += p.distance(prev);
            self.arc_lut.push((u, accum));
            prev = p;
        }
        self.total_length_m = accum;
    }

    fn segment_count(&self) -> usize {
        if self.points.len() < 2 {
            0
        } else if self.closed {
            self.points.len()
        } else {
            self.points.len() - 1
        }
    }

    fn get_point(&self, idx: isize) -> SplineControlPoint {
        let n = self.points.len() as isize;
        let wrapped = if self.closed {
            idx.rem_euclid(n)
        } else {
            idx.clamp(0, n - 1)
        };
        self.points[wrapped as usize]
    }

    /// Raw Catmull-Rom evaluation at normalized parameter `u` in `0.0..=1.0`.
    pub fn sample_raw(&self, u: f32) -> (Vec3, f32, f32) {
        let segs = self.segment_count();
        if segs == 0 {
            let p = self
                .points
                .first()
                .copied()
                .unwrap_or(SplineControlPoint::new(Vec3::ZERO));
            return (p.position, p.bank_deg, p.focal_length_mm);
        }
        let clamped = if self.closed {
            u.rem_euclid(1.0)
        } else {
            u.clamp(0.0, 1.0)
        };
        let scaled = clamped * segs as f32;
        let seg = (scaled.floor() as isize).min(segs as isize - 1);
        let t = (scaled - seg as f32).clamp(0.0, 1.0);

        let p0 = self.get_point(seg - 1);
        let p1 = self.get_point(seg);
        let p2 = self.get_point(seg + 1);
        let p3 = self.get_point(seg + 2);

        let t2 = t * t;
        let t3 = t2 * t;
        let pos = 0.5
            * ((2.0 * p1.position)
                + (-p0.position + p2.position) * t
                + (2.0 * p0.position - 5.0 * p1.position + 4.0 * p2.position - p3.position) * t2
                + (-p0.position + 3.0 * p1.position - 3.0 * p2.position + p3.position) * t3);
        let bank = p1.bank_deg + (p2.bank_deg - p1.bank_deg) * t;
        let focal = p1.focal_length_mm + (p2.focal_length_mm - p1.focal_length_mm) * t;
        (pos, bank, focal)
    }

    /// Map a distance in meters along the spline to normalized parameter `u` via binary search.
    pub fn distance_to_u(&self, distance_m: f32) -> f32 {
        if self.arc_lut.is_empty() || self.total_length_m <= 1e-6 {
            return 0.0;
        }
        let d = if self.closed {
            distance_m.rem_euclid(self.total_length_m)
        } else {
            distance_m.clamp(0.0, self.total_length_m)
        };
        let idx = self
            .arc_lut
            .partition_point(|&(_, len)| len < d)
            .min(self.arc_lut.len() - 1);
        if idx == 0 {
            return 0.0;
        }
        let (u0, l0) = self.arc_lut[idx - 1];
        let (u1, l1) = self.arc_lut[idx];
        let span = (l1 - l0).max(1e-6);
        let frac = ((d - l0) / span).clamp(0.0, 1.0);
        u0 + (u1 - u0) * frac
    }

    /// Sample a full `CameraPose` at constant arc-length distance `distance_m`,
    /// optionally looking at a world target (or along the spline tangent when `look_at_target` is `None`).
    pub fn sample_pose_at_distance(
        &self,
        distance_m: f32,
        look_at_target: Option<Vec3>,
        base_lens: CineLensSpec,
    ) -> CameraPose {
        let u = self.distance_to_u(distance_m);
        let (pos, bank_deg, focal_mm) = self.sample_raw(u);
        let target = look_at_target.unwrap_or_else(|| {
            let u_ahead = self.distance_to_u(distance_m + 0.05);
            let (ahead, _, _) = self.sample_raw(u_ahead);
            if ahead.distance_squared(pos) > 1e-6 {
                ahead
            } else {
                pos - Vec3::Z
            }
        });
        let mut lens = base_lens;
        lens.focal_length_mm = focal_mm.max(1.0);
        let mut pose = CameraPose::look_at(pos, target, Vec3::Y, lens);
        if bank_deg.abs() > 1e-4 {
            let roll = Quat::from_axis_angle(pose.forward(), bank_deg.to_radians());
            pose.rotation = (roll * pose.rotation).normalize();
        }
        pose
    }
}

/// Critically-damped spring-arm rig for Third-Person, Over-the-Shoulder, and Vehicle Chase cameras.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpringArmRig {
    pub arm_length_m: f32,
    pub shoulder_offset_m: Vec3,
    pub shoulder_side: f32,
    pub position_damping: f32,
    pub rotation_damping: f32,
    pub look_ahead_scale: f32,
    pub pitch_limits_deg: (f32, f32),
    pub probe_radius_m: f32,
    #[serde(skip)]
    pub current_position: Vec3,
    #[serde(skip)]
    pub current_rotation: Quat,
    #[serde(skip)]
    initialized: bool,
}

impl Default for SpringArmRig {
    fn default() -> Self {
        Self {
            arm_length_m: 4.5,
            shoulder_offset_m: Vec3::new(0.65, 1.65, 0.0),
            shoulder_side: 1.0,
            position_damping: 10.0,
            rotation_damping: 14.0,
            look_ahead_scale: 0.35,
            pitch_limits_deg: (-65.0, 75.0),
            probe_radius_m: 0.25,
            current_position: Vec3::new(0.0, 2.0, 5.0),
            current_rotation: Quat::IDENTITY,
            initialized: false,
        }
    }
}

impl SpringArmRig {
    pub fn toggle_shoulder(&mut self) {
        self.shoulder_side = -self.shoulder_side;
    }

    /// Step the spring-arm rig. `collision_resolver` optionally clamps the camera boom
    /// against world geometry (e.g. `engine_physics::PhysicsWorld::resolve_camera_boom`).
    #[allow(clippy::too_many_arguments)]
    pub fn step<F>(
        &mut self,
        pivot_pos: Vec3,
        pivot_velocity: Vec3,
        yaw_rad: f32,
        pitch_rad: f32,
        dt: f32,
        lens: CineLensSpec,
        collision_resolver: Option<F>,
    ) -> CameraPose
    where
        F: FnOnce(Vec3, Vec3, f32) -> Vec3,
    {
        let clamped_pitch = pitch_rad.clamp(
            self.pitch_limits_deg.0.to_radians(),
            self.pitch_limits_deg.1.to_radians(),
        );
        let rot_yaw = Quat::from_rotation_y(yaw_rad);
        let rot_pitch = Quat::from_rotation_x(clamped_pitch);
        let desired_rot = (rot_yaw * rot_pitch).normalize();

        let shoulder = Vec3::new(
            self.shoulder_offset_m.x * self.shoulder_side,
            self.shoulder_offset_m.y,
            self.shoulder_offset_m.z,
        );
        let anchor = pivot_pos + rot_yaw * shoulder;
        let back = desired_rot * Vec3::Z;
        let mut desired_pos = anchor + back * self.arm_length_m;
        if let Some(resolve) = collision_resolver {
            desired_pos = resolve(anchor, desired_pos, self.probe_radius_m);
        }

        let look_target =
            anchor + pivot_velocity * self.look_ahead_scale + (desired_rot * -Vec3::Z) * 8.0;
        let target_pose = CameraPose::look_at(desired_pos, look_target, Vec3::Y, lens);

        if !self.initialized || dt <= 0.0 {
            self.current_position = desired_pos;
            self.current_rotation = target_pose.rotation;
            self.initialized = true;
        } else {
            let pos_alpha = 1.0 - (-self.position_damping * dt).exp();
            let rot_alpha = 1.0 - (-self.rotation_damping * dt).exp();
            self.current_position = self.current_position.lerp(desired_pos, pos_alpha);
            self.current_rotation = self
                .current_rotation
                .normalize()
                .slerp(target_pose.rotation, rot_alpha)
                .normalize();
        }

        CameraPose {
            position: self.current_position,
            rotation: self.current_rotation,
            lens,
        }
    }
}

/// Composable procedural camera shake & handheld micro-motion with accessibility scaling.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraShakeInstance {
    pub amplitude_pos_m: Vec3,
    pub amplitude_rot_deg: Vec3,
    pub frequency_hz: f32,
    pub duration_s: f32,
    pub elapsed_s: f32,
    pub fade_out_power: f32,
    pub seed: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CameraShakeStack {
    pub shakes: Vec<CameraShakeInstance>,
    /// Global accessibility multiplier in `0.0..=1.0` (0.0 disables all camera shake / motion).
    pub accessibility_motion_scale: f32,
}

impl Default for CameraShakeStack {
    fn default() -> Self {
        Self {
            shakes: Vec::new(),
            accessibility_motion_scale: 1.0,
        }
    }
}

impl CameraShakeStack {
    pub fn push(&mut self, shake: CameraShakeInstance) {
        self.shakes.push(shake);
    }

    pub fn add_explosion_impulse(&mut self, intensity: f32) {
        let k = intensity.clamp(0.0, 2.0);
        self.push(CameraShakeInstance {
            amplitude_pos_m: Vec3::new(0.12, 0.16, 0.06) * k,
            amplitude_rot_deg: Vec3::new(1.6, 1.2, 2.2) * k,
            frequency_hz: 18.0,
            duration_s: 0.65,
            elapsed_s: 0.0,
            fade_out_power: 2.0,
            seed: 1.73,
        });
    }

    /// Advance active shakes and apply deterministic layered offset to `pose`.
    pub fn apply_and_step(&mut self, pose: &mut CameraPose, dt: f32) {
        let scale = self.accessibility_motion_scale.clamp(0.0, 1.0);
        let mut total_pos = Vec3::ZERO;
        let mut total_rot_deg = Vec3::ZERO;

        for s in &mut self.shakes {
            s.elapsed_s += dt.max(0.0);
            if s.elapsed_s < s.duration_s && s.duration_s > 1e-5 {
                let life = 1.0 - (s.elapsed_s / s.duration_s).clamp(0.0, 1.0);
                let env = life.powf(s.fade_out_power.max(0.5)) * scale;
                let w = s.elapsed_s * s.frequency_hz * std::f32::consts::TAU + s.seed;
                let nx = (w * 1.0).sin() * 0.65 + (w * 2.13).cos() * 0.35;
                let ny = (w * 1.37).cos() * 0.65 + (w * 2.71).sin() * 0.35;
                let nz = (w * 0.89).sin() * 0.70 + (w * 1.91).cos() * 0.30;
                total_pos += Vec3::new(nx, ny, nz) * s.amplitude_pos_m * env;
                total_rot_deg += Vec3::new(ny, nx, nz) * s.amplitude_rot_deg * env;
            }
        }
        self.shakes.retain(|s| s.elapsed_s < s.duration_s);

        if scale > 0.0 && (total_pos.length_squared() > 0.0 || total_rot_deg.length_squared() > 0.0)
        {
            pose.position +=
                pose.right() * total_pos.x + pose.up() * total_pos.y + pose.forward() * total_pos.z;
            let q_delta = Quat::from_euler(
                glam::EulerRot::YXZ,
                total_rot_deg.y.to_radians(),
                total_rot_deg.x.to_radians(),
                total_rot_deg.z.to_radians(),
            );
            pose.rotation = (pose.rotation * q_delta).normalize();
        }
    }
}
