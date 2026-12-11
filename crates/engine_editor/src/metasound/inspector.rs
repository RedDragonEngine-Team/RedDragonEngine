//! Complete UE5 MetaSound Details Inspector covering all 46 `DspNodeKind` variants (`metasound/inspector.rs`).

use engine_audio::DspNodeKind;
use std::collections::HashMap;

/// Draws the live parameter inspector for any of the 46 DSP nodes.
/// Returns `true` if any parameter value was modified.
pub fn draw_dsp_node_inspector(
    ui: &mut egui::Ui,
    kind: &mut DspNodeKind,
    param_names: &[String],
    samples_lib: &HashMap<String, Vec<f32>>,
) -> bool {
    let mut c = false;
    match kind {
        DspNodeKind::SineOsc { freq_hz, gain }
        | DspNodeKind::SawOsc { freq_hz, gain }
        | DspNodeKind::TriangleOsc { freq_hz, gain } => {
            c |= ui
                .add(
                    egui::Slider::new(freq_hz, 20.0..=4000.0)
                        .logarithmic(true)
                        .text("Freq Hz"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"))
                .changed();
        }
        DspNodeKind::SquareOsc {
            freq_hz,
            duty,
            gain,
        } => {
            c |= ui
                .add(
                    egui::Slider::new(freq_hz, 20.0..=4000.0)
                        .logarithmic(true)
                        .text("Freq Hz"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(duty, 0.05..=0.95).text("Duty"))
                .changed();
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"))
                .changed();
        }
        DspNodeKind::SuperSaw {
            freq_hz,
            detune_cents,
            voices,
            gain,
        } => {
            c |= ui
                .add(
                    egui::Slider::new(freq_hz, 30.0..=1200.0)
                        .logarithmic(true)
                        .text("Freq Hz"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(detune_cents, 0.0..=60.0).text("Detune"))
                .changed();
            c |= ui
                .add(egui::Slider::new(voices, 2..=7).text("Voices"))
                .changed();
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"))
                .changed();
        }
        DspNodeKind::SubOscillator {
            freq_hz,
            octave_down,
            gain,
        } => {
            c |= ui
                .add(
                    egui::Slider::new(freq_hz, 30.0..=880.0)
                        .logarithmic(true)
                        .text("Freq Hz"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(octave_down, 1..=3).text("Octaves -"))
                .changed();
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"))
                .changed();
        }
        DspNodeKind::WhiteNoise { gain, seed }
        | DspNodeKind::PinkNoise { gain, seed }
        | DspNodeKind::BrownNoise { gain, seed } => {
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"))
                .changed();
            c |= ui
                .add(egui::DragValue::new(seed).prefix("Seed: "))
                .changed();
        }
        DspNodeKind::FmSynth {
            carrier_hz,
            mod_hz,
            mod_index,
            gain,
        } => {
            c |= ui
                .add(
                    egui::Slider::new(carrier_hz, 20.0..=2000.0)
                        .logarithmic(true)
                        .text("Carrier"),
                )
                .changed();
            c |= ui
                .add(
                    egui::Slider::new(mod_hz, 1.0..=2000.0)
                        .logarithmic(true)
                        .text("Mod Hz"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(mod_index, 0.0..=12.0).text("Index"))
                .changed();
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"))
                .changed();
        }
        DspNodeKind::KarplusStrong {
            freq_hz,
            decay,
            damping,
            gain,
        } => {
            c |= ui
                .add(
                    egui::Slider::new(freq_hz, 40.0..=1800.0)
                        .logarithmic(true)
                        .text("Freq Hz"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(decay, 0.88..=0.999).text("Decay"))
                .changed();
            c |= ui
                .add(egui::Slider::new(damping, 0.0..=0.9).text("Damping"))
                .changed();
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"))
                .changed();
        }
        DspNodeKind::AdditiveBell {
            fundamental_hz,
            inharmonicity,
            decay_s,
            gain,
        } => {
            c |= ui
                .add(
                    egui::Slider::new(fundamental_hz, 50.0..=1200.0)
                        .logarithmic(true)
                        .text("Fund Hz"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(inharmonicity, 0.0..=1.5).text("Inharm"))
                .changed();
            c |= ui
                .add(egui::Slider::new(decay_s, 0.1..=6.0).text("Decay s"))
                .changed();
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"))
                .changed();
        }
        DspNodeKind::WavePlayer {
            sample_name,
            pitch_ratio,
            looping,
            gain,
        } => {
            if !samples_lib.is_empty() {
                egui::ComboBox::from_id_salt("ms_wave_sample")
                    .selected_text(sample_name.as_str())
                    .show_ui(ui, |ui| {
                        for k in samples_lib.keys() {
                            if ui.selectable_value(sample_name, k.clone(), k).changed() {
                                c = true;
                            }
                        }
                    });
            } else {
                c |= ui.text_edit_singleline(sample_name).changed();
            }
            c |= ui
                .add(egui::Slider::new(pitch_ratio, 0.25..=4.0).text("Pitch"))
                .changed();
            c |= ui.checkbox(looping, "Looping").changed();
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"))
                .changed();
        }
        DspNodeKind::PitchEnvelope {
            start_hz,
            end_hz,
            decay_s,
            gain,
        } => {
            c |= ui
                .add(
                    egui::Slider::new(start_hz, 40.0..=4000.0)
                        .logarithmic(true)
                        .text("Start Hz"),
                )
                .changed();
            c |= ui
                .add(
                    egui::Slider::new(end_hz, 20.0..=1000.0)
                        .logarithmic(true)
                        .text("End Hz"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(decay_s, 0.01..=1.5).text("Decay s"))
                .changed();
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"))
                .changed();
        }
        DspNodeKind::AdsrEnvelope {
            attack_s,
            decay_s,
            sustain,
            release_s,
        } => {
            c |= ui
                .add(egui::Slider::new(attack_s, 0.001..=2.0).text("Attack"))
                .changed();
            c |= ui
                .add(egui::Slider::new(decay_s, 0.005..=2.0).text("Decay"))
                .changed();
            c |= ui
                .add(egui::Slider::new(sustain, 0.0..=1.0).text("Sustain"))
                .changed();
            c |= ui
                .add(egui::Slider::new(release_s, 0.005..=2.0).text("Release"))
                .changed();
        }
        DspNodeKind::Lfo {
            rate_hz,
            depth,
            center,
        } => {
            c |= ui
                .add(egui::Slider::new(rate_hz, 0.05..=25.0).text("Rate Hz"))
                .changed();
            c |= ui
                .add(egui::Slider::new(depth, 0.0..=1500.0).text("Depth"))
                .changed();
            c |= ui
                .add(egui::Slider::new(center, 0.0..=4000.0).text("Center"))
                .changed();
        }
        DspNodeKind::TriggerRepeat { rate_hz, jitter } => {
            c |= ui
                .add(egui::Slider::new(rate_hz, 0.2..=32.0).text("Rate Hz"))
                .changed();
            c |= ui
                .add(egui::Slider::new(jitter, 0.0..=0.9).text("Jitter"))
                .changed();
        }
        DspNodeKind::RandomFloat { min, max, seed } => {
            c |= ui
                .add(egui::DragValue::new(min).speed(1.0).prefix("Min: "))
                .changed();
            c |= ui
                .add(egui::DragValue::new(max).speed(1.0).prefix("Max: "))
                .changed();
            c |= ui
                .add(egui::DragValue::new(seed).prefix("Seed: "))
                .changed();
        }
        DspNodeKind::MidiToFreq { midi_note } => {
            c |= ui
                .add(egui::Slider::new(midi_note, 21.0..=108.0).text("MIDI Note"))
                .changed();
            let hz = 440.0 * 2.0_f32.powf((*midi_note - 69.0) / 12.0);
            ui.small(format!("→ {:.2} Hz", hz));
        }
        DspNodeKind::MapRange {
            in_min,
            in_max,
            out_min,
            out_max,
        } => {
            c |= ui
                .add(egui::DragValue::new(in_min).speed(0.1).prefix("In Min: "))
                .changed();
            c |= ui
                .add(egui::DragValue::new(in_max).speed(0.1).prefix("In Max: "))
                .changed();
            c |= ui
                .add(egui::DragValue::new(out_min).speed(1.0).prefix("Out Min: "))
                .changed();
            c |= ui
                .add(egui::DragValue::new(out_max).speed(1.0).prefix("Out Max: "))
                .changed();
        }
        DspNodeKind::BiquadLowPass { cutoff_hz, q }
        | DspNodeKind::BiquadHighPass { cutoff_hz, q } => {
            c |= ui
                .add(
                    egui::Slider::new(cutoff_hz, 30.0..=14000.0)
                        .logarithmic(true)
                        .text("Cutoff"),
                )
                .changed();
            c |= ui.add(egui::Slider::new(q, 0.2..=8.0).text("Q")).changed();
        }
        DspNodeKind::BiquadBandPass { center_hz, q } => {
            c |= ui
                .add(
                    egui::Slider::new(center_hz, 50.0..=10000.0)
                        .logarithmic(true)
                        .text("Center"),
                )
                .changed();
            c |= ui.add(egui::Slider::new(q, 0.2..=8.0).text("Q")).changed();
        }
        DspNodeKind::LadderLowPass {
            cutoff_hz,
            resonance,
            drive,
        } => {
            c |= ui
                .add(
                    egui::Slider::new(cutoff_hz, 30.0..=12000.0)
                        .logarithmic(true)
                        .text("Cutoff"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(resonance, 0.0..=3.8).text("Resonance"))
                .changed();
            c |= ui
                .add(egui::Slider::new(drive, 0.5..=8.0).text("Drive"))
                .changed();
        }
        DspNodeKind::ParametricEqBand {
            freq_hz,
            q,
            gain_db,
        } => {
            c |= ui
                .add(
                    egui::Slider::new(freq_hz, 30.0..=14000.0)
                        .logarithmic(true)
                        .text("Freq Hz"),
                )
                .changed();
            c |= ui.add(egui::Slider::new(q, 0.2..=12.0).text("Q")).changed();
            c |= ui
                .add(egui::Slider::new(gain_db, -24.0..=24.0).text("Gain dB"))
                .changed();
        }
        DspNodeKind::StateVariableFilter {
            cutoff_hz,
            resonance,
            mode,
        } => {
            let mode_lbl = match *mode % 4 {
                0 => "LowPass",
                1 => "HighPass",
                2 => "BandPass",
                _ => "Notch",
            };
            egui::ComboBox::from_id_salt("ms_svf_mode")
                .selected_text(format!("Mode: {}", mode_lbl))
                .show_ui(ui, |ui| {
                    for (m, lbl) in [
                        (0u8, "LowPass"),
                        (1, "HighPass"),
                        (2, "BandPass"),
                        (3, "Notch"),
                    ] {
                        if ui.selectable_value(mode, m, lbl).changed() {
                            c = true;
                        }
                    }
                });
            c |= ui
                .add(
                    egui::Slider::new(cutoff_hz, 30.0..=10000.0)
                        .logarithmic(true)
                        .text("Cutoff"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(resonance, 0.0..=0.95).text("Resonance"))
                .changed();
        }
        DspNodeKind::CombFilter {
            delay_ms,
            feedback,
            wet,
        } => {
            c |= ui
                .add(egui::Slider::new(delay_ms, 1.0..=60.0).text("Delay ms"))
                .changed();
            c |= ui
                .add(egui::Slider::new(feedback, -0.9..=0.9).text("Feedback"))
                .changed();
            c |= ui
                .add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"))
                .changed();
        }
        DspNodeKind::StereoDelay {
            delay_l_ms,
            delay_r_ms,
            feedback,
            wet,
        } => {
            c |= ui
                .add(egui::Slider::new(delay_l_ms, 10.0..=600.0).text("Delay L"))
                .changed();
            c |= ui
                .add(egui::Slider::new(delay_r_ms, 10.0..=600.0).text("Delay R"))
                .changed();
            c |= ui
                .add(egui::Slider::new(feedback, 0.0..=0.9).text("Feedback"))
                .changed();
            c |= ui
                .add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"))
                .changed();
        }
        DspNodeKind::PingPongDelay {
            delay_ms,
            feedback,
            wet,
        } => {
            c |= ui
                .add(egui::Slider::new(delay_ms, 20.0..=800.0).text("Delay ms"))
                .changed();
            c |= ui
                .add(egui::Slider::new(feedback, 0.0..=0.92).text("Feedback"))
                .changed();
            c |= ui
                .add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"))
                .changed();
        }
        DspNodeKind::SchroederReverb {
            room_size,
            damping,
            wet,
        } => {
            c |= ui
                .add(egui::Slider::new(room_size, 0.1..=0.98).text("Room"))
                .changed();
            c |= ui
                .add(egui::Slider::new(damping, 0.05..=0.9).text("Damp"))
                .changed();
            c |= ui
                .add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"))
                .changed();
        }
        DspNodeKind::Chorus {
            rate_hz,
            depth_ms,
            wet,
        } => {
            c |= ui
                .add(egui::Slider::new(rate_hz, 0.1..=6.0).text("Rate"))
                .changed();
            c |= ui
                .add(egui::Slider::new(depth_ms, 0.5..=12.0).text("Depth ms"))
                .changed();
            c |= ui
                .add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"))
                .changed();
        }
        DspNodeKind::Flanger {
            rate_hz,
            depth_ms,
            feedback,
            wet,
        } => {
            c |= ui
                .add(egui::Slider::new(rate_hz, 0.05..=5.0).text("Rate Hz"))
                .changed();
            c |= ui
                .add(egui::Slider::new(depth_ms, 0.2..=12.0).text("Depth ms"))
                .changed();
            c |= ui
                .add(egui::Slider::new(feedback, -0.85..=0.85).text("Feedback"))
                .changed();
            c |= ui
                .add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"))
                .changed();
        }
        DspNodeKind::Phaser {
            rate_hz,
            depth,
            wet,
        } => {
            c |= ui
                .add(egui::Slider::new(rate_hz, 0.05..=5.0).text("Rate Hz"))
                .changed();
            c |= ui
                .add(egui::Slider::new(depth, 0.05..=1.0).text("Depth"))
                .changed();
            c |= ui
                .add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"))
                .changed();
        }
        DspNodeKind::StereoWidener { width } => {
            c |= ui
                .add(egui::Slider::new(width, 0.0..=2.5).text("Width"))
                .changed();
        }
        DspNodeKind::SoftClipper { drive, mix } => {
            c |= ui
                .add(egui::Slider::new(drive, 1.0..=16.0).text("Drive"))
                .changed();
            c |= ui
                .add(egui::Slider::new(mix, 0.0..=1.0).text("Mix"))
                .changed();
        }
        DspNodeKind::WaveFolder {
            drive,
            symmetry,
            mix,
        } => {
            c |= ui
                .add(egui::Slider::new(drive, 0.5..=16.0).text("Drive"))
                .changed();
            c |= ui
                .add(egui::Slider::new(symmetry, -0.5..=0.5).text("Symmetry"))
                .changed();
            c |= ui
                .add(egui::Slider::new(mix, 0.0..=1.0).text("Mix"))
                .changed();
        }
        DspNodeKind::BitCrusher { bits, downsample } => {
            c |= ui
                .add(egui::Slider::new(bits, 2..=16).text("Bits"))
                .changed();
            c |= ui
                .add(egui::Slider::new(downsample, 1..=16).text("Downsample"))
                .changed();
        }
        DspNodeKind::Compressor {
            threshold_db,
            ratio,
            makeup_db,
        } => {
            c |= ui
                .add(egui::Slider::new(threshold_db, -36.0..=0.0).text("Thresh dB"))
                .changed();
            c |= ui
                .add(egui::Slider::new(ratio, 1.0..=12.0).text("Ratio"))
                .changed();
            c |= ui
                .add(egui::Slider::new(makeup_db, 0.0..=12.0).text("Makeup dB"))
                .changed();
        }
        DspNodeKind::Limiter {
            ceiling_db,
            release_ms,
        } => {
            c |= ui
                .add(egui::Slider::new(ceiling_db, -24.0..=0.0).text("Ceiling dB"))
                .changed();
            c |= ui
                .add(egui::Slider::new(release_ms, 5.0..=500.0).text("Release ms"))
                .changed();
        }
        DspNodeKind::NoiseGate {
            threshold_db,
            attenuation_db,
        } => {
            c |= ui
                .add(egui::Slider::new(threshold_db, -80.0..=0.0).text("Thresh dB"))
                .changed();
            c |= ui
                .add(egui::Slider::new(attenuation_db, -80.0..=0.0).text("Atten dB"))
                .changed();
        }
        DspNodeKind::RingModulator { freq_hz, mix } => {
            c |= ui
                .add(
                    egui::Slider::new(freq_hz, 1.0..=600.0)
                        .logarithmic(true)
                        .text("Mod Hz"),
                )
                .changed();
            c |= ui
                .add(egui::Slider::new(mix, 0.0..=1.0).text("Mix"))
                .changed();
        }
        DspNodeKind::AudioMixer {
            gain_a,
            gain_b,
            gain_c,
            gain_d,
        } => {
            c |= ui
                .add(egui::Slider::new(gain_a, 0.0..=1.5).text("In A"))
                .changed();
            c |= ui
                .add(egui::Slider::new(gain_b, 0.0..=1.5).text("In B"))
                .changed();
            c |= ui
                .add(egui::Slider::new(gain_c, 0.0..=1.5).text("In C"))
                .changed();
            c |= ui
                .add(egui::Slider::new(gain_d, 0.0..=1.5).text("In D"))
                .changed();
        }
        DspNodeKind::StereoPanner { pan } => {
            c |= ui
                .add(egui::Slider::new(pan, -1.0..=1.0).text("Pan L/R"))
                .changed();
        }
        DspNodeKind::Gain { gain } => {
            c |= ui
                .add(egui::Slider::new(gain, 0.0..=2.0).text("Gain"))
                .changed();
        }
        DspNodeKind::AudioOutput { master_gain } => {
            c |= ui
                .add(egui::Slider::new(master_gain, 0.0..=1.5).text("Master"))
                .changed();
        }
        DspNodeKind::ParamInput { param_name } => {
            if !param_names.is_empty() {
                egui::ComboBox::from_id_salt("ms_param_pick")
                    .selected_text(param_name.as_str())
                    .show_ui(ui, |ui| {
                        for pn in param_names {
                            if ui.selectable_value(param_name, pn.clone(), pn).changed() {
                                c = true;
                            }
                        }
                    });
            }
            c |= ui.text_edit_singleline(param_name).changed();
        }
    }
    c
}
