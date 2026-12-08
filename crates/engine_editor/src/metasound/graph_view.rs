//! Interactive Unreal Engine 5-Style MetaSound Audio Middleware Workstation (`metasound/graph_view.rs`).
//! Layout (UE5 MetaSound Editor):
//! - Top UE5 Transport & Metering Toolbar (Audition, Stop, Save JSON, Export WAV, Auto-Layout, Bus, Duration, Live VU)
//! - Left Column ("Members"): Exposed Parameters (+ Add / + Drop ParamInput), Searchable Patch Library, Submix Bus Rack
//! - Center Column: Interactive DSP Node Canvas (46 nodes, Bezier cables, Pan/Zoom, Del/Ctrl+D/Space) + Live Stereo Oscilloscope
//! - Right Column: Top "Details" Inspector (all 46 DSP nodes) + Bottom Searchable "Palette (46 DSP Nodes)".

use super::palette::{category_accent_color, draw_metasound_palette_panel};
use egui::{Color32, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use engine_audio::{
    export_wav, AudioBus, DspNodeKind, LiveAudioMixer, MetaSoundParam, MetaSoundPatch, SoundNodeId,
    SoundPinType,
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
    pub palette_search: String,
    pub patch_search: String,
    pub new_param_name: String,
    pub new_param_min: f32,
    pub new_param_max: f32,
    pub last_peak_l: f32,
    pub last_peak_r: f32,
}

impl Default for MetaSoundGraphViewState {
    fn default() -> Self {
        let patches = MetaSoundPatch::default_library();
        let (preview, pl, pr) = patches
            .first()
            .map(|p| {
                let buf = p.render_stereo(44_100, &HashMap::new());
                (buf.waveform_preview(180), buf.peak_l, buf.peak_r)
            })
            .unwrap_or_default();
        Self {
            patches,
            active_idx: 0,
            selected_node: None,
            pan: Vec2::new(24.0, 24.0),
            zoom: 1.0,
            dragging_node: None,
            wiring_from: None,
            waveform_preview: preview,
            status_msg: "Ready — Click ▶ Audition (Space) for live WASAPI synthesis!".into(),
            new_patch_name: "MS_Custom_Patch".into(),
            palette_search: String::new(),
            patch_search: String::new(),
            new_param_name: "Intensity".into(),
            new_param_min: 0.0,
            new_param_max: 1.0,
            last_peak_l: pl,
            last_peak_r: pr,
        }
    }
}

fn pin_color(pt: SoundPinType) -> Color32 {
    match pt {
        SoundPinType::Audio => Color32::from_rgb(56, 218, 224),
        SoundPinType::Float => Color32::from_rgb(122, 224, 96),
        SoundPinType::Trigger => Color32::WHITE,
    }
}

fn linear_to_db(v: f32) -> f32 {
    if v <= 1e-5 {
        -60.0
    } else {
        (20.0 * v.log10()).clamp(-60.0, 6.0)
    }
}

fn auto_layout_patch(patch: &mut MetaSoundPatch) {
    let order = patch.compile_order();
    let mut depth: HashMap<SoundNodeId, usize> = HashMap::new();
    for &id in &order {
        let mut d = 0usize;
        for link in &patch.links {
            if link.to_node == id {
                if let Some(&src_d) = depth.get(&link.from_node) {
                    d = d.max(src_d + 1);
                }
            }
        }
        depth.insert(id, d);
    }
    let mut col_rows: HashMap<usize, usize> = HashMap::new();
    for &id in &order {
        let col = *depth.get(&id).unwrap_or(&0);
        let row = *col_rows.entry(col).or_insert(0);
        *col_rows.get_mut(&col).unwrap() += 1;
        if let Some(node) = patch.nodes.get_mut(&id) {
            node.position = [30.0 + col as f32 * 215.0, 35.0 + row as f32 * 135.0];
        }
    }
}

fn refresh_preview(
    state: &mut MetaSoundGraphViewState,
    sample_rate: u32,
    samples_lib: &HashMap<String, Vec<f32>>,
) {
    let buf = state.patches[state.active_idx].render_stereo(sample_rate, samples_lib);
    state.waveform_preview = buf.waveform_preview(180);
    state.last_peak_l = buf.peak_l;
    state.last_peak_r = buf.peak_r;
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

    let mut trigger_audition = false;
    let mut trigger_export_wav = false;
    let mut trigger_save_json = false;
    let mut trigger_auto_layout = false;
    let mut spawn_node_kind: Option<(String, DspNodeKind)> = None;
    let mut need_preview_refresh = false;

    // Keyboard shortcuts when not typing in a TextEdit
    let wants_kb = ui.ctx().wants_keyboard_input();
    if !wants_kb {
        if ui.input(|i| i.key_pressed(egui::Key::Space)) {
            trigger_audition = true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            if let Some(sel_id) = state.selected_node.take() {
                state.patches[state.active_idx].remove_node(sel_id);
                need_preview_refresh = true;
            }
        }
        if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::D)) {
            if let Some(sel_id) = state.selected_node {
                let patch = &mut state.patches[state.active_idx];
                if let Some(orig) = patch.nodes.get(&sel_id).cloned() {
                    let new_id = patch.add_node(
                        format!("{} Copy", orig.title),
                        [orig.position[0] + 35.0, orig.position[1] + 35.0],
                        orig.kind,
                    );
                    state.selected_node = Some(new_id);
                }
            }
        }
    }

    // ==================== 1. UE5 TOP TRANSPORT & METERING TOOLBAR ====================
    egui::Frame::none()
        .fill(Color32::from_rgb(24, 27, 33))
        .inner_margin(egui::Margin::symmetric(8.0, 5.0))
        .rounding(Rounding::same(4.0))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("▶ Audition").strong().color(Color32::WHITE))
                            .fill(Color32::from_rgb(36, 148, 76)),
                    )
                    .on_hover_text("Sintetizza e riproduci via WASAPI (Space)")
                    .clicked()
                {
                    trigger_audition = true;
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("■ Stop").strong().color(Color32::WHITE))
                            .fill(Color32::from_rgb(168, 50, 50)),
                    )
                    .on_hover_text("Ferma tutte le voci audio attive")
                    .clicked()
                {
                    mixer.stop_all();
                    state.status_msg = "Stopped all active voices.".into();
                }

                ui.separator();

                if ui
                    .button("💾 Save Patch")
                    .on_hover_text("Salva il patch MetaSound come JSON in assets/audio/")
                    .clicked()
                {
                    trigger_save_json = true;
                }
                if ui
                    .button("📤 Export .WAV")
                    .on_hover_text("Esporta il buffer stereo PCM a 16-bit in audio_exports/")
                    .clicked()
                {
                    trigger_export_wav = true;
                }
                if ui
                    .button("⚡ Auto-Layout")
                    .on_hover_text("Ordina automaticamente i nodi DSP da sinistra a destra")
                    .clicked()
                {
                    trigger_auto_layout = true;
                }

                ui.separator();

                {
                    let patch = &mut state.patches[state.active_idx];
                    ui.label(RichText::new("Dur:").small());
                    if ui
                        .add(
                            egui::DragValue::new(&mut patch.duration_s)
                                .speed(0.05)
                                .range(0.08..=12.0)
                                .suffix("s"),
                        )
                        .changed()
                    {
                        need_preview_refresh = true;
                    }
                    egui::ComboBox::from_id_salt("ms_bus_combo")
                        .selected_text(format!("Bus: {}", patch.bus.label()))
                        .width(88.0)
                        .show_ui(ui, |ui| {
                            for b in AudioBus::ALL {
                                ui.selectable_value(&mut patch.bus, b, b.label());
                            }
                        });
                    ui.checkbox(&mut patch.spatial_3d, "3D");
                }

                ui.separator();

                ui.small(format!("Zoom: {:.0}%", state.zoom * 100.0));
                if ui.small_button("1:1").on_hover_text("Reset Pan & Zoom").clicked() {
                    state.pan = Vec2::new(24.0, 24.0);
                    state.zoom = 1.0;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (pl, pr) = mixer.peaks();
                    let db_l = linear_to_db(pl.max(state.last_peak_l * 0.01));
                    let db_r = linear_to_db(pr.max(state.last_peak_r * 0.01));
                    let peak_col = if pl.max(pr) > 0.92 {
                        Color32::from_rgb(240, 72, 72)
                    } else if pl.max(pr) > 0.65 {
                        Color32::from_rgb(240, 198, 66)
                    } else {
                        Color32::from_rgb(82, 214, 128)
                    };
                    ui.label(
                        RichText::new(format!(
                            "Voices: {} | L:{:+.1}dB R:{:+.1}dB",
                            mixer.active_voice_count(),
                            db_l,
                            db_r
                        ))
                        .small()
                        .color(peak_col),
                    );
                });
            });
        });

    ui.add_space(4.0);

    if trigger_auto_layout {
        auto_layout_patch(&mut state.patches[state.active_idx]);
        state.pan = Vec2::new(24.0, 24.0);
        state.status_msg = "✓ Auto-arranged DSP graph topologically.".into();
    }

    if trigger_save_json {
        let patch = &state.patches[state.active_idx];
        let dir = PathBuf::from("assets").join("audio");
        let _ = std::fs::create_dir_all(&dir);
        let out_path = dir.join(format!("{}.metasound.json", patch.name));
        match serde_json::to_string_pretty(patch)
            .map_err(|e| e.to_string())
            .and_then(|j| std::fs::write(&out_path, j).map_err(|e| e.to_string()))
        {
            Ok(()) => state.status_msg = format!("✓ Saved MetaSound Patch -> {}", out_path.display()),
            Err(e) => state.status_msg = format!("✗ Save failed: {}", e),
        }
    }

    if trigger_export_wav {
        let patch = &state.patches[state.active_idx];
        let buf = patch.render_stereo(mixer.sample_rate, samples_lib);
        let out_path = PathBuf::from("audio_exports").join(format!("{}.wav", patch.name));
        match export_wav(&buf, &out_path) {
            Ok(()) => state.status_msg = format!("✓ Exported stereo WAV -> {}", out_path.display()),
            Err(e) => state.status_msg = format!("✗ WAV Export failed: {}", e),
        }
    }

    // ==================== 2. MAIN UE5 3-COLUMN WORKSTATION ====================
    let avail = ui.available_size();
    let left_w = 225.0;
    let right_w = 260.0;
    let center_w = (avail.x - left_w - right_w - 24.0).max(280.0);
    let col_h = (avail.y - 6.0).max(280.0);

    ui.horizontal_top(|ui| {
        // ==================== LEFT COLUMN: MEMBERS (PARAMS + PATCHES + SUBMIX) ====================
        ui.vertical(|ui| {
            ui.set_width(left_w);
            ui.set_min_height(col_h);

            // --- Exposed Parameters (UE5 MetaSound Inputs) ---
            ui.label(RichText::new("⚡ Exposed Inputs").strong().color(Color32::from_rgb(132, 224, 118)));
            ui.horizontal(|ui| {
                ui.add_sized(
                    [102.0, 19.0],
                    egui::TextEdit::singleline(&mut state.new_param_name).hint_text("Param name"),
                );
                ui.add(egui::DragValue::new(&mut state.new_param_min).speed(1.0).prefix("m:"));
                ui.add(egui::DragValue::new(&mut state.new_param_max).speed(1.0).prefix("M:"));
                if ui.small_button("+").on_hover_text("Aggiungi parametro esposto").clicked() {
                    let pname = state.new_param_name.trim().to_string();
                    if !pname.is_empty() {
                        let patch = &mut state.patches[state.active_idx];
                        if !patch.params.iter().any(|p| p.name == pname) {
                            let lo = state.new_param_min.min(state.new_param_max - 0.01);
                            let hi = state.new_param_max.max(lo + 0.01);
                            let mid = 0.5 * (lo + hi);
                            patch.params.push(MetaSoundParam::new(pname, mid, lo, hi, ""));
                        }
                    }
                }
            });

            let mut remove_param_idx: Option<usize> = None;
            egui::ScrollArea::vertical()
                .id_salt("ms_params_scroll")
                .max_height(110.0)
                .show(ui, |ui| {
                    let patch = &mut state.patches[state.active_idx];
                    if patch.params.is_empty() {
                        ui.small(RichText::new("(No exposed inputs)").weak());
                    } else {
                        for (idx, p) in patch.params.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                if ui
                                    .small_button("⤓")
                                    .on_hover_text("Crea nodo ParamInput nel grafico")
                                    .clicked()
                                {
                                    spawn_node_kind = Some((
                                        format!("Param: {}", p.name),
                                        DspNodeKind::ParamInput { param_name: p.name.clone() },
                                    ));
                                }
                                ui.small(&p.name);
                                if ui
                                    .add(
                                        egui::Slider::new(&mut p.value, p.min..=p.max)
                                            .suffix(&p.unit),
                                    )
                                    .changed()
                                {
                                    need_preview_refresh = true;
                                }
                                if ui.small_button("✕").clicked() {
                                    remove_param_idx = Some(idx);
                                }
                            });
                        }
                    }
                });
            if let Some(idx) = remove_param_idx {
                state.patches[state.active_idx].params.remove(idx);
            }

            ui.separator();

            // --- Searchable Patch Library ---
            ui.horizontal(|ui| {
                ui.label(RichText::new("🎵 Patch Library").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.small(format!("{}", state.patches.len()));
                });
            });
            ui.add_sized(
                [left_w - 4.0, 19.0],
                egui::TextEdit::singleline(&mut state.patch_search).hint_text("🔍 Filter patches..."),
            );
            let pq = state.patch_search.trim().to_lowercase();
            egui::ScrollArea::vertical()
                .id_salt("ms_patch_list")
                .max_height((col_h - 335.0).max(110.0))
                .show(ui, |ui| {
                    let mut switched = false;
                    for (i, p) in state.patches.iter().enumerate() {
                        if !pq.is_empty() && !p.name.to_lowercase().contains(&pq) {
                            continue;
                        }
                        let resp = ui.selectable_label(
                            state.active_idx == i,
                            RichText::new(format!("🎵 {}", p.name)).size(11.5),
                        );
                        if resp.on_hover_text(&p.description).clicked() {
                            state.active_idx = i;
                            state.selected_node = None;
                            switched = true;
                        }
                    }
                    if switched {
                        need_preview_refresh = true;
                    }
                });
            ui.horizontal(|ui| {
                ui.add_sized([124.0, 20.0], egui::TextEdit::singleline(&mut state.new_patch_name));
                if ui.small_button("+ New").clicked() {
                    let mut np = MetaSoundPatch::new(state.new_patch_name.clone(), AudioBus::Sfx, 0.8);
                    let osc = np.add_node("Sine Osc", [40.0, 60.0], DspNodeKind::SineOsc { freq_hz: 330.0, gain: 0.6 });
                    let env = np.add_node("ADSR", [260.0, 60.0], DspNodeKind::AdsrEnvelope { attack_s: 0.01, decay_s: 0.3, sustain: 0.2, release_s: 0.2 });
                    let out = np.add_node("Stereo Output", [480.0, 60.0], DspNodeKind::AudioOutput { master_gain: 0.85 });
                    np.connect(osc, "out", env, "in");
                    np.connect(env, "out", out, "in");
                    state.patches.push(np);
                    state.active_idx = state.patches.len() - 1;
                    state.selected_node = None;
                    need_preview_refresh = true;
                }
                if ui.small_button("📋").on_hover_text("Duplica patch corrente").clicked() {
                    let mut dup = state.patches[state.active_idx].clone();
                    dup.name = format!("{}_Copy", dup.name);
                    state.patches.push(dup);
                    state.active_idx = state.patches.len() - 1;
                    state.selected_node = None;
                }
            });

            ui.separator();

            // --- Compact Submix Bus Rack ---
            ui.label(RichText::new("🎚 Submix Rack").strong());
            for bus in AudioBus::ALL {
                let mut bs = mixer.get_bus(bus);
                ui.horizontal(|ui| {
                    ui.small(format!("{:<7}", bus.label()));
                    let mut changed = ui
                        .add(egui::Slider::new(&mut bs.gain, 0.0..=1.5).show_value(false))
                        .changed();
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

        // ==================== CENTER COLUMN: DSP NODE CANVAS + OSCILLOSCOPE ====================
        ui.vertical(|ui| {
            ui.set_width(center_w);
            let scope_h = 56.0;
            let canvas_h = (col_h - scope_h - 24.0).max(200.0);

            let (canvas_rect, canvas_resp) =
                ui.allocate_exact_size(Vec2::new(center_w, canvas_h), Sense::click_and_drag());
            let painter = ui.painter_at(canvas_rect);

            // Background + UE5 dual grid (minor + major)
            painter.rect_filled(canvas_rect, Rounding::same(4.0), Color32::from_rgb(16, 18, 22));
            let grid_step = 24.0 * state.zoom;
            let ox = canvas_rect.left() + (state.pan.x % grid_step);
            let oy = canvas_rect.top() + (state.pan.y % grid_step);
            let mut gx = ox;
            while gx < canvas_rect.right() {
                painter.line_segment(
                    [Pos2::new(gx, canvas_rect.top()), Pos2::new(gx, canvas_rect.bottom())],
                    Stroke::new(1.0_f32, Color32::from_rgb(26, 29, 36)),
                );
                gx += grid_step;
            }
            let mut gy = oy;
            while gy < canvas_rect.bottom() {
                painter.line_segment(
                    [Pos2::new(canvas_rect.left(), gy), Pos2::new(canvas_rect.right(), gy)],
                    Stroke::new(1.0_f32, Color32::from_rgb(26, 29, 36)),
                );
                gy += grid_step;
            }

            // UE5 watermark in bottom-right corner
            painter.text(
                canvas_rect.right_bottom() - Vec2::new(12.0, 10.0),
                egui::Align2::RIGHT_BOTTOM,
                format!("METASOUND · {}", state.patches[state.active_idx].name),
                egui::FontId::proportional(13.0),
                Color32::from_rgba_unmultiplied(120, 132, 152, 70),
            );

            // Pan & Zoom
            if canvas_resp.dragged_by(egui::PointerButton::Middle)
                || canvas_resp.dragged_by(egui::PointerButton::Secondary)
            {
                state.pan += canvas_resp.drag_delta();
            }
            if canvas_resp.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll.abs() > 0.1 {
                    state.zoom = (state.zoom * (1.0 + scroll * 0.0015)).clamp(0.45, 1.75);
                }
            }

            let to_screen = |p: [f32; 2], pan: Vec2, zoom: f32| -> Pos2 {
                Pos2::new(
                    canvas_rect.left() + pan.x + p[0] * zoom,
                    canvas_rect.top() + pan.y + p[1] * zoom,
                )
            };

            let patch = &mut state.patches[state.active_idx];
            let node_w = 172.0 * state.zoom;
            let header_h = 24.0 * state.zoom;
            let pin_h = 20.0 * state.zoom;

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
                    in_pin_pos.insert(
                        (*id, p.name.to_string()),
                        (Pos2::new(tl.x + 8.0 * state.zoom, py), p.pin_type),
                    );
                }
                for (idx, p) in outs.iter().enumerate() {
                    let py = tl.y + header_h + (idx as f32 + 0.5) * pin_h + 4.0 * state.zoom;
                    out_pin_pos.insert(
                        (*id, p.name.to_string()),
                        (Pos2::new(tl.x + node_w - 8.0 * state.zoom, py), p.pin_type),
                    );
                }
            }

            // Draw Bezier patch cables
            for link in &patch.links {
                if let (Some(&(p0, pt)), Some(&(p1, _))) = (
                    out_pin_pos.get(&(link.from_node, link.from_pin.clone())),
                    in_pin_pos.get(&(link.to_node, link.to_pin.clone())),
                ) {
                    let ctrl = ((p1.x - p0.x).abs() * 0.45).max(38.0 * state.zoom);
                    let bezier = egui::epaint::CubicBezierShape::from_points_stroke(
                        [p0, Pos2::new(p0.x + ctrl, p0.y), Pos2::new(p1.x - ctrl, p1.y), p1],
                        false,
                        Color32::TRANSPARENT,
                        Stroke::new(2.2_f32, pin_color(pt)),
                    );
                    painter.add(bezier);
                }
            }

            // Live wire preview
            if let Some((from_id, ref from_pin)) = state.wiring_from {
                if let (Some(&(p0, pt)), Some(mouse)) = (
                    out_pin_pos.get(&(from_id, from_pin.clone())),
                    ui.ctx().pointer_latest_pos(),
                ) {
                    let ctrl = ((mouse.x - p0.x).abs() * 0.45).max(30.0 * state.zoom);
                    let bezier = egui::epaint::CubicBezierShape::from_points_stroke(
                        [p0, Pos2::new(p0.x + ctrl, p0.y), Pos2::new(mouse.x - ctrl, mouse.y), mouse],
                        false,
                        Color32::TRANSPARENT,
                        Stroke::new(2.0_f32, pin_color(pt)),
                    );
                    painter.add(bezier);
                }
            }

            let ptr_pos = ui.ctx().pointer_latest_pos();
            let primary_down = ui.input(|i| i.pointer.primary_down());
            let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
            let primary_released = ui.input(|i| i.pointer.primary_released());
            let secondary_clicked = ui.input(|i| i.pointer.secondary_clicked());
            let drag_delta = ui.input(|i| i.pointer.delta());

            // Right-click on an input pin disconnects its link
            if secondary_clicked {
                if let Some(mp) = ptr_pos {
                    for ((to_id, to_pin), &(pp, _)) in &in_pin_pos {
                        if pp.distance(mp) <= 10.0 * state.zoom {
                            patch.links.retain(|l| !(l.to_node == *to_id && l.to_pin == *to_pin));
                            need_preview_refresh = true;
                            break;
                        }
                    }
                }
            }

            let node_ids: Vec<SoundNodeId> = patch.nodes.keys().copied().collect();
            for id in node_ids {
                let Some(rect) = node_rects.get(&id).copied() else { continue };
                let Some(node) = patch.nodes.get(&id).cloned() else { continue };
                let is_sel = state.selected_node == Some(id);
                let accent = category_accent_color(node.kind.category());

                // Drop shadow
                painter.rect_filled(
                    rect.translate(Vec2::new(3.0, 4.0)),
                    Rounding::same(6.0),
                    Color32::from_rgba_unmultiplied(0, 0, 0, 110),
                );
                // Body
                painter.rect_filled(rect, Rounding::same(6.0), Color32::from_rgb(28, 32, 40));
                let hdr = Rect::from_min_size(rect.min, Vec2::new(rect.width(), header_h));
                painter.rect_filled(
                    hdr,
                    Rounding { nw: 6.0, ne: 6.0, sw: 0.0, se: 0.0 },
                    accent,
                );
                painter.rect_stroke(
                    rect,
                    Rounding::same(6.0),
                    Stroke::new(
                        if is_sel { 2.2_f32 } else { 1.0_f32 },
                        if is_sel {
                            Color32::from_rgb(255, 208, 66)
                        } else {
                            Color32::from_rgb(56, 62, 74)
                        },
                    ),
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
                        painter.text(
                            pp + Vec2::new(8.0 * state.zoom, 0.0),
                            egui::Align2::LEFT_CENTER,
                            p.label,
                            egui::FontId::proportional(10.0 * state.zoom),
                            Color32::LIGHT_GRAY,
                        );
                    }
                }
                for p in &outs {
                    if let Some(&(pp, pt)) = out_pin_pos.get(&(id, p.name.to_string())) {
                        painter.circle_filled(pp, 4.5 * state.zoom, pin_color(pt));
                        painter.text(
                            pp - Vec2::new(8.0 * state.zoom, 0.0),
                            egui::Align2::RIGHT_CENTER,
                            p.label,
                            egui::FontId::proportional(10.0 * state.zoom),
                            Color32::LIGHT_GRAY,
                        );
                    }
                }

                if primary_pressed && canvas_rect.contains(ptr_pos.unwrap_or(Pos2::ZERO)) {
                    if let Some(mp) = ptr_pos {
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
                        if pp.distance(mp) <= 13.0 * state.zoom {
                            patch.connect(from_id, &from_pin, *to_id, to_pin);
                            need_preview_refresh = true;
                            break;
                        }
                    }
                }
                state.dragging_node = None;
            }

            ui.add_space(4.0);

            // --- Bottom Live Stereo Oscilloscope & Peak Meter Strip ---
            let (scope_rect, _) =
                ui.allocate_exact_size(Vec2::new(center_w, scope_h), Sense::hover());
            let sp = ui.painter_at(scope_rect);
            sp.rect_filled(scope_rect, Rounding::same(4.0), Color32::from_rgb(12, 15, 20));
            sp.rect_stroke(scope_rect, Rounding::same(4.0), Stroke::new(1.0_f32, Color32::from_rgb(38, 46, 58)));

            let meter_w = 88.0;
            let wave_rect = Rect::from_min_max(
                scope_rect.min + Vec2::new(4.0, 4.0),
                Pos2::new(scope_rect.right() - meter_w - 8.0, scope_rect.bottom() - 4.0),
            );
            let mid_y = wave_rect.center().y;
            sp.line_segment(
                [Pos2::new(wave_rect.left(), mid_y), Pos2::new(wave_rect.right(), mid_y)],
                Stroke::new(1.0_f32, Color32::from_rgb(34, 44, 58)),
            );
            if state.waveform_preview.len() >= 2 {
                let n = state.waveform_preview.len();
                let dx = wave_rect.width() / (n - 1) as f32;
                let pts: Vec<Pos2> = state
                    .waveform_preview
                    .iter()
                    .enumerate()
                    .map(|(i, &s)| {
                        Pos2::new(
                            wave_rect.left() + i as f32 * dx,
                            mid_y - s.clamp(-1.0, 1.0) * (wave_rect.height() * 0.45),
                        )
                    })
                    .collect();
                sp.add(egui::Shape::line(pts, Stroke::new(1.6_f32, Color32::from_rgb(56, 218, 224))));
            }

            // Stereo Peak Bars L/R on the right of the oscilloscope
            let (live_l, live_r) = mixer.peaks();
            let bar_l = live_l.max(state.last_peak_l * 0.85).clamp(0.0, 1.0);
            let bar_r = live_r.max(state.last_peak_r * 0.85).clamp(0.0, 1.0);
            let bx = wave_rect.right() + 10.0;
            for (idx, (lbl, val)) in [("L", bar_l), ("R", bar_r)].iter().enumerate() {
                let by = scope_rect.top() + 10.0 + idx as f32 * 20.0;
                sp.text(
                    Pos2::new(bx, by + 6.0),
                    egui::Align2::LEFT_CENTER,
                    *lbl,
                    egui::FontId::proportional(10.0),
                    Color32::GRAY,
                );
                let track = Rect::from_min_size(Pos2::new(bx + 14.0, by), Vec2::new(meter_w - 22.0, 12.0));
                sp.rect_filled(track, Rounding::same(2.0), Color32::from_rgb(26, 30, 38));
                let fill_w = track.width() * *val;
                let col = if *val > 0.9 {
                    Color32::from_rgb(235, 68, 68)
                } else if *val > 0.65 {
                    Color32::from_rgb(235, 196, 62)
                } else {
                    Color32::from_rgb(66, 214, 124)
                };
                sp.rect_filled(
                    Rect::from_min_size(track.min, Vec2::new(fill_w, track.height())),
                    Rounding::same(2.0),
                    col,
                );
            }

            ui.small(RichText::new(&state.status_msg).color(Color32::from_rgb(160, 174, 196)));
        });

        ui.separator();

        // ==================== RIGHT COLUMN: DETAILS (TOP) + 46-NODE PALETTE (BOTTOM) ====================
        ui.vertical(|ui| {
            ui.set_width(right_w);
            ui.set_min_height(col_h);

            let details_h = (col_h * 0.48).max(170.0);
            ui.label(RichText::new("⚙ Details").strong().color(Color32::from_rgb(220, 226, 236)));
            ui.separator();

            let mut delete_sel = false;
            let mut duplicate_sel = false;
            let mut inspector_changed = false;

            egui::ScrollArea::vertical()
                .id_salt("ms_details_scroll")
                .max_height(details_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let patch = &mut state.patches[state.active_idx];
                    let param_names: Vec<String> = patch.params.iter().map(|p| p.name.clone()).collect();
                    if let Some(sel_id) = state.selected_node {
                        if let Some(node) = patch.nodes.get_mut(&sel_id) {
                            ui.horizontal(|ui| {
                                ui.add_sized([right_w - 86.0, 20.0], egui::TextEdit::singleline(&mut node.title));
                                ui.label(
                                    RichText::new(node.kind.category())
                                        .small()
                                        .color(category_accent_color(node.kind.category())),
                                );
                            });
                            ui.add_space(4.0);
                            if draw_dsp_node_inspector(ui, &mut node.kind, &param_names, samples_lib) {
                                inspector_changed = true;
                            }
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.small_button("📋 Duplicate").clicked() {
                                    duplicate_sel = true;
                                }
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new("🗑 Delete").small())
                                            .fill(Color32::from_rgb(120, 42, 42)),
                                    )
                                    .clicked()
                                {
                                    delete_sel = true;
                                }
                            });
                        }
                    } else {
                        ui.small(
                            RichText::new("Seleziona un nodo DSP sul grafico per modificarne i parametri live.\n\nShortcuts:\n• Space: Audition WASAPI\n• Del: Elimina nodo\n• Ctrl+D: Duplica nodo\n• Click destro su pin: Scollega cavo")
                                .color(Color32::from_rgb(150, 160, 175)),
                        );
                    }
                });

            if duplicate_sel {
                if let Some(sel_id) = state.selected_node {
                    let patch = &mut state.patches[state.active_idx];
                    if let Some(orig) = patch.nodes.get(&sel_id).cloned() {
                        let nid = patch.add_node(
                            format!("{} Copy", orig.title),
                            [orig.position[0] + 35.0, orig.position[1] + 35.0],
                            orig.kind,
                        );
                        state.selected_node = Some(nid);
                    }
                }
            }
            if delete_sel {
                if let Some(sel_id) = state.selected_node.take() {
                    state.patches[state.active_idx].remove_node(sel_id);
                    need_preview_refresh = true;
                }
            }
            if inspector_changed {
                need_preview_refresh = true;
            }

            ui.separator();

            // --- Bottom: UE5 Searchable 46-Node DSP Palette ---
            if let Some((title, kind)) = draw_metasound_palette_panel(ui, &mut state.palette_search) {
                spawn_node_kind = Some((title.to_string(), kind));
            }
        });
    });

    if let Some((title, kind)) = spawn_node_kind {
        let patch = &mut state.patches[state.active_idx];
        let x = (-state.pan.x + 220.0) / state.zoom + (patch.nodes.len() as f32 * 28.0) % 240.0;
        let y = (-state.pan.y + 120.0) / state.zoom + (patch.nodes.len() as f32 * 24.0) % 160.0;
        let id = patch.add_node(title.clone(), [x.max(20.0), y.max(20.0)], kind);
        state.selected_node = Some(id);
        state.status_msg = format!("+ Added DSP node '{}'", title);
    }

    if need_preview_refresh {
        refresh_preview(state, mixer.sample_rate, samples_lib);
    }

    if trigger_audition {
        let patch = &state.patches[state.active_idx];
        let buf = mixer.play_patch(patch, samples_lib, 1.0, 1.0);
        state.waveform_preview = buf.waveform_preview(180);
        state.last_peak_l = buf.peak_l;
        state.last_peak_r = buf.peak_r;
        state.status_msg = format!(
            "▶ Playing '{}' ({:.2}s, {} nodes, peak {:.1} dB)",
            patch.name,
            patch.duration_s,
            patch.nodes.len(),
            linear_to_db(buf.peak_l.max(buf.peak_r))
        );
    }
}

/// Complete UE5 Details Inspector covering all 46 `DspNodeKind` variants.
/// Returns `true` if any parameter value was modified.
fn draw_dsp_node_inspector(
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
            c |= ui.add(egui::Slider::new(freq_hz, 20.0..=4000.0).logarithmic(true).text("Freq Hz")).changed();
            c |= ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain")).changed();
        }
        DspNodeKind::SquareOsc { freq_hz, duty, gain } => {
            c |= ui.add(egui::Slider::new(freq_hz, 20.0..=4000.0).logarithmic(true).text("Freq Hz")).changed();
            c |= ui.add(egui::Slider::new(duty, 0.05..=0.95).text("Duty")).changed();
            c |= ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain")).changed();
        }
        DspNodeKind::SuperSaw { freq_hz, detune_cents, voices, gain } => {
            c |= ui.add(egui::Slider::new(freq_hz, 30.0..=1200.0).logarithmic(true).text("Freq Hz")).changed();
            c |= ui.add(egui::Slider::new(detune_cents, 0.0..=60.0).text("Detune")).changed();
            c |= ui.add(egui::Slider::new(voices, 2..=7).text("Voices")).changed();
            c |= ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain")).changed();
        }
        DspNodeKind::SubOscillator { freq_hz, octave_down, gain } => {
            c |= ui.add(egui::Slider::new(freq_hz, 30.0..=880.0).logarithmic(true).text("Freq Hz")).changed();
            c |= ui.add(egui::Slider::new(octave_down, 1..=3).text("Octaves -")).changed();
            c |= ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain")).changed();
        }
        DspNodeKind::WhiteNoise { gain, seed }
        | DspNodeKind::PinkNoise { gain, seed }
        | DspNodeKind::BrownNoise { gain, seed } => {
            c |= ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain")).changed();
            c |= ui.add(egui::DragValue::new(seed).prefix("Seed: ")).changed();
        }
        DspNodeKind::FmSynth { carrier_hz, mod_hz, mod_index, gain } => {
            c |= ui.add(egui::Slider::new(carrier_hz, 20.0..=2000.0).logarithmic(true).text("Carrier")).changed();
            c |= ui.add(egui::Slider::new(mod_hz, 1.0..=2000.0).logarithmic(true).text("Mod Hz")).changed();
            c |= ui.add(egui::Slider::new(mod_index, 0.0..=12.0).text("Index")).changed();
            c |= ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain")).changed();
        }
        DspNodeKind::KarplusStrong { freq_hz, decay, damping, gain } => {
            c |= ui.add(egui::Slider::new(freq_hz, 40.0..=1800.0).logarithmic(true).text("Freq Hz")).changed();
            c |= ui.add(egui::Slider::new(decay, 0.88..=0.999).text("Decay")).changed();
            c |= ui.add(egui::Slider::new(damping, 0.0..=0.9).text("Damping")).changed();
            c |= ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain")).changed();
        }
        DspNodeKind::AdditiveBell { fundamental_hz, inharmonicity, decay_s, gain } => {
            c |= ui.add(egui::Slider::new(fundamental_hz, 50.0..=1200.0).logarithmic(true).text("Fund Hz")).changed();
            c |= ui.add(egui::Slider::new(inharmonicity, 0.0..=1.5).text("Inharm")).changed();
            c |= ui.add(egui::Slider::new(decay_s, 0.1..=6.0).text("Decay s")).changed();
            c |= ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain")).changed();
        }
        DspNodeKind::WavePlayer { sample_name, pitch_ratio, looping, gain } => {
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
            c |= ui.add(egui::Slider::new(pitch_ratio, 0.25..=4.0).text("Pitch")).changed();
            c |= ui.checkbox(looping, "Looping").changed();
            c |= ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain")).changed();
        }
        DspNodeKind::PitchEnvelope { start_hz, end_hz, decay_s, gain } => {
            c |= ui.add(egui::Slider::new(start_hz, 40.0..=4000.0).logarithmic(true).text("Start Hz")).changed();
            c |= ui.add(egui::Slider::new(end_hz, 20.0..=1000.0).logarithmic(true).text("End Hz")).changed();
            c |= ui.add(egui::Slider::new(decay_s, 0.01..=1.5).text("Decay s")).changed();
            c |= ui.add(egui::Slider::new(gain, 0.0..=1.5).text("Gain")).changed();
        }
        DspNodeKind::AdsrEnvelope { attack_s, decay_s, sustain, release_s } => {
            c |= ui.add(egui::Slider::new(attack_s, 0.001..=2.0).text("Attack")).changed();
            c |= ui.add(egui::Slider::new(decay_s, 0.005..=2.0).text("Decay")).changed();
            c |= ui.add(egui::Slider::new(sustain, 0.0..=1.0).text("Sustain")).changed();
            c |= ui.add(egui::Slider::new(release_s, 0.005..=2.0).text("Release")).changed();
        }
        DspNodeKind::Lfo { rate_hz, depth, center } => {
            c |= ui.add(egui::Slider::new(rate_hz, 0.05..=25.0).text("Rate Hz")).changed();
            c |= ui.add(egui::Slider::new(depth, 0.0..=1500.0).text("Depth")).changed();
            c |= ui.add(egui::Slider::new(center, 0.0..=4000.0).text("Center")).changed();
        }
        DspNodeKind::TriggerRepeat { rate_hz, jitter } => {
            c |= ui.add(egui::Slider::new(rate_hz, 0.2..=32.0).text("Rate Hz")).changed();
            c |= ui.add(egui::Slider::new(jitter, 0.0..=0.9).text("Jitter")).changed();
        }
        DspNodeKind::RandomFloat { min, max, seed } => {
            c |= ui.add(egui::DragValue::new(min).speed(1.0).prefix("Min: ")).changed();
            c |= ui.add(egui::DragValue::new(max).speed(1.0).prefix("Max: ")).changed();
            c |= ui.add(egui::DragValue::new(seed).prefix("Seed: ")).changed();
        }
        DspNodeKind::MidiToFreq { midi_note } => {
            c |= ui.add(egui::Slider::new(midi_note, 21.0..=108.0).text("MIDI Note")).changed();
            let hz = 440.0 * 2.0_f32.powf((*midi_note - 69.0) / 12.0);
            ui.small(format!("→ {:.2} Hz", hz));
        }
        DspNodeKind::MapRange { in_min, in_max, out_min, out_max } => {
            c |= ui.add(egui::DragValue::new(in_min).speed(0.1).prefix("In Min: ")).changed();
            c |= ui.add(egui::DragValue::new(in_max).speed(0.1).prefix("In Max: ")).changed();
            c |= ui.add(egui::DragValue::new(out_min).speed(1.0).prefix("Out Min: ")).changed();
            c |= ui.add(egui::DragValue::new(out_max).speed(1.0).prefix("Out Max: ")).changed();
        }
        DspNodeKind::BiquadLowPass { cutoff_hz, q }
        | DspNodeKind::BiquadHighPass { cutoff_hz, q } => {
            c |= ui.add(egui::Slider::new(cutoff_hz, 30.0..=14000.0).logarithmic(true).text("Cutoff")).changed();
            c |= ui.add(egui::Slider::new(q, 0.2..=8.0).text("Q")).changed();
        }
        DspNodeKind::BiquadBandPass { center_hz, q } => {
            c |= ui.add(egui::Slider::new(center_hz, 50.0..=10000.0).logarithmic(true).text("Center")).changed();
            c |= ui.add(egui::Slider::new(q, 0.2..=8.0).text("Q")).changed();
        }
        DspNodeKind::LadderLowPass { cutoff_hz, resonance, drive } => {
            c |= ui.add(egui::Slider::new(cutoff_hz, 30.0..=12000.0).logarithmic(true).text("Cutoff")).changed();
            c |= ui.add(egui::Slider::new(resonance, 0.0..=3.8).text("Resonance")).changed();
            c |= ui.add(egui::Slider::new(drive, 0.5..=8.0).text("Drive")).changed();
        }
        DspNodeKind::ParametricEqBand { freq_hz, q, gain_db } => {
            c |= ui.add(egui::Slider::new(freq_hz, 30.0..=14000.0).logarithmic(true).text("Freq Hz")).changed();
            c |= ui.add(egui::Slider::new(q, 0.2..=12.0).text("Q")).changed();
            c |= ui.add(egui::Slider::new(gain_db, -24.0..=24.0).text("Gain dB")).changed();
        }
        DspNodeKind::StateVariableFilter { cutoff_hz, resonance, mode } => {
            let mode_lbl = match *mode % 4 {
                0 => "LowPass",
                1 => "HighPass",
                2 => "BandPass",
                _ => "Notch",
            };
            egui::ComboBox::from_id_salt("ms_svf_mode")
                .selected_text(format!("Mode: {}", mode_lbl))
                .show_ui(ui, |ui| {
                    for (m, lbl) in [(0u8, "LowPass"), (1, "HighPass"), (2, "BandPass"), (3, "Notch")] {
                        if ui.selectable_value(mode, m, lbl).changed() {
                            c = true;
                        }
                    }
                });
            c |= ui.add(egui::Slider::new(cutoff_hz, 30.0..=10000.0).logarithmic(true).text("Cutoff")).changed();
            c |= ui.add(egui::Slider::new(resonance, 0.0..=0.95).text("Resonance")).changed();
        }
        DspNodeKind::CombFilter { delay_ms, feedback, wet } => {
            c |= ui.add(egui::Slider::new(delay_ms, 1.0..=60.0).text("Delay ms")).changed();
            c |= ui.add(egui::Slider::new(feedback, -0.9..=0.9).text("Feedback")).changed();
            c |= ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet")).changed();
        }
        DspNodeKind::StereoDelay { delay_l_ms, delay_r_ms, feedback, wet } => {
            c |= ui.add(egui::Slider::new(delay_l_ms, 10.0..=600.0).text("Delay L")).changed();
            c |= ui.add(egui::Slider::new(delay_r_ms, 10.0..=600.0).text("Delay R")).changed();
            c |= ui.add(egui::Slider::new(feedback, 0.0..=0.9).text("Feedback")).changed();
            c |= ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet")).changed();
        }
        DspNodeKind::PingPongDelay { delay_ms, feedback, wet } => {
            c |= ui.add(egui::Slider::new(delay_ms, 20.0..=800.0).text("Delay ms")).changed();
            c |= ui.add(egui::Slider::new(feedback, 0.0..=0.92).text("Feedback")).changed();
            c |= ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet")).changed();
        }
        DspNodeKind::SchroederReverb { room_size, damping, wet } => {
            c |= ui.add(egui::Slider::new(room_size, 0.1..=0.98).text("Room")).changed();
            c |= ui.add(egui::Slider::new(damping, 0.05..=0.9).text("Damp")).changed();
            c |= ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet")).changed();
        }
        DspNodeKind::Chorus { rate_hz, depth_ms, wet } => {
            c |= ui.add(egui::Slider::new(rate_hz, 0.1..=6.0).text("Rate")).changed();
            c |= ui.add(egui::Slider::new(depth_ms, 0.5..=12.0).text("Depth ms")).changed();
            c |= ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet")).changed();
        }
        DspNodeKind::Flanger { rate_hz, depth_ms, feedback, wet } => {
            c |= ui.add(egui::Slider::new(rate_hz, 0.05..=5.0).text("Rate Hz")).changed();
            c |= ui.add(egui::Slider::new(depth_ms, 0.2..=12.0).text("Depth ms")).changed();
            c |= ui.add(egui::Slider::new(feedback, -0.85..=0.85).text("Feedback")).changed();
            c |= ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet")).changed();
        }
        DspNodeKind::Phaser { rate_hz, depth, wet } => {
            c |= ui.add(egui::Slider::new(rate_hz, 0.05..=5.0).text("Rate Hz")).changed();
            c |= ui.add(egui::Slider::new(depth, 0.05..=1.0).text("Depth")).changed();
            c |= ui.add(egui::Slider::new(wet, 0.0..=1.0).text("Wet")).changed();
        }
        DspNodeKind::StereoWidener { width } => {
            c |= ui.add(egui::Slider::new(width, 0.0..=2.5).text("Width")).changed();
        }
        DspNodeKind::SoftClipper { drive, mix } => {
            c |= ui.add(egui::Slider::new(drive, 1.0..=16.0).text("Drive")).changed();
            c |= ui.add(egui::Slider::new(mix, 0.0..=1.0).text("Mix")).changed();
        }
        DspNodeKind::WaveFolder { drive, symmetry, mix } => {
            c |= ui.add(egui::Slider::new(drive, 0.5..=16.0).text("Drive")).changed();
            c |= ui.add(egui::Slider::new(symmetry, -0.5..=0.5).text("Symmetry")).changed();
            c |= ui.add(egui::Slider::new(mix, 0.0..=1.0).text("Mix")).changed();
        }
        DspNodeKind::BitCrusher { bits, downsample } => {
            c |= ui.add(egui::Slider::new(bits, 2..=16).text("Bits")).changed();
            c |= ui.add(egui::Slider::new(downsample, 1..=16).text("Downsample")).changed();
        }
        DspNodeKind::Compressor { threshold_db, ratio, makeup_db } => {
            c |= ui.add(egui::Slider::new(threshold_db, -36.0..=0.0).text("Thresh dB")).changed();
            c |= ui.add(egui::Slider::new(ratio, 1.0..=12.0).text("Ratio")).changed();
            c |= ui.add(egui::Slider::new(makeup_db, 0.0..=12.0).text("Makeup dB")).changed();
        }
        DspNodeKind::Limiter { ceiling_db, release_ms } => {
            c |= ui.add(egui::Slider::new(ceiling_db, -24.0..=0.0).text("Ceiling dB")).changed();
            c |= ui.add(egui::Slider::new(release_ms, 5.0..=500.0).text("Release ms")).changed();
        }
        DspNodeKind::NoiseGate { threshold_db, attenuation_db } => {
            c |= ui.add(egui::Slider::new(threshold_db, -80.0..=0.0).text("Thresh dB")).changed();
            c |= ui.add(egui::Slider::new(attenuation_db, -80.0..=0.0).text("Atten dB")).changed();
        }
        DspNodeKind::RingModulator { freq_hz, mix } => {
            c |= ui.add(egui::Slider::new(freq_hz, 1.0..=600.0).logarithmic(true).text("Mod Hz")).changed();
            c |= ui.add(egui::Slider::new(mix, 0.0..=1.0).text("Mix")).changed();
        }
        DspNodeKind::AudioMixer { gain_a, gain_b, gain_c, gain_d } => {
            c |= ui.add(egui::Slider::new(gain_a, 0.0..=1.5).text("In A")).changed();
            c |= ui.add(egui::Slider::new(gain_b, 0.0..=1.5).text("In B")).changed();
            c |= ui.add(egui::Slider::new(gain_c, 0.0..=1.5).text("In C")).changed();
            c |= ui.add(egui::Slider::new(gain_d, 0.0..=1.5).text("In D")).changed();
        }
        DspNodeKind::StereoPanner { pan } => {
            c |= ui.add(egui::Slider::new(pan, -1.0..=1.0).text("Pan L/R")).changed();
        }
        DspNodeKind::Gain { gain } => {
            c |= ui.add(egui::Slider::new(gain, 0.0..=2.0).text("Gain")).changed();
        }
        DspNodeKind::AudioOutput { master_gain } => {
            c |= ui.add(egui::Slider::new(master_gain, 0.0..=1.5).text("Master")).changed();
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
