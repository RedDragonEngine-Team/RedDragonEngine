//! Procedural Texture Generator, Non-Destructive Image Processing & VRAM Streaming Residency Manager
//! (`engine_assets::procedural_textures`).
//!
//! Covers:
//! - Deterministic procedural synthesis: Value/Perlin FBM, Worley Cellular, Wood Grain, Brick Wall,
//!   Rusted Metal, Concrete, Checkerboard
//! - Non-destructive processing: Brightness/Contrast, Saturation, Sobel Height-to-Normal, Invert Normal Y,
//!   ORM Channel Packing (AO=R, Roughness=G, Metallic=B)
//! - VRAM-budgeted Texture Mip Streaming & Residency Manager with distance/screen-size priority & LRU eviction

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProceduralTextureKind {
    PerlinFbm,
    WorleyCellular,
    WoodGrain,
    BrickWall,
    MetalRust,
    ConcreteNoise,
    Checker,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProceduralTextureDesc {
    pub kind: ProceduralTextureKind,
    pub width: u32,
    pub height: u32,
    pub seed: u32,
    pub scale: f32,
    pub octaves: u32,
    pub color_a: [u8; 3],
    pub color_b: [u8; 3],
}

impl Default for ProceduralTextureDesc {
    fn default() -> Self {
        Self {
            kind: ProceduralTextureKind::PerlinFbm,
            width: 256,
            height: 256,
            seed: 42,
            scale: 6.0,
            octaves: 4,
            color_a: [54, 58, 64],
            color_b: [176, 182, 190],
        }
    }
}

/// Generated RGBA8 texture buffer with optional derived height field (`0.0..=1.0`).
#[derive(Debug, Clone)]
pub struct GeneratedTexture {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    pub height_map: Vec<f32>,
}

#[inline]
fn hash2d(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut n = (ix.wrapping_mul(374761393))
        .wrapping_add(iy.wrapping_mul(668265263))
        .wrapping_add((seed as i32).wrapping_mul(1442695041)) as u32;
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) as f32) / (u32::MAX as f32)
}

#[inline]
fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn value_noise_2d(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = smoothstep(x - x.floor());
    let fy = smoothstep(y - y.floor());
    let a = hash2d(ix, iy, seed);
    let b = hash2d(ix + 1, iy, seed);
    let c = hash2d(ix, iy + 1, seed);
    let d = hash2d(ix + 1, iy + 1, seed);
    let ab = a + (b - a) * fx;
    let cd = c + (d - c) * fx;
    ab + (cd - ab) * fy
}

fn fbm_2d(x: f32, y: f32, seed: u32, octaves: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for o in 0..octaves.clamp(1, 8) {
        sum += amp * value_noise_2d(x * freq, y * freq, seed.wrapping_add(o * 101));
        norm += amp;
        amp *= 0.5;
        freq *= 2.02;
    }
    if norm > 0.0 {
        sum / norm
    } else {
        0.5
    }
}

fn worley_2d(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let mut min_d2 = 9.0f32;
    for dy in -1..=1 {
        for dx in -1..=1 {
            let cx = ix + dx;
            let cy = iy + dy;
            let px = cx as f32 + hash2d(cx, cy, seed);
            let py = cy as f32 + hash2d(cx, cy, seed.wrapping_add(7919));
            let d2 = (px - x) * (px - x) + (py - y) * (py - y);
            if d2 < min_d2 {
                min_d2 = d2;
            }
        }
    }
    min_d2.sqrt().clamp(0.0, 1.0)
}

/// Synthesizes a deterministic procedural RGBA8 + height texture.
pub fn generate_procedural_texture(desc: &ProceduralTextureDesc) -> GeneratedTexture {
    let w = desc.width.clamp(8, 2048);
    let h = desc.height.clamp(8, 2048);
    let count = (w * h) as usize;
    let mut rgba8 = vec![255u8; count * 4];
    let mut height_map = vec![0.5f32; count];
    let scale = desc.scale.max(0.5);

    for py in 0..h {
        let v = py as f32 / h as f32;
        for px in 0..w {
            let u = px as f32 / w as f32;
            let t = match desc.kind {
                ProceduralTextureKind::PerlinFbm => {
                    fbm_2d(u * scale, v * scale, desc.seed, desc.octaves)
                }
                ProceduralTextureKind::WorleyCellular => {
                    1.0 - worley_2d(u * scale, v * scale, desc.seed)
                }
                ProceduralTextureKind::WoodGrain => {
                    let warp =
                        fbm_2d(u * scale * 0.5, v * scale * 2.5, desc.seed, desc.octaves) * 2.2;
                    let rings =
                        ((u * scale * 3.0 + warp) * std::f32::consts::TAU).sin() * 0.5 + 0.5;
                    (rings * 0.75
                        + fbm_2d(
                            u * scale * 4.0,
                            v * scale * 1.0,
                            desc.seed.wrapping_add(7),
                            2,
                        ) * 0.25)
                        .clamp(0.0, 1.0)
                }
                ProceduralTextureKind::BrickWall => {
                    let rows = scale.max(2.0);
                    let cols = (scale * 0.5).max(1.0);
                    let ry = v * rows;
                    let row_i = ry.floor() as i32;
                    let rx = u * cols + if row_i % 2 == 0 { 0.0 } else { 0.5 };
                    let fx = rx.fract();
                    let fy = ry.fract();
                    let mortar = fx < 0.06 || fy < 0.10;
                    if mortar {
                        0.12
                    } else {
                        let var = hash2d(rx.floor() as i32, row_i, desc.seed) * 0.2;
                        (0.68
                            + var
                            + fbm_2d(
                                u * scale * 3.0,
                                v * scale * 3.0,
                                desc.seed.wrapping_add(3),
                                2,
                            ) * 0.12)
                            .clamp(0.0, 1.0)
                    }
                }
                ProceduralTextureKind::MetalRust => {
                    let base = fbm_2d(u * scale, v * scale, desc.seed, desc.octaves);
                    let blotch =
                        worley_2d(u * scale * 1.4, v * scale * 1.4, desc.seed.wrapping_add(17));
                    (base * 0.65 + (1.0 - blotch) * 0.35).clamp(0.0, 1.0)
                }
                ProceduralTextureKind::ConcreteNoise => {
                    let coarse = fbm_2d(u * scale, v * scale, desc.seed, desc.octaves);
                    let fine = value_noise_2d(
                        u * scale * 8.0,
                        v * scale * 8.0,
                        desc.seed.wrapping_add(31),
                    );
                    (coarse * 0.72 + fine * 0.28).clamp(0.0, 1.0)
                }
                ProceduralTextureKind::Checker => {
                    let cx = (u * scale).floor() as i32;
                    let cy = (v * scale).floor() as i32;
                    if (cx + cy) & 1 == 0 {
                        0.9
                    } else {
                        0.1
                    }
                }
            };
            let idx = (py * w + px) as usize;
            height_map[idx] = t;
            let o = idx * 4;
            for ch in 0..3 {
                let a = desc.color_a[ch] as f32;
                let b = desc.color_b[ch] as f32;
                rgba8[o + ch] = (a + (b - a) * t).clamp(0.0, 255.0) as u8;
            }
            rgba8[o + 3] = 255;
        }
    }
    GeneratedTexture {
        width: w,
        height: h,
        rgba8,
        height_map,
    }
}

/// Generates a tangent-space RGB normal map from a scalar `height_map` using a 3x3 Sobel kernel.
pub fn height_to_normal_map(width: u32, height: u32, height_map: &[f32], strength: f32) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    if w == 0 || h == 0 || height_map.len() < w.saturating_mul(h) {
        return Vec::new();
    }
    let mut out = vec![0u8; w * h * 4];
    let sample = |x: i32, y: i32| -> f32 {
        let wx = x.rem_euclid(w as i32) as usize;
        let wy = y.rem_euclid(h as i32) as usize;
        height_map[wy * w + wx]
    };
    let s = strength.max(0.01);
    for y in 0..h {
        for x in 0..w {
            let ix = x as i32;
            let iy = y as i32;
            let tl = sample(ix - 1, iy - 1);
            let l = sample(ix - 1, iy);
            let bl = sample(ix - 1, iy + 1);
            let tr = sample(ix + 1, iy - 1);
            let r = sample(ix + 1, iy);
            let br = sample(ix + 1, iy + 1);
            let t = sample(ix, iy - 1);
            let b = sample(ix, iy + 1);

            let dx = (tr + 2.0 * r + br) - (tl + 2.0 * l + bl);
            let dy = (bl + 2.0 * b + br) - (tl + 2.0 * t + tr);
            let nx = -dx * s;
            let ny = -dy * s;
            let nz = 1.0f32;
            let inv_len = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt();

            let o = (y * w + x) * 4;
            out[o] = ((nx * inv_len * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
            out[o + 1] = ((ny * inv_len * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
            out[o + 2] = ((nz * inv_len * 0.5 + 0.5) * 255.0).clamp(0.0, 255.0) as u8;
            out[o + 3] = 255;
        }
    }
    out
}

/// Non-destructive channel packing (AO -> R, Roughness -> G, Metallic -> B) for GPU efficiency.
pub fn pack_orm_texture(ao: &[u8], roughness: &[u8], metallic: &[u8]) -> Vec<u8> {
    let n = ao.len().min(roughness.len()).min(metallic.len());
    let mut out = vec![255u8; n * 4];
    for i in 0..n {
        out[i * 4] = ao[i];
        out[i * 4 + 1] = roughness[i];
        out[i * 4 + 2] = metallic[i];
        out[i * 4 + 3] = 255;
    }
    out
}

/// Non-destructive brightness / contrast / normal-Y-invert filter on an RGBA8 copy.
pub fn apply_brightness_contrast(rgba8: &[u8], brightness: f32, contrast: f32) -> Vec<u8> {
    let mut out = rgba8.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        for ch in px.iter_mut().take(3) {
            let v = *ch as f32 / 255.0;
            let adj = ((v - 0.5) * contrast + 0.5 + brightness).clamp(0.0, 1.0);
            *ch = (adj * 255.0) as u8;
        }
    }
    out
}

pub fn invert_normal_y(rgba8: &[u8]) -> Vec<u8> {
    let mut out = rgba8.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        px[1] = 255u8.saturating_sub(px[1]);
    }
    out
}

// ============================================================================
// VRAM-BUDGETED TEXTURE STREAMING & MIP RESIDENCY MANAGER (§18)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamedTextureEntry {
    pub id: String,
    pub full_res_bytes: usize,
    pub max_mip_levels: u32,
    pub resident_top_mip: u32, // 0 = full res, higher = lower res mip
    pub last_used_frame: u64,
    pub priority_score: f32,
}

impl StreamedTextureEntry {
    pub fn resident_bytes(&self) -> usize {
        let shift = self.resident_top_mip.saturating_mul(2).min(20);
        (self.full_res_bytes >> shift).max(256)
    }
}

/// Manages GPU texture mip residency within a strict VRAM budget using distance, visibility, and LRU eviction.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TextureStreamingManager {
    pub vram_budget_bytes: usize,
    pub current_frame: u64,
    pub entries: HashMap<String, StreamedTextureEntry>,
}

impl TextureStreamingManager {
    pub fn new(vram_budget_mb: usize) -> Self {
        Self {
            vram_budget_bytes: vram_budget_mb.max(16) * 1024 * 1024,
            current_frame: 0,
            entries: HashMap::new(),
        }
    }

    pub fn register(&mut self, id: impl Into<String>, full_res_bytes: usize, max_mip_levels: u32) {
        let id = id.into();
        let lowest = max_mip_levels.saturating_sub(1);
        self.entries.insert(
            id.clone(),
            StreamedTextureEntry {
                id,
                full_res_bytes: full_res_bytes.max(256),
                max_mip_levels: max_mip_levels.max(1),
                resident_top_mip: lowest,
                last_used_frame: 0,
                priority_score: 0.0,
            },
        );
    }

    /// Updates texture priority based on camera distance, visibility, and screen-space coverage (0..1).
    pub fn request_texture(
        &mut self,
        id: &str,
        distance_m: f32,
        visible: bool,
        screen_coverage: f32,
    ) {
        if let Some(e) = self.entries.get_mut(id) {
            e.last_used_frame = self.current_frame;
            let vis_w = if visible { 1.0 } else { 0.15 };
            let dist_w = 1.0 / (distance_m.max(0.5));
            e.priority_score =
                (vis_w * (screen_coverage.clamp(0.01, 1.0) * 4.0 + dist_w)).max(0.001);
            // Desired top mip from distance
            let desired_mip = if !visible {
                e.max_mip_levels.saturating_sub(1)
            } else if distance_m < 8.0 {
                0
            } else if distance_m < 24.0 {
                1.min(e.max_mip_levels.saturating_sub(1))
            } else if distance_m < 64.0 {
                2.min(e.max_mip_levels.saturating_sub(1))
            } else {
                3.min(e.max_mip_levels.saturating_sub(1))
            };
            e.resident_top_mip = desired_mip;
        }
    }

    pub fn total_resident_bytes(&self) -> usize {
        self.entries.values().map(|e| e.resident_bytes()).sum()
    }

    /// Enforces `vram_budget_bytes` by progressively downgrading lowest-priority / stalest mips.
    /// Returns the number of mip demotions performed.
    pub fn enforce_budget(&mut self) -> usize {
        self.current_frame += 1;
        let mut demotions = 0usize;
        while self.total_resident_bytes() > self.vram_budget_bytes {
            // Find the lowest-priority texture that can still drop a mip level
            let victim = self
                .entries
                .values()
                .filter(|e| e.resident_top_mip + 1 < e.max_mip_levels)
                .min_by(|a, b| {
                    a.priority_score
                        .partial_cmp(&b.priority_score)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.last_used_frame.cmp(&b.last_used_frame))
                })
                .map(|e| e.id.clone());
            if let Some(vid) = victim {
                if let Some(e) = self.entries.get_mut(&vid) {
                    e.resident_top_mip += 1;
                    demotions += 1;
                }
            } else {
                break;
            }
        }
        demotions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_procedural_textures_normal_map_and_orm_packing() {
        let tex = generate_procedural_texture(&ProceduralTextureDesc {
            kind: ProceduralTextureKind::BrickWall,
            width: 64,
            height: 64,
            seed: 7,
            scale: 4.0,
            octaves: 3,
            color_a: [90, 50, 42],
            color_b: [185, 86, 62],
        });
        assert_eq!(tex.rgba8.len(), 64 * 64 * 4);
        let nrm = height_to_normal_map(64, 64, &tex.height_map, 2.5);
        assert_eq!(nrm.len(), 64 * 64 * 4);
        // Normal Z channel should predominantly point outward (> 128)
        let avg_z: f32 = nrm.chunks_exact(4).map(|p| p[2] as f32).sum::<f32>() / (64.0 * 64.0);
        assert!(
            avg_z > 150.0,
            "Normal map Z should point outward: {}",
            avg_z
        );

        let inv = invert_normal_y(&nrm);
        assert_eq!(inv[1], 255 - nrm[1]);

        let orm = pack_orm_texture(&vec![240; 16], &vec![120; 16], &vec![10; 16]);
        assert_eq!(orm[0], 240);
        assert_eq!(orm[1], 120);
        assert_eq!(orm[2], 10);
    }

    #[test]
    fn test_vram_streaming_budget_enforces_mip_eviction() {
        let mut mgr = TextureStreamingManager::new(16); // 16 MB budget
        for i in 0..8 {
            mgr.register(format!("tex_{}", i), 4 * 1024 * 1024, 6); // 8 x 4MB = 32MB full res
            mgr.request_texture(
                &format!("tex_{}", i),
                if i < 2 { 2.0 } else { 5.0 + i as f32 },
                true,
                0.5,
            );
        }
        assert!(mgr.total_resident_bytes() > mgr.vram_budget_bytes);
        let demotions = mgr.enforce_budget();
        assert!(demotions > 0);
        assert!(mgr.total_resident_bytes() <= mgr.vram_budget_bytes);
        // Closest high-priority texture stays at mip 0
        assert_eq!(mgr.entries["tex_0"].resident_top_mip, 0);
    }
}
