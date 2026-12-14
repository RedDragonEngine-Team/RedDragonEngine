//! Mandato 50 (WS02, WS03–WS18, WS63) — `DragonUiEguiBackend`: Canonical Shared UI Renderer.
//!
//! Single shared renderer for `DragonUiRuntime` / `UiDrawCommand` across:
//! 1. **Dragon UI Designer** (interactive WYSIWYG canvas + multi-res preview)
//! 2. **Dragon Editor Play In Editor (PIE)**
//! 3. **Standalone Game Runtime (`engine_runtime`)**
//!
//! Renders true per-vertex multi-stop gradients on chamfered/skewed/arbitrary polygons (via `earcutr`),
//! multi-layer `GaugeBar`s (delayed damage trail, shield, variable segments, critical pulse, phase ticks),
//! RichText spans with progressive typewriter reveal and live `DragonInput` device badges,
//! cached project textures (`CharacterPortrait`, `AbilitySlot`, `TargetPanel`, `Image`, `Slot`),
//! and GIS vector cartography (`Minimap` circular mask & `WorldMap` interactive pan/zoom).

use crate::advanced_system::{
    build_chamfer_skew_polygon, lerp_color, sample_gradient, triangulate_polygon_2d,
    CartographicViewData, GaugeConfig, GaugeOrientation, GradientKind, GradientStop, MapMarkerKind,
    TypedDragPayload,
};
use crate::dragon_ui::DragonUiRuntime;
use crate::interaction::{NavDirection, PointerButton};
use crate::responsive::ViewportProfile;
use crate::text_i18n::{parse_rich_text, reveal_rich_text, RichTextSpan};
use crate::{ShapeKind, UiColor, UiDrawCommand, UiRect, WidgetId, WidgetKind, WidgetStyle};
use egui::{
    epaint::{Mesh, Vertex},
    Align2, Color32, ColorImage, Context, FontId, Key, Painter, Pos2, Rect, Rounding, Shape,
    Stroke, TextureHandle, TextureOptions, Vec2,
};
use engine_core::EngineContext;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum ProjectedWorldUiItem {
    EnemyNameplate {
        entity_id: u64,
        screen_pos: [f32; 2],
        body_center_pos: [f32; 2],
        body_half_size: [f32; 2],
        name: String,
        level: u32,
        hp: f32,
        max_hp: f32,
        is_boss: bool,
        is_elite: bool,
        locked_on: bool,
        scale: f32,
    },
    AmbientBubble {
        screen_pos: [f32; 2],
        speaker: String,
        line: String,
    },
    QuestPin {
        screen_pos: [f32; 2],
        label: String,
        distance_m: f32,
    },
    DamageNumber {
        screen_pos: [f32; 2],
        amount: i32,
        is_critical: bool,
        age_norm: f32,
    },
    OffscreenIndicator {
        edge_pos: [f32; 2],
        angle_rad: f32,
        is_boss: bool,
    },
}

#[derive(Default)]
pub struct DragonUiEguiBackend {
    pub project_root: Option<PathBuf>,
    textures: HashMap<String, Option<TextureHandle>>,
    drag_press_origin: Option<(WidgetId, Pos2)>,
    plate_offsets: HashMap<u64, PlateOffset>,
}

impl DragonUiEguiBackend {
    pub fn new(project_root: Option<PathBuf>) -> Self {
        Self {
            project_root,
            textures: HashMap::new(),
            drag_press_origin: None,
            plate_offsets: HashMap::new(),
        }
    }

    pub fn set_project_root(&mut self, root: Option<PathBuf>) {
        if self.project_root != root {
            self.project_root = root;
            self.textures.clear();
            self.plate_offsets.clear();
        }
    }

    pub fn clear_texture_cache(&mut self) {
        self.textures.clear();
    }

    pub fn get_or_load_texture(
        &mut self,
        egui_ctx: &Context,
        asset_path: &str,
    ) -> Option<TextureHandle> {
        let trimmed = asset_path.trim();
        if trimmed.is_empty() {
            return None;
        }
        if let Some(cached) = self.textures.get(trimmed) {
            return cached.clone();
        }
        let resolved = self.resolve_asset_path(trimmed);
        let loaded = resolved.and_then(|full_path| {
            let img = image::open(&full_path).ok()?.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            let pixels = img.into_raw();
            let cimg = ColorImage::from_rgba_unmultiplied(size, &pixels);
            Some(egui_ctx.load_texture(
                format!("dragon_ui_tex::{}", trimmed),
                cimg,
                TextureOptions::LINEAR,
            ))
        });
        self.textures.insert(trimmed.to_string(), loaded.clone());
        loaded
    }

    fn resolve_asset_path(&self, rel: &str) -> Option<PathBuf> {
        let direct = Path::new(rel);
        if direct.is_absolute() && direct.exists() {
            return Some(direct.to_path_buf());
        }
        if let Some(ref root) = self.project_root {
            let p1 = root.join(rel);
            if p1.exists() {
                return Some(p1);
            }
            let p2 = root.join("Content").join(rel);
            if p2.exists() {
                return Some(p2);
            }
            let p3 = root.join("Content/UI/Icons").join(rel);
            if p3.exists() {
                return Some(p3);
            }
        }
        if direct.exists() {
            return Some(direct.to_path_buf());
        }
        None
    }

    /// Full runtime pass: advances `DragonUiRuntime`, routes pointer/keyboard/gamepad events,
    /// updates `DragonInput` blocking flags, and paints all visible layers sharply onto `vp_rect`.
    pub fn render_runtime_overlay(
        &mut self,
        egui_ctx: &Context,
        painter: &Painter,
        vp_rect: Rect,
        runtime: &mut DragonUiRuntime,
        engine_ctx: &EngineContext,
        dt: f32,
    ) {
        runtime.tick(dt);

        // Let anchors use the spare axis without stretching icons or hit targets.
        if !vp_rect.is_positive() {
            return;
        }
        let (profile, ui_scale) = fitted_canvas(vp_rect.size(), runtime.tree.design_resolution);
        let (cmds, mut tel) = runtime.build_composite_draw_list(profile);
        let paint_vp = UiRect {
            x: 0.0,
            y: 0.0,
            width: profile.logical_width(),
            height: profile.logical_height(),
        };
        tel.paint_stats = runtime.paint_compiler.compile(&cmds, paint_vp, runtime.clock_seconds().to_bits() as u64);
        runtime.telemetry = tel;

        // Route pointer & keyboard navigation in design-space coordinates
        let to_design = |p: Pos2| -> [f32; 2] {
            [
                (p.x - vp_rect.left()) / ui_scale,
                (p.y - vp_rect.top()) / ui_scale,
            ]
        };

        let mut pointer_consumed = runtime.blocks_gameplay_input();
        let (ptr_pos, pri_pressed, pri_released, pri_down, sec_pressed, sec_released, shift_held) =
            egui_ctx.input(|i| {
                (
                    i.pointer.hover_pos().or_else(|| i.pointer.interact_pos()),
                    i.pointer.button_pressed(egui::PointerButton::Primary),
                    i.pointer.button_released(egui::PointerButton::Primary),
                    i.pointer.button_down(egui::PointerButton::Primary),
                    i.pointer.button_pressed(egui::PointerButton::Secondary),
                    i.pointer.button_released(egui::PointerButton::Secondary),
                    i.modifiers.shift,
                )
            });

        if let Some(p) = ptr_pos {
            if vp_rect.contains(p) {
                let [dx, dy] = to_design(p);
                if let Some(hit_id) =
                    runtime.route_pointer_move(&cmds, dx, dy, Some(engine_ctx))
                {
                    pointer_consumed = true;
                    // Check drag threshold on draggable slots
                    if pri_down && runtime.active_drag.is_none() {
                        if let Some((orig_id, orig_pos)) = self.drag_press_origin {
                            if orig_id == hit_id && orig_pos.distance(p) > 7.0 {
                                if let Some(w) = runtime.find_widget(orig_id).cloned() {
                                    match w.kind {
                                        WidgetKind::Slot {
                                            slot_index,
                                            item_id: Some(item),
                                            count,
                                            ..
                                        } => {
                                            runtime.begin_drag(
                                                orig_id,
                                                TypedDragPayload::InventoryItem {
                                                    container_id: "player_inventory".into(),
                                                    slot_index,
                                                    item_id: item,
                                                    quantity: count.max(1),
                                                    split_half: shift_held,
                                                },
                                                Some(engine_ctx),
                                            );
                                        }
                                        WidgetKind::AbilitySlot {
                                            slot_index,
                                            ability_id,
                                            ..
                                        } if !ability_id.is_empty() => {
                                            runtime.begin_drag(
                                                orig_id,
                                                TypedDragPayload::AbilityAsset {
                                                    ability_id,
                                                    source_slot: Some(slot_index),
                                                },
                                                Some(engine_ctx),
                                            );
                                        }
                                        _ => {}
                                    }
                                }
                            }
                        }
                    }
                }
                if pri_pressed {
                    if let Some(hit) = runtime.hit_test_interactive(&cmds, dx, dy) {
                        self.drag_press_origin = Some((hit, p));
                    }
                    if runtime.route_pointer_button(
                        &cmds,
                        dx,
                        dy,
                        PointerButton::Primary,
                        true,
                        Some(engine_ctx),
                    ) {
                        pointer_consumed = true;
                    }
                }
                if pri_released {
                    self.drag_press_origin = None;
                    if runtime.route_pointer_button(
                        &cmds,
                        dx,
                        dy,
                        PointerButton::Primary,
                        false,
                        Some(engine_ctx),
                    ) {
                        pointer_consumed = true;
                    }
                }
                if sec_pressed {
                    if runtime.route_pointer_button(
                        &cmds,
                        dx,
                        dy,
                        PointerButton::Secondary,
                        true,
                        Some(engine_ctx),
                    ) {
                        pointer_consumed = true;
                    }
                }
                if sec_released {
                    if runtime.route_pointer_button(
                        &cmds,
                        dx,
                        dy,
                        PointerButton::Secondary,
                        false,
                        Some(engine_ctx),
                    ) {
                        pointer_consumed = true;
                    }
                }
            }
        }

        // Keyboard / Gamepad focus navigation when a modal/menu/dialogue layer is open (`WS18`)
        if runtime.blocks_gameplay_input() {
            egui_ctx.input(|i| {
                if i.key_pressed(Key::ArrowUp) {
                    runtime.route_navigation(NavDirection::Up, Some(engine_ctx));
                } else if i.key_pressed(Key::ArrowDown) {
                    runtime.route_navigation(NavDirection::Down, Some(engine_ctx));
                } else if i.key_pressed(Key::ArrowLeft) {
                    runtime.route_navigation(NavDirection::Left, Some(engine_ctx));
                } else if i.key_pressed(Key::ArrowRight) {
                    runtime.route_navigation(NavDirection::Right, Some(engine_ctx));
                } else if i.key_pressed(Key::Enter) {
                    runtime.route_navigation(NavDirection::Confirm, Some(engine_ctx));
                } else if i.key_pressed(Key::Escape) {
                    runtime.route_navigation(NavDirection::Cancel, Some(engine_ctx));
                }
            });
        }

        {
            let mut di = engine_ctx.dragon_input.write();
            di.pointer_consumed_by_ui = pointer_consumed;
            runtime.sync_input_blocking(&mut di);
        }

        self.paint_command_slice(
            egui_ctx,
            painter,
            vp_rect,
            [ui_scale; 2],
            ui_scale,
            &cmds,
            Some(runtime),
            Some(engine_ctx),
            runtime.clock_seconds(),
        );

        // Paint active Drag & Drop ghost preview on top (`WS16`)
        if let Some((_, ref drag)) = runtime.active_drag {
            if let Some(p) = ptr_pos {
                let ghost = Rect::from_center_size(p, Vec2::new(66.0, 58.0));
                painter.rect_filled(
                    ghost,
                    4.0,
                    Color32::from_rgba_unmultiplied(24, 16, 44, 220),
                );
                painter.rect_stroke(
                    ghost,
                    4.0,
                    Stroke::new(2.0_f32, Color32::from_rgb(163, 44, 255)),
                );
                let lbl = match drag {
                    TypedDragPayload::InventoryItem {
                        item_id, quantity, ..
                    } => format!("{}\nx{}", item_id, quantity),
                    TypedDragPayload::AbilityAsset { ability_id, .. } => ability_id.clone(),
                    TypedDragPayload::EquipmentItem { item_id, .. } => item_id.clone(),
                    _ => "Drag".into(),
                };
                painter.text(
                    ghost.center(),
                    Align2::CENTER_CENTER,
                    lbl,
                    FontId::proportional(10.5),
                    Color32::WHITE,
                );
            }
        }

        // Interactive WorldMap zoom via scroll wheel when WorldMap layer is open (`WS72`)
        if runtime.is_layer_open("WorldMap") {
            let scroll_y = egui_ctx.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() > 0.1 {
                let factor = if scroll_y > 0.0 { 0.88 } else { 1.14 };
                runtime.cartography.zoom_meters_radius =
                    (runtime.cartography.zoom_meters_radius * factor).clamp(35.0, 650.0);
            }
        }
    }

    /// Paints projected 3D world-space HUD elements (`WS46`, `WS70`, `WS71`):
    /// - Enemy overhead nameplates (`Lv.28 Enemy`, `👑 Lv.30 Boss`) with angular health bars
    /// - Yellow 4-corner Lock-On Bracket Reticle (`[ ]`) + Gold Chevron above locked target
    /// - Offscreen threat arrows, Quest objective pins, Ambient NPC bubbles, and Damage Numbers.
    pub fn paint_world_space_projections(
        &mut self,
        painter: &Painter,
        vp_rect: Rect,
        items: &[ProjectedWorldUiItem],
        clock_s: f32,
    ) {
        let clipped = painter.with_clip_rect(vp_rect);
        let mut occupied = Vec::new();
        self.plate_offsets.retain(|_, state| (0.0..0.5).contains(&(clock_s - state.updated)));
        let mut ordered: Vec<_> = items.iter().collect();
        ordered.sort_by_key(|item| match item {
            ProjectedWorldUiItem::EnemyNameplate { entity_id, locked_on, is_boss, .. } =>
                (!*locked_on, !*is_boss, *entity_id),
            _ => (true, true, u64::MAX),
        });
        for item in ordered {
            match item {
                ProjectedWorldUiItem::EnemyNameplate {
                    entity_id,
                    screen_pos,
                    body_center_pos,
                    body_half_size,
                    name,
                    level,
                    hp,
                    max_hp,
                    is_boss,
                    is_elite,
                    locked_on,
                    scale,
                } => {
                    let s = scale.clamp(0.65, 1.35);
                    let pos = Pos2::new(
                        vp_rect.left() + screen_pos[0],
                        vp_rect.top() + screen_pos[1],
                    );
                    if !vp_rect.contains(pos) || *hp <= 0.0 {
                        continue;
                    }
                    let Some(lane) = place_nameplate(pos, vp_rect, s, *is_boss, *locked_on, &mut occupied) else {
                        continue;
                    };
                    let shift = self.plate_offsets.entry(*entity_id).or_default()
                        .update(pos.y - lane.y, clock_s, *locked_on);
                    let pos = Pos2::new(lane.x, (pos.y - shift).round());
                    // Yellow 4-corner Lock-On Bracket Reticle around body + Gold Chevron (`WS70`, matches ref_05.jpg!)
                    if *locked_on {
                        let bc = Pos2::new(
                            vp_rect.left() + body_center_pos[0],
                            vp_rect.top() + body_center_pos[1],
                        );
                        let hw = body_half_size[0].clamp(24.0, 140.0);
                        let hh = body_half_size[1].clamp(34.0, 190.0);
                        let arm = (hw.min(hh) * 0.34).clamp(9.0, 22.0);
                        let gold = Color32::from_rgb(255, 215, 64);
                        let st = Stroke::new(2.6 * s, gold);
                        // Top-Left
                        clipped.line_segment([Pos2::new(bc.x - hw, bc.y - hh), Pos2::new(bc.x - hw + arm, bc.y - hh)], st);
                        clipped.line_segment([Pos2::new(bc.x - hw, bc.y - hh), Pos2::new(bc.x - hw, bc.y - hh + arm)], st);
                        // Top-Right
                        clipped.line_segment([Pos2::new(bc.x + hw, bc.y - hh), Pos2::new(bc.x + hw - arm, bc.y - hh)], st);
                        clipped.line_segment([Pos2::new(bc.x + hw, bc.y - hh), Pos2::new(bc.x + hw, bc.y - hh + arm)], st);
                        // Bottom-Left
                        clipped.line_segment([Pos2::new(bc.x - hw, bc.y + hh), Pos2::new(bc.x - hw + arm, bc.y + hh)], st);
                        clipped.line_segment([Pos2::new(bc.x - hw, bc.y + hh), Pos2::new(bc.x - hw, bc.y + hh - arm)], st);
                        // Bottom-Right
                        clipped.line_segment([Pos2::new(bc.x + hw, bc.y + hh), Pos2::new(bc.x + hw - arm, bc.y + hh)], st);
                        clipped.line_segment([Pos2::new(bc.x + hw, bc.y + hh), Pos2::new(bc.x + hw, bc.y + hh - arm)], st);

                        // Gold chevron above nameplate
                        let chev_y = pos.y - 30.0 * s + (clock_s * 6.0).sin() * 2.5;
                        let chev = vec![
                            Pos2::new(pos.x - 8.0 * s, chev_y - 7.0 * s),
                            Pos2::new(pos.x, chev_y),
                            Pos2::new(pos.x + 8.0 * s, chev_y - 7.0 * s),
                            Pos2::new(pos.x, chev_y - 3.2 * s),
                        ];
                        clipped.add(Shape::convex_polygon(chev, gold, Stroke::new(1.0_f32, Color32::BLACK)));
                    }

                    // Angular Nameplate Header + Slanted Red Health Bar
                    let bar_w = if *is_boss { 164.0 } else { 122.0 } * s;
                    let bar_h = if *is_boss { 11.0 } else { 8.5 } * s;
                    let hdr_h = 18.0 * s;
                    let hdr_r = Rect::from_center_size(
                        Pos2::new(pos.x, pos.y - bar_h * 0.5 - hdr_h * 0.5 - 2.0),
                        Vec2::new(bar_w + 8.0 * s, hdr_h),
                    );
                    let hdr_poly = build_chamfer_skew_polygon(
                        to_ui_rect(hdr_r),
                        [3.0 * s, 2.0 * s, 3.0 * s, 2.0 * s],
                        -5.0 * s,
                    );
                    fill_polygon_solid(
                        &clipped,
                        &hdr_poly,
                        Color32::from_rgba_unmultiplied(14, 14, 22, 228),
                    );
                    let hdr_border = if *is_boss || *locked_on {
                        Color32::from_rgb(255, 215, 64)
                    } else if *is_elite {
                        Color32::from_rgb(163, 44, 255)
                    } else {
                        Color32::from_rgb(120, 130, 150)
                    };
                    stroke_closed_poly(&clipped, &hdr_poly, Stroke::new(1.3 * s, hdr_border));

                    let prefix = if *is_boss {
                        "👑 "
                    } else if *is_elite {
                        "★ "
                    } else {
                        ""
                    };
                    clipped.text(
                        hdr_r.center(),
                        Align2::CENTER_CENTER,
                        format!("{}Lv.{} {}", prefix, level, name),
                        FontId::proportional((10.8 * s).max(8.0)),
                        if *is_boss {
                            Color32::from_rgb(255, 228, 110)
                        } else {
                            Color32::from_rgb(244, 244, 248)
                        },
                    );

                    let bar_r = Rect::from_center_size(pos, Vec2::new(bar_w, bar_h));
                    let cfg = GaugeConfig {
                        value: *hp,
                        min: 0.0,
                        max: (*max_hp).max(1.0),
                        skew_x: -7.0,
                        chamfer: [2.0, 1.0, 2.0, 1.0],
                        fill_color: UiColor::rgba(0.95, 0.13, 0.27, 1.0),
                        fill_gradient: vec![
                            GradientStop::new(0.0, UiColor::rgba(0.72, 0.06, 0.16, 1.0)),
                            GradientStop::new(1.0, UiColor::rgba(0.98, 0.22, 0.32, 1.0)),
                        ],
                        critical_threshold: 0.0,
                        ..GaugeConfig::default()
                    };
                    let mut st = WidgetStyle::default();
                    st.background = UiColor::rgba(0.08, 0.08, 0.12, 0.94);
                    st.border_color = if *is_boss {
                        UiColor::rgba(1.0, 0.84, 0.25, 1.0)
                    } else {
                        UiColor::rgba(0.18, 0.20, 0.26, 1.0)
                    };
                    st.border_width = 1.3;
                    paint_gauge_bar(&clipped, bar_r, &cfg, &st, 1.0, s, clock_s);
                }
                ProjectedWorldUiItem::AmbientBubble {
                    screen_pos,
                    speaker,
                    line,
                } => {
                    let pos = Pos2::new(
                        vp_rect.left() + screen_pos[0],
                        vp_rect.top() + screen_pos[1],
                    );
                    if !vp_rect.contains(pos) {
                        continue;
                    }
                    let w = (line.chars().count() as f32 * 6.5 + 28.0).clamp(130.0, 310.0);
                    let br = Rect::from_center_size(pos, Vec2::new(w, 40.0));
                    clipped.rect_filled(br, 6.0, Color32::from_rgba_unmultiplied(16, 18, 28, 224));
                    clipped.rect_stroke(br, 6.0, Stroke::new(1.3_f32, Color32::from_rgb(54, 223, 255)));
                    clipped.text(
                        Pos2::new(br.left() + 10.0, br.top() + 11.0),
                        Align2::LEFT_CENTER,
                        speaker,
                        FontId::proportional(10.0),
                        Color32::from_rgb(255, 215, 64),
                    );
                    clipped.text(
                        Pos2::new(br.left() + 10.0, br.top() + 27.0),
                        Align2::LEFT_CENTER,
                        line,
                        FontId::proportional(11.0),
                        Color32::WHITE,
                    );
                }
                ProjectedWorldUiItem::QuestPin {
                    screen_pos,
                    label,
                    distance_m,
                } => {
                    let pos = Pos2::new(
                        vp_rect.left() + screen_pos[0],
                        vp_rect.top() + screen_pos[1],
                    );
                    if !vp_rect.contains(pos) {
                        continue;
                    }
                    let gold = Color32::from_rgb(255, 215, 64);
                    let diamond = vec![
                        Pos2::new(pos.x, pos.y - 9.0),
                        Pos2::new(pos.x + 7.5, pos.y),
                        Pos2::new(pos.x, pos.y + 9.0),
                        Pos2::new(pos.x - 7.5, pos.y),
                    ];
                    clipped.add(Shape::convex_polygon(diamond, gold, Stroke::new(1.5_f32, Color32::BLACK)));
                    clipped.text(
                        Pos2::new(pos.x, pos.y + 16.0),
                        Align2::CENTER_CENTER,
                        format!("{} ({:.0}m)", label, distance_m),
                        FontId::proportional(10.5),
                        gold,
                    );
                }
                ProjectedWorldUiItem::DamageNumber {
                    screen_pos,
                    amount,
                    is_critical,
                    age_norm,
                } => {
                    let pos = Pos2::new(
                        vp_rect.left() + screen_pos[0],
                        vp_rect.top() + screen_pos[1],
                    );
                    let fade = (1.0 - age_norm.clamp(0.0, 1.0)).powf(0.7);
                    let sz = if *is_critical { 24.0 } else { 17.5 };
                    let txt = if *is_critical {
                        format!("{}!", amount)
                    } else {
                        amount.to_string()
                    };
                    let col = if *is_critical {
                        Color32::from_rgba_unmultiplied(255, 215, 64, (255.0 * fade) as u8)
                    } else {
                        Color32::from_rgba_unmultiplied(248, 248, 255, (255.0 * fade) as u8)
                    };
                    clipped.text(
                        pos + Vec2::new(1.8, 1.8),
                        Align2::CENTER_CENTER,
                        &txt,
                        FontId::proportional(sz),
                        Color32::from_rgba_unmultiplied(0, 0, 0, (220.0 * fade) as u8),
                    );
                    clipped.text(
                        pos,
                        Align2::CENTER_CENTER,
                        txt,
                        FontId::proportional(sz),
                        col,
                    );
                }
                ProjectedWorldUiItem::OffscreenIndicator {
                    edge_pos,
                    angle_rad,
                    is_boss,
                } => {
                    let pos = Pos2::new(vp_rect.left() + edge_pos[0], vp_rect.top() + edge_pos[1]);
                    let dir = Vec2::new(angle_rad.cos(), angle_rad.sin());
                    let perp = Vec2::new(-dir.y, dir.x);
                    let tri = vec![
                        pos + dir * 10.0,
                        pos - dir * 6.0 + perp * 6.5,
                        pos - dir * 6.0 - perp * 6.5,
                    ];
                    let col = if *is_boss {
                        Color32::from_rgb(255, 215, 64)
                    } else {
                        Color32::from_rgb(243, 33, 69)
                    };
                    clipped.add(Shape::convex_polygon(tri, col, Stroke::new(1.2_f32, Color32::BLACK)));
                }
            }
        }
    }

    /// Low-level shared painter invoked by BOTH `render_runtime_overlay` (PIE/Standalone) AND
    /// **Dragon UI Designer**'s interactive WYSIWYG canvas (`WS19`: exact same UI renderer!).
    #[allow(clippy::too_many_arguments)]
    pub fn paint_command_slice(
        &mut self,
        egui_ctx: &Context,
        painter: &Painter,
        vp_rect: Rect,
        axis_scale: [f32; 2],
        font_scale: f32,
        cmds: &[UiDrawCommand],
        runtime: Option<&DragonUiRuntime>,
        engine_ctx: Option<&EngineContext>,
        clock_s: f32,
    ) {
        let [sx, sy] = axis_scale;
        for cmd in cmds {
            let active_painter = if let Some(clip) = cmd.clip_rect {
                let cr = Rect::from_min_size(
                    Pos2::new(vp_rect.left() + clip.x * sx, vp_rect.top() + clip.y * sy),
                    Vec2::new(clip.width * sx, clip.height * sy),
                );
                painter.with_clip_rect(cr.intersect(vp_rect))
            } else {
                painter.clone()
            };

            let w = cmd.resolved_rect.width * cmd.style.scale[0] * sx;
            let h = cmd.resolved_rect.height * cmd.style.scale[1] * sy;
            let cx = vp_rect.left() + (cmd.resolved_rect.x + cmd.resolved_rect.width * 0.5) * sx;
            let cy = vp_rect.top() + (cmd.resolved_rect.y + cmd.resolved_rect.height * 0.5) * sy;
            let r = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(w.max(1.0), h.max(1.0)));

            let is_focused = runtime
                .and_then(|rt| rt.focus.focused)
                .map(|fid| fid == cmd.widget_id)
                .unwrap_or(false);
            let is_hovered = runtime
                .and_then(|rt| rt.focus.hovered)
                .map(|hid| hid == cmd.widget_id)
                .unwrap_or(false);

            self.paint_single_command(
                egui_ctx,
                &active_painter,
                vp_rect,
                r,
                cmd,
                font_scale,
                is_hovered,
                is_focused,
                runtime.map(|rt| &rt.cartography),
                engine_ctx,
                clock_s,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_single_command(
        &mut self,
        egui_ctx: &Context,
        painter: &Painter,
        vp_rect: Rect,
        r: Rect,
        cmd: &UiDrawCommand,
        scale: f32,
        is_hovered: bool,
        is_focused: bool,
        cartography: Option<&CartographicViewData>,
        engine_ctx: Option<&EngineContext>,
        clock_s: f32,
    ) {
        let op = cmd.opacity.clamp(0.0, 1.0);
        if op <= 0.002 {
            return;
        }

        match &cmd.kind {
            WidgetKind::Canvas
            | WidgetKind::HudLayer
            | WidgetKind::Spacer
            | WidgetKind::SafeAreaBox { .. }
            | WidgetKind::AspectRatioBox { .. }
            | WidgetKind::ConstraintPanel
            | WidgetKind::DockPanel { .. } => {}

            WidgetKind::Modal {
                title,
                backdrop_opacity,
            } => {
                painter.rect_filled(
                    vp_rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(
                        4,
                        5,
                        10,
                        ((*backdrop_opacity * op).clamp(0.0, 1.0) * 255.0) as u8,
                    ),
                );
                paint_styled_surface(painter, r, &cmd.style, op, scale, is_hovered, is_focused);
                let hdr = Rect::from_min_size(r.min, Vec2::new(r.width(), 32.0 * scale));
                painter.text(
                    hdr.left_center() + Vec2::new(16.0 * scale, 2.0 * scale),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional((15.0 * scale).max(9.0)),
                    Color32::WHITE,
                );
            }

            WidgetKind::Window { title, .. } => {
                paint_styled_surface(painter, r, &cmd.style, op, scale, is_hovered, is_focused);
                let hdr = Rect::from_min_size(r.min, Vec2::new(r.width(), 28.0 * scale));
                painter.line_segment(
                    [
                        Pos2::new(hdr.left() + 6.0 * scale, hdr.bottom()),
                        Pos2::new(hdr.right() - 6.0 * scale, hdr.bottom()),
                    ],
                    Stroke::new(1.0_f32, to_c32(cmd.style.border_color, op * 0.7)),
                );
                painter.text(
                    hdr.left_center() + Vec2::new(12.0 * scale, 0.0),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional((13.5 * scale).max(9.0)),
                    Color32::WHITE,
                );
            }

            WidgetKind::Panel { title } => {
                paint_styled_surface(painter, r, &cmd.style, op, scale, is_hovered, is_focused);
                if let Some(tex_path) = &cmd.style.background_texture {
                    if let Some(tex) = self.get_or_load_texture(egui_ctx, tex_path) {
                        painter.image(
                            tex.id(),
                            r,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::from_rgba_unmultiplied(255, 255, 255, (op * 255.0) as u8),
                        );
                    }
                }
                if let Some(t) = title {
                    if !t.is_empty() {
                        painter.text(
                            r.left_top() + Vec2::new(12.0 * scale, 14.0 * scale),
                            Align2::LEFT_CENTER,
                            t,
                            FontId::proportional((13.0 * scale).max(8.5)),
                            Color32::from_rgba_unmultiplied(244, 244, 248, (op * 255.0) as u8),
                        );
                    }
                }
            }

            WidgetKind::Button { label, .. } => {
                let mut st = cmd.style.clone();
                if is_hovered {
                    if let Some(hc) = st.hover_color {
                        st.background = hc;
                    }
                }
                paint_styled_surface(painter, r, &st, op, scale, is_hovered, is_focused);
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional((13.5 * scale).max(8.5)),
                    Color32::from_rgba_unmultiplied(246, 248, 255, (op * 255.0) as u8),
                );
            }

            WidgetKind::Text {
                content,
                font_size,
                color,
            } => {
                if cmd.style.shadow_enabled {
                    painter.text(
                        r.left_center() + Vec2::new(1.5 * scale, 1.5 * scale),
                        Align2::LEFT_CENTER,
                        content,
                        FontId::proportional((*font_size * scale).max(7.5)),
                        Color32::from_rgba_unmultiplied(0, 0, 0, (190.0 * op) as u8),
                    );
                }
                painter.text(
                    r.left_center(),
                    Align2::LEFT_CENTER,
                    content,
                    FontId::proportional((*font_size * scale).max(7.5)),
                    to_c32(*color, op),
                );
            }

            WidgetKind::RichText {
                content,
                font_size,
                color,
                highlight_color,
            } => {
                let spans = parse_rich_text(content);
                paint_rich_text_spans(
                    painter,
                    r,
                    &spans,
                    *font_size * scale,
                    *color,
                    *highlight_color,
                    op,
                    engine_ctx,
                );
            }

            WidgetKind::GaugeBar { config } => {
                paint_gauge_bar(painter, r, config, &cmd.style, op, scale, clock_s);
            }

            WidgetKind::ProgressBar {
                value,
                min,
                max,
                fill_color,
                show_label,
            } => {
                let cfg = GaugeConfig {
                    value: *value,
                    min: *min,
                    max: *max,
                    skew_x: cmd.style.skew_x,
                    chamfer: cmd.style.chamfer,
                    fill_color: *fill_color,
                    fill_gradient: cmd.style.gradient_stops.clone(),
                    trail_value: None,
                    label_mode: if *show_label {
                        crate::advanced_system::GaugeLabelMode::Fraction
                    } else {
                        crate::advanced_system::GaugeLabelMode::None
                    },
                    ..GaugeConfig::default()
                };
                paint_gauge_bar(painter, r, &cfg, &cmd.style, op, scale, clock_s);
            }

            WidgetKind::CharacterPortrait {
                portrait_asset,
                frame_border_color,
                hair_overflow_px,
                mood,
                level_badge,
            } => {
                // Angular metallic portrait frame with anime purple/custom border & hair overflow (`WS69`)
                let mut frame_style = cmd.style.clone();
                if frame_style.chamfer == [0.0; 4] {
                    frame_style.chamfer = [12.0, 6.0, 14.0, 6.0];
                }
                frame_style.border_color = *frame_border_color;
                frame_style.border_width = frame_style.border_width.max(2.2);
                paint_styled_surface(painter, r, &frame_style, op, scale, is_hovered, is_focused);

                let img_rect = r.expand(*hair_overflow_px * scale * 0.35);
                let mood_tint = match mood.as_str() {
                    "damage" | "hit" => Color32::from_rgba_unmultiplied(255, 130, 140, (255.0 * op) as u8),
                    "critical" => {
                        let p = 0.72 + 0.28 * (clock_s * 7.0).sin();
                        Color32::from_rgba_unmultiplied(255, (140.0 * p) as u8, (150.0 * p) as u8, (255.0 * op) as u8)
                    }
                    _ => Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * op) as u8),
                };
                if let Some(tex) = self.get_or_load_texture(egui_ctx, portrait_asset) {
                    painter.image(
                        tex.id(),
                        img_rect.shrink(2.0 * scale),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        mood_tint,
                    );
                } else {
                    // Clean stylized silhouette fallback when no texture is assigned yet
                    let c = r.center();
                    painter.circle_filled(
                        c - Vec2::new(0.0, r.height() * 0.1),
                        r.width().min(r.height()) * 0.22,
                        to_c32(*frame_border_color, op * 0.75),
                    );
                }
                // Re-stroke angular border cleanly
                let poly = build_chamfer_skew_polygon(
                    to_ui_rect(r),
                    frame_style.chamfer.map(|v| v * scale),
                    frame_style.skew_x * scale,
                );
                stroke_closed_poly(
                    painter,
                    &poly,
                    Stroke::new(frame_style.border_width * scale, to_c32(*frame_border_color, op)),
                );

                if let Some(lv) = level_badge {
                    let badge = Rect::from_min_size(
                        Pos2::new(r.left() - 2.0 * scale, r.bottom() - 20.0 * scale),
                        Vec2::new(46.0 * scale, 20.0 * scale),
                    );
                    painter.rect_filled(badge, 2.0, Color32::from_rgba_unmultiplied(16, 16, 24, 240));
                    painter.rect_stroke(
                        badge,
                        2.0,
                        Stroke::new(1.4 * scale, to_c32(*frame_border_color, op)),
                    );
                    painter.text(
                        badge.center(),
                        Align2::CENTER_CENTER,
                        format!("Lv.{}", lv),
                        FontId::proportional((10.5 * scale).max(8.0)),
                        Color32::WHITE,
                    );
                }
            }

            WidgetKind::AbilitySlot {
                slot_index,
                display_name,
                icon_asset,
                cooldown_remaining,
                cooldown_total,
                action_name,
                ready,
                ..
            } => {
                let mut st = cmd.style.clone();
                if st.chamfer == [0.0; 4] {
                    st.chamfer = [6.0, 2.0, 6.0, 2.0];
                }
                if *ready {
                    st.glow_color = Some(st.border_color);
                    st.glow_radius = st.glow_radius.max(4.0);
                }
                paint_styled_surface(painter, r, &st, op, scale, is_hovered, is_focused);

                if let Some(tex) = self.get_or_load_texture(egui_ctx, icon_asset) {
                    let tint_v = if *ready { 255 } else { 110 };
                    painter.image(
                        tex.id(),
                        r.shrink(3.0 * scale),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::from_rgba_unmultiplied(tint_v, tint_v, tint_v, (255.0 * op) as u8),
                    );
                } else if !display_name.is_empty() {
                    let short: String = display_name.chars().take(6).collect();
                    painter.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        short,
                        FontId::proportional((10.5 * scale).max(7.5)),
                        Color32::WHITE,
                    );
                }

                // Cooldown overlay & radial clock sweep (`WS05`, `WS71`)
                if *cooldown_remaining > 0.01 {
                    let frac = (*cooldown_remaining / cooldown_total.max(0.1)).clamp(0.0, 1.0);
                    let cd_rect = Rect::from_min_max(
                        Pos2::new(r.left(), r.bottom() - r.height() * frac),
                        r.max,
                    );
                    painter.rect_filled(
                        cd_rect,
                        0.0,
                        Color32::from_rgba_unmultiplied(8, 10, 18, (185.0 * op) as u8),
                    );
                    painter.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        format!("{:.1}s", cooldown_remaining),
                        FontId::proportional((12.5 * scale).max(8.5)),
                        Color32::from_rgb(255, 215, 64),
                    );
                }

                // Live device-aware keybind badge (`WS75`)
                let key_lbl = resolve_live_glyph(
                    engine_ctx,
                    if action_name.is_empty() {
                        format!("Ability{}", slot_index + 1)
                    } else {
                        action_name.clone()
                    }
                    .as_str(),
                );
                let badge = Rect::from_min_size(
                    Pos2::new(r.left() + 2.0 * scale, r.top() + 2.0 * scale),
                    Vec2::new((22.0 + key_lbl.len() as f32 * 4.5) * scale, 16.0 * scale),
                );
                painter.rect_filled(badge, 2.0, Color32::from_rgba_unmultiplied(12, 12, 20, 235));
                painter.rect_stroke(
                    badge,
                    2.0,
                    Stroke::new(1.0_f32, Color32::from_rgb(168, 180, 196)),
                );
                painter.text(
                    badge.center(),
                    Align2::CENTER_CENTER,
                    key_lbl,
                    FontId::proportional((9.5 * scale).max(7.0)),
                    Color32::WHITE,
                );
            }

            WidgetKind::TargetPanel {
                target_name,
                level,
                portrait_asset,
                hp,
                max_hp,
                trail_hp,
                is_boss,
                locked_on,
            } => {
                // Angular Top-Right Gold/Black Target Panel (`WS70`, matches ref_05.jpg!)
                let mut st = cmd.style.clone();
                if st.chamfer == [0.0; 4] {
                    st.chamfer = [16.0, 4.0, 16.0, 4.0];
                }
                let gold = UiColor::rgba(1.0, 0.84, 0.25, 1.0);
                st.border_color = if *is_boss || *locked_on {
                    gold
                } else {
                    st.border_color
                };
                st.border_width = st.border_width.max(2.0);
                paint_styled_surface(painter, r, &st, op, scale, is_hovered, is_focused);

                // Right-side portrait square
                let p_size = (r.height() - 10.0 * scale).max(24.0);
                let p_rect = Rect::from_min_size(
                    Pos2::new(r.right() - p_size - 8.0 * scale, r.top() + 5.0 * scale),
                    Vec2::splat(p_size),
                );
                painter.rect_filled(p_rect, 2.0, Color32::from_rgb(28, 22, 34));
                if let Some(tex) = self.get_or_load_texture(egui_ctx, portrait_asset) {
                    painter.image(
                        tex.id(),
                        p_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    painter.text(
                        p_rect.center(),
                        Align2::CENTER_CENTER,
                        if *is_boss { "★" } else { "⊕" },
                        FontId::proportional((16.0 * scale).max(10.0)),
                        to_c32(gold, op),
                    );
                }
                painter.rect_stroke(p_rect, 2.0, Stroke::new(1.4 * scale, to_c32(gold, op)));

                // Target header + Lv. + Name
                let lock_prefix = if *locked_on { "⊕ Target" } else { "Target" };
                painter.text(
                    Pos2::new(r.left() + 18.0 * scale, r.top() + 14.0 * scale),
                    Align2::LEFT_CENTER,
                    lock_prefix,
                    FontId::proportional((10.5 * scale).max(7.5)),
                    to_c32(gold, op),
                );
                let title = if *is_boss {
                    format!("👑 Lv.{} {}", level, target_name)
                } else {
                    format!("Lv.{} {}", level, target_name)
                };
                painter.text(
                    Pos2::new(r.left() + 18.0 * scale, r.top() + 31.0 * scale),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional((13.5 * scale).max(8.5)),
                    Color32::WHITE,
                );

                // Trapezoidal target HP bar with damage trail
                let bar_r = Rect::from_min_max(
                    Pos2::new(r.left() + 18.0 * scale, r.bottom() - 18.0 * scale),
                    Pos2::new(p_rect.left() - 10.0 * scale, r.bottom() - 6.0 * scale),
                );
                let gcfg = GaugeConfig {
                    value: *hp,
                    min: 0.0,
                    max: max_hp.max(1.0),
                    skew_x: -6.0,
                    chamfer: [2.0, 2.0, 2.0, 2.0],
                    trail_value: Some(*trail_hp),
                    label_mode: crate::advanced_system::GaugeLabelMode::None,
                    ..GaugeConfig::default()
                };
                let mut bar_st = WidgetStyle::default();
                bar_st.background = UiColor::rgba(0.14, 0.06, 0.09, 0.95);
                bar_st.border_color = gold;
                bar_st.border_width = 1.2;
                paint_gauge_bar(painter, bar_r, &gcfg, &bar_st, op, scale, clock_s);
            }

            WidgetKind::EnemyNameplate {
                name,
                level,
                hp,
                max_hp,
                trail_hp,
                is_elite,
                is_boss,
                locked_on,
                ..
            } => {
                // World-space projected nameplate (`WS70`, matches ref_05.jpg!)
                let gold = UiColor::rgba(1.0, 0.84, 0.25, 1.0);
                let label_rect = Rect::from_min_size(
                    r.min,
                    Vec2::new(r.width(), (r.height() * 0.54).max(14.0)),
                );
                let mut lst = cmd.style.clone();
                lst.background = UiColor::rgba(0.06, 0.06, 0.10, 0.90);
                lst.chamfer = [6.0, 2.0, 6.0, 2.0];
                lst.border_color = if *is_boss || *locked_on {
                    gold
                } else {
                    UiColor::rgba(0.66, 0.71, 0.77, 0.85)
                };
                paint_styled_surface(painter, label_rect, &lst, op, scale, false, false);

                let prefix = if *is_boss {
                    "👑 "
                } else if *is_elite {
                    "◆ "
                } else {
                    ""
                };
                painter.text(
                    label_rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{}Lv.{} {}", prefix, level, name),
                    FontId::proportional((11.5 * scale).max(8.0)),
                    if *is_boss {
                        to_c32(gold, op)
                    } else {
                        Color32::WHITE
                    },
                );

                let bar_r = Rect::from_min_max(
                    Pos2::new(r.left() + 4.0 * scale, label_rect.bottom() + 2.0 * scale),
                    Pos2::new(r.right() - 4.0 * scale, r.bottom()),
                );
                let gcfg = GaugeConfig {
                    value: *hp,
                    min: 0.0,
                    max: max_hp.max(1.0),
                    skew_x: -4.0,
                    chamfer: [1.0; 4],
                    trail_value: Some(*trail_hp),
                    label_mode: crate::advanced_system::GaugeLabelMode::None,
                    ..GaugeConfig::default()
                };
                let mut bst = WidgetStyle::default();
                bst.background = UiColor::rgba(0.12, 0.05, 0.08, 0.92);
                bst.border_color = lst.border_color;
                bst.border_width = 1.1;
                paint_gauge_bar(painter, bar_r, &gcfg, &bst, op, scale, clock_s);

                if *locked_on {
                    let chev = Pos2::new(r.center().x, r.top() - 8.0 * scale);
                    painter.add(Shape::convex_polygon(
                        vec![
                            chev + Vec2::new(-7.0 * scale, -6.0 * scale),
                            chev + Vec2::new(7.0 * scale, -6.0 * scale),
                            chev + Vec2::new(0.0, 3.0 * scale),
                        ],
                        to_c32(gold, op),
                        Stroke::new(1.0_f32, Color32::BLACK),
                    ));
                }
            }

            WidgetKind::AbilityBanner {
                ability_name,
                input_hint,
                accent_color,
                slide_progress,
            } => {
                if ability_name.trim().is_empty() {
                    return;
                }
                // Dynamic black brushstroke + purple slash banner (`WS71`, matches ref_02/03/04.jpg!)
                let slide_dx = (1.0 - slide_progress.clamp(0.0, 1.0)) * 120.0 * scale;
                let br = r.translate(Vec2::new(slide_dx, 0.0));
                let poly = build_chamfer_skew_polygon(
                    to_ui_rect(br),
                    [18.0 * scale, 4.0 * scale, 22.0 * scale, 6.0 * scale],
                    -18.0 * scale,
                );
                fill_polygon_gradient(
                    painter,
                    &poly,
                    br,
                    &[
                        GradientStop::new(0.0, UiColor::rgba(0.05, 0.04, 0.09, 0.96)),
                        GradientStop::new(0.75, UiColor::rgba(0.11, 0.05, 0.20, 0.94)),
                        GradientStop::new(1.0, *accent_color),
                    ],
                    15.0,
                    GradientKind::Linear,
                    op,
                );
                // Bottom electric purple brushstroke slash
                let slash_r = Rect::from_min_max(
                    Pos2::new(br.left() + 10.0 * scale, br.bottom() - 6.0 * scale),
                    Pos2::new(br.right() - 6.0 * scale, br.bottom() + 1.0 * scale),
                );
                let spoly = build_chamfer_skew_polygon(to_ui_rect(slash_r), [2.0; 4], -12.0 * scale);
                fill_polygon_solid(painter, &spoly, to_c32(*accent_color, op));

                painter.text(
                    br.center() - Vec2::new(0.0, 2.0 * scale),
                    Align2::CENTER_CENTER,
                    ability_name.to_uppercase(),
                    FontId::proportional((21.0 * scale).max(11.0)),
                    Color32::from_rgba_unmultiplied(248, 248, 255, (255.0 * op) as u8),
                );

                if !input_hint.is_empty() {
                    let hint_r = Rect::from_center_size(
                        Pos2::new(br.center().x + 24.0 * scale, br.bottom() + 14.0 * scale),
                        Vec2::new(110.0 * scale, 20.0 * scale),
                    );
                    painter.rect_filled(hint_r, 3.0, Color32::from_rgba_unmultiplied(12, 12, 18, 235));
                    painter.rect_stroke(hint_r, 3.0, Stroke::new(1.2_f32, to_c32(*accent_color, op)));
                    painter.text(
                        hint_r.center(),
                        Align2::CENTER_CENTER,
                        input_hint,
                        FontId::proportional((10.5 * scale).max(7.5)),
                        Color32::WHITE,
                    );
                }
            }

            WidgetKind::InteractionPrompt {
                action_name,
                key_glyph,
                label,
                hold_progress,
                secondary_options,
            } => {
                if label.trim().is_empty() {
                    return;
                }
                let mut st = cmd.style.clone();
                if st.chamfer == [0.0; 4] {
                    st.chamfer = [10.0, 3.0, 10.0, 3.0];
                }
                paint_styled_surface(painter, r, &st, op, scale, is_hovered, is_focused);

                let glyph = if key_glyph.is_empty() {
                    resolve_live_glyph(
                        engine_ctx,
                        if action_name.is_empty() {
                            "Interact"
                        } else {
                            action_name.as_str()
                        },
                    )
                } else {
                    key_glyph.clone()
                };
                let key_c = Pos2::new(r.left() + 24.0 * scale, r.center().y);
                let key_rad = 13.0 * scale;
                painter.circle_filled(key_c, key_rad, Color32::from_rgb(24, 24, 36));
                painter.circle_stroke(
                    key_c,
                    key_rad,
                    Stroke::new(1.6 * scale, to_c32(cmd.style.border_color, op)),
                );
                if *hold_progress > 0.01 {
                    // Hold progress ring (`WS28`)
                    let steps = (24.0 * hold_progress.clamp(0.0, 1.0)).ceil() as usize;
                    let mut ring_pts = Vec::with_capacity(steps + 1);
                    for s in 0..=steps {
                        let a = -std::f32::consts::FRAC_PI_2
                            + (s as f32 / 24.0) * std::f32::consts::TAU;
                        ring_pts.push(
                            key_c + Vec2::new(a.cos(), a.sin()) * (key_rad + 3.0 * scale),
                        );
                    }
                    if ring_pts.len() >= 2 {
                        painter.add(Shape::line(
                            ring_pts,
                            Stroke::new(2.5 * scale, Color32::from_rgb(54, 223, 255)),
                        ));
                    }
                }
                painter.text(
                    key_c,
                    Align2::CENTER_CENTER,
                    glyph,
                    FontId::proportional((11.5 * scale).max(8.0)),
                    Color32::from_rgb(255, 215, 64),
                );
                painter.text(
                    Pos2::new(r.left() + 46.0 * scale, r.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional((13.0 * scale).max(8.5)),
                    Color32::WHITE,
                );
                for (idx, (opt_key, opt_lbl)) in secondary_options.iter().enumerate() {
                    let oy = r.bottom() + (idx as f32 + 0.6) * 22.0 * scale;
                    painter.text(
                        Pos2::new(r.left() + 18.0 * scale, oy),
                        Align2::LEFT_CENTER,
                        format!("[{}] {}", opt_key, opt_lbl),
                        FontId::proportional((11.0 * scale).max(7.5)),
                        Color32::from_rgb(190, 200, 220),
                    );
                }
            }

            WidgetKind::QuestTracker {
                quest_title,
                category,
                objectives,
            } => {
                if quest_title.trim().is_empty() && objectives.is_empty() {
                    return;
                }
                let mut st = cmd.style.clone();
                if st.chamfer == [0.0; 4] {
                    st.chamfer = [10.0, 2.0, 10.0, 2.0];
                }
                paint_styled_surface(painter, r, &st, op, scale, is_hovered, is_focused);
                painter.text(
                    Pos2::new(r.left() + 14.0 * scale, r.top() + 14.0 * scale),
                    Align2::LEFT_CENTER,
                    if category.is_empty() {
                        "MISSIONE"
                    } else {
                        category.as_str()
                    },
                    FontId::proportional((9.5 * scale).max(7.0)),
                    Color32::from_rgb(163, 44, 255),
                );
                painter.text(
                    Pos2::new(r.left() + 14.0 * scale, r.top() + 30.0 * scale),
                    Align2::LEFT_CENTER,
                    quest_title,
                    FontId::proportional((13.5 * scale).max(8.5)),
                    Color32::from_rgb(255, 215, 64),
                );
                for (i, (desc, cur, req, done)) in objectives.iter().take(4).enumerate() {
                    let oy = r.top() + (50.0 + i as f32 * 19.0) * scale;
                    let mark = if *done { "✓" } else { "◆" };
                    let col = if *done {
                        Color32::from_rgb(90, 230, 155)
                    } else {
                        Color32::from_rgb(235, 238, 246)
                    };
                    let line = if *req > 1 {
                        format!("{} {} ({}/{})", mark, desc, cur, req)
                    } else {
                        format!("{} {}", mark, desc)
                    };
                    painter.text(
                        Pos2::new(r.left() + 16.0 * scale, oy),
                        Align2::LEFT_CENTER,
                        line,
                        FontId::proportional((11.5 * scale).max(8.0)),
                        col,
                    );
                }
            }

            WidgetKind::DialoguePanel {
                speaker_name,
                speaker_title,
                protagonist_portrait,
                speaker_portrait,
                rich_text,
                visible_chars,
                choices,
                selected_choice,
                ..
            } => {
                // Metal Anime angular Dialogue Window with dual portraits, progressive typewriter & choices (`WS32`, `WS73`)
                let mut st = cmd.style.clone();
                if st.chamfer == [0.0; 4] {
                    st.chamfer = [20.0, 6.0, 20.0, 6.0];
                }
                paint_styled_surface(painter, r, &st, op, scale, is_hovered, is_focused);

                // Left protagonist portrait if configured
                if !protagonist_portrait.is_empty() {
                    let pr = Rect::from_min_size(
                        Pos2::new(r.left() + 14.0 * scale, r.top() - 48.0 * scale),
                        Vec2::new(112.0 * scale, 112.0 * scale),
                    );
                    painter.rect_filled(pr, 4.0, Color32::from_rgb(18, 16, 28));
                    if let Some(tex) = self.get_or_load_texture(egui_ctx, protagonist_portrait) {
                        painter.image(
                            tex.id(),
                            pr.shrink(2.0),
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    painter.rect_stroke(
                        pr,
                        4.0,
                        Stroke::new(2.0 * scale, Color32::from_rgb(163, 44, 255)),
                    );
                }

                // Right interlocutor portrait if configured
                if !speaker_portrait.is_empty() {
                    let sr = Rect::from_min_size(
                        Pos2::new(r.right() - 126.0 * scale, r.top() - 48.0 * scale),
                        Vec2::new(112.0 * scale, 112.0 * scale),
                    );
                    painter.rect_filled(sr, 4.0, Color32::from_rgb(18, 16, 28));
                    if let Some(tex) = self.get_or_load_texture(egui_ctx, speaker_portrait) {
                        painter.image(
                            tex.id(),
                            sr.shrink(2.0),
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    painter.rect_stroke(
                        sr,
                        4.0,
                        Stroke::new(2.0 * scale, Color32::from_rgb(255, 215, 64)),
                    );
                }

                // Speaker nameplate tab
                let tab_x = if protagonist_portrait.is_empty() {
                    r.left() + 20.0 * scale
                } else {
                    r.left() + 138.0 * scale
                };
                let name_hdr = if speaker_title.is_empty() {
                    speaker_name.clone()
                } else {
                    format!("{}  •  {}", speaker_name, speaker_title)
                };
                painter.text(
                    Pos2::new(tab_x, r.top() + 20.0 * scale),
                    Align2::LEFT_CENTER,
                    name_hdr,
                    FontId::proportional((15.0 * scale).max(9.5)),
                    Color32::from_rgb(255, 215, 64),
                );

                // Progressive typewriter RichText body
                let body_r = Rect::from_min_max(
                    Pos2::new(tab_x, r.top() + 38.0 * scale),
                    Pos2::new(r.right() - 28.0 * scale, r.bottom() - (choices.len() as f32 * 28.0 + 18.0) * scale),
                );
                let parsed = parse_rich_text(rich_text);
                let revealed = if *visible_chars == 0 {
                    parsed
                } else {
                    reveal_rich_text(&parsed, *visible_chars)
                };
                paint_rich_text_spans(
                    painter,
                    body_r,
                    &revealed,
                    14.0 * scale,
                    UiColor::rgba(0.96, 0.96, 0.98, 1.0),
                    UiColor::rgba(0.21, 0.87, 1.0, 1.0),
                    op,
                    engine_ctx,
                );

                // Branching choices (`WS32`, `WS73`)
                let choice_base_y =
                    r.bottom() - ((choices.len() as f32) * 28.0 + 10.0) * scale;
                for (ci, (c_text, c_enabled, c_cond)) in choices.iter().enumerate() {
                    let cy = choice_base_y + ci as f32 * 27.0 * scale;
                    let cr = Rect::from_min_size(
                        Pos2::new(tab_x, cy),
                        Vec2::new((r.width() - (tab_x - r.left()) - 28.0 * scale).max(120.0), 24.0 * scale),
                    );
                    let sel = ci == *selected_choice;
                    let bg = if !*c_enabled {
                        Color32::from_rgba_unmultiplied(24, 24, 30, 150)
                    } else if sel {
                        Color32::from_rgba_unmultiplied(74, 24, 125, 235)
                    } else {
                        Color32::from_rgba_unmultiplied(20, 22, 34, 210)
                    };
                    painter.rect_filled(cr, 3.0, bg);
                    painter.rect_stroke(
                        cr,
                        3.0,
                        Stroke::new(
                            if sel { 1.8_f32 } else { 1.0_f32 },
                            if sel {
                                Color32::from_rgb(54, 223, 255)
                            } else {
                                Color32::from_rgb(90, 98, 118)
                            },
                        ),
                    );
                    let label_txt = if let Some(cond) = c_cond {
                        format!("{}. {}  [{}]", ci + 1, c_text, cond)
                    } else {
                        format!("{}. {}", ci + 1, c_text)
                    };
                    painter.text(
                        Pos2::new(cr.left() + 10.0 * scale, cr.center().y),
                        Align2::LEFT_CENTER,
                        label_txt,
                        FontId::proportional((12.5 * scale).max(8.0)),
                        if *c_enabled {
                            Color32::WHITE
                        } else {
                            Color32::from_rgb(130, 134, 148)
                        },
                    );
                }
            }

            WidgetKind::Minimap {
                zoom,
                show_player_arrow,
                ..
            } => {
                paint_minimap_cartography(
                    painter,
                    r,
                    *zoom,
                    *show_player_arrow,
                    cartography,
                    &cmd.style,
                    op,
                    scale,
                    clock_s,
                );
            }

            WidgetKind::WorldMap {
                zoom,
                pan_xz,
                show_street_names,
                show_legend,
            } => {
                paint_world_map_cartography(
                    painter,
                    r,
                    *zoom,
                    *pan_xz,
                    *show_street_names,
                    *show_legend,
                    cartography,
                    &cmd.style,
                    op,
                    scale,
                );
            }

            WidgetKind::ComboCounter {
                hits,
                rank_label,
                timer_frac,
            } => {
                if *hits == 0 {
                    return;
                }
                painter.text(
                    Pos2::new(r.right() - 8.0 * scale, r.top() + 18.0 * scale),
                    Align2::RIGHT_CENTER,
                    format!("{} HIT!", hits),
                    FontId::proportional((26.0 * scale).max(12.0)),
                    Color32::from_rgb(255, 215, 64),
                );
                if !rank_label.is_empty() {
                    painter.text(
                        Pos2::new(r.right() - 8.0 * scale, r.top() + 42.0 * scale),
                        Align2::RIGHT_CENTER,
                        rank_label,
                        FontId::proportional((14.0 * scale).max(9.0)),
                        Color32::from_rgb(163, 44, 255),
                    );
                }
                let tr = Rect::from_min_size(
                    Pos2::new(r.left(), r.bottom() - 5.0 * scale),
                    Vec2::new(r.width() * timer_frac.clamp(0.0, 1.0), 4.0 * scale),
                );
                painter.rect_filled(tr, 1.0, Color32::from_rgb(54, 223, 255));
            }

            WidgetKind::DamageNumber {
                amount,
                is_critical,
                age_norm,
            } => {
                let fade = (1.0 - age_norm.clamp(0.0, 1.0)).powf(0.7);
                let col = if *is_critical {
                    Color32::from_rgba_unmultiplied(255, 215, 64, (255.0 * fade * op) as u8)
                } else {
                    Color32::from_rgba_unmultiplied(250, 250, 255, (255.0 * fade * op) as u8)
                };
                let sz = if *is_critical { 22.0 } else { 16.0 } * scale;
                let txt = if *is_critical {
                    format!("{}!", amount)
                } else {
                    amount.to_string()
                };
                painter.text(
                    r.center() + Vec2::new(1.5, 1.5),
                    Align2::CENTER_CENTER,
                    &txt,
                    FontId::proportional(sz.max(9.0)),
                    Color32::from_rgba_unmultiplied(0, 0, 0, (210.0 * fade * op) as u8),
                );
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    txt,
                    FontId::proportional(sz.max(9.0)),
                    col,
                );
            }

            WidgetKind::Slot {
                item_id,
                count,
                icon,
                ..
            } => {
                paint_styled_surface(painter, r, &cmd.style, op, scale, is_hovered, is_focused);
                if let Some(icon_path) = icon {
                    if let Some(tex) = self.get_or_load_texture(egui_ctx, icon_path) {
                        painter.image(
                            tex.id(),
                            r.shrink(4.0 * scale),
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                } else if let Some(item) = item_id {
                    let short: String = item
                        .rsplit('.')
                        .next()
                        .unwrap_or(item)
                        .chars()
                        .take(8)
                        .collect();
                    painter.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        short,
                        FontId::proportional((10.0 * scale).max(7.5)),
                        Color32::from_rgb(230, 234, 245),
                    );
                }
                if *count > 1 {
                    painter.text(
                        r.right_bottom() - Vec2::new(4.0 * scale, 3.0 * scale),
                        Align2::RIGHT_BOTTOM,
                        format!("x{}", count),
                        FontId::proportional((10.0 * scale).max(7.5)),
                        Color32::from_rgb(255, 215, 64),
                    );
                }
            }

            WidgetKind::Image { asset_path, tint } => {
                if let Some(tex) = self.get_or_load_texture(egui_ctx, asset_path) {
                    painter.image(
                        tex.id(),
                        r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        to_c32(*tint, op),
                    );
                } else {
                    painter.rect_filled(r, cmd.style.corner_radius * scale, to_c32(*tint, op));
                }
            }

            WidgetKind::Checkbox { checked, label, .. } => {
                let box_s = (18.0 * scale).min(r.height());
                let br = Rect::from_min_size(
                    Pos2::new(r.left(), r.center().y - box_s * 0.5),
                    Vec2::splat(box_s),
                );
                painter.rect_filled(br, 3.0, to_c32(cmd.style.background, op));
                painter.rect_stroke(br, 3.0, Stroke::new(1.4_f32, to_c32(cmd.style.border_color, op)));
                if *checked {
                    painter.rect_filled(br.shrink(3.5 * scale), 2.0, Color32::from_rgb(54, 223, 255));
                }
                painter.text(
                    Pos2::new(br.right() + 8.0 * scale, r.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional((12.5 * scale).max(8.0)),
                    Color32::WHITE,
                );
            }

            WidgetKind::Slider {
                value, min, max, ..
            } => {
                let track = Rect::from_center_size(
                    r.center(),
                    Vec2::new(r.width(), (6.0 * scale).max(3.0)),
                );
                painter.rect_filled(track, 3.0, to_c32(cmd.style.background, op));
                let frac = ((*value - *min) / (*max - *min).max(1e-4)).clamp(0.0, 1.0);
                let fill = Rect::from_min_size(
                    track.min,
                    Vec2::new(track.width() * frac, track.height()),
                );
                painter.rect_filled(fill, 3.0, Color32::from_rgb(54, 223, 255));
                painter.circle_filled(
                    Pos2::new(track.left() + track.width() * frac, track.center().y),
                    7.0 * scale,
                    Color32::WHITE,
                );
            }

            WidgetKind::NotificationToast {
                title,
                subtitle,
                accent_color,
            } => {
                let mut st = cmd.style.clone();
                st.chamfer = [10.0, 2.0, 10.0, 2.0];
                st.border_color = *accent_color;
                paint_styled_surface(painter, r, &st, op, scale, false, false);
                painter.text(
                    Pos2::new(r.left() + 14.0 * scale, r.top() + 16.0 * scale),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional((13.0 * scale).max(8.5)),
                    to_c32(*accent_color, op),
                );
                painter.text(
                    Pos2::new(r.left() + 14.0 * scale, r.top() + 34.0 * scale),
                    Align2::LEFT_CENTER,
                    subtitle,
                    FontId::proportional((11.5 * scale).max(8.0)),
                    Color32::WHITE,
                );
            }

            WidgetKind::Shape {
                kind,
                fill,
                stroke,
                stroke_width,
            } => {
                let fcol = to_c32(*fill, op);
                let scol = to_c32(*stroke, op);
                match kind {
                    ShapeKind::Circle { radius } => {
                        painter.circle(
                            r.center(),
                            *radius * scale,
                            fcol,
                            Stroke::new(*stroke_width * scale, scol),
                        );
                    }
                    ShapeKind::Polygon { points } => {
                        let abs: Vec<[f32; 2]> = points
                            .iter()
                            .map(|p| [r.left() + p[0] * scale, r.top() + p[1] * scale])
                            .collect();
                        fill_polygon_solid(painter, &abs, fcol);
                        if *stroke_width > 0.05 {
                            stroke_closed_poly(painter, &abs, Stroke::new(*stroke_width * scale, scol));
                        }
                    }
                    _ => {
                        painter.rect_filled(r, cmd.style.corner_radius * scale, fcol);
                        if *stroke_width > 0.05 {
                            painter.rect_stroke(
                                r,
                                cmd.style.corner_radius * scale,
                                Stroke::new(*stroke_width * scale, scol),
                            );
                        }
                    }
                }
            }

            WidgetKind::Divider {
                horizontal,
                thickness,
            } => {
                let st = Stroke::new((*thickness * scale).max(1.0), to_c32(cmd.style.border_color, op));
                if *horizontal {
                    painter.line_segment([r.left_center(), r.right_center()], st);
                } else {
                    painter.line_segment([r.center_top(), r.center_bottom()], st);
                }
            }

            WidgetKind::ListView {
                items,
                selected_index,
                ..
            } => {
                paint_styled_surface(painter, r, &cmd.style, op, scale, is_hovered, is_focused);
                let clipped = painter.with_clip_rect(r.shrink(2.0 * scale));
                let row_pitch = 28.0 * scale;
                let top_pad = 6.0 * scale;
                let max_rows = ((r.height() - top_pad) / row_pitch.max(1.0)).ceil().max(1.0) as usize;
                for (idx, item_txt) in items.iter().take(max_rows).enumerate() {
                    let ry = r.top() + top_pad + idx as f32 * row_pitch;
                    let row_r = Rect::from_min_size(
                        Pos2::new(r.left() + 6.0 * scale, ry),
                        Vec2::new((r.width() - 12.0 * scale).max(24.0), (25.0 * scale).max(14.0)),
                    );
                    let is_sel = idx == *selected_index;
                    let row_bg = if is_sel {
                        Color32::from_rgba_unmultiplied(84, 28, 145, (225.0 * op) as u8)
                    } else if idx % 2 == 0 {
                        Color32::from_rgba_unmultiplied(22, 24, 38, (185.0 * op) as u8)
                    } else {
                        Color32::from_rgba_unmultiplied(16, 18, 28, (165.0 * op) as u8)
                    };
                    clipped.rect_filled(row_r, 3.0 * scale, row_bg);
                    if is_sel {
                        clipped.rect_stroke(
                            row_r,
                            3.0 * scale,
                            Stroke::new(1.4 * scale, Color32::from_rgb(54, 223, 255)),
                        );
                    }
                    clipped.text(
                        Pos2::new(row_r.left() + 8.0 * scale, row_r.center().y),
                        Align2::LEFT_CENTER,
                        item_txt,
                        FontId::proportional((12.0 * scale).max(8.0)),
                        if is_sel {
                            Color32::from_rgb(255, 215, 64)
                        } else {
                            Color32::from_rgb(236, 238, 248)
                        },
                    );
                }
                if items.is_empty() {
                    clipped.text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        "(Nessun elemento disponibile)",
                        FontId::proportional((11.5 * scale).max(8.0)),
                        Color32::from_rgb(130, 136, 156),
                    );
                }
            }

            _ => {
                paint_styled_surface(painter, r, &cmd.style, op, scale, is_hovered, is_focused);
            }
        }
    }
}

#[inline]
fn clamp_vec2(v: Vec2, max_len: f32) -> Vec2 {
    let l = v.length();
    if l > max_len && l > 1e-5 {
        v * (max_len / l)
    } else {
        v
    }
}

#[inline]
pub fn to_c32(c: UiColor, opacity: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        (c.r.clamp(0.0, 1.0) * 255.0) as u8,
        (c.g.clamp(0.0, 1.0) * 255.0) as u8,
        (c.b.clamp(0.0, 1.0) * 255.0) as u8,
        ((c.a * opacity).clamp(0.0, 1.0) * 255.0) as u8,
    )
}

#[inline]
fn to_ui_rect(r: Rect) -> UiRect {
    UiRect {
        x: r.left(),
        y: r.top(),
        width: r.width(),
        height: r.height(),
    }
}

fn resolve_live_glyph(engine_ctx: Option<&EngineContext>, action: &str) -> String {
    if let Some(ctx) = engine_ctx {
        let di = ctx.dragon_input.read();
        let enh = ctx.enhanced_input.read();
        di.resolve_action_prompt(&enh, action).formatted()
    } else {
        action.to_string()
    }
}

/// Paints a chamfered / skewed / custom-polygon / rounded surface with outer glow, shadows,
/// true per-vertex multi-stop gradients, metallic bevel, and focus ring (`WS06`).
pub fn paint_styled_surface(
    painter: &Painter,
    r: Rect,
    style: &WidgetStyle,
    opacity: f32,
    scale: f32,
    is_hovered: bool,
    is_focused: bool,
) {
    let has_poly = !style.custom_polygon.is_empty()
        || style.chamfer.iter().any(|&c| c > 0.2)
        || style.skew_x.abs() > 0.2;

    // Outer glow (`WS06`)
    if let Some(gc) = style.glow_color {
        if style.glow_radius > 0.5 {
            let gr = r.expand(style.glow_radius * scale * 0.6);
            painter.rect_filled(
                gr,
                (style.corner_radius + style.glow_radius) * scale,
                to_c32(gc, opacity * 0.26),
            );
        }
    }

    // Drop shadow (`WS06`)
    if let Some(sh) = style.outer_shadow {
        let sr = r
            .translate(Vec2::new(sh.offset[0] * scale, sh.offset[1] * scale))
            .expand(sh.spread * scale);
        painter.rect_filled(sr, style.corner_radius * scale, to_c32(sh.color, opacity));
    } else if style.shadow_enabled {
        let sr = r.translate(Vec2::new(3.0 * scale, 4.0 * scale));
        painter.rect_filled(
            sr,
            style.corner_radius * scale,
            Color32::from_rgba_unmultiplied(0, 0, 0, (125.0 * opacity) as u8),
        );
    }

    let stops: Vec<GradientStop> = if !style.gradient_stops.is_empty() {
        style.gradient_stops.clone()
    } else if let Some(ge) = style.gradient_end {
        vec![
            GradientStop::new(0.0, style.background),
            GradientStop::new(1.0, ge),
        ]
    } else {
        Vec::new()
    };

    if has_poly {
        let poly: Vec<[f32; 2]> = if !style.custom_polygon.is_empty() {
            style
                .custom_polygon
                .iter()
                .map(|p| [r.left() + p[0] * r.width(), r.top() + p[1] * r.height()])
                .collect()
        } else {
            build_chamfer_skew_polygon(
                to_ui_rect(r),
                style.chamfer.map(|c| c * scale),
                style.skew_x * scale,
            )
        };

        if !stops.is_empty() {
            fill_polygon_gradient(
                painter,
                &poly,
                r,
                &stops,
                style.gradient_angle_deg,
                style.gradient_kind,
                opacity,
            );
        } else {
            fill_polygon_solid(painter, &poly, to_c32(style.background, opacity));
        }

        if style.border_width > 0.05 {
            let bc = if is_focused {
                Color32::from_rgb(54, 223, 255)
            } else if is_hovered {
                to_c32(
                    lerp_color(style.border_color, UiColor::WHITE, 0.35),
                    opacity,
                )
            } else {
                to_c32(style.border_color, opacity)
            };
            stroke_closed_poly(
                painter,
                &poly,
                Stroke::new((style.border_width * scale).max(1.0), bc),
            );
        }
    } else {
        let rounding = if let Some(cr) = style.corner_radii {
            Rounding {
                nw: cr.tl * scale,
                ne: cr.tr * scale,
                se: cr.br * scale,
                sw: cr.bl * scale,
            }
        } else {
            Rounding::same(style.corner_radius * scale)
        };

        if !stops.is_empty() {
            let poly = vec![
                [r.left(), r.top()],
                [r.right(), r.top()],
                [r.right(), r.bottom()],
                [r.left(), r.bottom()],
            ];
            fill_polygon_gradient(
                painter,
                &poly,
                r,
                &stops,
                style.gradient_angle_deg,
                style.gradient_kind,
                opacity,
            );
        } else {
            painter.rect_filled(r, rounding, to_c32(style.background, opacity));
        }

        if style.border_width > 0.05 || is_focused {
            let bc = if is_focused {
                Color32::from_rgb(54, 223, 255)
            } else {
                to_c32(style.border_color, opacity)
            };
            painter.rect_stroke(
                r,
                rounding,
                Stroke::new((style.border_width * scale).max(1.0), bc),
            );
        }
    }
}

/// Paints the complete `WS07` Advanced Progress & Gauge System (trapezoid/polygon/segmented/radial,
/// multi-stop gradient fill, delayed damage trail, shield overlay, critical pulse, phase ticks, label).
pub fn paint_gauge_bar(
    painter: &Painter,
    r: Rect,
    cfg: &GaugeConfig,
    style: &WidgetStyle,
    opacity: f32,
    scale: f32,
    clock_s: f32,
) {
    let frac = cfg.normalized(cfg.value).clamp(0.0, 1.0);
    let is_crit = cfg.is_critical();
    let crit_pulse = if is_crit {
        0.5 + 0.5 * (clock_s * cfg.critical_pulse_hz * std::f32::consts::TAU).sin()
    } else {
        0.0
    };

    if cfg.orientation == GaugeOrientation::Radial {
        let c = r.center();
        let rad = (r.width().min(r.height()) * 0.45).max(6.0);
        let thick = (r.width().min(r.height()) * 0.14).max(3.0);
        painter.circle_stroke(c, rad, Stroke::new(thick, to_c32(style.background, opacity)));
        let steps = (36.0 * frac).ceil() as usize;
        if steps >= 1 {
            let mut pts = Vec::with_capacity(steps + 1);
            for s in 0..=steps {
                let a = -std::f32::consts::FRAC_PI_2
                    + (s as f32 / 36.0) * std::f32::consts::TAU;
                pts.push(c + Vec2::new(a.cos(), a.sin()) * rad);
            }
            let fc = sample_gradient(&cfg.fill_gradient, frac, cfg.fill_color);
            painter.add(Shape::line(pts, Stroke::new(thick, to_c32(fc, opacity))));
        }
        if let Some(lbl) = cfg.formatted_label() {
            painter.text(
                c,
                Align2::CENTER_CENTER,
                lbl,
                FontId::proportional((11.5 * scale).max(8.0)),
                Color32::WHITE,
            );
        }
        return;
    }

    // Segmented Bar (e.g. 5 slanted electric-blue energy segments OR variable-weight segments, `WS07`, `WS69`)
    if cfg.segments >= 2 {
        let n = cfg.segments as usize;
        let gap = cfg.segment_gap * scale;
        let weights: Vec<f32> = if cfg.segment_weights.len() == n {
            cfg.segment_weights.iter().map(|w| w.max(0.1)).collect()
        } else {
            vec![1.0; n]
        };
        let total_w: f32 = weights.iter().sum();
        let avail_w = (r.width() - gap * (n.saturating_sub(1) as f32)).max(4.0);
        let mut cur_x = r.left();
        let mut accum_weight = 0.0f32;
        let full_glow = frac >= 0.995;

        for (i, &wt) in weights.iter().enumerate() {
            let sw = avail_w * (wt / total_w);
            let sr = Rect::from_min_size(Pos2::new(cur_x, r.top()), Vec2::new(sw, r.height()));
            let seg_poly = build_chamfer_skew_polygon(
                to_ui_rect(sr),
                cfg.chamfer.map(|c| c * scale),
                cfg.skew_x * scale,
            );
            fill_polygon_solid(painter, &seg_poly, to_c32(style.background, opacity));

            let seg_start = accum_weight / total_w;
            let seg_span = wt / total_w;
            let seg_fill = ((frac - seg_start) / seg_span.max(1e-5)).clamp(0.0, 1.0);
            if seg_fill > 0.01 {
                let fr = Rect::from_min_size(sr.min, Vec2::new(sw * seg_fill, sr.height()));
                let fpoly = build_chamfer_skew_polygon(
                    to_ui_rect(fr),
                    cfg.chamfer.map(|c| c * scale),
                    cfg.skew_x * scale,
                );
                if !cfg.fill_gradient.is_empty() {
                    fill_polygon_gradient(
                        painter,
                        &fpoly,
                        fr,
                        &cfg.fill_gradient,
                        0.0,
                        GradientKind::Linear,
                        opacity,
                    );
                } else {
                    fill_polygon_solid(painter, &fpoly, to_c32(cfg.fill_color, opacity));
                }
            }

            let border_c = if full_glow {
                let p = 0.75 + 0.25 * (clock_s * 6.0 + i as f32 * 0.5).sin();
                lerp_color(style.border_color, UiColor::WHITE, p * 0.55)
            } else {
                style.border_color
            };
            stroke_closed_poly(
                painter,
                &seg_poly,
                Stroke::new((style.border_width * scale).max(1.0), to_c32(border_c, opacity)),
            );

            cur_x += sw + gap;
            accum_weight += wt;
        }
        return;
    }

    // Continuous Trapezoidal / Custom-Polygon Multi-Layer Bar (`WS07`, `WS69`)
    let build_sub_poly = |sub_frac_0: f32, sub_frac_1: f32| -> Vec<[f32; 2]> {
        let f0 = sub_frac_0.clamp(0.0, 1.0);
        let f1 = sub_frac_1.clamp(0.0, 1.0);
        let sr = if cfg.orientation == GaugeOrientation::Vertical {
            let h = r.height() * (f1 - f0).max(0.0);
            Rect::from_min_size(Pos2::new(r.left(), r.bottom() - r.height() * f1), Vec2::new(r.width(), h))
        } else if cfg.reverse_fill {
            let w = r.width() * (f1 - f0).max(0.0);
            Rect::from_min_size(Pos2::new(r.right() - r.width() * f1, r.top()), Vec2::new(w, r.height()))
        } else {
            let w = r.width() * (f1 - f0).max(0.0);
            Rect::from_min_size(Pos2::new(r.left() + r.width() * f0, r.top()), Vec2::new(w, r.height()))
        };
        if !cfg.mask_polygon.is_empty() {
            cfg.mask_polygon
                .iter()
                .map(|p| [sr.left() + p[0] * sr.width(), sr.top() + p[1] * sr.height()])
                .collect()
        } else {
            build_chamfer_skew_polygon(
                to_ui_rect(sr),
                cfg.chamfer.map(|c| c * scale),
                cfg.skew_x * scale,
            )
        }
    };

    if is_crit {
        let glow_r = r.expand((2.5 + crit_pulse * 4.0) * scale);
        painter.rect_filled(
            glow_r,
            3.0,
            Color32::from_rgba_unmultiplied(255, 32, 64, ((40.0 + 70.0 * crit_pulse) * opacity) as u8),
        );
    }

    let bg_poly = build_sub_poly(0.0, 1.0);
    fill_polygon_solid(painter, &bg_poly, to_c32(style.background, opacity));

    // Layer 1: Delayed damage trail (`WS07`)
    if let Some(tv) = cfg.trail_value {
        let tfrac = cfg.normalized(tv).clamp(0.0, 1.0);
        if tfrac > frac + 0.004 {
            let tpoly = build_sub_poly(0.0, tfrac);
            fill_polygon_solid(painter, &tpoly, to_c32(cfg.trail_color, opacity));
        }
    }

    // Layer 2: Active gradient fill
    if frac > 0.003 {
        let fpoly = build_sub_poly(0.0, frac);
        if !cfg.fill_gradient.is_empty() {
            fill_polygon_gradient(
                painter,
                &fpoly,
                r,
                &cfg.fill_gradient,
                0.0,
                GradientKind::Linear,
                opacity,
            );
        } else {
            fill_polygon_solid(painter, &fpoly, to_c32(cfg.fill_color, opacity));
        }
        // Inner top specular highlight line (`WS69`)
        let hx0 = r.left() + cfg.skew_x * scale + 4.0 * scale;
        let hx1 = r.left() + r.width() * frac + cfg.skew_x * scale - 4.0 * scale;
        if hx1 > hx0 {
            painter.line_segment(
                [
                    Pos2::new(hx0, r.top() + 2.2 * scale),
                    Pos2::new(hx1, r.top() + 2.2 * scale),
                ],
                Stroke::new(
                    1.2 * scale,
                    Color32::from_rgba_unmultiplied(255, 255, 255, (115.0 * opacity) as u8),
                ),
            );
        }
    }

    // Layer 3: Shield overlay (`WS07`)
    if let Some(sv) = cfg.shield_value {
        let sfrac = cfg.normalized(sv).clamp(0.0, 1.0);
        if sfrac > 0.005 {
            let spoly = build_sub_poly(0.0, sfrac.min(1.0));
            stroke_closed_poly(
                painter,
                &spoly,
                Stroke::new(2.0 * scale, to_c32(cfg.shield_color, opacity)),
            );
        }
    }

    // Phase / threshold tick marks (`WS07`)
    for &tm in &cfg.tick_marks {
        let t = tm.clamp(0.01, 0.99);
        let tx = r.left() + r.width() * t;
        painter.line_segment(
            [
                Pos2::new(tx + cfg.skew_x * scale, r.top() + 1.0),
                Pos2::new(tx, r.bottom() - 1.0),
            ],
            Stroke::new(1.2 * scale, Color32::from_rgba_unmultiplied(255, 255, 255, 160)),
        );
    }

    // Metallic border with critical pulse
    let border_col = if is_crit {
        lerp_color(
            style.border_color,
            UiColor::rgba(1.0, 0.35, 0.45, 1.0),
            crit_pulse,
        )
    } else {
        style.border_color
    };
    stroke_closed_poly(
        painter,
        &bg_poly,
        Stroke::new(
            (style.border_width + crit_pulse * 1.0) * scale,
            to_c32(border_col, opacity),
        ),
    );

    if let Some(lbl) = cfg.formatted_label() {
        painter.text(
            r.center() + Vec2::new(1.0, 1.0),
            Align2::CENTER_CENTER,
            &lbl,
            FontId::proportional((11.0 * scale).max(7.5)),
            Color32::from_rgba_unmultiplied(0, 0, 0, (200.0 * opacity) as u8),
        );
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            lbl,
            FontId::proportional((11.0 * scale).max(7.5)),
            Color32::WHITE,
        );
    }
}

fn fill_polygon_solid(painter: &Painter, pts: &[[f32; 2]], col: Color32) {
    let tris = triangulate_polygon_2d(pts);
    if tris.is_empty() {
        return;
    }
    let mut mesh = Mesh::default();
    for &[x, y] in pts {
        mesh.vertices.push(Vertex {
            pos: Pos2::new(x, y),
            uv: Pos2::ZERO,
            color: col,
        });
    }
    mesh.indices = tris;
    painter.add(Shape::mesh(mesh));
}

fn fill_polygon_gradient(
    painter: &Painter,
    pts: &[[f32; 2]],
    bounds: Rect,
    stops: &[GradientStop],
    angle_deg: f32,
    kind: GradientKind,
    opacity: f32,
) {
    let tris = triangulate_polygon_2d(pts);
    if tris.is_empty() {
        return;
    }
    let rad = angle_deg.to_radians();
    let dir = Vec2::new(rad.cos(), rad.sin());
    let center = bounds.center();
    let half_ext = Vec2::new(bounds.width().max(1.0) * 0.5, bounds.height().max(1.0) * 0.5);

    let mut mesh = Mesh::default();
    for &[x, y] in pts {
        let p = Pos2::new(x, y);
        let t = match kind {
            GradientKind::Linear => {
                let rel = Vec2::new(
                    (p.x - center.x) / half_ext.x,
                    (p.y - center.y) / half_ext.y,
                );
                (rel.dot(dir) * 0.5 + 0.5).clamp(0.0, 1.0)
            }
            GradientKind::Radial => {
                let rel = Vec2::new(
                    (p.x - center.x) / half_ext.x,
                    (p.y - center.y) / half_ext.y,
                );
                rel.length().clamp(0.0, 1.0)
            }
            GradientKind::Angular => {
                let a = (p.y - center.y).atan2(p.x - center.x);
                ((a + std::f32::consts::PI) / std::f32::consts::TAU).clamp(0.0, 1.0)
            }
        };
        let col = sample_gradient(stops, t, UiColor::BLACK);
        mesh.vertices.push(Vertex {
            pos: p,
            uv: Pos2::ZERO,
            color: to_c32(col, opacity),
        });
    }
    mesh.indices = tris;
    painter.add(Shape::mesh(mesh));
}

fn stroke_closed_poly(painter: &Painter, pts: &[[f32; 2]], stroke: Stroke) {
    if pts.len() < 2 {
        return;
    }
    let mut line: Vec<Pos2> = pts.iter().map(|p| Pos2::new(p[0], p[1])).collect();
    line.push(line[0]);
    painter.add(Shape::line(line, stroke));
}

#[allow(clippy::too_many_arguments)]
fn paint_rich_text_spans(
    painter: &Painter,
    rect: Rect,
    spans: &[RichTextSpan],
    base_size: f32,
    default_col: UiColor,
    highlight_col: UiColor,
    opacity: f32,
    engine_ctx: Option<&EngineContext>,
) {
    let mut cx = rect.left();
    let mut cy = rect.top() + base_size * 0.65;
    let line_h = base_size * 1.38;

    for sp in spans {
        match sp {
            RichTextSpan::Text {
                content,
                bold,
                color,
                size_scale,
                ..
            } => {
                let fs = (base_size * size_scale).max(7.5);
                let col = to_c32(
                    color.unwrap_or(if *bold { highlight_col } else { default_col }),
                    opacity,
                );
                for (line, text) in content.split('\n').enumerate() {
                    if line > 0 {
                        cx = rect.left();
                        cy += line_h.max(fs * 1.2);
                    }
                    for word in text.split_inclusive(' ') {
                        let glyphs = painter.layout_no_wrap(
                            word.to_owned(), FontId::proportional(fs), col,
                        );
                        let size = glyphs.size();
                        if cx > rect.left() + 4.0 && cx + size.x > rect.right() {
                            cx = rect.left();
                            cy += line_h.max(size.y);
                        }
                        if cy > rect.bottom() {
                            return;
                        }
                        painter.galley(Pos2::new(cx, cy - size.y * 0.5), glyphs, col);
                        cx += size.x;
                    }
                }
            }
            RichTextSpan::ActionGlyph { action_id } => {
                let lbl = resolve_live_glyph(engine_ctx, action_id);
                let bw = (18.0 + lbl.len() as f32 * base_size * 0.55).max(22.0);
                if cx + bw > rect.right() {
                    cx = rect.left();
                    cy += line_h;
                }
                let br = Rect::from_min_size(
                    Pos2::new(cx, cy - base_size * 0.58),
                    Vec2::new(bw, base_size * 1.16),
                );
                painter.rect_filled(br, 3.0, Color32::from_rgb(24, 26, 40));
                painter.rect_stroke(br, 3.0, Stroke::new(1.2_f32, to_c32(highlight_col, opacity)));
                painter.text(
                    br.center(),
                    Align2::CENTER_CENTER,
                    lbl,
                    FontId::proportional((base_size * 0.85).max(7.5)),
                    Color32::from_rgb(255, 215, 64),
                );
                cx += bw + 4.0;
            }
            RichTextSpan::InlineIcon { icon_id } => {
                let tag = format!("◆{}", icon_id);
                let est_w = tag.chars().count() as f32 * base_size * 0.55;
                painter.text(
                    Pos2::new(cx, cy),
                    Align2::LEFT_CENTER,
                    tag,
                    FontId::proportional(base_size.max(7.5)),
                    to_c32(highlight_col, opacity),
                );
                cx += est_w + 3.0;
            }
        }
    }
}

/// Circular GIS vector minimap with real streets, building footprints, red enemy markers,
/// friendly NPCs, quest/waypoint pins, north badge, and purple special-ability border (`WS63`, `WS72`).
#[allow(clippy::too_many_arguments)]
fn paint_minimap_cartography(
    painter: &Painter,
    r: Rect,
    widget_zoom: f32,
    show_player_arrow: bool,
    cartography: Option<&CartographicViewData>,
    style: &WidgetStyle,
    opacity: f32,
    scale: f32,
    clock_s: f32,
) {
    let center = r.center();
    let radius = (r.width().min(r.height()) * 0.5).max(16.0);

    painter.circle_filled(
        center,
        radius,
        Color32::from_rgba_unmultiplied(18, 22, 28, (238.0 * opacity) as u8),
    );

    if let Some(map) = cartography {
        let meters_r = (map.zoom_meters_radius / widget_zoom.max(0.2)).max(20.0);
        let px_per_m = radius / meters_r;
        let rot = if map.north_up { 0.0 } else { -map.player_yaw_rad };
        let (sin_r, cos_r) = rot.sin_cos();

        let project = |wx: f32, wz: f32| -> Pos2 {
            let dx = wx - map.player_xz[0];
            let dz = wz - map.player_xz[1];
            let rx = dx * cos_r - dz * sin_r;
            let rz = dx * sin_r + dz * cos_r;
            Pos2::new(center.x + rx * px_per_m, center.y + rz * px_per_m)
        };

        // Building blocks clipped inside circle
        for bld in &map.buildings {
            if bld.polygon_xz.len() < 3 {
                continue;
            }
            let p0 = project(bld.polygon_xz[0][0], bld.polygon_xz[0][1]);
            if p0.distance(center) > radius * 1.15 {
                continue;
            }
            let mut poly = Vec::with_capacity(bld.polygon_xz.len());
            for pt in &bld.polygon_xz {
                let sp = project(pt[0], pt[1]);
                let v = sp - center;
                let cl = if v.length() > radius - 3.0 {
                    center + v.normalized() * (radius - 3.0)
                } else {
                    sp
                };
                poly.push([cl.x, cl.y]);
            }
            fill_polygon_solid(
                painter,
                &poly,
                Color32::from_rgba_unmultiplied(46, 52, 64, (220.0 * opacity) as u8),
            );
        }

        // Vector streets
        for rd in &map.roads {
            for seg in rd.points_xz.windows(2) {
                let a = project(seg[0][0], seg[0][1]);
                let b = project(seg[1][0], seg[1][1]);
                if a.distance(center) <= radius - 2.0 || b.distance(center) <= radius - 2.0 {
                    let ca = center + clamp_vec2(a - center, radius - 3.0);
                    let cb = center + clamp_vec2(b - center, radius - 3.0);
                    let w = (rd.width_m * px_per_m).clamp(2.2, 11.0);
                    let col = if rd.is_primary_road {
                        Color32::from_rgba_unmultiplied(116, 124, 138, (235.0 * opacity) as u8)
                    } else {
                        Color32::from_rgba_unmultiplied(84, 92, 106, (220.0 * opacity) as u8)
                    };
                    painter.line_segment([ca, cb], Stroke::new(w, col));
                }
            }
        }

        // GPS / Objective route
        for seg in map.route_xz.windows(2) {
            let a = center + clamp_vec2(project(seg[0][0], seg[0][1]) - center, radius - 4.0);
            let b = center + clamp_vec2(project(seg[1][0], seg[1][1]) - center, radius - 4.0);
            painter.line_segment([a, b], Stroke::new(2.4 * scale, Color32::from_rgb(54, 223, 255)));
        }

        // Markers (Red enemies, green/cyan NPCs, gold quest objectives)
        for mk in &map.markers {
            if map.hidden_marker_kinds.contains(&mk.kind) || mk.kind == MapMarkerKind::Player {
                continue;
            }
            let raw_p = project(mk.world_xz[0], mk.world_xz[1]);
            let p = center + clamp_vec2(raw_p - center, radius - 6.0 * scale);
            let col = match mk.kind {
                MapMarkerKind::Hostile => Color32::from_rgb(243, 33, 69),
                MapMarkerKind::FriendlyNpc => Color32::from_rgb(54, 223, 255),
                MapMarkerKind::QuestObjective => Color32::from_rgb(255, 215, 64),
                MapMarkerKind::Shop => Color32::from_rgb(163, 44, 255),
                MapMarkerKind::Waypoint => Color32::from_rgb(80, 245, 160),
                _ => Color32::WHITE,
            };
            painter.circle_filled(p, 3.8 * scale, col);
            painter.circle_stroke(p, 3.8 * scale, Stroke::new(1.0_f32, Color32::BLACK));
        }
    } else {
        // Fallback street crosshairs in Designer preview when no live cartography is injected yet
        painter.line_segment(
            [
                Pos2::new(center.x - radius * 0.85, center.y + 8.0 * scale),
                Pos2::new(center.x + radius * 0.85, center.y + 8.0 * scale),
            ],
            Stroke::new(8.0 * scale, Color32::from_rgb(92, 100, 114)),
        );
        painter.line_segment(
            [
                Pos2::new(center.x - 10.0 * scale, center.y - radius * 0.85),
                Pos2::new(center.x - 10.0 * scale, center.y + radius * 0.85),
            ],
            Stroke::new(7.0 * scale, Color32::from_rgb(84, 92, 104)),
        );
    }

    // Center white directional player arrow (`WS72`, matches ref_01..05.jpg!)
    if show_player_arrow {
        let yaw = cartography
            .map(|m| if m.north_up { m.player_yaw_rad } else { 0.0 })
            .unwrap_or(0.0);
        let fwd = Vec2::new(yaw.sin(), -yaw.cos());
        let right = Vec2::new(fwd.y, -fwd.x);
        let s = 7.5 * scale;
        let arrow = vec![
            center + fwd * (s * 1.25),
            center - fwd * (s * 0.85) + right * (s * 0.78),
            center - fwd * (s * 0.45),
            center - fwd * (s * 0.85) - right * (s * 0.78),
        ];
        painter.add(Shape::convex_polygon(
            arrow,
            Color32::WHITE,
            Stroke::new(1.3 * scale, Color32::BLACK),
        ));
    }

    // Outer metallic ring (or animated electric purple ring during ultimate abilities, `WS72`)
    let special_ring = cartography.map(|c| c.special_border_active).unwrap_or(false);
    let ring_col = if special_ring {
        let p = 0.75 + 0.25 * (clock_s * 8.0).sin();
        Color32::from_rgb((175.0 * p) as u8, 48, 255)
    } else {
        to_c32(style.border_color, opacity)
    };
    painter.circle_stroke(
        center,
        radius,
        Stroke::new(if special_ring { 3.4 } else { 2.6 } * scale, ring_col),
    );

    // North badge (`N`)
    let n_pos = Pos2::new(center.x, center.y + radius - 6.0 * scale);
    painter.circle_filled(n_pos, 8.0 * scale, Color32::from_rgb(12, 12, 18));
    painter.text(
        n_pos,
        Align2::CENTER_CENTER,
        "N",
        FontId::proportional((9.5 * scale).max(7.0)),
        Color32::WHITE,
    );
}

#[allow(clippy::too_many_arguments)]
fn paint_world_map_cartography(
    painter: &Painter,
    r: Rect,
    widget_zoom: f32,
    pan_xz: [f32; 2],
    show_street_names: bool,
    show_legend: bool,
    cartography: Option<&CartographicViewData>,
    style: &WidgetStyle,
    opacity: f32,
    scale: f32,
) {
    paint_styled_surface(painter, r, style, opacity, scale, false, false);
    let map_r = r.shrink(14.0 * scale);
    let clipped = painter.with_clip_rect(map_r);
    let center = map_r.center();

    if let Some(map) = cartography {
        let eff_pan = [
            map.player_xz[0] + pan_xz[0] + map.pan_offset_xz[0],
            map.player_xz[1] + pan_xz[1] + map.pan_offset_xz[1],
        ];
        let px_per_m = (1.65 * widget_zoom.max(0.15) * scale).clamp(0.15, 18.0);
        let project = |wx: f32, wz: f32| -> Pos2 {
            Pos2::new(
                center.x + (wx - eff_pan[0]) * px_per_m,
                center.y + (wz - eff_pan[1]) * px_per_m,
            )
        };

        for bld in &map.buildings {
            if bld.polygon_xz.len() < 3 {
                continue;
            }
            let p0 = project(bld.polygon_xz[0][0], bld.polygon_xz[0][1]);
            if !map_r.expand(80.0).contains(p0) {
                continue;
            }
            let poly: Vec<[f32; 2]> = bld
                .polygon_xz
                .iter()
                .map(|pt| {
                    let sp = project(pt[0], pt[1]);
                    [sp.x, sp.y]
                })
                .collect();
            fill_polygon_solid(
                &clipped,
                &poly,
                Color32::from_rgba_unmultiplied(44, 50, 64, (225.0 * opacity) as u8),
            );
        }

        for rd in &map.roads {
            for seg in rd.points_xz.windows(2) {
                let a = project(seg[0][0], seg[0][1]);
                let b = project(seg[1][0], seg[1][1]);
                if map_r.expand(60.0).contains(a) || map_r.expand(60.0).contains(b) {
                    let w = (rd.width_m * px_per_m).clamp(1.8, 12.0);
                    clipped.line_segment(
                        [a, b],
                        Stroke::new(
                            w,
                            if rd.is_primary_road {
                                Color32::from_rgb(122, 132, 148)
                            } else {
                                Color32::from_rgb(84, 92, 108)
                            },
                        ),
                    );
                }
            }
            if show_street_names {
                if let (Some(name), Some(mid)) = (&rd.street_name, rd.points_xz.get(rd.points_xz.len() / 2)) {
                    let mp = project(mid[0], mid[1]);
                    if map_r.contains(mp) {
                        clipped.text(
                            mp,
                            Align2::CENTER_CENTER,
                            name,
                            FontId::proportional((10.0 * scale).max(7.5)),
                            Color32::from_rgb(205, 212, 228),
                        );
                    }
                }
            }
        }

        for mk in &map.markers {
            if map.hidden_marker_kinds.contains(&mk.kind) {
                continue;
            }
            let p = project(mk.world_xz[0], mk.world_xz[1]);
            if !map_r.contains(p) {
                continue;
            }
            let col = match mk.kind {
                MapMarkerKind::Player => Color32::WHITE,
                MapMarkerKind::Hostile => Color32::from_rgb(243, 33, 69),
                MapMarkerKind::FriendlyNpc => Color32::from_rgb(54, 223, 255),
                MapMarkerKind::QuestObjective => Color32::from_rgb(255, 215, 64),
                MapMarkerKind::Shop => Color32::from_rgb(163, 44, 255),
                _ => Color32::from_rgb(110, 240, 175),
            };
            clipped.circle_filled(p, 5.5 * scale, col);
            if !mk.label.is_empty() {
                clipped.text(
                    p + Vec2::new(8.0 * scale, 0.0),
                    Align2::LEFT_CENTER,
                    &mk.label,
                    FontId::proportional((11.0 * scale).max(7.5)),
                    col,
                );
            }
        }

        let header = if map.street_name.is_empty() {
            map.district_name.clone()
        } else {
            format!("{}  •  {}", map.district_name, map.street_name)
        };
        painter.text(
            Pos2::new(map_r.left() + 12.0 * scale, map_r.top() + 16.0 * scale),
            Align2::LEFT_CENTER,
            header,
            FontId::proportional((16.0 * scale).max(10.0)),
            Color32::from_rgb(255, 215, 64),
        );
    }

    if show_legend {
        let leg = Rect::from_min_size(
            Pos2::new(map_r.right() - 180.0 * scale, map_r.bottom() - 96.0 * scale),
            Vec2::new(172.0 * scale, 88.0 * scale),
        );
        painter.rect_filled(leg, 4.0, Color32::from_rgba_unmultiplied(12, 12, 20, 230));
        painter.rect_stroke(leg, 4.0, Stroke::new(1.2_f32, Color32::from_rgb(168, 180, 196)));
        for (i, (lbl, col)) in [
            ("● Obiettivo Missione", Color32::from_rgb(255, 215, 64)),
            ("● NPC Amichevole", Color32::from_rgb(54, 223, 255)),
            ("● Ostile", Color32::from_rgb(243, 33, 69)),
            ("● Negozio / Servizi", Color32::from_rgb(163, 44, 255)),
        ]
        .iter()
        .enumerate()
        {
            painter.text(
                Pos2::new(leg.left() + 10.0 * scale, leg.top() + (14.0 + i as f32 * 19.0) * scale),
                Align2::LEFT_CENTER,
                *lbl,
                FontId::proportional((10.5 * scale).max(7.5)),
                *col,
            );
        }
    }
}

fn fitted_canvas(size: Vec2, design: [f32; 2]) -> (ViewportProfile, f32) {
    let scale = (size.x / design[0].max(320.0)).min(size.y / design[1].max(200.0));
    let logical = size / scale;
    let profile = ViewportProfile::new(logical.x.round() as u32, logical.y.round() as u32, 1.0);
    (profile, scale)
}

#[test]
fn fitted_canvas_preserves_design_and_reaches_viewport_edges() {
    for (w, h) in [(786, 752), (480, 270), (1280, 720), (1920, 1080), (2560, 1440),
                   (3440, 1440), (3840, 2160), (7680, 4320)] {
        let size = Vec2::new(w as f32, h as f32);
        let (p, scale) = fitted_canvas(size, [1920.0, 1080.0]);
        assert!(p.logical_width() >= 1920.0 && p.logical_height() >= 1080.0);
        assert!((p.logical_width() * scale - size.x).abs() <= scale * 0.51);
        assert!((p.logical_height() * scale - size.y).abs() <= scale * 0.51);
    }
}

// Smooth only the displacement due to nearby labels. Filtering absolute
// screen coordinates would make the HUD lag behind a turning camera.
#[derive(Default)]
struct PlateOffset {
    updated: f32,
    hold_until: f32,
    offset: f32,
    desired: f32,
    initialized: bool,
}

impl PlateOffset {
    fn update(&mut self, wanted: f32, now: f32, locked: bool) -> f32 {
        if locked || !self.initialized || wanted < 0.0 {
            self.offset = wanted;
            self.desired = wanted;
            self.initialized = true;
            self.hold_until = now;
        }
        if wanted >= self.desired || now >= self.hold_until {
            self.desired = wanted;
            self.hold_until = now + 0.18;
        }
        let dt = (now - self.updated).clamp(0.0, 0.05);
        self.offset += (self.desired - self.offset).clamp(-300.0 * dt, 300.0 * dt);
        self.updated = now;
        self.offset
    }
}

#[test]
fn label_collision_hysteresis_keeps_lock_on_its_anchor() {
    let mut s = PlateOffset::default();
    assert_eq!(s.update(0.0, 1.0, false), 0.0);
    let shifted = s.update(42.0, 1.016, false);
    assert!((0.0..6.0).contains(&shifted));
    assert!(s.update(0.0, 1.032, false) >= shifted);
    assert_eq!(s.update(0.0, 1.048, true), 0.0);
}

fn place_nameplate(
    head: Pos2, viewport: Rect, scale: f32, boss: bool, locked: bool, occupied: &mut Vec<Rect>,
) -> Option<Pos2> {
    let half_width = (if boss { 96.0 } else { 75.0 }) * scale;
    let above = (if locked { 42.0 } else { 26.0 }) * scale + 2.0;
    let below = 9.0 * scale;
    if viewport.width() < 2.0 * half_width || viewport.height() < above + below {
        return None;
    }
    let x = head.x.clamp(viewport.left() + half_width, viewport.right() - half_width);
    let mut y = head.y.clamp(viewport.top() + above, viewport.bottom() - below);
    for _ in 0..4 {
        let bounds = Rect::from_min_max(Pos2::new(x - half_width, y - above),
                                        Pos2::new(x + half_width, y + below));
        if bounds.top() < viewport.top() - 0.01 {
            break;
        }
        if !occupied.iter().any(|other| other.intersects(bounds)) {
            occupied.push(bounds);
            return Some(Pos2::new(x, y));
        }
        y -= above + below + 4.0;
    }
    None
}

#[test]
fn overlapping_nameplates_keep_lock_and_separate_bars() {
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(786.0, 752.0));
    let head = Pos2::new(300.0, 240.0);
    let mut occupied = Vec::new();
    assert_eq!(place_nameplate(head, viewport, 1.0, true, true, &mut occupied), Some(head));
    let second = place_nameplate(head, viewport, 1.0, false, false, &mut occupied).unwrap();
    assert!(second.y < head.y);
    assert!(!occupied[0].intersects(occupied[1]));
}
