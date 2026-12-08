//! UE5 Animation Suite Assets & Editors (`AnimBlueprint`, `AnimMontage`, `BlendSpace`).
//! Provides real on-disk `.abp.json`, `.montage.json`, and `.blendspace.json` assets,
//! an interactive multi-track Anim Montage Timeline Editor, and an interactive 1D/2D Blend Space Grid Editor.

use crate::app::editor_tabs::EditorTab;
use crate::{theme, EditorApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use engine_animation::abp::{AnimMontage, AnimNotifyStateWindow, AnimSlot};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnimEditorMode {
    AnimBlueprint,
    AnimMontage,
    BlendSpace,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimBlueprintAsset {
    pub name: String,
    pub active_layer: String,
    pub upper_body_root_bone: String,
    pub orientation_warping: bool,
    pub stride_warping: bool,
    pub slope_warping: bool,
    pub breathing: f32,
    pub lean_scale: f32,
    pub aim_offset_alpha: f32,
}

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
    pub slot_name: String, // "DefaultSlot", "UpperBodySlot", "FullBodySlot"
    pub duration_s: f32,
    pub blend_in_s: f32,
    pub blend_out_s: f32,
    pub play_rate: f32,
    pub looping: bool,
    pub sections: Vec<MontageSection>,
    pub notifies: Vec<AnimNotifyMarker>,
}

impl Default for AnimMontageAsset {
    fn default() -> Self {
        Self {
            name: "AM_CombatAction".into(),
            slot_name: "UpperBodySlot".into(),
            duration_s: 1.4,
            blend_in_s: 0.12,
            blend_out_s: 0.16,
            play_rate: 1.0,
            looping: false,
            sections: vec![
                MontageSection {
                    name: "Windup".into(),
                    clip_name: "Aim".into(),
                    start_s: 0.0,
                    duration_s: 0.35,
                    next_section: "Strike".into(),
                },
                MontageSection {
                    name: "Strike".into(),
                    clip_name: "Shooting".into(),
                    start_s: 0.35,
                    duration_s: 0.55,
                    next_section: "Recovery".into(),
                },
                MontageSection {
                    name: "Recovery".into(),
                    clip_name: "Idle".into(),
                    start_s: 0.90,
                    duration_s: 0.50,
                    next_section: "None".into(),
                },
            ],
            notifies: vec![
                AnimNotifyMarker {
                    name: "AN_WeaponSwing".into(),
                    time_s: 0.36,
                    kind: "PlaySound".into(),
                    payload: "MS_SciFi_Laser".into(),
                },
                AnimNotifyMarker {
                    name: "AN_HitboxActive".into(),
                    time_s: 0.42,
                    kind: "HitboxStart".into(),
                    payload: "RightHand".into(),
                },
                AnimNotifyMarker {
                    name: "AN_HitboxEnd".into(),
                    time_s: 0.78,
                    kind: "HitboxEnd".into(),
                    payload: "RightHand".into(),
                },
            ],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendSpaceSample {
    pub clip_name: String,
    pub x: f32, // Direction (-180..180)
    pub y: f32, // Speed (0..600)
    pub play_rate: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlendSpaceAsset {
    pub name: String,
    pub is_2d: bool,
    pub axis_x_name: String,
    pub axis_x_min: f32,
    pub axis_x_max: f32,
    pub axis_y_name: String,
    pub axis_y_min: f32,
    pub axis_y_max: f32,
    pub samples: Vec<BlendSpaceSample>,
}

impl Default for BlendSpaceAsset {
    fn default() -> Self {
        Self {
            name: "BS_Locomotion".into(),
            is_2d: true,
            axis_x_name: "Direction (deg)".into(),
            axis_x_min: -180.0,
            axis_x_max: 180.0,
            axis_y_name: "Speed (cm/s)".into(),
            axis_y_min: 0.0,
            axis_y_max: 600.0,
            samples: vec![
                BlendSpaceSample { clip_name: "Idle".into(), x: 0.0, y: 0.0, play_rate: 1.0 },
                BlendSpaceSample { clip_name: "Walk".into(), x: 0.0, y: 180.0, play_rate: 1.0 },
                BlendSpaceSample { clip_name: "Run".into(), x: 0.0, y: 520.0, play_rate: 1.0 },
                BlendSpaceSample { clip_name: "WalkBack".into(), x: 180.0, y: 160.0, play_rate: 1.0 },
                BlendSpaceSample { clip_name: "WalkBack".into(), x: -180.0, y: 160.0, play_rate: 1.0 },
                BlendSpaceSample { clip_name: "TurnLeft".into(), x: -90.0, y: 200.0, play_rate: 1.0 },
                BlendSpaceSample { clip_name: "TurnRight".into(), x: 90.0, y: 200.0, play_rate: 1.0 },
            ],
        }
    }
}

#[derive(Clone)]
pub(crate) struct AnimSuiteState {
    pub mode: AnimEditorMode,
    pub abp_path: Option<PathBuf>,
    pub montage: AnimMontageAsset,
    pub montage_path: Option<PathBuf>,
    pub montage_time: f32,
    pub montage_playing: bool,
    pub selected_section: Option<usize>,
    pub selected_notify: Option<usize>,
    pub blend_space: BlendSpaceAsset,
    pub blend_space_path: Option<PathBuf>,
    pub bs_preview_x: f32,
    pub bs_preview_y: f32,
    pub selected_bs_sample: Option<usize>,
}

impl Default for AnimSuiteState {
    fn default() -> Self {
        Self {
            mode: AnimEditorMode::AnimBlueprint,
            abp_path: None,
            montage: AnimMontageAsset::default(),
            montage_path: None,
            montage_time: 0.0,
            montage_playing: false,
            selected_section: Some(0),
            selected_notify: None,
            blend_space: BlendSpaceAsset::default(),
            blend_space_path: None,
            bs_preview_x: 0.0,
            bs_preview_y: 180.0,
            selected_bs_sample: Some(0),
        }
    }
}

pub(crate) const ANIM_SUITE_STATE_ID: &str = "ue5_anim_suite_state";

fn next_unique_asset_path(dir: &Path, prefix: &str, ext: &str) -> (String, PathBuf) {
    let _ = std::fs::create_dir_all(dir);
    let mut idx = 1usize;
    loop {
        let name = format!("{}_{}", prefix, idx);
        let p = dir.join(format!("{}{}", name, ext));
        if !p.exists() {
            return (name, p);
        }
        idx += 1;
    }
}

impl EditorApp {
    pub(crate) fn create_and_open_anim_blueprint(&mut self, ui_ctx: &egui::Context, folder: &str) {
        let dir = self.current_project.content_dir().join(folder);
        let (name, path) = next_unique_asset_path(&dir, "ABP_Character", ".abp.json");
        self.abp.name = name.clone();
        let asset = AnimBlueprintAsset {
            name: name.clone(),
            active_layer: self.abp.active_layer.layer_name.clone(),
            upper_body_root_bone: self.abp.upper_body_root_bone.clone(),
            orientation_warping: self.abp.warping.orientation_warping,
            stride_warping: self.abp.warping.stride_warping,
            slope_warping: self.abp.warping.slope_warping,
            breathing: self.abp.additive.breathing,
            lean_scale: self.abp.additive.lean_scale,
            aim_offset_alpha: self.abp.additive.aim_offset_alpha,
        };
        if let Ok(json) = serde_json::to_string_pretty(&asset) {
            let _ = std::fs::write(&path, json);
        }
        self.content_folders = self.current_project.list_content_folders();
        let mut st: AnimSuiteState = ui_ctx.data(|d| d.get_temp(egui::Id::new(ANIM_SUITE_STATE_ID)).unwrap_or_default());
        st.mode = AnimEditorMode::AnimBlueprint;
        st.abp_path = Some(path);
        ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new(ANIM_SUITE_STATE_ID), st));
        self.open_editor_tab(EditorTab::AnimBlueprint);
        self.show_toast(format!("✓ Creato Animation Blueprint '{}.abp.json' in Content/{}", name, folder));
    }

    pub(crate) fn create_and_open_anim_montage(&mut self, ui_ctx: &egui::Context, folder: &str) {
        let dir = self.current_project.content_dir().join(folder);
        let (name, path) = next_unique_asset_path(&dir, "AM_Montage", ".montage.json");
        let montage = AnimMontageAsset { name: name.clone(), ..Default::default() };
        if let Ok(json) = serde_json::to_string_pretty(&montage) {
            let _ = std::fs::write(&path, json);
        }
        self.content_folders = self.current_project.list_content_folders();
        let mut st: AnimSuiteState = ui_ctx.data(|d| d.get_temp(egui::Id::new(ANIM_SUITE_STATE_ID)).unwrap_or_default());
        st.mode = AnimEditorMode::AnimMontage;
        st.montage = montage;
        st.montage_path = Some(path);
        st.montage_time = 0.0;
        st.montage_playing = false;
        st.selected_section = Some(0);
        ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new(ANIM_SUITE_STATE_ID), st));
        self.open_editor_tab(EditorTab::AnimBlueprint);
        self.show_toast(format!("✓ Creato Anim Montage '{}.montage.json' in Content/{}", name, folder));
    }

    pub(crate) fn create_and_open_blend_space(&mut self, ui_ctx: &egui::Context, folder: &str) {
        let dir = self.current_project.content_dir().join(folder);
        let (name, path) = next_unique_asset_path(&dir, "BS_Locomotion", ".blendspace.json");
        let bs = BlendSpaceAsset { name: name.clone(), ..Default::default() };
        if let Ok(json) = serde_json::to_string_pretty(&bs) {
            let _ = std::fs::write(&path, json);
        }
        self.content_folders = self.current_project.list_content_folders();
        let mut st: AnimSuiteState = ui_ctx.data(|d| d.get_temp(egui::Id::new(ANIM_SUITE_STATE_ID)).unwrap_or_default());
        st.mode = AnimEditorMode::BlendSpace;
        st.blend_space = bs;
        st.blend_space_path = Some(path);
        st.selected_bs_sample = Some(0);
        ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new(ANIM_SUITE_STATE_ID), st));
        self.open_editor_tab(EditorTab::AnimBlueprint);
        self.show_toast(format!("✓ Creato Blend Space '{}.blendspace.json' in Content/{}", name, folder));
    }

    pub(crate) fn open_anim_asset_from_file(&mut self, ui_ctx: &egui::Context, path: &Path) {
        let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let mut st: AnimSuiteState = ui_ctx.data(|d| d.get_temp(egui::Id::new(ANIM_SUITE_STATE_ID)).unwrap_or_default());
        if fname.ends_with(".montage.json") {
            if let Ok(txt) = std::fs::read_to_string(path) {
                if let Ok(m) = serde_json::from_str::<AnimMontageAsset>(&txt) {
                    st.montage = m;
                    st.montage_path = Some(path.to_path_buf());
                    st.mode = AnimEditorMode::AnimMontage;
                    st.montage_time = 0.0;
                    st.selected_section = (!st.montage.sections.is_empty()).then_some(0);
                }
            }
        } else if fname.ends_with(".blendspace.json") {
            if let Ok(txt) = std::fs::read_to_string(path) {
                if let Ok(bs) = serde_json::from_str::<BlendSpaceAsset>(&txt) {
                    st.blend_space = bs;
                    st.blend_space_path = Some(path.to_path_buf());
                    st.mode = AnimEditorMode::BlendSpace;
                    st.selected_bs_sample = (!st.blend_space.samples.is_empty()).then_some(0);
                }
            }
        } else if fname.ends_with(".abp.json") {
            if let Ok(txt) = std::fs::read_to_string(path) {
                if let Ok(a) = serde_json::from_str::<AnimBlueprintAsset>(&txt) {
                    self.abp.name = a.name;
                    self.abp.upper_body_root_bone = a.upper_body_root_bone;
                    self.abp.warping.orientation_warping = a.orientation_warping;
                    self.abp.warping.stride_warping = a.stride_warping;
                    self.abp.warping.slope_warping = a.slope_warping;
                    self.abp.additive.breathing = a.breathing;
                    self.abp.additive.lean_scale = a.lean_scale;
                    self.abp.additive.aim_offset_alpha = a.aim_offset_alpha;
                }
            }
            st.abp_path = Some(path.to_path_buf());
            st.mode = AnimEditorMode::AnimBlueprint;
        }
        ui_ctx.data_mut(|d| d.insert_temp(egui::Id::new(ANIM_SUITE_STATE_ID), st));
        self.open_editor_tab(EditorTab::AnimBlueprint);
    }

    pub(crate) fn save_active_abp_asset(&mut self, st: &AnimSuiteState) {
        if let Some(p) = &st.abp_path {
            let asset = AnimBlueprintAsset {
                name: self.abp.name.clone(),
                active_layer: self.abp.active_layer.layer_name.clone(),
                upper_body_root_bone: self.abp.upper_body_root_bone.clone(),
                orientation_warping: self.abp.warping.orientation_warping,
                stride_warping: self.abp.warping.stride_warping,
                slope_warping: self.abp.warping.slope_warping,
                breathing: self.abp.additive.breathing,
                lean_scale: self.abp.additive.lean_scale,
                aim_offset_alpha: self.abp.additive.aim_offset_alpha,
            };
            if let Ok(json) = serde_json::to_string_pretty(&asset) {
                let _ = std::fs::write(p, json);
            }
        }
    }

    /// Interactive UE5 Anim Montage Timeline Editor (`Sections` + `Notifies` + `Slot/Blend` + Live ABP Play).
    pub(crate) fn draw_anim_montage_editor(&mut self, ui: &mut egui::Ui, st: &mut AnimSuiteState) {
        let dt = ui.input(|i| i.unstable_dt).clamp(0.001, 0.05);
        if st.montage_playing {
            st.montage_time += dt * st.montage.play_rate.max(0.1);
            if st.montage_time >= st.montage.duration_s.max(0.1) {
                if st.montage.looping {
                    st.montage_time = 0.0;
                } else {
                    st.montage_time = st.montage.duration_s;
                    st.montage_playing = false;
                }
            }
            ui.ctx().request_repaint();
        }

        // Toolbar
        ui.horizontal_wrapped(|ui| {
            if ui.button("💾 Save Montage").clicked() {
                let path = st.montage_path.clone().unwrap_or_else(|| {
                    let dir = self.current_project.content_dir().join("Animations");
                    let _ = std::fs::create_dir_all(&dir);
                    dir.join(format!("{}.montage.json", st.montage.name))
                });
                if let Ok(json) = serde_json::to_string_pretty(&st.montage) {
                    if std::fs::write(&path, json).is_ok() {
                        st.montage_path = Some(path.clone());
                        self.content_folders = self.current_project.list_content_folders();
                        self.show_toast(format!("✓ Salvato Anim Montage -> {}", path.display()));
                    }
                }
            }
            if ui
                .add(
                    egui::Button::new(if st.montage_playing { "⏸ Pause" } else { "▶ Play" })
                        .fill(theme::UE5_PLAY_GREEN),
                )
                .clicked()
            {
                if st.montage_time >= st.montage.duration_s {
                    st.montage_time = 0.0;
                }
                st.montage_playing = !st.montage_playing;
            }
            if ui.button("⏹ Stop").clicked() {
                st.montage_playing = false;
                st.montage_time = 0.0;
            }
            ui.checkbox(&mut st.montage.looping, "Loop");
            if ui
                .add(egui::Button::new("🦴 Trigger in ABP").fill(theme::UE5_ACCENT))
                .on_hover_text("Esegue subito questo Anim Montage sull'Animation Blueprint attivo")
                .clicked()
            {
                let slot = match st.montage.slot_name.as_str() {
                    "FullBodySlot" => AnimSlot::FullBodySlot,
                    "DefaultSlot" => AnimSlot::DefaultSlot,
                    _ => AnimSlot::UpperBodySlot,
                };
                let clip_name = st
                    .montage
                    .sections
                    .first()
                    .map(|s| s.clip_name.clone())
                    .unwrap_or_else(|| "Shooting".into());
                let notify_states = st
                    .montage
                    .notifies
                    .iter()
                    .map(|n| AnimNotifyStateWindow {
                        name: n.name.clone(),
                        start_time: n.time_s,
                        end_time: (n.time_s + 0.15).min(st.montage.duration_s),
                        hook_prefix: format!("ans.{}", n.kind.to_lowercase()),
                    })
                    .collect();
                self.abp.play_montage(
                    AnimMontage {
                        name: st.montage.name.clone(),
                        clip_name,
                        slot,
                        blend_in: st.montage.blend_in_s,
                        blend_out: st.montage.blend_out_s,
                        play_rate: st.montage.play_rate,
                        notify_states,
                    },
                    &self.mannequin_clips,
                );
                self.show_toast(format!("▶ Playing Montage '{}' on {}", st.montage.name, st.montage.slot_name));
            }
            ui.separator();
            ui.label(RichText::new(format!("⏱ {:.2}s / {:.2}s", st.montage_time, st.montage.duration_s)).monospace());
        });
        ui.separator();

        let avail = ui.available_size();
        let left_w = 240.0;
        let right_w = 260.0;
        let center_w = (avail.x - left_w - right_w - 24.0).max(320.0);
        let h = (avail.y - 8.0).max(260.0);

        ui.horizontal_top(|ui| {
            // LEFT: Montage Asset Settings (Slot, Blend In/Out, Rate, Duration)
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(left_w - 16.0);
                        ui.set_min_height(h - 16.0);
                        ui.strong("🎞 Montage Settings");
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.small("Name:");
                            ui.text_edit_singleline(&mut st.montage.name);
                        });
                        egui::ComboBox::from_id_salt("am_slot_combo")
                            .selected_text(format!("Slot: {}", st.montage.slot_name))
                            .show_ui(ui, |ui| {
                                for s in ["DefaultSlot", "UpperBodySlot", "FullBodySlot"] {
                                    ui.selectable_value(&mut st.montage.slot_name, s.to_string(), s);
                                }
                            });
                        ui.add(egui::Slider::new(&mut st.montage.duration_s, 0.2..=8.0).text("Duration (s)"));
                        ui.add(egui::Slider::new(&mut st.montage.blend_in_s, 0.0..=1.0).text("Blend In (s)"));
                        ui.add(egui::Slider::new(&mut st.montage.blend_out_s, 0.0..=1.0).text("Blend Out (s)"));
                        ui.add(egui::Slider::new(&mut st.montage.play_rate, 0.25..=3.0).text("Play Rate"));

                        ui.add_space(10.0);
                        ui.strong("➕ Quick Add");
                        ui.separator();
                        if ui.button("+ Add Montage Section").clicked() {
                            let start = st.montage_time.min((st.montage.duration_s - 0.1).max(0.0));
                            let idx = st.montage.sections.len() + 1;
                            st.montage.sections.push(MontageSection {
                                name: format!("Section_{}", idx),
                                clip_name: "Idle".into(),
                                start_s: start,
                                duration_s: 0.4,
                                next_section: "None".into(),
                            });
                            st.selected_section = Some(st.montage.sections.len() - 1);
                            st.selected_notify = None;
                        }
                        if ui.button("+ Add Anim Notify (at Playhead)").clicked() {
                            let idx = st.montage.notifies.len() + 1;
                            st.montage.notifies.push(AnimNotifyMarker {
                                name: format!("AN_Notify_{}", idx),
                                time_s: st.montage_time,
                                kind: "PlaySound".into(),
                                payload: "MS_UI_Click".into(),
                            });
                            st.selected_notify = Some(st.montage.notifies.len() - 1);
                            st.selected_section = None;
                        }
                    });
                });

            ui.add_space(6.0);

            // CENTER: Interactive Multi-Track Montage Timeline Canvas
            ui.vertical(|ui| {
                ui.set_width(center_w);
                ui.small("Timeline (Clicca o trascina per muovere la testina · Sezioni in arancione · Notifies in ciano)");
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(center_w, (h - 24.0).max(220.0)), Sense::click_and_drag());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(18, 20, 25));
                p.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, Color32::from_rgb(46, 52, 64)));

                let dur = st.montage.duration_s.max(0.1);
                let time_to_x = |t: f32| rect.left() + 8.0 + (t / dur).clamp(0.0, 1.0) * (rect.width() - 16.0);
                let x_to_time = |x: f32| (((x - rect.left() - 8.0) / (rect.width() - 16.0).max(1.0)).clamp(0.0, 1.0)) * dur;

                // Ruler ticks
                let ruler_h = 26.0;
                p.rect_filled(
                    Rect::from_min_size(rect.min, Vec2::new(rect.width(), ruler_h)),
                    Rounding::ZERO,
                    Color32::from_rgb(26, 29, 36),
                );
                let steps = 10;
                for i in 0..=steps {
                    let t = dur * (i as f32 / steps as f32);
                    let x = time_to_x(t);
                    p.line_segment([Pos2::new(x, rect.top() + 14.0), Pos2::new(x, rect.bottom())], Stroke::new(1.0_f32, Color32::from_rgb(34, 38, 46)));
                    p.text(Pos2::new(x + 2.0, rect.top() + 7.0), Align2::LEFT_CENTER, format!("{:.2}s", t), FontId::proportional(9.5), Color32::GRAY);
                }

                // Track 1: Montage Sections
                let sec_y = rect.top() + ruler_h + 18.0;
                let sec_h = 46.0;
                p.text(Pos2::new(rect.left() + 8.0, sec_y - 10.0), Align2::LEFT_CENTER, "SECTIONS TRACK", FontId::proportional(9.5), Color32::from_rgb(176, 184, 198));
                let sec_bg = Rect::from_min_size(Pos2::new(rect.left() + 4.0, sec_y), Vec2::new(rect.width() - 8.0, sec_h));
                p.rect_filled(sec_bg, Rounding::same(3.0), Color32::from_rgb(24, 27, 34));

                let mut clicked_sec: Option<usize> = None;
                let mut clicked_not: Option<usize> = None;
                let click_pos = if resp.clicked() { resp.interact_pointer_pos() } else { None };

                for (idx, sec) in st.montage.sections.iter().enumerate() {
                    let x0 = time_to_x(sec.start_s);
                    let x1 = time_to_x((sec.start_s + sec.duration_s).min(dur));
                    let r = Rect::from_min_max(Pos2::new(x0, sec_y + 4.0), Pos2::new(x1.max(x0 + 18.0), sec_y + sec_h - 4.0));
                    let is_sel = st.selected_section == Some(idx);
                    p.rect_filled(r, Rounding::same(4.0), if is_sel { Color32::from_rgb(224, 134, 42) } else { Color32::from_rgb(162, 92, 34) });
                    p.rect_stroke(r, Rounding::same(4.0), Stroke::new(if is_sel { 2.0_f32 } else { 1.0_f32 }, Color32::WHITE));
                    p.text(r.center(), Align2::CENTER_CENTER, format!("{} ({})", sec.name, sec.clip_name), FontId::proportional(10.5), Color32::WHITE);
                    if let Some(cp) = click_pos {
                        if r.contains(cp) {
                            clicked_sec = Some(idx);
                        }
                    }
                }

                // Track 2: Anim Notifies
                let not_y = sec_y + sec_h + 26.0;
                let not_h = 42.0;
                p.text(Pos2::new(rect.left() + 8.0, not_y - 10.0), Align2::LEFT_CENTER, "NOTIFIES TRACK (Sound / VFX / Hitbox)", FontId::proportional(9.5), Color32::from_rgb(176, 184, 198));
                let not_bg = Rect::from_min_size(Pos2::new(rect.left() + 4.0, not_y), Vec2::new(rect.width() - 8.0, not_h));
                p.rect_filled(not_bg, Rounding::same(3.0), Color32::from_rgb(24, 27, 34));

                for (idx, n) in st.montage.notifies.iter().enumerate() {
                    let nx = time_to_x(n.time_s);
                    let ny = not_y + not_h * 0.5;
                    let is_sel = st.selected_notify == Some(idx);
                    let col = if is_sel { Color32::from_rgb(82, 232, 245) } else { Color32::from_rgb(56, 178, 212) };
                    let pts = vec![
                        Pos2::new(nx, ny - 9.0),
                        Pos2::new(nx + 9.0, ny),
                        Pos2::new(nx, ny + 9.0),
                        Pos2::new(nx - 9.0, ny),
                    ];
                    p.add(egui::Shape::convex_polygon(pts, col, Stroke::new(1.0_f32, Color32::WHITE)));
                    p.text(Pos2::new(nx + 12.0, ny), Align2::LEFT_CENTER, &n.name, FontId::proportional(10.0), Color32::from_rgb(220, 234, 245));
                    if let Some(cp) = click_pos {
                        if cp.distance(Pos2::new(nx, ny)) <= 14.0 {
                            clicked_not = Some(idx);
                        }
                    }
                }

                // Scrub playhead
                if let Some(idx) = clicked_sec {
                    st.selected_section = Some(idx);
                    st.selected_notify = None;
                } else if let Some(idx) = clicked_not {
                    st.selected_notify = Some(idx);
                    st.selected_section = None;
                } else if resp.dragged() || resp.clicked() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        st.montage_time = x_to_time(pos.x);
                    }
                }

                // Red Playhead line
                let px = time_to_x(st.montage_time);
                p.line_segment([Pos2::new(px, rect.top()), Pos2::new(px, rect.bottom())], Stroke::new(2.0_f32, Color32::from_rgb(236, 62, 62)));
            });

            ui.add_space(6.0);

            // RIGHT: Details Inspector for Selected Section or Notify
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(right_w - 16.0);
                        ui.set_min_height(h - 16.0);
                        ui.strong("⚙ Track Details");
                        ui.separator();
                        let clip_names: Vec<String> = self.mannequin_clips.keys().cloned().collect();
                        if let Some(idx) = st.selected_section {
                            if idx < st.montage.sections.len() {
                                let sec = &mut st.montage.sections[idx];
                                ui.label(RichText::new("Montage Section").color(Color32::from_rgb(232, 148, 52)).strong());
                                ui.horizontal(|ui| {
                                    ui.small("Name:");
                                    ui.text_edit_singleline(&mut sec.name);
                                });
                                egui::ComboBox::from_id_salt("am_sec_clip")
                                    .selected_text(format!("Clip: {}", sec.clip_name))
                                    .show_ui(ui, |ui| {
                                        for cn in &clip_names {
                                            ui.selectable_value(&mut sec.clip_name, cn.clone(), cn);
                                        }
                                    });
                                ui.add(egui::Slider::new(&mut sec.start_s, 0.0..=st.montage.duration_s).text("Start (s)"));
                                ui.add(egui::Slider::new(&mut sec.duration_s, 0.05..=st.montage.duration_s).text("Len (s)"));
                                ui.horizontal(|ui| {
                                    ui.small("Next:");
                                    ui.text_edit_singleline(&mut sec.next_section);
                                });
                                ui.add_space(6.0);
                                if ui.button("🗑 Delete Section").clicked() {
                                    st.montage.sections.remove(idx);
                                    st.selected_section = None;
                                }
                            }
                        } else if let Some(idx) = st.selected_notify {
                            if idx < st.montage.notifies.len() {
                                let n = &mut st.montage.notifies[idx];
                                ui.label(RichText::new("Anim Notify").color(Color32::from_rgb(76, 206, 232)).strong());
                                ui.horizontal(|ui| {
                                    ui.small("Name:");
                                    ui.text_edit_singleline(&mut n.name);
                                });
                                egui::ComboBox::from_id_salt("am_not_kind")
                                    .selected_text(format!("Kind: {}", n.kind))
                                    .show_ui(ui, |ui| {
                                        for k in ["PlaySound", "SpawnVFX", "HitboxStart", "HitboxEnd", "Footstep", "CameraShake"] {
                                            ui.selectable_value(&mut n.kind, k.to_string(), k);
                                        }
                                    });
                                ui.add(egui::Slider::new(&mut n.time_s, 0.0..=st.montage.duration_s).text("Time (s)"));
                                ui.horizontal(|ui| {
                                    ui.small("Payload:");
                                    ui.text_edit_singleline(&mut n.payload);
                                });
                                ui.add_space(6.0);
                                if ui.button("🗑 Delete Notify").clicked() {
                                    st.montage.notifies.remove(idx);
                                    st.selected_notify = None;
                                }
                            }
                        } else {
                            ui.small("Clicca una Section o un Notify sulla timeline per modificarne i parametri.");
                        }
                    });
                });
        });
    }

    /// Interactive UE5 1D / 2D Blend Space Grid Editor with live Inverse-Distance Weight Solver.
    pub(crate) fn draw_blend_space_editor(&mut self, ui: &mut egui::Ui, st: &mut AnimSuiteState) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("💾 Save Blend Space").clicked() {
                let path = st.blend_space_path.clone().unwrap_or_else(|| {
                    let dir = self.current_project.content_dir().join("Animations");
                    let _ = std::fs::create_dir_all(&dir);
                    dir.join(format!("{}.blendspace.json", st.blend_space.name))
                });
                if let Ok(json) = serde_json::to_string_pretty(&st.blend_space) {
                    if std::fs::write(&path, json).is_ok() {
                        st.blend_space_path = Some(path.clone());
                        self.content_folders = self.current_project.list_content_folders();
                        self.show_toast(format!("✓ Salvato Blend Space -> {}", path.display()));
                    }
                }
            }
            ui.separator();
            ui.checkbox(&mut st.blend_space.is_2d, "2D Blend Space");
            if ui.button("+ Add Sample at Preview Cursor").clicked() {
                st.blend_space.samples.push(BlendSpaceSample {
                    clip_name: "Walk".into(),
                    x: st.bs_preview_x,
                    y: if st.blend_space.is_2d { st.bs_preview_y } else { 0.0 },
                    play_rate: 1.0,
                });
                st.selected_bs_sample = Some(st.blend_space.samples.len() - 1);
            }
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "Preview: X={:.1}  Y={:.1}",
                    st.bs_preview_x, st.bs_preview_y
                ))
                .color(Color32::from_rgb(92, 224, 238)),
            );
        });
        ui.separator();

        // Compute live inverse-distance blend weights across all samples
        let weights = compute_blend_space_weights(&st.blend_space, st.bs_preview_x, st.bs_preview_y);

        // Feed live Blend Space Speed into ABP Preview so ABP state responds immediately!
        self.abp_locomotion_data.velocity = glam::Vec3::new(0.0, 0.0, (st.bs_preview_y / 100.0).max(0.0));
        self.abp_locomotion_data.is_accelerating = st.bs_preview_y > 15.0;

        let avail = ui.available_size();
        let left_w = 240.0;
        let right_w = 260.0;
        let center_w = (avail.x - left_w - right_w - 24.0).max(320.0);
        let h = (avail.y - 8.0).max(260.0);

        ui.horizontal_top(|ui| {
            // LEFT: Axis Settings & Live Blend Weights
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(left_w - 16.0);
                        ui.set_min_height(h - 16.0);
                        ui.strong("📐 Axis Settings");
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.small("Name:");
                            ui.text_edit_singleline(&mut st.blend_space.name);
                        });
                        ui.horizontal(|ui| {
                            ui.small("X:");
                            ui.text_edit_singleline(&mut st.blend_space.axis_x_name);
                        });
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut st.blend_space.axis_x_min).prefix("min:"));
                            ui.add(egui::DragValue::new(&mut st.blend_space.axis_x_max).prefix("max:"));
                        });
                        if st.blend_space.is_2d {
                            ui.horizontal(|ui| {
                                ui.small("Y:");
                                ui.text_edit_singleline(&mut st.blend_space.axis_y_name);
                            });
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut st.blend_space.axis_y_min).prefix("min:"));
                                ui.add(egui::DragValue::new(&mut st.blend_space.axis_y_max).prefix("max:"));
                            });
                        }

                        ui.add_space(10.0);
                        ui.strong("⚖ Live Blend Weights");
                        ui.separator();
                        egui::ScrollArea::vertical().id_salt("bs_weights_scroll").show(ui, |ui| {
                            for (i, s) in st.blend_space.samples.iter().enumerate() {
                                let w = weights.get(i).copied().unwrap_or(0.0);
                                ui.horizontal(|ui| {
                                    ui.small(format!("{:<10} {:>3.0}%", s.clip_name, w * 100.0));
                                    let bar = egui::ProgressBar::new(w).desired_width(92.0);
                                    ui.add(bar);
                                });
                            }
                        });
                    });
                });

            ui.add_space(6.0);

            // CENTER: Interactive 2D Blend Space Grid Canvas
            ui.vertical(|ui| {
                ui.set_width(center_w);
                ui.small("Trascina il mirino ciano sulla griglia per testare il blending live · Clicca un diamante per modificare il sample");
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(center_w, (h - 24.0).max(240.0)), Sense::click_and_drag());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(16, 19, 24));
                p.rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, Color32::from_rgb(50, 56, 68)));

                let pad = 32.0;
                let grid = Rect::from_min_max(rect.min + Vec2::splat(pad), rect.max - Vec2::splat(pad));
                let x_span = (st.blend_space.axis_x_max - st.blend_space.axis_x_min).max(1.0);
                let y_span = (st.blend_space.axis_y_max - st.blend_space.axis_y_min).max(1.0);

                let to_pos = |vx: f32, vy: f32| -> Pos2 {
                    let nx = ((vx - st.blend_space.axis_x_min) / x_span).clamp(0.0, 1.0);
                    let ny = if st.blend_space.is_2d {
                        ((vy - st.blend_space.axis_y_min) / y_span).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    Pos2::new(grid.left() + nx * grid.width(), grid.bottom() - ny * grid.height())
                };

                // Grid lines (4x4)
                for i in 0..=4 {
                    let f = i as f32 / 4.0;
                    let gx = grid.left() + f * grid.width();
                    let gy = grid.bottom() - f * grid.height();
                    p.line_segment([Pos2::new(gx, grid.top()), Pos2::new(gx, grid.bottom())], Stroke::new(1.0_f32, Color32::from_rgb(34, 39, 48)));
                    p.line_segment([Pos2::new(grid.left(), gy), Pos2::new(grid.right(), gy)], Stroke::new(1.0_f32, Color32::from_rgb(34, 39, 48)));
                    let vx = st.blend_space.axis_x_min + f * x_span;
                    p.text(Pos2::new(gx, grid.bottom() + 12.0), Align2::CENTER_CENTER, format!("{:.0}", vx), FontId::proportional(9.5), Color32::GRAY);
                    if st.blend_space.is_2d {
                        let vy = st.blend_space.axis_y_min + f * y_span;
                        p.text(Pos2::new(grid.left() - 6.0, gy), Align2::RIGHT_CENTER, format!("{:.0}", vy), FontId::proportional(9.5), Color32::GRAY);
                    }
                }
                p.text(Pos2::new(grid.center().x, rect.bottom() - 8.0), Align2::CENTER_CENTER, &st.blend_space.axis_x_name, FontId::proportional(10.5), Color32::LIGHT_GRAY);
                if st.blend_space.is_2d {
                    p.text(Pos2::new(grid.left(), rect.top() + 12.0), Align2::LEFT_CENTER, &st.blend_space.axis_y_name, FontId::proportional(10.5), Color32::LIGHT_GRAY);
                }

                // Draw blend influence lines from preview crosshair to weighted samples
                let cur_p = to_pos(st.bs_preview_x, st.bs_preview_y);
                for (i, s) in st.blend_space.samples.iter().enumerate() {
                    let w = weights.get(i).copied().unwrap_or(0.0);
                    if w > 0.04 {
                        let sp = to_pos(s.x, s.y);
                        p.line_segment([cur_p, sp], Stroke::new(1.0 + w * 2.5, Color32::from_rgba_unmultiplied(72, 214, 232, (w * 220.0) as u8)));
                    }
                }

                // Draw sample diamonds & hit-test click
                let mut picked: Option<usize> = None;
                let click_pos = if resp.clicked() { resp.interact_pointer_pos() } else { None };
                for (i, s) in st.blend_space.samples.iter().enumerate() {
                    let sp = to_pos(s.x, s.y);
                    let is_sel = st.selected_bs_sample == Some(i);
                    let col = if is_sel { Color32::from_rgb(248, 198, 56) } else { Color32::from_rgb(198, 148, 52) };
                    let pts = vec![
                        Pos2::new(sp.x, sp.y - 7.5),
                        Pos2::new(sp.x + 7.5, sp.y),
                        Pos2::new(sp.x, sp.y + 7.5),
                        Pos2::new(sp.x - 7.5, sp.y),
                    ];
                    p.add(egui::Shape::convex_polygon(pts, col, Stroke::new(1.2_f32, Color32::WHITE)));
                    p.text(Pos2::new(sp.x, sp.y - 14.0), Align2::CENTER_CENTER, &s.clip_name, FontId::proportional(10.0), Color32::WHITE);
                    if let Some(cp) = click_pos {
                        if cp.distance(sp) <= 12.0 {
                            picked = Some(i);
                        }
                    }
                }

                if let Some(i) = picked {
                    st.selected_bs_sample = Some(i);
                } else if resp.dragged() || resp.clicked() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let nx = ((pos.x - grid.left()) / grid.width().max(1.0)).clamp(0.0, 1.0);
                        let ny = ((grid.bottom() - pos.y) / grid.height().max(1.0)).clamp(0.0, 1.0);
                        st.bs_preview_x = st.blend_space.axis_x_min + nx * x_span;
                        if st.blend_space.is_2d {
                            st.bs_preview_y = st.blend_space.axis_y_min + ny * y_span;
                        }
                    }
                }

                // Draw live preview crosshair
                let cur_p = to_pos(st.bs_preview_x, st.bs_preview_y);
                p.circle_stroke(cur_p, 8.0, Stroke::new(2.0_f32, Color32::from_rgb(66, 232, 245)));
                p.circle_filled(cur_p, 3.0, Color32::WHITE);
            });

            ui.add_space(6.0);

            // RIGHT: Selected Sample Details
            egui::Frame::none()
                .fill(theme::UE5_BG_DARKEST)
                .rounding(Rounding::same(4.0))
                .inner_margin(egui::Margin::same(8.0))
                .show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(right_w - 16.0);
                        ui.set_min_height(h - 16.0);
                        ui.strong("⚙ Sample Details");
                        ui.separator();
                        let clip_names: Vec<String> = self.mannequin_clips.keys().cloned().collect();
                        if let Some(idx) = st.selected_bs_sample {
                            if idx < st.blend_space.samples.len() {
                                let s = &mut st.blend_space.samples[idx];
                                egui::ComboBox::from_id_salt("bs_sample_clip")
                                    .selected_text(format!("Clip: {}", s.clip_name))
                                    .show_ui(ui, |ui| {
                                        for cn in &clip_names {
                                            ui.selectable_value(&mut s.clip_name, cn.clone(), cn);
                                        }
                                    });
                                ui.add(egui::Slider::new(&mut s.x, st.blend_space.axis_x_min..=st.blend_space.axis_x_max).text("X"));
                                if st.blend_space.is_2d {
                                    ui.add(egui::Slider::new(&mut s.y, st.blend_space.axis_y_min..=st.blend_space.axis_y_max).text("Y"));
                                }
                                ui.add(egui::Slider::new(&mut s.play_rate, 0.25..=3.0).text("Rate"));
                                ui.add_space(8.0);
                                if ui.button("🗑 Delete Sample").clicked() {
                                    st.blend_space.samples.remove(idx);
                                    st.selected_bs_sample = None;
                                }
                            }
                        } else {
                            ui.small("Clicca un diamante sulla griglia per modificare clip e coordinate.");
                        }
                    });
                });
        });
    }
}

fn compute_blend_space_weights(bs: &BlendSpaceAsset, px: f32, py: f32) -> Vec<f32> {
    if bs.samples.is_empty() {
        return Vec::new();
    }
    let x_span = (bs.axis_x_max - bs.axis_x_min).max(1.0);
    let y_span = (bs.axis_y_max - bs.axis_y_min).max(1.0);
    let mut raw = Vec::with_capacity(bs.samples.len());
    for (i, s) in bs.samples.iter().enumerate() {
        let dx = (px - s.x) / x_span;
        let dy = if bs.is_2d { (py - s.y) / y_span } else { 0.0 };
        let dist = (dx * dx + dy * dy).sqrt();
        if dist < 1e-4 {
            let mut exact = vec![0.0; bs.samples.len()];
            exact[i] = 1.0;
            return exact;
        }
        raw.push(1.0 / (dist * dist + 1e-4));
    }
    let sum: f32 = raw.iter().sum::<f32>().max(1e-6);
    raw.into_iter().map(|w| w / sum).collect()
}
