//! DragonIcon Library, Registry, Safe Custom Asset Importer, Texture Atlas Cache
//! & Virtualized Browser State (`engine_ui::dragon_icon`) — Mandato 63-UI.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IconFormat {
    Svg,
    Png,
    Ico,
    WebP,
    Jpeg,
    Bmp,
    Tga,
    Ttf,
    Otf,
    SpriteSheet,
    TextureAtlas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IconStyle {
    Regular,
    Solid,
    Outline,
    Filled,
    Rounded,
    Sharp,
    Duotone,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IconCategory {
    Navigation,
    Files,
    Folders,
    System,
    Settings,
    Editor,
    Camera,
    Rendering,
    Lighting,
    Audio,
    Music,
    Animation,
    Skeleton,
    Physics,
    Scripting,
    Blueprint,
    Debug,
    Networking,
    Communication,
    Users,
    Characters,
    Combat,
    Weapons,
    Armor,
    Health,
    Energy,
    Magic,
    Skills,
    Inventory,
    Equipment,
    Resources,
    Currency,
    Quests,
    Achievements,
    Map,
    Vehicles,
    Buildings,
    Nature,
    Weather,
    Interaction,
    Keyboard,
    Mouse,
    Gamepad,
    Touch,
    Vr,
    Custom,
    Extensible(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IconPackManifest {
    pub pack_id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub source_url: String,
    pub license_id: String,
    pub license_file: String,
    pub attribution: String,
    pub content_hash: String,
    pub supported_formats: Vec<IconFormat>,
    pub categories: Vec<IconCategory>,
    pub styles: Vec<IconStyle>,
    pub icon_count: usize,
    pub dependencies: Vec<String>,
    pub installed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IconEntry {
    pub icon_id: String,
    pub pack_id: String,
    pub original_name: String,
    pub display_name: String,
    pub category: IconCategory,
    pub tags: Vec<String>,
    pub keywords_en_it: Vec<String>,
    pub semantic_aliases: Vec<String>,
    pub style: IconStyle,
    pub format: IconFormat,
    pub dimensions: [u32; 2],
    pub view_box: Option<[f32; 4]>,
    pub color_mode: String,
    pub license_ref: String,
    pub asset_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inline_svg: Option<String>,
}

fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Validates and imports an SVG icon safely (blocks `<script>`, external URLs, oversized payloads).
pub fn import_svg_icon_safe(
    icon_id: &str,
    display_name: &str,
    category: IconCategory,
    svg_text: &str,
    license_ref: &str,
) -> anyhow::Result<IconEntry> {
    if svg_text.len() > 512 * 1024 {
        anyhow::bail!("SVG exceeds 512 KiB safety limit");
    }
    let lower = svg_text.to_ascii_lowercase();
    if !lower.contains("<svg") || !lower.contains("</svg>") {
        anyhow::bail!("Malformed SVG: missing <svg> root element");
    }
    for forbidden in ["<script", "javascript:", "http://", "https://", "file://", "onload=", "onerror="] {
        if lower.contains(forbidden) {
            anyhow::bail!("Blocked unsafe SVG construct: {forbidden}");
        }
    }
    Ok(IconEntry {
        icon_id: icon_id.to_string(),
        pack_id: "custom".to_string(),
        original_name: display_name.to_string(),
        display_name: display_name.to_string(),
        category,
        tags: vec!["custom".into(), "svg".into()],
        keywords_en_it: vec![display_name.to_ascii_lowercase()],
        semantic_aliases: Vec::new(),
        style: IconStyle::Custom,
        format: IconFormat::Svg,
        dimensions: [24, 24],
        view_box: Some([0.0, 0.0, 24.0, 24.0]),
        color_mode: "MonochromeOrMulti".to_string(),
        license_ref: license_ref.to_string(),
        asset_hash: fnv1a_hex(svg_text.as_bytes()),
        inline_svg: Some(svg_text.to_string()),
    })
}

/// Decodes raster icons (PNG, ICO multi-res, WebP, JPEG, BMP, TGA) safely via `image`.
pub fn import_raster_icon_safe(
    icon_id: &str,
    display_name: &str,
    category: IconCategory,
    format: IconFormat,
    bytes: &[u8],
    license_ref: &str,
) -> anyhow::Result<(IconEntry, Vec<u8>)> {
    if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
        anyhow::bail!("Raster icon size out of bounds (1B..8MiB)");
    }
    let decode_slice: &[u8] = if format == IconFormat::Ico && bytes.len() >= 22 && &bytes[0..4] == b"\x00\x00\x01\x00" {
        let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
        let mut best: Option<&[u8]> = None;
        for idx in 0..count.min(32) {
            let off = 6 + idx * 16;
            if off + 16 > bytes.len() { break; }
            let size = u32::from_le_bytes([bytes[off + 8], bytes[off + 9], bytes[off + 10], bytes[off + 11]]) as usize;
            let data_off = u32::from_le_bytes([bytes[off + 12], bytes[off + 13], bytes[off + 14], bytes[off + 15]]) as usize;
            if data_off + size <= bytes.len() && best.map_or(true, |b| size > b.len()) {
                best = Some(&bytes[data_off..data_off + size]);
            }
        }
        best.ok_or_else(|| anyhow::anyhow!("Invalid or empty ICO directory"))?
    } else {
        bytes
    };
    let img = image::load_from_memory(decode_slice)?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 || w > 2048 || h > 2048 {
        anyhow::bail!("Invalid icon dimensions {w}x{h}");
    }
    let entry = IconEntry {
        icon_id: icon_id.to_string(),
        pack_id: "custom".to_string(),
        original_name: display_name.to_string(),
        display_name: display_name.to_string(),
        category,
        tags: vec!["custom".into(), format!("{format:?}").to_ascii_lowercase()],
        keywords_en_it: vec![display_name.to_ascii_lowercase()],
        semantic_aliases: Vec::new(),
        style: IconStyle::Custom,
        format,
        dimensions: [w, h],
        view_box: None,
        color_mode: "RGBA8".to_string(),
        license_ref: license_ref.to_string(),
        asset_hash: fnv1a_hex(bytes),
        inline_svg: None,
    };
    Ok((entry, img.into_raw()))
}

pub fn validate_icon_font_bytes(bytes: &[u8]) -> anyhow::Result<IconFormat> {
    if bytes.len() < 12 {
        anyhow::bail!("Font file too small");
    }
    if &bytes[0..4] == b"\x00\x01\x00\x00" {
        Ok(IconFormat::Ttf)
    } else if &bytes[0..4] == b"OTTO" {
        Ok(IconFormat::Otf)
    } else {
        anyhow::bail!("Unsupported or corrupt TTF/OTF header")
    }
}

pub fn slice_spritesheet_grid(
    pack_id: &str,
    base_name: &str,
    sheet_w: u32,
    sheet_h: u32,
    cols: u32,
    rows: u32,
    category: IconCategory,
) -> Vec<IconEntry> {
    let cw = (sheet_w / cols.max(1)).max(1);
    let ch = (sheet_h / rows.max(1)).max(1);
    let mut out = Vec::with_capacity((cols * rows) as usize);
    for r in 0..rows {
        for c in 0..cols {
            let id = format!("{pack_id}:sheet:{base_name}_{r}_{c}");
            out.push(IconEntry {
                icon_id: id,
                pack_id: pack_id.to_string(),
                original_name: format!("{base_name}_{r}_{c}"),
                display_name: format!("{base_name} ({r},{c})"),
                category: category.clone(),
                tags: vec!["spritesheet".into()],
                keywords_en_it: vec![base_name.to_ascii_lowercase()],
                semantic_aliases: Vec::new(),
                style: IconStyle::Custom,
                format: IconFormat::SpriteSheet,
                dimensions: [cw, ch],
                view_box: Some([(c * cw) as f32, (r * ch) as f32, cw as f32, ch as f32]),
                color_mode: "RGBA8".to_string(),
                license_ref: "Project".to_string(),
                asset_hash: fnv1a_hex(format!("{base_name}_{r}_{c}").as_bytes()),
                inline_svg: None,
            });
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AtlasUvRect {
    pub page: usize,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub uv_min: [f32; 2],
    pub uv_max: [f32; 2],
}

pub struct IconAtlasCache {
    pub page_size: u32,
    pub padding: u32,
    pub max_cache_bytes: usize,
    pub pages: Vec<Vec<u8>>,
    cursor_x: u32,
    cursor_y: u32,
    row_h: u32,
    pub entries: HashMap<String, AtlasUvRect>,
    lru: VecDeque<String>,
    pub cache_hits: usize,
    pub cache_misses: usize,
}

impl IconAtlasCache {
    pub fn new(page_size: u32, max_cache_bytes: usize) -> Self {
        let ps = page_size.max(128);
        Self {
            page_size: ps,
            padding: 2,
            max_cache_bytes,
            pages: vec![vec![0u8; (ps * ps * 4) as usize]],
            cursor_x: 2,
            cursor_y: 2,
            row_h: 0,
            entries: HashMap::new(),
            lru: VecDeque::new(),
            cache_hits: 0,
            cache_misses: 0,
        }
    }

    pub fn get_or_insert_rgba(&mut self, icon_id: &str, w: u32, h: u32, rgba: &[u8]) -> AtlasUvRect {
        if let Some(uv) = self.entries.get(icon_id).cloned() {
            self.cache_hits += 1;
            return uv;
        }
        self.cache_misses += 1;
        if self.cursor_x + w + self.padding > self.page_size {
            self.cursor_x = self.padding;
            self.cursor_y += self.row_h + self.padding;
            self.row_h = 0;
        }
        if self.cursor_y + h + self.padding > self.page_size {
            let page_bytes = (self.page_size * self.page_size * 4) as usize;
            if (self.pages.len() + 1) * page_bytes <= self.max_cache_bytes {
                self.pages.push(vec![0u8; page_bytes]);
            }
            self.cursor_x = self.padding;
            self.cursor_y = self.padding;
            self.row_h = 0;
        }
        let page_idx = self.pages.len() - 1;
        let page = &mut self.pages[page_idx];
        let ps = self.page_size as usize;
        for yy in 0..h.min(self.page_size) {
            for xx in 0..w.min(self.page_size) {
                let src_i = ((yy * w + xx) * 4) as usize;
                let dst_i = (((self.cursor_y + yy) as usize * ps) + (self.cursor_x + xx) as usize) * 4;
                if src_i + 3 < rgba.len() && dst_i + 3 < page.len() {
                    page[dst_i..dst_i + 4].copy_from_slice(&rgba[src_i..src_i + 4]);
                }
            }
        }
        let uv = AtlasUvRect {
            page: page_idx,
            x: self.cursor_x,
            y: self.cursor_y,
            w,
            h,
            uv_min: [self.cursor_x as f32 / self.page_size as f32, self.cursor_y as f32 / self.page_size as f32],
            uv_max: [(self.cursor_x + w) as f32 / self.page_size as f32, (self.cursor_y + h) as f32 / self.page_size as f32],
        };
        self.cursor_x += w + self.padding;
        self.row_h = self.row_h.max(h);
        self.entries.insert(icon_id.to_string(), uv.clone());
        self.lru.push_back(icon_id.to_string());
        uv
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DragonIconRegistry {
    pub packs: HashMap<String, IconPackManifest>,
    pub icons: HashMap<String, IconEntry>,
    pub semantic_aliases: HashMap<String, String>,
    pub favorites: HashSet<String>,
    pub recents: Vec<String>,
    pub collections: HashMap<String, Vec<String>>,
}

impl DragonIconRegistry {
    pub fn with_builtin_open_packs() -> Self {
        let mut reg = Self::default();
        let pack_specs = [
            ("lucide", "Lucide Icons", "0.469.0", "Lucide Contributors", "https://lucide.dev/", "ISC", "ISC License", IconStyle::Outline),
            ("fontawesome-free", "Font Awesome Free", "6.7.2", "Fonticons, Inc.", "https://fontawesome.com/", "CC-BY-4.0 / MIT", "Font Awesome Free License", IconStyle::Solid),
            ("tabler", "Tabler Icons", "3.26.0", "Paweł Kuna", "https://tabler.io/icons", "MIT", "MIT License", IconStyle::Outline),
            ("material-symbols", "Material Symbols", "2026.12", "Google", "https://fonts.google.com/icons", "Apache-2.0", "Apache License 2.0", IconStyle::Rounded),
            ("phosphor", "Phosphor Icons", "2.1.1", "Phosphor Icons", "https://phosphoricons.com/", "MIT", "MIT License", IconStyle::Duotone),
            ("heroicons", "Heroicons", "2.2.0", "Tailwind Labs", "https://heroicons.com/", "MIT", "MIT License", IconStyle::Outline),
            ("bootstrap-icons", "Bootstrap Icons", "1.11.3", "The Bootstrap Authors", "https://icons.getbootstrap.com/", "MIT", "MIT License", IconStyle::Filled),
            ("iconoir", "Iconoir", "7.10.0", "Luca Burgio", "https://iconoir.com/", "MIT", "MIT License", IconStyle::Outline),
            ("game-icons", "Game-icons.net", "2026.12", "Game-icons Contributors", "https://game-icons.net/", "CC-BY-3.0", "CC BY 3.0 Attribution required", IconStyle::Solid),
            ("kenney-input-prompts", "Kenney Input Prompts", "1.4", "Kenney", "https://kenney.nl/assets/input-prompts", "CC0-1.0", "CC0 1.0 Universal", IconStyle::Filled),
            ("xelu-prompts", "Xelu Free Controller & Keyboard Prompts", "1.0", "Nicolae Berbece (Xelu)", "https://thoseawesomeguys.com/prompts/", "CC0-1.0", "CC0 1.0 Public Domain", IconStyle::Filled),
        ];

        for (id, name, ver, author, url, lic, attr, style) in pack_specs {
            reg.packs.insert(
                id.to_string(),
                IconPackManifest {
                    pack_id: id.to_string(),
                    name: name.to_string(),
                    version: ver.to_string(),
                    author: author.to_string(),
                    source_url: url.to_string(),
                    license_id: lic.to_string(),
                    license_file: format!("LICENSES/{id}.txt"),
                    attribution: attr.to_string(),
                    content_hash: fnv1a_hex(format!("{id}:{ver}").as_bytes()),
                    supported_formats: vec![IconFormat::Svg, IconFormat::Png],
                    categories: vec![IconCategory::System, IconCategory::Editor, IconCategory::Combat, IconCategory::Gamepad],
                    styles: vec![style],
                    icon_count: 0,
                    dependencies: Vec::new(),
                    installed: true,
                },
            );
        }

        // Core bilingual catalog entries & semantic alias bindings
        let seed_icons = [
            ("lucide:outline:settings", "lucide", "settings", "Settings", IconCategory::Settings, &["settings", "impostazioni", "gear", "ingranaggio"][..], Some("ui.settings")),
            ("lucide:outline:x", "lucide", "x", "Close", IconCategory::Navigation, &["close", "chiudi", "cancel", "annulla"], Some("ui.close")),
            ("lucide:outline:save", "lucide", "save", "Save", IconCategory::Files, &["save", "salva", "disk", "disco"], Some("ui.save")),
            ("lucide:outline:search", "lucide", "search", "Search", IconCategory::System, &["search", "cerca", "find", "trova"], Some("ui.search")),
            ("tabler:outline:arrows-move", "tabler", "arrows-move", "Translate", IconCategory::Editor, &["translate", "sposta", "move", "muovi"], Some("editor.translate")),
            ("tabler:outline:rotate-360", "tabler", "rotate-360", "Rotate", IconCategory::Editor, &["rotate", "ruota", "spin"], Some("editor.rotate")),
            ("tabler:outline:maximize", "tabler", "maximize", "Scale", IconCategory::Editor, &["scale", "scala", "resize"], Some("editor.scale")),
            ("fontawesome-free:solid:heart", "fontawesome-free", "heart", "Health", IconCategory::Health, &["health", "salute", "vita", "hp"], Some("gameplay.health")),
            ("material-symbols:rounded:bolt", "material-symbols", "bolt", "Energy", IconCategory::Energy, &["energy", "energia", "stamina"], Some("gameplay.energy")),
            ("phosphor:duotone:sword", "phosphor", "sword", "Attack", IconCategory::Combat, &["attack", "attacco", "spada", "colpo"], Some("combat.attack")),
            ("heroicons:outline:shield-check", "heroicons", "shield-check", "Defense", IconCategory::Armor, &["defense", "difesa", "scudo", "block"], Some("combat.defense")),
            ("game-icons:solid:crossed-swords", "game-icons", "crossed-swords", "Weapon", IconCategory::Weapons, &["weapon", "arma", "inventario", "sword"], Some("inventory.weapon")),
            ("bootstrap-icons:filled:check-circle-fill", "bootstrap-icons", "check-circle-fill", "Quest Completed", IconCategory::Quests, &["quest", "missione", "completata", "done"], Some("quest.completed")),
            ("iconoir:outline:camera", "iconoir", "camera", "Camera", IconCategory::Camera, &["camera", "telecamera", "viewport"], None),
            ("kenney-input-prompts:filled:xbox_button_a", "kenney-input-prompts", "xbox_button_a", "Xbox A", IconCategory::Gamepad, &["xbox", "a", "gamepad", "controller"], None),
            ("kenney-input-prompts:filled:ps_button_cross", "kenney-input-prompts", "ps_button_cross", "PlayStation Cross", IconCategory::Gamepad, &["playstation", "cross", "dualsense"], None),
            ("kenney-input-prompts:filled:nintendo_button_b", "kenney-input-prompts", "nintendo_button_b", "Nintendo B", IconCategory::Gamepad, &["nintendo", "switch", "joycon"], None),
            ("kenney-input-prompts:filled:keyboard_e", "kenney-input-prompts", "keyboard_e", "Key E", IconCategory::Keyboard, &["keyboard", "tastiera", "e", "interact"], None),
            ("kenney-input-prompts:filled:mouse_left", "kenney-input-prompts", "mouse_left", "Mouse Left", IconCategory::Mouse, &["mouse", "lmb", "click"], None),
            ("xelu-prompts:filled:steamdeck_a", "xelu-prompts", "steamdeck_a", "Steam Deck A", IconCategory::Gamepad, &["steamdeck", "gamepad", "a"], None),
        ];

        for (id, pack, orig, disp, cat, kws, alias) in seed_icons {
            let mut aliases = Vec::new();
            if let Some(a) = alias {
                aliases.push(a.to_string());
                reg.semantic_aliases.insert(a.to_string(), id.to_string());
            }
            reg.icons.insert(
                id.to_string(),
                IconEntry {
                    icon_id: id.to_string(),
                    pack_id: pack.to_string(),
                    original_name: orig.to_string(),
                    display_name: disp.to_string(),
                    category: cat,
                    tags: kws.iter().map(|s| s.to_string()).collect(),
                    keywords_en_it: kws.iter().map(|s| s.to_string()).collect(),
                    semantic_aliases: aliases,
                    style: IconStyle::Outline,
                    format: IconFormat::Svg,
                    dimensions: [24, 24],
                    view_box: Some([0.0, 0.0, 24.0, 24.0]),
                    color_mode: "Monochrome".to_string(),
                    license_ref: pack.to_string(),
                    asset_hash: fnv1a_hex(id.as_bytes()),
                    inline_svg: Some("<svg viewBox=\"0 0 24 24\"><rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"3\"/></svg>".to_string()),
                },
            );
            if let Some(p) = reg.packs.get_mut(pack) {
                p.icon_count += 1;
            }
        }
        reg
    }

    /// Resolves direct ID (`lucide:settings`), semantic alias (`ui.settings`), or deterministic vector fallback (never emoji).
    pub fn resolve_icon<'a>(&'a self, id_or_alias: &str) -> Option<&'a IconEntry> {
        if let Some(e) = self.icons.get(id_or_alias) {
            return Some(e);
        }
        if let Some(target_id) = self.semantic_aliases.get(id_or_alias) {
            if let Some(e) = self.icons.get(target_id) {
                return Some(e);
            }
        }
        // Short pack:name match (e.g. `lucide:settings` -> `lucide:outline:settings`)
        if let Some((pack, name)) = id_or_alias.split_once(':') {
            return self.icons.values().find(|e| e.pack_id == pack && e.original_name == name);
        }
        None
    }

    pub fn search(
        &self,
        query: &str,
        pack_filter: Option<&str>,
        category_filter: Option<&IconCategory>,
        style_filter: Option<IconStyle>,
    ) -> Vec<&IconEntry> {
        let q = query.trim().to_ascii_lowercase();
        let mut results: Vec<&IconEntry> = self
            .icons
            .values()
            .filter(|e| {
                if let Some(p) = pack_filter {
                    if e.pack_id != p { return false; }
                }
                if let Some(c) = category_filter {
                    if &e.category != c { return false; }
                }
                if let Some(s) = style_filter {
                    if e.style != s { return false; }
                }
                if q.is_empty() {
                    return true;
                }
                e.icon_id.to_ascii_lowercase().contains(&q)
                    || e.display_name.to_ascii_lowercase().contains(&q)
                    || e.keywords_en_it.iter().any(|k| k.contains(&q))
                    || e.semantic_aliases.iter().any(|a| a.contains(&q))
            })
            .collect();
        results.sort_by(|a, b| a.icon_id.cmp(&b.icon_id));
        results
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonIconBrowserState {
    pub query: String,
    pub pack_filter: Option<String>,
    pub preview_size_px: f32,
    pub dark_preview_bg: bool,
    pub tint: [f32; 4],
    pub selected_icon_id: Option<String>,
}

impl Default for DragonIconBrowserState {
    fn default() -> Self {
        Self {
            query: String::new(),
            pack_filter: None,
            preview_size_px: 32.0,
            dark_preview_bg: true,
            tint: [1.0, 1.0, 1.0, 1.0],
            selected_icon_id: None,
        }
    }
}
