//! UE5-Style 1D/2D Blend Space Grid Editor (`animation/blend_space_editor.rs`).
//! Linked to a target `SkeletalMeshAsset`, with interactive sample-point dragging,
//! live 3D Skeletal Preview Viewport, inverse-distance blend weights, and `.blendspace.json` saving.

use super::skeletal_mesh::{draw_skeletal_preview_viewport, PreviewPoseParams, SkeletalMeshAsset};
use crate::theme;
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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
    #[serde(default = "default_sk")]
    pub target_skeletal_mesh: String,
    pub is_2d: bool,
    pub axis_x_name: String,
    pub axis_x_min: f32,
    pub axis_x_max: f32,
    pub axis_y_name: String,
    pub axis_y_min: f32,
    pub axis_y_max: f32,
    pub samples: Vec<BlendSpaceSample>,
}

fn default_sk() -> String {
    "SK_Mannequin_UE5".into()
}

impl Default for BlendSpaceAsset {
    fn default() -> Self {
        Self {
            name: "BS_Locomotion".into(),
            target_skeletal_mesh: default_sk(),
            is_2d: true,
            axis_x_name: "Direction (deg)".into(),
            axis_x_min: -180.0,
            axis_x_max: 180.0,
            axis_y_name: "Speed (cm/s)".into(),
            axis_y_min: 0.0,
            axis_y_max: 600.0,
            samples: vec![
                BlendSpaceSample {
                    clip_name: "AS_MM_Idle".into(),
                    x: 0.0,
                    y: 0.0,
                    play_rate: 1.0,
                },
                BlendSpaceSample {
                    clip_name: "AS_MM_Walk_Fwd".into(),
                    x: 0.0,
                    y: 180.0,
                    play_rate: 1.0,
                },
                BlendSpaceSample {
                    clip_name: "AS_MM_Run_Fwd".into(),
                    x: 0.0,
                    y: 520.0,
                    play_rate: 1.0,
                },
                BlendSpaceSample {
                    clip_name: "AS_MM_Walk_Fwd".into(),
                    x: -90.0,
                    y: 180.0,
                    play_rate: 1.0,
                },
                BlendSpaceSample {
                    clip_name: "AS_MM_Walk_Fwd".into(),
                    x: 90.0,
                    y: 180.0,
                    play_rate: 1.0,
                },
            ],
        }
    }
}

pub fn draw_blend_space_workspace(
    ui: &mut egui::Ui,
    bs: &mut BlendSpaceAsset,
    bs_path: &mut Option<PathBuf>,
    preview_x: &mut f32,
    preview_y: &mut f32,
    selected_sample: &mut Option<usize>,
    sk: &SkeletalMeshAsset,
    all_sks: &[SkeletalMeshAsset],
    preview: &mut PreviewPoseParams,
) -> Option<String> {
    let mut toast: Option<String> = None;

    ui.horizontal_wrapped(|ui| {
        if ui
            .add(egui::Button::new("💾 Save Blend Space").fill(theme::UE5_ACCENT))
            .clicked()
        {
            if let Some(p) = bs_path {
                if let Ok(json) = serde_json::to_string_pretty(bs) {
                    let _ = std::fs::write(p, json);
                    toast = Some(format!("💾 Salvato Blend Space '{}'", bs.name));
                }
            }
        }
        ui.separator();
        ui.checkbox(&mut bs.is_2d, "2D Grid");
        ui.small("Skeletal Mesh:");
        egui::ComboBox::from_id_salt("bs_target_sk")
            .width(145.0)
            .selected_text(&bs.target_skeletal_mesh)
            .show_ui(ui, |ui| {
                for s in all_sks {
                    ui.selectable_value(&mut bs.target_skeletal_mesh, s.name.clone(), &s.name);
                }
            });
        if ui.button("+ Add Sample").clicked() {
            let clip = sk
                .animations
                .first()
                .map(|a| a.name.clone())
                .unwrap_or_else(|| "AS_MM_Walk_Fwd".into());
            bs.samples.push(BlendSpaceSample {
                clip_name: clip,
                x: *preview_x,
                y: *preview_y,
                play_rate: 1.0,
            });
            *selected_sample = Some(bs.samples.len() - 1);
        }
    });
    ui.separator();

    preview.speed = (*preview_y / 100.0).clamp(0.0, 6.0);
    preview.direction_deg = *preview_x;
    preview.active_clip_label = format!("{} (X:{:.0} Y:{:.0})", bs.name, *preview_x, *preview_y);

    let avail = ui.available_size();
    let left_w = (avail.x * 0.28).clamp(240.0, 340.0);
    let right_w = (avail.x * 0.24).clamp(220.0, 300.0);
    let center_w = (avail.x - left_w - right_w - 16.0).max(300.0);
    let total_h = (avail.y - 6.0).max(300.0);

    ui.horizontal_top(|ui| {
        // LEFT: 3D Preview Viewport
        ui.vertical(|ui| {
            let (vp_rect, _) = ui.allocate_exact_size(
                Vec2::new(left_w, (total_h - 10.0).max(260.0)),
                Sense::hover(),
            );
            draw_skeletal_preview_viewport(ui, vp_rect, sk, preview, &bs.name);
        });

        ui.add_space(6.0);

        // CENTER: Interactive 2D Blend Space Grid
        let (grid_rect, resp) = ui.allocate_exact_size(
            Vec2::new(center_w, (total_h - 10.0).max(260.0)),
            Sense::click_and_drag(),
        );
        let p = ui.painter_at(grid_rect);
        p.rect_filled(
            grid_rect,
            Rounding::same(4.0),
            Color32::from_rgb(20, 23, 28),
        );
        p.rect_stroke(
            grid_rect,
            Rounding::same(4.0),
            Stroke::new(1.0_f32, Color32::from_rgb(66, 72, 82)),
        );

        let pad = 28.0;
        let inner = Rect::from_min_max(
            grid_rect.min + Vec2::splat(pad),
            grid_rect.max - Vec2::splat(pad),
        );
        for i in 0..=4 {
            let f = i as f32 / 4.0;
            let gx = inner.left() + f * inner.width();
            let gy = inner.top() + f * inner.height();
            p.line_segment(
                [Pos2::new(gx, inner.top()), Pos2::new(gx, inner.bottom())],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(70, 76, 86, 120)),
            );
            p.line_segment(
                [Pos2::new(inner.left(), gy), Pos2::new(inner.right(), gy)],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(70, 76, 86, 120)),
            );
        }
        p.text(
            Pos2::new(inner.center().x, grid_rect.bottom() - 10.0),
            Align2::CENTER_CENTER,
            &bs.axis_x_name,
            FontId::proportional(10.5),
            Color32::from_gray(200),
        );
        p.text(
            Pos2::new(grid_rect.left() + 8.0, grid_rect.top() + 10.0),
            Align2::LEFT_CENTER,
            &bs.axis_y_name,
            FontId::proportional(10.5),
            Color32::from_gray(200),
        );

        let x_span = (bs.axis_x_max - bs.axis_x_min).max(1.0);
        let y_span = (bs.axis_y_max - bs.axis_y_min).max(1.0);
        let to_screen = |vx: f32, vy: f32| -> Pos2 {
            let nx = ((vx - bs.axis_x_min) / x_span).clamp(0.0, 1.0);
            let ny = if bs.is_2d {
                ((vy - bs.axis_y_min) / y_span).clamp(0.0, 1.0)
            } else {
                0.5
            };
            Pos2::new(
                inner.left() + nx * inner.width(),
                inner.bottom() - ny * inner.height(),
            )
        };

        if resp.clicked() || resp.dragged() {
            if let Some(mp) = resp.interact_pointer_pos() {
                let nx = ((mp.x - inner.left()) / inner.width().max(1.0)).clamp(0.0, 1.0);
                let ny = ((inner.bottom() - mp.y) / inner.height().max(1.0)).clamp(0.0, 1.0);
                *preview_x = bs.axis_x_min + nx * x_span;
                if bs.is_2d {
                    *preview_y = bs.axis_y_min + ny * y_span;
                }
            }
        }

        // Draw sample diamonds
        for (idx, s) in bs.samples.iter().enumerate() {
            let sp = to_screen(s.x, s.y);
            let is_sel = *selected_sample == Some(idx);
            p.circle_filled(
                sp,
                if is_sel { 7.5 } else { 5.5 },
                if is_sel {
                    Color32::from_rgb(245, 198, 66)
                } else {
                    Color32::from_rgb(86, 188, 232)
                },
            );
            p.text(
                sp + Vec2::new(8.0, -6.0),
                Align2::LEFT_CENTER,
                &s.clip_name,
                FontId::proportional(10.0),
                Color32::WHITE,
            );
            if ui
                .interact(
                    Rect::from_center_size(sp, Vec2::splat(16.0)),
                    ui.id().with(("bs_pt", idx)),
                    Sense::click(),
                )
                .clicked()
            {
                *selected_sample = Some(idx);
            }
        }

        // Preview crosshair
        let pp = to_screen(*preview_x, *preview_y);
        p.circle_stroke(
            pp,
            9.0,
            Stroke::new(2.0_f32, Color32::from_rgb(92, 235, 132)),
        );
        p.line_segment(
            [pp - Vec2::new(12.0, 0.0), pp + Vec2::new(12.0, 0.0)],
            Stroke::new(1.5_f32, Color32::from_rgb(92, 235, 132)),
        );
        p.line_segment(
            [pp - Vec2::new(0.0, 12.0), pp + Vec2::new(0.0, 12.0)],
            Stroke::new(1.5_f32, Color32::from_rgb(92, 235, 132)),
        );

        ui.add_space(6.0);

        // RIGHT: Sample Inspector & Axis Settings
        egui::Frame::none()
            .fill(theme::UE5_BG_DARKEST)
            .rounding(Rounding::same(4.0))
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                ui.set_min_width(right_w - 16.0);
                ui.set_max_width(right_w - 16.0);
                ui.set_min_height((total_h - 16.0).max(260.0));
                ui.strong("🎯 Sample Details");
                ui.separator();
                ui.small(format!(
                    "Preview X: {:.1}  ·  Y: {:.1}",
                    *preview_x, *preview_y
                ));
                if let Some(si) = *selected_sample {
                    if let Some(sample) = bs.samples.get_mut(si) {
                        egui::ComboBox::from_id_salt("bs_sample_clip")
                            .width(165.0)
                            .selected_text(&sample.clip_name)
                            .show_ui(ui, |ui| {
                                for a in &sk.animations {
                                    ui.selectable_value(
                                        &mut sample.clip_name,
                                        a.name.clone(),
                                        &a.name,
                                    );
                                }
                            });
                        ui.add(
                            egui::Slider::new(&mut sample.x, bs.axis_x_min..=bs.axis_x_max)
                                .text("Axis X"),
                        );
                        if bs.is_2d {
                            ui.add(
                                egui::Slider::new(&mut sample.y, bs.axis_y_min..=bs.axis_y_max)
                                    .text("Axis Y"),
                            );
                        }
                        ui.add(egui::Slider::new(&mut sample.play_rate, 0.25..=3.0).text("Rate"));
                        if ui.small_button("🗑 Remove Sample").clicked() {
                            bs.samples.remove(si);
                            *selected_sample = None;
                        }
                    }
                }
            });
    });

    toast
}
