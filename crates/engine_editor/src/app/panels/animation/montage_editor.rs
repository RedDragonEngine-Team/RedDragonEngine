//! UE5-Style Anim Montage Editor (`animation/montage_editor.rs`).
//! Supports creating Montages either from an existing Animation Sequence OR as an Empty Montage
//! to which animations can be assigned/added later from the Asset Browser:
//! - Left: `Asset Details` / `Skeleton Tree` (`Blend In/Out` + live Hermite/Linear curve plot, Rate Scale, Loop, Target Skeletal Mesh)
//! - Center Top: Live 3D Skeletal Preview Viewport with LOD/Tri/Vert stats
//! - Center Bottom: Multi-track Frame Timeline (`Montage Sections`, `DefaultGroup.Slot` green Anim Sequence track, `Notifies`, `Curves`) + Transport
//! - Right: `Montage Sections` (`Create Default`, `Clear`, `Preview All`) & `Asset Browser` (1-click Assign / Add animation).

use super::skeletal_mesh::{draw_skeletal_preview_viewport, PreviewPoseParams, SkeletalMeshAsset};
use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MontageSection {
    pub name: String,
    pub clip_name: String,
    pub start_s: f32,
    pub duration_s: f32,
    pub next_section: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimNotifyMarker {
    pub name: String,
    pub time_s: f32,
    pub kind: String, // "PlaySound", "SpawnVFX", "HitboxStart", "HitboxEnd", "Footstep", "CameraShake"
    pub payload: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimMontageAsset {
    pub name: String,
    #[serde(default = "default_sk")]
    pub target_skeletal_mesh: String,
    pub slot_name: String, // "DefaultSlot", "UpperBodySlot", "FullBodySlot"
    pub duration_s: f32,
    pub blend_in_s: f32,
    #[serde(default = "default_blend_curve")]
    pub blend_in_option: String, // "Hermite Cubic InOut", "Linear", "Quadratic", "Sinusoidal"
    pub blend_out_s: f32,
    #[serde(default = "default_neg_one")]
    pub blend_out_trigger_time: f32,
    #[serde(default = "default_true")]
    pub enable_auto_blend_out: bool,
    pub play_rate: f32,
    pub looping: bool,
    pub sections: Vec<MontageSection>,
    pub notifies: Vec<AnimNotifyMarker>,
}

fn default_sk() -> String {
    "SK_Mannequin_UE5".into()
}
fn default_blend_curve() -> String {
    "Hermite Cubic InOut".into()
}
fn default_neg_one() -> f32 {
    -1.0
}
fn default_true() -> bool {
    true
}

impl AnimMontageAsset {
    /// Creates an empty Anim Montage ready for the user to assign/add animations.
    pub fn empty(name: impl Into<String>, skeletal_mesh: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            target_skeletal_mesh: skeletal_mesh.into(),
            slot_name: "DefaultSlot".into(),
            duration_s: 1.0,
            blend_in_s: 0.08,
            blend_in_option: default_blend_curve(),
            blend_out_s: 0.12,
            blend_out_trigger_time: -1.0,
            enable_auto_blend_out: true,
            play_rate: 1.0,
            looping: false,
            sections: Vec::new(),
            notifies: Vec::new(),
        }
    }

    /// Creates an Anim Montage pre-populated from an existing Animation Sequence.
    pub fn from_animation(
        name: impl Into<String>,
        skeletal_mesh: impl Into<String>,
        clip_name: impl Into<String>,
        duration_s: f32,
    ) -> Self {
        let clip = clip_name.into();
        let dur = duration_s.max(0.2);
        Self {
            name: name.into(),
            target_skeletal_mesh: skeletal_mesh.into(),
            slot_name: "DefaultSlot".into(),
            duration_s: dur,
            blend_in_s: 0.08,
            blend_in_option: default_blend_curve(),
            blend_out_s: 0.12,
            blend_out_trigger_time: -1.0,
            enable_auto_blend_out: true,
            play_rate: 1.0,
            looping: false,
            sections: vec![MontageSection {
                name: "Default".into(),
                clip_name: clip,
                start_s: 0.0,
                duration_s: dur,
                next_section: "None".into(),
            }],
            notifies: Vec::new(),
        }
    }

    /// Appends or assigns an Animation Sequence into the montage slot track and recalculates total duration.
    pub fn append_animation(&mut self, clip_name: &str, dur_s: f32) {
        let start_s = self
            .sections
            .iter()
            .map(|s| s.start_s + s.duration_s)
            .fold(0.0_f32, f32::max);
        let sec_name = if self.sections.is_empty() {
            "Default".to_string()
        } else {
            format!("Section_{}", self.sections.len() + 1)
        };
        if let Some(prev) = self.sections.last_mut() {
            if prev.next_section == "None" {
                prev.next_section = sec_name.clone();
            }
        }
        self.sections.push(MontageSection {
            name: sec_name,
            clip_name: clip_name.to_string(),
            start_s,
            duration_s: dur_s.max(0.2),
            next_section: "None".into(),
        });
        self.recompute_duration();
    }

    pub fn recompute_duration(&mut self) {
        let end = self
            .sections
            .iter()
            .map(|s| s.start_s + s.duration_s)
            .fold(0.0_f32, f32::max);
        self.duration_s = end.max(0.5);
    }
}

impl Default for AnimMontageAsset {
    fn default() -> Self {
        Self::from_animation(
            "AM_CombatAction",
            "SK_Mannequin_UE5",
            "AS_LegBite_Right",
            0.94,
        )
    }
}

/// Renders the complete UE5 Anim Montage Editor (Screenshot 3 layout).
pub fn draw_montage_editor_workspace(
    ui: &mut egui::Ui,
    montage: &mut AnimMontageAsset,
    montage_path: &mut Option<PathBuf>,
    montage_time: &mut f32,
    montage_playing: &mut bool,
    selected_section: &mut Option<usize>,
    selected_notify: &mut Option<usize>,
    sk: &SkeletalMeshAsset,
    all_sks: &[SkeletalMeshAsset],
    preview: &mut PreviewPoseParams,
    right_tab: &mut usize, // 0 = Montage Sections, 1 = Asset Browser
) -> Option<String> {
    let mut toast: Option<String> = None;
    let dt = ui.input(|i| i.unstable_dt).clamp(0.001, 0.05);
    if *montage_playing {
        *montage_time += dt * montage.play_rate.max(0.1);
        if *montage_time >= montage.duration_s.max(0.1) {
            if montage.looping {
                *montage_time = 0.0;
            } else {
                *montage_time = montage.duration_s;
                *montage_playing = false;
            }
        }
        ui.ctx().request_repaint();
    }

    // Update preview pose from current montage time & active section
    preview.time_s = *montage_time;
    preview.active_clip_label = montage
        .sections
        .iter()
        .find(|s| *montage_time >= s.start_s && *montage_time <= s.start_s + s.duration_s)
        .map(|s| s.clip_name.clone())
        .unwrap_or_else(|| {
            if montage.sections.is_empty() {
                "(Empty Montage — Assign Anim)".into()
            } else {
                montage.name.clone()
            }
        });
    preview.speed = if *montage_playing && !montage.sections.is_empty() {
        2.6
    } else {
        0.0
    };

    // Top Montage Toolbar
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(egui::Button::new("💾 Save Montage").fill(theme::UE5_ACCENT))
            .clicked()
        {
            if let Some(p) = montage_path {
                if let Ok(json) = serde_json::to_string_pretty(montage) {
                    let _ = std::fs::write(p, json);
                    toast = Some(format!("💾 Salvato Anim Montage '{}'", montage.name));
                }
            }
        }
        if ui
            .button(if *montage_playing {
                "❚❚ Pause"
            } else {
                "▶ Play Montage"
            })
            .clicked()
        {
            if *montage_time >= montage.duration_s - 0.01 {
                *montage_time = 0.0;
            }
            *montage_playing = !*montage_playing;
        }
        if ui.button("⏹ Stop").clicked() {
            *montage_playing = false;
            *montage_time = 0.0;
        }
        ui.separator();
        ui.small("Slot:");
        egui::ComboBox::from_id_salt("montage_slot_cb")
            .width(125.0)
            .selected_text(&montage.slot_name)
            .show_ui(ui, |ui| {
                for s in [
                    "DefaultSlot",
                    "UpperBodySlot",
                    "FullBodySlot",
                    "AdditiveSlot",
                ] {
                    ui.selectable_value(&mut montage.slot_name, s.into(), s);
                }
            });
        ui.separator();
        if ui.button("+ Add Notify").clicked() {
            montage.notifies.push(AnimNotifyMarker {
                name: format!("AN_Notify_{}", montage.notifies.len() + 1),
                time_s: (*montage_time).clamp(0.0, montage.duration_s),
                kind: "PlaySound".into(),
                payload: "MS_Impact_Wood".into(),
            });
            *selected_notify = Some(montage.notifies.len() - 1);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let total_frames = (montage.duration_s * 30.0).round() as u32;
            let cur_frame = (*montage_time * 30.0).round() as u32;
            ui.small(format!(
                "Frame {}/{}  ({:.2}s / {:.2}s)",
                cur_frame, total_frames, *montage_time, montage.duration_s
            ));
        });
    });
    ui.separator();

    let avail = ui.available_size();
    let left_w = (avail.x * 0.23).clamp(225.0, 300.0);
    let right_w = (avail.x * 0.24).clamp(230.0, 310.0);
    let center_w = (avail.x - left_w - right_w - 16.0).max(360.0);
    let total_h = (avail.y - 4.0).max(340.0);

    ui.horizontal_top(|ui| {
        // ═══════════════════════════════════════════════════════════════
        // LEFT: Asset Details (Blend Option + Curve Plot + Animation)
        // ═══════════════════════════════════════════════════════════════
        egui::Frame::none()
            .fill(theme::UE5_BG_DARKEST)
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.set_min_width(left_w - 16.0);
                ui.set_max_width(left_w - 16.0);
                ui.set_min_height((total_h - 16.0).max(280.0));
                egui::ScrollArea::vertical().id_salt("montage_asset_details_scroll").max_height(total_h - 24.0).show(ui, |ui| {
                    ui.strong("⚙ Asset Details");
                    ui.separator();
                    ui.small(RichText::new("BLEND OPTION").color(Color32::from_gray(150)));
                    ui.add(egui::Slider::new(&mut montage.blend_in_s, 0.0..=1.0).text("Blend In (s)"));
                    egui::ComboBox::from_id_salt("montage_blend_curve")
                        .width(175.0)
                        .selected_text(&montage.blend_in_option)
                        .show_ui(ui, |ui| {
                            for opt in ["Hermite Cubic InOut", "Linear", "Quadratic", "Sinusoidal"] {
                                ui.selectable_value(&mut montage.blend_in_option, opt.into(), opt);
                            }
                        });
                    // Mini Blend Curve Visualizer (exactly like UE5 screenshot 3!)
                    let (cr, _) = ui.allocate_exact_size(Vec2::new((left_w - 36.0).max(120.0), 46.0), Sense::hover());
                    draw_blend_curve_preview(ui, cr, &montage.blend_in_option);

                    ui.add(egui::Slider::new(&mut montage.blend_out_s, 0.0..=1.0).text("Blend Out (s)"));
                    ui.add(egui::DragValue::new(&mut montage.blend_out_trigger_time).speed(0.05).prefix("Trigger Time: "));
                    ui.checkbox(&mut montage.enable_auto_blend_out, "Enable Auto Blend Out");

                    ui.add_space(6.0);
                    ui.small(RichText::new("ANIMATION").color(Color32::from_gray(150)));
                    ui.add(egui::Slider::new(&mut montage.play_rate, 0.1..=3.0).text("Rate Scale"));
                    ui.checkbox(&mut montage.looping, "Loop Montage");
                    ui.horizontal(|ui| {
                        ui.small("Skeletal Mesh:");
                        egui::ComboBox::from_id_salt("montage_sk_combo")
                            .width(120.0)
                            .selected_text(&montage.target_skeletal_mesh)
                            .show_ui(ui, |ui| {
                                for s in all_sks {
                                    ui.selectable_value(&mut montage.target_skeletal_mesh, s.name.clone(), &s.name);
                                }
                            });
                    });

                    // Selected Notify Editor
                    if let Some(ni) = *selected_notify {
                        if let Some(n) = montage.notifies.get_mut(ni) {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.strong("🔔 Selected Notify");
                            ui.text_edit_singleline(&mut n.name);
                            ui.add(egui::Slider::new(&mut n.time_s, 0.0..=montage.duration_s.max(0.1)).text("Time"));
                            egui::ComboBox::from_id_salt("montage_notify_kind")
                                .selected_text(&n.kind)
                                .show_ui(ui, |ui| {
                                    for k in ["PlaySound", "SpawnVFX", "HitboxStart", "HitboxEnd", "Footstep", "CameraShake"] {
                                        ui.selectable_value(&mut n.kind, k.into(), k);
                                    }
                                });
                            ui.text_edit_singleline(&mut n.payload);
                        }
                    }
                });
            });

        ui.add_space(6.0);

        // ═══════════════════════════════════════════════════════════════
        // CENTER: 3D Preview Viewport (top) + UE5 Frame Timeline (bottom)
        // ═══════════════════════════════════════════════════════════════
        ui.vertical(|ui| {
            ui.set_min_width(center_w);
            ui.set_max_width(center_w);

            let vp_h = (total_h * 0.52).clamp(180.0, 340.0);
            let (vp_rect, _) = ui.allocate_exact_size(Vec2::new(center_w, vp_h), Sense::hover());
            draw_skeletal_preview_viewport(ui, vp_rect, sk, preview, &montage.name);

            ui.add_space(4.0);
            let tl_h = (total_h - vp_h - 32.0).max(145.0);
            draw_montage_timeline(
                ui,
                Vec2::new(center_w, tl_h),
                montage,
                montage_time,
                selected_section,
                selected_notify,
            );

            // Bottom transport controls (Screenshot 3 style)
            ui.horizontal(|ui| {
                if ui.small_button("|<").clicked() { *montage_time = 0.0; }
                if ui.small_button("<").clicked() { *montage_time = (*montage_time - 1.0 / 30.0).max(0.0); }
                if ui.small_button(if *montage_playing { "❚❚" } else { "▶" }).clicked() {
                    *montage_playing = !*montage_playing;
                }
                if ui.small_button(">").clicked() { *montage_time = (*montage_time + 1.0 / 30.0).min(montage.duration_s); }
                if ui.small_button(">|").clicked() { *montage_time = montage.duration_s; }
                ui.add(egui::Slider::new(montage_time, 0.0..=montage.duration_s.max(0.1)).show_value(false));
            });
        });

        ui.add_space(6.0);

        // ═══════════════════════════════════════════════════════════════
        // RIGHT: Montage Sections & Asset Browser (Assign Animations!)
        // ═══════════════════════════════════════════════════════════════
        egui::Frame::none()
            .fill(theme::UE5_BG_DARKEST)
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.set_min_width(right_w - 16.0);
                ui.set_max_width(right_w - 16.0);
                ui.set_min_height((total_h - 16.0).max(280.0));
                ui.horizontal(|ui| {
                    ui.selectable_value(right_tab, 0, "📑 Montage Sections");
                    ui.selectable_value(right_tab, 1, "🎞 Asset Browser");
                });
                ui.separator();
                egui::ScrollArea::vertical().id_salt("montage_right_scroll").max_height(total_h - 48.0).show(ui, |ui| {
                    if *right_tab == 0 {
                        ui.horizontal_wrapped(|ui| {
                            if ui.add(egui::Button::new("Create Default").fill(Color32::from_rgb(46, 138, 68))).clicked() {
                                let first_anim = sk.animations.first().map(|a| (a.name.clone(), a.duration_s)).unwrap_or(("AS_Idle".into(), 1.0));
                                montage.append_animation(&first_anim.0, first_anim.1);
                                *selected_section = Some(montage.sections.len() - 1);
                            }
                            if ui.add(egui::Button::new("× Clear").fill(Color32::from_rgb(168, 52, 52))).clicked() {
                                montage.sections.clear();
                                montage.recompute_duration();
                                *selected_section = None;
                            }
                            if ui.small_button("▶ Preview All").clicked() {
                                *montage_time = 0.0;
                                *montage_playing = true;
                            }
                        });
                        ui.separator();
                        if montage.sections.is_empty() {
                            ui.colored_label(
                                Color32::from_rgb(240, 198, 92),
                                "Montage vuoto! Apri '🎞 Asset Browser' qui sopra per assegnare una o più animazioni.",
                            );
                        }
                        let mut del_sec: Option<usize> = None;
                        for (idx, sec) in montage.sections.iter_mut().enumerate() {
                            let is_sel = *selected_section == Some(idx);
                            egui::Frame::none()
                                .fill(if is_sel { Color32::from_rgb(42, 62, 88) } else { Color32::from_rgb(30, 33, 40) })
                                .rounding(Rounding::same(4.0))
                                .inner_margin(egui::Margin::same(6.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if ui.selectable_label(is_sel, RichText::new(&sec.name).strong()).clicked() {
                                            *selected_section = Some(idx);
                                            *montage_time = sec.start_s;
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.small_button("🗑").clicked() {
                                                del_sec = Some(idx);
                                            }
                                        });
                                    });
                                    ui.horizontal(|ui| {
                                        ui.small("Anim:");
                                        egui::ComboBox::from_id_salt(("sec_clip_cb", idx))
                                            .width(135.0)
                                            .selected_text(&sec.clip_name)
                                            .show_ui(ui, |ui| {
                                                for a in &sk.animations {
                                                    if ui.selectable_label(sec.clip_name == a.name, &a.name).clicked() {
                                                        sec.clip_name = a.name.clone();
                                                        sec.duration_s = a.duration_s;
                                                    }
                                                }
                                            });
                                    });
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(&mut sec.start_s).speed(0.02).range(0.0..=20.0).prefix("Start:"));
                                        ui.add(egui::DragValue::new(&mut sec.duration_s).speed(0.02).range(0.1..=20.0).prefix("Dur:"));
                                    });
                                });
                            ui.add_space(4.0);
                        }
                        if let Some(di) = del_sec {
                            montage.sections.remove(di);
                            montage.recompute_duration();
                            *selected_section = None;
                        }
                    } else {
                        ui.small(format!("Assegna animazioni di '{}':", sk.name));
                        for anim in &sk.animations {
                            ui.horizontal(|ui| {
                                if ui.add(egui::Button::new("+ Assign").fill(Color32::from_rgb(46, 132, 74))).clicked() {
                                    montage.append_animation(&anim.name, anim.duration_s);
                                    *selected_section = Some(montage.sections.len() - 1);
                                    toast = Some(format!("🎞 Assegnata '{}' al Montage '{}'", anim.name, montage.name));
                                }
                                ui.small(format!("{} ({:.2}s)", anim.name, anim.duration_s));
                            });
                        }
                    }
                });
            });
    });

    toast
}

fn draw_blend_curve_preview(ui: &egui::Ui, rect: Rect, kind: &str) {
    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(3.0), Color32::from_rgb(18, 20, 24));
    p.rect_stroke(
        rect,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, Color32::from_rgb(56, 60, 68)),
    );
    let mut pts = Vec::with_capacity(28);
    for i in 0..=26 {
        let t = i as f32 / 26.0;
        let v = match kind {
            "Linear" => t,
            "Quadratic" => t * t,
            "Sinusoidal" => 0.5 - 0.5 * (t * std::f32::consts::PI).cos(),
            _ => t * t * (3.0 - 2.0 * t), // Hermite Cubic InOut
        };
        let x = rect.left() + 6.0 + t * (rect.width() - 12.0);
        let y = rect.bottom() - 6.0 - v * (rect.height() - 12.0);
        pts.push(Pos2::new(x, y));
    }
    p.add(egui::Shape::line(
        pts,
        Stroke::new(1.8_f32, Color32::from_rgb(225, 230, 240)),
    ));
}

fn draw_montage_timeline(
    ui: &mut egui::Ui,
    size: Vec2,
    montage: &AnimMontageAsset,
    montage_time: &mut f32,
    selected_section: &mut Option<usize>,
    selected_notify: &mut Option<usize>,
) {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(3.0), Color32::from_rgb(20, 22, 26));
    p.rect_stroke(
        rect,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, Color32::from_rgb(54, 58, 66)),
    );

    let label_w = 138.0;
    let track_left = rect.left() + label_w;
    let track_w = (rect.width() - label_w - 8.0).max(120.0);
    let dur = montage.duration_s.max(0.2);

    // Scrub playhead
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            if pos.x >= track_left {
                let frac = ((pos.x - track_left) / track_w).clamp(0.0, 1.0);
                *montage_time = frac * dur;
            }
        }
    }

    // Track header column background
    p.rect_filled(
        Rect::from_min_max(rect.min, Pos2::new(track_left, rect.bottom())),
        Rounding::ZERO,
        Color32::from_rgb(28, 31, 37),
    );

    // Frame ruler (30 fps)
    let total_frames = (dur * 30.0).ceil().max(6.0) as i32;
    let step_f = (total_frames / 14).max(1);
    for f in (0..=total_frames).step_by(step_f as usize) {
        let x = track_left + (f as f32 / total_frames as f32) * track_w;
        p.line_segment(
            [Pos2::new(x, rect.top() + 14.0), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(64, 68, 76, 80)),
        );
        p.text(
            Pos2::new(x + 2.0, rect.top() + 3.0),
            Align2::LEFT_TOP,
            format!("{}", f),
            FontId::monospace(9.0),
            Color32::from_gray(165),
        );
    }

    // Track 1: Montage Sections + Green Slot Animation Bars (Screenshot 3!)
    let y_sec = rect.top() + 20.0;
    let y_slot = rect.top() + 42.0;
    let y_not = rect.top() + 74.0;
    let y_cur = rect.top() + 104.0;

    p.text(
        Pos2::new(rect.left() + 8.0, y_sec + 8.0),
        Align2::LEFT_CENTER,
        "Montage (DefaultGroup)",
        FontId::proportional(10.0),
        Color32::from_gray(220),
    );
    p.text(
        Pos2::new(rect.left() + 8.0, y_slot + 12.0),
        Align2::LEFT_CENTER,
        format!("DefaultGroup.{}", montage.slot_name),
        FontId::proportional(10.0),
        Color32::from_rgb(138, 224, 146),
    );
    p.text(
        Pos2::new(rect.left() + 8.0, y_not + 10.0),
        Align2::LEFT_CENTER,
        "Notifies",
        FontId::proportional(10.0),
        Color32::from_rgb(245, 198, 92),
    );
    p.text(
        Pos2::new(rect.left() + 8.0, y_cur + 10.0),
        Align2::LEFT_CENTER,
        "Curves (0)",
        FontId::proportional(10.0),
        Color32::from_gray(155),
    );

    for (idx, sec) in montage.sections.iter().enumerate() {
        let x0 = track_left + (sec.start_s / dur).clamp(0.0, 1.0) * track_w;
        let x1 = track_left + ((sec.start_s + sec.duration_s) / dur).clamp(0.0, 1.0) * track_w;
        let is_sel = *selected_section == Some(idx);

        // Purple UE5 Section flag
        let flag_r = Rect::from_min_size(Pos2::new(x0, y_sec), Vec2::new(56.0, 16.0));
        p.rect_filled(flag_r, Rounding::same(2.0), Color32::from_rgb(112, 92, 178));
        p.text(
            flag_r.center(),
            Align2::CENTER_CENTER,
            &sec.name,
            FontId::proportional(9.5),
            Color32::WHITE,
        );

        // Green UE5 Anim Sequence bar
        let bar_r = Rect::from_min_max(
            Pos2::new(x0, y_slot),
            Pos2::new(x1.max(x0 + 18.0), y_slot + 24.0),
        );
        p.rect_filled(bar_r, Rounding::same(2.0), Color32::from_rgb(86, 168, 72));
        p.rect_stroke(
            bar_r,
            Rounding::same(2.0),
            Stroke::new(
                if is_sel { 2.0_f32 } else { 1.0_f32 },
                if is_sel {
                    Color32::WHITE
                } else {
                    Color32::from_rgb(42, 88, 36)
                },
            ),
        );
        p.text(
            bar_r.min + Vec2::new(6.0, 12.0),
            Align2::LEFT_CENTER,
            &sec.clip_name,
            FontId::proportional(10.0),
            Color32::BLACK,
        );
        if ui
            .interact(bar_r, ui.id().with(("mtl_sec", idx)), Sense::click())
            .clicked()
        {
            *selected_section = Some(idx);
        }
    }

    // Notifies markers
    for (idx, n) in montage.notifies.iter().enumerate() {
        let nx = track_left + (n.time_s / dur).clamp(0.0, 1.0) * track_w;
        let nr = Rect::from_min_size(Pos2::new(nx - 4.0, y_not), Vec2::new(82.0, 18.0));
        let is_sel = *selected_notify == Some(idx);
        p.rect_filled(
            nr,
            Rounding::same(3.0),
            if is_sel {
                Color32::from_rgb(235, 168, 48)
            } else {
                Color32::from_rgb(122, 98, 44)
            },
        );
        p.text(
            nr.min + Vec2::new(5.0, 9.0),
            Align2::LEFT_CENTER,
            &n.name,
            FontId::proportional(9.5),
            Color32::WHITE,
        );
        if ui
            .interact(nr, ui.id().with(("mtl_not", idx)), Sense::click())
            .clicked()
        {
            *selected_notify = Some(idx);
        }
    }

    // Red UE5 Playhead line
    let px = track_left + (*montage_time / dur).clamp(0.0, 1.0) * track_w;
    p.line_segment(
        [Pos2::new(px, rect.top()), Pos2::new(px, rect.bottom())],
        Stroke::new(2.0_f32, Color32::from_rgb(238, 68, 68)),
    );
}
