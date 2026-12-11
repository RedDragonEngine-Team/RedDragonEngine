//! UE5 Sound Wave Editor (normal imported audio editor) & Sound Attenuation Curve Editor (`metasound/sound_wave_editor.rs`).
//! Imported `.wav`/audio files are Sound Waves (NOT MetaSounds): double-clicking them opens this
//! dedicated Waveform & Properties Editor, with 1-click "Create MetaSound from Wave" if you want
//! to mix/process them inside a MetaSound DSP Graph.

use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use engine_audio::{
    export_wav, AudioBus, DspNodeKind, LiveAudioMixer, MetaSoundPatch, StereoBuffer,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

pub struct SoundWaveEditorState {
    pub sample_name: String,
    pub source_path: Option<PathBuf>,
    pub volume: f32,
    pub pitch: f32,
    pub looping: bool,
    pub bus: AudioBus,
    pub trim_start: f32,
    pub trim_end: f32,
    pub fade_in_s: f32,
    pub fade_out_s: f32,
    pub normalize: bool,
    pub status_msg: String,
}

impl Default for SoundWaveEditorState {
    fn default() -> Self {
        Self {
            sample_name: String::new(),
            source_path: None,
            volume: 1.0,
            pitch: 1.0,
            looping: false,
            bus: AudioBus::Sfx,
            trim_start: 0.0,
            trim_end: 1.0,
            fade_in_s: 0.0,
            fade_out_s: 0.0,
            normalize: false,
            status_msg:
                "Seleziona o importa un file audio (.wav) dal Content Browser per modificarlo."
                    .into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoundAttenuationAsset {
    pub name: String,
    pub falloff_model: String, // "Linear", "Logarithmic", "Inverse", "LogReverse"
    pub inner_radius_m: f32,
    pub falloff_distance_m: f32,
    pub spatialize_3d: bool,
    pub enable_occlusion_lpf: bool,
    pub occlusion_cutoff_hz: f32,
    pub air_absorption: bool,
    pub reverb_send_level: f32,
}

impl Default for SoundAttenuationAsset {
    fn default() -> Self {
        Self {
            name: "ATT_Spatial_Default".into(),
            falloff_model: "Logarithmic".into(),
            inner_radius_m: 3.0,
            falloff_distance_m: 32.0,
            spatialize_3d: true,
            enable_occlusion_lpf: true,
            occlusion_cutoff_hz: 1200.0,
            air_absorption: true,
            reverb_send_level: 0.35,
        }
    }
}

impl SoundAttenuationAsset {
    pub fn evaluate_gain(&self, dist_m: f32) -> f32 {
        let inner = self.inner_radius_m.max(0.1);
        let max_d = (inner + self.falloff_distance_m.max(0.5)).max(inner + 0.5);
        if dist_m <= inner {
            return 1.0;
        }
        if dist_m >= max_d {
            return 0.0;
        }
        let t = ((dist_m - inner) / (max_d - inner)).clamp(0.0, 1.0);
        match self.falloff_model.as_str() {
            "Linear" => 1.0 - t,
            "Inverse" => (1.0 / (1.0 + t * 8.0) - 1.0 / 9.0) / (1.0 - 1.0 / 9.0),
            "LogReverse" => (1.0 - t * t).clamp(0.0, 1.0),
            _ => (1.0 - t).powf(2.2), // Logarithmic
        }
        .clamp(0.0, 1.0)
    }
}

pub struct SoundAttenuationEditorState {
    pub asset: SoundAttenuationAsset,
    pub file_path: Option<PathBuf>,
    pub preview_distance_m: f32,
    pub status_msg: String,
}

impl Default for SoundAttenuationEditorState {
    fn default() -> Self {
        Self {
            asset: SoundAttenuationAsset::default(),
            file_path: None,
            preview_distance_m: 10.0,
            status_msg: "Configura la curva di attenuazione 3D e salva in .attenuation.json."
                .into(),
        }
    }
}

/// Builds a processed stereo buffer from an imported mono PCM sample using the Sound Wave Editor settings.
fn render_processed_wave(
    src: &[f32],
    state: &SoundWaveEditorState,
    sample_rate: u32,
) -> StereoBuffer {
    if src.is_empty() {
        return StereoBuffer::silence(sample_rate as usize / 4, sample_rate);
    }
    let start_i = ((state.trim_start.clamp(0.0, 0.98)) * src.len() as f32) as usize;
    let end_i = ((state.trim_end.clamp(state.trim_start + 0.01, 1.0)) * src.len() as f32) as usize;
    let slice = &src[start_i.min(src.len() - 1)..end_i.max(start_i + 1).min(src.len())];

    let step = state.pitch.clamp(0.25, 4.0);
    let out_len = ((slice.len() as f32 / step).ceil() as usize).max(1);
    let mut mono = vec![0.0_f32; out_len];
    for (i, s) in mono.iter_mut().enumerate() {
        let fpos = i as f32 * step;
        let idx = (fpos as usize).min(slice.len() - 1);
        let idx1 = (idx + 1).min(slice.len() - 1);
        let frac = fpos - idx as f32;
        *s = (slice[idx] * (1.0 - frac) + slice[idx1] * frac) * state.volume;
    }

    let sr = sample_rate as f32;
    let fi_samps = (state.fade_in_s.max(0.0) * sr) as usize;
    if fi_samps > 0 {
        for (i, s) in mono.iter_mut().take(fi_samps).enumerate() {
            *s *= i as f32 / fi_samps as f32;
        }
    }
    let fo_samps = (state.fade_out_s.max(0.0) * sr) as usize;
    if fo_samps > 0 && fo_samps <= out_len {
        let start_fo = out_len - fo_samps;
        for i in 0..fo_samps {
            mono[start_fo + i] *= 1.0 - (i as f32 / fo_samps as f32);
        }
    }
    if state.normalize {
        let peak = mono.iter().fold(0.0_f32, |m, &x| m.max(x.abs()));
        if peak > 1e-4 {
            let gain = 0.94 / peak;
            for s in &mut mono {
                *s = (*s * gain).clamp(-1.0, 1.0);
            }
        }
    }
    StereoBuffer::from_mono(mono, sample_rate)
}

/// Renders the authentic UE5 Sound Wave Editor.
/// Returns `Some(MetaSoundPatch)` if the user clicks "🎛 Create MetaSound from this Wave".
pub fn draw_sound_wave_editor(
    ui: &mut egui::Ui,
    state: &mut SoundWaveEditorState,
    mixer: &LiveAudioMixer,
    samples_lib: &HashMap<String, Vec<f32>>,
) -> Option<MetaSoundPatch> {
    let mut create_ms_from_wave: Option<MetaSoundPatch> = None;

    // Auto-select first sample if none selected yet
    if state.sample_name.is_empty() {
        if let Some(first) = samples_lib.keys().next() {
            state.sample_name = first.clone();
        }
    }
    let sample_data = samples_lib.get(&state.sample_name);
    let dur_s = sample_data
        .map(|v| v.len() as f32 / mixer.sample_rate.max(1) as f32)
        .unwrap_or(0.0);

    // Top Transport Bar
    egui::Frame::none()
        .fill(Color32::from_rgb(24, 27, 33))
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(egui::Button::new(RichText::new("▶ Play Wave").strong().color(Color32::WHITE)).fill(Color32::from_rgb(36, 148, 76)))
                    .clicked()
                {
                    if let Some(src) = sample_data {
                        let buf = render_processed_wave(src, state, mixer.sample_rate);
                        mixer.play_stereo_buffer(&buf, state.bus, 1.0, 1.0);
                        state.status_msg = format!("▶ Playing Sound Wave '{}' ({:.2}s)", state.sample_name, dur_s / state.pitch.max(0.25));
                    }
                }
                if ui
                    .add(egui::Button::new(RichText::new("■ Stop").strong().color(Color32::WHITE)).fill(Color32::from_rgb(168, 50, 50)))
                    .clicked()
                {
                    mixer.stop_all();
                    state.status_msg = "Stopped audio playback.".into();
                }
                ui.separator();
                if ui.button("📤 Export Edited .WAV").clicked() {
                    if let Some(src) = sample_data {
                        let buf = render_processed_wave(src, state, mixer.sample_rate);
                        let out = PathBuf::from("audio_exports").join(format!("{}_edited.wav", state.sample_name));
                        match export_wav(&buf, &out) {
                            Ok(()) => state.status_msg = format!("✓ Exported -> {}", out.display()),
                            Err(e) => state.status_msg = format!("✗ Export failed: {}", e),
                        }
                    }
                }
                if ui
                    .add(egui::Button::new("🎛 Create MetaSound from Wave").fill(Color32::from_rgb(86, 62, 168)))
                    .on_hover_text("Crea un nuovo MetaSound Source con un nodo WavePlayer collegato a questo file audio")
                    .clicked()
                {
                    let mut p = MetaSoundPatch::new(
                        format!("MS_{}", state.sample_name),
                        state.bus,
                        dur_s.clamp(0.4, 10.0),
                    );
                    p.description = format!("MetaSound Source mixing imported Sound Wave '{}'.", state.sample_name);
                    let wp = p.add_node(
                        format!("Wave: {}", state.sample_name),
                        [40.0, 80.0],
                        DspNodeKind::WavePlayer {
                            sample_name: state.sample_name.clone(),
                            pitch_ratio: state.pitch,
                            looping: state.looping,
                            gain: state.volume,
                        },
                    );
                    let mix = p.add_node(
                        "Audio Mixer",
                        [280.0, 80.0],
                        DspNodeKind::AudioMixer { gain_a: 1.0, gain_b: 0.5, gain_c: 0.5, gain_d: 0.5 },
                    );
                    let out = p.add_node("Stereo Output", [520.0, 80.0], DspNodeKind::AudioOutput { master_gain: 0.9 });
                    p.connect(wp, "out", mix, "in_a");
                    p.connect(mix, "out", out, "in");
                    create_ms_from_wave = Some(p);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(format!(
                        "{} Hz · {:.2}s · {} samples",
                        mixer.sample_rate,
                        dur_s,
                        sample_data.map(|v| v.len()).unwrap_or(0)
                    ));
                });
            });
        });

    ui.add_space(6.0);
    let avail = ui.available_size();
    let left_w = 215.0;
    let right_w = 265.0;
    let center_w = (avail.x - left_w - right_w - 24.0).max(260.0);
    let h = (avail.y - 8.0).max(220.0);

    ui.horizontal_top(|ui| {
        // LEFT: Imported Sound Waves Library
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.set_min_height(h);
            ui.strong("🔊 Imported Sound Waves");
            ui.separator();
            if samples_lib.is_empty() {
                ui.small("Nessun file audio importato.\nUsa '+ Import' nel Content Browser per importare .WAV/.OGG/.MP3.");
            } else {
                let mut names: Vec<&String> = samples_lib.keys().collect();
                names.sort();
                egui::ScrollArea::vertical().id_salt("sw_lib_scroll").show(ui, |ui| {
                    for n in names {
                        if ui.selectable_label(state.sample_name == *n, format!("🔊 {}", n)).clicked() {
                            state.sample_name = n.clone();
                        }
                    }
                });
            }
        });

        ui.separator();

        // CENTER: Large Interactive Sound Wave Viewer with Trim Region
        ui.vertical(|ui| {
            ui.set_width(center_w);
            let wave_h = (h - 34.0).max(180.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(center_w, wave_h), Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(13, 16, 22));
            p.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, Color32::from_rgb(44, 52, 66)));

            let mid_y = rect.center().y;
            p.line_segment([Pos2::new(rect.left(), mid_y), Pos2::new(rect.right(), mid_y)], Stroke::new(1.0_f32, Color32::from_rgb(38, 46, 60)));

            // Highlight active trim region
            let tx0 = rect.left() + state.trim_start.clamp(0.0, 1.0) * rect.width();
            let tx1 = rect.left() + state.trim_end.clamp(0.0, 1.0) * rect.width();
            p.rect_filled(
                Rect::from_min_max(Pos2::new(tx0, rect.top()), Pos2::new(tx1, rect.bottom())),
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(46, 152, 214, 24),
            );

            if let Some(src) = sample_data {
                if src.len() >= 2 {
                    let bins = 260usize;
                    let dx = rect.width() / bins as f32;
                    let step = (src.len() as f32 / bins as f32).max(1.0);
                    let half_h = rect.height() * 0.44;
                    for i in 0..bins {
                        let s0 = ((i as f32 * step) as usize).min(src.len() - 1);
                        let s1 = (((i + 1) as f32 * step) as usize).min(src.len()).max(s0 + 1);
                        let mut peak = 0.0_f32;
                        for &v in &src[s0..s1] {
                            peak = peak.max(v.abs());
                        }
                        let x = rect.left() + i as f32 * dx;
                        let h_px = (peak * state.volume).clamp(0.0, 1.0) * half_h;
                        p.line_segment(
                            [Pos2::new(x, mid_y - h_px), Pos2::new(x, mid_y + h_px)],
                            Stroke::new(1.8_f32, Color32::from_rgb(76, 198, 242)),
                        );
                    }
                }
            } else {
                p.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    "Sound Wave Viewer — Importa o seleziona un file audio",
                    FontId::proportional(13.0),
                    Color32::GRAY,
                );
            }

            // Trim markers
            p.line_segment([Pos2::new(tx0, rect.top()), Pos2::new(tx0, rect.bottom())], Stroke::new(2.0_f32, Color32::from_rgb(245, 198, 62)));
            p.line_segment([Pos2::new(tx1, rect.top()), Pos2::new(tx1, rect.bottom())], Stroke::new(2.0_f32, Color32::from_rgb(245, 198, 62)));

            ui.add_space(4.0);
            ui.small(&state.status_msg);
        });

        ui.separator();

        // RIGHT: UE5 Sound Wave Details
        ui.vertical(|ui| {
            ui.set_width(right_w);
            ui.set_min_height(h);
            ui.strong("⚙ Sound Wave Details");
            ui.separator();
            ui.label(RichText::new(format!("Asset: {}", state.sample_name)).color(Color32::from_rgb(92, 206, 242)));
            ui.add_space(4.0);
            ui.add(egui::Slider::new(&mut state.volume, 0.0..=2.0).text("Volume"));
            ui.add(egui::Slider::new(&mut state.pitch, 0.25..=4.0).text("Pitch"));
            ui.checkbox(&mut state.looping, "Looping");
            egui::ComboBox::from_id_salt("sw_bus_combo")
                .selected_text(format!("Submix Bus: {}", state.bus.label()))
                .show_ui(ui, |ui| {
                    for b in AudioBus::ALL {
                        ui.selectable_value(&mut state.bus, b, b.label());
                    }
                });
            ui.separator();
            ui.strong("✂ Trim & Envelopes");
            ui.add(egui::Slider::new(&mut state.trim_start, 0.0..=0.95).text("Trim Start"));
            ui.add(egui::Slider::new(&mut state.trim_end, (state.trim_start + 0.02).min(1.0)..=1.0).text("Trim End"));
            ui.add(egui::Slider::new(&mut state.fade_in_s, 0.0..=2.0).text("Fade In (s)"));
            ui.add(egui::Slider::new(&mut state.fade_out_s, 0.0..=2.0).text("Fade Out (s)"));
            ui.checkbox(&mut state.normalize, "Normalize Peak (-0.5 dB)");
        });
    });

    create_ms_from_wave
}

/// Renders the UE5 Sound Attenuation 3D Curve Editor (`ATT_*`).
pub fn draw_sound_attenuation_editor(ui: &mut egui::Ui, state: &mut SoundAttenuationEditorState) {
    ui.horizontal(|ui| {
        if ui.button("💾 Save Sound Attenuation").clicked() {
            let path = state.file_path.clone().unwrap_or_else(|| {
                let dir = PathBuf::from("assets").join("audio");
                let _ = std::fs::create_dir_all(&dir);
                dir.join(format!("{}.attenuation.json", state.asset.name))
            });
            if let Ok(json) = serde_json::to_string_pretty(&state.asset) {
                match std::fs::write(&path, json) {
                    Ok(()) => {
                        state.file_path = Some(path.clone());
                        state.status_msg =
                            format!("✓ Saved Sound Attenuation -> {}", path.display());
                    }
                    Err(e) => state.status_msg = format!("✗ Save failed: {}", e),
                }
            }
        }
        ui.separator();
        ui.small(&state.status_msg);
    });
    ui.separator();

    let avail = ui.available_size();
    let right_w = 270.0;
    let plot_w = (avail.x - right_w - 20.0).max(260.0);
    let h = (avail.y - 10.0).max(220.0);

    ui.horizontal_top(|ui| {
        // Live 2D Attenuation Falloff Curve Plot
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(plot_w, h), Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(14, 17, 23));
        p.rect_stroke(
            rect,
            Rounding::same(4.0),
            Stroke::new(1.0_f32, Color32::from_rgb(46, 54, 68)),
        );

        let pad = 34.0;
        let g = Rect::from_min_max(rect.min + Vec2::splat(pad), rect.max - Vec2::splat(pad));
        let max_d = (state.asset.inner_radius_m + state.asset.falloff_distance_m).max(1.0);

        for i in 0..=4 {
            let f = i as f32 / 4.0;
            let gx = g.left() + f * g.width();
            let gy = g.bottom() - f * g.height();
            p.line_segment(
                [Pos2::new(gx, g.top()), Pos2::new(gx, g.bottom())],
                Stroke::new(1.0_f32, Color32::from_rgb(32, 38, 48)),
            );
            p.line_segment(
                [Pos2::new(g.left(), gy), Pos2::new(g.right(), gy)],
                Stroke::new(1.0_f32, Color32::from_rgb(32, 38, 48)),
            );
            p.text(
                Pos2::new(gx, g.bottom() + 12.0),
                Align2::CENTER_CENTER,
                format!("{:.0}m", f * max_d),
                FontId::proportional(9.5),
                Color32::GRAY,
            );
            p.text(
                Pos2::new(g.left() - 6.0, gy),
                Align2::RIGHT_CENTER,
                format!("{:.0}%", f * 100.0),
                FontId::proportional(9.5),
                Color32::GRAY,
            );
        }

        // Attenuation curve
        let steps = 120;
        let pts: Vec<Pos2> = (0..=steps)
            .map(|i| {
                let d = (i as f32 / steps as f32) * max_d;
                let gain = state.asset.evaluate_gain(d);
                Pos2::new(
                    g.left() + (d / max_d) * g.width(),
                    g.bottom() - gain * g.height(),
                )
            })
            .collect();
        p.add(egui::Shape::line(
            pts,
            Stroke::new(2.4_f32, Color32::from_rgb(86, 188, 242)),
        ));

        // Inner radius marker
        let ir_x = g.left() + (state.asset.inner_radius_m / max_d).clamp(0.0, 1.0) * g.width();
        p.line_segment(
            [Pos2::new(ir_x, g.top()), Pos2::new(ir_x, g.bottom())],
            Stroke::new(1.5_f32, Color32::from_rgb(102, 224, 132)),
        );

        if resp.dragged() || resp.clicked() {
            if let Some(mp) = resp.interact_pointer_pos() {
                let t = ((mp.x - g.left()) / g.width().max(1.0)).clamp(0.0, 1.0);
                state.preview_distance_m = t * max_d;
            }
        }
        let pd = state.preview_distance_m.clamp(0.0, max_d);
        let pg = state.asset.evaluate_gain(pd);
        let pp = Pos2::new(
            g.left() + (pd / max_d) * g.width(),
            g.bottom() - pg * g.height(),
        );
        p.circle_filled(pp, 5.5, Color32::from_rgb(252, 206, 72));
        p.text(
            pp + Vec2::new(10.0, -10.0),
            Align2::LEFT_CENTER,
            format!("{:.1}m -> {:.0}%", pd, pg * 100.0),
            FontId::proportional(11.0),
            Color32::WHITE,
        );

        ui.separator();

        // RIGHT: Sound Attenuation Settings
        ui.vertical(|ui| {
            ui.set_width(right_w);
            ui.strong("📡 Attenuation Settings");
            ui.separator();
            ui.horizontal(|ui| {
                ui.small("Name:");
                ui.text_edit_singleline(&mut state.asset.name);
            });
            egui::ComboBox::from_id_salt("att_falloff_model")
                .selected_text(format!("Falloff: {}", state.asset.falloff_model))
                .show_ui(ui, |ui| {
                    for m in ["Logarithmic", "Linear", "Inverse", "LogReverse"] {
                        ui.selectable_value(&mut state.asset.falloff_model, m.to_string(), m);
                    }
                });
            ui.add(
                egui::Slider::new(&mut state.asset.inner_radius_m, 0.2..=40.0)
                    .text("Inner Radius (m)"),
            );
            ui.add(
                egui::Slider::new(&mut state.asset.falloff_distance_m, 1.0..=150.0)
                    .text("Falloff Dist (m)"),
            );
            ui.separator();
            ui.checkbox(&mut state.asset.spatialize_3d, "Enable 3D Spatialization");
            ui.checkbox(
                &mut state.asset.enable_occlusion_lpf,
                "Occlusion Low-Pass Filter",
            );
            ui.add(
                egui::Slider::new(&mut state.asset.occlusion_cutoff_hz, 200.0..=8000.0)
                    .logarithmic(true)
                    .text("Occlusion Hz"),
            );
            ui.checkbox(
                &mut state.asset.air_absorption,
                "Air Absorption HF Roll-off",
            );
            ui.add(
                egui::Slider::new(&mut state.asset.reverb_send_level, 0.0..=1.0)
                    .text("Reverb Send"),
            );
        });
    });
}
