//! DragonVault — Universal Content Library Window (`app/panels/dragonvault_panel.rs`).
//!
//! Styled to match RedDragonEngine's UE5 Project Browser (`project_browser.rs`):
//! - Compact, centered window (never overflows vertically on 1080p/720p displays)
//! - Crisp, font-safe UE5 geometric icons (zero missing-emoji boxes) + category color dots
//! - 12+ distinct procedural 16:9 preview artwork styles (Beams, Fresnel Shells, Filaments,
//!   Vortexes, Element-Colored Flames, Embers, Volumetric Smoke/Steam, Ice Crystals, Shockwaves,
//!   RPG Skill Emblems, Audio Spectrums & Studio PBR Spheres)
//! - Right HD Asset Inspector with pinned primary CTA (`Aggiungi alla Scena`) & secondary actions.

use crate::{theme, ue5_panels, EditorApp};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Shape, Stroke, Vec2};
use engine_assets::dragonvault::{
    inspect_compatibility, open_default_dragonvault, register_user_local_inventory,
    resolve_selective_package_closure, ContentMetadata, DragonVaultIndex, UserCollections,
    VaultQuery, VaultSortOrder,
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
    pub(crate) license_filter: Option<String>,
    pub(crate) preview_wireframe: bool,
    pub(crate) preview_lighting_idx: usize,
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
        let proj_content = project_dir.join("Content");
        match open_default_dragonvault(Some(&proj_content)) {
            Ok(mut idx) => {
                // Mandato 33 WS05: Also register scanned USER_LOCAL 3D assets if an inventory cache exists.
                let inv_path =
                    std::path::Path::new("docs/benchmarks/mandato33/user_asset_inventory.json");
                let thumb_dir = std::path::Path::new("Saved/DDC/thumbnails");
                let mut user_added = 0usize;
                if let Ok(raw) = std::fs::read_to_string(inv_path) {
                    if let Ok(inv) = serde_json::from_str::<
                        engine_assets::import_manager::AssetDirectoryInventory,
                    >(&raw)
                    {
                        user_added = register_user_local_inventory(&mut idx, &inv, Some(thumb_dir));
                    }
                }
                self.status_note = format!(
                    "{} asset ({} user local) · {} tipi",
                    idx.len(),
                    user_added,
                    idx.type_registry.all_types().len()
                );
                self.index = Some(idx);
            }
            Err(e) => {
                self.status_note = format!("Errore scansione: {}", e);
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

/// Crisp geometric symbols supported natively by egui's built-in font (no tofu boxes).
fn category_glyph(cat: &str) -> &'static str {
    match cat {
        "VFX" => "✦",
        "Skills & Abilities" => "⚡",
        "Materials" => "◉",
        "Audio" | "Music" => "♪",
        "Blueprints" | "Scripts" => "❖",
        "Meshes" | "Props" => "▲",
        "Characters" => "◈",
        "Worlds" | "Environments" => "◎",
        "UI" => "▣",
        _ => "◆",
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

/// Resolves an elemental/thematic palette color from asset title/id/subcategory.
fn element_color(key: &str, fallback: Color32) -> Color32 {
    if key.contains("void")
        || key.contains("dark")
        || key.contains("shadow")
        || key.contains("abyss")
        || key.contains("arcane")
    {
        Color32::from_rgb(166, 86, 255)
    } else if key.contains("blue")
        || key.contains("cyan")
        || key.contains("plasma")
        || key.contains("frost")
        || key.contains("ice")
        || key.contains("cryo")
        || key.contains("lightning")
        || key.contains("volt")
    {
        Color32::from_rgb(72, 198, 255)
    } else if key.contains("blood")
        || key.contains("crimson")
        || key.contains("red")
        || key.contains("rage")
        || key.contains("berserk")
    {
        Color32::from_rgb(236, 62, 74)
    } else if key.contains("poison")
        || key.contains("acid")
        || key.contains("emerald")
        || key.contains("heal")
        || key.contains("nature")
        || key.contains("wind")
    {
        Color32::from_rgb(66, 222, 132)
    } else if key.contains("gold")
        || key.contains("holy")
        || key.contains("solar")
        || key.contains("radiant")
        || key.contains("light")
    {
        Color32::from_rgb(255, 206, 74)
    } else if key.contains("fire")
        || key.contains("flame")
        || key.contains("ember")
        || key.contains("lava")
        || key.contains("burn")
        || key.contains("inferno")
        || key.contains("magma")
    {
        Color32::from_rgb(255, 124, 38)
    } else if key.contains("smoke")
        || key.contains("steam")
        || key.contains("fog")
        || key.contains("dust")
        || key.contains("mist")
    {
        Color32::from_rgb(176, 190, 210)
    } else {
        fallback
    }
}

/// Draws a sleek Project Browser–style sidebar tab with colored geometric icon & right count pill.
fn draw_vault_sidebar_tab(
    ui: &mut egui::Ui,
    glyph: &str,
    label: &str,
    count: usize,
    accent: Color32,
    active: bool,
) -> bool {
    let desired = Vec2::new(ui.available_width(), 26.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let bg = if active {
        Color32::from_rgb(28, 66, 114)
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
        Pos2::new(rect.left() + 12.0, rect.center().y),
        Align2::CENTER_CENTER,
        glyph,
        FontId::proportional(11.5),
        accent,
    );
    p.text(
        Pos2::new(rect.left() + 24.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.2),
        if active {
            Color32::WHITE
        } else {
            Color32::from_rgb(198, 206, 220)
        },
    );
    // Right count pill
    let count_str = count.to_string();
    let pill_w = (count_str.len() as f32 * 6.2 + 10.0).max(20.0);
    let pill_rect = Rect::from_center_size(
        Pos2::new(rect.right() - pill_w * 0.5 - 5.0, rect.center().y),
        Vec2::new(pill_w, 15.0),
    );
    p.rect_filled(
        pill_rect,
        Rounding::same(7.5),
        if active {
            accent.linear_multiply(0.38)
        } else {
            Color32::from_rgb(36, 41, 52)
        },
    );
    p.text(
        pill_rect.center(),
        Align2::CENTER_CENTER,
        count_str,
        FontId::proportional(9.2),
        if active {
            Color32::WHITE
        } else {
            Color32::from_rgb(154, 164, 182)
        },
    );
    resp.clicked()
}

/// Paints rich, diverse 16:9 procedural preview artwork tailored to each asset's exact archetype & element.
fn paint_asset_thumbnail(p: &egui::Painter, rect: Rect, meta: &ContentMetadata, large: bool) {
    // Mandato 33 WS05: Lazy real PNG thumbnail loading for all 3D models & PBR packs
    // (never substitute procedural spheres when a real rendered thumbnail exists on disk).
    if let Some(thumb_name) = meta.thumbnail.as_ref() {
        let candidate_path = meta
            .install_location
            .as_ref()
            .map(|folder| folder.join(thumb_name))
            .filter(|path| path.is_file())
            .or_else(|| {
                let ddc = std::path::Path::new("Saved/DDC/thumbnails").join(thumb_name);
                if ddc.is_file() {
                    Some(ddc)
                } else {
                    None
                }
            });
        if let Some(path) = candidate_path {
            let max_dim = if large { 320 } else { 192 };
            let key = egui::Id::new(("dragonvault_real_thumb", &path, &meta.content_hash, max_dim));
            let texture = p
                .ctx()
                .data(|data| data.get_temp::<egui::TextureHandle>(key))
                .or_else(|| {
                    let pixels = image::open(&path)
                        .ok()?
                        .thumbnail(max_dim, max_dim)
                        .into_rgba8();
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [pixels.width() as usize, pixels.height() as usize],
                        &pixels,
                    );
                    let handle = p.ctx().load_texture(
                        path.to_string_lossy(),
                        image,
                        egui::TextureOptions::LINEAR,
                    );
                    p.ctx()
                        .data_mut(|data| data.insert_temp(key, handle.clone()));
                    Some(handle)
                });
            if let Some(texture) = texture {
                let size = texture.size_vec2();
                let scale = (rect.width() / size.x).min(rect.height() / size.y);
                p.rect_filled(rect, 4.0, Color32::from_gray(20));
                p.image(
                    texture.id(),
                    Rect::from_center_size(rect.center(), size * scale),
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::WHITE,
                );
                return;
            }
        }
    }
    let cat_col = category_color(&meta.category);
    let key = format!(
        "{} {} {} {}",
        meta.title,
        meta.id,
        meta.subcategory,
        meta.tags.join(" ")
    )
    .to_lowercase();
    let col = element_color(&key, cat_col);
    let h = hash_str(&meta.id);
    let rounding = Rounding::same(if large { 6.0 } else { 4.0 });

    // 1. Subtle themed dark studio backdrop
    let top_col = Color32::from_rgb(
        (14 + (col.r() / 16)).min(34),
        (17 + (col.g() / 16)).min(36),
        (24 + (col.b() / 14)).min(48),
    );
    p.rect_filled(rect, rounding, Color32::from_rgb(10, 12, 17));
    p.rect_filled(
        Rect::from_min_max(
            rect.min,
            Pos2::new(rect.right(), rect.top() + rect.height() * 0.62),
        ),
        Rounding {
            nw: rounding.nw,
            ne: rounding.ne,
            sw: 0.0,
            se: 0.0,
        },
        top_col,
    );

    // Subtle perspective grid on lower floor
    let horizon = rect.top() + rect.height() * 0.70;
    let grid_col = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 24);
    for i in 1..=2 {
        let y = horizon + (rect.bottom() - horizon) * (i as f32 / 2.6);
        p.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0_f32, grid_col),
        );
    }

    let cx = rect.center().x;
    let cy = rect.center().y - rect.height() * 0.03;
    let min_dim = rect.width().min(rect.height());

    // 2. Diverse 12-Archetype Procedural Art Dispatcher
    if key.contains("beam") || key.contains("laser") || key.contains("ray") {
        // Archetype 1: Diagonal/Horizontal Energy Beam with lens flare
        let a = Pos2::new(rect.left() + rect.width() * 0.12, cy + min_dim * 0.20);
        let b = Pos2::new(rect.right() - rect.width() * 0.12, cy - min_dim * 0.20);
        p.line_segment(
            [a, b],
            Stroke::new(
                min_dim * 0.34,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 44),
            ),
        );
        p.line_segment(
            [a, b],
            Stroke::new(
                min_dim * 0.16,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 190),
            ),
        );
        p.line_segment([a, b], Stroke::new(min_dim * 0.06, Color32::WHITE));
        p.circle_filled(
            a,
            min_dim * 0.16,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 140),
        );
        p.circle_filled(a, min_dim * 0.08, Color32::WHITE);
        p.circle_filled(
            b,
            min_dim * 0.11,
            Color32::from_rgba_unmultiplied(255, 255, 255, 200),
        );
    } else if key.contains("shell")
        || key.contains("rim")
        || key.contains("shield")
        || key.contains("barrier")
        || key.contains("aura")
    {
        // Archetype 2: Translucent Fresnel Forcefield Dome / Rim Shell
        let r = min_dim * 0.33;
        let c = Pos2::new(cx, cy + min_dim * 0.02);
        p.circle_filled(
            c,
            r * 1.18,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 28),
        );
        p.circle_filled(
            c,
            r,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 42),
        );
        p.circle_stroke(c, r, Stroke::new(2.4_f32, col));
        p.circle_stroke(
            c,
            r * 0.78,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 110)),
        );
        // Geodesic hexagon inside shell
        let hex: Vec<Pos2> = (0..6)
            .map(|i| {
                let ang = i as f32 * std::f32::consts::TAU / 6.0 - 0.52;
                Pos2::new(c.x + ang.cos() * r * 0.58, c.y + ang.sin() * r * 0.58)
            })
            .collect();
        p.add(Shape::closed_line(
            hex,
            Stroke::new(1.1_f32, Color32::from_rgba_unmultiplied(210, 240, 255, 150)),
        ));
        p.circle_filled(c, r * 0.16, Color32::WHITE);
    } else if key.contains("filament")
        || key.contains("ribbon")
        || key.contains("trail")
        || key.contains("slash")
    {
        // Archetype 3: Sweeping Energy Filaments / Slash Ribbon
        let w = rect.width() * 0.36;
        let h_s = min_dim * 0.28;
        for (off, width, alpha) in [(-4.0_f32, 4.2_f32, 75u8), (0.0, 2.6, 215), (3.5, 1.3, 255)] {
            let pts = [
                Pos2::new(cx - w, cy + h_s + off),
                Pos2::new(cx - w * 0.3, cy - h_s * 1.1 + off),
                Pos2::new(cx + w * 0.3, cy + h_s * 0.9 + off),
                Pos2::new(cx + w, cy - h_s + off),
            ];
            let c_l = if alpha == 255 {
                Color32::WHITE
            } else {
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), alpha)
            };
            p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                pts,
                false,
                Color32::TRANSPARENT,
                Stroke::new(width, c_l),
            ));
        }
    } else if key.contains("vortex")
        || key.contains("swirl")
        || key.contains("spiral")
        || key.contains("portal")
        || key.contains("tornado")
    {
        // Archetype 4: Concentric Tilted Vortex Spiral
        let r = min_dim * 0.34;
        let c = Pos2::new(cx, cy);
        p.circle_filled(
            c,
            r * 1.25,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 32),
        );
        for arm in 0..3 {
            let base_ang = arm as f32 * std::f32::consts::TAU / 3.0;
            let mut pts = Vec::with_capacity(14);
            for step in 0..14 {
                let t = step as f32 / 13.0;
                let ang = base_ang + t * 3.8;
                let rad = r * (0.12 + t * 0.95);
                pts.push(Pos2::new(
                    c.x + ang.cos() * rad * 1.25,
                    c.y + ang.sin() * rad * 0.68,
                ));
            }
            p.add(Shape::line(pts, Stroke::new(1.8_f32, col)));
        }
        p.circle_filled(c, r * 0.22, Color32::WHITE);
    } else if key.contains("smoke")
        || key.contains("steam")
        || key.contains("fog")
        || key.contains("mist")
        || key.contains("cloud")
    {
        // Archetype 5: Volumetric Smoke / Steam Plumes (with crisp rim for Cel Smoke)
        let r = min_dim * 0.22;
        let cel = key.contains("cel");
        let puffs = [
            (-0.78, 0.22, 0.88, 72u8),
            (0.74, 0.24, 0.82, 72),
            (-0.34, -0.08, 1.05, 118),
            (0.34, -0.02, 0.98, 112),
            (0.0, -0.32, 0.92, 145),
        ];
        for (dx, dy, sr, a) in puffs {
            let pc = Pos2::new(cx + dx * r, cy + dy * r + min_dim * 0.06);
            p.circle_filled(
                pc,
                r * sr,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), a),
            );
            if cel {
                p.circle_stroke(
                    pc,
                    r * sr,
                    Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(235, 242, 255, 180)),
                );
            }
        }
    } else if key.contains("ember")
        || key.contains("spark")
        || key.contains("ash")
        || key.contains("dust")
    {
        // Archetype 6: Glowing Floating Embers & Diagonal Spark Streaks
        let span_x = rect.width() * 0.72;
        let span_y = rect.height() * 0.62;
        for i in 0..10u32 {
            let px = rect.left()
                + rect.width() * 0.14
                + (((h.wrapping_mul(i + 3) ^ (i * 97)) % 100) as f32 / 100.0) * span_x;
            let py = rect.top()
                + rect.height() * 0.16
                + (((h.wrapping_add(i * 61)) % 100) as f32 / 100.0) * span_y;
            let sz = if i % 3 == 0 { 3.4 } else { 2.0 };
            p.circle_filled(
                Pos2::new(px, py),
                sz * 2.2,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 55),
            );
            p.circle_filled(Pos2::new(px, py), sz, Color32::from_rgb(255, 238, 176));
            if i % 2 == 0 {
                p.line_segment(
                    [Pos2::new(px, py), Pos2::new(px - 6.0, py + 7.0)],
                    Stroke::new(1.2_f32, col),
                );
            }
        }
    } else if key.contains("fire")
        || key.contains("flame")
        || key.contains("inferno")
        || key.contains("lava")
        || key.contains("burn")
    {
        // Archetype 7: Element-Colored Multi-Tongue Flame (Orange / Blue Plasma / Dark Void)
        let r = min_dim * 0.29;
        let base = Pos2::new(cx, cy + min_dim * 0.12);
        let is_void = key.contains("void") || key.contains("dark");
        p.circle_filled(
            base,
            r * 1.4,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 40),
        );
        // Pointed flame silhouette
        let flame_outer = vec![
            Pos2::new(base.x - r * 0.85, base.y + r * 0.25),
            Pos2::new(base.x - r * 0.62, base.y - r * 0.48),
            Pos2::new(base.x, base.y - r * 1.28),
            Pos2::new(base.x + r * 0.62, base.y - r * 0.48),
            Pos2::new(base.x + r * 0.85, base.y + r * 0.25),
            Pos2::new(base.x, base.y + r * 0.55),
        ];
        p.add(Shape::convex_polygon(
            flame_outer,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 205),
            Stroke::NONE,
        ));
        let inner_col = if is_void {
            Color32::from_rgb(28, 10, 46)
        } else {
            Color32::from_rgb(255, 246, 206)
        };
        let flame_inner = vec![
            Pos2::new(base.x - r * 0.42, base.y + r * 0.16),
            Pos2::new(base.x, base.y - r * 0.72),
            Pos2::new(base.x + r * 0.42, base.y + r * 0.16),
            Pos2::new(base.x, base.y + r * 0.36),
        ];
        p.add(Shape::convex_polygon(
            flame_inner,
            inner_col,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 120)),
        ));
    } else if key.contains("plasma")
        || key.contains("arc")
        || key.contains("lightning")
        || key.contains("shock")
        || key.contains("volt")
    {
        // Archetype 8: Electric Lightning / Plasma Arc Core
        let r = min_dim * 0.26;
        let c = Pos2::new(cx, cy);
        p.circle_filled(
            c,
            r * 1.45,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 38),
        );
        p.circle_stroke(c, r * 1.05, Stroke::new(1.3_f32, col));
        p.circle_filled(c, r * 0.52, col);
        p.circle_filled(c, r * 0.24, Color32::WHITE);
        let bolt = vec![
            Pos2::new(c.x - r * 1.85, c.y + r * 0.22),
            Pos2::new(c.x - r * 1.05, c.y - r * 0.36),
            Pos2::new(c.x - r * 0.42, c.y + r * 0.14),
            c,
            Pos2::new(c.x + r * 0.55, c.y - r * 0.30),
            Pos2::new(c.x + r * 1.15, c.y + r * 0.28),
            Pos2::new(c.x + r * 1.85, c.y - r * 0.20),
        ];
        p.add(Shape::line(
            bolt,
            Stroke::new(1.8_f32, Color32::from_rgb(206, 244, 255)),
        ));
    } else if key.contains("ice")
        || key.contains("frost")
        || key.contains("cryo")
        || key.contains("crystal")
        || key.contains("water")
    {
        // Archetype 9: Faceted Crystal / Frost Shards
        let r = min_dim * 0.33;
        let c = Pos2::new(cx, cy);
        p.circle_filled(
            c,
            r * 1.25,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 36),
        );
        let shard = vec![
            Pos2::new(c.x, c.y - r),
            Pos2::new(c.x + r * 0.52, c.y - r * 0.12),
            Pos2::new(c.x + r * 0.32, c.y + r * 0.85),
            Pos2::new(c.x - r * 0.32, c.y + r * 0.85),
            Pos2::new(c.x - r * 0.52, c.y - r * 0.12),
        ];
        p.add(Shape::convex_polygon(
            shard,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 165),
            Stroke::new(1.4_f32, Color32::from_rgb(220, 248, 255)),
        ));
        p.line_segment(
            [Pos2::new(c.x, c.y - r), Pos2::new(c.x, c.y + r * 0.85)],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 160)),
        );
    } else if key.contains("explosion")
        || key.contains("blast")
        || key.contains("impact")
        || key.contains("nova")
        || key.contains("burst")
    {
        // Archetype 10: Concentric Shockwave Blast
        let r = min_dim * 0.34;
        let c = Pos2::new(cx, cy);
        p.circle_stroke(
            c,
            r * 1.12,
            Stroke::new(
                1.4_f32,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 110),
            ),
        );
        p.circle_stroke(c, r * 0.78, Stroke::new(2.2_f32, col));
        p.circle_filled(
            c,
            r * 0.44,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 200),
        );
        p.circle_filled(c, r * 0.22, Color32::WHITE);
        for i in 0..8 {
            let ang = i as f32 * std::f32::consts::TAU / 8.0;
            p.line_segment(
                [
                    Pos2::new(c.x + ang.cos() * r * 0.5, c.y + ang.sin() * r * 0.5),
                    Pos2::new(c.x + ang.cos() * r * 1.25, c.y + ang.sin() * r * 1.25),
                ],
                Stroke::new(1.3_f32, Color32::from_rgba_unmultiplied(255, 232, 160, 175)),
            );
        }
    } else if meta.category == "Skills & Abilities" {
        // Archetype 11: RPG Skill Emblem (varied rune geometry per hash)
        let r = min_dim * 0.32;
        let c = Pos2::new(cx, cy);
        p.circle_filled(
            c,
            r * 1.30,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 34),
        );
        p.circle_stroke(c, r, Stroke::new(2.0_f32, col));
        let sides = 3 + (h % 4) as usize; // triangle, diamond, pentagon, hexagon
        let poly: Vec<Pos2> = (0..sides)
            .map(|i| {
                let ang =
                    i as f32 * std::f32::consts::TAU / sides as f32 - std::f32::consts::FRAC_PI_2;
                Pos2::new(c.x + ang.cos() * r * 0.72, c.y + ang.sin() * r * 0.72)
            })
            .collect();
        p.add(Shape::convex_polygon(
            poly,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 155),
            Stroke::new(1.3_f32, Color32::WHITE),
        ));
        p.circle_filled(c, r * 0.20, Color32::WHITE);
    } else if meta.category == "Audio" || meta.category == "Music" {
        // Archetype 12: Multi-bar Audio Spectrum
        let bars = 13usize;
        let span = rect.width() * 0.66;
        let bw = (span / bars as f32) * 0.62;
        let start_x = cx - span * 0.5;
        for i in 0..bars {
            let phase = ((h.wrapping_add(i as u32 * 41)) % 100) as f32 / 100.0;
            let env = 1.0 - ((i as f32 / (bars - 1) as f32) - 0.5).abs() * 1.3;
            let bh = (min_dim * 0.56 * (0.22 + phase * 0.78) * env.max(0.25)).max(5.0);
            let x = start_x + i as f32 * (span / bars as f32);
            let br = Rect::from_center_size(Pos2::new(x + bw * 0.5, cy), Vec2::new(bw, bh));
            p.rect_filled(br, Rounding::same(2.0), col);
        }
    } else {
        // Archetype 13: Studio PBR Material Sphere with orbital highlight ring
        let r = min_dim * 0.29;
        let sc = Pos2::new(cx, cy + min_dim * 0.02);
        p.circle_filled(
            Pos2::new(cx, horizon + min_dim * 0.05),
            r * 0.85,
            Color32::from_rgba_unmultiplied(0, 0, 0, 125),
        );
        p.circle_filled(
            sc,
            r * 1.24,
            Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 32),
        );
        p.circle_filled(sc, r, col.linear_multiply(0.42));
        p.circle_filled(
            Pos2::new(sc.x - r * 0.14, sc.y - r * 0.14),
            r * 0.78,
            col.linear_multiply(0.84),
        );
        p.circle_filled(
            Pos2::new(sc.x - r * 0.30, sc.y - r * 0.30),
            r * 0.24,
            Color32::from_rgba_unmultiplied(255, 255, 255, 215),
        );
        p.circle_stroke(
            sc,
            r,
            Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 78)),
        );
    }

    // 3. Bottom accent line + outer border
    let strip = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 2.0), rect.max);
    p.rect_filled(
        strip,
        Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: rounding.sw,
            se: rounding.se,
        },
        col,
    );
    p.rect_stroke(
        rect,
        rounding,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22)),
    );

    if large {
        let badge_txt = format!(
            "{}  {} · {}",
            category_glyph(&meta.category),
            meta.category,
            meta.source_provider.to_uppercase()
        );
        let badge_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 8.0, rect.top() + 8.0),
            Vec2::new(
                (badge_txt.len() as f32 * 5.8 + 14.0).min(rect.width() - 16.0),
                19.0,
            ),
        );
        p.rect_filled(
            badge_rect,
            Rounding::same(4.0),
            Color32::from_rgba_unmultiplied(12, 15, 22, 208),
        );
        p.rect_stroke(
            badge_rect,
            Rounding::same(4.0),
            Stroke::new(1.0_f32, col.linear_multiply(0.8)),
        );
        p.text(
            badge_rect.left_center() + Vec2::new(7.0, 0.0),
            Align2::LEFT_CENTER,
            badge_txt,
            FontId::proportional(9.8),
            Color32::WHITE,
        );
    }
}

/// Draws a compact, crisp Project Browser–style visual card for a DragonVault asset.
fn draw_vault_grid_card(
    ui: &mut egui::Ui,
    meta: &ContentMetadata,
    selected: bool,
    is_fav: bool,
    card_w: f32,
) -> (bool, bool, bool) {
    let key = format!("{} {} {}", meta.title, meta.id, meta.subcategory).to_lowercase();
    let accent = element_color(&key, category_color(&meta.category));
    let card_h = 142.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
    let hovered = resp.hovered();

    let bg = if selected {
        Color32::from_rgb(28, 40, 60)
    } else if hovered {
        Color32::from_rgb(27, 32, 42)
    } else {
        Color32::from_rgb(20, 23, 30)
    };
    let border = if selected {
        Stroke::new(1.8_f32, accent)
    } else if hovered {
        Stroke::new(1.2_f32, accent.linear_multiply(0.75))
    } else {
        Stroke::new(1.0_f32, Color32::from_rgb(42, 48, 60))
    };

    let p = ui.painter_at(rect);
    p.rect_filled(rect, Rounding::same(6.0), bg);

    // Compact 16:9 Procedural Preview Thumbnail
    let thumb_rect = Rect::from_min_size(
        rect.min + Vec2::new(5.0, 5.0),
        Vec2::new(card_w - 10.0, 74.0),
    );
    paint_asset_thumbnail(&p, thumb_rect, meta, false);

    // Top-right category pill on thumbnail
    let pill_w = (meta.category.len() as f32 * 5.3 + 12.0).min(thumb_rect.width() * 0.56);
    let pill_rect = Rect::from_min_size(
        Pos2::new(thumb_rect.right() - pill_w - 4.0, thumb_rect.top() + 4.0),
        Vec2::new(pill_w, 15.0),
    );
    p.rect_filled(
        pill_rect,
        Rounding::same(3.0),
        Color32::from_rgba_unmultiplied(12, 15, 22, 200),
    );
    p.rect_stroke(
        pill_rect,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, accent.linear_multiply(0.75)),
    );
    p.text(
        pill_rect.center(),
        Align2::CENTER_CENTER,
        &meta.category,
        FontId::proportional(8.8),
        Color32::WHITE,
    );

    // Top-left clickable favorite star badge
    let star_rect = Rect::from_min_size(
        Pos2::new(thumb_rect.left() + 4.0, thumb_rect.top() + 4.0),
        Vec2::new(18.0, 16.0),
    );
    let star_resp = ui.interact(
        star_rect,
        ui.id().with(("dv_star", &meta.id)),
        Sense::click(),
    );
    p.rect_filled(
        star_rect,
        Rounding::same(3.0),
        if star_resp.hovered() {
            Color32::from_rgba_unmultiplied(40, 46, 60, 225)
        } else {
            Color32::from_rgba_unmultiplied(12, 15, 22, 195)
        },
    );
    p.text(
        star_rect.center(),
        Align2::CENTER_CENTER,
        if is_fav { "★" } else { "☆" },
        FontId::proportional(10.8),
        if is_fav {
            Color32::from_rgb(255, 208, 64)
        } else {
            Color32::from_rgb(176, 184, 198)
        },
    );

    // Title
    let max_title_chars = ((card_w - 16.0) / 6.8) as usize;
    let title_disp = if meta.title.chars().count() > max_title_chars && max_title_chars > 3 {
        format!(
            "{}…",
            meta.title
                .chars()
                .take(max_title_chars - 1)
                .collect::<String>()
        )
    } else {
        meta.title.clone()
    };
    p.text(
        Pos2::new(rect.left() + 7.0, thumb_rect.bottom() + 11.0),
        Align2::LEFT_CENTER,
        title_disp,
        FontId::proportional(11.6),
        Color32::WHITE,
    );

    // Short description
    let max_desc_chars = ((card_w - 16.0) / 5.5) as usize;
    let desc_disp = if meta.short_description.chars().count() > max_desc_chars && max_desc_chars > 3
    {
        format!(
            "{}…",
            meta.short_description
                .chars()
                .take(max_desc_chars - 1)
                .collect::<String>()
        )
    } else {
        meta.short_description.clone()
    };
    p.text(
        Pos2::new(rect.left() + 7.0, thumb_rect.bottom() + 27.0),
        Align2::LEFT_CENTER,
        desc_disp,
        FontId::proportional(9.5),
        Color32::from_rgb(158, 168, 184),
    );

    // Footer strip
    let foot_y = rect.bottom() - 10.0;
    let prov_lbl = if meta.base_asset_id.is_some() {
        "VARIANT"
    } else {
        meta.source_provider.as_str()
    };
    p.text(
        Pos2::new(rect.left() + 7.0, foot_y),
        Align2::LEFT_CENTER,
        format!(
            "v{}.{}.{} · {}",
            meta.version.major,
            meta.version.minor,
            meta.version.patch,
            format_bytes(meta.size_bytes)
        ),
        FontId::proportional(9.0),
        Color32::from_rgb(122, 134, 152),
    );
    p.text(
        Pos2::new(rect.right() - 7.0, foot_y),
        Align2::RIGHT_CENTER,
        prov_lbl.to_uppercase(),
        FontId::proportional(8.8),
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
        let (t, frame) = ue5_panels::animate_window_open(
            ui_ctx,
            "dragonvault_window",
            self.show_dragonvault_window,
        );
        if !self.show_dragonvault_window {
            return;
        }
        let proj_dir = self.current_project.project_dir();
        self.dragonvault_state.ensure_loaded(&proj_dir);

        // Compact, centered Project Browser proportions (never fills 100% vertical height!)
        let scr = ui_ctx.screen_rect();
        let win_w = (scr.width() * 0.78)
            .clamp(840.0, 1080.0)
            .min(scr.width() - 48.0);
        let win_h = (scr.height() * 0.74)
            .clamp(480.0, 595.0)
            .min(scr.height() - 88.0);

        let mut open = self.show_dragonvault_window;
        let mut spawn_request: Option<ContentMetadata> = None;
        let mut variant_request: Option<ContentMetadata> = None;
        let mut copy_id_request: Option<String> = None;

        egui::Window::new("DragonVault — Universal Content Library")
            .id(egui::Id::new("dragonvault_window_v2"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_pos(Pos2::new(
                scr.center().x - win_w * 0.5,
                scr.center().y - win_h * 0.5,
            ))
            .default_size(Vec2::new(win_w, win_h))
            .max_size(Vec2::new(scr.width() - 60.0, (scr.height() * 0.80).clamp(500.0, 650.0)))
            .min_size(Vec2::new(780.0, 440.0))
            .frame(frame)
            .show(ui_ctx, |ui| {
                ui.multiply_opacity(t);

                // ─── TOP UE5 HEADER BAR (Project Browser Style) ───
                ui.horizontal(|ui| {
                    ui.colored_label(
                        theme::UE5_ACCENT,
                        RichText::new("◆ DRAGONVAULT").strong().size(14.5),
                    );
                    ui.label(
                        RichText::new("CONTENT LIBRARY")
                            .size(10.5)
                            .color(Color32::from_rgb(154, 164, 180)),
                    );
                    ui.separator();

                    ui.add_sized(
                        [195.0, 21.0],
                        egui::TextEdit::singleline(&mut self.dragonvault_state.search_text)
                            .hint_text("Cerca nome, ID, tag..."),
                    );
                    if !self.dragonvault_state.search_text.is_empty() && ui.small_button("✕").clicked() {
                        self.dragonvault_state.search_text.clear();
                    }

                    ui.separator();
                    for (label, prov) in [
                        ("Tutti", None),
                        ("Official", Some("official")),
                        ("Project", Some("project")),
                        ("User Local", Some("user_local")),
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
                                egui::Button::new(RichText::new(" ↻ Aggiorna ").size(11.0).color(Color32::WHITE))
                                    .fill(Color32::from_rgb(44, 52, 66)),
                            )
                            .on_hover_text("Riscansiona contenuti ufficiali, di progetto e pack installati")
                            .clicked()
                        {
                            self.dragonvault_state.reload(&proj_dir);
                        }
                        egui::ComboBox::from_id_salt("dv_sort")
                            .width(96.0)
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
                        ui.selectable_value(&mut self.dragonvault_state.view_mode, VaultViewMode::List, "≡ Lista");
                        ui.selectable_value(&mut self.dragonvault_state.view_mode, VaultViewMode::Grid, "▦ Griglia");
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
                    license_filter: self.dragonvault_state.license_filter.clone(),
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

                if self.dragonvault_state.selected_asset_id.is_none() {
                    if let Some(first) = items.first() {
                        self.dragonvault_state.selected_asset_id = Some(first.id.clone());
                    }
                }

                // ─── 3-ZONE COMPACT UE5 BODY (Project Browser Proportions) ───
                let avail = ui.available_size();
                let body_h = (avail.y - 2.0).max(340.0);
                let sidebar_w = 178.0;
                let right_w = 296.0;
                let center_w = (avail.x - sidebar_w - right_w - 24.0).max(300.0);

                ui.horizontal_top(|ui| {
                    // 1. LEFT UE5 CATEGORY SIDEBAR
                    egui::Frame::none()
                        .fill(Color32::from_rgb(18, 20, 26))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(7.0))
                        .show(ui, |ui| {
                            ui.vertical(|ui| {
                                ui.set_min_size(Vec2::new(sidebar_w - 14.0, body_h - 14.0));
                                ui.set_max_size(Vec2::new(sidebar_w - 14.0, body_h - 14.0));

                                ui.label(
                                    RichText::new("COLLEZIONI")
                                        .size(9.5)
                                        .strong()
                                        .color(Color32::from_rgb(132, 140, 156)),
                                );
                                ui.add_space(4.0);

                                let all_active = self.dragonvault_state.selected_category.is_none()
                                    && self.dragonvault_state.collection_filter == VaultCollectionFilter::All;
                                if draw_vault_sidebar_tab(ui, "◆", "Tutti", index.len(), theme::UE5_ACCENT, all_active) {
                                    self.dragonvault_state.selected_category = None;
                                    self.dragonvault_state.collection_filter = VaultCollectionFilter::All;
                                }
                                ui.add_space(2.0);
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
                                ui.add_space(2.0);
                                let rec_active = self.dragonvault_state.collection_filter == VaultCollectionFilter::Recent;
                                if draw_vault_sidebar_tab(
                                    ui,
                                    "◎",
                                    "Recenti",
                                    self.dragonvault_state.collections.recent_ids.len(),
                                    Color32::from_rgb(96, 186, 255),
                                    rec_active,
                                ) {
                                    self.dragonvault_state.collection_filter = VaultCollectionFilter::Recent;
                                    self.dragonvault_state.selected_category = None;
                                }

                                ui.add_space(8.0);
                                ui.separator();
                                ui.add_space(5.0);
                                ui.label(
                                    RichText::new("CATEGORIE")
                                        .size(9.5)
                                        .strong()
                                        .color(Color32::from_rgb(132, 140, 156)),
                                );
                                ui.add_space(4.0);

                                egui::ScrollArea::vertical()
                                    .id_salt("dv_cats_scroll")
                                    .max_height((body_h - 215.0).max(95.0))
                                    .show(ui, |ui| {
                                        for (cat, count) in &cat_counts {
                                            let sel = self.dragonvault_state.selected_category.as_deref() == Some(cat.as_str())
                                                && self.dragonvault_state.collection_filter == VaultCollectionFilter::All;
                                            if draw_vault_sidebar_tab(
                                                ui,
                                                category_glyph(cat),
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
                                            .size(9.2)
                                            .color(Color32::from_rgb(122, 134, 152)),
                                    );
                                    ui.small("• Doppio clic = Spawna");
                                    ui.small("• Selective Packaging");
                                    ui.label(
                                        RichText::new("VAULT INFO")
                                            .size(9.5)
                                            .strong()
                                            .color(Color32::from_rgb(132, 140, 156)),
                                    );
                                    ui.separator();
                                });
                            });
                        });

                    ui.add_space(6.0);

                    // 2. CENTER: VISUAL CATALOG GRID / LIST
                    ui.vertical(|ui| {
                        ui.set_min_width(center_w);
                        ui.set_max_width(center_w);
                        ui.horizontal(|ui| {
                            let title_txt = match self.dragonvault_state.collection_filter {
                                VaultCollectionFilter::Favorites => "★ PREFERITI".to_string(),
                                VaultCollectionFilter::Recent => "◎ USATI DI RECENTE".to_string(),
                                VaultCollectionFilter::All => self
                                    .dragonvault_state
                                    .selected_category
                                    .as_deref()
                                    .map(|c| format!("{} {}", category_glyph(c), c.to_uppercase()))
                                    .unwrap_or_else(|| "◆ CATALOGO CONTENUTI".to_string()),
                            };
                            ui.label(
                                RichText::new(title_txt)
                                    .size(10.5)
                                    .strong()
                                    .color(Color32::from_rgb(174, 184, 200)),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{} risultati", items.len()))
                                        .size(10.0)
                                        .color(Color32::from_rgb(138, 150, 168)),
                                );
                            });
                        });
                        ui.add_space(4.0);

                        egui::ScrollArea::vertical()
                            .id_salt("dv_items_scroll")
                            .max_height(body_h - 24.0)
                            .show(ui, |ui| {
                                if items.is_empty() {
                                    egui::Frame::none()
                                        .fill(Color32::from_rgb(20, 23, 30))
                                        .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                                        .rounding(Rounding::same(6.0))
                                        .inner_margin(egui::Margin::same(20.0))
                                        .show(ui, |ui| {
                                            ui.set_width(center_w - 48.0);
                                            ui.vertical_centered(|ui| {
                                                ui.label(RichText::new("Nessun contenuto trovato").strong().size(13.5).color(Color32::WHITE));
                                                ui.add_space(4.0);
                                                ui.label(
                                                    RichText::new("Prova a cambiare filtro, categoria o parola chiave di ricerca.")
                                                        .color(Color32::from_rgb(150, 160, 176)),
                                                );
                                            });
                                        });
                                } else if self.dragonvault_state.view_mode == VaultViewMode::Grid {
                                    let cols = if center_w >= 540.0 { 3 } else { 2 };
                                    let spacing = 8.0;
                                    let card_w = ((center_w - 14.0 - spacing * (cols as f32 - 1.0)) / cols as f32).max(152.0);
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
                                    for item in &items {
                                        let sel = self.dragonvault_state.selected_asset_id.as_deref() == Some(item.id.as_str());
                                        let fav = self.dragonvault_state.collections.favorites.contains(&item.id);
                                        let accent = category_color(&item.category);
                                        let row_bg = if sel {
                                            Color32::from_rgb(28, 40, 60)
                                        } else {
                                            Color32::from_rgb(21, 24, 31)
                                        };
                                        let row_border = if sel {
                                            Stroke::new(1.5_f32, accent)
                                        } else {
                                            Stroke::new(1.0_f32, Color32::from_rgb(42, 48, 60))
                                        };
                                        egui::Frame::none()
                                            .fill(row_bg)
                                            .stroke(row_border)
                                            .rounding(Rounding::same(5.0))
                                            .inner_margin(egui::Margin::same(6.0))
                                            .show(ui, |ui| {
                                                ui.set_min_width(center_w - 24.0);
                                                ui.horizontal(|ui| {
                                                    let (tr, tresp) = ui.allocate_exact_size(Vec2::new(72.0, 42.0), Sense::click());
                                                    paint_asset_thumbnail(&ui.painter_at(tr), tr, item, false);
                                                    if tresp.clicked() {
                                                        self.dragonvault_state.selected_asset_id = Some(item.id.clone());
                                                        self.dragonvault_state.collections.record_recent(&item.id);
                                                    }
                                                    if tresp.double_clicked() {
                                                        spawn_request = Some(item.clone());
                                                    }
                                                    ui.add_space(5.0);
                                                    ui.vertical(|ui| {
                                                        ui.horizontal(|ui| {
                                                            if ui
                                                                .selectable_label(sel, RichText::new(&item.title).strong().size(12.2).color(Color32::WHITE))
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
                                                                    ui.label(RichText::new(&item.category).size(8.8).color(Color32::WHITE));
                                                                });
                                                        });
                                                        ui.label(
                                                            RichText::new(&item.short_description)
                                                                .size(10.0)
                                                                .color(Color32::from_rgb(170, 180, 196)),
                                                        );
                                                    });
                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                        if ui
                                                            .add(
                                                                egui::Button::new(RichText::new(" ▶ Aggiungi ").color(Color32::WHITE).strong().size(10.0))
                                                                    .fill(theme::UE5_PLAY_GREEN),
                                                            )
                                                            .clicked()
                                                        {
                                                            spawn_request = Some(item.clone());
                                                        }
                                                        if ui
                                                            .small_button(if fav { "★" } else { "☆" })
                                                            .clicked()
                                                        {
                                                            self.dragonvault_state.collections.toggle_favorite(&item.id);
                                                        }
                                                    });
                                                });
                                            });
                                        ui.add_space(5.0);
                                    }
                                }
                            });
                    });

                    ui.add_space(6.0);

                    // 3. RIGHT: COMPACT HD ASSET INSPECTOR (Project Browser Right Panel Style)
                    egui::Frame::none()
                        .fill(Color32::from_rgb(20, 23, 30))
                        .stroke(Stroke::new(1.0_f32, theme::UE5_BORDER))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::same(8.0))
                        .show(ui, |ui| {
                            let inner_w = right_w - 18.0;
                            let inner_h = (body_h - 18.0).max(320.0);
                            ui.vertical(|ui| {
                                ui.set_min_size(Vec2::new(inner_w, inner_h));
                                ui.set_max_size(Vec2::new(inner_w, inner_h));

                                let Some(sel_id) = self.dragonvault_state.selected_asset_id.as_deref() else {
                                    ui.vertical_centered(|ui| {
                                        ui.add_space(70.0);
                                        ui.label(RichText::new("◆ Asset Inspector").strong().size(14.0).color(Color32::WHITE));
                                        ui.add_space(5.0);
                                        ui.label(
                                            RichText::new("Seleziona un asset dal catalogo per vedere anteprima, tag e dipendenze.")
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
                                let footer_h = 72.0;
                                let top_h = (inner_h - footer_h).max(200.0);

                                egui::ScrollArea::vertical()
                                    .id_salt("dv_inspector_scroll")
                                    .max_height(top_h)
                                    .show(ui, |ui| {
                                        ui.set_width(inner_w);

                                        // Compact HD 16:9 Preview Banner
                                        let (prev_rect, _) = ui.allocate_exact_size(Vec2::new(inner_w, 108.0), Sense::hover());
                                        paint_asset_thumbnail(&ui.painter_at(prev_rect), prev_rect, meta, true);

                                        ui.add_space(6.0);
                                        ui.label(RichText::new(&meta.title).strong().size(14.0).color(Color32::WHITE));
                                        ui.label(
                                            RichText::new(&meta.id)
                                                .monospace()
                                                .size(9.5)
                                                .color(Color32::from_rgb(116, 178, 246)),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(&meta.description)
                                                .size(10.5)
                                                .color(Color32::from_rgb(188, 196, 210)),
                                        );

                                        if !meta.tags.is_empty() {
                                            ui.add_space(6.0);
                                            ui.horizontal_wrapped(|ui| {
                                                for tag in meta.tags.iter().take(8) {
                                                    egui::Frame::none()
                                                        .fill(Color32::from_rgb(30, 36, 48))
                                                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(52, 62, 78)))
                                                        .rounding(Rounding::same(3.0))
                                                        .inner_margin(egui::Margin::symmetric(5.0, 1.5))
                                                        .show(ui, |ui| {
                                                            ui.label(RichText::new(format!("#{tag}")).size(9.2).color(Color32::from_rgb(206, 216, 232)));
                                                        });
                                                }
                                            });
                                        }

                                        ui.add_space(6.0);
                                        egui::Frame::none()
                                            .fill(Color32::from_rgb(16, 18, 24))
                                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(40, 46, 58)))
                                            .rounding(Rounding::same(5.0))
                                            .inner_margin(egui::Margin::same(6.0))
                                            .show(ui, |ui| {
                                                ui.set_width(inner_w - 14.0);
                                                ui.small(format!("Tipo: {}  ·  {}", meta.content_type, meta.subcategory));
                                                ui.small(format!(
                                                    "v{}.{}.{}  ·  {}  ·  {}",
                                                    meta.version.major,
                                                    meta.version.minor,
                                                    meta.version.patch,
                                                    meta.source_provider,
                                                    format_bytes(meta.size_bytes)
                                                ));
                                                let lic_col = if meta.license.contains("LICENSE_UNKNOWN") {
                                                    Color32::from_rgb(240, 176, 64)
                                                } else {
                                                    Color32::from_rgb(112, 218, 156)
                                                };
                                                ui.colored_label(
                                                    lic_col,
                                                    RichText::new(format!("Licenza: {}", meta.license)).size(9.5),
                                                );
                                                ui.horizontal(|ui| {
                                                    ui.checkbox(&mut self.dragonvault_state.preview_wireframe, "Wireframe");
                                                    let lights = ["Studio", "Daylight", "Night"];
                                                    let cur = lights[self.dragonvault_state.preview_lighting_idx % lights.len()];
                                                    if ui.small_button(format!("Luce: {cur}")).clicked() {
                                                        self.dragonvault_state.preview_lighting_idx =
                                                            (self.dragonvault_state.preview_lighting_idx + 1) % lights.len();
                                                    }
                                                });
                                                if let Some(base) = &meta.base_asset_id {
                                                    ui.colored_label(
                                                        Color32::from_rgb(112, 218, 156),
                                                        format!("◈ Variante di: {}", base),
                                                    );
                                                }
                                                if meta.tags.iter().any(|t| t == "dragonvault_collection") {
                                                    let installed = meta.external_refs.first().is_some_and(|r| {
                                                        engine_core::material_packs::resolve_engine_texture(std::path::Path::new(r))
                                                            .is_some_and(|p| p.is_file())
                                                    });
                                                    let (badge_col, badge_txt) = if installed {
                                                        (Color32::from_rgb(96, 214, 146), "PBR Maps: BaseColor 2K · Normal 2K · ORM 1K [Pronte]")
                                                    } else {
                                                        (Color32::from_rgb(245, 178, 66), "Texture non scaricate: esegui `engine-cli assets install`")
                                                    };
                                                    ui.colored_label(badge_col, RichText::new(badge_txt).size(9.5));
                                                }
                                            });

                                        ui.add_space(6.0);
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
                                                (Color32::from_rgb(240, 176, 64), "⚠ Verificare compatibilità")
                                            };
                                            egui::Frame::none()
                                                .fill(col.linear_multiply(0.16))
                                                .stroke(Stroke::new(1.0_f32, col.linear_multiply(0.75)))
                                                .rounding(Rounding::same(4.0))
                                                .inner_margin(egui::Margin::symmetric(7.0, 3.0))
                                                .show(ui, |ui| {
                                                    ui.set_width(inner_w - 14.0);
                                                    ui.colored_label(col, RichText::new(msg).size(10.0).strong());
                                                });
                                        }

                                        let closure = resolve_selective_package_closure(index, &[meta.id.clone()]);
                                        ui.add_space(5.0);
                                        ui.small(format!(
                                            "Packaging: {} asset ({}) · esclusi {}",
                                            closure.included_ids.len(),
                                            format_bytes(closure.total_included_bytes),
                                            closure.excluded_catalog_count
                                        ));
                                        for dep_id in &closure.included_ids {
                                            if dep_id != &meta.id {
                                                ui.label(
                                                    RichText::new(format!("  • {}", dep_id))
                                                        .size(9.2)
                                                        .monospace()
                                                        .color(accent),
                                                );
                                            }
                                        }
                                    });

                                // Pinned Bottom Action Footer (guaranteed visible without clipping!)
                                ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                                    ui.horizontal(|ui| {
                                        let btn_w = (inner_w - 10.0) / 3.0;
                                        if ui
                                            .add_sized(
                                                [btn_w, 24.0],
                                                egui::Button::new(RichText::new("+ Variante").size(10.0).color(Color32::WHITE))
                                                    .fill(Color32::from_rgb(44, 52, 68)),
                                            )
                                            .on_hover_text("Crea una variante leggera di progetto")
                                            .clicked()
                                        {
                                            variant_request = Some(meta.clone());
                                        }
                                        if ui
                                            .add_sized(
                                                [btn_w, 24.0],
                                                egui::Button::new(
                                                    RichText::new(if is_fav { "★ Salvato" } else { "☆ Preferito" })
                                                        .size(10.0)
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
                                                [btn_w, 24.0],
                                                egui::Button::new(RichText::new("⧉ Copia ID").size(10.0).color(Color32::WHITE))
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
                                            [inner_w, 29.0],
                                            egui::Button::new(
                                                RichText::new(if meta.tags.iter().any(|tag| tag == "pbr_material_pack") {
                                                    "Importa nel progetto"
                                                } else { "  ▶  Aggiungi alla Scena  " })
                                                    .strong()
                                                    .size(12.0)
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

        if let Some(meta) = spawn_request {
            if meta.tags.iter().any(|tag| tag == "pbr_material_pack") {
                let imported = engine_assets::dragonvault_materials::import_into_project(
                    &meta,
                    &self.current_project,
                );
                if imported.is_ok() {
                    self.current_project.invalidate_content_cache();
                    self.content_folders = self.current_project.list_content_folders();
                }
                match imported {
                    Ok(Some(material)) => {
                        let name = material.name.clone();
                        self.ctx.materials.write().insert(material);
                        let mut world = self.ctx.world.write();
                        if let Some(id) = self
                            .selected_entity
                            .filter(|&id| world.get(id).is_some_and(|e| e.mesh.is_some()))
                        {
                            self.ctx.undo.write().push_snapshot(&world);
                            world.get_mut(id).unwrap().material = Some(name.clone());
                        }
                        drop(world);
                        self.project_dirty = true;
                        self.show_toast(format!("Materiale importato: {name}"));
                    }
                    Ok(None) => self.show_toast(format!("Texture importata: {}", meta.title)),
                    Err(error) => self.show_toast(format!("Importazione DragonVault: {error:#}")),
                }
                return;
            }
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
            self.show_toast(&format!(
                "DragonVault: aggiunto '{}' ({}) alla scena",
                meta.title, meta.id
            ));
        }

        if let Some(meta) = variant_request {
            if meta.tags.iter().any(|tag| tag == "dragonvault_collection") {
                let n = self.dragonvault_state.index.as_ref().map_or(1, |i| i.len() + 1);
                let base_slug = meta.id.rsplit('.').next().unwrap_or("material");
                let vname = format!("{base_slug}_var_{n}");
                match engine_assets::dragonvault_materials::create_variant_in_project(
                    &meta,
                    &self.current_project,
                    &vname,
                ) {
                    Ok(mat) => {
                        let mat_name = mat.name.clone();
                        self.ctx.materials.write().insert(mat);
                        let mut world = self.ctx.world.write();
                        if let Some(id) = self
                            .selected_entity
                            .filter(|&id| world.get(id).is_some_and(|e| e.mesh.is_some()))
                        {
                            self.ctx.undo.write().push_snapshot(&world);
                            world.get_mut(id).unwrap().material = Some(mat_name.clone());
                        }
                        drop(world);
                        self.project_dirty = true;
                        self.show_toast(format!("Creata variante editabile di progetto: {mat_name}"));
                    }
                    Err(e) => self.show_toast(format!("Variante DragonVault: {e:#}")),
                }
            } else if let Some(idx) = self.dragonvault_state.index.as_mut() {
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
