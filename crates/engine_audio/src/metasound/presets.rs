//! Built-in Procedural MetaSound Patch Presets (Impacts, Sci-Fi Laser, Cathedral Pad, Explosion, Horror Drone, UI Click).

use super::graph::MetaSoundPatch;
use super::nodes::{AudioBus, DspNodeKind, MetaSoundParam};
use engine_core::material::PhysicalSurfaceType;

impl MetaSoundPatch {
    /// Procedural surface impact / footstep MetaSound Patch.
    pub fn preset_surface_impact(surface: PhysicalSurfaceType) -> Self {
        let (freq, noise_g, decay, cutoff, rev_wet) = match surface {
            PhysicalSurfaceType::Metal | PhysicalSurfaceType::Iron => {
                (720.0, 0.28, 0.32, 6800.0, 0.25)
            }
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
        let mut p = Self::new(
            format!("MS_Impact_{:?}", surface),
            AudioBus::Sfx,
            decay + 0.18,
        );
        p.description = format!(
            "Procedural {:?} impact with pitch drop, noise burst, biquad filter & reverb.",
            surface
        );
        p.params
            .push(MetaSoundParam::new("Cutoff", cutoff, 200.0, 12000.0, "Hz"));
        let n_body = p.add_node(
            "Body PitchEnv",
            [30.0, 40.0],
            DspNodeKind::PitchEnvelope {
                start_hz: freq * 1.4,
                end_hz: freq * 0.6,
                decay_s: decay * 0.6,
                gain: 0.6,
            },
        );
        let n_noise = p.add_node(
            "Transient Noise",
            [30.0, 175.0],
            DspNodeKind::WhiteNoise {
                gain: noise_g,
                seed: 42,
            },
        );
        let n_mix = p.add_node(
            "Impact Mixer",
            [260.0, 95.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.8,
                gain_b: 0.7,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_adsr = p.add_node(
            "ADSR Envelope",
            [470.0, 95.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.002,
                decay_s: decay,
                sustain: 0.0,
                release_s: 0.06,
            },
        );
        let n_pcut = p.add_node(
            "Param: Cutoff",
            [470.0, 240.0],
            DspNodeKind::ParamInput {
                param_name: "Cutoff".into(),
            },
        );
        let n_lpf = p.add_node(
            "Biquad LowPass",
            [680.0, 95.0],
            DspNodeKind::BiquadLowPass {
                cutoff_hz: cutoff,
                q: 0.85,
            },
        );
        let n_rev = p.add_node(
            "Room Reverb",
            [890.0, 95.0],
            DspNodeKind::SchroederReverb {
                room_size: 0.45,
                damping: 0.5,
                wet: rev_wet,
            },
        );
        let n_out = p.add_node(
            "Stereo Output",
            [1100.0, 95.0],
            DspNodeKind::AudioOutput { master_gain: 0.85 },
        );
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
        p.description =
            "FM + Pitch-drop sci-fi energy blaster with overdrive & stereo delay.".into();
        p.params
            .push(MetaSoundParam::new("Cutoff", 4200.0, 400.0, 12000.0, "Hz"));
        let n_sweep = p.add_node(
            "Laser Sweep",
            [30.0, 40.0],
            DspNodeKind::PitchEnvelope {
                start_hz: 1650.0,
                end_hz: 140.0,
                decay_s: 0.14,
                gain: 0.7,
            },
        );
        let n_fm = p.add_node(
            "FM Plasma",
            [30.0, 180.0],
            DspNodeKind::FmSynth {
                carrier_hz: 440.0,
                mod_hz: 110.0,
                mod_index: 4.5,
                gain: 0.45,
            },
        );
        let n_mix = p.add_node(
            "Mixer",
            [250.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.85,
                gain_b: 0.55,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_adsr = p.add_node(
            "ADSR",
            [450.0, 100.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.002,
                decay_s: 0.24,
                sustain: 0.05,
                release_s: 0.10,
            },
        );
        let n_clip = p.add_node(
            "Soft Clipper",
            [650.0, 100.0],
            DspNodeKind::SoftClipper {
                drive: 3.5,
                mix: 0.65,
            },
        );
        let n_dly = p.add_node(
            "Stereo Delay",
            [850.0, 100.0],
            DspNodeKind::StereoDelay {
                delay_l_ms: 48.0,
                delay_r_ms: 72.0,
                feedback: 0.35,
                wet: 0.28,
            },
        );
        let n_out = p.add_node(
            "Stereo Output",
            [1060.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.8 },
        );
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
        p.description =
            "7-voice detuned SuperSaw + Chorus + lush Schroeder Cathedral Reverb.".into();
        p.spatial_3d = false;
        p.params
            .push(MetaSoundParam::new("Pitch", 110.0, 55.0, 440.0, "Hz"));
        p.params
            .push(MetaSoundParam::new("Cutoff", 1150.0, 200.0, 8000.0, "Hz"));
        let n_pitch = p.add_node(
            "Param: Pitch",
            [20.0, 40.0],
            DspNodeKind::ParamInput {
                param_name: "Pitch".into(),
            },
        );
        let n_saw = p.add_node(
            "SuperSaw Pad",
            [210.0, 40.0],
            DspNodeKind::SuperSaw {
                freq_hz: 110.0,
                detune_cents: 18.0,
                voices: 7,
                gain: 0.55,
            },
        );
        let n_sub = p.add_node(
            "Sub Sine",
            [210.0, 185.0],
            DspNodeKind::SineOsc {
                freq_hz: 55.0,
                gain: 0.35,
            },
        );
        let n_mix = p.add_node(
            "Pad Mixer",
            [430.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.75,
                gain_b: 0.6,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_cut = p.add_node(
            "Param: Cutoff",
            [430.0, 240.0],
            DspNodeKind::ParamInput {
                param_name: "Cutoff".into(),
            },
        );
        let n_lpf = p.add_node(
            "Warm LowPass",
            [630.0, 100.0],
            DspNodeKind::BiquadLowPass {
                cutoff_hz: 1150.0,
                q: 0.9,
            },
        );
        let n_adsr = p.add_node(
            "Slow Swell",
            [825.0, 100.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.65,
                decay_s: 0.4,
                sustain: 0.75,
                release_s: 0.85,
            },
        );
        let n_cho = p.add_node(
            "Stereo Chorus",
            [1020.0, 100.0],
            DspNodeKind::Chorus {
                rate_hz: 0.65,
                depth_ms: 4.5,
                wet: 0.45,
            },
        );
        let n_rev = p.add_node(
            "Cathedral Reverb",
            [1215.0, 100.0],
            DspNodeKind::SchroederReverb {
                room_size: 0.88,
                damping: 0.32,
                wet: 0.55,
            },
        );
        let n_out = p.add_node(
            "Stereo Output",
            [1410.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.8 },
        );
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
        let n_sub = p.add_node(
            "Sub Boom",
            [30.0, 40.0],
            DspNodeKind::PitchEnvelope {
                start_hz: 115.0,
                end_hz: 28.0,
                decay_s: 0.35,
                gain: 0.9,
            },
        );
        let n_roar = p.add_node(
            "Pink Roar",
            [30.0, 180.0],
            DspNodeKind::PinkNoise {
                gain: 0.95,
                seed: 99,
            },
        );
        let n_mix = p.add_node(
            "Explosion Mix",
            [250.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.9,
                gain_b: 0.85,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_lpf = p.add_node(
            "Rumble Filter",
            [450.0, 100.0],
            DspNodeKind::BiquadLowPass {
                cutoff_hz: 780.0,
                q: 0.75,
            },
        );
        let n_adsr = p.add_node(
            "Blast ADSR",
            [650.0, 100.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.005,
                decay_s: 0.95,
                sustain: 0.0,
                release_s: 0.25,
            },
        );
        let n_sat = p.add_node(
            "Tape Drive",
            [850.0, 100.0],
            DspNodeKind::SoftClipper {
                drive: 4.0,
                mix: 0.6,
            },
        );
        let n_cmp = p.add_node(
            "Master Comp",
            [1050.0, 100.0],
            DspNodeKind::Compressor {
                threshold_db: -10.0,
                ratio: 4.0,
                makeup_db: 3.0,
            },
        );
        let n_rev = p.add_node(
            "Canyon Reverb",
            [1250.0, 100.0],
            DspNodeKind::SchroederReverb {
                room_size: 0.78,
                damping: 0.45,
                wet: 0.38,
            },
        );
        let n_out = p.add_node(
            "Stereo Output",
            [1450.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.88 },
        );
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
        let n_fm = p.add_node(
            "Dark FM",
            [30.0, 60.0],
            DspNodeKind::FmSynth {
                carrier_hz: 62.0,
                mod_hz: 19.5,
                mod_index: 2.8,
                gain: 0.55,
            },
        );
        let n_rm = p.add_node(
            "Ring Mod",
            [250.0, 60.0],
            DspNodeKind::RingModulator {
                freq_hz: 7.5,
                mix: 0.4,
            },
        );
        let n_lpf = p.add_node(
            "Dark LPF",
            [460.0, 60.0],
            DspNodeKind::BiquadLowPass {
                cutoff_hz: 480.0,
                q: 1.4,
            },
        );
        let n_adsr = p.add_node(
            "Swell ADSR",
            [670.0, 60.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.45,
                decay_s: 0.3,
                sustain: 0.8,
                release_s: 0.6,
            },
        );
        let n_rev = p.add_node(
            "Cavern Reverb",
            [880.0, 60.0],
            DspNodeKind::SchroederReverb {
                room_size: 0.92,
                damping: 0.25,
                wet: 0.6,
            },
        );
        let n_out = p.add_node(
            "Stereo Output",
            [1090.0, 60.0],
            DspNodeKind::AudioOutput { master_gain: 0.78 },
        );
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
        let n_osc = p.add_node(
            "Click Ping",
            [40.0, 60.0],
            DspNodeKind::TriangleOsc {
                freq_hz: 1280.0,
                gain: 0.75,
            },
        );
        let n_adsr = p.add_node(
            "Snappy ADSR",
            [260.0, 60.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.001,
                decay_s: 0.045,
                sustain: 0.0,
                release_s: 0.02,
            },
        );
        let n_hpf = p.add_node(
            "HighPass",
            [480.0, 60.0],
            DspNodeKind::BiquadHighPass {
                cutoff_hz: 520.0,
                q: 0.707,
            },
        );
        let n_out = p.add_node(
            "Stereo Output",
            [700.0, 60.0],
            DspNodeKind::AudioOutput { master_gain: 0.7 },
        );
        p.connect(n_osc, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_hpf, "in");
        p.connect(n_hpf, "out", n_out, "in");
        p
    }

    /// Gothic Cathedral Bell (AdditiveBell + PingPongDelay + Reverb + StereoWidener + Limiter).
    pub fn preset_gothic_bell() -> Self {
        let mut p = Self::new("MS_Gothic_Cathedral_Bell", AudioBus::Ambient, 3.2);
        p.description = "Inharmonic additive gothic church bell with ping-pong delay, wide stereo field & brickwall limiter.".into();
        p.params
            .push(MetaSoundParam::new("Fundamental", 196.0, 65.0, 660.0, "Hz"));
        let n_p = p.add_node(
            "Param: Fundamental",
            [20.0, 60.0],
            DspNodeKind::ParamInput {
                param_name: "Fundamental".into(),
            },
        );
        let n_bell = p.add_node(
            "Additive Bell",
            [230.0, 60.0],
            DspNodeKind::AdditiveBell {
                fundamental_hz: 196.0,
                inharmonicity: 0.42,
                decay_s: 2.2,
                gain: 0.85,
            },
        );
        let n_pp = p.add_node(
            "Ping-Pong Delay",
            [460.0, 60.0],
            DspNodeKind::PingPongDelay {
                delay_ms: 210.0,
                feedback: 0.35,
                wet: 0.25,
            },
        );
        let n_rev = p.add_node(
            "Cathedral Reverb",
            [690.0, 60.0],
            DspNodeKind::SchroederReverb {
                room_size: 0.9,
                damping: 0.28,
                wet: 0.52,
            },
        );
        let n_wide = p.add_node(
            "Stereo Widener",
            [920.0, 60.0],
            DspNodeKind::StereoWidener { width: 1.45 },
        );
        let n_lim = p.add_node(
            "Master Limiter",
            [1140.0, 60.0],
            DspNodeKind::Limiter {
                ceiling_db: -0.5,
                release_ms: 80.0,
            },
        );
        let n_out = p.add_node(
            "Stereo Output",
            [1360.0, 60.0],
            DspNodeKind::AudioOutput { master_gain: 0.88 },
        );
        p.connect(n_p, "value", n_bell, "freq");
        p.connect(n_bell, "out", n_pp, "in");
        p.connect(n_pp, "out", n_rev, "in");
        p.connect(n_rev, "out", n_wide, "in");
        p.connect(n_wide, "out", n_lim, "in");
        p.connect(n_lim, "out", n_out, "in");
        p
    }

    /// Physical-Modeling Plucked String (MIDI -> Karplus-Strong -> Parametric EQ -> Chorus -> Reverb).
    pub fn preset_plucked_string() -> Self {
        let mut p = Self::new("MS_Plucked_Lute_String", AudioBus::Music, 2.0);
        p.description = "Karplus-Strong physical string pluck driven by MIDI Note, shaped with Parametric EQ & Chorus.".into();
        p.params
            .push(MetaSoundParam::new("MIDI Note", 57.0, 36.0, 84.0, "st"));
        let n_midi_p = p.add_node(
            "Param: MIDI Note",
            [20.0, 60.0],
            DspNodeKind::ParamInput {
                param_name: "MIDI Note".into(),
            },
        );
        let n_m2f = p.add_node(
            "MIDI To Freq",
            [220.0, 60.0],
            DspNodeKind::MidiToFreq { midi_note: 57.0 },
        );
        let n_ks = p.add_node(
            "Karplus-Strong",
            [430.0, 60.0],
            DspNodeKind::KarplusStrong {
                freq_hz: 220.0,
                decay: 0.994,
                damping: 0.35,
                gain: 0.85,
            },
        );
        let n_eq = p.add_node(
            "Body EQ Band",
            [650.0, 60.0],
            DspNodeKind::ParametricEqBand {
                freq_hz: 680.0,
                q: 1.2,
                gain_db: 4.5,
            },
        );
        let n_cho = p.add_node(
            "Stereo Chorus",
            [870.0, 60.0],
            DspNodeKind::Chorus {
                rate_hz: 0.8,
                depth_ms: 3.0,
                wet: 0.32,
            },
        );
        let n_rev = p.add_node(
            "Chamber Reverb",
            [1090.0, 60.0],
            DspNodeKind::SchroederReverb {
                room_size: 0.62,
                damping: 0.42,
                wet: 0.35,
            },
        );
        let n_out = p.add_node(
            "Stereo Output",
            [1310.0, 60.0],
            DspNodeKind::AudioOutput { master_gain: 0.85 },
        );
        p.connect(n_midi_p, "value", n_m2f, "note");
        p.connect(n_m2f, "value", n_ks, "freq");
        p.connect(n_ks, "out", n_eq, "in");
        p.connect(n_eq, "out", n_cho, "in");
        p.connect(n_cho, "out", n_rev, "in");
        p.connect(n_rev, "out", n_out, "in");
        p
    }

    /// Analog Sub-Bass Synth (SubOsc + Saw + LFO-swept 4-Pole Moog Ladder Filter + WaveFolder + Limiter).
    pub fn preset_analog_sub_bass() -> Self {
        let mut p = Self::new("MS_Analog_Sub_Bass", AudioBus::Music, 1.8);
        p.description = "Layered SubOscillator + Saw through LFO-modulated 4-pole Ladder LowPass, WaveFolder & Limiter.".into();
        p.spatial_3d = false;
        let n_sub = p.add_node(
            "Sub Oscillator",
            [20.0, 40.0],
            DspNodeKind::SubOscillator {
                freq_hz: 110.0,
                octave_down: 1,
                gain: 0.72,
            },
        );
        let n_saw = p.add_node(
            "Saw Lead",
            [20.0, 180.0],
            DspNodeKind::SawOsc {
                freq_hz: 110.0,
                gain: 0.42,
            },
        );
        let n_mix = p.add_node(
            "Osc Mixer",
            [240.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.85,
                gain_b: 0.65,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_lfo = p.add_node(
            "Filter LFO",
            [240.0, 260.0],
            DspNodeKind::Lfo {
                rate_hz: 1.5,
                depth: 520.0,
                center: 760.0,
            },
        );
        let n_lad = p.add_node(
            "4-Pole Ladder LP",
            [470.0, 100.0],
            DspNodeKind::LadderLowPass {
                cutoff_hz: 760.0,
                resonance: 1.8,
                drive: 2.2,
            },
        );
        let n_fold = p.add_node(
            "WaveFolder",
            [690.0, 100.0],
            DspNodeKind::WaveFolder {
                drive: 2.4,
                symmetry: 0.1,
                mix: 0.35,
            },
        );
        let n_adsr = p.add_node(
            "Bass ADSR",
            [910.0, 100.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.02,
                decay_s: 0.45,
                sustain: 0.65,
                release_s: 0.35,
            },
        );
        let n_lim = p.add_node(
            "Master Limiter",
            [1130.0, 100.0],
            DspNodeKind::Limiter {
                ceiling_db: -0.5,
                release_ms: 60.0,
            },
        );
        let n_out = p.add_node(
            "Stereo Output",
            [1350.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.88 },
        );
        p.connect(n_sub, "out", n_mix, "in_a");
        p.connect(n_saw, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_lad, "in");
        p.connect(n_lfo, "value", n_lad, "cutoff");
        p.connect(n_lad, "out", n_fold, "in");
        p.connect(n_fold, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_lim, "in");
        p.connect(n_lim, "out", n_out, "in");
        p
    }

    pub fn preset_footstep(surface: PhysicalSurfaceType) -> Self {
        let (name, freq, dur) = match surface {
            PhysicalSurfaceType::Wood => ("MS_Footstep_Wood", 145.0, 0.14),
            PhysicalSurfaceType::Metal => ("MS_Footstep_Metal", 420.0, 0.18),
            PhysicalSurfaceType::Water => ("MS_Footstep_Water", 520.0, 0.24),
            PhysicalSurfaceType::Grass | PhysicalSurfaceType::Mud => {
                ("MS_Footstep_Grass", 210.0, 0.16)
            }
            _ => ("MS_Footstep_Concrete", 180.0, 0.12),
        };
        let mut p = Self::new(name, AudioBus::Foley, dur);
        let n_noise = p.add_node(
            "Step Texture",
            [20.0, 40.0],
            DspNodeKind::PinkNoise {
                gain: 0.72,
                seed: 401,
            },
        );
        let n_thud = p.add_node(
            "Heel Thud",
            [20.0, 180.0],
            DspNodeKind::PitchEnvelope {
                start_hz: freq,
                end_hz: freq * 0.35,
                decay_s: 0.06,
                gain: 0.55,
            },
        );
        let n_mix = p.add_node(
            "Mix",
            [240.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.65,
                gain_b: 0.75,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_bp = p.add_node(
            "Surface Filter",
            [450.0, 100.0],
            DspNodeKind::BiquadBandPass {
                center_hz: freq * 2.4,
                q: 1.3,
            },
        );
        let n_adsr = p.add_node(
            "Step Env",
            [660.0, 100.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.004,
                decay_s: dur * 0.75,
                sustain: 0.05,
                release_s: 0.03,
            },
        );
        let n_out = p.add_node(
            "Output",
            [880.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.85 },
        );
        p.connect(n_noise, "out", n_mix, "in_a");
        p.connect(n_thud, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_bp, "in");
        p.connect(n_bp, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_out, "in");
        p
    }

    pub fn preset_glass_shatter() -> Self {
        let mut p = Self::new("MS_Glass_Shatter", AudioBus::Sfx, 0.75);
        let n_noise = p.add_node(
            "Shard Burst",
            [20.0, 40.0],
            DspNodeKind::WhiteNoise {
                gain: 0.85,
                seed: 912,
            },
        );
        let n_bell = p.add_node(
            "Glass Ring",
            [20.0, 180.0],
            DspNodeKind::AdditiveBell {
                fundamental_hz: 2450.0,
                inharmonicity: 0.42,
                decay_s: 0.45,
                gain: 0.65,
            },
        );
        let n_mix = p.add_node(
            "Mix",
            [240.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.75,
                gain_b: 0.80,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_hp = p.add_node(
            "HighPass",
            [460.0, 100.0],
            DspNodeKind::BiquadHighPass {
                cutoff_hz: 1200.0,
                q: 0.8,
            },
        );
        let n_adsr = p.add_node(
            "Shatter Env",
            [680.0, 100.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.002,
                decay_s: 0.55,
                sustain: 0.05,
                release_s: 0.15,
            },
        );
        let n_out = p.add_node(
            "Output",
            [900.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.9 },
        );
        p.connect(n_noise, "out", n_mix, "in_a");
        p.connect(n_bell, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_hp, "in");
        p.connect(n_hp, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_out, "in");
        p
    }

    pub fn preset_door_creak() -> Self {
        let mut p = Self::new("MS_Door_Creak", AudioBus::Sfx, 0.65);
        let n_fm = p.add_node(
            "Wood Creak",
            [20.0, 80.0],
            DspNodeKind::FmSynth {
                carrier_hz: 195.0,
                mod_hz: 38.0,
                mod_index: 4.5,
                gain: 0.68,
            },
        );
        let n_bp = p.add_node(
            "Resonance",
            [250.0, 80.0],
            DspNodeKind::BiquadBandPass {
                center_hz: 420.0,
                q: 2.8,
            },
        );
        let n_adsr = p.add_node(
            "Door Env",
            [470.0, 80.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.05,
                decay_s: 0.4,
                sustain: 0.25,
                release_s: 0.15,
            },
        );
        let n_out = p.add_node(
            "Output",
            [700.0, 80.0],
            DspNodeKind::AudioOutput { master_gain: 0.82 },
        );
        p.connect(n_fm, "out", n_bp, "in");
        p.connect(n_bp, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_out, "in");
        p
    }

    pub fn preset_wind_loop() -> Self {
        let mut p = Self::new("MS_Wind_Gust", AudioBus::Ambient, 2.2);
        let n_pn = p.add_node(
            "Wind PinkNoise",
            [20.0, 80.0],
            DspNodeKind::PinkNoise {
                gain: 0.65,
                seed: 303,
            },
        );
        let n_lfo = p.add_node(
            "Gust LFO",
            [20.0, 220.0],
            DspNodeKind::Lfo {
                rate_hz: 0.45,
                depth: 380.0,
                center: 540.0,
            },
        );
        let n_bp = p.add_node(
            "Wind Filter",
            [260.0, 80.0],
            DspNodeKind::BiquadBandPass {
                center_hz: 540.0,
                q: 2.2,
            },
        );
        let n_rev = p.add_node(
            "Air Space",
            [480.0, 80.0],
            DspNodeKind::SchroederReverb {
                room_size: 0.8,
                damping: 0.5,
                wet: 0.3,
            },
        );
        let n_out = p.add_node(
            "Output",
            [700.0, 80.0],
            DspNodeKind::AudioOutput { master_gain: 0.78 },
        );
        p.connect(n_pn, "out", n_bp, "in");
        p.connect(n_lfo, "value", n_bp, "cutoff");
        p.connect(n_bp, "out", n_rev, "in");
        p.connect(n_rev, "out", n_out, "in");
        p
    }

    pub fn preset_rain_loop() -> Self {
        let mut p = Self::new("MS_Rain_Loop", AudioBus::Ambient, 2.0);
        let n_wn = p.add_node(
            "Rain Drops",
            [20.0, 80.0],
            DspNodeKind::WhiteNoise {
                gain: 0.48,
                seed: 505,
            },
        );
        let n_hp = p.add_node(
            "Rain Air",
            [250.0, 80.0],
            DspNodeKind::BiquadHighPass {
                cutoff_hz: 950.0,
                q: 0.7,
            },
        );
        let n_lp = p.add_node(
            "Soft Roll",
            [470.0, 80.0],
            DspNodeKind::BiquadLowPass {
                cutoff_hz: 6800.0,
                q: 0.7,
            },
        );
        let n_out = p.add_node(
            "Output",
            [700.0, 80.0],
            DspNodeKind::AudioOutput { master_gain: 0.72 },
        );
        p.connect(n_wn, "out", n_hp, "in");
        p.connect(n_hp, "out", n_lp, "in");
        p.connect(n_lp, "out", n_out, "in");
        p
    }

    pub fn preset_thunder_clap() -> Self {
        let mut p = Self::new("MS_Thunder_Clap", AudioBus::Ambient, 2.4);
        let n_bn = p.add_node(
            "Rumble",
            [20.0, 80.0],
            DspNodeKind::BrownNoise {
                gain: 0.95,
                seed: 707,
            },
        );
        let n_lp = p.add_node(
            "Low Rumble",
            [240.0, 80.0],
            DspNodeKind::BiquadLowPass {
                cutoff_hz: 240.0,
                q: 0.9,
            },
        );
        let n_adsr = p.add_node(
            "Thunder Env",
            [460.0, 80.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.04,
                decay_s: 1.6,
                sustain: 0.18,
                release_s: 0.65,
            },
        );
        let n_rev = p.add_node(
            "Sky Reverb",
            [680.0, 80.0],
            DspNodeKind::SchroederReverb {
                room_size: 0.95,
                damping: 0.45,
                wet: 0.48,
            },
        );
        let n_out = p.add_node(
            "Output",
            [900.0, 80.0],
            DspNodeKind::AudioOutput { master_gain: 0.92 },
        );
        p.connect(n_bn, "out", n_lp, "in");
        p.connect(n_lp, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_rev, "in");
        p.connect(n_rev, "out", n_out, "in");
        p
    }

    pub fn preset_ocean_waves() -> Self {
        let mut p = Self::new("MS_Ocean_Waves", AudioBus::Ambient, 2.5);
        let n_pn = p.add_node(
            "Surf Noise",
            [20.0, 80.0],
            DspNodeKind::PinkNoise {
                gain: 0.72,
                seed: 808,
            },
        );
        let n_lfo = p.add_node(
            "Wave Swell",
            [20.0, 220.0],
            DspNodeKind::Lfo {
                rate_hz: 0.22,
                depth: 620.0,
                center: 780.0,
            },
        );
        let n_lp = p.add_node(
            "Wave Filter",
            [260.0, 80.0],
            DspNodeKind::BiquadLowPass {
                cutoff_hz: 780.0,
                q: 0.8,
            },
        );
        let n_out = p.add_node(
            "Output",
            [480.0, 80.0],
            DspNodeKind::AudioOutput { master_gain: 0.75 },
        );
        p.connect(n_pn, "out", n_lp, "in");
        p.connect(n_lfo, "value", n_lp, "cutoff");
        p.connect(n_lp, "out", n_out, "in");
        p
    }

    pub fn preset_fire_crackle() -> Self {
        let mut p = Self::new("MS_Fire_Crackle", AudioBus::Ambient, 1.8);
        let n_bn = p.add_node(
            "Flame Roar",
            [20.0, 40.0],
            DspNodeKind::BrownNoise {
                gain: 0.52,
                seed: 901,
            },
        );
        let n_wn = p.add_node(
            "Sparks",
            [20.0, 180.0],
            DspNodeKind::WhiteNoise {
                gain: 0.45,
                seed: 902,
            },
        );
        let n_hp = p.add_node(
            "Crack HP",
            [220.0, 180.0],
            DspNodeKind::BiquadHighPass {
                cutoff_hz: 2400.0,
                q: 1.5,
            },
        );
        let n_mix = p.add_node(
            "Mix",
            [440.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.7,
                gain_b: 0.55,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_out = p.add_node(
            "Output",
            [660.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.8 },
        );
        p.connect(n_wn, "out", n_hp, "in");
        p.connect(n_bn, "out", n_mix, "in_a");
        p.connect(n_hp, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_out, "in");
        p
    }

    pub fn preset_combat_strike(heavy: bool) -> Self {
        let (name, start_hz, end_hz, dur) = if heavy {
            ("MS_Combat_Kick", 240.0, 42.0, 0.28)
        } else {
            ("MS_Combat_Punch", 320.0, 68.0, 0.18)
        };
        let mut p = Self::new(name, AudioBus::Sfx, dur);
        let n_thump = p.add_node(
            "Body Impact",
            [20.0, 40.0],
            DspNodeKind::PitchEnvelope {
                start_hz,
                end_hz,
                decay_s: 0.09,
                gain: 0.88,
            },
        );
        let n_snap = p.add_node(
            "Air Snap",
            [20.0, 180.0],
            DspNodeKind::WhiteNoise {
                gain: 0.58,
                seed: 111,
            },
        );
        let n_mix = p.add_node(
            "Mix",
            [240.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.9,
                gain_b: 0.5,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_sat = p.add_node(
            "Punch Drive",
            [450.0, 100.0],
            DspNodeKind::SoftClipper {
                drive: 2.2,
                mix: 0.65,
            },
        );
        let n_adsr = p.add_node(
            "Impact Env",
            [660.0, 100.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.002,
                decay_s: dur * 0.75,
                sustain: 0.05,
                release_s: 0.04,
            },
        );
        let n_out = p.add_node(
            "Output",
            [880.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.92 },
        );
        p.connect(n_thump, "out", n_mix, "in_a");
        p.connect(n_snap, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_sat, "in");
        p.connect(n_sat, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_out, "in");
        p
    }

    pub fn preset_energy_blast() -> Self {
        let mut p = Self::new("MS_Energy_Blast", AudioBus::Sfx, 0.95);
        let n_sup = p.add_node(
            "Energy Core",
            [20.0, 40.0],
            DspNodeKind::SuperSaw {
                freq_hz: 165.0,
                detune_cents: 18.0,
                voices: 4,
                gain: 0.72,
            },
        );
        let n_fm = p.add_node(
            "Plasma Mod",
            [20.0, 180.0],
            DspNodeKind::FmSynth {
                carrier_hz: 330.0,
                mod_hz: 110.0,
                mod_index: 6.0,
                gain: 0.55,
            },
        );
        let n_mix = p.add_node(
            "Mix",
            [240.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.75,
                gain_b: 0.7,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_lfo = p.add_node(
            "Sweep",
            [240.0, 260.0],
            DspNodeKind::Lfo {
                rate_hz: 4.0,
                depth: 900.0,
                center: 1400.0,
            },
        );
        let n_lad = p.add_node(
            "Resonant Sweep",
            [470.0, 100.0],
            DspNodeKind::LadderLowPass {
                cutoff_hz: 1400.0,
                resonance: 2.4,
                drive: 2.0,
            },
        );
        let n_adsr = p.add_node(
            "Blast Env",
            [690.0, 100.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.015,
                decay_s: 0.5,
                sustain: 0.35,
                release_s: 0.3,
            },
        );
        let n_out = p.add_node(
            "Output",
            [910.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.9 },
        );
        p.connect(n_sup, "out", n_mix, "in_a");
        p.connect(n_fm, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_lad, "in");
        p.connect(n_lfo, "value", n_lad, "cutoff");
        p.connect(n_lad, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_out, "in");
        p
    }

    pub fn preset_shockwave() -> Self {
        let mut p = Self::new("MS_Shockwave", AudioBus::Sfx, 1.1);
        let n_sub = p.add_node(
            "Sub Boom",
            [20.0, 40.0],
            DspNodeKind::PitchEnvelope {
                start_hz: 130.0,
                end_hz: 28.0,
                decay_s: 0.45,
                gain: 0.95,
            },
        );
        let n_bn = p.add_node(
            "Air Blast",
            [20.0, 180.0],
            DspNodeKind::BrownNoise {
                gain: 0.85,
                seed: 616,
            },
        );
        let n_mix = p.add_node(
            "Mix",
            [240.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.85,
                gain_b: 0.75,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_lp = p.add_node(
            "Wave LPF",
            [460.0, 100.0],
            DspNodeKind::BiquadLowPass {
                cutoff_hz: 480.0,
                q: 1.1,
            },
        );
        let n_adsr = p.add_node(
            "Wave Env",
            [680.0, 100.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.005,
                decay_s: 0.75,
                sustain: 0.1,
                release_s: 0.25,
            },
        );
        let n_out = p.add_node(
            "Output",
            [900.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.94 },
        );
        p.connect(n_sub, "out", n_mix, "in_a");
        p.connect(n_bn, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_lp, "in");
        p.connect(n_lp, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_out, "in");
        p
    }

    pub fn preset_projectile_whiz() -> Self {
        let mut p = Self::new("MS_Projectile_Whiz", AudioBus::Sfx, 0.26);
        let n_pitch = p.add_node(
            "Doppler Swoop",
            [20.0, 40.0],
            DspNodeKind::PitchEnvelope {
                start_hz: 1600.0,
                end_hz: 320.0,
                decay_s: 0.22,
                gain: 0.65,
            },
        );
        let n_wn = p.add_node(
            "Air Zip",
            [20.0, 180.0],
            DspNodeKind::WhiteNoise {
                gain: 0.5,
                seed: 222,
            },
        );
        let n_mix = p.add_node(
            "Mix",
            [240.0, 100.0],
            DspNodeKind::AudioMixer {
                gain_a: 0.7,
                gain_b: 0.6,
                gain_c: 0.0,
                gain_d: 0.0,
            },
        );
        let n_bp = p.add_node(
            "Air Pass",
            [450.0, 100.0],
            DspNodeKind::BiquadBandPass {
                center_hz: 1150.0,
                q: 1.8,
            },
        );
        let n_adsr = p.add_node(
            "Zip Env",
            [660.0, 100.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.02,
                decay_s: 0.14,
                sustain: 0.1,
                release_s: 0.06,
            },
        );
        let n_out = p.add_node(
            "Output",
            [880.0, 100.0],
            DspNodeKind::AudioOutput { master_gain: 0.85 },
        );
        p.connect(n_pitch, "out", n_mix, "in_a");
        p.connect(n_wn, "out", n_mix, "in_b");
        p.connect(n_mix, "out", n_bp, "in");
        p.connect(n_bp, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_out, "in");
        p
    }

    pub fn preset_ui_notify() -> Self {
        let mut p = Self::new("MS_UI_Notify", AudioBus::Ui, 0.35);
        p.spatial_3d = false;
        let n_a = p.add_node(
            "Chime",
            [20.0, 80.0],
            DspNodeKind::AdditiveBell {
                fundamental_hz: 880.0,
                inharmonicity: 0.02,
                decay_s: 0.3,
                gain: 0.62,
            },
        );
        let n_adsr = p.add_node(
            "Notify Env",
            [250.0, 80.0],
            DspNodeKind::AdsrEnvelope {
                attack_s: 0.005,
                decay_s: 0.25,
                sustain: 0.1,
                release_s: 0.08,
            },
        );
        let n_out = p.add_node(
            "Output",
            [480.0, 80.0],
            DspNodeKind::AudioOutput { master_gain: 0.72 },
        );
        p.connect(n_a, "out", n_adsr, "in");
        p.connect(n_adsr, "out", n_out, "in");
        p
    }

    pub fn preset_tire_skid() -> Self {
        let mut p = Self::new("MS_Tire_Skid", AudioBus::Vehicle, 0.75);
        let n_wn = p.add_node(
            "Screech Noise",
            [20.0, 80.0],
            DspNodeKind::WhiteNoise {
                gain: 0.75,
                seed: 777,
            },
        );
        let n_bp = p.add_node(
            "Tire Squeal",
            [240.0, 80.0],
            DspNodeKind::BiquadBandPass {
                center_hz: 1650.0,
                q: 4.5,
            },
        );
        let n_sat = p.add_node(
            "Rubber Grit",
            [460.0, 80.0],
            DspNodeKind::SoftClipper {
                drive: 2.0,
                mix: 0.5,
            },
        );
        let n_out = p.add_node(
            "Output",
            [680.0, 80.0],
            DspNodeKind::AudioOutput { master_gain: 0.8 },
        );
        p.connect(n_wn, "out", n_bp, "in");
        p.connect(n_bp, "out", n_sat, "in");
        p.connect(n_sat, "out", n_out, "in");
        p
    }

    pub fn preset_urban_ambience() -> Self {
        let mut p = Self::new("MS_Ambience_Urban", AudioBus::Ambient, 2.0);
        let n_bn = p.add_node(
            "City Hum",
            [20.0, 80.0],
            DspNodeKind::BrownNoise {
                gain: 0.58,
                seed: 1201,
            },
        );
        let n_lp = p.add_node(
            "Traffic LPF",
            [240.0, 80.0],
            DspNodeKind::BiquadLowPass {
                cutoff_hz: 420.0,
                q: 0.7,
            },
        );
        let n_out = p.add_node(
            "Output",
            [460.0, 80.0],
            DspNodeKind::AudioOutput { master_gain: 0.65 },
        );
        p.connect(n_bn, "out", n_lp, "in");
        p.connect(n_lp, "out", n_out, "in");
        p
    }

    pub fn preset_by_name(name: &str) -> Option<Self> {
        Self::default_library()
            .into_iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Returns the full default library of 32 ready-to-use license-clean MetaSound Patches (§19).
    pub fn default_library() -> Vec<Self> {
        vec![
            Self::preset_surface_impact(PhysicalSurfaceType::Rock),
            Self::preset_surface_impact(PhysicalSurfaceType::Metal),
            Self::preset_surface_impact(PhysicalSurfaceType::Wood),
            Self::preset_surface_impact(PhysicalSurfaceType::Glass),
            Self::preset_footstep(PhysicalSurfaceType::Concrete),
            Self::preset_footstep(PhysicalSurfaceType::Wood),
            Self::preset_footstep(PhysicalSurfaceType::Metal),
            Self::preset_footstep(PhysicalSurfaceType::Grass),
            Self::preset_footstep(PhysicalSurfaceType::Water),
            Self::preset_glass_shatter(),
            Self::preset_door_creak(),
            Self::preset_tire_skid(),
            Self::preset_wind_loop(),
            Self::preset_rain_loop(),
            Self::preset_thunder_clap(),
            Self::preset_ocean_waves(),
            Self::preset_fire_crackle(),
            Self::preset_urban_ambience(),
            Self::preset_combat_strike(false),
            Self::preset_combat_strike(true),
            Self::preset_energy_blast(),
            Self::preset_shockwave(),
            Self::preset_projectile_whiz(),
            Self::preset_scifi_laser(),
            Self::preset_ambient_pad(),
            Self::preset_explosion(),
            Self::preset_horror_drone(),
            Self::preset_gothic_bell(),
            Self::preset_plucked_string(),
            Self::preset_analog_sub_bass(),
            Self::preset_ui_click(),
            Self::preset_ui_notify(),
        ]
    }
}
