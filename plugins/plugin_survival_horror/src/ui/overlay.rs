//! Live PIE Resident Evil Remake Inventory Overlay (Arrow-Key Navigation, Pop-Up Menu, Files & Map).

use super::icons::{
    draw_gothic_corner_ornaments, draw_metallic_roller_animated, draw_remake_ecg_monitor,
    draw_remake_item_icon, sk,
};
use super::textures;
use crate::{
    HealthStatus, RemakeFocusZone, RemakeInventory, RemakeInventoryAction, RemakeItemKind,
    RemakeNavKey, RemakeTab,
};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Vec2};
use glam::Vec3;
use std::path::Path;

#[derive(Clone, Copy)]
struct InvAnimState {
    open_t: f32,
    roller_phase: f32,
    roller_vel: f32,
    cursor_rect: Option<Rect>,
    last_slot: usize,
    sheen_phase: f32,
    last_seen_time: f64,
}

impl Default for InvAnimState {
    fn default() -> Self {
        Self {
            open_t: 0.0,
            roller_phase: 0.0,
            roller_vel: 8.0,
            cursor_rect: None,
            last_slot: 0,
            sheen_phase: 0.0,
            last_seen_time: -10.0,
        }
    }
}

fn draw_item_sprite_or_vector(
    painter: &egui::Painter,
    rect: Rect,
    kind: RemakeItemKind,
    tex_cache: &textures::RemakeInvTexCache,
    tint: Color32,
) {
    if let Some(key) = textures::item_texture_key(kind) {
        if let Some(tex) = tex_cache.items.get(key) {
            let side = rect.width().min(rect.height());
            let sq = Rect::from_center_size(rect.center(), Vec2::splat(side));
            painter.image(
                tex.id(),
                sq,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                tint,
            );
            return;
        }
    }
    draw_remake_item_icon(painter, rect, kind);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_remake_inventory_overlay(
    ui: &mut egui::Ui,
    vp_rect: Rect,
    content_dir: &Path,
    inv: &mut RemakeInventory,
    player_hp: f32,
    player_pos: Vec3,
    player_yaw: f32,
    zombie_positions: &[(Vec3, bool)],
    dt: f32,
) -> (RemakeInventoryAction, bool) {
    let mut action = RemakeInventoryAction::None;
    let mut play_sfx = false;
    inv.tick_typewriter(dt);
    ui.ctx().request_repaint();

    // Load project-local photorealistic NanoBanana textures (if present)
    let tex_cache = textures::get_or_load_textures(ui.ctx(), content_dir);

    // Per-inventory dynamic animation state (smooth open, spring cursor glide, spinning roller, sheen)
    let anim_id = egui::Id::new("re_remake_inv_anim_state_v1");
    let now_s = ui.input(|i| i.time);
    let mut anim: InvAnimState = ui.ctx().data(|d| d.get_temp(anim_id).unwrap_or_default());
    if now_s - anim.last_seen_time > 0.25 {
        // Freshly opened! Trigger smooth shutter-open & roller spin
        anim.open_t = 0.0;
        anim.roller_vel = 11.0;
        anim.cursor_rect = None;
    }
    anim.last_seen_time = now_s;
    let dt_c = dt.clamp(0.001, 0.05);
    anim.open_t = (anim.open_t + dt_c * 4.5).min(1.0);
    anim.sheen_phase = (anim.sheen_phase + dt_c * 0.65) % 1.0;
    anim.roller_phase += anim.roller_vel * dt_c;
    anim.roller_vel *= (-4.8 * dt_c).exp();

    // 0. Live Keyboard Arrow Navigation (`↑ ↓ ← →` + `Enter / Space` + `Backspace`)
    let nav_key = ui.input(|i| {
        if i.key_pressed(egui::Key::ArrowUp) {
            Some(RemakeNavKey::Up)
        } else if i.key_pressed(egui::Key::ArrowDown) {
            Some(RemakeNavKey::Down)
        } else if i.key_pressed(egui::Key::ArrowLeft) {
            Some(RemakeNavKey::Left)
        } else if i.key_pressed(egui::Key::ArrowRight) {
            Some(RemakeNavKey::Right)
        } else if i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space) {
            Some(RemakeNavKey::Confirm)
        } else if i.key_pressed(egui::Key::Backspace) {
            Some(RemakeNavKey::Cancel)
        } else {
            None
        }
    });
    if let Some(nk) = nav_key {
        let (k_act, sfx) = inv.handle_nav_key(nk, player_hp);
        if k_act != RemakeInventoryAction::None {
            action = k_act;
        }
        play_sfx |= sfx;
    }

    let status = inv.health_status(player_hp);
    let bpm_speed = match status {
        HealthStatus::Fine => 0.85,
        HealthStatus::Caution => 1.25,
        HealthStatus::Danger => 1.85,
        HealthStatus::Poison => 1.45,
    };
    inv.ecg_phase = (inv.ecg_phase + dt * bpm_speed) % 1000.0;

    let open_ease = 1.0 - (1.0 - anim.open_t).powi(3);
    let painter = ui.painter_at(vp_rect);
    // Deep gothic obsidian-crimson atmospheric backdrop dimming the 3D scene behind the inventory
    painter.rect_filled(
        vp_rect,
        0.0,
        Color32::from_rgba_unmultiplied(4, 3, 5, (232.0 * open_ease) as u8),
    );

    // Centered Gothic Relic / Mechanical REmake Case chassis with smooth scale-in on open
    let scale_in = 0.94 + 0.06 * open_ease;
    let w = (vp_rect.width() * 0.86).clamp(640.0, 920.0) * scale_in;
    let h = (vp_rect.height() * 0.88).clamp(440.0, 620.0) * scale_in;
    let frame_rect = Rect::from_center_size(vp_rect.center(), Vec2::new(w, h));

    // Drop shadow behind antique iron/bronze case
    painter.rect_filled(
        frame_rect.expand(6.0),
        6.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 155),
    );
    // Deep obsidian-velvet chassis
    painter.rect_filled(frame_rect, 4.0, Color32::from_rgb(10, 9, 11));
    // If photorealistic NanoBanana mechanical REmake frame PNG is present, composite it seamlessly!
    if let Some(ref frame_tex) = tex_cache.frame {
        painter.image(
            frame_tex.id(),
            frame_rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(238, 232, 224, (215.0 * open_ease) as u8),
        );
    } else {
        painter.rect_filled(
            Rect::from_min_size(
                frame_rect.min,
                Vec2::new(frame_rect.width(), frame_rect.height() * 0.35),
            ),
            4.0,
            Color32::from_rgba_unmultiplied(44, 16, 20, 28),
        );
    }
    // Outer tarnished antique bronze & blackened iron double bezel
    painter.rect_stroke(frame_rect, 4.0, sk(2.4, Color32::from_rgb(146, 118, 76)));
    painter.rect_stroke(
        frame_rect.shrink(3.5),
        3.0,
        sk(1.1, Color32::from_rgb(68, 42, 40)),
    );
    draw_gothic_corner_ornaments(
        &painter,
        frame_rect,
        22.0,
        Color32::from_rgb(174, 142, 92),
        Color32::from_rgb(142, 34, 40),
    );

    // ─── 1. TOP GOTHIC BRONZE & VELVET HEADER BAR (Esci | File | Mappa | Sigillo) ───
    let top_h = 54.0;
    let top_rect = Rect::from_min_size(
        frame_rect.min + Vec2::new(5.0, 5.0),
        Vec2::new(w - 10.0, top_h),
    );
    painter.rect_filled(
        Rect::from_min_size(top_rect.min, Vec2::new(top_rect.width(), 9.0)),
        0.0,
        Color32::from_rgb(54, 42, 34),
    );
    painter.rect_filled(
        Rect::from_min_size(
            top_rect.min + Vec2::new(0.0, 9.0),
            Vec2::new(top_rect.width(), top_h - 9.0),
        ),
        0.0,
        Color32::from_rgb(18, 14, 16),
    );
    painter.line_segment(
        [
            Pos2::new(top_rect.left(), top_rect.bottom()),
            Pos2::new(top_rect.right(), top_rect.bottom()),
        ],
        sk(1.6, Color32::from_rgb(126, 98, 64)),
    );

    let btn_y = top_rect.center().y;
    let cx = top_rect.left() + (w * 0.44);
    let top_buttons = [
        ("Esci", 0usize, cx - 135.0, None),
        ("File", 1usize, cx + 5.0, Some(RemakeTab::Files)),
        ("Mappa", 2usize, cx + 145.0, Some(RemakeTab::Map)),
    ];
    for (label, b_idx, bx, tab_opt) in top_buttons {
        let active = tab_opt.map(|t| inv.active_tab == t).unwrap_or(false);
        let focused = inv.focus_zone == RemakeFocusZone::TopBar(b_idx);
        let hit_rect = Rect::from_center_size(Pos2::new(bx + 24.0, btn_y), Vec2::new(112.0, 38.0));
        let resp = ui.interact(
            hit_rect,
            ui.id().with(("remake_top", label)),
            Sense::click(),
        );
        let circle_c = Pos2::new(bx - 12.0, btn_y);
        let ring_col = if focused || active {
            Color32::from_rgb(232, 218, 152)
        } else if resp.hovered() {
            Color32::from_rgb(200, 206, 212)
        } else {
            Color32::from_rgb(138, 142, 148)
        };
        painter.circle_filled(
            circle_c,
            18.0,
            if focused {
                Color32::from_rgb(44, 46, 52)
            } else {
                Color32::from_rgb(28, 30, 34)
            },
        );
        painter.circle_stroke(
            circle_c,
            18.0,
            sk(if focused { 2.8 } else { 2.2 }, ring_col),
        );
        painter.circle_stroke(circle_c, 13.5, sk(1.0, Color32::from_rgb(84, 88, 94)));
        let glyph = match b_idx {
            0 => "↩",
            1 => "▤",
            _ => "N",
        };
        painter.text(
            circle_c,
            Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(14.0),
            ring_col,
        );
        painter.text(
            Pos2::new(bx + 14.0, btn_y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(15.0),
            if focused || active || resp.hovered() {
                Color32::from_rgb(242, 236, 210)
            } else {
                Color32::from_rgb(156, 160, 166)
            },
        );
        if resp.clicked() {
            play_sfx = true;
            inv.focus_zone = RemakeFocusZone::TopBar(b_idx);
            match tab_opt {
                None => action = RemakeInventoryAction::CloseInventory,
                Some(t) => {
                    inv.active_tab = if inv.active_tab == t {
                        RemakeTab::Inventory
                    } else {
                        t
                    };
                    inv.focus_zone = match inv.active_tab {
                        RemakeTab::Files => RemakeFocusZone::Files,
                        RemakeTab::Map => RemakeFocusZone::Map,
                        RemakeTab::Inventory => RemakeFocusZone::Grid,
                    };
                    inv.combine_source = None;
                    inv.examining_slot = None;
                    inv.refresh_focus_caption();
                }
            }
        }
    }

    // Top-Right recessed gothic crest plaque
    let corner_box = Rect::from_min_size(
        Pos2::new(top_rect.right() - 114.0, top_rect.top() + 5.0),
        Vec2::new(104.0, 44.0),
    );
    painter.rect_filled(corner_box, 2.0, Color32::from_rgb(14, 10, 12));
    painter.rect_stroke(corner_box, 2.0, sk(1.3, Color32::from_rgb(124, 96, 62)));
    painter.text(
        corner_box.center(),
        Align2::CENTER_CENTER,
        "INVENTARIO",
        FontId::proportional(11.0),
        Color32::from_rgb(198, 174, 134),
    );

    // ─── LAYOUT SPLIT: LEFT PANE (~64%) + RIGHT COLUMN (~36%) ───
    let body_top = top_rect.bottom() + 6.0;
    let body_bottom = frame_rect.bottom() - 8.0;
    let body_h = body_bottom - body_top;
    let right_col_w = (w * 0.34).clamp(220.0, 300.0);
    let left_w = w - right_col_w - 22.0;
    let left_x = frame_rect.left() + 10.0;
    let right_x = left_x + left_w + 8.0;

    let upper_h = body_h * 0.65;
    let roller_h = 22.0;
    let lower_y = body_top + upper_h + roller_h;
    let lower_h = (body_bottom - lower_y).max(76.0);

    // ─── 2. LEFT UPPER PANE (ECG Monitor + Defensive Items + Center Action / Files / Map) ───
    let left_upper = Rect::from_min_size(Pos2::new(left_x, body_top), Vec2::new(left_w, upper_h));
    painter.rect_filled(left_upper, 2.0, Color32::from_rgb(11, 9, 12));
    painter.rect_stroke(left_upper, 2.0, sk(1.5, Color32::from_rgb(108, 86, 58)));

    // 2A. Animated ECG Seismograph Monitor (Top-Left)
    let ecg_rect = Rect::from_min_size(
        left_upper.min + Vec2::new(10.0, 8.0),
        Vec2::new(208.0, 112.0),
    );
    draw_remake_ecg_monitor(&painter, ecg_rect, status, inv.ecg_phase);

    // 2B. Defensive Items Box (Center-Top)
    let def_x = ecg_rect.right() + 18.0;
    let def_w = (left_upper.right() - def_x - 14.0).max(140.0);
    let def_rect = Rect::from_min_size(
        Pos2::new(def_x, left_upper.top() + 10.0),
        Vec2::new(def_w, 108.0),
    );
    draw_defensive_items_panel(ui, &painter, def_rect, inv);

    // 2C. Center Interactive Area (below ECG & Defensive Items)
    let center_rect = Rect::from_min_size(
        Pos2::new(left_upper.left() + 12.0, ecg_rect.bottom() + 10.0),
        Vec2::new(
            left_upper.width() - 24.0,
            (left_upper.bottom() - ecg_rect.bottom() - 18.0).max(90.0),
        ),
    );
    match inv.active_tab {
        RemakeTab::Inventory => {
            if let Some(ex_idx) = inv.examining_slot {
                draw_examine_panel(ui, &painter, center_rect, inv, ex_idx);
            } else {
                let cmd_act =
                    draw_inventory_command_panel(ui, &painter, center_rect, inv, player_hp);
                if cmd_act != RemakeInventoryAction::None {
                    action = cmd_act;
                }
            }
        }
        RemakeTab::Files => {
            draw_files_panel(ui, &painter, center_rect, inv);
        }
        RemakeTab::Map => {
            draw_mansion_map_panel(
                &painter,
                center_rect,
                player_pos,
                player_yaw,
                zombie_positions,
            );
        }
    }

    // ─── 3. ICONIC ANIMATED HORIZONTAL BRUSHED-STEEL MECHANICAL ROLLER BAR ───
    let roller_rect = Rect::from_min_size(
        Pos2::new(left_x, left_upper.bottom() + 4.0),
        Vec2::new(left_w, roller_h - 4.0),
    );
    draw_metallic_roller_animated(&painter, roller_rect, anim.roller_phase);

    // ─── 4. BOTTOM-LEFT GOTHIC PARCHMENT & IRON DESCRIPTION PLAQUE ───
    let desc_rect = Rect::from_min_size(Pos2::new(left_x, lower_y), Vec2::new(left_w, lower_h));
    painter.rect_filled(desc_rect, 2.0, Color32::from_rgb(12, 10, 12));
    painter.rect_stroke(desc_rect, 2.0, sk(1.4, Color32::from_rgb(118, 92, 60)));
    painter.line_segment(
        [
            Pos2::new(desc_rect.left() + 14.0, desc_rect.top() + 45.0),
            Pos2::new(desc_rect.right() - 14.0, desc_rect.top() + 45.0),
        ],
        sk(0.9, Color32::from_rgba_unmultiplied(154, 124, 80, 115)),
    );
    let tw_line = inv.visible_typewriter_text();
    let sub_desc = if let Some(item) = inv.selected_item() {
        if item.examined {
            item.kind.examine_secret()
        } else {
            item.kind.description()
        }
    } else {
        "Usa le freccette (↑ ↓ ← →) + Invio oppure clicca sugli oggetti."
    };
    painter.text(
        desc_rect.min + Vec2::new(18.0, 14.0),
        Align2::LEFT_TOP,
        if tw_line.is_empty() {
            "—"
        } else {
            tw_line.as_str()
        },
        FontId::proportional(19.0),
        Color32::from_rgb(238, 224, 198),
    );
    painter.text(
        desc_rect.min + Vec2::new(18.0, 52.0),
        Align2::LEFT_TOP,
        sub_desc,
        FontId::proportional(12.5),
        Color32::from_rgb(184, 174, 162),
    );
    painter.text(
        Pos2::new(desc_rect.right() - 12.0, desc_rect.bottom() - 8.0),
        Align2::RIGHT_BOTTOM,
        "[↑↓←→] Muovi  ·  [Invio] Conferma  ·  [TAB / Esc] Chiudi",
        FontId::monospace(10.0),
        Color32::from_rgb(138, 122, 102),
    );

    // ─── 5. RIGHT COLUMN — GOTHIC VELVET & BRONZE 2×4 INVENTORY GRID (8 SLOTS) ───
    let grid_h = upper_h + roller_h - 6.0;
    let grid_rect =
        Rect::from_min_size(Pos2::new(right_x, body_top), Vec2::new(right_col_w, grid_h));
    painter.rect_filled(grid_rect, 2.0, Color32::from_rgb(14, 11, 13));
    painter.rect_stroke(grid_rect, 2.0, sk(1.5, Color32::from_rgb(112, 88, 58)));

    let gap = 5.0;
    let cell_w = (grid_rect.width() - gap * 3.0) * 0.5;
    let cell_h = (grid_rect.height() - gap * 5.0) * 0.25;
    for i in 0..8 {
        let col = i % 2;
        let row = i / 2;
        let cell = Rect::from_min_size(
            Pos2::new(
                grid_rect.left() + gap + col as f32 * (cell_w + gap),
                grid_rect.top() + gap + row as f32 * (cell_h + gap),
            ),
            Vec2::new(cell_w, cell_h),
        );
        let resp = ui.interact(cell, ui.id().with(("remake_slot", i)), Sense::click());
        let is_selected = inv.selected_slot == i;
        let is_combine_src = inv.combine_source == Some(i);
        let is_valid_combine_target = inv
            .combine_source
            .and_then(|src| {
                if src == i {
                    return None;
                }
                let a = inv.slots[src].as_ref()?;
                let b = inv.slots[i].as_ref()?;
                RemakeInventory::can_combine(a.kind, b.kind).then_some(true)
            })
            .unwrap_or(false);

        let bg = if is_combine_src {
            Color32::from_rgb(38, 44, 26)
        } else if is_valid_combine_target {
            Color32::from_rgb(26, 48, 30)
        } else if is_selected {
            Color32::from_rgb(30, 18, 20)
        } else if resp.hovered() {
            Color32::from_rgb(24, 18, 20)
        } else {
            Color32::from_rgb(15, 12, 14)
        };
        painter.rect_filled(cell, 1.5, bg);

        let border = if is_valid_combine_target {
            sk(2.2, Color32::from_rgb(92, 226, 130))
        } else {
            sk(1.0, Color32::from_rgb(56, 48, 42))
        };
        painter.rect_stroke(cell, 1.5, border);

        if is_selected {
            let cur = anim.cursor_rect.unwrap_or(cell);
            let k = 1.0 - (-18.0 * dt_c).exp();
            let lerped = Rect::from_min_max(cur.min.lerp(cell.min, k), cur.max.lerp(cell.max, k));
            anim.cursor_rect = Some(lerped);
        }

        if let Some(item) = &inv.slots[i] {
            let breathe = if is_selected {
                1.0 + 0.055 * (now_s as f32 * 3.4).sin()
            } else if resp.hovered() {
                1.04
            } else {
                1.0
            };
            let base_inner = cell.shrink(6.0);
            let icon_r = Rect::from_center_size(base_inner.center(), base_inner.size() * breathe);
            draw_item_sprite_or_vector(&painter, icon_r, item.kind, &tex_cache, Color32::WHITE);

            // Subtle sweeping diagonal metallic sheen across the selected item slot
            if is_selected {
                let sx = cell.left() + anim.sheen_phase * (cell.width() + 28.0) - 14.0;
                painter.line_segment(
                    [
                        Pos2::new(sx, cell.top() + 3.0),
                        Pos2::new(sx - 18.0, cell.bottom() - 3.0),
                    ],
                    sk(6.0, Color32::from_rgba_unmultiplied(255, 244, 214, 18)),
                );
            }
            if item.kind.shows_quantity() {
                painter.text(
                    Pos2::new(cell.left() + 7.0, cell.bottom() - 5.0),
                    Align2::LEFT_BOTTOM,
                    format!("{}", item.quantity),
                    FontId::monospace(14.0),
                    Color32::from_rgb(206, 200, 168),
                );
            }
            if inv.equipped_weapon_slot == Some(i) {
                painter.text(
                    Pos2::new(cell.right() - 5.0, cell.top() + 4.0),
                    Align2::RIGHT_TOP,
                    "E",
                    FontId::monospace(11.0),
                    Color32::from_rgb(218, 92, 92),
                );
            } else if inv.equipped_defensive_slot == Some(i) {
                painter.text(
                    Pos2::new(cell.right() - 5.0, cell.top() + 4.0),
                    Align2::RIGHT_TOP,
                    "D",
                    FontId::monospace(11.0),
                    Color32::from_rgb(112, 188, 224),
                );
            }
        }

        if resp.clicked() {
            play_sfx = true;
            anim.roller_vel = 10.5;
            if let Some(src) = inv.combine_source {
                let comb_act = inv.combine_slots(src, i);
                let msg = inv.status_message.clone();
                inv.set_typewriter(msg);
                inv.focus_zone = RemakeFocusZone::Grid;
                if comb_act != RemakeInventoryAction::None {
                    action = comb_act;
                }
            } else {
                inv.selected_slot = i;
                inv.examining_slot = None;
                inv.active_tab = RemakeTab::Inventory;
                if inv.slots[i].is_some() {
                    inv.focus_zone = RemakeFocusZone::CommandMenu(0);
                } else {
                    inv.focus_zone = RemakeFocusZone::Grid;
                }
                inv.refresh_focus_caption();
            }
        }
    }

    // Draw smooth spring-gliding Resident Evil Remake golden L-bracket selection cursor on top of the 2x4 grid!
    if let Some(cr) = anim.cursor_rect {
        let pulse = 0.85 + 0.15 * (now_s as f32 * 5.2).sin();
        let gold = Color32::from_rgba_unmultiplied(238, 214, 152, (245.0 * pulse) as u8);
        let arm = 12.0_f32;
        for (pt, dx, dy) in [
            (cr.left_top(), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)),
            (cr.right_top(), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0)),
            (cr.left_bottom(), Vec2::new(1.0, 0.0), Vec2::new(0.0, -1.0)),
            (
                cr.right_bottom(),
                Vec2::new(-1.0, 0.0),
                Vec2::new(0.0, -1.0),
            ),
        ] {
            painter.line_segment([pt, pt + dx * arm], sk(2.6, gold));
            painter.line_segment([pt, pt + dy * arm], sk(2.6, gold));
        }
        painter.rect_stroke(
            cr,
            1.5,
            sk(1.0, Color32::from_rgba_unmultiplied(216, 188, 128, 115)),
        );
    }

    // Trigger roller spin whenever selected slot changed via keyboard arrows!
    if anim.last_slot != inv.selected_slot {
        anim.last_slot = inv.selected_slot;
        anim.roller_vel = 8.5;
    }
    ui.ctx().data_mut(|d| d.insert_temp(anim_id, anim));

    // ─── 6. BOTTOM-RIGHT EQUIPPED WEAPON BOX (`Arma`) ───
    let weap_rect =
        Rect::from_min_size(Pos2::new(right_x, lower_y), Vec2::new(right_col_w, lower_h));
    painter.rect_filled(weap_rect, 2.0, Color32::from_rgb(10, 11, 13));
    painter.rect_stroke(weap_rect, 2.0, sk(1.4, Color32::from_rgb(92, 96, 102)));
    let weap_hdr = Rect::from_min_size(
        weap_rect.min + Vec2::new(10.0, 6.0),
        Vec2::new(weap_rect.width() - 20.0, 22.0),
    );
    painter.rect_stroke(weap_hdr, 1.0, sk(1.0, Color32::from_rgb(112, 116, 122)));
    painter.text(
        weap_hdr.center(),
        Align2::CENTER_CENTER,
        "Arma",
        FontId::proportional(13.0),
        Color32::from_rgb(214, 216, 218),
    );
    let weap_art = Rect::from_min_max(
        Pos2::new(weap_rect.left() + 18.0, weap_hdr.bottom() + 4.0),
        Pos2::new(weap_rect.right() - 18.0, weap_rect.bottom() - 8.0),
    );
    if let Some(w_item) = inv.equipped_weapon() {
        draw_remake_item_icon(&painter, weap_art, w_item.kind);
        let ammo_txt = if w_item.kind == RemakeItemKind::Handgun {
            format!("{}", w_item.quantity)
        } else {
            "∞".into()
        };
        painter.text(
            Pos2::new(weap_rect.left() + 16.0, weap_rect.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            ammo_txt,
            FontId::monospace(16.0),
            Color32::from_rgb(206, 200, 168),
        );
    } else {
        painter.text(
            weap_art.center(),
            Align2::CENTER_CENTER,
            "Disarmato",
            FontId::proportional(13.0),
            Color32::from_rgb(100, 106, 114),
        );
    }

    (action, play_sfx)
}

fn draw_defensive_items_panel(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    inv: &mut RemakeInventory,
) {
    let focused = inv.focus_zone == RemakeFocusZone::DefensiveItems;
    let hdr = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 24.0));
    let hdr_resp = ui.interact(rect, ui.id().with("remake_def_hdr"), Sense::click());
    painter.rect_stroke(
        hdr,
        1.0,
        sk(
            if focused { 2.0 } else { 1.0 },
            if focused {
                Color32::from_rgb(228, 214, 152)
            } else {
                Color32::from_rgb(138, 142, 148)
            },
        ),
    );
    painter.text(
        hdr.center(),
        Align2::CENTER_CENTER,
        "Oggetti tattici",
        FontId::proportional(14.0),
        if focused {
            Color32::from_rgb(242, 234, 196)
        } else {
            Color32::from_rgb(214, 216, 218)
        },
    );

    let slot_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 74.0, hdr.bottom() + 8.0),
        Vec2::new(72.0, 62.0),
    );
    painter.rect_filled(slot_rect, 1.5, Color32::from_rgb(6, 7, 9));
    painter.rect_stroke(
        slot_rect,
        1.5,
        sk(
            if focused { 2.0 } else { 1.2 },
            if focused {
                Color32::from_rgb(228, 214, 152)
            } else {
                Color32::from_rgb(122, 126, 132)
            },
        ),
    );

    if let Some(def) = inv.equipped_defensive() {
        draw_remake_item_icon(painter, slot_rect.shrink(6.0), def.kind);
        painter.text(
            Pos2::new(slot_rect.left() + 5.0, slot_rect.bottom() - 3.0),
            Align2::LEFT_BOTTOM,
            format!("{}", def.quantity),
            FontId::monospace(12.0),
            Color32::from_rgb(206, 200, 168),
        );
    }

    // "Equipaggiato" label + thin crimson underline (matching HD Remaster video!)
    let eq_y = hdr.bottom() + 44.0;
    painter.line_segment(
        [
            Pos2::new(rect.left() + 4.0, eq_y - 10.0),
            Pos2::new(slot_rect.left() - 6.0, eq_y - 10.0),
        ],
        sk(1.2, Color32::from_rgb(142, 48, 52)),
    );
    painter.text(
        Pos2::new(slot_rect.left() - 10.0, eq_y),
        Align2::RIGHT_CENTER,
        if inv.equipped_defensive().is_some() {
            "Equipaggiato"
        } else {
            "Nessuno"
        },
        FontId::proportional(13.0),
        Color32::from_rgb(168, 172, 176),
    );
    if hdr_resp.clicked() {
        inv.focus_zone = RemakeFocusZone::DefensiveItems;
        inv.defensive_drawer_open = !inv.defensive_drawer_open;
        inv.refresh_focus_caption();
    }

    // Auto / Manual Defense Toggle
    let auto_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 4.0, eq_y + 14.0),
        Vec2::new(104.0, 22.0),
    );
    let auto_resp = ui.interact(auto_rect, ui.id().with("remake_auto_def"), Sense::click());
    painter.rect_filled(
        auto_rect,
        2.0,
        if auto_resp.hovered() {
            Color32::from_rgb(38, 42, 48)
        } else {
            Color32::from_rgb(22, 24, 28)
        },
    );
    painter.rect_stroke(auto_rect, 2.0, sk(1.0, Color32::from_rgb(86, 92, 98)));
    painter.text(
        auto_rect.center(),
        Align2::CENTER_CENTER,
        if inv.auto_defense {
            "Difesa: AUTO"
        } else {
            "Difesa: MAN"
        },
        FontId::monospace(10.0),
        if inv.auto_defense {
            Color32::from_rgb(122, 214, 146)
        } else {
            Color32::from_rgb(184, 188, 194)
        },
    );
    if auto_resp.clicked() {
        inv.auto_defense = !inv.auto_defense;
        inv.set_typewriter(if inv.auto_defense {
            "Difesa automatica: ATTIVA."
        } else {
            "Difesa automatica: MANUALE."
        });
    }
}

fn draw_inventory_command_panel(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    inv: &mut RemakeInventory,
    player_hp: f32,
) -> RemakeInventoryAction {
    let mut action = RemakeInventoryAction::None;

    // 1. Defensive Items vertical drawer (matching 00:16–00:17 of HD Remaster video!)
    if inv.defensive_drawer_open {
        let drawer = Rect::from_min_size(
            Pos2::new(rect.right() - 180.0, rect.top() + 2.0),
            Vec2::new(172.0, 120.0),
        );
        painter.rect_filled(drawer, 2.0, Color32::from_rgb(14, 15, 18));
        painter.rect_stroke(drawer, 2.0, sk(1.6, Color32::from_rgb(196, 186, 142)));
        painter.text(
            Pos2::new(drawer.center().x, drawer.top() + 12.0),
            Align2::CENTER_CENTER,
            "▲",
            FontId::proportional(11.0),
            Color32::from_rgb(188, 184, 160),
        );
        let mid_r = Rect::from_center_size(drawer.center(), Vec2::new(146.0, 56.0));
        painter.rect_filled(mid_r, 1.5, Color32::from_rgb(24, 26, 30));
        painter.rect_stroke(mid_r, 1.5, sk(1.2, Color32::from_rgb(120, 124, 132)));
        if let Some(def) = inv.equipped_defensive() {
            draw_remake_item_icon(painter, mid_r.shrink(8.0), def.kind);
            painter.text(
                Pos2::new(mid_r.right() - 8.0, mid_r.bottom() - 4.0),
                Align2::RIGHT_BOTTOM,
                format!("x{}", def.quantity),
                FontId::monospace(12.0),
                Color32::from_rgb(220, 212, 174),
            );
        } else {
            painter.text(
                mid_r.center(),
                Align2::CENTER_CENTER,
                "Nessuno",
                FontId::proportional(13.0),
                Color32::from_rgb(156, 160, 168),
            );
        }
        painter.text(
            Pos2::new(drawer.center().x, drawer.bottom() - 12.0),
            Align2::CENTER_CENTER,
            "▼",
            FontId::proportional(11.0),
            Color32::from_rgb(188, 184, 160),
        );
        let resp = ui.interact(mid_r, ui.id().with("remake_def_cycle"), Sense::click());
        if resp.clicked() {
            inv.cycle_defensive_item(1);
            inv.refresh_focus_caption();
        }
        return action;
    }

    // 2. Pop-Up 3-Command Action Menu (matching 00:06–00:09 of HD Remaster video!)
    let RemakeFocusZone::CommandMenu(focused_cmd) = inv.focus_zone else {
        if let Some(src) = inv.combine_source {
            let banner =
                Rect::from_center_size(rect.center(), Vec2::new(rect.width() * 0.72, 38.0));
            painter.rect_filled(banner, 2.0, Color32::from_rgb(20, 38, 26));
            painter.rect_stroke(banner, 2.0, sk(1.4, Color32::from_rgb(96, 218, 128)));
            painter.text(
                banner.center(),
                Align2::CENTER_CENTER,
                format!(
                    "COMBINA SLOT {} — Scegli bersaglio con ↑↓←→ + Invio",
                    src + 1
                ),
                FontId::proportional(13.0),
                Color32::from_rgb(214, 242, 220),
            );
        }
        return action;
    };

    let Some(item) = inv.selected_item().cloned() else {
        return action;
    };

    let use_label = if inv.equipped_weapon_slot == Some(inv.selected_slot) {
        "Riponi"
    } else if item.kind.is_weapon() || item.kind.is_defensive() {
        "Equipaggia"
    } else {
        "Usa"
    };
    let cmds = [
        (use_label, 0usize),
        ("Esamina", 1usize),
        ("Combina", 2usize),
    ];
    let menu_w = 178.0;
    let btn_h = 34.0;
    let menu_x = rect.right() - menu_w - 4.0;
    let menu_y = rect.top() + 4.0;

    let menu_frame = Rect::from_min_size(
        Pos2::new(menu_x - 4.0, menu_y - 4.0),
        Vec2::new(menu_w + 8.0, btn_h * 3.0 + 18.0),
    );
    painter.rect_filled(
        menu_frame,
        2.0,
        Color32::from_rgba_unmultiplied(10, 11, 14, 245),
    );
    painter.rect_stroke(menu_frame, 2.0, sk(1.4, Color32::from_rgb(122, 126, 134)));

    for (idx, (lbl, code)) in cmds.iter().enumerate() {
        let br = Rect::from_min_size(
            Pos2::new(menu_x, menu_y + idx as f32 * (btn_h + 5.0)),
            Vec2::new(menu_w, btn_h),
        );
        let resp = ui.interact(br, ui.id().with(("remake_cmd", idx)), Sense::click());
        let is_focused = focused_cmd == idx || resp.hovered();
        let bg = if is_focused {
            Color32::from_rgb(46, 50, 58)
        } else {
            Color32::from_rgb(18, 20, 24)
        };
        painter.rect_filled(br, 1.5, bg);
        painter.rect_stroke(
            br,
            1.5,
            sk(
                if is_focused { 1.8 } else { 1.0 },
                if is_focused {
                    Color32::from_rgb(228, 214, 152)
                } else {
                    Color32::from_rgb(76, 80, 88)
                },
            ),
        );
        painter.text(
            br.center(),
            Align2::CENTER_CENTER,
            *lbl,
            FontId::proportional(15.0),
            if is_focused {
                Color32::from_rgb(246, 242, 224)
            } else {
                Color32::from_rgb(198, 200, 204)
            },
        );
        if resp.hovered() && inv.focus_zone != RemakeFocusZone::CommandMenu(idx) {
            inv.focus_zone = RemakeFocusZone::CommandMenu(idx);
            inv.refresh_focus_caption();
        }
        if resp.clicked() {
            match *code {
                0 => {
                    action = inv.use_or_equip(inv.selected_slot, player_hp);
                    inv.focus_zone = RemakeFocusZone::Grid;
                }
                1 => {
                    inv.check_examine(inv.selected_slot);
                    inv.focus_zone = RemakeFocusZone::Examine;
                    inv.refresh_focus_caption();
                }
                _ => {
                    inv.combine_source = Some(inv.selected_slot);
                    inv.focus_zone = RemakeFocusZone::Grid;
                    inv.refresh_focus_caption();
                }
            }
        }
    }
    action
}

fn draw_examine_panel(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    inv: &mut RemakeInventory,
    slot_idx: usize,
) {
    painter.rect_filled(rect, 2.0, Color32::from_rgb(12, 14, 18));
    painter.rect_stroke(rect, 2.0, sk(1.2, Color32::from_rgb(168, 158, 120)));

    let resp = ui.interact(rect, ui.id().with("remake_examine_drag"), Sense::drag());
    if resp.dragged() {
        inv.examine_yaw += resp.drag_delta().x * 0.02;
    }

    if let Some(item) = inv.slots[slot_idx].as_ref() {
        // Subtle 3D turntable perspective squeeze based on `examine_yaw`
        let scale_x = inv.examine_yaw.cos().abs().max(0.28);
        let art_w = (rect.width() * 0.52) * scale_x;
        let art_rect = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.center().y - 6.0),
            Vec2::new(art_w, rect.height() * 0.65),
        );
        draw_remake_item_icon(painter, art_rect, item.kind);
        painter.text(
            Pos2::new(rect.left() + 10.0, rect.top() + 8.0),
            Align2::LEFT_TOP,
            format!("CHECK — {}  (Drag to rotate)", item.kind.display_name()),
            FontId::monospace(11.0),
            Color32::from_rgb(218, 206, 158),
        );
    }

    let back_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 78.0, rect.top() + 6.0),
        Vec2::new(72.0, 22.0),
    );
    let back_resp = ui.interact(
        back_rect,
        ui.id().with("remake_examine_back"),
        Sense::click(),
    );
    painter.rect_filled(back_rect, 2.0, Color32::from_rgb(32, 34, 40));
    painter.rect_stroke(back_rect, 2.0, sk(1.0, Color32::from_rgb(138, 142, 148)));
    painter.text(
        back_rect.center(),
        Align2::CENTER_CENTER,
        "Back",
        FontId::proportional(12.0),
        Color32::WHITE,
    );
    if back_resp.clicked() {
        inv.examining_slot = None;
    }
}

fn draw_files_panel(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    rect: Rect,
    inv: &mut RemakeInventory,
) {
    painter.rect_filled(rect, 2.0, Color32::from_rgb(14, 15, 18));
    painter.rect_stroke(rect, 2.0, sk(1.2, Color32::from_rgb(112, 116, 124)));

    let list_w = rect.width() * 0.36;
    for (idx, file) in inv.files.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(rect.left() + 6.0, rect.top() + 8.0 + idx as f32 * 30.0),
            Vec2::new(list_w - 10.0, 26.0),
        );
        let resp = ui.interact(r, ui.id().with(("remake_file", idx)), Sense::click());
        let sel = inv.selected_file == idx;
        painter.rect_filled(
            r,
            2.0,
            if sel {
                Color32::from_rgb(46, 44, 34)
            } else {
                Color32::from_rgb(22, 24, 28)
            },
        );
        painter.rect_stroke(
            r,
            2.0,
            sk(
                1.0,
                if sel {
                    Color32::from_rgb(218, 206, 158)
                } else {
                    Color32::from_rgb(60, 64, 70)
                },
            ),
        );
        painter.text(
            Pos2::new(r.left() + 8.0, r.center().y),
            Align2::LEFT_CENTER,
            &file.title,
            FontId::proportional(11.5),
            Color32::from_rgb(226, 224, 214),
        );
        if resp.clicked() {
            inv.selected_file = idx;
            inv.selected_file_page = 0;
        }
    }

    let page_rect = Rect::from_min_max(
        Pos2::new(rect.left() + list_w + 4.0, rect.top() + 6.0),
        Pos2::new(rect.right() - 6.0, rect.bottom() - 6.0),
    );
    painter.rect_filled(page_rect, 2.0, Color32::from_rgb(22, 21, 19));
    if let Some(file) = inv.files.get(inv.selected_file) {
        let p_idx = inv
            .selected_file_page
            .min(file.pages.len().saturating_sub(1));
        painter.text(
            page_rect.min + Vec2::new(10.0, 8.0),
            Align2::LEFT_TOP,
            format!("{}  ({}/{})", file.title, p_idx + 1, file.pages.len()),
            FontId::proportional(13.0),
            Color32::from_rgb(218, 206, 158),
        );
        if let Some(txt) = file.pages.get(p_idx) {
            painter.text(
                page_rect.min + Vec2::new(10.0, 30.0),
                Align2::LEFT_TOP,
                txt,
                FontId::proportional(11.5),
                Color32::from_rgb(206, 204, 196),
            );
        }
        if file.pages.len() > 1 {
            let next_r = Rect::from_min_size(
                Pos2::new(page_rect.right() - 68.0, page_rect.bottom() - 24.0),
                Vec2::new(62.0, 20.0),
            );
            let next_resp = ui.interact(next_r, ui.id().with("remake_file_next"), Sense::click());
            painter.rect_filled(next_r, 2.0, Color32::from_rgb(38, 40, 44));
            painter.text(
                next_r.center(),
                Align2::CENTER_CENTER,
                "Next ▶",
                FontId::proportional(11.0),
                Color32::WHITE,
            );
            if next_resp.clicked() {
                inv.selected_file_page = (p_idx + 1) % file.pages.len();
            }
        }
    }
}

fn draw_mansion_map_panel(
    painter: &egui::Painter,
    rect: Rect,
    player_pos: Vec3,
    player_yaw: f32,
    zombie_positions: &[(Vec3, bool)],
) {
    painter.rect_filled(rect, 2.0, Color32::from_rgb(10, 16, 22));
    painter.rect_stroke(rect, 2.0, sk(1.2, Color32::from_rgb(84, 118, 138)));

    painter.text(
        rect.min + Vec2::new(10.0, 6.0),
        Align2::LEFT_TOP,
        "SPENCER MANSION — 1F MAIN HALLWAY",
        FontId::monospace(11.0),
        Color32::from_rgb(148, 192, 212),
    );

    // Map world bounds X: [-6..6], Z: [-8..6] -> screen space
    let map_box = rect.shrink2(Vec2::new(28.0, 24.0));
    let world_to_map = |wx: f32, wz: f32| -> Pos2 {
        let u = ((wx + 6.0) / 12.0).clamp(0.0, 1.0);
        let v = ((wz + 8.0) / 14.0).clamp(0.0, 1.0);
        Pos2::new(
            map_box.left() + u * map_box.width(),
            map_box.top() + v * map_box.height(),
        )
    };

    // Mansion Hallway floorplan outline
    let hall = Rect::from_min_max(world_to_map(-5.2, -6.8), world_to_map(5.2, 5.2));
    painter.rect_filled(hall, 1.0, Color32::from_rgb(20, 34, 46));
    painter.rect_stroke(hall, 1.0, sk(1.8, Color32::from_rgb(112, 174, 206)));

    // Locked Door (red) & Save Typewriter (green)
    let door_p = world_to_map(0.0, -6.6);
    painter.rect_filled(
        Rect::from_center_size(door_p, Vec2::new(28.0, 5.0)),
        1.0,
        Color32::from_rgb(218, 66, 66),
    );
    let tw_p = world_to_map(-3.4, -1.2);
    painter.circle_filled(tw_p, 4.5, Color32::from_rgb(86, 212, 132));
    painter.text(
        tw_p + Vec2::new(7.0, 0.0),
        Align2::LEFT_CENTER,
        "Save",
        FontId::monospace(9.5),
        Color32::from_rgb(122, 224, 156),
    );

    // Zombies (crimson blips when alive, gray cross when eliminated)
    for &(zpos, alive) in zombie_positions {
        let zp = world_to_map(zpos.x, zpos.z);
        if alive {
            painter.circle_filled(zp, 4.5, Color32::from_rgb(228, 62, 68));
        } else {
            painter.circle_stroke(zp, 4.0, sk(1.2, Color32::from_rgb(108, 114, 120)));
        }
    }

    // Live Player Arrow
    let pp = world_to_map(player_pos.x, player_pos.z);
    let fwd = Vec2::new(player_yaw.sin(), player_yaw.cos()) * 11.0;
    painter.circle_filled(pp, 5.0, Color32::from_rgb(232, 220, 124));
    painter.line_segment([pp, pp + fwd], sk(2.2, Color32::from_rgb(232, 220, 124)));
}
