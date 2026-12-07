//! SoundCue Variation Container & Voice Concurrency Rules.
//! Prevents repetitive audio ("machine-gun effect") with Random/Shuffle/Sequential patch selection,
//! pitch/gain micro-randomization, and UE5-style Concurrency voice limits.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CuePlayMode {
    Random,
    ShuffleNoRepeat,
    Sequential,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConcurrencyRule {
    StealOldest,
    StealQuietest,
    RejectNew,
}

#[derive(Debug, Clone)]
pub struct SoundCueSelection {
    pub patch_name: String,
    pub pitch_mult: f32,
    pub gain_mult: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoundCue {
    pub name: String,
    pub patch_names: Vec<String>,
    pub mode: CuePlayMode,
    pub pitch_jitter: f32,
    pub gain_jitter: f32,
    pub max_concurrent_voices: usize,
    pub concurrency_rule: ConcurrencyRule,
    #[serde(skip)]
    cursor: usize,
    #[serde(skip)]
    last_idx: Option<usize>,
    #[serde(skip)]
    rng: u32,
}

impl SoundCue {
    pub fn new(name: impl Into<String>, patches: Vec<String>) -> Self {
        Self {
            name: name.into(),
            patch_names: patches,
            mode: CuePlayMode::ShuffleNoRepeat,
            pitch_jitter: 0.08,
            gain_jitter: 0.10,
            max_concurrent_voices: 4,
            concurrency_rule: ConcurrencyRule::StealOldest,
            cursor: 0,
            last_idx: None,
            rng: 0xA3C5_9E21,
        }
    }

    fn next_unit_rand(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.rng as f32) / (u32::MAX as f32)
    }

    /// Pick the next patch variation with randomized pitch & gain multipliers.
    pub fn select_next(&mut self) -> Option<SoundCueSelection> {
        let len = self.patch_names.len();
        if len == 0 {
            return None;
        }
        let idx = match self.mode {
            CuePlayMode::Sequential => {
                let i = self.cursor % len;
                self.cursor = self.cursor.wrapping_add(1);
                i
            }
            CuePlayMode::Random => (self.next_unit_rand() * len as f32) as usize % len,
            CuePlayMode::ShuffleNoRepeat => {
                if len == 1 {
                    0
                } else {
                    let mut i = (self.next_unit_rand() * len as f32) as usize % len;
                    if Some(i) == self.last_idx {
                        i = (i + 1) % len;
                    }
                    i
                }
            }
        };
        self.last_idx = Some(idx);

        let pj = (self.next_unit_rand() * 2.0 - 1.0) * self.pitch_jitter;
        let gj = (self.next_unit_rand() * 2.0 - 1.0) * self.gain_jitter;

        Some(SoundCueSelection {
            patch_name: self.patch_names[idx].clone(),
            pitch_mult: (1.0 + pj).clamp(0.5, 2.0),
            gain_mult: (1.0 + gj).clamp(0.2, 1.5),
        })
    }

    /// Built-in example SoundCues (Footsteps, Sci-Fi Weapons, Ambient Impacts).
    pub fn default_cues() -> Vec<Self> {
        vec![
            Self::new(
                "SC_Footsteps_AllSurfaces",
                vec![
                    "MS_Impact_Rock".into(),
                    "MS_Impact_Wood".into(),
                    "MS_Impact_Metal".into(),
                ],
            ),
            Self::new(
                "SC_Combat_SFX",
                vec![
                    "MS_SciFi_Laser".into(),
                    "MS_Explosion_Cinematic".into(),
                    "MS_Impact_Glass".into(),
                ],
            ),
        ]
    }
}
