//! UE5-Style AI Perception Component (`Sight`, `Hearing`, `Damage`) & `AC_ThreatManager`.

use super::config::EnemyAIConfig;
use glam::Vec3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StimulusKind {
    Sight,
    Hearing { loudness: f32 },
    Damage { amount: f32 },
}

#[derive(Debug, Clone, Copy)]
pub struct PerceptionStimulus {
    pub kind: StimulusKind,
    pub location: Vec3,
}

#[derive(Debug, Clone, Default)]
pub struct PerceptionUpdate {
    pub sees_target: bool,
    pub heard_noise: bool,
    pub took_damage: bool,
    pub last_known_location: Option<Vec3>,
    pub threat_score: f32,
}

/// Reusable Actor Component (`AIPerceptionComponent` + `AC_ThreatManager`) that evaluates
/// Sight FOV/range, Hearing noise stimuli, Damage aggro, and smooth threat decay.
#[derive(Debug, Clone, Default)]
pub struct AIPerceptionComponent {
    pub threat_score: f32,
    pub currently_sees_target: bool,
    pub last_known_location: Option<Vec3>,
}

impl AIPerceptionComponent {
    pub fn new() -> Self {
        Self::default()
    }

    /// Evaluates continuous Sight sense + any discrete Hearing/Damage stimuli this frame.
    pub fn update(
        &mut self,
        dt: f32,
        self_pos: Vec3,
        self_fwd: Vec3,
        target_pos: Option<Vec3>,
        stimuli: &[PerceptionStimulus],
        cfg: &EnemyAIConfig,
    ) -> PerceptionUpdate {
        let mut out = PerceptionUpdate::default();

        // 1. Sight Sense (radius + FOV cone + hysteresis lose_sight_radius)
        if let Some(tpos) = target_pos {
            let mut to_t = tpos - self_pos;
            to_t.y = 0.0;
            let dist = to_t.length();
            let max_r = if self.currently_sees_target {
                cfg.lose_sight_radius
            } else {
                cfg.sight_radius
            };
            let half_fov_cos = (cfg.sight_fov_deg * 0.5).to_radians().cos();
            let dir = if dist > 1e-4 { to_t / dist } else { self_fwd };
            let in_cone = dist < 2.2 || self_fwd.normalize_or_zero().dot(dir) >= half_fov_cos;

            if dist <= max_r && in_cone {
                self.currently_sees_target = true;
                self.last_known_location = Some(tpos);
                self.threat_score = (self.threat_score + 45.0 * dt).min(100.0);
                out.sees_target = true;
            } else {
                self.currently_sees_target = false;
            }
        } else {
            self.currently_sees_target = false;
        }

        // 2. Discrete Hearing & Damage Stimuli (e.g. pistol gunshot or bullet hit!)
        for stim in stimuli {
            match stim.kind {
                StimulusKind::Hearing { loudness } => {
                    let dist = self_pos.distance(stim.location);
                    if dist <= cfg.hearing_radius * loudness.max(0.5) {
                        out.heard_noise = true;
                        self.last_known_location = Some(stim.location);
                        self.threat_score = (self.threat_score + 42.0 * loudness).min(100.0);
                    }
                }
                StimulusKind::Damage { amount } => {
                    out.took_damage = true;
                    self.last_known_location = Some(stim.location);
                    self.threat_score = (self.threat_score + (amount * 2.5).max(55.0)).min(100.0);
                }
                StimulusKind::Sight => {
                    out.sees_target = true;
                    self.currently_sees_target = true;
                    self.last_known_location = Some(stim.location);
                    self.threat_score = 100.0;
                }
            }
        }

        // 3. Threat Decay when target is out of sight
        if !out.sees_target && !out.took_damage && !out.heard_noise {
            self.threat_score = (self.threat_score - cfg.threat_decay_per_sec * dt).max(0.0);
        }

        out.last_known_location = self.last_known_location;
        out.threat_score = self.threat_score;
        out
    }
}
