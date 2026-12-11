//! Reusable Character Customization, Dynamic Balance & Facial Expression Systems (`engine_animation::character_systems`).
//!
//! 100% game-agnostic and shared across players and NPCs:
//! - `CharacterAppearanceProfile`: height/build/tints/modular clothing slots/morph targets with JSON persistence
//! - `CharacterBalanceController`: progressive center-of-mass balance (`Steady -> CompensatoryStep -> Stumble -> Knockdown -> FullRagdoll`)
//! - `FacialExpressionController`: emotion blending, automatic blinking, and dialogue lip-sync viseme/jaw driver.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ============================================================================
// 1. Modular Character Customization Profile
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterAppearanceProfile {
    pub profile_name: String,
    /// Uniform height multiplier (clamped to 0.75..=1.35).
    pub height_scale: f32,
    /// Horizontal shoulder/torso build multiplier (clamped to 0.80..=1.30).
    pub build_scale: f32,
    pub skin_tint: [f32; 4],
    pub hair_tint: [f32; 4],
    pub eye_tint: [f32; 4],
    pub top_tint: [f32; 4],
    pub bottom_tint: [f32; 4],
    pub shoe_tint: [f32; 4],
    /// Modular equipment/clothing slots (e.g. "hair" -> "long_metal", "jacket" -> "leather_studded").
    pub modular_slots: HashMap<String, String>,
    /// Morph target / blend-shape weights (0.0..=1.0).
    pub morph_weights: HashMap<String, f32>,
}

impl Default for CharacterAppearanceProfile {
    fn default() -> Self {
        Self {
            profile_name: "DefaultHumanoid".into(),
            height_scale: 1.0,
            build_scale: 1.0,
            skin_tint: [0.96, 0.84, 0.76, 1.0],
            hair_tint: [0.12, 0.11, 0.14, 1.0],
            eye_tint: [0.22, 0.36, 0.54, 1.0],
            top_tint: [0.14, 0.14, 0.18, 1.0],
            bottom_tint: [0.16, 0.20, 0.28, 1.0],
            shoe_tint: [0.10, 0.10, 0.12, 1.0],
            modular_slots: HashMap::new(),
            morph_weights: HashMap::new(),
        }
    }
}

impl CharacterAppearanceProfile {
    pub fn sanitized(&self) -> Self {
        let mut out = self.clone();
        out.height_scale = out.height_scale.clamp(0.75, 1.35);
        out.build_scale = out.build_scale.clamp(0.80, 1.30);
        for v in out.morph_weights.values_mut() {
            *v = v.clamp(0.0, 1.0);
        }
        out
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(&self.sanitized())
    }

    pub fn from_json(raw: &str) -> Result<Self, serde_json::Error> {
        Ok(serde_json::from_str::<Self>(raw)?.sanitized())
    }
}

// ============================================================================
// 2. Dynamic Balance & Progressive Ragdoll Controller
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BalanceOutcome {
    Steady,
    CompensatoryStep,
    Stumble,
    Knockdown,
    FullRagdoll,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterBalanceController {
    /// Current postural stability (`1.0` = perfectly balanced, `0.0` = lost footing).
    pub stability: f32,
    pub mass_kg: f32,
    pub recovery_rate_per_s: f32,
    pub last_outcome: BalanceOutcome,
}

impl Default for CharacterBalanceController {
    fn default() -> Self {
        Self {
            stability: 1.0,
            mass_kg: 75.0,
            recovery_rate_per_s: 0.45,
            last_outcome: BalanceOutcome::Steady,
        }
    }
}

impl CharacterBalanceController {
    /// Applies an external SI impulse (N·s) accounting for ground slope (degrees) and returns
    /// the progressive physical/animation outcome so light bumps never trigger full ragdoll.
    pub fn apply_impulse(&mut self, impulse_ns: f32, slope_deg: f32) -> BalanceOutcome {
        let slope_penalty = 1.0 + (slope_deg.clamp(0.0, 45.0) / 45.0) * 0.45;
        let normalized = (impulse_ns.max(0.0) / (self.mass_kg.max(20.0) * 8.0)) * slope_penalty;
        self.stability = (self.stability - normalized).clamp(0.0, 1.0);
        self.last_outcome = if normalized >= 1.35 {
            BalanceOutcome::FullRagdoll
        } else if self.stability <= 0.15 || normalized >= 0.90 {
            BalanceOutcome::Knockdown
        } else if self.stability <= 0.48 || normalized >= 0.50 {
            BalanceOutcome::Stumble
        } else if normalized >= 0.18 {
            BalanceOutcome::CompensatoryStep
        } else {
            BalanceOutcome::Steady
        };
        self.last_outcome
    }

    /// Smoothly recovers postural stability over time while grounded.
    pub fn tick(&mut self, dt: f32, grounded: bool) {
        if grounded && dt > 0.0 {
            self.stability = (self.stability + self.recovery_rate_per_s * dt).clamp(0.0, 1.0);
            if self.stability > 0.85 {
                self.last_outcome = BalanceOutcome::Steady;
            }
        }
    }
}

// ============================================================================
// 3. Facial Expression, Blink & Lip-Sync Layer
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FacialEmotion {
    Neutral,
    Happy,
    Angry,
    Surprised,
    Fear,
    Focused,
    Pain,
    Determined,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FacialExpressionController {
    pub target_emotion: FacialEmotion,
    pub emotion_intensity: f32,
    pub blink_timer_s: f32,
    pub blink_interval_s: f32,
    pub blink_weight: f32,
    pub jaw_open: f32,
}

impl Default for FacialExpressionController {
    fn default() -> Self {
        Self {
            target_emotion: FacialEmotion::Neutral,
            emotion_intensity: 0.0,
            blink_timer_s: 0.0,
            blink_interval_s: 3.4,
            blink_weight: 0.0,
            jaw_open: 0.0,
        }
    }
}

impl FacialExpressionController {
    pub fn set_emotion(&mut self, emotion: FacialEmotion, intensity: f32) {
        self.target_emotion = emotion;
        self.emotion_intensity = intensity.clamp(0.0, 1.0);
    }

    /// Advances automatic natural blinking and smooths dialogue audio amplitude into `jaw_open`.
    pub fn tick(&mut self, dt: f32, voice_amplitude_01: f32) {
        if dt <= 0.0 {
            return;
        }
        self.blink_timer_s += dt;
        let cycle = self.blink_interval_s.max(1.2);
        if self.blink_timer_s >= cycle {
            self.blink_timer_s -= cycle;
        }
        // Crisp 0.14s blink pulse at the start of each cycle
        self.blink_weight = if self.blink_timer_s < 0.07 {
            self.blink_timer_s / 0.07
        } else if self.blink_timer_s < 0.14 {
            1.0 - (self.blink_timer_s - 0.07) / 0.07
        } else {
            0.0
        };
        let target_jaw = voice_amplitude_01.clamp(0.0, 1.0) * 0.85;
        self.jaw_open += (target_jaw - self.jaw_open) * (dt * 18.0).clamp(0.0, 1.0);
    }

    /// Produces normalized morph-target weights ready for facial blendshape evaluation.
    pub fn evaluate_blendshapes(&self) -> HashMap<&'static str, f32> {
        let mut out = HashMap::new();
        out.insert("blink_L", self.blink_weight);
        out.insert("blink_R", self.blink_weight);
        out.insert("jaw_open", self.jaw_open);
        match self.target_emotion {
            FacialEmotion::Neutral => {}
            FacialEmotion::Happy => {
                out.insert("mouth_smile", self.emotion_intensity);
            }
            FacialEmotion::Angry => {
                out.insert("brow_down", self.emotion_intensity);
                out.insert("mouth_frown", self.emotion_intensity * 0.7);
            }
            FacialEmotion::Surprised => {
                out.insert("brow_up", self.emotion_intensity);
                out.insert("eye_wide", self.emotion_intensity * 0.85);
            }
            FacialEmotion::Fear => {
                out.insert("brow_inner_up", self.emotion_intensity);
                out.insert("eye_wide", self.emotion_intensity * 0.75);
            }
            FacialEmotion::Focused | FacialEmotion::Determined => {
                out.insert("brow_down", self.emotion_intensity * 0.55);
            }
            FacialEmotion::Pain => {
                out.insert("brow_down", self.emotion_intensity * 0.8);
                out.insert("eye_squint", self.emotion_intensity * 0.85);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_profile_sanitizes_and_roundtrips_json() {
        let mut prof = CharacterAppearanceProfile::default();
        prof.height_scale = 5.0; // out of bounds -> clamped
        prof.modular_slots
            .insert("jacket".into(), "leather_metal".into());
        prof.morph_weights.insert("muscularity".into(), 1.8);
        let json = prof.to_json().unwrap();
        let restored = CharacterAppearanceProfile::from_json(&json).unwrap();
        assert!((restored.height_scale - 1.35).abs() < 1e-4);
        assert!((restored.morph_weights["muscularity"] - 1.0).abs() < 1e-4);
        assert_eq!(restored.modular_slots["jacket"], "leather_metal");
    }

    #[test]
    fn balance_controller_progresses_from_step_to_ragdoll() {
        let mut bal = CharacterBalanceController::default();
        assert_eq!(
            bal.apply_impulse(140.0, 0.0),
            BalanceOutcome::CompensatoryStep
        );
        bal.tick(2.0, true);
        assert_eq!(bal.apply_impulse(340.0, 0.0), BalanceOutcome::Stumble);
        assert_eq!(bal.apply_impulse(900.0, 0.0), BalanceOutcome::FullRagdoll);
    }

    #[test]
    fn facial_controller_drives_blink_emotion_and_lipsync() {
        let mut face = FacialExpressionController::default();
        face.set_emotion(FacialEmotion::Angry, 0.9);
        face.tick(0.05, 0.8);
        let shapes = face.evaluate_blendshapes();
        assert!(shapes["blink_L"] > 0.5);
        assert!(shapes["jaw_open"] > 0.2);
        assert!((shapes["brow_down"] - 0.9).abs() < 1e-4);
    }
}
