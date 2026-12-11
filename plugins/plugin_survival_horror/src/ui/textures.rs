//! Lazy-Loaded Photorealistic Texture Cache for the Resident Evil Remake Inventory (`textures.rs`).
//! Loads project-local PNG artwork from `<project_content_dir>/SurvivalHorror/UI/textures/`
//! (e.g. `re_inv_frame.png`, `item_photo.png`, `item_handgun.png`, `item_knife.png`, `item_dagger.png`,
//! `item_ink_ribbon.png`, `item_key.png`, `item_green_herb.png`) into `egui::TextureHandle`s,
//! smoothly keying near-black backgrounds on item icons to alpha for seamless 3D-lit compositing.

use crate::RemakeItemKind;
use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Default)]
pub struct RemakeInvTexCache {
    pub loaded_dir: PathBuf,
    pub frame: Option<TextureHandle>,
    pub items: HashMap<&'static str, TextureHandle>,
}

const TEX_CACHE_ID: &str = "re_remake_inv_tex_cache_v1";

fn load_png_as_texture(
    ctx: &Context,
    key: &str,
    path: &Path,
    key_black_to_alpha: bool,
) -> Option<TextureHandle> {
    if !path.is_file() {
        return None;
    }
    let img = image::open(path).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let mut pixels = img.into_raw();
    if key_black_to_alpha {
        // Smooth luminance-to-alpha fade on near-black studio backgrounds so items float cleanly
        // over the dark recessed metallic inventory slots with zero boxy edges!
        for px in pixels.chunks_exact_mut(4) {
            let max_c = px[0].max(px[1]).max(px[2]);
            if max_c < 14 {
                px[3] = 0;
            } else if max_c < 38 {
                let t = (max_c - 14) as f32 / 24.0;
                px[3] = ((px[3] as f32) * t).round() as u8;
            }
        }
    }
    let color_img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &pixels);
    Some(ctx.load_texture(key, color_img, TextureOptions::LINEAR))
}

pub fn item_texture_key(kind: RemakeItemKind) -> Option<&'static str> {
    match kind {
        RemakeItemKind::Photo => Some("item_photo"),
        RemakeItemKind::Handgun => Some("item_handgun"),
        RemakeItemKind::CombatKnife => Some("item_knife"),
        RemakeItemKind::DefenseDagger => Some("item_dagger"),
        RemakeItemKind::InkRibbon => Some("item_ink_ribbon"),
        RemakeItemKind::MansionKey => Some("item_key"),
        RemakeItemKind::GreenHerb
        | RemakeItemKind::MixedHerbGG
        | RemakeItemKind::MixedHerbGR
        | RemakeItemKind::MixedHerbGB
        | RemakeItemKind::MixedHerbGGG
        | RemakeItemKind::MixedHerbGRB => Some("item_green_herb"),
        _ => None,
    }
}

/// Returns the cached texture pack for `content_dir/SurvivalHorror/UI/textures/`, loading once on demand.
pub fn get_or_load_textures(ctx: &Context, content_dir: &Path) -> RemakeInvTexCache {
    let tex_dir = content_dir
        .join("SurvivalHorror")
        .join("UI")
        .join("textures");
    let id = egui::Id::new(TEX_CACHE_ID);
    let existing: Option<RemakeInvTexCache> = ctx.data(|d| d.get_temp(id));
    if let Some(cache) = existing {
        if cache.loaded_dir == tex_dir {
            return cache;
        }
    }

    let find_img = |stem: &str| -> Option<PathBuf> {
        let png = tex_dir.join(format!("{}.png", stem));
        if png.is_file() {
            return Some(png);
        }
        let jpg = tex_dir.join(format!("{}.jpg", stem));
        if jpg.is_file() {
            return Some(jpg);
        }
        let webp = tex_dir.join(format!("{}.webp", stem));
        if webp.is_file() {
            return Some(webp);
        }
        None
    };

    let mut cache = RemakeInvTexCache {
        loaded_dir: tex_dir.clone(),
        frame: find_img("re_inv_frame")
            .and_then(|p| load_png_as_texture(ctx, "re_inv_frame_tex", &p, false)),
        items: HashMap::new(),
    };

    for key in [
        "item_photo",
        "item_handgun",
        "item_knife",
        "item_dagger",
        "item_ink_ribbon",
        "item_key",
        "item_green_herb",
    ] {
        if let Some(p) = find_img(key) {
            if let Some(tex) = load_png_as_texture(ctx, key, &p, true) {
                cache.items.insert(key, tex);
            }
        }
    }

    ctx.data_mut(|d| d.insert_temp(id, cache.clone()));
    cache
}
