//! Interactive Unreal Engine 5-Style MetaSound Modular Audio Node Editor.
//! Features:
//! - Patch Library (9+ built-in procedural presets + create custom patches)
//! - Submix Bus Mixer (Master, SFX, Music, Ambient, UI, Voice) with live WASAPI VU meters
//! - Interactive draggable DSP Node Canvas with Bezier patch cables, Pan/Zoom & pin wiring
//! - Live Rendered Waveform Oscilloscope + 1-click WASAPI Audition & .WAV Export
//! - Full Node Parameter Inspector for all 24+ DSP nodes.

use egui::{Color32, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use engine_audio::{
    export_wav, AudioBus, DspNodeKind, LiveAudioMixer, MetaSoundPatch, SoundNodeId, SoundPinType,
};
use std::collections::HashMap;
use std::path::PathBuf;

pub struct MetaSoundGraphViewState {
    pub patches: Vec<MetaSoundPatch>,
    pub active_idx: usize,
    pub selected_node: Option<SoundNodeId>,
    pub pan: Vec2,
    pub zoom: f32,
    pub dragging_node: Option<SoundNodeId>,
    pub wiring_from: Option<(SoundNodeId, String)>,
    pub waveform_preview: Vec<f32>,
    pub status_msg: String,
    pub new_patch_name: String,
}

impl Default for MetaSoundGraphViewState {
    fn default() -> Self {
        let patches = MetaSoundPatch::default_library();
        let preview = patches
            .first()
            .map(|p| p.render_stereo(44_100, &HashMap::new()).waveform_preview(160))
            .unwrap_or_default();
        Self {
            patches,
            active_idx: 0,
            selected_node: None,
            pan: Vec2::new(20.0, 20.0),
            zoom: 1.0,
            dragging_node: None,
            wiring_from: None,
            waveform_preview: preview,
            status_msg: "Ready — Click ▶ Audition to hear live WASAPI synthesis!".into(),
            new_patch_name: "MS_Custom_Patch".into(),
        }
    }
}

fn node_header_color(kind: &DspNodeKind) -> Color32 {
    match kind.category() {
        "Generator" => Color32::from_rgb(28, 138, 168),
        "Envelope / Mod" => Color32::from_rgb(184, 130, 32),
        "Filter" => Color32::from_rgb(46, 102, 196),
        "Time / Space FX" => Color32::from_rgb(128, 66, 186),
        "Dynamics / FX" => Color32::from_rgb(186, 68, 68),
        _ => Color32::from_rgb(46, 148, 86),
    }
}

fn pin_color(pt: SoundPinType) -> Color32 {
    match pt {
        SoundPinType::Audio => Color32::from_rgb(56, 218, 224),
        SoundPinType::Float => Color32::from_rgb(122, 224, 96),
        SoundPinType::Trigger => Color32::WHITE,
    }
}

pub fn draw_metasound_graph_view(
    ui: &mut egui::Ui,
    state: &mut MetaSoundGraphViewState,
    mixer: &LiveAudioMixer,
    samples_lib: &HashMap<String, Vec<f32>>,
) {
    if state.patches.is_empty() {
        state.patches = MetaSoundPatch::default_library();
    }
    state.active_idx = state.active_idx.min(state.patches.len() - 1);

    // ==================== 1. TOP TRANSPORT & METERING BAR ====================
    let mut trigger_audition = false;
    let mut trigger_export = false;
    let mut spawn_node_kind: Option<(&'static str, DspNodeKind)> = None;

    ui.horizontal_wrapped(|ui| {
        if ui
            .add(egui::Button::new("▶ Audition").fill(Color32::from_rgb(38, 152, 78)))
            .clicked()
        {
            trigger_audition = true;
        }
        if ui
            .add(egui::Button::new("■ Stop").fill(Color32::from_rgb(168, 52, 52)))
            .clicked()
        {
            mixer.stop_all();
            state.status_msg = "Stopped all active voices.".into();
        }
        if ui.button("💾 Export .WAV").clicked() {
            trigger_export = true;
        }

        ui.menu_button("+ Add DSP Node", |ui| {
            ui.menu_button("Generators", |ui| {
                if ui.button("Sine Oscillator").clicked() {
                    spawn_node_kind = Some(("Sine Osc", DspNodeKind::SineOsc { freq_hz: 220.0, gain: 0.5 }));
                    ui.close_menu();
                }
                if ui.button("Saw Oscillator").clicked() {
                    spawn_node_kind = Some(("Saw Osc", DspNodeKind::SawOsc { freq_hz: 220.0, gain: 0.45 }));
                    ui.close_menu();
                }
                if ui.button("Square Oscillator").clicked() {
                    spawn_node_kind = Some(("Square Osc", DspNodeKind::SquareOsc { freq_hz: 220.0, duty: 0.5, gain: 0.4 }));
                    ui.close_menu();
                }
                if ui.button("Triangle Oscillator").clicked() {
                    spawn_node_kind = Some(("Triangle Osc", DspNodeKind::TriangleOsc { freq_hz: 220.0, gain: 0.5 }));
                    ui.close_menu();
                }
                if ui.button("SuperSaw (7-Voice Detuned)").clicked() {
                    spawn_node_kind = Some(("SuperSaw", DspNodeKind::SuperSaw { freq_hz: 110.0, detune_cents: 18.0, voices: 7, gain: 0.55 }));
                    ui.close_menu();
                }
                if ui.button("FM Synthesizer").clicked() {
                    spawn_node_kind = Some(("FM Synth", DspNodeKind::FmSynth { carrier_hz: 220.0, mod_hz: 110.0, mod_index: 3.0, gain: 0.5 }));
                    ui.close_menu();
                }
                if ui.button("Pitch Envelope (Kick/Laser)").clicked() {
                    spawn_node_kind = Some(("Pitch Env", DspNodeKind::PitchEnvelope { start_hz: 600.0, end_hz: 60.0, decay_s: 0.2, gain: 0.7 }));
                    ui.close_menu();
                }
                if ui.button("White Noise").clicked() {
                    spawn_node_kind = Some(("White Noise", DspNodeKind::WhiteNoise { gain: 0.35, seed: 1337 }));
                    ui.close_menu();
                }
                if ui.button("Pink Noise").clicked() {
                    spawn_node_kind = Some(("Pink Noise", DspNodeKind::PinkNoise { gain: 0.5, seed: 777 }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Envelope / Modulation", |ui| {
                if ui.button("ADSR Envelope").clicked() {
                    spawn_node_kind = Some(("ADSR", DspNodeKind::AdsrEnvelope { attack_s: 0.01, decay_s: 0.25, sustain: 0.5, release_s: 0.2 }));
                    ui.close_menu();
                }
                if ui.button("LFO Modulator").clicked() {
                    spawn_node_kind = Some(("LFO", DspNodeKind::Lfo { rate_hz: 4.0, depth: 80.0, center: 440.0 }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Filters (Biquad)", |ui| {
                if ui.button("Biquad LowPass").clicked() {
                    spawn_node_kind = Some(("LowPass", DspNodeKind::BiquadLowPass { cutoff_hz: 1800.0, q: 0.85 }));
                    ui.close_menu();
                }
                if ui.button("Biquad HighPass").clicked() {
                    spawn_node_kind = Some(("HighPass", DspNodeKind::BiquadHighPass { cutoff_hz: 320.0, q: 0.707 }));
                    ui.close_menu();
                }
                if ui.button("Biquad BandPass").clicked() {
                    spawn_node_kind = Some(("BandPass", DspNodeKind::BiquadBandPass { center_hz: 900.0, q: 1.5 }));
                    ui.close_menu();
                }
                if ui.button("Comb Filter").clicked() {
                    spawn_node_kind = Some(("Comb Filter", DspNodeKind::CombFilter { delay_ms: 14.0, feedback: 0.65, wet: 0.5 }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Time / Space FX", |ui| {
                if ui.button("Schroeder Reverb").clicked() {
                    spawn_node_kind = Some(("Reverb", DspNodeKind::SchroederReverb { room_size: 0.75, damping: 0.35, wet: 0.45 }));
                    ui.close_menu();
                }
                if ui.button("Stereo Delay").clicked() {
                    spawn_node_kind = Some(("Stereo Delay", DspNodeKind::StereoDelay { delay_l_ms: 180.0, delay_r_ms: 240.0, feedback: 0.42, wet: 0.35 }));
                    ui.close_menu();
                }
                if ui.button("Stereo Chorus").clicked() {
                    spawn_node_kind = Some(("Chorus", DspNodeKind::Chorus { rate_hz: 0.8, depth_ms: 4.0, wet: 0.45 }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Dynamics / FX", |ui| {
                if ui.button("Soft Clipper (Overdrive)").clicked() {
                    spawn_node_kind = Some(("Soft Clipper", DspNodeKind::SoftClipper { drive: 3.5, mix: 0.65 }));
                    ui.close_menu();
                }
                if ui.button("BitCrusher (Retro PS1)").clicked() {
                    spawn_node_kind = Some(("BitCrusher", DspNodeKind::BitCrusher { bits: 6, downsample: 4 }));
                    ui.close_menu();
                }
                if ui.button("Compressor").clicked() {
                    spawn_node_kind = Some(("Compressor", DspNodeKind::Compressor { threshold_db: -12.0, ratio: 4.0, makeup_db: 3.0 }));
                    ui.close_menu();
                }
                if ui.button("Ring Modulator").clicked() {
                    spawn_node_kind = Some(("Ring Mod", DspNodeKind::RingModulator { freq_hz: 45.0, mix: 0.5 }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Routing / Output", |ui| {
                if ui.button("4-Ch Audio Mixer").clicked() {
                    spawn_node_kind = Some(("Audio Mixer", DspNodeKind::AudioMixer { gain_a: 0.8, gain_b: 0.8, gain_c: 0.5, gain_d: 0.5 }));
                    ui.close_menu();
                }
                if ui.button("Stereo Panner").clicked() {
                    spawn_node_kind = Some(("Panner", DspNodeKind::StereoPanner { pan: 0.0 }));
                    ui.close_menu();
                }
                if ui.button("Gain").clicked() {
                    spawn_node_kind = Some(("Gain", DspNodeKind::Gain { gain: 1.0 }));
                    ui.close_menu();
                }
                if ui.button("Stereo Output").clicked() {
                    spawn_node_kind = Some(("Stereo Output", DspNodeKind::AudioOutput { master_gain: 0.85 }));
                    ui.close_menu();
                }
            });
        });

        ui.separator();
        {
            let patch = &mut state.patches[state.active_idx];
            ui.label("Dur(s):");
            ui.add(egui::DragValue::new(&mut patch.duration_s).speed(0.05).range(0.08..=10.0));
            egui::ComboBox::from_id_salt("ms_bus_combo")
                .selected_text(format!("Bus: {}", patch.bus.label()))
                .width(90.0)
                .show_ui(ui, |ui| {
                    for b in AudioBus::ALL {
                        ui.selectable_value(&mut patch.bus, b, b.label());
                    }
                });
        }

        ui.separator();
        let (pl, pr) = mixer.peaks();
        ui.small(format!("Voices: {} | VU L:{:.0}% R:{:.0}%", mixer.active_voice_count(), pl * 100.0, pr * 100.0));
    });

    if let Some((title, kind)) = spawn_node_kind {
        let patch = &mut state.patches[state.active_idx];
        let x = 140.0 + (patch.nodes.len() as f32 * 35.0) % 450.0;
        let y = 80.0 + (patch.nodes.len() as f32 * 25.0) % 240.0;
        let id = patch.add_node(title, [x, y], kind);
        state.selected_node = Some(id);
    }

    if trigger_audition {
        let patch = &state.patches[state.active_idx];
        let buf = mixer.play_patch(patch, samples_lib, 1.0, 1.0);
        state.waveform_preview = buf.waveform_preview(160);
        state.status_msg = format!(
            "▶ Playing '{}' ({:.2}s, {} nodes, peak {:.0}%)",
            patch.name,
            patch.duration_s,
            patch.nodes.len(),
            buf.peak_l.max(buf.peak_r) * 100.0
        );
    }

    if trigger_export {
        let patch = &state.patches[state.active_idx];
        let buf = patch.render_stereo(mixer.sample_rate, samples_lib);
        let out_path = PathBuf::from("audio_exports").join(format!("{}.wav", patch.name));
        match export_wav(&buf, &out_path) {
            Ok(()) => state.status_msg = format!("✓ Exported stereo WAV -> {}", out_path.display()),
            Err(e) => state.status_msg = format!("✗ WAV Export failed: {}", e),
        }
    }

    // ==================== 2. WAVEFORM OSCILLOSCOPE STRIP ====================
    let (wave_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
    let wp = ui.painter_at(wave_rect);
    wp.rect_filled(wave_rect, Rounding::same(3.0), Color32::from_rgb(14, 18, 24));
    let mid_y = wave_rect.center().y;
    wp.line_segment(
        [Pos2::new(wave_rect.left(), mid_y), Pos2::new(wave_rect.right(), mid_y)],
        Stroke::new(1.0_f32, Color32::from_rgb(38, 48, 62)),
    );
    if state.waveform_preview.len() >= 2 {
        let n = state.waveform_preview.len();
        let dx = wave_rect.width() / (n - 1) as f32;
        let pts: Vec<Pos2> = state
            .waveform_preview
            .iter()
            .enumerate()
            .map(|(i, &s)| Pos2::new(wave_rect.left() + i as f32 * dx, mid_y - s.clamp(-1.0, 1.0) * (wave_rect.height() * 0.44)))
            .collect();
        wp.add(egui::Shape::line(pts, Stroke::new(1.5_f32, Color32::from_rgb(56, 218, 224))));
    }
    ui.small(&state.status_msg);
    ui.separator();

    // ==================== 3. MAIN 3-COLUMN METASOUND WORKSPACE ====================
    let avail = ui.available_size();
    ui.horizontal_top(|ui| {
        // LEFT COLUMN: Patch Library + Exposed Params + Submix Bus Mixer
        ui.vertical(|ui| {
            ui.set_width(210.0);
            ui.set_min_height(avail.y - 8.0);
            ui.strong("MetaSound Patches");
            egui::ScrollArea::vertical().id_salt("ms_patch_list").max_height(175.0).show(ui, |ui| {
                let mut switched = false;
                for (i, p) in state.patches.iter().enumerate() {
                    if ui.selectable_label(state.active_idx == i, format!("🎵 {}", p.name)).clicked() {
                        state.active_idx = i;
                        state.selected_node = None;
                        switched = true;
                    }
                }
                if switched {
                    let buf = state.patches[state.active_idx].render_stereo(mixer.sample_rate, samples_lib);
                    state.waveform_preview = buf.waveform_preview(160);
                }
            });
            ui.horizontal(|ui| {
                ui.add_sized([130.0, 20.0], egui::TextEdit::singleline(&mut state.new_patch_name));
                if ui.button("+ New").clicked() {
                    let mut np = MetaSoundPatch::new(state.new_patch_name.clone(), AudioBus::Sfx, 0.8);
                    let osc = np.add_node("Sine Osc", [40.0, 60.0], DspNodeKind::SineOsc { freq_hz: 330.0, gain: 0.6 });
                    let env = np.add_node("ADSR", [260.0, 60.0], DspNodeKind::AdsrEnvelope { attack_s: 0.01, decay_s: 0.3, sustain: 0.2, release_s: 0.2 });
                    let out = np.add_node("Stereo Output", [480.0, 60.0], DspNodeKind::AudioOutput { master_gain: 0.85 });
                    np.connect(osc, "out", env, "in");
                    np.connect(env, "out", out, "in");
                    state.patches.push(np);
                    state.active_idx = state.patches.len() - 1;
                    state.selected_node = None;
                }
            });

            ui.separator();
            ui.strong("Exposed Parameters");
            let mut param_changed = false;
            {
                let patch = &mut state.patches[state.active_idx];
                if patch.params.is_empty() {
                    ui.small("(No exposed params)");
                } else {
                    for p in &mut patch.params {
                        ui.horizontal(|ui| {
                            ui.small(&p.name);
                            if ui.add(egui::Slider::new(&mut p.value, p.min..=p.max).suffix(&p.unit)).changed() {
                                param_changed = true;
                            }
                        });
                    }
                }
            }
            if param_changed {
                let buf = state.patches[state.active_idx].render_stereo(mixer.sample_rate, samples_lib);
                state.waveform_preview = buf.waveform_preview(160);
            }

            ui.separator();
            ui.strong("Submix Bus Mixer");
            for bus in AudioBus::ALL {
                let mut bs = mixer.get_bus(bus);
                ui.horizontal(|ui| {
                    ui.small(format!("{:<7}", bus.label()));
                    let mut changed = ui.add(egui::Slider::new(&mut bs.gain, 0.0..=1.5).show_value(false)).changed();
                    if ui.small_button(if bs.muted { "🔇" } else { "🔊" }).clicked() {
                        bs.muted = !bs.muted;
                        changed = true;
                    }
                    if changed {
                        mixer.set_bus(bus, bs.gain, bs.muted);
                    }
                });
            }
        });

        ui.separator();

        // CENTER COLUMN: Interactive MetaSound DAG Node Canvas
        let canvas_w = (avail.x - 460.0).max(260.0);
        let canvas_h = (avail.y - 12.0).max(240.0);
        let (canvas_rect, canvas_resp) = ui.allocate_exact_size(Vec2::new(canvas_w, canvas_h), Sense::click_and_drag());
        let painter = ui.painter_at(canvas_rect);

        // Background + UE5 grid
        painter.rect_filled(canvas_rect, Rounding::same(4.0), Color32::from_rgb(18, 20, 24));
        let grid_step = 24.0 * state.zoom;
        let ox = canvas_rect.left() + (state.pan.x % grid_step);
        let oy = canvas_rect.top() + (state.pan.y % grid_step);
        let mut gx = ox;
        while gx < canvas_rect.right() {
            painter.line_segment([Pos2::new(gx, canvas_rect.top()), Pos2::new(gx, canvas_rect.bottom())], Stroke::new(1.0_f32, Color32::from_rgb(28, 31, 38)));
            gx += grid_step;
        }
        let mut gy = oy;
        while gy < canvas_rect.bottom() {
            painter.line_segment([Pos2::new(canvas_rect.left(), gy), Pos2::new(canvas_rect.right(), gy)], Stroke::new(1.0_f32, Color32::from_rgb(28, 31, 38)));
            gy += grid_step;
        }

        // Pan & Zoom
        if canvas_resp.dragged_by(egui::PointerButton::Middle) || canvas_resp.dragged_by(egui::PointerButton::Secondary) {
            state.pan += canvas_resp.drag_delta();
        }
        if canvas_resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                state.zoom = (state.zoom * (1.0 + scroll * 0.0015)).clamp(0.55, 1.6);
            }
        }

        let to_screen = |p: [f32; 2], pan: Vec2, zoom: f32| -> Pos2 {
            Pos2::new(canvas_rect.left() + pan.x + p[0] * zoom, canvas_rect.top() + pan.y + p[1] * zoom)
        };

        let patch = &mut state.patches[state.active_idx];
        let node_w = 165.0 * state.zoom;
        let header_h = 24.0 * state.zoom;
        let pin_h = 20.0 * state.zoom;

        // Compute pin screen positions
        let mut out_pin_pos: HashMap<(SoundNodeId, String), (Pos2, SoundPinType)> = HashMap::new();
        let mut in_pin_pos: HashMap<(SoundNodeId, String), (Pos2, SoundPinType)> = HashMap::new();
        let mut node_rects: HashMap<SoundNodeId, Rect> = HashMap::new();

        for (id, node) in &patch.nodes {
            let (ins, outs) = node.kind.pins();
            let rows = ins.len().max(outs.len()).max(1);
            let h = header_h + (rows as f32) * pin_h + 10.0 * state.zoom;
            let tl = to_screen(node.position, state.pan, state.zoom);
            let rect = Rect::from_min_size(tl, Vec2::new(node_w, h));
            node_rects.insert(*id, rect);
            for (idx, p) in ins.iter().enumerate() {
                let py = tl.y + header_h + (idx as f32 + 0.5) * pin_h + 4.0 * state.zoom;
                in_pin_pos.insert((*id, p.name.to_string()), (Pos2::new(tl.x + 8.0 * state.zoom, py), p.pin_type));
            }
            for (idx, p) in outs.iter().enumerate() {
                let py = tl.y + header_h + (idx as f32 + 0.5) * pin_h + 4.0 * state.zoom;
                out_pin_pos.insert((*id, p.name.to_string()), (Pos2::new(tl.x + node_w - 8.0 * state.zoom, py), p.pin_type));
            }
        }

        // Draw Bezier patch cables
        for link in &patch.links {
            if let (Some(&(p0, pt)), Some(&(p1, _))) = (
                out_pin_pos.get(&(link.from_node, link.from_pin.clone())),
                in_pin_pos.get(&(link.to_node, link.to_pin.clone())),
            ) {
                let ctrl = ((p1.x - p0.x).abs() * 0.45).max(35.0 * state.zoom);
                let bezier = egui::epaint::CubicBezierShape::from_points_stroke(
                    [p0, Pos2::new(p0.x + ctrl, p0.y), Pos2::new(p1.x - ctrl, p1.y), p1],
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(2.2_f32, pin_color(pt)),
                );
                painter.add(bezier);
            }
        }

        // Draw live wire preview while connecting
        if let Some((from_id, ref from_pin)) = state.wiring_from {
            if let (Some(&(p0, pt)), Some(mouse)) = (out_pin_pos.get(&(from_id, from_pin.clone())), ui.ctx().pointer_latest_pos()) {
                painter.line_segment([p0, mouse], Stroke::new(2.0_f32, pin_color(pt)));
            }
        }

        // Draw DSP Nodes & handle interaction
        let ptr_pos = ui.ctx().pointer_latest_pos();
        let primary_down = ui.input(|i| i.pointer.primary_down());
        let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
        let primary_released = ui.input(|i| i.pointer.primary_released());
        let drag_delta = ui.input(|i| i.pointer.delta());

        let node_ids: Vec<SoundNodeId> = patch.nodes.keys().copied().collect();
        for id in node_ids {
            let Some(rect) = node_rects.get(&id).copied() else { continue };
            let Some(node) = patch.nodes.get(&id).cloned() else { continue };
            let is_sel = state.selected_node == Some(id);

            painter.rect_filled(rect, Rounding::same(6.0), Color32::from_rgb(30, 34, 42));
            let hdr = Rect::from_min_size(rect.min, Vec2::new(rect.width(), header_h));
            painter.rect_filled(hdr, Rounding { nw: 6.0, ne: 6.0, sw: 0.0, se: 0.0 }, node_header_color(&node.kind));
            painter.rect_stroke(
                rect,
                Rounding::same(6.0),
                Stroke::new(if is_sel { 2.0_f32 } else { 1.0_f32 }, if is_sel { Color32::from_rgb(255, 210, 72) } else { Color32::from_rgb(60, 66, 78) }),
            );
            painter.text(
                hdr.left_center() + Vec2::new(8.0 * state.zoom, 0.0),
                egui::Align2::LEFT_CENTER,
                &node.title,
                egui::FontId::proportional(11.5 * state.zoom),
                Color32::WHITE,
            );

            let (ins, outs) = node.kind.pins();
            for p in &ins {
                if let Some(&(pp, pt)) = in_pin_pos.get(&(id, p.name.to_string())) {
                    painter.circle_filled(pp, 4.5 * state.zoom, pin_color(pt));
                    painter.text(pp + Vec2::new(8.0 * state.zoom, 0.0), egui::Align2::LEFT_CENTER, p.label, egui::FontId::proportional(10.0 * state.zoom), Color32::LIGHT_GRAY);
                }
            }
            for p in &outs {
                if let Some(&(pp, pt)) = out_pin_pos.get(&(id, p.name.to_string())) {
                    painter.circle_filled(pp, 4.5 * state.zoom, pin_color(pt));
                    painter.text(pp - Vec2::new(8.0 * state.zoom, 0.0), egui::Align2::RIGHT_CENTER, p.label, egui::FontId::proportional(10.0 * state.zoom), Color32::LIGHT_GRAY);
                }
            }

            if primary_pressed {
                if let Some(mp) = ptr_pos {
                    // Check output pins first for wiring
                    let mut started_wire = false;
                    for p in &outs {
                        if let Some(&(pp, _)) = out_pin_pos.get(&(id, p.name.to_string())) {
                            if pp.distance(mp) <= 10.0 * state.zoom {
                                state.wiring_from = Some((id, p.name.to_string()));
                                started_wire = true;
                                break;
                            }
                        }
                    }
                    if !started_wire && rect.contains(mp) {
                        state.selected_node = Some(id);
                        state.dragging_node = Some(id);
                    }
                }
            }
        }

        if primary_down {
            if let Some(drag_id) = state.dragging_node {
                if let Some(node) = patch.nodes.get_mut(&drag_id) {
                    node.position[0] += drag_delta.x / state.zoom;
                    node.position[1] += drag_delta.y / state.zoom;
                }
            }
        }
        if primary_released {
            if let (Some((from_id, from_pin)), Some(mp)) = (state.wiring_from.take(), ptr_pos) {
                for ((to_id, to_pin), &(pp, _)) in &in_pin_pos {
                    if pp.distance(mp) <= 12.0 * state.zoom {
                        patch.connect(from_id, &from_pin, *to_id, to_pin);
                        break;
                    }
                }
            }
            state.dragging_node = None;
        }

        ui.separator();

        // RIGHT COLUMN: Selected DSP Node Parameter Inspector
        ui.vertical(|ui| {
            ui.set_width(225.0);
            ui.strong("DSP Node Inspector");
            ui.separator();
            let mut delete_sel = false;
            if let Some(sel_id) = state.selected_node {
                if let Some(node) = patch.nodes.get_mut(&sel_id) {
                    ui.label(format!("{} ({})", node.title, node.kind.category()));
                    ui.add_space(4.0);
                    match &mut node.kind {
                        DspNodeKind::SineOsc { freq_hz, gain }
                        | DspNodeKind::SawOsc { freq_hz, gain }
                        | DspNodeKind::TriangleOsc { freq_hz, gain } => {
                            ui.add(egui::Slider::new(freq_hz, 20.0..=4000.0).text("Freq Hz"));
                            ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"));
                        }
                        DspNodeKind::SquareOsc { freq_hz, duty, gain } => {
                            ui.add(egui::Slider::new(freq_hz, 20.0..=4000.0).text("Freq Hz"));
                            ui.add(egui::Slider::new(duty, 0.05..=0.95).text("Duty"));
                            ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"));
                        }
                        DspNodeKind::SuperSaw { freq_hz, detune_cents, voices, gain } => {
                            ui.add(egui::Slider::new(freq_hz, 30.0..=1200.0).text("Freq Hz"));
                            ui.add(egui::Slider::new(detune_cents, 0.0..=60.0).text("Detune"));
                            ui.add(egui::Slider::new(voices, 2..=7).text("Voices"));
                            ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"));
                        }
                        DspNodeKind::WhiteNoise { gain, .. } | DspNodeKind::PinkNoise { gain, .. } => {
                            ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"));
                        }
                        DspNodeKind::FmSynth { carrier_hz, mod_hz, mod_index, gain } => {
                            ui.add(egui::Slider::new(carrier_hz, 20.0..=2000.0).text("Carrier"));
                            ui.add(egui::Slider::new(mod_hz, 1.0..=2000.0).text("Mod Hz"));
                            ui.add(egui::Slider::new(mod_index, 0.0..=12.0).text("Index"));
                            ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"));
                        }
                        DspNodeKind::PitchEnvelope { start_hz, end_hz, decay_s, gain } => {
                            ui.add(egui::Slider::new(start_hz, 40.0..=4000.0).text("Start Hz"));
                            ui.add(egui::Slider::new(end_hz, 20.0..=1000.0).text("End Hz"));
                            ui.add(egui::Slider::new(decay_s, 0.01..=1.5).text("Decay s"));
                            ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"));
                        }
                        DspNodeKind::AdsrEnvelope { attack_s, decay_s, sustain, release_s } => {
                            ui.add(egui::Slider::new(attack_s, 0.001..=2.0).text("Attack"));
                            ui.add(egui::Slider::new(decay_s, 0.005..=2.0).text("Decay"));
                            ui.add(egui::Slider::new(sustain, 0.0..=1.0).text("Sustain"));
                            ui.add(egui::Slider::new(release_s, 0.005..=2.0).text("Release"));
                        }
                        DspNodeKind::Lfo { rate_hz, depth, center } => {
                            ui.add(egui::Slider::new(rate_hz, 0.1..=25.0).text("Rate Hz"));
                            ui.add(egui::Slider::new(depth, 0.0..=500.0).text("Depth"));
                            ui.add(egui::Slider::new(center, 0.0..=2000.0).text("Center"));
                        }
                        DspNodeKind::BiquadLowPass { cutoff_hz, q }
                        | DspNodeKind::BiquadHighPass { cutoff_hz, q } => {
                            ui.add(egui::Slider::new(cutoff_hz, 30.0..=14000.0).logarithmic(true).text("Cutoff"));
                            ui.add(egui::Slider::new(q, 0.2..=8.0).text("Q"));
                        }
                        DspNodeKind::BiquadBandPass { center_hz, q } => {
                            ui.add(egui::Slider::new(center_hz, 50.0..=10000.0).logarithmic(true).text("Center"));
                            ui.add(egui::Slider::new(q, 0.2..=8.0).text("Q"));
                        }
                        DspNodeKind::CombFilter { delay_ms, feedback, wet } => {
                            ui.add(egui::Slider::new(delay_ms, 1.0..=60.0).text("Delay ms"));
                            ui.add(egui::Slider::new(feedback, -0.9..=0.9).text("Feedback"));
                            ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"));
                        }
                        DspNodeKind::StereoDelay { delay_l_ms, delay_r_ms, feedback, wet } => {
                            ui.add(egui::Slider::new(delay_l_ms, 10.0..=600.0).text("Delay L"));
                            ui.add(egui::Slider::new(delay_r_ms, 10.0..=600.0).text("Delay R"));
                            ui.add(egui::Slider::new(feedback, 0.0..=0.9).text("Feedback"));
                            ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"));
                        }
                        DspNodeKind::SchroederReverb { room_size, damping, wet } => {
                            ui.add(egui::Slider::new(room_size, 0.1..=0.98).text("Room"));
                            ui.add(egui::Slider::new(damping, 0.05..=0.9).text("Damp"));
                            ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"));
                        }
                        DspNodeKind::Chorus { rate_hz, depth_ms, wet } => {
                            ui.add(egui::Slider::new(rate_hz, 0.1..=6.0).text("Rate"));
                            ui.add(egui::Slider::new(depth_ms, 0.5..=12.0).text("Depth"));
                            ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet"));
                        }
                        DspNodeKind::SoftClipper { drive, mix } => {
                            ui.add(egui::Slider::new(drive, 1.0..=16.0).text("Drive"));
                            ui.add(egui::Slider::new(mix, 0.0..=1.0).text("Mix"));
                        }
                        DspNodeKind::BitCrusher { bits, downsample } => {
                            ui.add(egui::Slider::new(bits, 2..=16).text("Bits"));
                            ui.add(egui::Slider::new(downsample, 1..=16).text("Downsample"));
                        }
                        DspNodeKind::Compressor { threshold_db, ratio, makeup_db } => {
                            ui.add(egui::Slider::new(threshold_db, -36.0..=0.0).text("Thresh dB"));
                            ui.add(egui::Slider::new(ratio, 1.0..=12.0).text("Ratio"));
                            ui.add(egui::Slider::new(makeup_db, 0.0..=12.0).text("Makeup dB"));
                        }
                        DspNodeKind::RingModulator { freq_hz, mix } => {
                            ui.add(egui::Slider::new(freq_hz, 1.0..=600.0).text("Mod Hz"));
                            ui.add(egui::Slider::new(mix, 0.0..=1.0).text("Mix"));
                        }
                        DspNodeKind::AudioMixer { gain_a, gain_b, gain_c, gain_d } => {
                            ui.add(egui::Slider::new(gain_a, 0.0..=1.5).text("In A"));
                            ui.add(egui::Slider::new(gain_b, 0.0..=1.5).text("In B"));
                            ui.add(egui::Slider::new(gain_c, 0.0..=1.5).text("In C"));
                            ui.add(egui::Slider::new(gain_d, 0.0..=1.5).text("In D"));
                        }
                        DspNodeKind::StereoPanner { pan } => {
                            ui.add(egui::Slider::new(pan, -1.0..=1.0).text("Pan L/R"));
                        }
                        DspNodeKind::Gain { gain } => {
                            ui.add(egui::Slider::new(gain, 0.0..=2.0).text("Gain"));
                        }
                        DspNodeKind::AudioOutput { master_gain } => {
                            ui.add(egui::Slider::new(master_gain, 0.0..=1.5).text("Master"));
                        }
                        DspNodeKind::WavePlayer { sample_name, pitch_ratio, looping, gain } => {
                            ui.text_edit_singleline(sample_name);
                            ui.add(egui::Slider::new(pitch_ratio, 0.25..=4.0).text("Pitch"));
                            ui.checkbox(looping, "Looping");
                            ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain"));
                        }
                        DspNodeKind::ParamInput { param_name } => {
                            ui.text_edit_singleline(param_name);
                        }
                    }
                    ui.add_space(8.0);
                    if ui.button("🗑 Delete Selected Node").clicked() {
                        delete_sel = true;
                    }
                }
            } else {
                ui.small("Select any DSP node on the canvas to edit its parameters live.");
            }
            if delete_sel {
                if let Some(sel_id) = state.selected_node.take() {
                    patch.remove_node(sel_id);
                }
            }
        });
    });
}

