//! 3D Spatial Audio Engine (§5):
//! Attenuation Curves, Emission Cones, Spread, Volumetric/Spline/Surface Emitters,
//! Binaural HRTF (ITD + ILD Head-Shadow), Air-Absorption LPF, Wall Occlusion & Doppler.

use crate::metasound::dsp::{apply_biquad, BiquadMode};
use crate::metasound::StereoBuffer;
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ExtendedSpatialParams {
    pub base: SpatialParams,
    pub forward: Vec3,
    pub cone_inner_deg: f32,
    pub cone_outer_deg: f32,
    pub cone_outer_gain: f32,
    pub spread: f32,
    pub volumetric_radius: f32,
    pub hrtf_binaural: bool,
}

impl Default for ExtendedSpatialParams {
    fn default() -> Self {
        Self {
            base: SpatialParams::default(),
            forward: Vec3::Z,
            cone_inner_deg: 360.0,
            cone_outer_deg: 360.0,
            cone_outer_gain: 0.25,
            spread: 0.0,
            volumetric_radius: 0.0,
            hrtf_binaural: true,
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
    /// Binaural Interaural Time Difference in ms (`< 0` = left ear first, `> 0` = right ear first).
    pub itd_ms: f32,
    /// Far-ear head-shadow LPF cutoff (Hz) for binaural ILD.
    pub far_ear_lpf_hz: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialAudioEngine {
    pub listener_pos: Vec3,
    pub listener_right: Vec3,
    pub listener_up: Vec3,
    pub listener_velocity: Vec3,
    pub speed_of_sound: f32,
    pub hrtf_enabled: bool,
}

impl Default for SpatialAudioEngine {
    fn default() -> Self {
        Self {
            listener_pos: Vec3::ZERO,
            listener_right: Vec3::X,
            listener_up: Vec3::Y,
            listener_velocity: Vec3::ZERO,
            speed_of_sound: 343.0,
            hrtf_enabled: true,
        }
    }
}

impl SpatialAudioEngine {
    pub fn update_listener(&mut self, pos: Vec3, right: Vec3, velocity: Vec3) {
        self.listener_pos = pos;
        self.listener_right = right.normalize_or_zero();
        self.listener_velocity = velocity;
    }

    pub fn update_listener_full(&mut self, pos: Vec3, right: Vec3, up: Vec3, velocity: Vec3) {
        self.listener_pos = pos;
        self.listener_right = right.normalize_or_zero();
        self.listener_up = up.normalize_or_zero();
        self.listener_velocity = velocity;
    }

    /// Evaluate full 3D spatial attenuation, stereo pan, air-absorption/occlusion LPF, and Doppler shift.
    pub fn evaluate(&self, params: &SpatialParams) -> SpatialResult {
        self.evaluate_extended(&ExtendedSpatialParams {
            base: *params,
            ..Default::default()
        })
    }

    /// Evaluates extended 3D spatialization with emission cones, spread, volumetric radius, and HRTF ITD/ILD.
    pub fn evaluate_extended(&self, ext: &ExtendedSpatialParams) -> SpatialResult {
        let params = &ext.base;
        let delta = params.position - self.listener_pos;
        let dist = delta.length();
        if dist >= params.max_distance {
            return SpatialResult {
                gain_l: 0.0,
                gain_r: 0.0,
                distance: dist,
                lowpass_hz: 600.0,
                doppler_pitch: 1.0,
                itd_ms: 0.0,
                far_ear_lpf_hz: 18_000.0,
            };
        }

        let atten =
            self.compute_attenuation(dist, params.min_distance, params.max_distance, params.curve);
        let occ = params.occlusion.clamp(0.0, 1.0);

        // Directional emission cone attenuation
        let mut cone_gain = 1.0_f32;
        if ext.cone_outer_deg < 359.5 && dist > 0.01 && ext.forward.length_squared() > 0.001 {
            let to_listener = (-delta).normalize();
            let angle_deg = ext
                .forward
                .normalize()
                .dot(to_listener)
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees()
                * 2.0;
            if angle_deg > ext.cone_inner_deg {
                let span = (ext.cone_outer_deg - ext.cone_inner_deg).max(1.0);
                let t = ((angle_deg - ext.cone_inner_deg) / span).clamp(0.0, 1.0);
                cone_gain = 1.0 - t * (1.0 - ext.cone_outer_gain.clamp(0.0, 1.0));
            }
        }

        let effective_gain = atten * cone_gain * (1.0 - occ * 0.65);

        let raw_pan = if dist > 0.001 {
            delta.normalize().dot(self.listener_right).clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let vol_blend = if ext.volumetric_radius > 0.01 && dist < ext.volumetric_radius {
            dist / ext.volumetric_radius
        } else {
            1.0
        };
        let pan = raw_pan * (1.0 - ext.spread.clamp(0.0, 1.0)) * vol_blend;
        let gain_l = effective_gain * ((1.0 - pan) * 0.5).sqrt();
        let gain_r = effective_gain * ((1.0 + pan) * 0.5).sqrt();

        // Air absorption drops highs over distance; occlusion muffles even further
        let dist_t = (dist / params.max_distance.max(0.1)).clamp(0.0, 1.0);
        let air_lpf = 18_000.0 * (1.0 - dist_t * 0.72);
        let lowpass_hz = (air_lpf * (1.0 - occ * 0.85)).clamp(350.0, 18_000.0);

        let doppler_pitch = self.compute_doppler(delta, params.velocity, params.doppler_scale);

        // Binaural HRTF approximation: ITD up to 0.65 ms (Woodworth formula) + ILD head-shadow
        let use_hrtf = self.hrtf_enabled && ext.hrtf_binaural;
        let itd_ms = if use_hrtf { pan * 0.65 } else { 0.0 };
        let far_ear_lpf_hz = if use_hrtf {
            18_000.0 - pan.abs() * 11_500.0
        } else {
            18_000.0
        };

        SpatialResult {
            gain_l,
            gain_r,
            distance: dist,
            lowpass_hz,
            doppler_pitch,
            itd_ms,
            far_ear_lpf_hz,
        }
    }

    /// Nearest point along a spline/polyline (e.g., river, road, traffic lane) to the listener.
    pub fn closest_point_on_polyline(listener: Vec3, points: &[Vec3]) -> Vec3 {
        if points.is_empty() {
            return Vec3::ZERO;
        }
        if points.len() == 1 {
            return points[0];
        }
        let mut best = points[0];
        let mut best_d2 = listener.distance_squared(best);
        for seg in points.windows(2) {
            let a = seg[0];
            let b = seg[1];
            let ab = b - a;
            let len2 = ab.length_squared();
            let t = if len2 > 1e-6 {
                ((listener - a).dot(ab) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let cand = a + ab * t;
            let d2 = listener.distance_squared(cand);
            if d2 < best_d2 {
                best_d2 = d2;
                best = cand;
            }
        }
        best
    }

    /// Nearest point on/inside a volumetric AABB (e.g., crowd zone, waterfall, forest).
    pub fn closest_point_on_aabb(listener: Vec3, min: Vec3, max: Vec3) -> Vec3 {
        listener.clamp(min, max)
    }

    /// Applies binaural ITD delay & head-shadow LPF to a rendered stereo buffer.
    pub fn apply_binaural_itd_ild(buf: &mut StereoBuffer, itd_ms: f32, far_ear_lpf_hz: f32) {
        let sr = buf.sample_rate.max(1) as f32;
        let delay_samples = ((itd_ms.abs() * 0.001) * sr).round() as usize;
        if delay_samples > 0 && delay_samples < buf.left.len() {
            if itd_ms > 0.0 {
                // Sound on right -> delay left ear & apply head-shadow LPF to left
                let mut shifted = vec![0.0_f32; buf.left.len()];
                shifted[delay_samples..]
                    .copy_from_slice(&buf.left[..buf.left.len() - delay_samples]);
                buf.left = apply_biquad(&shifted, sr, BiquadMode::LowPass, far_ear_lpf_hz, 0.707);
            } else {
                // Sound on left -> delay right ear & apply head-shadow LPF to right
                let mut shifted = vec![0.0_f32; buf.right.len()];
                shifted[delay_samples..]
                    .copy_from_slice(&buf.right[..buf.right.len() - delay_samples]);
                buf.right = apply_biquad(&shifted, sr, BiquadMode::LowPass, far_ear_lpf_hz, 0.707);
            }
            buf.update_peaks();
        }
    }

    fn compute_attenuation(
        &self,
        dist: f32,
        min_d: f32,
        max_d: f32,
        curve: AttenuationCurve,
    ) -> f32 {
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
