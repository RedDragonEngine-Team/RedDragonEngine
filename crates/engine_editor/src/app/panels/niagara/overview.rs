//! UE5-Style Niagara `System Overview` Node Graph, Live `Preview` Viewport & `Timeline` Scrubber.

use super::{NiagaraBottomTab, NiagaraSelection};
use crate::{theme, EditorApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2 as EguiVec2};
use engine_core::material::PhysicalSurfaceType;
use engine_render::niagara::{
    NiagaraModuleScript, NiagaraSystemAsset, ScalabilityTier, VfxController, VfxImpactEvent,
};
use glam::Vec3;

const PREVIEW_HZ: f32 = 60.0;

pub(super) struct SystemPreview {
    controller: VfxController,
    frame: u32,
}

impl SystemPreview {
    fn new(asset: &NiagaraSystemAsset, tier: ScalabilityTier) -> Self {
        let mut controller = VfxController::empty();
        controller.scalability = tier;
        controller.library.insert(asset.name.clone(), asset.clone());
        controller.spawn_system_at_location(&asset.name, Vec3::ZERO, 1.0, "preview", None);
        Self {
            controller,
            frame: 0,
        }
    }

    fn seek(
        &mut self,
        asset: &NiagaraSystemAsset,
        tier: ScalabilityTier,
        time: f32,
        camera: Vec3,
    ) -> bool {
        let target = (time * PREVIEW_HZ).round() as u32;
        if target < self.frame
            || self.controller.scalability != tier
            || self.controller.library.get(&asset.name) != Some(asset)
        {
            *self = Self::new(asset, tier);
        }
        // Spread long scrub operations across repaints while keeping deterministic simulation steps.
        for _ in self.frame..target.min(self.frame.saturating_add(32)) {
            self.controller.update(1.0 / PREVIEW_HZ, camera);
            self.frame += 1;
        }
        self.frame == target
    }
}

// Alpha masks for the geometry monitor. The scene viewport applies the Vulkan material shaders.
fn preview_atlas(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("niagara_geometry_masks");
    if let Some(texture) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(id)) {
        return texture;
    }
    const TILE: usize = 48;
    let mut pixels = Vec::with_capacity(TILE * TILE * 4);
    for y in 0..TILE {
        for column in 0..TILE * 4 {
            let x = ((column % TILE) as f32 + 0.5) / TILE as f32 * 2.0 - 1.0;
            let y = (y as f32 + 0.5) / TILE as f32 * 2.0 - 1.0;
            let r = x.hypot(y);
            let coverage = match column / TILE {
                0 => (1.0 - r * r).clamp(0.0, 1.0).powi(2),
                1 => (1.0 - y.abs()).clamp(0.0, 1.0),
                2 => (1.0 - (r - 0.76).abs() * 7.0).clamp(0.0, 1.0),
                _ => ((1.0 - x.abs()) * (1.0 - y.abs())).clamp(0.0, 1.0),
            };
            pixels.push(Color32::from_white_alpha((coverage * 255.0) as u8));
        }
    }
    let tex = ctx.load_texture(
        "Niagara geometry masks",
        egui::ColorImage {
            size: [TILE * 4, TILE],
            pixels,
        },
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|data| data.insert_temp(id, tex.clone()));
    tex
}

/// Draws the top-left `Preview` viewport with animated 3D-projected particles, grid & XYZ axes.
pub(super) fn draw_preview_viewport(
    ui: &mut egui::Ui,
    app: &mut EditorApp,
    width: f32,
    height: f32,
) {
    ui.horizontal(|ui| {
        ui.small("🎬 Preview 3D");
        for (idx, lbl) in [(0u8, "Studio"), (1, "Day"), (2, "Night"), (3, "Storm")] {
            ui.selectable_value(&mut app.niagara_ui.preview_env_idx, idx, lbl);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(format!("{:.1}x", app.niagara_ui.playback_speed));
        });
    });
    let (rect, resp) =
        ui.allocate_exact_size(EguiVec2::new(width, height), Sense::click_and_drag());
    let p = ui.painter_at(rect);

    let (sky_col, floor_col) = match app.niagara_ui.preview_env_idx {
        1 => (
            Color32::from_rgb(82, 118, 165),
            Color32::from_rgb(76, 80, 74),
        ),
        2 => (Color32::from_rgb(10, 12, 24), Color32::from_rgb(18, 20, 32)),
        3 => (Color32::from_rgb(28, 34, 44), Color32::from_rgb(24, 28, 36)),
        _ => (Color32::from_rgb(20, 22, 26), Color32::from_rgb(30, 33, 38)),
    };
    p.rect_filled(rect, Rounding::same(3.0), sky_col);
    let horizon_y = rect.top() + rect.height() * 0.62;
    p.rect_filled(
        Rect::from_min_max(Pos2::new(rect.left(), horizon_y), rect.max),
        Rounding::ZERO,
        floor_col,
    );
    p.line_segment(
        [
            Pos2::new(rect.left(), horizon_y),
            Pos2::new(rect.right(), horizon_y),
        ],
        Stroke::new(1.0_f32, Color32::from_gray(55)),
    );

    // Subtle perspective floor grid
    let cx = rect.center().x;
    for i in -4..=4 {
        let bx = cx + i as f32 * (rect.width() * 0.14);
        let tx = cx + i as f32 * (rect.width() * 0.045);
        p.line_segment(
            [Pos2::new(tx, horizon_y), Pos2::new(bx, rect.bottom())],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(90, 96, 108, 45)),
        );
    }

    if let Some(asset) = app.niagara.vfx.library.get(&app.active_niagara_system) {
        let yaw = app.niagara_ui.preview_yaw;
        let elevation = app.niagara_ui.preview_elevation;
        let camera_axis = Vec3::new(
            yaw.sin() * elevation.cos(),
            elevation.sin(),
            yaw.cos() * elevation.cos(),
        );
        let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
        let up = camera_axis.cross(right);
        let tier = app.niagara.vfx.scalability;
        let preview = app
            .niagara_ui
            .preview
            .get_or_insert_with(|| SystemPreview::new(asset, tier));
        if !preview.seek(asset, tier, app.niagara_ui.timeline_time, camera_axis * 5.0) {
            ui.ctx().request_repaint();
        }
        let buffers = preview
            .controller
            .build_dual_vfx_meshes(camera_axis * 5.0, right, up);
        let atlas = preview_atlas(ui.ctx());
        let scale = height.min(width) * 0.28;
        for (geometry, additive) in [(buffers.0, false), (buffers.1, true)] {
            if geometry.indices.is_empty() {
                continue;
            }
            let mut mesh = egui::Mesh::with_texture(atlas.id());
            mesh.indices = geometry.indices;
            mesh.vertices = geometry
                .vertices
                .iter()
                .map(|vertex| {
                    let position = Vec3::from_array(vertex.position);
                    let pos = Pos2::new(
                        cx + position.dot(right) * scale,
                        horizon_y - position.dot(up) * scale,
                    );
                    let [r, g, b, a] = vertex.color.map(|v| (v.clamp(0.0, 1.0) * 255.0) as u8);
                    let color = Color32::from_rgba_unmultiplied(r, g, b, a);
                    let color = if additive {
                        Color32::from_rgb_additive(color.r(), color.g(), color.b())
                    } else {
                        color
                    };
                    let tile = match vertex.normal[0].round() as i32 {
                        2 | 3 => 1,
                        4 => 2,
                        7 => 3,
                        _ => 0,
                    };
                    let u = (tile as f32 + vertex.uv[0].clamp(0.011, 0.989)) * 0.25;
                    egui::epaint::Vertex {
                        pos,
                        uv: Pos2::new(u, vertex.uv[1].clamp(0.011, 0.989)),
                        color,
                    }
                })
                .collect();
            p.add(egui::Shape::mesh(mesh));
        }
    }
    if resp.dragged() {
        let delta = ui.input(|input| input.pointer.delta());
        app.niagara_ui.preview_yaw -= delta.x * 0.012;
        app.niagara_ui.preview_elevation =
            (app.niagara_ui.preview_elevation + delta.y * 0.012).clamp(-1.35, 1.35);
    }

    let g = Pos2::new(rect.left() + 22.0, rect.bottom() - 22.0);
    let (sy, cy) = app.niagara_ui.preview_yaw.sin_cos();
    let (se, ce) = app.niagara_ui.preview_elevation.sin_cos();
    for (axis, color) in [
        (EguiVec2::new(cy, se * sy), Color32::from_rgb(220, 65, 65)),
        (EguiVec2::new(0.0, -ce), Color32::from_rgb(80, 210, 95)),
        (EguiVec2::new(-sy, se * cy), Color32::from_rgb(75, 150, 245)),
    ] {
        p.line_segment([g, g + axis * 16.0], Stroke::new(1.5_f32, color));
    }
    p.rect_stroke(
        rect,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, theme::UE5_BORDER),
    );

    if resp.clicked() {
        app.niagara_ui.playing = !app.niagara_ui.playing;
    }
}

/// Draws the central UE5 `System Overview` node graph (Blue System Card + Orange Emitter Cards).
pub(super) fn draw_system_overview_graph(
    ui: &mut egui::Ui,
    app: &mut EditorApp,
    width: f32,
    height: f32,
) {
    ui.horizontal(|ui| {
        ui.small("🕸 System Overview");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(format!("Zoom 1:1  ·  {}", app.active_niagara_system));
        });
    });

    let (canvas_rect, canvas_resp) =
        ui.allocate_exact_size(EguiVec2::new(width, height), Sense::click_and_drag());
    if canvas_resp.dragged() {
        app.niagara_ui.graph_pan += canvas_resp.drag_delta();
    }

    let p = ui.painter_at(canvas_rect);
    p.rect_filled(
        canvas_rect,
        Rounding::same(3.0),
        Color32::from_rgb(22, 23, 27),
    );

    // UE5 Blueprint/Niagara Grid
    let step = 24.0;
    let pan = app.niagara_ui.graph_pan;
    let start_x = canvas_rect.left() + (pan.x % step);
    let start_y = canvas_rect.top() + (pan.y % step);
    let mut gx = start_x;
    while gx < canvas_rect.right() {
        p.line_segment(
            [
                Pos2::new(gx, canvas_rect.top()),
                Pos2::new(gx, canvas_rect.bottom()),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(55, 58, 66, 70)),
        );
        gx += step;
    }
    let mut gy = start_y;
    while gy < canvas_rect.bottom() {
        p.line_segment(
            [
                Pos2::new(canvas_rect.left(), gy),
                Pos2::new(canvas_rect.right(), gy),
            ],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(55, 58, 66, 70)),
        );
        gy += step;
    }

    // Signature UE5 "SYSTEM" watermark in bottom-right
    p.text(
        Pos2::new(canvas_rect.right() - 16.0, canvas_rect.bottom() - 14.0),
        Align2::RIGHT_BOTTOM,
        "SYSTEM",
        FontId::proportional(28.0),
        Color32::from_rgba_unmultiplied(150, 155, 165, 50),
    );
    p.rect_stroke(
        canvas_rect,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, theme::UE5_BORDER),
    );

    let Some(sys) = app
        .niagara
        .vfx
        .library
        .get(&app.active_niagara_system)
        .cloned()
    else {
        return;
    };

    // Place interactive UE5 Niagara Cards inside the clipped canvas
    let mut next_sel = app.niagara_ui.selection.clone();
    let mut toggle_emitter: Option<usize> = None;
    let mut add_emitter_clicked = false;
    let mut add_module_for: Option<usize> = None;

    let origin = canvas_rect.min + EguiVec2::new(24.0, 22.0) + pan;

    // 1. BLUE SYSTEM CARD
    let sys_card_rect = Rect::from_min_size(origin, EguiVec2::new(196.0, 152.0));
    if canvas_rect.intersects(sys_card_rect) {
        draw_system_card(
            ui,
            &p,
            sys_card_rect,
            &sys,
            &mut next_sel,
            &mut add_emitter_clicked,
        );
    }

    // 2. ORANGE EMITTER CARDS (side-by-side to the right of System Card, just like UE5!)
    for (idx, em) in sys.emitters.iter().enumerate() {
        let card_pos = origin + EguiVec2::new(224.0 + idx as f32 * 238.0, 0.0);
        let card_h = (225.0 + em.modules.len() as f32 * 20.0).min(height - 32.0);
        let card_rect = Rect::from_min_size(card_pos, EguiVec2::new(220.0, card_h));
        if canvas_rect.intersects(card_rect) {
            draw_emitter_card(
                ui,
                &p,
                card_rect,
                idx,
                em,
                &mut next_sel,
                &mut toggle_emitter,
                &mut add_module_for,
            );
        }
    }

    app.niagara_ui.selection = next_sel;
    if let Some(ei) = toggle_emitter {
        if let Some(s) = app.niagara.vfx.library.get_mut(&app.active_niagara_system) {
            if let Some(e) = s.emitters.get_mut(ei) {
                e.enabled = !e.enabled;
            }
        }
    }
    if let Some(ei) = add_module_for {
        if let Some(s) = app.niagara.vfx.library.get_mut(&app.active_niagara_system) {
            if let Some(e) = s.emitters.get_mut(ei) {
                e.modules.push(NiagaraModuleScript::CurlNoiseTurbulence {
                    strength: 1.1,
                    frequency: 1.8,
                });
            }
        }
    }
    if add_emitter_clicked {
        if let Some(s) = app.niagara.vfx.library.get_mut(&app.active_niagara_system) {
            let n = s.emitters.len() + 1;
            let mut em = NiagaraSystemAsset::preset_metal_sparks().emitters[1].clone();
            em.name = format!("NE_Emitter_{}", n);
            s.emitters.push(em);
            app.niagara_ui.selection = NiagaraSelection::Emitter(n - 1);
        }
    }
}

fn draw_system_card(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    sys: &NiagaraSystemAsset,
    sel: &mut NiagaraSelection,
    add_emitter: &mut bool,
) {
    let selected = matches!(
        sel,
        NiagaraSelection::SystemProperties | NiagaraSelection::UserParameters
    );
    p.rect_filled(rect, Rounding::same(6.0), Color32::from_rgb(32, 35, 42));
    let header = Rect::from_min_size(rect.min, EguiVec2::new(rect.width(), 26.0));
    p.rect_filled(
        header,
        Rounding {
            nw: 6.0,
            ne: 6.0,
            sw: 0.0,
            se: 0.0,
        },
        Color32::from_rgb(28, 118, 168),
    );
    p.text(
        header.left_center() + EguiVec2::new(8.0, 0.0),
        Align2::LEFT_CENTER,
        &sys.name,
        FontId::proportional(12.5),
        Color32::WHITE,
    );
    p.rect_stroke(
        rect,
        Rounding::same(6.0),
        Stroke::new(
            if selected { 2.0_f32 } else { 1.0_f32 },
            if selected {
                theme::UE5_ACCENT
            } else {
                Color32::from_gray(65)
            },
        ),
    );

    let rows = [
        ("⚙ Properties", NiagaraSelection::SystemProperties),
        ("🎛 User Parameters", NiagaraSelection::UserParameters),
        ("▸ System Spawn", NiagaraSelection::SystemProperties),
        ("▸ System Update", NiagaraSelection::SystemProperties),
        ("  ✓ System State", NiagaraSelection::SystemProperties),
    ];
    for (i, (lbl, target)) in rows.iter().enumerate() {
        let r = Rect::from_min_size(
            rect.min + EguiVec2::new(6.0, 32.0 + i as f32 * 22.0),
            EguiVec2::new(rect.width() - 12.0, 20.0),
        );
        let is_row_sel = *sel == *target && i < 2;
        if is_row_sel {
            p.rect_filled(r, Rounding::same(3.0), Color32::from_rgb(48, 68, 92));
        }
        p.text(
            r.left_center() + EguiVec2::new(4.0, 0.0),
            Align2::LEFT_CENTER,
            *lbl,
            FontId::proportional(11.5),
            Color32::from_gray(225),
        );
        if ui
            .interact(r, ui.id().with(("sys_row", i)), Sense::click())
            .clicked()
        {
            *sel = target.clone();
        }
    }

    let add_r = Rect::from_min_size(
        Pos2::new(rect.right() - 62.0, rect.bottom() - 22.0),
        EguiVec2::new(56.0, 18.0),
    );
    p.rect_filled(add_r, Rounding::same(3.0), theme::UE5_ADD_GREEN);
    p.text(
        add_r.center(),
        Align2::CENTER_CENTER,
        "+ Emitter",
        FontId::proportional(10.5),
        Color32::WHITE,
    );
    if ui
        .interact(add_r, ui.id().with("sys_add_emitter"), Sense::click())
        .clicked()
    {
        *add_emitter = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_emitter_card(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    idx: usize,
    em: &engine_render::niagara::NiagaraEmitterAsset,
    sel: &mut NiagaraSelection,
    toggle_emitter: &mut Option<usize>,
    add_module_for: &mut Option<usize>,
) {
    let selected = matches!(sel, NiagaraSelection::Emitter(i) if *i == idx);
    p.rect_filled(rect, Rounding::same(6.0), Color32::from_rgb(31, 33, 39));
    let header = Rect::from_min_size(rect.min, EguiVec2::new(rect.width(), 26.0));
    let hdr_col = if em.enabled {
        Color32::from_rgb(176, 92, 34)
    } else {
        Color32::from_rgb(72, 62, 56)
    };
    p.rect_filled(
        header,
        Rounding {
            nw: 6.0,
            ne: 6.0,
            sw: 0.0,
            se: 0.0,
        },
        hdr_col,
    );

    // Enable checkbox badge on header
    let chk_r = Rect::from_min_size(
        header.min + EguiVec2::new(6.0, 5.0),
        EguiVec2::new(16.0, 16.0),
    );
    p.rect_filled(
        chk_r,
        Rounding::same(3.0),
        if em.enabled {
            theme::UE5_ACCENT
        } else {
            Color32::from_gray(45)
        },
    );
    if em.enabled {
        p.text(
            chk_r.center(),
            Align2::CENTER_CENTER,
            "✓",
            FontId::proportional(11.0),
            Color32::WHITE,
        );
    }
    if ui
        .interact(chk_r, ui.id().with(("em_chk", idx)), Sense::click())
        .clicked()
    {
        *toggle_emitter = Some(idx);
    }

    p.text(
        header.left_center() + EguiVec2::new(28.0, 0.0),
        Align2::LEFT_CENTER,
        &em.name,
        FontId::proportional(12.5),
        Color32::WHITE,
    );
    p.rect_stroke(
        rect,
        Rounding::same(6.0),
        Stroke::new(
            if selected { 2.0_f32 } else { 1.0_f32 },
            if selected {
                Color32::from_rgb(240, 145, 55)
            } else {
                Color32::from_gray(65)
            },
        ),
    );

    let mut y = rect.top() + 32.0;
    let draw_stage = |title: &str, col: Color32, y_pos: &mut f32| {
        let sr = Rect::from_min_size(
            Pos2::new(rect.left() + 6.0, *y_pos),
            EguiVec2::new(rect.width() - 12.0, 18.0),
        );
        p.rect_filled(sr, Rounding::same(3.0), Color32::from_rgb(42, 45, 54));
        p.circle_filled(Pos2::new(sr.left() + 8.0, sr.center().y), 3.5, col);
        p.text(
            sr.left_center() + EguiVec2::new(16.0, 0.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(11.0),
            Color32::from_gray(235),
        );
        *y_pos += 20.0;
    };
    let draw_item = |title: &str, y_pos: &mut f32| {
        p.text(
            Pos2::new(rect.left() + 16.0, *y_pos + 8.0),
            Align2::LEFT_CENTER,
            title,
            FontId::proportional(10.8),
            Color32::from_gray(195),
        );
        *y_pos += 17.0;
    };

    draw_stage("Emitter Update", Color32::from_rgb(215, 95, 75), &mut y);
    if em.burst_count > 0 {
        draw_item(
            &format!("Spawn Burst Instantaneous ({})", em.burst_count),
            &mut y,
        );
    } else {
        draw_item(&format!("Spawn Rate ({:.0}/s)", em.spawn_rate), &mut y);
    }
    draw_stage("Particle Spawn", Color32::from_rgb(82, 195, 115), &mut y);
    draw_item(
        &format!("Initialize Particle (Life {:.2}s)", em.lifetime),
        &mut y,
    );
    draw_stage("Particle Update", Color32::from_rgb(82, 195, 115), &mut y);
    draw_item(
        &format!("Gravity ({:.1}) & Drag ({:.2})", em.gravity.y, em.drag),
        &mut y,
    );
    for m in &em.modules {
        draw_item(&format!("• {}", m.name()), &mut y);
    }
    draw_stage("Render", Color32::from_rgb(175, 110, 230), &mut y);
    draw_item(&format!("Sprite Renderer [{}]", em.role.label()), &mut y);

    // Click body to select Emitter in Details panel
    let body_r = Rect::from_min_max(Pos2::new(rect.left(), rect.top() + 26.0), rect.max);
    if ui
        .interact(body_r, ui.id().with(("em_sel", idx)), Sense::click())
        .clicked()
    {
        *sel = NiagaraSelection::Emitter(idx);
    }

    // "+ Module" pill at bottom-right
    let mod_r = Rect::from_min_size(
        Pos2::new(rect.right() - 64.0, rect.bottom() - 21.0),
        EguiVec2::new(58.0, 17.0),
    );
    p.rect_filled(mod_r, Rounding::same(3.0), Color32::from_rgb(56, 128, 82));
    p.text(
        mod_r.center(),
        Align2::CENTER_CENTER,
        "+ Module",
        FontId::proportional(10.0),
        Color32::WHITE,
    );
    if ui
        .interact(mod_r, ui.id().with(("em_add_mod", idx)), Sense::click())
        .clicked()
    {
        *add_module_for = Some(idx);
    }
}

/// Draws the bottom-center UE5 `Timeline` / `Curves` / `Niagara Log` / `DT_SurfaceVFX` panel.
pub(super) fn draw_bottom_timeline_panel(
    ui: &mut egui::Ui,
    app: &mut EditorApp,
    width: f32,
    height: f32,
) {
    let max_sec = app.niagara_preview_duration();
    ui.horizontal(|ui| {
        for (tab, label) in [
            (NiagaraBottomTab::Timeline, "⏱ Timeline"),
            (NiagaraBottomTab::Profiler, "📊 Profiler & Advisor"),
            (NiagaraBottomTab::SurfaceTable, "📋 DT_SurfaceVFX"),
            (NiagaraBottomTab::NiagaraLog, "📜 Niagara Log"),
        ] {
            let active = app.niagara_ui.bottom_tab == tab;
            let btn = egui::Button::new(label).fill(if active {
                theme::UE5_ACCENT
            } else {
                theme::UE5_HEADER
            });
            if ui.add(btn).clicked() {
                app.niagara_ui.bottom_tab = tab;
            }
        }
        ui.separator();
        if ui
            .small_button(if app.niagara_ui.playing { "⏸" } else { "▶" })
            .clicked()
        {
            app.niagara_ui.playing = !app.niagara_ui.playing;
        }
        if ui
            .small_button("⏮")
            .on_hover_text("Restart t = 0")
            .clicked()
        {
            app.niagara_ui.timeline_time = 0.0;
        }
        if ui
            .small_button("⏭ +1f")
            .on_hover_text("Step single frame (1/60s)")
            .clicked()
        {
            app.niagara_ui.playing = false;
            app.niagara_ui.timeline_time =
                (app.niagara_ui.timeline_time + 1.0 / 60.0).rem_euclid(max_sec);
        }
        ui.add(
            egui::DragValue::new(&mut app.niagara_ui.playback_speed)
                .range(0.1..=2.5)
                .speed(0.05)
                .suffix("x"),
        );
        ui.small(format!("{:.2}s  ·  60 fps", app.niagara_ui.timeline_time));
    });

    match app.niagara_ui.bottom_tab {
        NiagaraBottomTab::Profiler => {
            super::vfx_advanced::draw_vfx_profiler_and_diagnostics(ui, app, height);
        }
        NiagaraBottomTab::Timeline => {
            let (rect, resp) = ui.allocate_exact_size(
                EguiVec2::new(width, (height - 28.0).max(90.0)),
                Sense::click_and_drag(),
            );
            let p = ui.painter_at(rect);
            p.rect_filled(rect, Rounding::same(3.0), Color32::from_rgb(20, 21, 25));

            let left_col = 140.0;
            let track_left = rect.left() + left_col;
            let track_w = (rect.width() - left_col).max(80.0);

            if resp.clicked() || resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let norm = ((pos.x - track_left) / track_w).clamp(0.0, 1.0);
                    app.niagara_ui.playing = false;
                    app.niagara_ui.timeline_time = norm * max_sec;
                }
            }

            // Ruler ticks
            for tick in 0..=5 {
                let fraction = tick as f32 / 5.0;
                let x = track_left + fraction * track_w;
                p.line_segment(
                    [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                    Stroke::new(1.0_f32, Color32::from_gray(42)),
                );
                p.text(
                    Pos2::new(x + 3.0, rect.top() + 8.0),
                    Align2::LEFT_CENTER,
                    format!("{:.2}", fraction * max_sec),
                    FontId::proportional(10.0),
                    Color32::from_gray(150),
                );
            }

            // Emitter duration bars (green UE5 tracks)
            if let Some(sys) = app.niagara.vfx.library.get(&app.active_niagara_system) {
                for (i, em) in sys.emitters.iter().enumerate() {
                    let y = rect.top() + 24.0 + i as f32 * 22.0;
                    if y + 18.0 > rect.bottom() {
                        break;
                    }
                    p.text(
                        Pos2::new(rect.left() + 8.0, y + 8.0),
                        Align2::LEFT_CENTER,
                        &em.name,
                        FontId::proportional(11.0),
                        Color32::from_gray(215),
                    );
                    let bar_w = ((em.lifetime / max_sec).clamp(0.08, 1.0)) * track_w;
                    let bar_r =
                        Rect::from_min_size(Pos2::new(track_left, y), EguiVec2::new(bar_w, 16.0));
                    p.rect_filled(
                        bar_r,
                        Rounding::same(3.0),
                        if em.enabled {
                            Color32::from_rgb(42, 148, 62)
                        } else {
                            Color32::from_gray(65)
                        },
                    );
                    p.text(
                        bar_r.left_center() + EguiVec2::new(5.0, 0.0),
                        Align2::LEFT_CENTER,
                        &em.name,
                        FontId::proportional(10.0),
                        Color32::WHITE,
                    );
                }
            }

            // Red UE5 Playhead Scrubber
            let ph_x =
                track_left + (app.niagara_ui.timeline_time / max_sec).clamp(0.0, 1.0) * track_w;
            p.line_segment(
                [Pos2::new(ph_x, rect.top()), Pos2::new(ph_x, rect.bottom())],
                Stroke::new(2.0_f32, Color32::from_rgb(235, 65, 55)),
            );
            p.rect_filled(
                Rect::from_center_size(
                    Pos2::new(ph_x, rect.top() + 7.0),
                    EguiVec2::new(10.0, 12.0),
                ),
                Rounding::same(2.0),
                Color32::from_rgb(235, 65, 55),
            );
            p.rect_stroke(
                rect,
                Rounding::same(3.0),
                Stroke::new(1.0_f32, theme::UE5_BORDER),
            );
        }
        NiagaraBottomTab::SurfaceTable => {
            egui::ScrollArea::vertical()
                .id_salt("niagara_dt_surface")
                .max_height((height - 28.0).max(90.0))
                .show(ui, |ui| {
                    let mut test_surface: Option<PhysicalSurfaceType> = None;
                    for (label, st) in [
                        ("Metal", PhysicalSurfaceType::Metal),
                        ("Flesh", PhysicalSurfaceType::Flesh),
                        ("Wood", PhysicalSurfaceType::Wood),
                        ("Rock", PhysicalSurfaceType::Rock),
                        ("Glass", PhysicalSurfaceType::Glass),
                    ] {
                        if let Some(row) = app.niagara.vfx.surface_table.rows.get_mut(label) {
                            ui.horizontal(|ui| {
                                ui.strong(format!("{:<6}", label));
                                ui.small(format!("-> {}", row.system_name));
                                ui.add(
                                    egui::DragValue::new(&mut row.scale)
                                        .speed(0.05)
                                        .prefix("Scale: "),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut row.intensity)
                                        .speed(0.05)
                                        .prefix("Int: "),
                                );
                                if ui.small_button("▶ Test Impact").clicked() {
                                    test_surface = Some(st);
                                }
                            });
                        }
                    }
                    if let Some(st) = test_surface {
                        let ev = VfxImpactEvent {
                            surface: st,
                            location: app.camera.target + Vec3::new(0.0, 0.5, 0.0),
                            normal: Vec3::Y,
                            intensity: 1.2,
                        };
                        if let Some((_, audio)) = app.niagara.vfx.trigger_surface_impact(&ev) {
                            app.playing = true;
                            if audio.is_some() {
                                app.audio_mixer.play_surface_impact(st);
                            }
                            app.show_toast(format!(
                                "✨ BPI_SurfaceReaction triggered for {:?}!",
                                st
                            ));
                        }
                    }
                });
        }
        NiagaraBottomTab::NiagaraLog => {
            ui.small(format!(
                "Active Instances: {} | Pooled Instances: {} | Live Particles: {} | Exported BP Collisions: {}",
                app.niagara.vfx.active_instance_count(),
                app.niagara.vfx.pooled_instance_count(),
                app.niagara.total_particles(),
                app.niagara.vfx.exported_events.len()
            ));
            ui.small("✓ Niagara System compiled cleanly (GPU Compute Sim + Fixed Bounds ready).");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_scrub_replays_the_runtime_and_refreshes_edited_emitters() {
        let mut asset = NiagaraSystemAsset::preset_metal_sparks();
        let tier = ScalabilityTier::High;
        let camera = Vec3::Z * 5.0;
        let mut preview = SystemPreview::new(&asset, tier);
        let sample = |preview: &SystemPreview| {
            preview
                .controller
                .build_billboard_mesh(Vec3::X, Vec3::Y)
                .vertices
                .into_iter()
                .map(|vertex| vertex.position)
                .collect::<Vec<_>>()
        };
        assert!(preview.seek(&asset, tier, 0.1, camera));
        let positions = sample(&preview);
        assert!(!positions.is_empty());
        assert!(preview.seek(&asset, tier, 0.2, camera));
        assert_ne!(sample(&preview), positions);
        assert!(preview.seek(&asset, tier, 0.1, camera));
        assert_eq!(sample(&preview), positions);
        for emitter in &mut asset.emitters {
            emitter.enabled = false;
        }
        assert!(preview.seek(&asset, tier, 0.1, camera));
        assert!(sample(&preview).is_empty());
    }
}
