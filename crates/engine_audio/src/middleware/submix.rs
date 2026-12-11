//! UE5-Style Submix Bus Rack:
//! Independent Gain, Mute, Solo, 3-Band EQ (`low_db`, `mid_db`, `high_db`),
//! Sidechain Ducking (e.g. Voice/SFX automatically ducks Music), and Master Soft-Limiter.

use crate::metasound::AudioBus;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BusEq {
    pub low_db: f32,
    pub mid_db: f32,
    pub high_db: f32,
}

impl Default for BusEq {
    fn default() -> Self {
        Self {
            low_db: 0.0,
            mid_db: 0.0,
            high_db: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmixBusState {
    pub gain: f32,
    pub muted: bool,
    pub solo: bool,
    pub eq: BusEq,
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub reverb_send: f32,
    #[serde(default)]
    pub delay_send: f32,
    #[serde(default = "default_one")]
    pub saturation: f32,
}

fn default_one() -> f32 {
    1.0
}

impl Default for SubmixBusState {
    fn default() -> Self {
        Self {
            gain: 1.0,
            muted: false,
            solo: false,
            eq: BusEq::default(),
            pan: 0.0,
            reverb_send: 0.12,
            delay_send: 0.0,
            saturation: 1.0,
        }
    }
}

/// Manages all 6 Submix Buses with Solo resolution, Sidechain Ducking & Master Soft-Limiting.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubmixBusRack {
    pub buses: HashMap<AudioBus, SubmixBusState>,
    /// When Voice or loud SFX play, duck Music by up to this ratio (0.0 = off, 0.5 = -6dB).
    pub music_duck_amount: f32,
    pub master_limiter_enabled: bool,
}

impl Default for SubmixBusRack {
    fn default() -> Self {
        let mut buses = HashMap::new();
        for b in AudioBus::ALL {
            buses.insert(b, SubmixBusState::default());
        }
        Self {
            buses,
            music_duck_amount: 0.35,
            master_limiter_enabled: true,
        }
    }
}

impl SubmixBusRack {
    pub fn get(&self, bus: AudioBus) -> SubmixBusState {
        self.buses.get(&bus).cloned().unwrap_or_default()
    }

    pub fn set_gain_mute(&mut self, bus: AudioBus, gain: f32, muted: bool) {
        if let Some(b) = self.buses.get_mut(&bus) {
            b.gain = gain.clamp(0.0, 2.0);
            b.muted = muted;
        }
    }

    pub fn set_solo(&mut self, bus: AudioBus, solo: bool) {
        if let Some(b) = self.buses.get_mut(&bus) {
            b.solo = solo;
        }
    }

    pub fn set_eq(&mut self, bus: AudioBus, eq: BusEq) {
        if let Some(b) = self.buses.get_mut(&bus) {
            b.eq = BusEq {
                low_db: eq.low_db.clamp(-12.0, 12.0),
                mid_db: eq.mid_db.clamp(-12.0, 12.0),
                high_db: eq.high_db.clamp(-12.0, 12.0),
            };
        }
    }

    pub fn set_sends(&mut self, bus: AudioBus, reverb_send: f32, delay_send: f32) {
        if let Some(b) = self.buses.get_mut(&bus) {
            b.reverb_send = reverb_send.clamp(0.0, 1.0);
            b.delay_send = delay_send.clamp(0.0, 1.0);
        }
    }

    pub fn set_pan_saturation(&mut self, bus: AudioBus, pan: f32, saturation: f32) {
        if let Some(b) = self.buses.get_mut(&bus) {
            b.pan = pan.clamp(-1.0, 1.0);
            b.saturation = saturation.clamp(1.0, 4.0);
        }
    }

    /// Compute effective linear gain for each bus, respecting Mute, Solo, and Voice->Music Sidechain Ducking.
    pub fn effective_bus_gain(&self, bus: AudioBus, voice_active: bool, snapshot_mult: f32) -> f32 {
        let any_solo = self
            .buses
            .iter()
            .any(|(&k, v)| k != AudioBus::Master && v.solo);
        let st = self.get(bus);
        if st.muted {
            return 0.0;
        }
        if any_solo && bus != AudioBus::Master && !st.solo {
            return 0.0;
        }
        let mut g = st.gain * snapshot_mult;
        if bus == AudioBus::Music && voice_active {
            g *= 1.0 - self.music_duck_amount.clamp(0.0, 0.85);
        }
        // Subtle tonal loudness compensation from 3-band EQ average
        let eq_avg_db = (st.eq.low_db + st.eq.mid_db + st.eq.high_db) / 3.0;
        g * 10.0_f32.powf(eq_avg_db / 40.0)
    }

    /// Transparent brickwall soft-limiter (`tanh` knee above 0.85) so mixes never clip harshly.
    pub fn limit_sample(&self, s: f32) -> f32 {
        if !self.master_limiter_enabled {
            return s.clamp(-1.0, 1.0);
        }
        let abs = s.abs();
        if abs <= 0.85 {
            s
        } else {
            let excess = abs - 0.85;
            s.signum() * (0.85 + 0.15 * (excess / 0.15).tanh())
        }
    }
}
