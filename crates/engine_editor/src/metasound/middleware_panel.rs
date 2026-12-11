//! Interactive Audio Middleware Console Tab (UE5 SoundMix / Quartz / Submix Console / 3D Spatial Tester / SoundCues).

use egui::{Color32, Rounding};
use engine_audio::{
    AttenuationCurve, AudioBus, BusEq, InteractiveMusicDirector, LiveAudioMixer, MetaSoundPatch,
    MusicState, SnapshotPreset, SoundCue, SpatialAudioEngine, SpatialParams,
};
use glam::Vec3;
use std::collections::HashMap;

pub struct MiddlewarePanelState {
    pub music: InteractiveMusicDirector,
    pub cues: Vec<SoundCue>,
    pub spatial: SpatialAudioEngine,
    pub test_pos: [f32; 3],
    pub test_occlusion: f32,
    pub test_curve: AttenuationCurve,
    pub selected_eq_bus: AudioBus,
    pub last_cue_log: String,
}

impl Default for MiddlewarePanelState {
    fn default() -> Self {
        Self {
            music: InteractiveMusicDirector::default(),
            cues: SoundCue::default_cues(),
            spatial: SpatialAudioEngine::default(),
            test_pos: [5.0, 0.0, 2.0],
            test_occlusion: 0.0,
            test_curve: AttenuationCurve::InverseSquare,
            selected_eq_bus: AudioBus::Sfx,
            last_cue_log: "Click '▶ Trigger Cue' to audition randomized pitch/gain variation."
                .into(),
        }
    }
}

pub fn draw_middleware_panel(
    ui: &mut egui::Ui,
    mw: &mut MiddlewarePanelState,
    patches: &[MetaSoundPatch],
    active_idx: usize,
    mixer: &LiveAudioMixer,
    samples_lib: &HashMap<String, Vec<f32>>,
    dt: f32,
) {
    mw.music.update(dt);

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.columns(2, |cols| {
            // ==================== LEFT: SNAPSHOTS + SUBMIX RACK ====================
            draw_snapshots_card(&mut cols[0], mixer);
            cols[0].add_space(8.0);
            draw_telemetry_and_device_card(&mut cols[0], mixer);
            cols[0].add_space(8.0);
            draw_submix_rack_card(&mut cols[0], mw, mixer);

            // ==================== RIGHT: MUSIC DIRECTOR + 3D SPATIAL + SOUNDCUES ====================
            draw_music_director_card(&mut cols[1], mw);
            cols[1].add_space(8.0);
            draw_spatial_tester_card(&mut cols[1], mw, patches, active_idx, mixer, samples_lib);
            cols[1].add_space(8.0);
            draw_sound_cues_card(&mut cols[1], mw, patches, mixer, samples_lib);
        });
    });
}

fn draw_snapshots_card(ui: &mut egui::Ui, mixer: &LiveAudioMixer) {
    egui::Frame::group(ui.style())
        .rounding(Rounding::same(5.0))
        .show(ui, |ui| {
            ui.strong("🎚 Audio Mix Snapshots (SoundMix States)");
            let cur = mixer.active_snapshot();
            ui.horizontal_wrapped(|ui| {
                for preset in SnapshotPreset::ALL {
                    if ui.selectable_label(cur == preset, preset.label()).clicked() {
                        mixer.set_snapshot(preset);
                    }
                }
            });
            ui.small(format!(
                "Live Master LPF Cutoff: {:.0} Hz (smooth real-time WASAPI blend)",
                mixer.snapshot_lowpass_hz()
            ));
        });
}

fn draw_telemetry_and_device_card(ui: &mut egui::Ui, mixer: &LiveAudioMixer) {
    egui::Frame::group(ui.style()).rounding(Rounding::same(5.0)).show(ui, |ui| {
        let tel = mixer.telemetry();
        ui.strong("📊 Real-Time Audio Profiler, Spectrum & Device");
        ui.small(format!(
            "Device: {} ({:?}) | {} Hz | Voices: {}/64 active, {} virtual | CB: {}µs (max {}µs) | Underruns: {}",
            mixer.device_name(),
            mixer.backend_status(),
            mixer.sample_rate,
            tel.active_voices,
            tel.virtual_voices,
            tel.callback_us_last,
            tel.callback_us_max,
            tel.underruns,
        ));
        ui.horizontal(|ui| {
            for (i, band) in tel.spectrum_bands.iter().enumerate() {
                let norm = (band * 2.5).clamp(0.05, 1.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(24.0, 28.0), egui::Sense::hover());
                let fill_h = rect.height() * norm;
                let bar = egui::Rect::from_min_max(
                    egui::pos2(rect.min.x, rect.max.y - fill_h),
                    rect.max,
                );
                ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(28, 32, 40));
                ui.painter().rect_filled(bar, 2.0, Color32::from_rgb(65, 185, 245));
                ui.painter().text(
                    rect.center_bottom(),
                    egui::Align2::CENTER_BOTTOM,
                    format!("B{}", i + 1),
                    egui::FontId::proportional(9.0),
                    Color32::GRAY,
                );
            }
        });
        ui.horizontal(|ui| {
            if ui.small_button("🔄 Rebind Default Output Device").clicked() {
                mixer.switch_output_device(None);
            }
        });
    });
}

fn draw_submix_rack_card(ui: &mut egui::Ui, mw: &mut MiddlewarePanelState, mixer: &LiveAudioMixer) {
    egui::Frame::group(ui.style())
        .rounding(Rounding::same(5.0))
        .show(ui, |ui| {
            ui.strong("🎛 Submix Bus Rack (Gain / Mute / Solo / 3-Band EQ / Ducking)");
            for bus in AudioBus::ALL {
                let mut st = mixer.get_bus(bus);
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(mw.selected_eq_bus == bus, format!("{:<7}", bus.label()))
                        .clicked()
                    {
                        mw.selected_eq_bus = bus;
                    }
                    if ui
                        .add(egui::Slider::new(&mut st.gain, 0.0..=1.5).show_value(false))
                        .changed()
                    {
                        mixer.set_bus(bus, st.gain, st.muted);
                    }
                    if ui
                        .small_button(if st.muted { "🔇" } else { "🔊" })
                        .clicked()
                    {
                        mixer.set_bus(bus, st.gain, !st.muted);
                    }
                    if bus != AudioBus::Master {
                        let solo_btn = egui::Button::new("S").fill(if st.solo {
                            Color32::from_rgb(215, 165, 38)
                        } else {
                            Color32::from_rgb(45, 48, 56)
                        });
                        if ui.add(solo_btn).on_hover_text("Solo Bus").clicked() {
                            mixer.set_bus_solo(bus, !st.solo);
                        }
                    }
                });
            }
            ui.separator();
            let st = mixer.get_bus(mw.selected_eq_bus);
            let mut eq: BusEq = st.eq;
            ui.small(format!(
                "3-Band Parametric EQ — {} Bus",
                mw.selected_eq_bus.label()
            ));
            let mut eq_changed = false;
            eq_changed |= ui
                .add(egui::Slider::new(&mut eq.low_db, -12.0..=12.0).text("Low dB"))
                .changed();
            eq_changed |= ui
                .add(egui::Slider::new(&mut eq.mid_db, -12.0..=12.0).text("Mid dB"))
                .changed();
            eq_changed |= ui
                .add(egui::Slider::new(&mut eq.high_db, -12.0..=12.0).text("High dB"))
                .changed();
            if eq_changed {
                mixer.set_bus_eq(mw.selected_eq_bus, eq);
            }
            let mut rev_send = st.reverb_send;
            let mut del_send = st.delay_send;
            let mut sends_changed = false;
            sends_changed |= ui
                .add(egui::Slider::new(&mut rev_send, 0.0..=1.0).text("Aux Reverb Send"))
                .changed();
            sends_changed |= ui
                .add(egui::Slider::new(&mut del_send, 0.0..=1.0).text("Aux Delay Send"))
                .changed();
            if sends_changed {
                mixer.set_bus_sends(mw.selected_eq_bus, rev_send, del_send);
            }
            ui.separator();
            let mut duck = mixer.music_duck();
            if ui
                .add(egui::Slider::new(&mut duck, 0.0..=0.85).text("Voice -> Music Duck"))
                .changed()
            {
                mixer.set_music_duck(duck);
            }
            let mut lim = mixer.master_limiter_enabled();
            if ui
                .checkbox(&mut lim, "Master Brickwall Soft-Limiter (Anti-Clip)")
                .changed()
            {
                mixer.set_master_limiter(lim);
            }
        });
}

fn draw_music_director_card(ui: &mut egui::Ui, mw: &mut MiddlewarePanelState) {
    egui::Frame::group(ui.style())
        .rounding(Rounding::same(5.0))
        .show(ui, |ui| {
            ui.strong("🎼 Interactive Music Director (Quartz Clock & Vertical Stems)");
            ui.horizontal(|ui| {
                ui.add(
                    egui::DragValue::new(&mut mw.music.clock.bpm)
                        .speed(1.0)
                        .range(50.0..=220.0)
                        .suffix(" BPM"),
                );
                if ui
                    .button(if mw.music.clock.running {
                        "⏸ Pause"
                    } else {
                        "▶ Run"
                    })
                    .clicked()
                {
                    mw.music.clock.running = !mw.music.clock.running;
                }
                if ui.button("↺ Reset").clicked() {
                    mw.music.clock.reset();
                }
                ui.monospace(format!(
                    "Bar {:02} : Beat {}",
                    mw.music.clock.current_bar, mw.music.clock.current_beat
                ));
            });
            ui.add(egui::ProgressBar::new(mw.music.clock.beat_phase).desired_height(6.0));
            ui.horizontal(|ui| {
                for st in MusicState::ALL {
                    let active = mw.music.state == st;
                    let pending = mw.music.pending_state == Some(st);
                    let label = if pending {
                        format!("⏳ {}", st.label())
                    } else {
                        st.label().to_string()
                    };
                    if ui.selectable_label(active, label).clicked() {
                        mw.music.request_state(st);
                    }
                }
            });
            for (i, st) in MusicState::ALL.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.small(format!("{:<8}", st.label()));
                    ui.add(egui::ProgressBar::new(mw.music.stem_weights[i]).desired_height(8.0));
                });
            }
        });
}

fn draw_spatial_tester_card(
    ui: &mut egui::Ui,
    mw: &mut MiddlewarePanelState,
    patches: &[MetaSoundPatch],
    active_idx: usize,
    mixer: &LiveAudioMixer,
    samples_lib: &HashMap<String, Vec<f32>>,
) {
    egui::Frame::group(ui.style())
        .rounding(Rounding::same(5.0))
        .show(ui, |ui| {
            ui.strong("🌐 3D Spatializer & Occlusion Tester");
            ui.horizontal(|ui| {
                ui.label("X:");
                ui.add(egui::Slider::new(&mut mw.test_pos[0], -25.0..=25.0));
            });
            ui.horizontal(|ui| {
                ui.label("Z:");
                ui.add(egui::Slider::new(&mut mw.test_pos[2], -25.0..=25.0));
            });
            ui.add(egui::Slider::new(&mut mw.test_occlusion, 0.0..=1.0).text("Wall Occlusion"));
            let params = SpatialParams {
                position: Vec3::from_array(mw.test_pos),
                occlusion: mw.test_occlusion,
                curve: mw.test_curve,
                ..Default::default()
            };
            let res = mw.spatial.evaluate(&params);
            ui.small(format!(
                "Dist: {:.1}m | Pan Gain L:{:.0}% R:{:.0}% | Air+Occ LPF: {:.0} Hz",
                res.distance,
                res.gain_l * 100.0,
                res.gain_r * 100.0,
                res.lowpass_hz
            ));
            if ui
                .add(
                    egui::Button::new("▶ Audition 3D Spatial Patch")
                        .fill(Color32::from_rgb(38, 128, 188)),
                )
                .clicked()
            {
                if let Some(patch) = patches.get(active_idx) {
                    let _ = mixer.play_patch_spatial(patch, samples_lib, &mw.spatial, &params);
                }
            }
        });
}

fn draw_sound_cues_card(
    ui: &mut egui::Ui,
    mw: &mut MiddlewarePanelState,
    patches: &[MetaSoundPatch],
    mixer: &LiveAudioMixer,
    samples_lib: &HashMap<String, Vec<f32>>,
) {
    egui::Frame::group(ui.style())
        .rounding(Rounding::same(5.0))
        .show(ui, |ui| {
            ui.strong("🎲 SoundCue Variation Randomizer");
            for cue in &mut mw.cues {
                ui.horizontal(|ui| {
                    ui.label(&cue.name);
                    if ui.button("▶ Trigger Cue").clicked() {
                        if let Some(sel) = cue.select_next() {
                            if let Some(p) = patches.iter().find(|p| p.name == sel.patch_name) {
                                let _ = mixer.play_patch_pitched(
                                    p,
                                    samples_lib,
                                    sel.gain_mult,
                                    sel.gain_mult,
                                    sel.pitch_mult,
                                );
                            }
                            mw.last_cue_log = format!(
                                "Triggered '{}' -> {} (pitch {:.2}x, gain {:.2}x)",
                                cue.name, sel.patch_name, sel.pitch_mult, sel.gain_mult
                            );
                        }
                    }
                });
            }
            ui.small(&mw.last_cue_log);
        });
}
