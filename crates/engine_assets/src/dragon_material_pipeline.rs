//! Generic DragonMaterial Texture Inventory, Quality Analysis, Anime PBR Map Synthesis & Library Builder
//! (`engine_assets::dragon_material_pipeline`).
//!
//! Works on any texture collection folder (zero project-specific hardcoding):
//! - Read-only recursive scan with `blake3` integrity hashes, exact/perceptual dedup, and reference filtering.
//! - Quality diagnostics: wrap seam discontinuity, directional illumination gradient, corruption check.
//! - Non-destructive derived processing: conditional de-lighting, conditional seamless edge cross-fade,
//!   anime-friendly chroma/contrast balancing, and deterministic shared-height PBR synthesis:
//!   - `*_basecolor.png` (sRGB)
//!   - `*_normal.png` (linear tangent-space OpenGL +Y, unit-normalized, color-stain suppressed)
//!   - `*_orm.png` (linear R=AO, G=Roughness, B=Metallic)
//!   - `*_height.png` (linear grayscale, emitted only for high-relief categories)
//! - Production `engine_core::material::Material` `.mat.json` emission with portable relative paths.

use anyhow::{Context, Result};
use engine_core::material::{Material, PhysicalSurfaceType};
use image::{imageops::FilterType, DynamicImage, ImageBuffer, Luma, Rgb, RgbImage};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

/// Generic architectural / environmental surface category inferred from folder & asset naming.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum MaterialSurfaceCategory {
    FacadePlaster,
    StoneConcrete,
    RoadAsphalt,
    SidewalkPaving,
    Wood,
    Metal,
    RoofTile,
    Interior,
    Terrain,
    Decal,
    Glass,
    Special,
}

impl MaterialSurfaceCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::FacadePlaster => "Facades & Plaster",
            Self::StoneConcrete => "Stone & Concrete",
            Self::RoadAsphalt => "Roads & Asphalt",
            Self::SidewalkPaving => "Sidewalks & Paving",
            Self::Wood => "Wood & Shutters",
            Self::Metal => "Metals & Ironwork",
            Self::RoofTile => "Roofs & Terraces",
            Self::Interior => "Interiors",
            Self::Terrain => "Terrain",
            Self::Decal => "Decals",
            Self::Glass => "Glass",
            Self::Special => "Special",
        }
    }

    pub fn infer_from_path(rel_path: &str) -> Self {
        let p = rel_path.to_ascii_lowercase();
        if p.contains("decal") || p.contains("graffiti") || p.contains("crack_overlay") {
            Self::Decal
        } else if p.contains("glass") || p.contains("vetr") {
            Self::Glass
        } else if p.contains("road") || p.contains("rds") || p.contains("asphalt") || p.contains("cobble") || p.contains("basolato") {
            Self::RoadAsphalt
        } else if p.contains("sidewalk") || p.contains("pav") || p.contains("curb") || p.contains("piazza") || p.contains("interlocking") {
            Self::SidewalkPaving
        } else if p.contains("roof") || p.contains("rof") || p.contains("coppi") || p.contains("terrace") || p.contains("bituminous") {
            Self::RoofTile
        } else if p.contains("wood") || p.contains("wod") || p.contains("walnut") || p.contains("oak") || p.contains("shutter") {
            Self::Wood
        } else if p.contains("metal") || p.contains("mtl") || p.contains("iron") || p.contains("steel") || p.contains("aluminum") {
            Self::Metal
        } else if p.contains("stone") || p.contains("stn") || p.contains("concrete") || p.contains("brick") || p.contains("marble") || p.contains("travertine") || p.contains("limestone") || p.contains("terrazzo") || p.contains("tuff") {
            Self::StoneConcrete
        } else if p.contains("facade") || p.contains("fac") || p.contains("plaster") || p.contains("intonaco") {
            Self::FacadePlaster
        } else if p.contains("interior") {
            Self::Interior
        } else if p.contains("terrain") || p.contains("soil") || p.contains("grass") {
            Self::Terrain
        } else {
            Self::Special
        }
    }

    pub fn physical_profile(self, name_lower: &str) -> CategoryPbrProfile {
        match self {
            Self::FacadePlaster => {
                let rough_variant = name_lower.contains("rough")
                    || name_lower.contains("granular")
                    || name_lower.contains("peeling")
                    || name_lower.contains("damaged");
                CategoryPbrProfile {
                    surface: PhysicalSurfaceType::Concrete,
                    roughness_min: if rough_variant { 0.80 } else { 0.74 },
                    roughness_max: if rough_variant { 0.96 } else { 0.90 },
                    metallic_base: 0.0,
                    metallic_edge: 0.0,
                    normal_strength: if rough_variant { 1.45 } else { 0.85 },
                    ao_strength: if rough_variant { 0.32 } else { 0.18 },
                    physical_scale_m: 3.0,
                    emit_height: rough_variant,
                }
            }
            Self::StoneConcrete => {
                let polished = name_lower.contains("marble") || name_lower.contains("terrazzo");
                let brick = name_lower.contains("brick");
                let surface = if name_lower.contains("marble") {
                    PhysicalSurfaceType::Marble
                } else if brick {
                    PhysicalSurfaceType::Brick
                } else if name_lower.contains("tuff") {
                    PhysicalSurfaceType::Tuff
                } else if name_lower.contains("concrete") {
                    PhysicalSurfaceType::Concrete
                } else {
                    PhysicalSurfaceType::Stone
                };
                CategoryPbrProfile {
                    surface,
                    roughness_min: if polished { 0.34 } else { 0.70 },
                    roughness_max: if polished { 0.58 } else { 0.92 },
                    metallic_base: 0.0,
                    metallic_edge: 0.0,
                    normal_strength: if polished { 0.55 } else if brick { 1.65 } else { 1.30 },
                    ao_strength: if polished { 0.14 } else { 0.34 },
                    physical_scale_m: if brick { 2.0 } else { 2.5 },
                    emit_height: !polished,
                }
            }
            Self::RoadAsphalt => {
                let cobble = name_lower.contains("cobble") || name_lower.contains("basolato");
                CategoryPbrProfile {
                    surface: if cobble { PhysicalSurfaceType::Stone } else { PhysicalSurfaceType::Asphalt },
                    roughness_min: if cobble { 0.66 } else { 0.72 },
                    roughness_max: if cobble { 0.88 } else { 0.94 },
                    metallic_base: 0.0,
                    metallic_edge: 0.0,
                    normal_strength: if cobble { 1.75 } else { 1.15 },
                    ao_strength: if cobble { 0.38 } else { 0.24 },
                    physical_scale_m: if cobble { 2.5 } else { 4.0 },
                    emit_height: true,
                }
            }
            Self::SidewalkPaving => CategoryPbrProfile {
                surface: if name_lower.contains("stone") || name_lower.contains("basol") || name_lower.contains("limestone") {
                    PhysicalSurfaceType::Stone
                } else {
                    PhysicalSurfaceType::Concrete
                },
                roughness_min: 0.68,
                roughness_max: 0.90,
                metallic_base: 0.0,
                metallic_edge: 0.0,
                normal_strength: 1.35,
                ao_strength: 0.32,
                physical_scale_m: 2.0,
                emit_height: true,
            },
            Self::Wood => {
                let painted = name_lower.contains("painted") || name_lower.contains("shutter");
                CategoryPbrProfile {
                    surface: PhysicalSurfaceType::WoodHard,
                    roughness_min: if painted { 0.48 } else { 0.56 },
                    roughness_max: if painted { 0.76 } else { 0.84 },
                    metallic_base: 0.0,
                    metallic_edge: 0.0,
                    normal_strength: 1.05,
                    ao_strength: 0.24,
                    physical_scale_m: 1.5,
                    emit_height: false,
                }
            }
            Self::Metal => {
                let painted = name_lower.contains("painted");
                CategoryPbrProfile {
                    surface: PhysicalSurfaceType::Iron,
                    roughness_min: if painted { 0.36 } else { 0.24 },
                    roughness_max: if painted { 0.62 } else { 0.48 },
                    // WS08: Painted iron keeps dielectric coat (0.08) with bare exposed iron (0.78) only on worn edges
                    metallic_base: if painted { 0.08 } else { 0.85 },
                    metallic_edge: if painted { 0.78 } else { 0.92 },
                    normal_strength: 0.90,
                    ao_strength: 0.22,
                    physical_scale_m: 1.0,
                    emit_height: false,
                }
            }
            Self::RoofTile => {
                let flat = name_lower.contains("flat") || name_lower.contains("bituminous");
                CategoryPbrProfile {
                    surface: if flat { PhysicalSurfaceType::Concrete } else { PhysicalSurfaceType::Ceramic },
                    roughness_min: if flat { 0.74 } else { 0.68 },
                    roughness_max: if flat { 0.94 } else { 0.88 },
                    metallic_base: 0.0,
                    metallic_edge: 0.0,
                    normal_strength: if flat { 1.05 } else { 1.75 },
                    ao_strength: if flat { 0.24 } else { 0.38 },
                    physical_scale_m: 2.0,
                    emit_height: true,
                }
            }
            Self::Interior => CategoryPbrProfile {
                surface: PhysicalSurfaceType::Ceramic,
                roughness_min: 0.45,
                roughness_max: 0.78,
                metallic_base: 0.0,
                metallic_edge: 0.0,
                normal_strength: 0.85,
                ao_strength: 0.20,
                physical_scale_m: 2.0,
                emit_height: false,
            },
            Self::Terrain => CategoryPbrProfile {
                surface: PhysicalSurfaceType::Dirt,
                roughness_min: 0.80,
                roughness_max: 0.96,
                metallic_base: 0.0,
                metallic_edge: 0.0,
                normal_strength: 1.35,
                ao_strength: 0.28,
                physical_scale_m: 4.0,
                emit_height: true,
            },
            Self::Decal => CategoryPbrProfile {
                surface: PhysicalSurfaceType::Concrete,
                roughness_min: 0.72,
                roughness_max: 0.92,
                metallic_base: 0.0,
                metallic_edge: 0.0,
                normal_strength: 0.70,
                ao_strength: 0.15,
                physical_scale_m: 1.0,
                emit_height: false,
            },
            Self::Glass => CategoryPbrProfile {
                surface: PhysicalSurfaceType::Glass,
                roughness_min: 0.06,
                roughness_max: 0.18,
                metallic_base: 0.0,
                metallic_edge: 0.0,
                normal_strength: 0.20,
                ao_strength: 0.05,
                physical_scale_m: 1.0,
                emit_height: false,
            },
            Self::Special => CategoryPbrProfile {
                surface: PhysicalSurfaceType::Concrete,
                roughness_min: 0.55,
                roughness_max: 0.85,
                metallic_base: 0.0,
                metallic_edge: 0.0,
                normal_strength: 1.0,
                ao_strength: 0.20,
                physical_scale_m: 2.0,
                emit_height: false,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CategoryPbrProfile {
    pub surface: PhysicalSurfaceType,
    pub roughness_min: f32,
    pub roughness_max: f32,
    pub metallic_base: f32,
    pub metallic_edge: f32,
    pub normal_strength: f32,
    pub ao_strength: f32,
    pub physical_scale_m: f32,
    pub emit_height: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonMaterialProcessOptions {
    /// Target square resolution for BaseColor & Normal maps (e.g. `2048` preserves native 2K artist detail).
    pub target_resolution: u32,
    /// Target square resolution for lower-frequency auxiliary maps (ORM & Height, e.g. `1024`).
    pub aux_resolution: u32,
    /// Wrap-seam luminance delta above which seamless border blending is applied (`0.0..1.0`).
    pub seam_blend_threshold: f32,
    /// Low-frequency quadrant luminance gradient above which gentle de-lighting is applied.
    pub delight_threshold: f32,
    /// Apply gentle anime-style chroma/contrast balance without altering artistic identity.
    pub anime_style_polish: bool,
    /// Emit optional linear height map for high-relief categories.
    pub emit_height_maps: bool,
    /// Portable relative prefix stored inside `.mat.json` for textures (e.g. `Content/Textures/PalermoAnimeLib`).
    pub portable_tex_prefix: String,
    /// Portable relative prefix stored inside manifest for `.mat.json` files.
    pub portable_mat_prefix: String,
    /// Provenance metadata string.
    pub provenance: String,
    /// License metadata string.
    pub license_note: String,
}

impl Default for DragonMaterialProcessOptions {
    fn default() -> Self {
        Self {
            target_resolution: 2048,
            aux_resolution: 1024,
            seam_blend_threshold: 0.045,
            delight_threshold: 0.065,
            anime_style_polish: true,
            emit_height_maps: true,
            portable_tex_prefix: "Content/Textures/DragonMaterialLib".to_string(),
            portable_mat_prefix: "Content/materials/dragon_material_lib".to_string(),
            provenance: "Artist-Authored Source + Deterministic DragonMaterial PBR Synthesis".to_string(),
            license_note: "Project Internal / Author-Provided Collection".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscardedTextureRecord {
    pub relative_path: String,
    pub reason: String,
    pub blake3_hex: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessedMaterialEntry {
    pub material_id: String,
    pub display_name: String,
    pub category: MaterialSurfaceCategory,
    pub source_relative_path: String,
    pub source_blake3: String,
    pub source_resolution: [u32; 2],
    pub target_resolution: [u32; 2],
    pub seam_delta_before: f32,
    pub seam_delta_after: f32,
    pub lighting_gradient_before: f32,
    pub corrected_seam: bool,
    pub corrected_lighting: bool,
    pub physical_scale_m: f32,
    pub roughness_range: [f32; 2],
    pub metallic_base: f32,
    pub normal_strength: f32,
    pub basecolor_path: String,
    pub normal_path: String,
    pub orm_path: String,
    pub height_path: Option<String>,
    pub material_json_path: String,
    /// True when PBR channels (Normal/Roughness/AO/Height) were deterministically synthesized from 2D albedo.
    pub synthesized_pbr_estimate: bool,
    pub provenance: String,
    pub license_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonMaterialBatchReport {
    pub schema_version: u32,
    pub total_originals_analyzed: usize,
    pub exact_duplicates: usize,
    pub visually_similar_pairs: usize,
    pub corrupt_images: usize,
    pub materials_identified: usize,
    pub textures_corrected: usize,
    pub textures_discarded: usize,
    pub discarded: Vec<DiscardedTextureRecord>,
    pub normal_maps_generated: usize,
    pub roughness_maps_generated: usize,
    pub ao_maps_generated: usize,
    pub metallic_maps_generated: usize,
    pub orm_packed_maps_generated: usize,
    pub height_maps_generated: usize,
    pub final_materials_usable: usize,
    pub source_total_bytes: u64,
    pub output_total_bytes: u64,
    pub elapsed_ms: u64,
    pub category_counts: BTreeMap<String, usize>,
    pub entries: Vec<ProcessedMaterialEntry>,
}

fn is_supported_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            matches!(
                e.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "tga" | "bmp"
            )
        })
        .unwrap_or(false)
}

fn collect_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(dir).with_context(|| format!("Reading {}", dir.display()))? {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() {
            collect_files_recursive(&p, out)?;
        } else if p.is_file() && is_supported_image_ext(&p) {
            out.push(p);
        }
    }
    Ok(())
}

fn sanitize_material_id(rel_path: &Path) -> (String, String) {
    // Prefer parent directory name when file is `BaseColor_source.jpg` / `albedo.png`
    let stem = rel_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("material");
    let stem_l = stem.to_ascii_lowercase();
    let base_name = if stem_l.contains("basecolor")
        || stem_l.contains("albedo")
        || stem_l.contains("diffuse")
        || stem_l == "color"
    {
        rel_path
            .parent()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .unwrap_or(stem)
    } else {
        stem
    };
    let display_name = base_name.replace('_', " ");
    let mut id = String::with_capacity(base_name.len());
    for ch in base_name.chars() {
        if ch.is_ascii_alphanumeric() {
            id.push(ch.to_ascii_lowercase());
        } else if !id.ends_with('_') {
            id.push('_');
        }
    }
    let id = id.trim_matches('_').to_string();
    (if id.is_empty() { "material".into() } else { id }, display_name)
}

#[inline]
fn srgb_luma(r: u8, g: u8, b: u8) -> f32 {
    (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0
}

fn compute_dhash64(img: &RgbImage) -> u64 {
    let small = image::imageops::resize(img, 9, 8, FilterType::Triangle);
    let mut hash = 0u64;
    let mut bit = 0u32;
    for y in 0..8 {
        for x in 0..8 {
            let p0 = small.get_pixel(x, y);
            let p1 = small.get_pixel(x + 1, y);
            if srgb_luma(p0[0], p0[1], p0[2]) > srgb_luma(p1[0], p1[1], p1[2]) {
                hash |= 1u64 << bit;
            }
            bit += 1;
        }
    }
    hash
}

fn measure_seam_delta_luma(img: &RgbImage) -> f32 {
    let (w, h) = img.dimensions();
    if w < 4 || h < 4 {
        return 0.0;
    }
    let mut sum = 0.0_f64;
    let mut count = 0u64;
    for y in 0..h {
        let l = img.get_pixel(0, y);
        let r = img.get_pixel(w - 1, y);
        sum += (srgb_luma(l[0], l[1], l[2]) - srgb_luma(r[0], r[1], r[2])).abs() as f64;
        count += 1;
    }
    for x in 0..w {
        let t = img.get_pixel(x, 0);
        let b = img.get_pixel(x, h - 1);
        sum += (srgb_luma(t[0], t[1], t[2]) - srgb_luma(b[0], b[1], b[2])).abs() as f64;
        count += 1;
    }
    (sum / count.max(1) as f64) as f32
}

fn measure_lighting_gradient(img: &RgbImage) -> f32 {
    let (w, h) = img.dimensions();
    if w < 8 || h < 8 {
        return 0.0;
    }
    let hw = w / 2;
    let hh = h / 2;
    let mut q = [0.0_f64; 4];
    let mut c = [0u64; 4];
    for y in (0..h).step_by(4) {
        for x in (0..w).step_by(4) {
            let qi = usize::from(x >= hw) + usize::from(y >= hh) * 2;
            let p = img.get_pixel(x, y);
            q[qi] += srgb_luma(p[0], p[1], p[2]) as f64;
            c[qi] += 1;
        }
    }
    let means: [f32; 4] = std::array::from_fn(|i| (q[i] / c[i].max(1) as f64) as f32);
    let min_m = means.iter().copied().fold(f32::INFINITY, f32::min);
    let max_m = means.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    (max_m - min_m).max(0.0)
}

/// Gentle low-frequency de-lighting using a 16×16 bilinear illumination field so directional shadows
/// baked into 2D source images are flattened without destroying local anime brushwork or hue.
fn apply_gentle_delight(img: &mut RgbImage, strength: f32) {
    let (w, h) = img.dimensions();
    let low = image::imageops::resize(img, 16, 16, FilterType::Triangle);
    let mut mean_luma = 0.0_f32;
    for p in low.pixels() {
        mean_luma += srgb_luma(p[0], p[1], p[2]);
    }
    mean_luma /= (16 * 16) as f32;
    let field = image::imageops::resize(&low, w, h, FilterType::Triangle);
    let s = strength.clamp(0.0, 0.75);
    for (p, fp) in img.pixels_mut().zip(field.pixels()) {
        let local_l = srgb_luma(fp[0], fp[1], fp[2]).max(0.05);
        let target_gain = (mean_luma / local_l).clamp(0.75, 1.32);
        let gain = 1.0 + (target_gain - 1.0) * s;
        for k in 0..3 {
            p[k] = (p[k] as f32 * gain).clamp(0.0, 255.0) as u8;
        }
    }
}

/// Seamless wrap cross-fade along a narrow border band (`band = w/10`), shifting half-tile,
/// blending across the center seam, and shifting back so edges wrap with near-zero discontinuity.
fn apply_seamless_tile_blend(img: &mut RgbImage) {
    let (w, h) = img.dimensions();
    let band = (w.min(h) / 10).max(8).min(w / 4);
    let orig = img.clone();
    // Horizontal wrap blend near x=0 and x=w-1
    for y in 0..h {
        for bx in 0..band {
            let t = 0.5 * (1.0 - (std::f32::consts::PI * bx as f32 / band as f32).cos());
            // t=0 at border (bx=0 -> 50/50 blend), t=1 at interior (bx=band -> 100% original)
            let w_self = 0.5 + 0.5 * t;
            let w_opp = 1.0 - w_self;
            let pl = orig.get_pixel(bx, y);
            let pr = orig.get_pixel(w - 1 - bx, y);
            let mut nl = [0u8; 3];
            let mut nr = [0u8; 3];
            for k in 0..3 {
                nl[k] = (pl[k] as f32 * w_self + pr[k] as f32 * w_opp).clamp(0.0, 255.0) as u8;
                nr[k] = (pr[k] as f32 * w_self + pl[k] as f32 * w_opp).clamp(0.0, 255.0) as u8;
            }
            img.put_pixel(bx, y, Rgb(nl));
            img.put_pixel(w - 1 - bx, y, Rgb(nr));
        }
    }
    // Vertical wrap blend near y=0 and y=h-1
    let horiz = img.clone();
    for x in 0..w {
        for by in 0..band {
            let t = 0.5 * (1.0 - (std::f32::consts::PI * by as f32 / band as f32).cos());
            let w_self = 0.5 + 0.5 * t;
            let w_opp = 1.0 - w_self;
            let pt = horiz.get_pixel(x, by);
            let pb = horiz.get_pixel(x, h - 1 - by);
            let mut nt = [0u8; 3];
            let mut nb = [0u8; 3];
            for k in 0..3 {
                nt[k] = (pt[k] as f32 * w_self + pb[k] as f32 * w_opp).clamp(0.0, 255.0) as u8;
                nb[k] = (pb[k] as f32 * w_self + pt[k] as f32 * w_opp).clamp(0.0, 255.0) as u8;
            }
            img.put_pixel(x, by, Rgb(nt));
            img.put_pixel(x, h - 1 - by, Rgb(nb));
        }
    }
}

/// Subtle anime-style chroma/contrast cleanup (Sparking! ZERO direction: crisp, readable, never muddy/noisy).
fn apply_anime_style_polish(img: &mut RgbImage) {
    for p in img.pixels_mut() {
        let r = p[0] as f32 / 255.0;
        let g = p[1] as f32 / 255.0;
        let b = p[2] as f32 / 255.0;
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        // Very gentle +4% saturation boost and +3% contrast around mid-tone so Marco's palette stays faithful
        let sat = 1.04_f32;
        let con = 1.03_f32;
        let nr = ((l + (r - l) * sat) - 0.5) * con + 0.5;
        let ng = ((l + (g - l) * sat) - 0.5) * con + 0.5;
        let nb = ((l + (b - l) * sat) - 0.5) * con + 0.5;
        p[0] = (nr * 255.0).clamp(0.0, 255.0) as u8;
        p[1] = (ng * 255.0).clamp(0.0, 255.0) as u8;
        p[2] = (nb * 255.0).clamp(0.0, 255.0) as u8;
    }
}

/// Derives a shared structural height field (`0.0..=1.0`) from the processed albedo with
/// color-stain suppression (high-chroma hue shifts without local edge relief are attenuated).
fn derive_structural_height(img: &RgbImage) -> Vec<f32> {
    let (w, h) = img.dimensions();
    let n = (w * h) as usize;
    let mut raw_luma = vec![0.0_f32; n];
    let mut chroma_mask = vec![1.0_f32; n];

    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            let r = p[0] as f32 / 255.0;
            let g = p[1] as f32 / 255.0;
            let b = p[2] as f32 / 255.0;
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = if max_c > 1e-4 { (max_c - min_c) / max_c } else { 0.0 };
            let idx = (y * w + x) as usize;
            raw_luma[idx] = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            // Suppress pure paint/stain chroma variations from turning into false bumps
            chroma_mask[idx] = 1.0 - (sat * 0.45).clamp(0.0, 0.45);
        }
    }

    // Wrap-aware 3×3 Gaussian smoothing to suppress JPEG high-frequency noise
    let mut smooth = vec![0.0_f32; n];
    let wi = w as i32;
    let hi = h as i32;
    for y in 0..hi {
        let ym = (y - 1).rem_euclid(hi) as usize * w as usize;
        let y0 = y as usize * w as usize;
        let yp = (y + 1).rem_euclid(hi) as usize * w as usize;
        for x in 0..wi {
            let xm = (x - 1).rem_euclid(wi) as usize;
            let x0 = x as usize;
            let xp = (x + 1).rem_euclid(wi) as usize;
            let v = raw_luma[ym + xm]
                + 2.0 * raw_luma[ym + x0]
                + raw_luma[ym + xp]
                + 2.0 * raw_luma[y0 + xm]
                + 4.0 * raw_luma[y0 + x0]
                + 2.0 * raw_luma[y0 + xp]
                + raw_luma[yp + xm]
                + 2.0 * raw_luma[yp + x0]
                + raw_luma[yp + xp];
            let idx = y0 + x0;
            smooth[idx] = (v / 16.0) * chroma_mask[idx] + 0.5 * (1.0 - chroma_mask[idx]);
        }
    }

    // Normalize contrast gently into [0.05, 0.95]
    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for &v in &smooth {
        if v < min_v {
            min_v = v;
        }
        if v > max_v {
            max_v = v;
        }
    }
    let span = (max_v - min_v).max(1e-4);
    for v in &mut smooth {
        *v = (0.05 + 0.90 * ((*v - min_v) / span)).clamp(0.0, 1.0);
    }
    smooth
}

/// Synthesizes spatially aligned tangent-space OpenGL (+Y) Normal Map + Linear ORM (`R=AO, G=Roughness, B=Metallic`).
fn synthesize_normal_and_orm(
    height: &[f32],
    w: u32,
    h: u32,
    profile: CategoryPbrProfile,
) -> (RgbImage, RgbImage, ImageBuffer<Luma<u8>, Vec<u8>>) {
    let mut normal = RgbImage::new(w, h);
    let mut orm = RgbImage::new(w, h);
    let mut height_img: ImageBuffer<Luma<u8>, Vec<u8>> = ImageBuffer::new(w, h);
    let wi = w as i32;
    let hi = h as i32;
    let ns = profile.normal_strength;
    let r_min = profile.roughness_min;
    let r_span = (profile.roughness_max - profile.roughness_min).max(0.0);

    for y in 0..hi {
        let ym = (y - 1).rem_euclid(hi) as usize * w as usize;
        let y0 = y as usize * w as usize;
        let yp = (y + 1).rem_euclid(hi) as usize * w as usize;
        for x in 0..wi {
            let xm = (x - 1).rem_euclid(wi) as usize;
            let x0 = x as usize;
            let xp = (x + 1).rem_euclid(wi) as usize;

            let tl = height[ym + xm];
            let tc = height[ym + x0];
            let tr = height[ym + xp];
            let ml = height[y0 + xm];
            let mc = height[y0 + x0];
            let mr = height[y0 + xp];
            let bl = height[yp + xm];
            let bc = height[yp + x0];
            let br = height[yp + xp];

            // Scharr operator (higher rotational symmetry than Sobel, wrap-seamless!)
            let dx = (3.0 * tr + 10.0 * mr + 3.0 * br) - (3.0 * tl + 10.0 * ml + 3.0 * bl);
            let dy = (3.0 * bl + 10.0 * bc + 3.0 * br) - (3.0 * tl + 10.0 * tc + 3.0 * tr);
            // OpenGL tangent space (+X right, +Y up, +Z out of surface)
            let nx = -dx * ns * 0.25;
            let ny = dy * ns * 0.25;
            let nz = 1.0_f32;
            let inv_len = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt();
            let nr = ((nx * inv_len * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
            let ng = ((ny * inv_len * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
            let nb = ((nz * inv_len * 0.5 + 0.5) * 255.0).clamp(128.0, 255.0) as u8;
            normal.put_pixel(x as u32, y as u32, Rgb([nr, ng, nb]));

            // Local cavity AO: recessed pixels below neighborhood average receive subtle cavity occlusion
            let neigh_avg = (tl + tc + tr + ml + mr + bl + bc + br) * 0.125;
            let cavity = (neigh_avg - mc).max(0.0) * 4.0;
            let ao = (1.0 - (cavity + (1.0 - mc) * 0.35) * profile.ao_strength).clamp(0.58, 1.0);

            // Roughness: recessed cavities rougher, raised worn ridges slightly smoother
            let rough = (r_min + r_span * (1.0 - mc * 0.7 + cavity * 0.3)).clamp(r_min, profile.roughness_max);

            // Metallic: 0 for dielectrics; worn edges expose slightly more metal on painted iron
            let metal = if profile.metallic_base > 0.0 || profile.metallic_edge > 0.0 {
                let edge_wear = ((mc - neigh_avg).max(0.0) * 6.0).clamp(0.0, 1.0);
                (profile.metallic_base + (profile.metallic_edge - profile.metallic_base) * edge_wear)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            };

            orm.put_pixel(
                x as u32,
                y as u32,
                Rgb([
                    (ao * 255.0).clamp(0.0, 255.0) as u8,
                    (rough * 255.0).clamp(0.0, 255.0) as u8,
                    (metal * 255.0).clamp(0.0, 255.0) as u8,
                ]),
            );
            height_img.put_pixel(x as u32, y as u32, Luma([(mc * 255.0).clamp(0.0, 255.0) as u8]));
        }
    }
    (normal, orm, height_img)
}

/// Processes any texture collection folder into a complete, portable, production-ready
/// DragonMaterial PBR library (never mutates `src_root`).
pub fn process_texture_collection(
    src_root: &Path,
    out_tex_dir: &Path,
    out_mat_dir: &Path,
    opts: &DragonMaterialProcessOptions,
) -> Result<DragonMaterialBatchReport> {
    let t0 = Instant::now();
    fs::create_dir_all(out_tex_dir)?;
    fs::create_dir_all(out_mat_dir)?;

    let mut files = Vec::new();
    collect_files_recursive(src_root, &mut files)?;
    files.sort();

    // Pass 1: Read-only integrity & exact-duplicate scan
    let mut source_total_bytes = 0u64;
    let mut seen_hashes: HashMap<String, String> = HashMap::new();
    let mut exact_duplicates = 0usize;
    let mut work_items: Vec<(PathBuf, String, String, u64)> = Vec::new();
    let mut discarded: Vec<DiscardedTextureRecord> = Vec::new();

    for path in &files {
        let bytes = fs::read(path).with_context(|| format!("Reading {}", path.display()))?;
        let sz = bytes.len() as u64;
        source_total_bytes += sz;
        let hash = blake3::hash(&bytes).to_hex().to_string();
        let rel = path
            .strip_prefix(src_root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        if let Some(prev) = seen_hashes.get(&hash) {
            exact_duplicates += 1;
            discarded.push(DiscardedTextureRecord {
                relative_path: rel,
                reason: format!("Exact duplicate of {prev}"),
                blake3_hex: hash,
            });
            continue;
        }
        seen_hashes.insert(hash.clone(), rel.clone());

        let fname_l = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if fname_l.contains("reference") || fname_l.contains("preview") || fname_l.contains("thumb") {
            discarded.push(DiscardedTextureRecord {
                relative_path: rel,
                reason: "Non-tileable visual reference / preview image (preserved in source, excluded from runtime materials)".into(),
                blake3_hex: hash,
            });
            continue;
        }
        work_items.push((path.clone(), rel, hash, sz));
    }

    // Pass 2: Parallel processing across CPU cores
    let results: Mutex<Vec<Result<(ProcessedMaterialEntry, u64, u64), DiscardedTextureRecord>>> =
        Mutex::new(Vec::with_capacity(work_items.len()));
    let num_threads = std::thread::available_parallelism()
        .map(|n| n.get().min(12))
        .unwrap_or(4);
    let chunk_size = (work_items.len().max(1) + num_threads - 1) / num_threads;

    std::thread::scope(|s| {
        for chunk in work_items.chunks(chunk_size.max(1)) {
            let results = &results;
            s.spawn(move || {
                for (path, rel, hash, _) in chunk {
                    let opened = image::open(path);
                    let img = match opened {
                        Ok(im) => im,
                        Err(err) => {
                            results.lock().unwrap().push(Err(DiscardedTextureRecord {
                                relative_path: rel.clone(),
                                reason: format!("Corrupt or unreadable image: {err}"),
                                blake3_hex: hash.clone(),
                            }));
                            continue;
                        }
                    };
                    let rgb_src = img.to_rgb8();
                    let (sw, sh) = rgb_src.dimensions();
                    let dhash = compute_dhash64(&rgb_src);
                    let target = opts.target_resolution.clamp(256, 4096);
                    let mut rgb = if sw != target || sh != target {
                        DynamicImage::ImageRgb8(rgb_src)
                            .resize_exact(target, target, FilterType::Lanczos3)
                            .to_rgb8()
                    } else {
                        rgb_src
                    };
                    let (tw, th) = rgb.dimensions();

                    let rel_path = Path::new(rel);
                    let (mat_id, display_name) = sanitize_material_id(rel_path);
                    let category = MaterialSurfaceCategory::infer_from_path(rel);
                    let profile = category.physical_profile(&mat_id);

                    let light_grad = measure_lighting_gradient(&rgb);
                    let mut corrected_lighting = false;
                    if light_grad > opts.delight_threshold {
                        apply_gentle_delight(&mut rgb, 0.55);
                        corrected_lighting = true;
                    }
                    let seam_before = measure_seam_delta_luma(&rgb);
                    let mut corrected_seam = false;
                    if seam_before > opts.seam_blend_threshold {
                        apply_seamless_tile_blend(&mut rgb);
                        corrected_seam = true;
                    }
                    let seam_after = measure_seam_delta_luma(&rgb);
                    if opts.anime_style_polish {
                        apply_anime_style_polish(&mut rgb);
                    }

                    let height_field = derive_structural_height(&rgb);
                    let (normal_img, orm_full, height_full) =
                        synthesize_normal_and_orm(&height_field, tw, th, profile);
                    let aux_res = opts.aux_resolution.clamp(256, tw.min(th));
                    let orm_img = if aux_res < tw {
                        image::imageops::resize(&orm_full, aux_res, aux_res, FilterType::Triangle)
                    } else {
                        orm_full
                    };
                    let height_img = if aux_res < tw {
                        image::imageops::resize(&height_full, aux_res, aux_res, FilterType::Triangle)
                    } else {
                        height_full
                    };

                    let bc_file = format!("{mat_id}_basecolor.png");
                    let nm_file = format!("{mat_id}_normal.png");
                    let orm_file = format!("{mat_id}_orm.png");
                    let ht_file = format!("{mat_id}_height.png");

                    let bc_out = out_tex_dir.join(&bc_file);
                    let nm_out = out_tex_dir.join(&nm_file);
                    let orm_out = out_tex_dir.join(&orm_file);

                    let _ = rgb.save(&bc_out);
                    let _ = normal_img.save(&nm_out);
                    let _ = orm_img.save(&orm_out);

                    let mut bytes_written = fs::metadata(&bc_out).map_or(0, |m| m.len())
                        + fs::metadata(&nm_out).map_or(0, |m| m.len())
                        + fs::metadata(&orm_out).map_or(0, |m| m.len());

                    let height_rel = if opts.emit_height_maps && profile.emit_height {
                        let ht_out = out_tex_dir.join(&ht_file);
                        let _ = height_img.save(&ht_out);
                        bytes_written += fs::metadata(&ht_out).map_or(0, |m| m.len());
                        Some(format!("{}/{}", opts.portable_tex_prefix.trim_end_matches('/'), ht_file))
                    } else {
                        None
                    };

                    let bc_rel = format!("{}/{}", opts.portable_tex_prefix.trim_end_matches('/'), bc_file);
                    let nm_rel = format!("{}/{}", opts.portable_tex_prefix.trim_end_matches('/'), nm_file);
                    let orm_rel = format!("{}/{}", opts.portable_tex_prefix.trim_end_matches('/'), orm_file);

                    // Emit real production engine_core::material::Material `.mat.json`
                    let mut mat = Material::preset(&mat_id, profile.surface);
                    mat.base_color = [1.0, 1.0, 1.0, 1.0];
                    mat.linear_color_factors = true;
                    mat.roughness = (profile.roughness_min + profile.roughness_max) * 0.5;
                    mat.metallic = profile.metallic_base;
                    mat.ambient_occlusion = 1.0;
                    mat.albedo_texture = Some(bc_rel.clone());
                    mat.normal_texture = Some(nm_rel.clone());
                    mat.metallic_roughness_texture = Some(orm_rel.clone());
                    let tile_uv = (1.0 / profile.physical_scale_m.max(0.25)).clamp(0.1, 4.0);
                    mat.pbr_ext.uv_scale = [tile_uv, tile_uv];
                    mat.pbr_ext.normal_scale = profile.normal_strength.clamp(0.2, 2.0);
                    mat.pbr_ext.occlusion_strength = 1.0;

                    let mat_file = format!("{mat_id}.mat.json");
                    let mat_out = out_mat_dir.join(&mat_file);
                    if let Ok(json_str) = serde_json::to_string_pretty(&mat) {
                        let _ = fs::write(&mat_out, json_str);
                        bytes_written += fs::metadata(&mat_out).map_or(0, |m| m.len());
                    }
                    let mat_rel = format!("{}/{}", opts.portable_mat_prefix.trim_end_matches('/'), mat_file);

                    results.lock().unwrap().push(Ok((
                        ProcessedMaterialEntry {
                            material_id: mat_id,
                            display_name,
                            category,
                            source_relative_path: rel.clone(),
                            source_blake3: hash.clone(),
                            source_resolution: [sw, sh],
                            target_resolution: [tw, th],
                            seam_delta_before: (seam_before * 1000.0).round() / 1000.0,
                            seam_delta_after: (seam_after * 1000.0).round() / 1000.0,
                            lighting_gradient_before: (light_grad * 1000.0).round() / 1000.0,
                            corrected_seam,
                            corrected_lighting,
                            physical_scale_m: profile.physical_scale_m,
                            roughness_range: [profile.roughness_min, profile.roughness_max],
                            metallic_base: profile.metallic_base,
                            normal_strength: profile.normal_strength,
                            basecolor_path: bc_rel,
                            normal_path: nm_rel,
                            orm_path: orm_rel,
                            height_path: height_rel,
                            material_json_path: mat_rel,
                            synthesized_pbr_estimate: true,
                            provenance: opts.provenance.clone(),
                            license_note: opts.license_note.clone(),
                        },
                        dhash,
                        bytes_written,
                    )));
                }
            });
        }
    });

    let mut entries = Vec::new();
    let mut dhashes: Vec<u64> = Vec::new();
    let mut output_total_bytes = 0u64;
    let mut corrupt_images = 0usize;

    for item in results.into_inner().unwrap() {
        match item {
            Ok((entry, dhash, bytes)) => {
                entries.push(entry);
                dhashes.push(dhash);
                output_total_bytes += bytes;
            }
            Err(disc) => {
                if disc.reason.starts_with("Corrupt") {
                    corrupt_images += 1;
                }
                discarded.push(disc);
            }
        }
    }
    entries.sort_by(|a, b| a.material_id.cmp(&b.material_id));

    let mut visually_similar_pairs = 0usize;
    for i in 0..dhashes.len() {
        for j in (i + 1)..dhashes.len() {
            if (dhashes[i] ^ dhashes[j]).count_ones() <= 6 {
                visually_similar_pairs += 1;
            }
        }
    }

    let mut category_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut textures_corrected = 0usize;
    let mut height_maps_generated = 0usize;
    let mut metallic_maps_generated = 0usize;

    for e in &entries {
        *category_counts
            .entry(e.category.label().to_string())
            .or_insert(0) += 1;
        if e.corrected_seam || e.corrected_lighting {
            textures_corrected += 1;
        }
        if e.height_path.is_some() {
            height_maps_generated += 1;
        }
        if e.metallic_base > 0.0 {
            metallic_maps_generated += 1;
        }
    }

    let count = entries.len();
    let report = DragonMaterialBatchReport {
        schema_version: 68,
        total_originals_analyzed: files.len(),
        exact_duplicates,
        visually_similar_pairs,
        corrupt_images,
        materials_identified: count,
        textures_corrected,
        textures_discarded: discarded.len(),
        discarded,
        normal_maps_generated: count,
        roughness_maps_generated: count,
        ao_maps_generated: count,
        metallic_maps_generated,
        orm_packed_maps_generated: count,
        height_maps_generated,
        final_materials_usable: count,
        source_total_bytes,
        output_total_bytes,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        category_counts,
        entries,
    };

    let manifest_path = out_mat_dir.join("dragon_material_library.rde_matlib.json");
    fs::write(&manifest_path, serde_json::to_string_pretty(&report)?)?;

    Ok(report)
}

/// Generic per-project semantic binding file (`material_bindings.json`) mapping scene/procedural
/// material slot names to registered DragonMaterial library material IDs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectMaterialBindings {
    pub schema_version: u32,
    #[serde(default)]
    pub library_name: String,
    #[serde(default)]
    pub bindings: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MaterialLibraryApplyReport {
    pub libraries_loaded: usize,
    pub library_materials_registered: usize,
    pub scene_materials_bound: usize,
    pub unique_library_materials_applied: usize,
    pub missing_texture_refs: usize,
}

fn collect_files_by_suffix(dir: &Path, suffix: &str, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files_by_suffix(&p, suffix, out);
        } else if p.is_file() {
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if name.ends_with(suffix) {
                    out.push(p);
                }
            }
        }
    }
}

/// Generic engine loader: discovers all `Content/materials/**/*.mat.json` libraries and any
/// `material_bindings.json` inside `project_dir`, registers them into `ctx.materials` with
/// verified portable texture paths, and applies semantic bindings to live scene materials.
pub fn apply_project_material_libraries(
    ctx: &engine_core::EngineContext,
    project_dir: &Path,
) -> MaterialLibraryApplyReport {
    let mut report = MaterialLibraryApplyReport::default();
    let mat_root = project_dir.join("Content/materials");
    if !mat_root.is_dir() {
        return report;
    }

    let mut mat_files = Vec::new();
    collect_files_by_suffix(&mat_root, ".mat.json", &mut mat_files);
    mat_files.sort();

    let mut binding_files = Vec::new();
    collect_files_by_suffix(&mat_root, "material_bindings.json", &mut binding_files);
    binding_files.sort();

    let mut loaded_lib_mats: HashMap<String, Material> = HashMap::new();
    {
        let mut lib = ctx.materials.write();
        for mf in &mat_files {
            let Ok(raw) = fs::read_to_string(mf) else {
                continue;
            };
            let Ok(mut mat) = serde_json::from_str::<Material>(&raw) else {
                continue;
            };
            // Verify portable relative texture paths exist under project_dir or engine DragonVault
            for tex_slot in [
                &mut mat.albedo_texture,
                &mut mat.normal_texture,
                &mut mat.metallic_roughness_texture,
                &mut mat.emissive_texture,
            ] {
                if let Some(rel) = tex_slot.clone() {
                    let p = Path::new(&rel);
                    if !project_dir.join(p).is_file() && !p.is_file() {
                        if let Some(resolved) =
                            engine_core::material_packs::resolve_engine_texture(p)
                        {
                            *tex_slot = Some(resolved.to_string_lossy().replace('\\', "/"));
                        } else {
                            report.missing_texture_refs += 1;
                        }
                    }
                }
            }
            loaded_lib_mats.insert(mat.name.clone(), mat.clone());
            lib.insert(mat);
            report.library_materials_registered += 1;
        }
    }

    let mut unique_applied: std::collections::HashSet<String> = std::collections::HashSet::new();
    {
        let mut lib = ctx.materials.write();
        for bf in &binding_files {
            let Ok(raw) = fs::read_to_string(bf) else {
                continue;
            };
            let Ok(cfg) = serde_json::from_str::<ProjectMaterialBindings>(&raw) else {
                continue;
            };
            report.libraries_loaded += 1;
            for (scene_mat_name, lib_mat_id) in &cfg.bindings {
                let fallback_dv = if loaded_lib_mats.contains_key(lib_mat_id) {
                    None
                } else if let Some(eng_root) = engine_core::material_packs::engine_root_dir() {
                    crate::dragonvault_collections::load_collection_material(&eng_root, lib_mat_id)
                        .ok()
                        .flatten()
                        .map(|(_, _, m)| m)
                } else {
                    None
                };
                let Some(src_mat) = loaded_lib_mats.get(lib_mat_id).or(fallback_dv.as_ref()) else {
                    continue;
                };
                if let Some(dst) = lib.get_mut(scene_mat_name) {
                    dst.albedo_texture = src_mat.albedo_texture.clone();
                    dst.normal_texture = src_mat.normal_texture.clone();
                    dst.metallic_roughness_texture = src_mat.metallic_roughness_texture.clone();
                    dst.base_color = [1.0, 1.0, 1.0, dst.base_color[3]];
                    dst.linear_color_factors = true;
                    dst.roughness = src_mat.roughness;
                    dst.metallic = src_mat.metallic;
                    dst.pbr_ext.normal_scale = src_mat.pbr_ext.normal_scale;
                    dst.pbr_ext.occlusion_strength = src_mat.pbr_ext.occlusion_strength;
                    dst.pbr_ext.uv_scale = src_mat.pbr_ext.uv_scale;
                    report.scene_materials_bound += 1;
                    unique_applied.insert(lib_mat_id.clone());
                } else {
                    let mut cloned = src_mat.clone();
                    cloned.name = scene_mat_name.clone();
                    lib.insert(cloned);
                    report.scene_materials_bound += 1;
                    unique_applied.insert(lib_mat_id.clone());
                }
            }
        }
    }
    report.unique_library_materials_applied = unique_applied.len();
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dragon_material_pipeline_end_to_end_and_normal_validity() {
        let root = std::env::temp_dir().join(format!("rde_m68_mat_test_{}", std::process::id()));
        let src = root.join("src");
        let out_tex = root.join("out_tex");
        let out_mat = root.join("out_mat");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(src.join("01_FACADES/FAC001_Cream_Plaster")).unwrap();
        fs::create_dir_all(src.join("06_METALS/MTL001_Black_Painted_Iron")).unwrap();
        fs::create_dir_all(src.join("04_SIDEWALKS/PAV012_Curb_Concrete")).unwrap();

        // Create synthetic 64×64 test textures + 1 reference file
        let mut plaster = RgbImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let g = 180u8.saturating_add(((x + y * 3) % 24) as u8);
                plaster.put_pixel(x, y, Rgb([g, g.saturating_sub(8), g.saturating_sub(24)]));
            }
        }
        let p_path = src.join("01_FACADES/FAC001_Cream_Plaster/BaseColor_source.png");
        plaster.save(&p_path).unwrap();
        let orig_hash = blake3::hash(&fs::read(&p_path).unwrap()).to_hex().to_string();

        let mut metal = RgbImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let v = 42u8.saturating_add(((x ^ y) % 18) as u8);
                metal.put_pixel(x, y, Rgb([v, v, v + 4]));
            }
        }
        metal
            .save(src.join("06_METALS/MTL001_Black_Painted_Iron/BaseColor_source.png"))
            .unwrap();
        plaster
            .save(src.join("04_SIDEWALKS/PAV012_Curb_Concrete/Curb_Transition_Reference.png"))
            .unwrap();

        let opts = DragonMaterialProcessOptions {
            target_resolution: 64,
            aux_resolution: 64,
            ..Default::default()
        };
        let report = process_texture_collection(&src, &out_tex, &out_mat, &opts).unwrap();
        assert_eq!(report.total_originals_analyzed, 3);
        assert_eq!(report.materials_identified, 2);
        assert_eq!(report.textures_discarded, 1); // Reference image discarded cleanly
        assert_eq!(report.normal_maps_generated, 2);
        assert_eq!(report.orm_packed_maps_generated, 2);
        assert_eq!(report.metallic_maps_generated, 1);

        // Original file MUST remain 100% unchanged
        assert_eq!(
            blake3::hash(&fs::read(&p_path).unwrap()).to_hex().to_string(),
            orig_hash
        );

        // Verify Normal Map unit length & +Z orientation + portable relative paths
        for e in &report.entries {
            assert!(!e.basecolor_path.contains(':'), "Must be portable relative path");
            let nm_file = out_tex.join(format!("{}_normal.png", e.material_id));
            let nm = image::open(&nm_file).unwrap().to_rgb8();
            for p in nm.pixels() {
                let nx = p[0] as f32 / 255.0 * 2.0 - 1.0;
                let ny = p[1] as f32 / 255.0 * 2.0 - 1.0;
                let nz = p[2] as f32 / 255.0 * 2.0 - 1.0;
                let len = (nx * nx + ny * ny + nz * nz).sqrt();
                assert!((len - 1.0).abs() < 0.04, "Normal must be unit-length, got {len}");
                assert!(nz > 0.0, "Tangent-space normal Z must face outward");
            }
            let orm_file = out_tex.join(format!("{}_orm.png", e.material_id));
            let orm = image::open(&orm_file).unwrap().to_rgb8();
            if e.category == MaterialSurfaceCategory::FacadePlaster {
                assert!(orm.pixels().all(|p| p[2] == 0), "Dielectric plaster must have metallic=0");
            } else if e.category == MaterialSurfaceCategory::Metal {
                assert!(orm.pixels().any(|p| p[2] > 20), "Painted metal must have metallic>0 on worn edges");
            }
        }

        let _ = fs::remove_dir_all(&root);
    }
}
