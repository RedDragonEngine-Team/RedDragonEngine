//! Built-in Procedural MetaSound Patch Presets (Impacts, Sci-Fi Laser, Cathedral Pad, Explosion, Horror Drone, UI Click).

use super::graph::MetaSoundPatch;
use super::nodes::{AudioBus, DspNodeKind, MetaSoundParam};
use engine_core::material::PhysicalSurfaceType;

impl MetaSoundPatch {
    /// Procedural surface impact / footstep MetaSound Patch.
    pub fn preset_surface_impact(surface: PhysicalSurfaceType) -> Self {
        let (freq, noise_g, decay, cutoff, rev_wet) = match surface {
            PhysicalSurfaceType::Metal | PhysicalSurfaceType::Iron => (720.0, 0.28, 0.32, 6800.0, 0.25),
            PhysicalSurfaceType::Copper => (560.0, 0.32, 0.27, 5400.0, 0.22),
            PhysicalSurfaceType::Wood => (205.0, 0.38, 0.14, 1900.0, 0.18),
            PhysicalSurfaceType::SoftPlastic => (310.0, 0.30, 0.12, 2700.0, 0.12),
            PhysicalSurfaceType::Cardboard => (150.0, 0.50, 0.13, 2200.0, 0.12),
            PhysicalSurfaceType::Glass => (1950.0, 0.45, 0.28, 9200.0, 0.35),
            PhysicalSurfaceType::Rock => (140.0, 0.58, 0.16, 1650.0, 0.22),
            PhysicalSurfaceType::Fluid => (310.0, 0.52, 0.26, 2200.0, 0.30),
            PhysicalSurfaceType::Dirt => (95.0, 0.65, 0.15, 950.0, 0.10),
            _ => (280.0, 0.32, 0.16, 2600.0, 0.15),
        };
        let mut p = Self::new(format!("MS_Impact_{:?}", surface), AudioBus::Sfx, decay + 0.18);
        p.description = format!("Procedural {:?} impact with pitch drop, noise burst, biquad filter & reverb.", surface);
        p.params.push(MetaSoundParam::new("Cutoff", cutoff, 200.0, 12000.0, "Hz"));
        let n_body = p.add_node("Body PitchEnv", [30.0, 40.0], DspNodeKind::PitchEnvelope { start_hz: freq * 1.4, end_hz: freq * 0.6, decay_s: decay * 0.6, gain: 0.6 });
        let n_noise = p.add_node("Transient Noise", [30.0, 175.0], DspNodeKind::WhiteNoise { gain: noise_g, seed: 42 });
        let n_mix = p.add_node("Impact Mixer", [260.0, 95.0], DspNodeKind::AudioMixer { gain_a: 0.8, gain_b: 0.7, gain_c: 0.0, gain_d: 0.0 });
        let n_adsr = p.add_node("ADSR Envelope", [470.0, 95.0], DspNodeKind::AdsrEnvelope { attack_s: 0.002, decay_s: decay, sustain: 0.0, release_s: 0.06 });
        let n_pcut = p.add_node("Param: Cutoff", [470.0, 240.0], DspNodeKind::ParamInput { param_name: "Cutoff".into() });
        let n_lpf = p.add_node("Biquad LowPass", [680.0, 95.0], DspNodeKind::BiquadLowPass { cutoff_hz: cutoff, q: 0.85 });
        let n_rev = p.add_node("Room Reverb", [890.0, 95.0], DspNodeKind::SchroederReverb { room_size: 0.45, damping: 0.5, wet: rev_wet });
        let n_out = p.add_node("Stereo Output", [1100.0, 95.0], DspNodeKind::AudioOutput { master_gain: 0.85 });
        p.connect(n_body, "out", n_mix, "in_a");
        p.connect(n_noise, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_lpf, "in");
        p.connect(n_pcut, "value", n_lpf, "cutoff");
        p.connect(n_lpf, "out", n_rev, "in");
        p.connect(n_rev, "out", n_out, "in");
        p
    }

    /// Sci-Fi Energy Laser / Blaster MetaSound Patch.
    pub fn preset_scifi_laser() -> Self {
        let mut p = Self::new("MS_SciFi_Laser", AudioBus::Sfx, 0.42);
        p.description = "FM + Pitch-drop sci-fi energy blaster with overdrive & stereo delay.".into();
        p.params.push(MetaSoundParam::new("Cutoff", 4200.0, 400.0, 12000.0, "Hz"));
        let n_sweep = p.add_node("Laser Sweep", [30.0, 40.0], DspNodeKind::PitchEnvelope { start_hz: 1650.0, end_hz: 140.0, decay_s: 0.14, gain: 0.7 });
        let n_fm = p.add_node("FM Plasma", [30.0, 180.0], DspNodeKind::FmSynth { carrier_hz: 440.0, mod_hz: 110.0, mod_index: 4.5, gain: 0.45 });
        let n_mix = p.add_node("Mixer", [250.0, 100.0], DspNodeKind::AudioMixer { gain_a: 0.85, gain_b: 0.55, gain_c: 0.0, gain_d: 0.0 });
        let n_adsr = p.add_node("ADSR", [450.0, 100.0], DspNodeKind::AdsrEnvelope { attack_s: 0.002, decay_s: 0.24, sustain: 0.05, release_s: 0.10 });
        let n_clip = p.add_node("Soft Clipper", [650.0, 100.0], DspNodeKind::SoftClipper { drive: 3.5, mix: 0.65 });
        let n_dly = p.add_node("Stereo Delay", [850.0, 100.0], DspNodeKind::StereoDelay { delay_l_ms: 48.0, delay_r_ms: 72.0, feedback: 0.35, wet: 0.28 });
        let n_out = p.add_node("Stereo Output", [1060.0, 100.0], DspNodeKind::AudioOutput { master_gain: 0.8 });
        p.connect(n_sweep, "out", n_mix, "in_a");
        p.connect(n_fm, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_clip, "in");
        p.connect(n_clip, "out", n_dly, "in");
        p.connect(n_dly, "out", n_out, "in");
        p
    }

    /// Lush SuperSaw Cathedral Ambient Pad MetaSound Patch.
    pub fn preset_ambient_pad() -> Self {
        let mut p = Self::new("MS_Ambient_Cathedral_Pad", AudioBus::Ambient, 2.6);
        p.description = "7-voice detuned SuperSaw + Chorus + lush Schroeder Cathedral Reverb.".into();
        p.spatial_3d = false;
        p.params.push(MetaSoundParam::new("Pitch", 110.0, 55.0, 440.0, "Hz"));
        p.params.push(MetaSoundParam::new("Cutoff", 1150.0, 200.0, 8000.0, "Hz"));
        let n_pitch = p.add_node("Param: Pitch", [20.0, 40.0], DspNodeKind::ParamInput { param_name: "Pitch".into() });
        let n_saw = p.add_node("SuperSaw Pad", [210.0, 40.0], DspNodeKind::SuperSaw { freq_hz: 110.0, detune_cents: 18.0, voices: 7, gain: 0.55 });
        let n_sub = p.add_node("Sub Sine", [210.0, 185.0], DspNodeKind::SineOsc { freq_hz: 55.0, gain: 0.35 });
        let n_mix = p.add_node("Pad Mixer", [430.0, 100.0], DspNodeKind::AudioMixer { gain_a: 0.75, gain_b: 0.6, gain_c: 0.0, gain_d: 0.0 });
        let n_cut = p.add_node("Param: Cutoff", [430.0, 240.0], DspNodeKind::ParamInput { param_name: "Cutoff".into() });
        let n_lpf = p.add_node("Warm LowPass", [630.0, 100.0], DspNodeKind::BiquadLowPass { cutoff_hz: 1150.0, q: 0.9 });
        let n_adsr = p.add_node("Slow Swell", [825.0, 100.0], DspNodeKind::AdsrEnvelope { attack_s: 0.65, decay_s: 0.4, sustain: 0.75, release_s: 0.85 });
        let n_cho = p.add_node("Stereo Chorus", [1020.0, 100.0], DspNodeKind::Chorus { rate_hz: 0.65, depth_ms: 4.5, wet: 0.45 });
        let n_rev = p.add_node("Cathedral Reverb", [1215.0, 100.0], DspNodeKind::SchroederReverb { room_size: 0.88, damping: 0.32, wet: 0.55 });
        let n_out = p.add_node("Stereo Output", [1410.0, 100.0], DspNodeKind::AudioOutput { master_gain: 0.8 });
        p.connect(n_pitch, "value", n_saw, "freq");
        p.connect(n_saw, "out", n_mix, "in_a");
        p.connect(n_sub, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_lpf, "in");
        p.connect(n_cut, "value", n_lpf, "cutoff");
        p.connect(n_lpf, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_cho, "in");
        p.connect(n_cho, "out", n_rev, "in");
        p.connect(n_rev, "out", n_out, "in");
        p
    }

    /// Cinematic Explosion (Sub Boom + Pink Noise + Overdrive + Compressor + Hall Reverb).
    pub fn preset_explosion() -> Self {
        let mut p = Self::new("MS_Explosion_Cinematic", AudioBus::Sfx, 1.35);
        p.description = "Layered sub-bass pitch drop + pink noise roar + saturation + compressor + hall reverb.".into();
        let n_sub = p.add_node("Sub Boom", [30.0, 40.0], DspNodeKind::PitchEnvelope { start_hz: 115.0, end_hz: 28.0, decay_s: 0.35, gain: 0.9 });
        let n_roar = p.add_node("Pink Roar", [30.0, 180.0], DspNodeKind::PinkNoise { gain: 0.95, seed: 99 });
        let n_mix = p.add_node("Explosion Mix", [250.0, 100.0], DspNodeKind::AudioMixer { gain_a: 0.9, gain_b: 0.85, gain_c: 0.0, gain_d: 0.0 });
        let n_lpf = p.add_node("Rumble Filter", [450.0, 100.0], DspNodeKind::BiquadLowPass { cutoff_hz: 780.0, q: 0.75 });
        let n_adsr = p.add_node("Blast ADSR", [650.0, 100.0], DspNodeKind::AdsrEnvelope { attack_s: 0.005, decay_s: 0.95, sustain: 0.0, release_s: 0.25 });
        let n_sat = p.add_node("Tape Drive", [850.0, 100.0], DspNodeKind::SoftClipper { drive: 4.0, mix: 0.6 });
        let n_cmp = p.add_node("Master Comp", [1050.0, 100.0], DspNodeKind::Compressor { threshold_db: -10.0, ratio: 4.0, makeup_db: 3.0 });
        let n_rev = p.add_node("Canyon Reverb", [1250.0, 100.0], DspNodeKind::SchroederReverb { room_size: 0.78, damping: 0.45, wet: 0.38 });
        let n_out = p.add_node("Stereo Output", [1450.0, 100.0], DspNodeKind::AudioOutput { master_gain: 0.88 });
        p.connect(n_sub, "out", n_mix, "in_a");
        p.connect(n_roar, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_lpf, "in");
        p.connect(n_lpf, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_sat, "in");
        p.connect(n_sat, "out", n_cmp, "in");
        p.connect(n_cmp, "out", n_rev, "in");
        p.connect(n_rev, "out", n_out, "in");
        p
    }

    /// Survival Horror Eerie Drone (FM + RingMod + Deep Reverb).
    pub fn preset_horror_drone() -> Self {
        let mut p = Self::new("MS_Horror_Drone", AudioBus::Ambient, 2.2);
        p.description = "Eerie dark FM drone with ring modulation & cavernous reverb.".into();
        p.spatial_3d = false;
        let n_fm = p.add_node("Dark FM", [30.0, 60.0], DspNodeKind::FmSynth { carrier_hz: 62.0, mod_hz: 19.5, mod_index: 2.8, gain: 0.55 });
        let n_rm = p.add_node("Ring Mod", [250.0, 60.0], DspNodeKind::RingModulator { freq_hz: 7.5, mix: 0.4 });
        let n_lpf = p.add_node("Dark LPF", [460.0, 60.0], DspNodeKind::BiquadLowPass { cutoff_hz: 480.0, q: 1.4 });
        let n_adsr = p.add_node("Swell ADSR", [670.0, 60.0], DspNodeKind::AdsrEnvelope { attack_s: 0.45, decay_s: 0.3, sustain: 0.8, release_s: 0.6 });
        let n_rev = p.add_node("Cavern Reverb", [880.0, 60.0], DspNodeKind::SchroederReverb { room_size: 0.92, damping: 0.25, wet: 0.6 });
        let n_out = p.add_node("Stereo Output", [1090.0, 60.0], DspNodeKind::AudioOutput { master_gain: 0.78 });
        p.connect(n_fm, "out", n_rm, "in");
        p.connect(n_rm, "out", n_lpf, "in");
        p.connect(n_lpf, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_rev, "in");
        p.connect(n_rev, "out", n_out, "in");
        p
    }

    /// Crisp UI Click / Confirm MetaSound Patch.
    pub fn preset_ui_click() -> Self {
        let mut p = Self::new("MS_UI_Click", AudioBus::Ui, 0.12);
        p.description = "Crisp tactile UI confirmation click.".into();
        p.spatial_3d = false;
        let n_osc = p.add_node("Click Ping", [40.0, 60.0], DspNodeKind::TriangleOsc { freq_hz: 1280.0, gain: 0.75 });
        let n_adsr = p.add_node("Snappy ADSR", [260.0, 60.0], DspNodeKind::AdsrEnvelope { attack_s: 0.001, decay_s: 0.045, sustain: 0.0, release_s: 0.02 });
        let n_hpf = p.add_node("HighPass", [480.0, 60.0], DspNodeKind::BiquadHighPass { cutoff_hz: 520.0, q: 0.707 });
        let n_out = p.add_node("Stereo Output", [700.0, 60.0], DspNodeKind::AudioOutput { master_gain: 0.7 });
        p.connect(n_osc, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_hpf, "in");
        p.connect(n_hpf, "out", n_out, "in");
        p
    }

    /// Returns the full default library of ready-to-use MetaSound Patches.
    pub fn default_library() -> Vec<Self> {
        vec![
            Self::preset_surface_impact(PhysicalSurfaceType::Rock),
            Self::preset_surface_impact(PhysicalSurfaceType::Metal),
            Self::preset_surface_impact(PhysicalSurfaceType::Wood),
            Self::preset_surface_impact(PhysicalSurfaceType::Glass),
            Self::preset_scifi_laser(),
            Self::preset_ambient_pad(),
            Self::preset_explosion(),
            Self::preset_horror_drone(),
            Self::preset_ui_click(),
        ]
    }
}
