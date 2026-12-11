//! Windows / Vulkan 1.3 Direct BCn Texture Compression & Offline Mipmap Pipeline (`engine_assets::texture_bcn`).
//!
//! Targets desktop Windows Vulkan GPUs directly (NVIDIA, AMD, Intel) without runtime Basis/ETC1S transcoding:
//! - `AlbedoSrgb`  -> `BC1_RGBA_SRGB_BLOCK` (4 bpp, -87.5% VRAM, mipmaps generated in linear space!)
//! - `NormalMap`   -> `BC5_UNORM_BLOCK`     (8 bpp, -75.0% VRAM, 2-channel XY with per-mip re-normalization!)
//! - `LinearMask`  -> `BC4_UNORM_BLOCK`     (4 bpp, -87.5% VRAM, single-channel AO/Roughness/Metallic/Height)
//! - Persistent `.etex` DDC binary format (LZ4 + `blake3`) for instant zero-recompress warm loads.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const ETEX_MAGIC: [u8; 4] = *b"ETEX";
pub const ETEX_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u32)]
pub enum BcnFormat {
    Bc1RgbaSrgb = 1,
    Bc4Unorm = 2,
    Bc5Unorm = 3,
}

impl BcnFormat {
    #[inline]
    pub const fn block_bytes(self) -> usize {
        match self {
            Self::Bc1RgbaSrgb | Self::Bc4Unorm => 8,
            Self::Bc5Unorm => 16,
        }
    }

    pub fn from_u32(v: u32) -> Option<Self> {
        match v {
            1 => Some(Self::Bc1RgbaSrgb),
            2 => Some(Self::Bc4Unorm),
            3 => Some(Self::Bc5Unorm),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextureProfile {
    AlbedoSrgb,
    NormalMap,
    LinearMask,
}

impl TextureProfile {
    pub const fn target_format(self) -> BcnFormat {
        match self {
            Self::AlbedoSrgb => BcnFormat::Bc1RgbaSrgb,
            Self::NormalMap => BcnFormat::Bc5Unorm,
            Self::LinearMask => BcnFormat::Bc4Unorm,
        }
    }
}

/// Pre-compressed GPU-ready BCn texture with full offline mipmap chain.
#[derive(Debug, Clone)]
pub struct CookedBcnTexture {
    pub width: u32,
    pub height: u32,
    pub format: BcnFormat,
    /// Pre-compressed BCn bytes for each mip level (mip 0 .. N-1).
    pub mips: Vec<Vec<u8>>,
}

impl CookedBcnTexture {
    pub fn total_vram_bytes(&self) -> usize {
        self.mips.iter().map(|m| m.len()).sum()
    }

    pub fn mip_dimensions(&self, level: usize) -> (u32, u32) {
        let w = (self.width >> level).max(1);
        let h = (self.height >> level).max(1);
        (w, h)
    }
}

#[inline]
fn srgb_to_linear_u8(c: u8) -> f32 {
    let x = c as f32 / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb_u8(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let s = if l <= 0.0031308 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

/// Downsamples an RGBA8 mip level 2×2 using physically correct color-space handling.
fn downsample_rgba(src: &[u8], w: u32, h: u32, profile: TextureProfile) -> (u32, u32, Vec<u8>) {
    let nw = (w / 2).max(1);
    let nh = (h / 2).max(1);
    let mut dst = vec![0u8; (nw * nh * 4) as usize];

    for y in 0..nh {
        for x in 0..nw {
            let sx = (x * 2).min(w - 1);
            let sy = (y * 2).min(h - 1);
            let sx1 = (sx + 1).min(w - 1);
            let sy1 = (sy + 1).min(h - 1);
            let coords = [(sx, sy), (sx1, sy), (sx, sy1), (sx1, sy1)];

            let out_idx = ((y * nw + x) * 4) as usize;
            match profile {
                TextureProfile::AlbedoSrgb => {
                    let (mut r, mut g, mut b, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    for (cx, cy) in coords {
                        let i = ((cy * w + cx) * 4) as usize;
                        r += srgb_to_linear_u8(src[i]);
                        g += srgb_to_linear_u8(src[i + 1]);
                        b += srgb_to_linear_u8(src[i + 2]);
                        a += src[i + 3] as f32 / 255.0;
                    }
                    dst[out_idx] = linear_to_srgb_u8(r * 0.25);
                    dst[out_idx + 1] = linear_to_srgb_u8(g * 0.25);
                    dst[out_idx + 2] = linear_to_srgb_u8(b * 0.25);
                    dst[out_idx + 3] = ((a * 0.25 * 255.0) + 0.5).clamp(0.0, 255.0) as u8;
                }
                TextureProfile::NormalMap => {
                    // Average decoded normal vectors and re-normalize to prevent distant normal flattening!
                    let (mut nx, mut ny, mut nz) = (0.0f32, 0.0f32, 0.0f32);
                    for (cx, cy) in coords {
                        let i = ((cy * w + cx) * 4) as usize;
                        nx += (src[i] as f32 / 255.0) * 2.0 - 1.0;
                        ny += (src[i + 1] as f32 / 255.0) * 2.0 - 1.0;
                        nz += (src[i + 2] as f32 / 255.0) * 2.0 - 1.0;
                    }
                    let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-5);
                    dst[out_idx] = (((nx / len) * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
                    dst[out_idx + 1] = (((ny / len) * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
                    dst[out_idx + 2] = (((nz / len) * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
                    dst[out_idx + 3] = 255;
                }
                TextureProfile::LinearMask => {
                    let mut sum = [0u32; 4];
                    for (cx, cy) in coords {
                        let i = ((cy * w + cx) * 4) as usize;
                        for c in 0..4 {
                            sum[c] += src[i + c] as u32;
                        }
                    }
                    for c in 0..4 {
                        dst[out_idx + c] = ((sum[c] + 2) >> 2) as u8;
                    }
                }
            }
        }
    }
    (nw, nh, dst)
}

#[inline]
fn pack_rgb565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) >> 3) << 11) | (((g as u16) >> 2) << 5) | ((b as u16) >> 3)
}

#[inline]
fn unpack_rgb565(c: u16) -> [i32; 3] {
    let r = ((c >> 11) & 31) as i32;
    let g = ((c >> 5) & 63) as i32;
    let b = (c & 31) as i32;
    [
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
    ]
}

/// Encodes a single 4×4 RGBA block into an 8-byte BC1 (DXT1) block.
fn encode_bc1_block(rgba: &[[u8; 4]; 16]) -> [u8; 8] {
    let mut min_c = [255u8; 3];
    let mut max_c = [0u8; 3];
    for p in rgba {
        for c in 0..3 {
            min_c[c] = min_c[c].min(p[c]);
            max_c[c] = max_c[c].max(p[c]);
        }
    }
    // Slight inset (1/16) improves RMS error on smooth gradients
    for c in 0..3 {
        let inset = (max_c[c] - min_c[c]) >> 4;
        min_c[c] = min_c[c].saturating_add(inset);
        max_c[c] = max_c[c].saturating_sub(inset);
    }
    let mut c0 = pack_rgb565(max_c[0], max_c[1], max_c[2]);
    let mut c1 = pack_rgb565(min_c[0], min_c[1], min_c[2]);
    if c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
    }
    let p0 = unpack_rgb565(c0);
    let p1 = unpack_rgb565(c1);
    let palette = if c0 > c1 {
        [
            p0,
            p1,
            [
                (2 * p0[0] + p1[0] + 1) / 3,
                (2 * p0[1] + p1[1] + 1) / 3,
                (2 * p0[2] + p1[2] + 1) / 3,
            ],
            [
                (p0[0] + 2 * p1[0] + 1) / 3,
                (p0[1] + 2 * p1[1] + 1) / 3,
                (p0[2] + 2 * p1[2] + 1) / 3,
            ],
        ]
    } else {
        [
            p0,
            p1,
            [
                (p0[0] + p1[0]) / 2,
                (p0[1] + p1[1]) / 2,
                (p0[2] + p1[2]) / 2,
            ],
            [0, 0, 0],
        ]
    };

    let mut indices = 0u32;
    let pal_len = if c0 > c1 { 4 } else { 3 };
    for (i, px) in rgba.iter().enumerate() {
        let mut best_idx = 0u32;
        let mut best_err = i32::MAX;
        for (pi, pal) in palette.iter().take(pal_len).enumerate() {
            let dr = px[0] as i32 - pal[0];
            let dg = px[1] as i32 - pal[1];
            let db = px[2] as i32 - pal[2];
            let err = dr * dr + dg * dg + db * db;
            if err < best_err {
                best_err = err;
                best_idx = pi as u32;
            }
        }
        indices |= best_idx << (i * 2);
    }

    let mut out = [0u8; 8];
    out[0..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());
    out[4..8].copy_from_slice(&indices.to_le_bytes());
    out
}

/// Encodes a single 4×4 single-channel block into an 8-byte BC4 block (also used twice for BC5).
fn encode_bc4_block(vals: &[u8; 16]) -> [u8; 8] {
    let mut lo = 255u8;
    let mut hi = 0u8;
    for &v in vals {
        lo = lo.min(v);
        hi = hi.max(v);
    }
    let a0 = hi;
    let a1 = lo;
    let mut pal = [0i32; 8];
    pal[0] = a0 as i32;
    pal[1] = a1 as i32;
    if a0 > a1 {
        for k in 1..=6 {
            pal[k + 1] = ((7 - k as i32) * a0 as i32 + (k as i32) * a1 as i32 + 3) / 7;
        }
    } else {
        for k in 1..=4 {
            pal[k + 1] = ((5 - k as i32) * a0 as i32 + (k as i32) * a1 as i32 + 2) / 5;
        }
        pal[6] = 0;
        pal[7] = 255;
    }

    let mut bits = 0u64;
    for (i, &v) in vals.iter().enumerate() {
        let vi = v as i32;
        let mut best_idx = 0u64;
        let mut best_err = i32::MAX;
        for (pi, &p) in pal.iter().enumerate() {
            let err = (vi - p).abs();
            if err < best_err {
                best_err = err;
                best_idx = pi as u64;
            }
        }
        bits |= best_idx << (i * 3);
    }

    let mut out = [0u8; 8];
    out[0] = a0;
    out[1] = a1;
    let b_bytes = bits.to_le_bytes();
    out[2..8].copy_from_slice(&b_bytes[0..6]);
    out
}

fn compress_mip_bcn(rgba: &[u8], w: u32, h: u32, fmt: BcnFormat) -> Vec<u8> {
    let bx = w.div_ceil(4);
    let by = h.div_ceil(4);
    let bsz = fmt.block_bytes();
    let mut out = vec![0u8; (bx * by) as usize * bsz];

    for ty in 0..by {
        for tx in 0..bx {
            let mut block = [[0u8; 4]; 16];
            for py in 0..4 {
                let sy = (ty * 4 + py).min(h - 1);
                for px in 0..4 {
                    let sx = (tx * 4 + px).min(w - 1);
                    let i = ((sy * w + sx) * 4) as usize;
                    block[(py * 4 + px) as usize] =
                        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]];
                }
            }
            let dst = ((ty * bx + tx) as usize) * bsz;
            match fmt {
                BcnFormat::Bc1RgbaSrgb => {
                    out[dst..dst + 8].copy_from_slice(&encode_bc1_block(&block));
                }
                BcnFormat::Bc4Unorm => {
                    let mut ch = [0u8; 16];
                    for i in 0..16 {
                        ch[i] = block[i][0];
                    }
                    out[dst..dst + 8].copy_from_slice(&encode_bc4_block(&ch));
                }
                BcnFormat::Bc5Unorm => {
                    let mut cx = [0u8; 16];
                    let mut cy = [0u8; 16];
                    for i in 0..16 {
                        cx[i] = block[i][0];
                        cy[i] = block[i][1];
                    }
                    out[dst..dst + 8].copy_from_slice(&encode_bc4_block(&cx));
                    out[dst + 8..dst + 16].copy_from_slice(&encode_bc4_block(&cy));
                }
            }
        }
    }
    out
}

/// Compresses an RGBA8 image into a full mipmapped BCn texture according to `profile`.
pub fn cook_rgba_to_bcn(
    rgba: &[u8],
    width: u32,
    height: u32,
    profile: TextureProfile,
) -> Result<CookedBcnTexture> {
    if width == 0 || height == 0 || rgba.len() < (width * height * 4) as usize {
        bail!("Invalid RGBA texture dimensions {}x{}", width, height);
    }
    let fmt = profile.target_format();
    let mip_count = (width.max(height) as f32).log2().floor() as usize + 1;
    let mut mips = Vec::with_capacity(mip_count);

    let mut cur_w = width;
    let mut cur_h = height;
    let mut cur_data = rgba[..(width * height * 4) as usize].to_vec();

    for level in 0..mip_count {
        mips.push(compress_mip_bcn(&cur_data, cur_w, cur_h, fmt));
        if level + 1 < mip_count {
            let (nw, nh, next) = downsample_rgba(&cur_data, cur_w, cur_h, profile);
            cur_w = nw;
            cur_h = nh;
            cur_data = next;
        }
    }

    Ok(CookedBcnTexture {
        width,
        height,
        format: fmt,
        mips,
    })
}

/// Serializes a `CookedBcnTexture` into a compact LZ4-compressed `.etex` binary file.
pub fn save_cooked_bcn_file(path: &Path, tex: &CookedBcnTexture) -> Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let mut payload = Vec::new();
    payload.extend_from_slice(&tex.width.to_le_bytes());
    payload.extend_from_slice(&tex.height.to_le_bytes());
    payload.extend_from_slice(&(tex.format as u32).to_le_bytes());
    payload.extend_from_slice(&(tex.mips.len() as u32).to_le_bytes());
    for mip in &tex.mips {
        payload.extend_from_slice(&(mip.len() as u32).to_le_bytes());
        payload.extend_from_slice(mip);
    }
    let comp = lz4_flex::compress_prepend_size(&payload);
    let hash = blake3::hash(&comp);
    let mut out = Vec::with_capacity(40 + comp.len());
    out.extend_from_slice(&ETEX_MAGIC);
    out.extend_from_slice(&ETEX_VERSION.to_le_bytes());
    out.extend_from_slice(hash.as_bytes());
    out.extend_from_slice(&comp);
    fs::write(path, out)?;
    Ok(())
}

/// Loads & verifies a `.etex` binary file back into a `CookedBcnTexture`.
pub fn load_cooked_bcn_file(path: &Path) -> Result<CookedBcnTexture> {
    let bytes = fs::read(path)?;
    if bytes.len() < 40 || bytes[0..4] != ETEX_MAGIC {
        bail!("Invalid .etex magic");
    }
    let ver = u32::from_le_bytes(bytes[4..8].try_into()?);
    if ver != ETEX_VERSION {
        bail!("Unsupported .etex version {}", ver);
    }
    let expected = &bytes[8..40];
    let comp = &bytes[40..];
    if blake3::hash(comp).as_bytes() != expected {
        bail!("Corrupted .etex blake3 checksum");
    }
    let raw = lz4_flex::decompress_size_prepended(comp)
        .map_err(|e| anyhow::anyhow!("ETEX LZ4 decompress failed: {}", e))?;
    if raw.len() < 16 {
        bail!("Truncated .etex payload");
    }
    let width = u32::from_le_bytes(raw[0..4].try_into()?);
    let height = u32::from_le_bytes(raw[4..8].try_into()?);
    let format = BcnFormat::from_u32(u32::from_le_bytes(raw[8..12].try_into()?))
        .ok_or_else(|| anyhow::anyhow!("Unknown BcnFormat"))?;
    let mip_count = u32::from_le_bytes(raw[12..16].try_into()?) as usize;
    let mut cur = 16usize;
    let mut mips = Vec::with_capacity(mip_count);
    for _ in 0..mip_count {
        if cur + 4 > raw.len() {
            bail!("Truncated .etex mip table");
        }
        let len = u32::from_le_bytes(raw[cur..cur + 4].try_into()?) as usize;
        cur += 4;
        if cur + len > raw.len() {
            bail!("Truncated .etex mip data");
        }
        mips.push(raw[cur..cur + len].to_vec());
        cur += len;
    }
    Ok(CookedBcnTexture {
        width,
        height,
        format,
        mips,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bcn_compression_ratios_and_mipmap_chain() {
        let (w, h) = (64u32, 64u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                rgba[i] = (x * 4) as u8;
                rgba[i + 1] = (y * 4) as u8;
                rgba[i + 2] = 200;
                rgba[i + 3] = 255;
            }
        }
        let raw_with_mips = (w * h * 4) as usize * 4 / 3;
        let bc1 = cook_rgba_to_bcn(&rgba, w, h, TextureProfile::AlbedoSrgb).expect("BC1");
        let bc5 = cook_rgba_to_bcn(&rgba, w, h, TextureProfile::NormalMap).expect("BC5");
        let bc4 = cook_rgba_to_bcn(&rgba, w, h, TextureProfile::LinearMask).expect("BC4");

        assert_eq!(bc1.mips.len(), 7); // 64, 32, 16, 8, 4, 2, 1
        assert!(
            bc1.total_vram_bytes() <= raw_with_mips / 4,
            "BC1 should save >75% VRAM"
        );
        assert!(
            bc4.total_vram_bytes() <= raw_with_mips / 4,
            "BC4 should save >75% VRAM"
        );
        assert!(
            bc5.total_vram_bytes() <= raw_with_mips / 2,
            "BC5 should save >50% VRAM"
        );
    }
}
