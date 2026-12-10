//! Mandato 35 WS03 & WS32: Automatic Semantic Classification of HDRIs vs PBR Data/Color Textures
//! and Automatic PBR Material Set Directory Discovery (read-only, non-destructive).
//!
//! Eliminates the Mandato 34 failure mode where single-channel (`Y:HALF`) or 1:1 RGB OpenEXR PBR
//! roughness/normal maps were misclassified as equirectangular HDRIs.

use engine_core::material::{Material, MaterialBlendMode, PhysicalSurfaceType};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AssetSemanticRole {
    HdriEnvironment,
    BaseColor,
    Roughness,
    Metallic,
    NormalGl,
    NormalDx,
    AmbientOcclusion,
    Height,
    Displacement,
    Opacity,
    Emissive,
    PackedOrm,
    PackedRma,
    Mask,
    Lightmap,
    DataTexture,
    ThumbnailPreview,
    AmbiguousData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextureColorSpacePolicy {
    /// Display-referred sRGB color maps (`BaseColor`, LDR `Emissive`).
    Srgb,
    /// Non-color linear scalar/vector data (`Roughness`, `Metallic`, `Normal`, `AO`, `Height`, `Opacity`, `ORM`).
    /// MUST NEVER undergo sRGB gamma decode!
    LinearData,
    /// Scene-linear HDR radiance (`HdriEnvironment`, HDR `Emissive`).
    LinearHdr,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticClassification {
    pub path: String,
    pub role: AssetSemanticRole,
    pub color_space: TextureColorSpacePolicy,
    pub confidence: f32,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub channels: Vec<String>,
    pub manual_override_applied: bool,
    pub diagnostic: String,
}

impl SemanticClassification {
    /// True ONLY when the asset is verified as an equirectangular environment HDRI (never a PBR EXR map).
    pub fn is_valid_hdri_environment(&self) -> bool {
        self.role == AssetSemanticRole::HdriEnvironment && self.confidence >= 0.75
    }
}

/// Lightweight read-only OpenEXR header parser (`dataWindow` + `channels`, reads <= 32 KiB).
pub fn inspect_exr_header_readonly(path: &Path) -> Option<(u32, u32, Vec<String>)> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; 32 * 1024];
    let n = f.read(&mut buf).ok()?;
    buf.truncate(n);
    if buf.len() < 16 || &buf[0..4] != b"\x76\x2f\x31\x01" {
        return None;
    }
    let mut i = 8usize;
    let mut dims: Option<(u32, u32)> = None;
    let mut chans: Vec<String> = Vec::new();
    while i < buf.len() && buf[i] != 0 {
        let n_end = buf[i..].iter().position(|&b| b == 0)? + i;
        let name = std::str::from_utf8(&buf[i..n_end]).ok()?;
        let t_start = n_end + 1;
        let t_end = buf.get(t_start..)?.iter().position(|&b| b == 0)? + t_start;
        let sz_off = t_end + 1;
        if sz_off + 4 > buf.len() {
            break;
        }
        let size = u32::from_le_bytes([buf[sz_off], buf[sz_off + 1], buf[sz_off + 2], buf[sz_off + 3]]) as usize;
        let val_off = sz_off + 4;
        if val_off + size > buf.len() {
            break;
        }
        let val = &buf[val_off..val_off + size];
        if name == "dataWindow" && val.len() >= 16 {
            let x0 = i32::from_le_bytes([val[0], val[1], val[2], val[3]]);
            let y0 = i32::from_le_bytes([val[4], val[5], val[6], val[7]]);
            let x1 = i32::from_le_bytes([val[8], val[9], val[10], val[11]]);
            let y1 = i32::from_le_bytes([val[12], val[13], val[14], val[15]]);
            if x1 >= x0 && y1 >= y0 {
                dims = Some(((x1 - x0 + 1) as u32, (y1 - y0 + 1) as u32));
            }
        } else if name == "channels" {
            let mut j = 0usize;
            while j < val.len() && val[j] != 0 {
                let Some(rel_end) = val[j..].iter().position(|&b| b == 0) else { break };
                let e = j + rel_end;
                if let Ok(cn) = std::str::from_utf8(&val[j..e]) {
                    chans.push(cn.to_ascii_uppercase());
                }
                j = e + 1 + 16;
            }
        }
        i = val_off + size;
    }
    let (w, h) = dims?;
    Some((w, h, chans))
}

fn inspect_ldr_dimensions_readonly(path: &Path, ext: &str) -> Option<(u32, u32)> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut b = [0u8; 4096];
    let n = f.read(&mut b).ok()?;
    let s = &b[..n];
    if ext == "png" && s.len() >= 24 && &s[0..8] == b"\x89PNG\r\n\x1a\n" {
        let w = u32::from_be_bytes([s[16], s[17], s[18], s[19]]);
        let h = u32::from_be_bytes([s[20], s[21], s[22], s[23]]);
        return Some((w, h));
    }
    if matches!(ext, "jpg" | "jpeg") && s.len() >= 12 && s[0] == 0xFF && s[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < s.len() {
            if s[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = s[i + 1];
            if matches!(m, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) {
                let h = u16::from_be_bytes([s[i + 5], s[i + 6]]) as u32;
                let w = u16::from_be_bytes([s[i + 7], s[i + 8]]) as u32;
                return Some((w, h));
            }
            if m == 0xD8 || m == 0xD9 || (0xD0..=0xD7).contains(&m) {
                i += 2;
                continue;
            }
            let seg = u16::from_be_bytes([s[i + 2], s[i + 3]]) as usize;
            if seg < 2 {
                break;
            }
            i += 2 + seg;
        }
    }
    None
}

fn role_color_space(role: AssetSemanticRole, is_hdr_format: bool) -> TextureColorSpacePolicy {
    match role {
        AssetSemanticRole::HdriEnvironment => TextureColorSpacePolicy::LinearHdr,
        AssetSemanticRole::BaseColor | AssetSemanticRole::ThumbnailPreview => {
            if is_hdr_format {
                TextureColorSpacePolicy::LinearHdr
            } else {
                TextureColorSpacePolicy::Srgb
            }
        }
        AssetSemanticRole::Emissive | AssetSemanticRole::Lightmap => {
            if is_hdr_format {
                TextureColorSpacePolicy::LinearHdr
            } else {
                TextureColorSpacePolicy::Srgb
            }
        }
        _ => TextureColorSpacePolicy::LinearData,
    }
}

fn naming_role(stem_low: &str) -> Option<(AssetSemanticRole, f32)> {
    if stem_low.contains("_nor_dx") || stem_low.contains("normaldx") || stem_low.ends_with("_normal_dx") {
        return Some((AssetSemanticRole::NormalDx, 0.99));
    }
    if stem_low.contains("_nor_gl")
        || stem_low.contains("normalgl")
        || stem_low.contains("_nor_")
        || stem_low.ends_with("_nor")
        || stem_low.contains("_normal")
        || stem_low.ends_with("_nrm")
    {
        return Some((AssetSemanticRole::NormalGl, 0.99));
    }
    if stem_low.contains("_orm") || stem_low.contains("_arm_") || stem_low.ends_with("_arm") {
        return Some((AssetSemanticRole::PackedOrm, 0.98));
    }
    if stem_low.contains("_rma") {
        return Some((AssetSemanticRole::PackedRma, 0.98));
    }
    if stem_low.contains("roughness") || stem_low.contains("_rough") {
        return Some((AssetSemanticRole::Roughness, 0.99));
    }
    if stem_low.contains("metalness") || stem_low.contains("metallic") || stem_low.contains("_metal") {
        return Some((AssetSemanticRole::Metallic, 0.99));
    }
    if stem_low.contains("ambientocclusion") || stem_low.contains("_ao_") || stem_low.ends_with("_ao") || stem_low.contains("_occ") {
        return Some((AssetSemanticRole::AmbientOcclusion, 0.99));
    }
    if stem_low.contains("displacement") || stem_low.contains("_disp") {
        return Some((AssetSemanticRole::Displacement, 0.98));
    }
    if stem_low.contains("_height") || stem_low.ends_with("height") {
        return Some((AssetSemanticRole::Height, 0.97));
    }
    if stem_low.contains("opacity") || stem_low.contains("_alpha") {
        return Some((AssetSemanticRole::Opacity, 0.98));
    }
    if stem_low.contains("emission") || stem_low.contains("emissive") {
        return Some((AssetSemanticRole::Emissive, 0.98));
    }
    if stem_low.contains("lightmap") {
        return Some((AssetSemanticRole::Lightmap, 0.95));
    }
    if stem_low.contains("_mask") {
        return Some((AssetSemanticRole::Mask, 0.93));
    }
    if stem_low.contains("_color")
        || stem_low.contains("_basecolor")
        || stem_low.contains("_albedo")
        || stem_low.contains("_diff")
        || stem_low.contains("diffuse")
    {
        return Some((AssetSemanticRole::BaseColor, 0.99));
    }
    None
}

/// Classifies an image/EXR/HDR asset semantically without modifying the file.
pub fn classify_asset_file(path: &Path, manual_override: Option<AssetSemanticRole>) -> SemanticClassification {
    let path_str = path.display().to_string();
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    let is_hdr_fmt = matches!(ext.as_str(), "exr" | "hdr");
    let stem_low = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    let full_low = path_str.replace('\\', "/").to_ascii_lowercase();

    let (mut width, mut height, mut channels) = (None, None, Vec::new());
    if ext == "exr" {
        if let Some((w, h, ch)) = inspect_exr_header_readonly(path) {
            width = Some(w);
            height = Some(h);
            channels = ch;
        }
    } else if matches!(ext.as_str(), "png" | "jpg" | "jpeg") {
        if let Some((w, h)) = inspect_ldr_dimensions_readonly(path, &ext) {
            width = Some(w);
            height = Some(h);
            channels = vec!["R".into(), "G".into(), "B".into()];
        }
    }

    if let Some(ov) = manual_override {
        return SemanticClassification {
            path: path_str,
            role: ov,
            color_space: role_color_space(ov, is_hdr_fmt),
            confidence: 1.0,
            width,
            height,
            channels,
            manual_override_applied: true,
            diagnostic: format!("Manual override -> {ov:?}"),
        };
    }

    if ext == "hdr" {
        return SemanticClassification {
            path: path_str,
            role: AssetSemanticRole::HdriEnvironment,
            color_space: TextureColorSpacePolicy::LinearHdr,
            confidence: 0.98,
            width,
            height,
            channels: vec!["R".into(), "G".into(), "B".into()],
            manual_override_applied: false,
            diagnostic: "Radiance .hdr environment map".into(),
        };
    }

    if ext == "exr" {
        let has_rgb = channels.iter().any(|c| c == "R")
            && channels.iter().any(|c| c == "G")
            && channels.iter().any(|c| c == "B");
        let is_single = !channels.is_empty() && !has_rgb;
        let aspect_2_1 = match (width, height) {
            (Some(w), Some(h)) if h > 0 => ((w as f32 / h as f32) - 2.0).abs() < 0.08,
            _ => false,
        };

        // 1. Explicit PBR naming (e.g. `*_rough_4k.exr`, `*_nor_gl_4k.exr`) ALWAYS wins over generic EXR!
        if let Some((role, conf)) = naming_role(&stem_low) {
            return SemanticClassification {
                path: path_str,
                role,
                color_space: role_color_space(role, true),
                confidence: conf,
                width,
                height,
                channels,
                manual_override_applied: false,
                diagnostic: format!("EXR PBR texture map ({role:?}); excluded from HDRI environments"),
            };
        }

        // 2. Single-channel EXR (`Y` or `R` only) can NEVER be an RGB HDRI environment!
        if is_single {
            return SemanticClassification {
                path: path_str,
                role: AssetSemanticRole::DataTexture,
                color_space: TextureColorSpacePolicy::LinearData,
                confidence: 0.94,
                width,
                height,
                channels,
                manual_override_applied: false,
                diagnostic: "Single-channel EXR data map (non-RGB); excluded from HDRI environments".into(),
            };
        }

        // 3. True equirectangular RGB HDRI (2:1 aspect ratio + RGB channels).
        if has_rgb && aspect_2_1 {
            let conf = if full_low.contains("hdri") { 0.99 } else { 0.92 };
            return SemanticClassification {
                path: path_str,
                role: AssetSemanticRole::HdriEnvironment,
                color_space: TextureColorSpacePolicy::LinearHdr,
                confidence: conf,
                width,
                height,
                channels,
                manual_override_applied: false,
                diagnostic: "Verified 2:1 RGB OpenEXR equirectangular HDRI".into(),
            };
        }

        // 4. Square or unreadable EXR -> safe non-HDRI classification.
        return SemanticClassification {
            path: path_str,
            role: AssetSemanticRole::AmbiguousData,
            color_space: TextureColorSpacePolicy::LinearData,
            confidence: 0.55,
            width,
            height,
            channels,
            manual_override_applied: false,
            diagnostic: "Non-equirectangular or ambiguous EXR; safely excluded from auto-HDRI loading".into(),
        };
    }

    if let Some((role, conf)) = naming_role(&stem_low) {
        return SemanticClassification {
            path: path_str,
            role,
            color_space: role_color_space(role, is_hdr_fmt),
            confidence: conf,
            width,
            height,
            channels,
            manual_override_applied: false,
            diagnostic: format!("PBR texture channel ({role:?})"),
        };
    }

    if ext == "png" && width.unwrap_or(4096) <= 1024 && full_low.contains("texture pbr/") {
        return SemanticClassification {
            path: path_str,
            role: AssetSemanticRole::ThumbnailPreview,
            color_space: TextureColorSpacePolicy::Srgb,
            confidence: 0.93,
            width,
            height,
            channels,
            manual_override_applied: false,
            diagnostic: "Material preview thumbnail PNG".into(),
        };
    }

    SemanticClassification {
        path: path_str,
        role: AssetSemanticRole::AmbiguousData,
        color_space: TextureColorSpacePolicy::Srgb,
        confidence: 0.50,
        width,
        height,
        channels,
        manual_override_applied: false,
        diagnostic: "Generic/unclassified texture".into(),
    }
}

/// Recursively scans `root` and returns ONLY verified equirectangular `.hdr`/`.exr` environment maps
/// (zero false positives on `*_rough_4k.exr` or `*_nor_gl_4k.exr`).
pub fn find_verified_hdri_files(root: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if matches!(
                p.extension().and_then(|s| s.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
                Some("hdr" | "exr")
            ) && classify_asset_file(&p, None).is_valid_hdri_environment()
            {
                out.push(p);
            }
        }
    }
    let mut v = Vec::new();
    walk(root, &mut v);
    v.sort();
    v
}

/// Mandato 35 WS32: An auto-discovered PBR material set from a folder of loose texture maps.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DiscoveredPbrMaterialSet {
    pub name: String,
    pub directory: PathBuf,
    pub base_color: Option<PathBuf>,
    pub roughness: Option<PathBuf>,
    pub metallic: Option<PathBuf>,
    pub normal_gl: Option<PathBuf>,
    pub normal_dx: Option<PathBuf>,
    pub ambient_occlusion: Option<PathBuf>,
    pub displacement: Option<PathBuf>,
    pub opacity: Option<PathBuf>,
    pub emissive: Option<PathBuf>,
    pub packed_orm: Option<PathBuf>,
    pub packed_rma: Option<PathBuf>,
}

impl DiscoveredPbrMaterialSet {
    /// Converts this discovered PBR set into a ready-to-render `Material` (preferring OpenGL `+Y` normals
    /// and marking `is_user_local_asset = true` so user assets are never confused with engine presets).
    pub fn to_material(&self) -> Material {
        let mut m = Material::preset(&self.name, PhysicalSurfaceType::Custom);
        m.linear_color_factors = true;
        m.base_color = [1.0, 1.0, 1.0, 1.0];
        m.roughness = 1.0;
        m.metallic = if self.metallic.is_some() || self.packed_orm.is_some() || self.packed_rma.is_some() {
            1.0
        } else {
            0.0
        };
        m.pbr_ext.is_user_local_asset = true;
        if let Some(ref p) = self.base_color {
            m.albedo_texture = Some(p.display().to_string());
        }
        if let Some(ref p) = self.normal_gl.as_ref().or(self.normal_dx.as_ref()) {
            m.normal_texture = Some(p.display().to_string());
        }
        if let Some(ref p) = self
            .packed_orm
            .as_ref()
            .or(self.packed_rma.as_ref())
            .or(self.roughness.as_ref())
        {
            m.metallic_roughness_texture = Some(p.display().to_string());
        }
        if let Some(ref p) = self.ambient_occlusion {
            m.pbr_ext.occlusion_texture = Some(p.display().to_string());
        }
        if let Some(ref p) = self.emissive {
            m.emissive_texture = Some(p.display().to_string());
            m.emissive = [1.0, 1.0, 1.0];
            m.emissive_strength = 2.0;
        }
        if self.opacity.is_some() {
            m.blend_mode = MaterialBlendMode::Masked;
            m.alpha_cutoff = 0.5;
        }
        m
    }
}

fn strip_channel_suffix(stem: &str) -> Option<String> {
    let low = stem.to_ascii_lowercase();
    let suffixes = [
        "_ambientocclusion",
        "_displacement",
        "_basecolor",
        "_roughness",
        "_metalness",
        "_metallic",
        "_normalgl",
        "_normaldx",
        "_emission",
        "_emissive",
        "_opacity",
        "_nor_gl_4k",
        "_nor_dx_4k",
        "_rough_4k",
        "_metal_4k",
        "_diff_4k",
        "_disp_4k",
        "_arm_4k",
        "_orm_4k",
        "_ao_4k",
        "_nor_gl",
        "_nor_dx",
        "_albedo",
        "_color",
        "_rough",
        "_metal",
        "_diff",
        "_disp",
        "_orm",
        "_arm",
        "_rma",
        "_ao",
    ];
    for suf in suffixes {
        if low.ends_with(suf) && stem.len() > suf.len() {
            let mut base = stem[..stem.len() - suf.len()].to_string();
            for res_tag in ["_4K-JPG", "_4k-jpg", "_2K-JPG", "_8K-JPG", "_4K-PNG", "_4k"] {
                if base.ends_with(res_tag) && base.len() > res_tag.len() {
                    base.truncate(base.len() - res_tag.len());
                }
            }
            return Some(base);
        }
    }
    None
}

/// Recursively discovers all PBR material sets under `root` without modifying any files.
pub fn discover_pbr_material_sets(root: &Path) -> Vec<DiscoveredPbrMaterialSet> {
    fn walk(d: &Path, map: &mut BTreeMap<(PathBuf, String), DiscoveredPbrMaterialSet>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, map);
                continue;
            }
            let ext = p.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
            if !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "exr") {
                continue;
            }
            let cls = classify_asset_file(&p, None);
            if matches!(
                cls.role,
                AssetSemanticRole::HdriEnvironment
                    | AssetSemanticRole::ThumbnailPreview
                    | AssetSemanticRole::AmbiguousData
            ) {
                continue;
            }
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
            let Some(base_name) = strip_channel_suffix(stem) else { continue };
            let dir = p.parent().unwrap_or(d).to_path_buf();
            let set = map.entry((dir.clone(), base_name.clone())).or_insert_with(|| DiscoveredPbrMaterialSet {
                name: base_name,
                directory: dir,
                ..Default::default()
            });
            match cls.role {
                AssetSemanticRole::BaseColor => set.base_color = Some(p),
                AssetSemanticRole::Roughness => set.roughness = Some(p),
                AssetSemanticRole::Metallic => set.metallic = Some(p),
                AssetSemanticRole::NormalGl => set.normal_gl = Some(p),
                AssetSemanticRole::NormalDx => set.normal_dx = Some(p),
                AssetSemanticRole::AmbientOcclusion => set.ambient_occlusion = Some(p),
                AssetSemanticRole::Displacement | AssetSemanticRole::Height => set.displacement = Some(p),
                AssetSemanticRole::Opacity => set.opacity = Some(p),
                AssetSemanticRole::Emissive => set.emissive = Some(p),
                AssetSemanticRole::PackedOrm => set.packed_orm = Some(p),
                AssetSemanticRole::PackedRma => set.packed_rma = Some(p),
                _ => {}
            }
        }
    }
    let mut map = BTreeMap::new();
    walk(root, &mut map);
    map.into_values()
        .filter(|s| s.base_color.is_some() || s.normal_gl.is_some() || s.packed_orm.is_some())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_minimal_exr(path: &Path, w: i32, h: i32, channels: &[&str]) {
        let mut b = Vec::new();
        b.extend_from_slice(b"\x76\x2f\x31\x01");
        b.extend_from_slice(&2u32.to_le_bytes());
        // channels attribute
        b.extend_from_slice(b"channels\0chlist\0");
        let mut ch_payload = Vec::new();
        for c in channels {
            ch_payload.extend_from_slice(c.as_bytes());
            ch_payload.push(0);
            ch_payload.extend_from_slice(&1i32.to_le_bytes()); // HALF
            ch_payload.extend_from_slice(&[0u8; 12]);
        }
        ch_payload.push(0);
        b.extend_from_slice(&(ch_payload.len() as u32).to_le_bytes());
        b.extend_from_slice(&ch_payload);
        // dataWindow attribute
        b.extend_from_slice(b"dataWindow\0box2i\0");
        b.extend_from_slice(&16u32.to_le_bytes());
        for v in [0i32, 0, w - 1, h - 1] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.push(0); // end of header
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn distinguishes_equirect_hdri_from_single_channel_and_normal_exr() {
        let dir = std::env::temp_dir().join("rde_m35_sem_cls");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let hdri = dir.join("hangar_interior_4k.exr");
        write_minimal_exr(&hdri, 4096, 2048, &["B", "G", "R"]);
        let c_hdri = classify_asset_file(&hdri, None);
        assert!(c_hdri.is_valid_hdri_environment(), "{c_hdri:?}");
        assert_eq!(c_hdri.color_space, TextureColorSpacePolicy::LinearHdr);

        let rough = dir.join("red_brick_floor_rough_4k.exr");
        write_minimal_exr(&rough, 4096, 4096, &["Y"]);
        let c_rough = classify_asset_file(&rough, None);
        assert!(!c_rough.is_valid_hdri_environment());
        assert_eq!(c_rough.role, AssetSemanticRole::Roughness);
        assert_eq!(c_rough.color_space, TextureColorSpacePolicy::LinearData);

        let anon_single = dir.join("mystery_map.exr");
        write_minimal_exr(&anon_single, 4096, 2048, &["Y"]);
        let c_anon = classify_asset_file(&anon_single, None);
        assert!(!c_anon.is_valid_hdri_environment());
        assert_eq!(c_anon.role, AssetSemanticRole::DataTexture);

        let norm = dir.join("japanese_stone_wall_nor_gl_4k.exr");
        write_minimal_exr(&norm, 4096, 4096, &["B", "G", "R"]);
        let c_norm = classify_asset_file(&norm, None);
        assert!(!c_norm.is_valid_hdri_environment());
        assert_eq!(c_norm.role, AssetSemanticRole::NormalGl);
        assert_eq!(c_norm.color_space, TextureColorSpacePolicy::LinearData);

        // Manual override works cleanly
        let c_ov = classify_asset_file(&anon_single, Some(AssetSemanticRole::Height));
        assert_eq!(c_ov.role, AssetSemanticRole::Height);
        assert!(c_ov.manual_override_applied);

        let verified = find_verified_hdri_files(&dir);
        assert_eq!(verified, vec![hdri]);
    }
}
