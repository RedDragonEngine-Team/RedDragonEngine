//! DragonVault — Universal Content Library Window (`app/panels/dragonvault_panel.rs`).
//!
//! Styled to match RedDragonEngine's UE5 Project Browser (`project_browser.rs`):
//! - Top Header Bar: DragonVault branding, live search with clear button, provider filter pills,
//!   Grid/List toggle, sort selector, and Refresh button.
//! - Left UE5 Category Sidebar: `All Content`, `Favorites`, `Recenti`, dynamic categories with
//!   icons & count pills, plus `VAULT INFO` summary.
//! - Center Responsive Multi-Column Visual Card Grid (and sleek Thumbnail List View): custom
//!   procedural 16:9 preview artwork per asset category/type, hover/selection glow, quick favorite
//!   star, and double-click to spawn directly into the active 3D scene.
//! - Right HD Asset Inspector: large 16:9 preview banner, tag pills, metadata card, live Engine
//!   Compatibility & Selective Packaging closure, and pinned primary CTA buttons (`Aggiungi alla Scena`,
//!   `Crea Variante`, `Preferito`, `Copia ID`).

use crate::{theme, ue5_panels, EditorApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Shape, Stroke, Vec2};
use engine_assets::dragonvault::{
    inspect_compatibility, open_default_dragonvault, resolve_selective_package_closure,
    ContentMetadata, DragonVaultIndex, UserCollections, VaultQuery, VaultSortOrder,
};
use engine_core::plugin_sdk::SemVer;
use engine_core::world::{Entity, Transform};
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum VaultViewMode {
    #[default]
    Grid,
    List,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum VaultCollectionFilter {
    #[default]
    All,
    Favorites,
    Recent,
}

#[derive(Default)]
pub(crate) struct DragonVaultPanelState {
    pub(crate) index: Option<DragonVaultIndex>,
    pub(crate) collections: UserCollections,
    pub(crate) search_text: String,
    pub(crate) selected_category: Option<String>,
    pub(crate) selected_provider: Option<String>,
    pub(crate) collection_filter: VaultCollectionFilter,
    pub(crate) view_mode: VaultViewMode,
    pub(crate) sort: VaultSortOrder,
    pub(crate) selected_asset_id: Option<String>,
    pub(crate) status_note: String,
}

impl DragonVaultPanelState {
    pub(crate) fn ensure_loaded(&mut self, project_dir: &std::path::Path) {
        if self.index.is_some() {
            return;
        }
        self.reload(project_dir);
    }

    pub(crate) fn reload(&mut self, project_dir: &std::path::Path) {
        let proj_content = project_dir.join("content");
        match open_default_dragonvault(Some(&proj_content)) {
            Ok(idx) => {
                self.status_note = format!(
                    "Indicizzati {} asset su {} tipi di contenuto (Offline-First)",
                    idx.len(),
                    idx.type_registry.all_types().len()
                );
                self.index = Some(idx);
            }
            Err(e) => {
                self.status_note = format!("DragonVault scan error: {}", e);
                self.index = Some(DragonVaultIndex::new());
            }
        }
    }
}

fn category_color(cat: &str) -> Color32 {
    match cat {
        "VFX" => Color32::from_rgb(245, 132, 48),
        "Skills & Abilities" => Color32::from_rgb(168, 98, 246),
        "Materials" => Color32::from_rgb(48, 182, 232),
        "Audio" | "Music" => Color32::from_rgb(56, 204, 138),
        "Blueprints" | "Scripts" => Color32::from_rgb(64, 148, 244),
        "Meshes" | "Props" | "Characters" => Color32::from_rgb(232, 186, 68),
        "Worlds" | "Environments" => Color32::from_rgb(84, 198, 96),
        "UI" => Color32::from_rgb(228, 98, 148),
        _ => theme::UE5_ACCENT,
    }
}

fn category_icon(cat: &str) -> &'static str {
    match cat {
        "VFX" => "✨",
        "Skills & Abilities" => "⚡",
        "Materials" => "🎨",
        "Audio" => "🔊",
        "Music" => "🎵",
        "Blueprints" | "Scripts" => "🧩",
        "Meshes" | "Props" => "🗿",
        "Characters" => "🧍",
        "Worlds" | "Environments" => "🌍",
        "UI" => "🖼",
        _ => "📦",
    }
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}

fn hash_str(s: &str) -> u32 {
    let mut h = 2166136261u32;
    for b in s.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

/// Draws a sidebar tab matching Project Browser's exact UE5 aesthetic (left accent bar + right count pill).
fn draw_vault_sidebar_tab(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    count: usize,
    accent: Color32,
    active: bool,
) -> bool {
    let desired = Vec2::new(ui.available_width(), 28.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let bg = if active {
        Color32::from_rgb(30, 68, 118)
    } else if resp.hovered() {
        Color32::from_rgb(32, 36, 46)
    } else {
        Color32::TRANSPARENT
    };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(4.0), bg);
    if active {
        let bar = Rect::from_min_size(rect.min, Vec2::new(3.0, rect.height()));
        p.rect_filled(bar, Rounding::same(2.0), accent);
    }
    p.text(
        Pos2::new(rect.left() + 9.0, rect.center().y),
        Align2::LEFT_CENTER,
        format!("{} {}", icon, label),
        FontId::proportional(11.5),
        if active {
            Color32::WHITE
        } else {
            Color32::from_rgb(198, 206, 220)
        },
    );
    // Right count pill
    let count_str = count.to_string();
    let pill_w = (count_str.len() as f32 * 6.5 + 10.0).max(22.0);
    let pill_rect = Rect::from_center_size(
        Pos2::new(rect.right() - pill_w * 0.5 - 6.0, rect.center().y),
        Vec2::new(pill_w, 16.0),
    );
    p.rect_filled(
        pill_rect,
        Rounding::same(8.0),
        if active {
            accent.linear_multiply(0.35)
        } else {
            Color32::from_rgb(38, 43, 54)
        },
    );
    p.text(
        pill_rect.center(),
        Align2::CENTER_CENTER,
        count_str,
        FontId::proportional(9.5),
        if active {
            Color32::WHITE
        } else {
            Color32::from_rgb(156, 166, 182)
        },
    );
    resp.clicked()
}

/// Paints rich procedural 16:9 preview artwork tailored to each DragonVault asset's category & keywords.
fn paint_asset_thumbnail(
    p: &egui::Painter,
    rect: Rect,
    meta: &ContentMetadata,
    large: bool,
) {
    let accent = category_color(&meta.category);
    let h = hash_str(&meta.id);
    let key = format!("{} {} {}", meta.title, meta.id, meta.subcategory).to_lowercase();
    let rounding = Rounding::same(if large { 6.0 } else { 4.0 });

    // 1. Studio gradient backdrop
    let top_col = Color32::from_rgb(
        (16 + (h & 0x0F) as u8).min(34),
        (20 + ((h >> 4) & 0x0F) as u8).min(38),
        (30 + ((h >> 8) & 0x13) as u8).min(52),
    );
    let bot_col = Color32::from_rgb(11, 13, 18);
    p.rect_filled(rect, rounding, bot_col);
    p.rect_filled(
        Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + rect.height() * 0.62)),
        Rounding { nw: rounding.nw, ne: rounding.ne, sw: 0.0, se: 0.0 },
        top_col,
    );

    // Subtle perspective studio grid on lower floor
    let horizon = rect.top() + rect.height() * 0.68;
    let grid_col = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 26);
    for i in 1..=3 {
        let y = horizon + (rect.bottom() - horizon) * (i as f32 / 3.5);
        p.line_segment([Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)], Stroke::new(1.0_f32, grid_col));
    }
    let cx = rect.center().x;
    let cy = rect.center().y - rect.height() * 0.04;
    let min_dim = rect.width().min(rect.height());

    // 2. Category & keyword-specific hero visual
    let is_fire = key.contains("fire") || key.contains("flame") || key.contains("lava") || key.contains("ember") || key.contains("burn") || key.contains("inferno");
    let is_plasma = key.contains("plasma") || key.contains("lightning") || key.contains("arc") || key.contains("shock") || key.contains("volt") || key.contains("beam");
    let is_ice = key.contains("ice") || key.contains("frost") || key.contains("water") || key.contains("snow") || key.contains("cryo");
    let is_smoke = key.contains("smoke") || key.contains("fog") || key.contains("dust") || key.contains("mist") || key.contains("cloud");

    if meta.category == "Materials" && !is_fire && !is_plasma {
        // PBR Studio Material Sphere with soft drop shadow, specular highlight & rim light
        let r = min_dim * 0.30;
        let sphere_c = Pos2::new(cx, cy + min_dim * 0.02);
        let mat_col = if is_ice {
            Color32::from_rgb(86, 198, 245)
        } else if key.contains("gold") || key.contains("brass") {
            Color32::from_rgb(232, 184, 68)
        } else if key.contains("blood") || key.contains("crimson") || key.contains("red") {
            Color32::from_rgb(206, 52, 62)
        } else if key.contains("emerald") || key.contains("poison") || key.contains("acid") {
            Color32::from_rgb(66, 212, 128)
        } else if key.contains("void") || key.contains("dark") || key.contains("shadow") {
            Color32::from_rgb(122, 74, 214)
        } else {
            accent
        };
        // Drop shadow
        p.circle_filled(
            Pos2::new(cx, horizon + min_dim * 0.06),
            r * 0.85,
            Color32::from_rgba_unmultiplied(0, 0, 0, 120),
        );
        // Outer glow
        p.circle_filled(sphere_c, r * 1.24, Color32::from_rgba_unmultiplied(mat_col.r(), mat_col.g(), mat_col.b(), 34));
        // Base shaded sphere
        p.circle_filled(sphere_c, r, mat_col.linear_multiply(0.45));
        p.circle_filled(Pos2::new(sphere_c.x - r * 0.14, sphere_c.y - r * 0.14), r * 0.78, mat_col.linear_multiply(0.82));
        // Crisp specular highlight
        p.circle_filled(Pos2::new(sphere_c.x - r * 0.32, sphere_c.y - r * 0.32), r * 0.24, Color32::from_rgba_unmultiplied(255, 255, 255, 210));
        p.circle_stroke(sphere_c, r, Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 75)));
    } else if is_fire {
        // Stylized HDR Fireball / Flame Plume
        let r = min_dim * 0.30;
        let base = Pos2::new(cx, cy + min_dim * 0.08);
        p.circle_filled(base, r * 1.45, Color32::from_rgba_unmultiplied(245, 92, 24, 38));
        p.circle_filled(base, r * 1.0, Color32::from_rgba_unmultiplied(255, 118, 32, 175));
        p.circle_filled(Pos2::new(cx, base.y - r * 0.28), r * 0.68, Color32::from_rgba_unmultiplied(255, 194, 58, 220));
        p.circle_filled(Pos2::new(cx, base.y - r * 0.12), r * 0.34, Color32::from_rgb(255, 248, 212));
        // Rising embers
        for i in 0..5 {
            let ox = (((h.wrapping_add(i * 73)) % 100) as f32 / 100.0 - 0.5) * r * 2.2;
            let oy = -r * (0.6 + (i as f32 * 0.26));
            p.circle_filled(Pos2::new(cx + ox, base.y + oy), if large { 2.4 } else { 1.6 }, Color32::from_rgb(255, 216, 102));
        }
    } else if is_plasma {
        // Electric Plasma / Energy Core + Lightning Arcs
        let r = min_dim * 0.28;
        let c = Pos2::new(cx, cy);
        let pcol = Color32::from_rgb(92, 192, 255);
        p.circle_filled(c, r * 1.5, Color32::from_rgba_unmultiplied(92, 168, 255, 36));
        p.circle_stroke(c, r * 1.15, Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(150, 224, 255, 165)));
        p.circle_filled(c, r * 0.62, pcol);
        p.circle_filled(c, r * 0.30, Color32::WHITE);
        // Jagged arcs
        let arc_l = [
            Pos2::new(c.x - r * 1.8, c.y + r * 0.25),
            Pos2::new(c.x - r * 1.1, c.y - r * 0.35),
            Pos2::new(c.x - r * 0.5, c.y + r * 0.12),
            c,
        ];
        let arc_r = [
            c,
            Pos2::new(c.x + r * 0.6, c.y - r * 0.28),
            Pos2::new(c.x + r * 1.2, c.y + r * 0.30),
            Pos2::new(c.x + r * 1.8, c.y - r * 0.18),
        ];
        p.add(Shape::line(arc_l.to_vec(), Stroke::new(1.8_f32, Color32::from_rgb(176, 236, 255))));
        p.add(Shape::line(arc_r.to_vec(), Stroke::new(1.8_f32, Color32::from_rgb(176, 236, 255))));
    } else if is_smoke || is_ice {
        // Layered Volumetric Mist / Frost Crystals
        let r = min_dim * 0.24;
        let col = if is_ice { Color32::from_rgb(112, 214, 255) } else { Color32::from_rgb(178, 192, 212) };
        for (dx, dy, sr, a) in [
            (-0.65, 0.14, 0.95, 70u8),
            (0.65, 0.18, 0.90, 70),
            (0.0, -0.18, 1.12, 115),
            (-0.28, 0.08, 0.82, 130),
            (0.32, 0.04, 0.78, 125),
        ] {
            p.circle_filled(
                Pos2::new(cx + dx * r, cy + dy * r),
                r * sr,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), a),
            );
        }
    } else if meta.category == "Skills & Abilities" {
        // Stylized RPG Ability Rune Circle + Star Emblem
        let r = min_dim * 0.32;
        let c = Pos2::new(cx, cy);
        p.circle_filled(c, r * 1.32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36));
        p.circle_stroke(c, r, Stroke::new(2.0_f32, accent));
        p.circle_stroke(c, r * 0.72, Stroke::new(1.1_f32, Color32::from_rgba_unmultiplied(230, 200, 255, 160)));
        // 4-point arcane diamond
        let pts = vec![
            Pos2::new(c.x, c.y - r * 0.85),
            Pos2::new(c.x + r * 0.28, c.y - r * 0.28),
            Pos2::new(c.x + r * 0.85, c.y),
            Pos2::new(c.x + r * 0.28, c.y + r * 0.28),
            Pos2::new(c.x, c.y + r * 0.85),
            Pos2::new(c.x - r * 0.28, c.y + r * 0.28),
            Pos2::new(c.x - r * 0.85, c.y),
            Pos2::new(c.x - r * 0.28, c.y - r * 0.28),
        ];
        p.add(Shape::convex_polygon(pts, Color32::from_rgba_unmultiplied(218, 174, 255, 195), Stroke::new(1.0_f32, Color32::WHITE)));
    } else if meta.category == "Audio" || meta.category == "Music" {
        // Multi-bar Audio Spectrum Visualizer
        let bars = 13usize;
        let span = rect.width() * 0.66;
        let bw = (span / bars as f32) * 0.62;
        let start_x = cx - span * 0.5;
        for i in 0..bars {
            let phase = ((h.wrapping_add(i as u32 * 41)) % 100) as f32 / 100.0;
            let env = 1.0 - ((i as f32 / (bars - 1) as f32) - 0.5).abs() * 1.3;
            let bh = (min_dim * 0.56 * (0.22 + phase * 0.78) * env.max(0.25)).max(6.0);
            let x = start_x + i as f32 * (span / bars as f32);
            let br = Rect::from_center_size(Pos2::new(x + bw * 0.5, cy), Vec2::new(bw, bh));
            p.rect_filled(br, Rounding::same(2.0), accent);
        }
    } else {
        // VFX / Generic Radiant Energy Core + Orbiting Particles
        let r = min_dim * 0.27;
        let c = Pos2::new(cx, cy);
        p.circle_filled(c, r * 1.48, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 36));
        p.circle_stroke(c, r * 1.12, Stroke::new(1.4_f32, Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 150)));
        p.circle_filled(c, r * 0.66, accent);
        p.circle_filled(c, r * 0.30, Color32::from_rgb(245, 250, 255));
        for i in 0..6 {
            let ang = i as f32 * std::f32::consts::TAU / 6.0 + (h % 360) as f32 * 0.017;
            let dist = r * 1.35;
            p.circle_filled(
                Pos2::new(c.x + ang.cos() * dist, c.y + ang.sin() * dist * 0.62),
                if large { 2.8 } else { 2.0 },
                Color32::from_rgba_unmultiplied(255, 255, 255, 195),
            );
        }
    }

    // 3. Bottom category accent strip + subtle outer border
    let strip = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 2.5), rect.max);
    p.rect_filled(strip, Rounding { nw: 0.0, ne: 0.0, sw: rounding.sw, se: rounding.se }, accent);
    p.rect_stroke(rect, rounding, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 24)));

    // 4. Corner badge (Provider / Type) on large preview or Grid card
    if large {
        let badge_txt = format!("{}  {} · {}", category_icon(&meta.category), meta.category, meta.source_provider.to_uppercase());
        let badge_rect = Rect::from_min_size(Pos2::new(rect.left() + 8.0, rect.top() + 8.0), Vec2::new((badge_txt.len() as f32 * 6.0 + 14.0).min(rect.width() - 16.0), 20.0));
        p.rect_filled(badge_rect, Rounding::same(4.0), Color32::from_rgba_unmultiplied(12, 15, 22, 205));
        p.rect_stroke(badge_rect, Rounding::same(4.0), Stroke::new(1.0_f32, accent.linear_multiply(0.8)));
        p.text(
            badge_rect.left_center() + Vec2::new(7.0, 0.0),
            Align2::LEFT_CENTER,
            badge_txt,
            FontId::proportional(10.0),
            Color32::WHITE,
        );
    }
}

/// Draws a Project Browser–style visual card for a single DragonVault asset.
/// Returns `(clicked, double_clicked, toggle_favorite)`.
fn draw_vault_grid_card(
    ui: &mut egui::Ui,
    meta: &ContentMetadata,
    selected: bool,
    is_fav: bool,
    card_w: f32,
) -> (bool, bool, bool) {
    let accent = category_color(&meta.category);
    let card_h = 166.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
    let hovered = resp.hovered();

    let bg = if selected {
        Color32::from_rgb(30, 42, 62)
    } else if hovered {
        Color32::from_rgb(28, 33, 44)
    } else {
        Color32::from_rgb(21, 24, 31)
    };
    let border = if selected {
        Stroke::new(2.0_f32, accent)
    } else if hovered {
        Stroke::new(1.3_f32, accent.linear_multiply(0.75))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgb(44, 50, 62))
    };

    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(6.0), bg);

    // 16:9 Procedural Preview Thumbnail
    let thumb_rect = Rect::from_min_size(
        rect.min + Vec2::new(6.0, 6.0),
        Vec2::new(card_w - 12.0, 88.0),
    );
    paint_asset_thumbnail(&p, thumb_rect, meta, false);

    // Top-right category pill on thumbnail
    let pill_w = (meta.category.len() as f32 * 5.6 + 14.0).min(thumb_rect.width() * 0.56);
    let pill_rect = Rect::from_min_size(
        Pos2::new(thumb_rect.right() - pill_w - 5.0, thumb_rect.top() + 5.0),
        Vec2::new(pill_w, 16.0),
    );
    p.rect_filled(pill_rect, Rounding::same(3.0), Color32::from_rgba_unmultiplied(12, 15, 22, 200));
    p.rect_stroke(pill_rect, Rounding::same(3.0), Stroke::new(1.0_f32, accent.linear_multiply(0.75)));
    p.text(
        pill_rect.center(),
        Align2::CENTER_CENTER,
        &meta.category,
        FontId::proportional(9.0),
        Color32::WHITE,
    );

    // Top-left clickable favorite star badge
    let star_rect = Rect::from_min_size(
        Pos2::new(thumb_rect.left() + 5.0, thumb_rect.top() + 5.0),
        Vec2::new(20.0, 18.0),
    );
    let star_resp = ui.interact(star_rect, ui.id().with(("dv_star", &meta.id)), Sense::click());
    p.rect_filled(
        star_rect,
        Rounding::same(3.0),
        if star_resp.hovered() {
            Color32::from_rgba_unmultiplied(38, 44, 58, 225)
        } else {
            Color32::from_rgba_unmultiplied(12, 15, 22, 195)
        },
    );
    p.text(
        star_rect.center(),
        Align2::CENTER_CENTER,
        if is_fav { "★" } else { "☆" },
        FontId::proportional(11.5),
        if is_fav { Color32::from_rgb(255, 208, 64) } else { Color32::from_rgb(176, 184, 198) },
    );

    // Title
    let title_pos = Pos2::new(rect.left() + 8.0, thumb_rect.bottom() + 12.0);
    let max_title_chars = ((card_w - 18.0) / 7.2) as usize;
    let title_disp = if meta.title.chars().count() > max_title_chars && max_title_chars > 3 {
        format!("{}…", meta.title.chars().take(max_title_chars - 1).collect::<String>())
    } else {
        meta.title.clone()
    };
    p.text(
        title_pos,
        Align2::LEFT_CENTER,
        title_disp,
        FontId::proportional(12.2),
        Color32::WHITE,
    );

    // Short description (single clean line)
    let desc_pos = Pos2::new(rect.left() + 8.0, thumb_rect.bottom() + 30.0);
    let max_desc_chars = ((card_w - 18.0) / 5.7) as usize;
    let desc_disp = if meta.short_description.chars().count() > max_desc_chars && max_desc_chars > 3 {
        format!("{}…", meta.short_description.chars().take(max_desc_chars - 1).collect::<String>())
    } else {
        meta.short_description.clone()
    };
    p.text(
        desc_pos,
        Align2::LEFT_CENTER,
        desc_disp,
        FontId::proportional(10.0),
        Color32::from_rgb(162, 172, 188),
    );

    // Footer strip: version + size + provider
    let foot_y = rect.bottom() - 12.0;
    let prov_lbl = if meta.base_asset_id.is_some() {
        "VARIANT"
    } else {
        meta.source_provider.as_str()
    };
    p.text(
        Pos2::new(rect.left() + 8.0, foot_y),
        Align2::LEFT_CENTER,
        format!("v{}.{}.{} · {}", meta.version.major, meta.version.minor, meta.version.patch, format_bytes(meta.size_bytes)),
        FontId::proportional(9.5),
        Color32::from_rgb(122, 134, 152),
    );
    p.text(
        Pos2::new(rect.right() - 8.0, foot_y),
        Align2::RIGHT_CENTER,
        prov_lbl.to_uppercase(),
        FontId::proportional(9.0),
        accent,
    );

    p.rect_stroke(rect, Rounding::same(6.0), border);

    let toggle_fav = star_resp.clicked();
    let clicked = resp.clicked() && !toggle_fav;
    let dbl = resp.double_clicked() && !toggle_fav;
    (clicked, dbl, toggle_fav)
}

impl EditorApp {
    pub(crate) fn draw_dragonvault_window(&mut self, ui_ctx: &egui::Context) {
        let (t, frame) = ue5_panels::animate_window_open(ui_ctx, "dragonvault_window", self.show_dragonvault_window);
        if !self.show_dragonvault_window {
            return;
        }
        let proj_dir = self.current_project.project_dir();
        self.dragonvault_state.ensure_loaded(&proj_dir);

        let scr = ui_ctx.screen_rect();
        let max_w = (scr.width() - 64.0).clamp(860.0, 1260.0);
        let max_h = (scr.height() - 64.0).clamp(560.0, 760.0);

        let mut open = self.show_dragonvault_window;
        let mut spawn_request: Option<ContentMetadata> = None;
        let mut variant_request: Option<ContentMetadata> = None;
        let mut copy_id_request: Option<String> = None;

        egui::Window::new("DragonVault — Universal Content Library")
            .id(egui::Id::new("dragonvault_window"))
            .open(&mut open)
            .collapsible(false)
            .default_size(Vec2::new(max_w, max_h))
            .min_size(Vec2::new(820.0, 520.0))
            .frame(frame)
            .show(ui_ctx, |ui| {
                ui.multiply_opacity(t);

                // ─── TOP UE5 HEADER BAR (Project Browser Style) ───
                ui.horizontal(|ui| {
                    ui.colored_label(
                        theme::UE5_ACCENT,
                        RichText::new("◆ DRAGONVAULT").strong().size(15.5),
                    );
                    ui.label(
                        RichText::new("UNIVERSAL CONTENT LIBRARY")
                            .size(11.0)
                            .color(Color32::from_rgb(156, 166, 182)),
                    );
                    ui.separator();

                    // Live Search Input + Clear button
                    ui.add_sized(
                        [220.0, 22.0],
                        egui::TextEdit::singleline(&mut self.dragonvault_state.search_text)
                            .hint_text("🔍 Cerca nome, ID, tag, categoria..."),
                    );
                    if !self.dragonvault_state.search_text.is_empty() && ui.small_button("✕").clicked() {
                        self.dragonvault_state.search_text.clear();
                    }

                    ui.separator();
                    // Provider Filter Pills
                    for (label, prov) in [
                        ("Tutti", None),
                        ("Official", Some("official")),
                        ("Project", Some("project")),
                        ("Installed", Some("installed_packs")),
                    ] {
                        let active = self.dragonvault_state.selected_provider.as_deref() == prov;
                        if ui.selectable_label(active, label).clicked() {
                            self.dragonvault_state.selected_provider = prov.map(String::from);
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new(" ↻ Aggiorna ").color(Color32::WHITE))
                                    .fill(Color32::from_rgb(44, 52, 66)),
                            )
                            .on_hover_text("Riscansiona tutti i contenuti ufficiali, di progetto e pack installati")
                            .clicked()
                        {
                            self.dragonvault_state.reload(&proj_dir);
                        }
                        egui::ComboBox::from_id_salt("dv_sort")
                            .width(105.0)
                            .selected_text(match self.dragonvault_state.sort {
                                VaultSortOrder::Relevance => "Rilevanza",
                                VaultSortOrder::TitleAsc => "Titolo A–Z",
                                VaultSortOrder::TitleDesc => "Titolo Z–A",
                                VaultSortOrder::SizeAsc => "Più piccoli",
                                VaultSortOrder::SizeDesc => "Più grandi",
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.dragonvault_state.sort, VaultSortOrder::Relevance, "Rilevanza");
                                ui.selectable_value(&mut self.dragonvault_state.sort, VaultSortOrder::TitleAsc, "Titolo A–Z");
                                ui.selectable_value(&mut self.dragonvault_state.sort, VaultSortOrder::TitleDesc, "Titolo Z–A");
                                ui.selectable_value(&mut self.dragonvault_state.sort, VaultSortOrder::SizeAsc, "Più piccoli");
                                ui.selectable_value(&mut self.dragonvault_state.sort, VaultSortOrder::SizeDesc, "Più grandi");
                            });
                        ui.selectable_value(&mut self.dragonvault_state.view_mode, VaultViewMode::List, "☰ Lista");
                        ui.selectable_value(&mut self.dragonvault_state.view_mode, VaultViewMode::Grid, "⊞ Griglia");
                    });
                });
                ui.separator();

                let Some(index) = self.dragonvault_state.index.as_ref() else {
                    return;
                };

                let cat_counts = index.category_counts();
                let query = VaultQuery {
                    text: self.dragonvault_state.search_text.clone(),
                    category: self.dragonvault_state.selected_category.clone(),
                    provider: self.dragonvault_state.selected_provider.clone(),
                    sort: self.dragonvault_state.sort,
                    offset: 0,
                    limit: 200,
                    ..Default::default()
                };
                let page = index.search(&query);
                let items: Vec<ContentMetadata> = match self.dragonvault_state.collection_filter {
                    VaultCollectionFilter::All => page.items,
                    VaultCollectionFilter::Favorites => page
                        .items
                        .into_iter()
                        .filter(|m| self.dragonvault_state.collections.favorites.contains(&m.id))
                        .collect(),
                    VaultCollectionFilter::Recent => page
                        .items
                        .into_iter()
                        .filter(|m| self.dragonvault_state.collections.recent_ids.iter().any(|r| r == &m.id))
                        .collect(),
                };

                // Auto-select first matching item if nothing is selected yet so Inspector is rich immediately!
                if self.dragonvault_state.selected_asset_id.is_none() {
                    if let Some(first) = items.first() {
                        self.dragonvault_state.selected_asset_id = Some(first.id.clone());
                    }
                }

                // ─── 3-ZONE UE5 BODY (Project Browser Layout) ───
                let avail = ui.available_size();
                let body_h = (avail.y - 4.0).max(380.0);
                let sidebar_w = 192.0;
                let right_w = 324.0;
                let center_w = (avail.x - sidebar_w - right_w - 28.0).max(320.0);

                ui.horizontal_top(|ui| {
                    // 1. LEFT UE5 CATEGORY SIDEBAR
                    egui::Frame::none()
                        .fill(Color32::from_rgb(18, 20, 26))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_min_size(Vec2::new(sidebar_w - 16.0, body_h - 16.0));
                                ui.set_max_size(Vec2::new(sidebar_w - 16.0, body_h - 16.0));

                                ui.label(
                                    RichText::new("COLLEZIONI")
                                        .size(10.0)
                                        .strong()
                                        .color(Color32::from_rgb(132, 140, 156)),
                                );
                                ui.add_space(5.0);

                                let all_active = self.dragonvault_state.selected_category.is_none()
                                    && self.dragonvault_state.collection_filter == VaultCollectionFilter::All;
                                if draw_vault_sidebar_tab(ui, "📦", "Tutti", index.len(), theme::UE5_ACCENT, all_active) {
                                    self.dragonvault_state.selected_category = None;
                                    self.dragonvault_state.collection_filter = VaultCollectionFilter::All;
                                }
                                ui.add_space(3.0);
                                let fav_active = self.dragonvault_state.collection_filter == VaultCollectionFilter::Favorites;
                                if draw_vault_sidebar_tab(
                                    ui,
                                    "★",
                                    "Preferiti",
                                    self.dragonvault_state.collections.favorites.len(),
                                    Color32::from_rgb(255, 204, 64),
                                    fav_active,
                                ) {
                                    self.dragonvault_state.collection_filter = VaultCollectionFilter::Favorites;
                                    self.dragonvault_state.selected_category = None;
                                }
                                ui.add_space(3.0);
                                let rec_active = self.dragonvault_state.collection_filter == VaultCollectionFilter::Recent;
                                if draw_vault_sidebar_tab(
                                    ui,
                                    "🕒",
                                    "Recenti",
                                    self.dragonvault_state.collections.recent_ids.len(),
                                    Color32::from_rgb(96, 186, 255),
                                    rec_active,
                                ) {
                                    self.dragonvault_state.collection_filter = VaultCollectionFilter::Recent;
                                    self.dragonvault_state.selected_category = None;
                                }

                                ui.add_space(10.0);
                                ui.separator();
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("CATEGORIE")
                                        .size(10.0)
                                        .strong()
                                        .color(Color32::from_rgb(132, 140, 156)),
                                );
                                ui.add_space(5.0);

                                egui::ScrollArea::vertical()
                                    .id_salt("dv_cats_scroll")
                                    .max_height((body_h - 235.0).max(120.0))
                                    .show(ui, |ui| {
                                        for (cat, count) in &cat_counts {
                                            let sel = self.dragonvault_state.selected_category.as_deref() == Some(cat.as_str())
                                                && self.dragonvault_state.collection_filter == VaultCollectionFilter::All;
                                            if draw_vault_sidebar_tab(
                                                ui,
                                                category_icon(cat),
                                                cat,
                                                *count,
                                                category_color(cat),
                                                sel,
                                            ) {
                                                self.dragonvault_state.selected_category = Some(cat.clone());
                                                self.dragonvault_state.collection_filter = VaultCollectionFilter::All;
                                            }
                                            ui.add_space(2.0);
                                        }
                                    });

                                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                                    ui.label(
                                        RichText::new(&self.dragonvault_state.status_note)
                                            .size(9.5)
                                            .color(Color32::from_rgb(122, 134, 152)),
                                    );
                                    ui.add_space(4.0);
                                    ui.small("• Doppio clic = Spawna");
                                    ui.small("• Selective Packaging");
                                    ui.small("• Offline-First Index");
                                    ui.label(
                                        RichText::new("VAULT INFO")
                                            .size(10.0)
                                            .strong()
                                            .color(Color32::from_rgb(132, 140, 156)),
                                    );
                                    ui.separator();
                                });
                            });
                        });

                    ui.add_space(8.0);

                    // 2. CENTER: VISUAL CATALOG GRID / LIST
                    ui.vertical(|ui| {
                        ui.set_min_width(center_w);
                        ui.set_max_width(center_w);
                        ui.horizontal(|ui| {
                            let title_txt = match self.dragonvault_state.collection_filter {
                                VaultCollectionFilter::Favorites => "★ PREFERITI".to_string(),
                                VaultCollectionFilter::Recent => "🕒 USATI DI RECENTE".to_string(),
                                VaultCollectionFilter::All => self
                                    .dragonvault_state
                                    .selected_category
                                    .as_deref()
                                    .map(|c| format!("{} {}", category_icon(c), c.to_uppercase()))
                                    .unwrap_or_else(|| "📦 CATALOGO CONTENUTI".to_string()),
                            };
                            ui.label(
                                RichText::new(title_txt)
                                    .size(11.0)
                                    .strong()
                                    .color(Color32::from_rgb(174, 184, 200)),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{} risultati", items.len()))
                                        .size(10.5)
                                        .color(Color32::from_rgb(138, 150, 168)),
                                );
                            });
                        });
                        ui.add_space(6.0);

                        egui::ScrollArea::vertical()
                            .id_salt("dv_items_scroll")
                            .max_height(body_h - 28.0)
                            .show(ui, |ui| {
                                if items.is_empty() {
                                    egui::Frame::none()
                                        .fill(Color32::from_rgb(20, 23, 30))
                                        .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                                        .rounding(Rounding::same(6.0))
                                        .inner_margin(egui::Margin::same(24.0))
                                        .show(ui, |ui| {
                                            ui.set_width(center_w - 56.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(RichText::new("Nessun contenuto trovato").strong().size(14.0).color(Color32::WHITE));
                                                ui.add_space(4.0);
                                                ui.label(
                                                    RichText::new("Prova a cambiare filtro, categoria o parola chiave di ricerca.")
                                                        .color(Color32::from_rgb(150, 160, 176)),
                                                );
                                            });
                                        });
                                } else if self.dragonvault_state.view_mode == VaultViewMode::Grid {
                                    let cols = if center_w >= 620.0 { 3 } else { 2 };
                                    let spacing = 10.0;
                                    let card_w = ((center_w - 16.0 - spacing * (cols as f32 - 1.0)) / cols as f32).max(165.0);
                                    egui::Grid::new("dv_visual_cards_grid")
                                        .num_columns(cols)
                                        .spacing([spacing, spacing])
                                        .show(ui, |ui| {
                                            for (idx, item) in items.iter().enumerate() {
                                                let sel = self.dragonvault_state.selected_asset_id.as_deref() == Some(item.id.as_str());
                                                let fav = self.dragonvault_state.collections.favorites.contains(&item.id);
                                                let (clicked, dbl, toggle_fav) = draw_vault_grid_card(ui, item, sel, fav, card_w);
                                                if toggle_fav {
                                                    self.dragonvault_state.collections.toggle_favorite(&item.id);
                                                }
                                                if clicked {
                                                    self.dragonvault_state.selected_asset_id = Some(item.id.clone());
                                                    self.dragonvault_state.collections.record_recent(&item.id);
                                                }
                                                if dbl {
                                                    self.dragonvault_state.selected_asset_id = Some(item.id.clone());
                                                    self.dragonvault_state.collections.record_recent(&item.id);
                                                    spawn_request = Some(item.clone());
                                                }
                                                if idx % cols == cols - 1 {
                                                    ui.end_row();
                                                }
                                            }
                                        });
                                } else {
                                    // Sleek Project Browser "Recent Projects"-style List Rows with Mini Thumbnails
                                    for item in &items {
                                        let sel = self.dragonvault_state.selected_asset_id.as_deref() == Some(item.id.as_str());
                                        let fav = self.dragonvault_state.collections.favorites.contains(&item.id);
                                        let accent = category_color(&item.category);
                                        let row_bg = if sel {
                                            Color32::from_rgb(30, 42, 62)
                                        } else {
                                            Color32::from_rgb(22, 25, 33)
                                        };
                                        let row_border = if sel {
                                            Stroke::new(1.6_f32, accent)
                                        } else {
                                            Stroke::new(1.0_f32, Color32::from_rgb(44, 50, 62))
                                        };
                                        egui::Frame::none()
                                            .fill(row_bg)
                                            .stroke(row_border)
                                            .rounding(Rounding::same(6.0))
                                            .inner_margin(egui::Margin::same(8.0))
                                            .show(ui, |ui| {
                                                ui.set_min_width(center_w - 28.0);
                                                ui.horizontal(|ui| {
                                                    let (tr, tresp) = ui.allocate_exact_size(Vec2::new(82.0, 48.0), Sense::click());
                                                    paint_asset_thumbnail(&ui.painter_at(tr), tr, item, false);
                                                    if tresp.clicked() {
                                                        self.dragonvault_state.selected_asset_id = Some(item.id.clone());
                                                        self.dragonvault_state.collections.record_recent(&item.id);
                                                    }
                                                    if tresp.double_clicked() {
                                                        spawn_request = Some(item.clone());
                                                    }
                                                    ui.add_space(6.0);
                                                    ui.vertical(|ui| {
                                                        ui.horizontal(|ui| {
                                                            if ui
                                                                .selectable_label(sel, RichText::new(&item.title).strong().size(13.0).color(Color32::WHITE))
                                                                .clicked()
                                                            {
                                                                self.dragonvault_state.selected_asset_id = Some(item.id.clone());
                                                                self.dragonvault_state.collections.record_recent(&item.id);
                                                            }
                                                            egui::Frame::none()
                                                                .fill(accent.linear_multiply(0.24))
                                                                .stroke(Stroke::new(1.0_f32, accent))
                                                                .rounding(Rounding::same(3.0))
                                                                .inner_margin(egui::Margin::symmetric(5.0, 1.0))
                                                                .show(ui, |ui| {
                                                                    ui.label(RichText::new(&item.category).size(9.0).color(Color32::WHITE));
                                                                });
                                                        });
                                                        ui.label(
                                                            RichText::new(&item.short_description)
                                                                .size(10.5)
                                                                .color(Color32::from_rgb(174, 184, 200)),
                                                        );
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{}  ·  v{}.{}.{}  ·  {}",
                                                                item.id,
                                                                item.version.major,
                                                                item.version.minor,
                                                                item.version.patch,
                                                                format_bytes(item.size_bytes)
                                                            ))
                                                            .size(9.5)
                                                            .monospace()
                                                            .color(Color32::from_rgb(122, 134, 152)),
                                                        );
                                                    });
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        if ui
                                                            .add(
                                                                egui::Button::new(RichText::new(" ▶ Aggiungi ").color(Color32::WHITE).strong().size(10.5))
                                                                    .fill(theme::UE5_PLAY_GREEN),
                                                            )
                                                            .clicked()
                                                        {
                                                            spawn_request = Some(item.clone());
                                                        }
                                                        if ui
                                                            .small_button(if fav { "★" } else { "☆" })
                                                            .on_hover_text("Aggiungi/Rimuovi dai Preferiti")
                                                            .clicked()
                                                        {
                                                            self.dragonvault_state.collections.toggle_favorite(&item.id);
                                                        }
                                                    });
                                                });
                                            });
                                        ui.add_space(6.0);
                                    }
                                }
                            });
                    });

                    ui.add_space(8.0);

                    // 3. RIGHT: UE5 HD ASSET PREVIEW & INSPECTOR PANEL (Project Browser Right Panel Style)
                    egui::Frame::none()
                        .fill(Color32::from_rgb(20, 23, 30))
                        .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            let inner_w = right_w - 22.0;
                            let inner_h = (body_h - 22.0).max(360.0);
                            ui.vertical(|ui| {
                                ui.set_min_size(Vec2::new(inner_w, inner_h));
                                ui.set_max_size(Vec2::new(inner_w, inner_h));

                                let Some(sel_id) = self.dragonvault_state.selected_asset_id.as_deref() else {
                                    ui.vertical_centered(|ui| {
                                        ui.add_space(80.0);
                                        ui.label(RichText::new("◆ Asset Inspector").strong().size(15.0).color(Color32::WHITE));
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new("Seleziona un asset dal catalogo per vedere anteprima, tag, compatibilità e dipendenze.")
                                                .color(Color32::from_rgb(154, 164, 180)),
                                        );
                                    });
                                    return;
                                };
                                let Some(meta) = index.get(sel_id) else {
                                    ui.label("Asset selezionato non più indicizzato.");
                                    return;
                                };

                                let accent = category_color(&meta.category);
                                let is_fav = self.dragonvault_state.collections.favorites.contains(&meta.id);
                                let top_h = (inner_h - 74.0).max(240.0);

                                egui::ScrollArea::vertical()
                                    .id_salt("dv_inspector_scroll")
                                    .max_height(top_h)
                                    .show(ui, |ui| {
                                        ui.set_width(inner_w);

                                        // Large 16:9 HD Preview Banner
                                        let (prev_rect, _) = ui.allocate_exact_size(Vec2::new(inner_w, 132.0), Sense::hover());
                                        paint_asset_thumbnail(&ui.painter_at(prev_rect), prev_rect, meta, true);

                                        ui.add_space(8.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(RichText::new(&meta.title).strong().size(15.0).color(Color32::WHITE));
                                        });
                                        ui.label(
                                            RichText::new(&meta.id)
                                                .monospace()
                                                .size(10.0)
                                                .color(Color32::from_rgb(116, 178, 246)),
                                        );
                                        ui.add_space(5.0);
                                        ui.label(
                                            RichText::new(&meta.description)
                                                .size(11.0)
                                                .color(Color32::from_rgb(188, 196, 210)),
                                        );

                                        // Tag Pills (like Project Browser's CONTENUTO INCLUSO chips!)
                                        if !meta.tags.is_empty() {
                                            ui.add_space(8.0);
                                            ui.label(
                                                RichText::new("TAG & METADATI")
                                                    .size(9.5)
                                                    .strong()
                                                    .color(Color32::from_rgb(132, 142, 160)),
                                            );
                                            ui.add_space(3.0);
                                            ui.horizontal_wrapped(|ui| {
                                                for tag in meta.tags.iter().take(10) {
                                                    egui::Frame::none()
                                                        .fill(Color32::from_rgb(30, 36, 48))
                                                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(52, 62, 78)))
                                                        .rounding(Rounding::same(3.0))
                                                        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                                                        .show(ui, |ui| {
                                                            ui.label(RichText::new(format!("#{tag}")).size(9.5).color(Color32::from_rgb(206, 216, 232)));
                                                        });
                                                }
                                            });
                                        }

                                        ui.add_space(8.0);
                                        // Technical Specs Box
                                        egui::Frame::none()
                                            .fill(Color32::from_rgb(16, 18, 24))
                                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(40, 46, 58)))
                                            .rounding(Rounding::same(5.0))
                                            .inner_margin(egui::Margin::same(8.0))
                                            .show(ui, |ui| {
                                                ui.set_width(inner_w - 18.0);
                                                ui.small(format!("Tipo: {}  ·  Sottocategoria: {}", meta.content_type, meta.subcategory));
                                                ui.small(format!(
                                                    "Versione: v{}.{}.{}  ·  Licenza: {}",
                                                    meta.version.major, meta.version.minor, meta.version.patch, meta.license
                                                ));
                                                ui.small(format!(
                                                    "Provider: {}  ·  Dimensione: {}",
                                                    meta.source_provider,
                                                    format_bytes(meta.size_bytes)
                                                ));
                                                if let Some(base) = &meta.base_asset_id {
                                                    ui.colored_label(
                                                        Color32::from_rgb(112, 218, 156),
                                                        format!("🧬 Variante di: {}", base),
                                                    );
                                                }
                                            });

                                        ui.add_space(8.0);
                                        // Live Compatibility & Selective Packaging Closure
                                        let caps: HashSet<String> = [
                                            "render.vfx", "render.vulkan", "render.pbr", "gameplay.gas", "ui.core", "audio.core",
                                        ]
                                        .into_iter()
                                        .map(String::from)
                                        .collect();
                                        if let Ok(compat) = inspect_compatibility(index, sel_id, &SemVer::new(0, 2, 0), &caps) {
                                            let (col, msg) = if compat.compatible {
                                                (Color32::from_rgb(76, 216, 132), "✓ Compatibile con RedDragonEngine 5")
                                            } else {
                                                (Color32::from_rgb(240, 176, 64), "⚠ Verificare compatibilità motore")
                                            };
                                            egui::Frame::none()
                                                .fill(col.linear_multiply(0.16))
                                                .stroke(Stroke::new(1.0_f32, col.linear_multiply(0.75)))
                                                .rounding(Rounding::same(4.0))
                                                .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                                                .show(ui, |ui| {
                                                    ui.set_width(inner_w - 18.0);
                                                    ui.colored_label(col, RichText::new(msg).size(10.5).strong());
                                                });
                                        }

                                        let closure = resolve_selective_package_closure(index, &[meta.id.clone()]);
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new("SELECTIVE PACKAGING")
                                                .size(9.5)
                                                .strong()
                                                .color(Color32::from_rgb(132, 142, 160)),
                                        );
                                        ui.small(format!(
                                            "Include {} asset ({}) — esclude {} elementi non usati",
                                            closure.included_ids.len(),
                                            format_bytes(closure.total_included_bytes),
                                            closure.excluded_catalog_count
                                        ));
                                        for dep_id in &closure.included_ids {
                                            if dep_id != &meta.id {
                                                ui.label(
                                                    RichText::new(format!("  • {}", dep_id))
                                                        .size(9.5)
                                                        .monospace()
                                                        .color(accent),
                                                );
                                            }
                                        }
                                    });

                                // Pinned Bottom CTA Buttons (Project Browser Style!)
                                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                                    ui.horizontal(|ui| {
                                        let btn_w = (inner_w - 12.0) / 3.0;
                                        if ui
                                            .add_sized(
                                                [btn_w, 26.0],
                                                egui::Button::new(RichText::new("🧬 Variante").size(10.5).color(Color32::WHITE))
                                                    .fill(Color32::from_rgb(44, 52, 68)),
                                            )
                                            .on_hover_text("Crea una variante leggera di progetto senza duplicare i payload")
                                            .clicked()
                                        {
                                            variant_request = Some(meta.clone());
                                        }
                                        if ui
                                            .add_sized(
                                                [btn_w, 26.0],
                                                egui::Button::new(
                                                    RichText::new(if is_fav { "★ Salvato" } else { "☆ Preferito" })
                                                        .size(10.5)
                                                        .color(if is_fav { Color32::from_rgb(255, 212, 74) } else { Color32::WHITE }),
                                                )
                                                .fill(Color32::from_rgb(44, 52, 68)),
                                            )
                                            .clicked()
                                        {
                                            self.dragonvault_state.collections.toggle_favorite(&meta.id);
                                        }
                                        if ui
                                            .add_sized(
                                                [btn_w, 26.0],
                                                egui::Button::new(RichText::new("📋 Copia ID").size(10.5).color(Color32::WHITE))
                                                    .fill(Color32::from_rgb(44, 52, 68)),
                                            )
                                            .clicked()
                                        {
                                            copy_id_request = Some(meta.id.clone());
                                        }
                                    });
                                    ui.add_space(4.0);
                                    if ui
                                        .add_sized(
                                            [inner_w, 32.0],
                                            egui::Button::new(
                                                RichText::new("  ▶  Aggiungi alla Scena  ")
                                                    .strong()
                                                    .size(12.5)
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(theme::UE5_PLAY_GREEN),
                                        )
                                        .clicked()
                                    {
                                        spawn_request = Some(meta.clone());
                                    }
                                    ui.separator();
                                });
                            });
                        });
                });
            });

        self.show_dragonvault_window = open;

        if let Some(id_str) = copy_id_request {
            ui_ctx.copy_text(id_str.clone());
            self.show_toast(&format!("DragonVault: copiato ContentId '{}'", id_str));
        }

        // Execute deferred actions cleanly outside borrow of `dragonvault_state`
        if let Some(meta) = spawn_request {
            let mut w = self.ctx.world.write();
            let mut e = Entity::new(format!("Vault_{}", meta.title));
            e.transform = Transform {
                position: glam::Vec3::new(0.0, 1.0, 0.0),
                ..Transform::default()
            };
            e.tags.insert(format!("dragonvault:{}", meta.id));
            e.tags.insert(format!("content_type:{}", meta.content_type));
            w.spawn(e);
            drop(w);
            self.project_dirty = true;
            self.show_toast(&format!("DragonVault: aggiunto '{}' ({}) alla scena", meta.title, meta.id));
        }

        if let Some(meta) = variant_request {
            if let Some(idx) = self.dragonvault_state.index.as_mut() {
                let mut v = meta.clone();
                let n = idx.len() + 1;
                v.id = format!("project.variant.{}.v{}", meta.content_type, n);
                v.title = format!("{} (Variant #{})", meta.title, n);
                v.base_asset_id = Some(meta.id.clone());
                v.source_provider = "project".to_string();
                if idx.upsert(v.clone()).is_ok() {
                    self.dragonvault_state.selected_asset_id = Some(v.id.clone());
                    self.show_toast(&format!("DragonVault: creata variante leggera '{}'", v.id));
                }
            }
        }
    }
}
