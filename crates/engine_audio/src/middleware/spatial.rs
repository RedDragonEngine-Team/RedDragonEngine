//! 3D Spatial Audio Engine:
//! Attenuation Curves, Equal-Power Stereo Panning, Distance Air-Absorption LPF,
//! Wall Occlusion Filtering, and Velocity-Based Doppler Pitch Shift.

use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttenuationCurve {
    InverseSquare,
    Logarithmic,
    Linear,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SpatialParams {
    pub position: Vec3,
    pub velocity: Vec3,
    pub min_distance: f32,
    pub max_distance: f32,
    pub curve: AttenuationCurve,
    /// 0.0 = unobstructed line-of-sight, 1.0 = fully occluded behind thick wall.
    pub occlusion: f32,
    pub doppler_scale: f32,
}

impl Default for SpatialParams {
    fn default() -> Self {
        Self {
            position: Vec3::ZERO,
            velocity: Vec3::ZERO,
            min_distance: 1.5,
            max_distance: 35.0,
            curve: AttenuationCurve::InverseSquare,
            occlusion: 0.0,
            doppler_scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SpatialResult {
    pub gain_l: f32,
    pub gain_r: f32,
    pub distance: f32,
    /// Suggested low-pass cutoff (Hz) combining air absorption + wall occlusion.
    pub lowpass_hz: f32,
    /// Doppler pitch multiplier (1.0 = neutral).
    pub doppler_pitch: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialAudioEngine {
    pub listener_pos: Vec3,
    pub listener_right: Vec3,
    pub listener_velocity: Vec3,
    pub speed_of_sound: f32,
}

impl Default for SpatialAudioEngine {
    fn default() -> Self {
        Self {
            listener_pos: Vec3::ZERO,
            listener_right: Vec3::X,
            listener_velocity: Vec3::ZERO,
            speed_of_sound: 343.0,
        }
    }
}

impl SpatialAudioEngine {
    pub fn update_listener(&mut self, pos: Vec3, right: Vec3, velocity: Vec3) {
        self.listener_pos = pos;
        self.listener_right = right.normalize_or_zero();
        self.listener_velocity = velocity;
    }

    /// Evaluate full 3D spatial attenuation, stereo pan, air-absorption/occlusion LPF, and Doppler shift.
    pub fn evaluate(&self, params: &SpatialParams) -> SpatialResult {
        let delta = params.position - self.listener_pos;
        let dist = delta.length();
        if dist >= params.max_distance {
            return SpatialResult {
                gain_l: 0.0,
                gain_r: 0.0,
                distance: dist,
                lowpass_hz: 600.0,
                doppler_pitch: 1.0,
            };
        }

        let atten = self.compute_attenuation(dist, params.min_distance, params.max_distance, params.curve);
        let occ = params.occlusion.clamp(0.0, 1.0);
        let effective_gain = atten * (1.0 - occ * 0.65);

        let pan = if dist > 0.001 {
            delta.normalize().dot(self.listener_right).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let gain_l = effective_gain * ((1.0 - pan) * 0.5).sqrt();
        let gain_r = effective_gain * ((1.0 + pan) * 0.5).sqrt();

        // Air absorption drops highs over distance; occlusion muffles even further
        let dist_t = (dist / params.max_distance.max(0.1)).clamp(0.0, 1.0);
        let air_lpf = 18_000.0 * (1.0 - dist_t * 0.72);
        let lowpass_hz = (air_lpf * (1.0 - occ * 0.85)).clamp(350.0, 18_000.0);

        let doppler_pitch = self.compute_doppler(delta, params.velocity, params.doppler_scale);

        SpatialResult {
            gain_l,
            gain_r,
            distance: dist,
            lowpass_hz,
            doppler_pitch,
        }
    }

    fn compute_attenuation(&self, dist: f32, min_d: f32, max_d: f32, curve: AttenuationCurve) -> f32 {
        if dist <= min_d {
            return 1.0;
        }
        let span = (max_d - min_d).max(0.01);
        let t = ((dist - min_d) / span).clamp(0.0, 1.0);
        match curve {
            AttenuationCurve::Linear => 1.0 - t,
            AttenuationCurve::InverseSquare => (1.0 - t).powi(2),
            AttenuationCurve::Logarithmic => (1.0 - t.sqrt()).max(0.0),
        }
    }

    fn compute_doppler(&self, delta: Vec3, source_vel: Vec3, scale: f32) -> f32 {
        if scale <= 0.001 || delta.length_squared() < 1e-4 {
            return 1.0;
        }
        let dir = delta.normalize();
        let v_listener = self.listener_velocity.dot(dir) * scale;
        let v_source = source_vel.dot(dir) * scale;
        let c = self.speed_of_sound.max(50.0);
        ((c + v_listener) / (c + v_source).max(20.0)).clamp(0.5, 2.0)
    }
}
