//! Photorealistic Victorian Gothic Horror Mansion Builder (`templates/victorian_mansion.rs`).
//! Generates:
//! - High-resolution procedural PBR textures (512x512 Albedo + Tangent-Space Normal + Roughness/Metallic)
//!   cached on disk under `assets/textures/victorian/` and uploaded directly to Vulkan VRAM.
//! - Detailed multi-part procedural Gothic 3D meshes (`MeshData`): fluted Corinthian columns,
//!   pointed Gothic ceiling arches, wrought-iron 6-candle chandelier, grandfather clock, carved stone
//!   fireplace with glowing embers, packed Victorian bookshelves, antique typewriter, mullioned Gothic
//!   windows, wall sconces, ornate double doors, and haunted oil portraits.

use crate::EditorApp;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::mesh::{MeshData, Vertex};
use engine_core::world::{Entity, LightComponent, Transform};
use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};
use glam::{Quat, Vec3};
use image::{ImageBuffer, Rgba};
use std::path::{Path, PathBuf};

// ============================================================================
// 1. PROCEDURAL PBR TEXTURE GENERATOR (ALBEDO + NORMAL + METALLIC/ROUGHNESS)
// ============================================================================

#[inline]
fn hash2(x: i32, y: i32) -> f32 {
    let mut n = (x.wrapping_mul(374761393)).wrapping_add(y.wrapping_mul(668265263));
    n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n ^ (n >> 16)) as u32) as f32 / u32::MAX as f32
}

#[inline]
fn value_noise(x: f32, y: f32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = x - xi as f32;
    let yf = y - yi as f32;
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);
    let a = hash2(xi, yi);
    let b = hash2(xi + 1, yi);
    let c = hash2(xi, yi + 1);
    let d = hash2(xi + 1, yi + 1);
    (a * (1.0 - u) + b * u) * (1.0 - v) + (c * (1.0 - u) + d * u) * v
}

fn fbm(mut x: f32, mut y: f32, octaves: u32) -> f32 {
    let mut val = 0.0;
    let mut amp = 0.5;
    for _ in 0..octaves {
        val += amp * value_noise(x, y);
        x *= 2.03;
        y *= 2.03;
        amp *= 0.5;
    }
    val
}

fn height_to_normal_png(height: &[f32], w: u32, h: u32, strength: f32, out_path: &Path) {
    let mut img = ImageBuffer::<Rgba<u8>, Vec<u8>>::new(w, h);
    let idx = |x: i32, y: i32| -> f32 {
        let wx = x.rem_euclid(w as i32) as usize;
        let wy = y.rem_euclid(h as i32) as usize;
        height[wy * w as usize + wx]
    };
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let dx = (idx(x + 1, y) - idx(x - 1, y)) * strength;
            let dy = (idx(x, y + 1) - idx(x, y - 1)) * strength;
            let n = Vec3::new(-dx, -dy, 1.0).normalize();
            img.put_pixel(
                x as u32,
                y as u32,
                Rgba([
                    ((n.x * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8,
                    ((n.y * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8,
                    ((n.z * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8,
                    255,
                ]),
            );
        }
    }
    let _ = img.save(out_path);
}

struct GeneratedPbrSet {
    albedo: PathBuf,
    normal: PathBuf,
    mr: PathBuf,
}

fn ensure_victorian_textures(dir: &Path) -> Vec<(&'static str, GeneratedPbrSet)> {
    let _ = std::fs::create_dir_all(dir);
    let sz: u32 = 512;
    let mut sets = Vec::new();

    // Helper: only regenerate if albedo PNG doesn't exist yet (instant subsequent loads!)
    let mut make_set = |key: &'static str,
                        gen_fn: &dyn Fn(u32, u32) -> (Vec<[u8; 4]>, Vec<f32>, Vec<[u8; 4]>, f32)| {
        let albedo = dir.join(format!("{}_albedo.png", key));
        let normal = dir.join(format!("{}_normal.png", key));
        let mr = dir.join(format!("{}_mr.png", key));
        if !albedo.exists() || !normal.exists() || !mr.exists() {
            let (alb_px, height, mr_px, norm_str) = gen_fn(sz, sz);
            let mut alb_img = ImageBuffer::<Rgba<u8>, Vec<u8>>::new(sz, sz);
            let mut mr_img = ImageBuffer::<Rgba<u8>, Vec<u8>>::new(sz, sz);
            for y in 0..sz {
                for x in 0..sz {
                    let i = (y * sz + x) as usize;
                    alb_img.put_pixel(x, y, Rgba(alb_px[i]));
                    mr_img.put_pixel(x, y, Rgba(mr_px[i]));
                }
            }
            let _ = alb_img.save(&albedo);
            let _ = mr_img.save(&mr);
            height_to_normal_png(&height, sz, sz, norm_str, &normal);
        }
        sets.push((key, GeneratedPbrSet { albedo, normal, mr }));
    };

    // 1. Aged Dark Victorian Oak Parquet (planks, wood grain, wear & damp stains)
    make_set("vic_parquet", &|w, h| {
        let n = (w * h) as usize;
        let mut alb = vec![[0u8; 4]; n];
        let mut hgt = vec![0.5f32; n];
        let mut mr = vec![[0u8; 4]; n];
        for y in 0..h {
            for x in 0..w {
                let u = x as f32 / w as f32;
                let v = y as f32 / h as f32;
                let plank_row = (v * 8.0).floor() as i32;
                let stagger = if plank_row % 2 == 0 { 0.0 } else { 0.5 };
                let pu = (u * 3.0 + stagger).fract();
                let pv = (v * 8.0).fract();
                let seam = if pu < 0.015 || pu > 0.985 || pv < 0.025 || pv > 0.975 { 0.0 } else { 1.0 };
                let plank_seed = hash2(plank_row, (u * 3.0 + stagger).floor() as i32);
                let grain = fbm(u * 10.0 + plank_seed * 17.0, v * 70.0, 4);
                let grime = fbm(u * 5.0, v * 5.0, 3);
                let tone = (0.14 + 0.12 * plank_seed + 0.09 * grain) * (0.68 + 0.32 * grime) * (0.28 + 0.72 * seam);
                let r = (tone * 1.15 * 255.0).clamp(0.0, 255.0) as u8;
                let g = (tone * 0.76 * 255.0).clamp(0.0, 255.0) as u8;
                let b = (tone * 0.48 * 255.0).clamp(0.0, 255.0) as u8;
                let i = (y * w + x) as usize;
                alb[i] = [r, g, b, 255];
                hgt[i] = seam * (0.45 + 0.35 * grain);
                let rough = ((0.42 + 0.36 * (1.0 - grime) + 0.2 * (1.0 - seam)).clamp(0.18, 0.95) * 255.0) as u8;
                mr[i] = [255, rough, 0, 255];
            }
        }
        (alb, hgt, mr, 4.5)
    });

    // 2. Decaying Blood-Burgundy Victorian Damask Wallpaper with damp mold & peeling grime
    make_set("vic_wallpaper", &|w, h| {
        let n = (w * h) as usize;
        let mut alb = vec![[0u8; 4]; n];
        let mut hgt = vec![0.5f32; n];
        let mut mr = vec![[0u8; 4]; n];
        for y in 0..h {
            for x in 0..w {
                let u = x as f32 / w as f32;
                let v = y as f32 / h as f32;
                let stripe = ((u * 24.0 * std::f32::consts::PI).sin() * 0.5 + 0.5).powf(2.0);
                // Ornate damask diamond motif
                let du = ((u * 6.0).fract() - 0.5).abs() * 2.0;
                let dv = ((v * 6.0).fract() - 0.5).abs() * 2.0;
                let diamond = (1.0 - (du + dv)).clamp(0.0, 1.0);
                let filigree = ((diamond * 9.0).sin() * 0.5 + 0.5) * (diamond > 0.15) as i32 as f32;
                let mold = fbm(u * 6.5, v * 6.5, 4);
                let damp = ((v - 0.65).max(0.0) * 2.2 + (0.22 - v).max(0.0) * 1.8) * mold;
                let decay = (1.0 - damp * 0.72).clamp(0.22, 1.0);
                let base_r = (0.24 + 0.12 * stripe + 0.11 * filigree) * decay;
                let base_g = (0.055 + 0.04 * filigree + 0.04 * damp) * decay;
                let base_b = (0.065 + 0.025 * stripe) * decay;
                let i = (y * w + x) as usize;
                alb[i] = [
                    (base_r * 255.0).clamp(0.0, 255.0) as u8,
                    (base_g * 255.0).clamp(0.0, 255.0) as u8,
                    (base_b * 255.0).clamp(0.0, 255.0) as u8,
                    255,
                ];
                hgt[i] = 0.4 + 0.25 * filigree + 0.15 * stripe - 0.2 * damp;
                let rough = ((0.76 - 0.18 * filigree + 0.18 * damp).clamp(0.35, 0.96) * 255.0) as u8;
                mr[i] = [255, rough, (filigree * 38.0) as u8, 255];
            }
        }
        (alb, hgt, mr, 3.2)
    });

    // 3. Carved Dark Mahogany Wainscoting (recessed Victorian wall panels)
    make_set("vic_wainscoting", &|w, h| {
        let n = (w * h) as usize;
        let mut alb = vec![[0u8; 4]; n];
        let mut hgt = vec![0.5f32; n];
        let mut mr = vec![[0u8; 4]; n];
        for y in 0..h {
            for x in 0..w {
                let u = x as f32 / w as f32;
                let v = y as f32 / h as f32;
                let pu = (u * 3.0).fract();
                let pv = v;
                let in_panel = pu > 0.12 && pu < 0.88 && pv > 0.14 && pv < 0.86;
                let in_bevel = pu > 0.08 && pu < 0.92 && pv > 0.10 && pv < 0.90 && !in_panel;
                let grain = fbm(u * 28.0, v * 8.0, 4);
                let elev = if in_bevel { 0.85 } else if in_panel { 0.35 } else { 0.65 };
                let tone = (0.11 + 0.07 * grain) * (0.7 + 0.35 * elev);
                let i = (y * w + x) as usize;
                alb[i] = [
                    (tone * 1.25 * 255.0).clamp(0.0, 255.0) as u8,
                    (tone * 0.72 * 255.0).clamp(0.0, 255.0) as u8,
                    (tone * 0.48 * 255.0).clamp(0.0, 255.0) as u8,
                    255,
                ];
                hgt[i] = elev + 0.1 * grain;
                let rough = ((0.38 + 0.28 * grain).clamp(0.22, 0.85) * 255.0) as u8;
                mr[i] = [255, rough, 0, 255];
            }
        }
        (alb, hgt, mr, 5.5)
    });

    // 4. Damp Gothic Ashlar Stone (columns, fireplace, arches)
    make_set("vic_stone", &|w, h| {
        let n = (w * h) as usize;
        let mut alb = vec![[0u8; 4]; n];
        let mut hgt = vec![0.5f32; n];
        let mut mr = vec![[0u8; 4]; n];
        for y in 0..h {
            for x in 0..w {
                let u = x as f32 / w as f32;
                let v = y as f32 / h as f32;
                let row = (v * 6.0).floor() as i32;
                let off = if row % 2 == 0 { 0.0 } else { 0.5 };
                let bu = (u * 3.0 + off).fract();
                let bv = (v * 6.0).fract();
                let mortar = if bu < 0.03 || bu > 0.97 || bv < 0.045 || bv > 0.955 { 0.0 } else { 1.0 };
                let bseed = hash2(row, (u * 3.0 + off).floor() as i32);
                let tex = fbm(u * 14.0, v * 14.0, 4);
                let moss = fbm(u * 7.0 + 3.1, v * 7.0, 3);
                let val = (0.16 + 0.11 * bseed + 0.12 * tex) * (0.35 + 0.65 * mortar);
                let moss_tint = ((moss - 0.58).max(0.0) * 0.25) * mortar;
                let i = (y * w + x) as usize;
                alb[i] = [
                    ((val * 0.94) * 255.0).clamp(0.0, 255.0) as u8,
                    ((val * 0.96 + moss_tint) * 255.0).clamp(0.0, 255.0) as u8,
                    ((val * 1.02) * 255.0).clamp(0.0, 255.0) as u8,
                    255,
                ];
                hgt[i] = mortar * (0.45 + 0.55 * tex);
                let rough = ((0.72 + 0.22 * (1.0 - tex)).clamp(0.45, 0.98) * 255.0) as u8;
                mr[i] = [255, rough, 0, 255];
            }
        }
        (alb, hgt, mr, 6.0)
    });

    // 5. Blood-Stained Ornate Crimson Victorian Carpet Runner
    make_set("vic_carpet", &|w, h| {
        let n = (w * h) as usize;
        let mut alb = vec![[0u8; 4]; n];
        let mut hgt = vec![0.5f32; n];
        let mut mr = vec![[0u8; 4]; n];
        for y in 0..h {
            for x in 0..w {
                let u = x as f32 / w as f32;
                let v = y as f32 / h as f32;
                let border = (u < 0.11 || u > 0.89) && (u > 0.04 && u < 0.96);
                let inner_line = (u > 0.13 && u < 0.155) || (u > 0.845 && u < 0.87);
                let weave = fbm(u * 48.0, v * 48.0, 3);
                let stain_n = fbm(u * 5.0 + 2.0, v * 5.0 + 4.0, 4);
                let blood_spot = (((u - 0.55).powi(2) * 5.0 + (v - 0.42).powi(2) * 2.5).sqrt() < 0.36 + 0.12 * stain_n) as i32 as f32;
                let (mut r, mut g, mut b): (f32, f32, f32) = if border || inner_line {
                    (0.54 * (0.75 + 0.25 * weave), 0.39 * (0.75 + 0.25 * weave), 0.12)
                } else {
                    (0.32 * (0.78 + 0.22 * weave), 0.045, 0.055)
                };
                if blood_spot > 0.5 {
                    r = r * 0.55 + 0.14;
                    g *= 0.25;
                    b *= 0.25;
                }
                let i = (y * w + x) as usize;
                alb[i] = [
                    (r * 255.0).clamp(0.0, 255.0) as u8,
                    (g * 255.0).clamp(0.0, 255.0) as u8,
                    (b * 255.0).clamp(0.0, 255.0) as u8,
                    255,
                ];
                hgt[i] = 0.45 + 0.35 * weave;
                let rough = if blood_spot > 0.5 { 92u8 } else { 225u8 };
                mr[i] = [255, rough, 0, 255];
            }
        }
        (alb, hgt, mr, 3.0)
    });

    // 6. Haunted Victorian Oil Portrait (creepy chiaroscuro figure with hollow eyes & gilt frame)
    make_set("vic_portrait", &|w, h| {
        let n = (w * h) as usize;
        let mut alb = vec![[0u8; 4]; n];
        let mut hgt = vec![0.5f32; n];
        let mut mr = vec![[0u8; 4]; n];
        for y in 0..h {
            for x in 0..w {
                let u = x as f32 / w as f32;
                let v = y as f32 / h as f32;
                let frame = u < 0.09 || u > 0.91 || v < 0.08 || v > 0.92;
                let crackle = fbm(u * 26.0, v * 26.0, 3);
                let i = (y * w + x) as usize;
                if frame {
                    let g_val = 0.38 + 0.22 * crackle;
                    alb[i] = [(g_val * 255.0) as u8, (g_val * 0.78 * 255.0) as u8, (g_val * 0.28 * 255.0) as u8, 255];
                    hgt[i] = 0.85 + 0.1 * crackle;
                    mr[i] = [255, 95, 195, 255];
                } else {
                    // Eerie pale Victorian silhouette with sunken dark eyes
                    let dx = u - 0.5;
                    let dy_head = (v - 0.36) * 1.25;
                    let head = ((dx * dx * 9.5 + dy_head * dy_head * 6.5) < 0.22) as i32 as f32;
                    let torso = ((dx.abs() < 0.26) && v > 0.50) as i32 as f32;
                    let eye_l = ((u - 0.44).powi(2) + (v - 0.35).powi(2)).sqrt() < 0.028;
                    let eye_r = ((u - 0.56).powi(2) + (v - 0.35).powi(2)).sqrt() < 0.028;
                    let mouth = (u - 0.5).abs() < 0.045 && (v - 0.44).abs() < 0.012;
                    let bg = 0.06 + 0.05 * crackle;
                    let (r, g, b): (f32, f32, f32) = if eye_l || eye_r || mouth {
                        (0.02, 0.015, 0.02)
                    } else if head > 0.5 {
                        let shade = (1.0 - (dx * dx * 18.0 + dy_head * dy_head * 10.0)).clamp(0.25, 1.0);
                        (0.46 * shade, 0.41 * shade, 0.37 * shade)
                    } else if torso > 0.5 {
                        (0.09 + 0.03 * crackle, 0.07, 0.07)
                    } else {
                        (bg * 1.1, bg * 0.9, bg * 0.8)
                    };
                    alb[i] = [
                        (r * 255.0).clamp(0.0, 255.0) as u8,
                        (g * 255.0).clamp(0.0, 255.0) as u8,
                        (b * 255.0).clamp(0.0, 255.0) as u8,
                        255,
                    ];
                    hgt[i] = 0.45 + 0.15 * crackle;
                    mr[i] = [255, 155, 0, 255];
                }
            }
        }
        (alb, hgt, mr, 2.5)
    });

    sets
}

// ============================================================================
// 2. PROCEDURAL VICTORIAN GOTHIC 3D MESH BUILDER
// ============================================================================

struct MeshBuilder {
    verts: Vec<Vertex>,
    indices: Vec<u32>,
}

impl MeshBuilder {
    fn new() -> Self {
        Self { verts: Vec::new(), indices: Vec::new() }
    }

    fn add_box(&mut self, center: Vec3, half: Vec3, color: [f32; 4]) {
        let c = center;
        let h = half;
        let faces: [([f32; 3], [[f32; 3]; 4]); 6] = [
            ([0.0, 0.0, 1.0], [[c.x - h.x, c.y - h.y, c.z + h.z], [c.x + h.x, c.y - h.y, c.z + h.z], [c.x + h.x, c.y + h.y, c.z + h.z], [c.x - h.x, c.y + h.y, c.z + h.z]]),
            ([0.0, 0.0, -1.0], [[c.x + h.x, c.y - h.y, c.z - h.z], [c.x - h.x, c.y - h.y, c.z - h.z], [c.x - h.x, c.y + h.y, c.z - h.z], [c.x + h.x, c.y + h.y, c.z - h.z]]),
            ([1.0, 0.0, 0.0], [[c.x + h.x, c.y - h.y, c.z + h.z], [c.x + h.x, c.y - h.y, c.z - h.z], [c.x + h.x, c.y + h.y, c.z - h.z], [c.x + h.x, c.y + h.y, c.z + h.z]]),
            ([-1.0, 0.0, 0.0], [[c.x - h.x, c.y - h.y, c.z - h.z], [c.x - h.x, c.y - h.y, c.z + h.z], [c.x - h.x, c.y + h.y, c.z + h.z], [c.x - h.x, c.y + h.y, c.z - h.z]]),
            ([0.0, 1.0, 0.0], [[c.x - h.x, c.y + h.y, c.z + h.z], [c.x + h.x, c.y + h.y, c.z + h.z], [c.x + h.x, c.y + h.y, c.z - h.z], [c.x - h.x, c.y + h.y, c.z - h.z]]),
            ([0.0, -1.0, 0.0], [[c.x - h.x, c.y - h.y, c.z - h.z], [c.x + h.x, c.y - h.y, c.z - h.z], [c.x + h.x, c.y - h.y, c.z + h.z], [c.x - h.x, c.y - h.y, c.z + h.z]]),
        ];
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        for (n, corners) in faces {
            let base = self.verts.len() as u32;
            for (p, uv) in corners.iter().zip(uvs.iter()) {
                self.verts.push(Vertex { position: *p, normal: n, uv: *uv, color });
            }
            self.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    fn add_cylinder(&mut self, base_center: Vec3, r_bot: f32, r_top: f32, height: f32, segs: u32, flute: f32, color: [f32; 4]) {
        let base_idx = self.verts.len() as u32;
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let a = u * std::f32::consts::TAU;
            let f_mod = 1.0 - flute * (a * 10.0).cos().abs();
            let (ca, sa) = (a.cos(), a.sin());
            let rb = r_bot * f_mod;
            let rt = r_top * f_mod;
            self.verts.push(Vertex {
                position: [base_center.x + ca * rb, base_center.y, base_center.z + sa * rb],
                normal: [ca, 0.0, sa],
                uv: [u * 2.0, 1.0],
                color,
            });
            self.verts.push(Vertex {
                position: [base_center.x + ca * rt, base_center.y + height, base_center.z + sa * rt],
                normal: [ca, 0.0, sa],
                uv: [u * 2.0, 0.0],
                color,
            });
        }
        for i in 0..segs {
            let b = base_idx + i * 2;
            self.indices.extend_from_slice(&[b, b + 2, b + 3, b, b + 3, b + 1]);
        }
    }

    fn finish(self, name: &str) -> MeshData {
        MeshData::new(name, self.verts, self.indices)
    }
}

fn build_fluted_column_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let c = [1.0; 4];
    // Stepped Victorian plinth
    b.add_box(Vec3::new(0.0, 0.16, 0.0), Vec3::new(0.46, 0.16, 0.46), c);
    b.add_box(Vec3::new(0.0, 0.38, 0.0), Vec3::new(0.38, 0.08, 0.38), c);
    // Fluted cylindrical shaft
    b.add_cylinder(Vec3::new(0.0, 0.46, 0.0), 0.30, 0.27, 4.10, 20, 0.06, c);
    // Layered Corinthian capital
    b.add_box(Vec3::new(0.0, 4.62, 0.0), Vec3::new(0.36, 0.08, 0.36), c);
    b.add_box(Vec3::new(0.0, 4.80, 0.0), Vec3::new(0.48, 0.12, 0.48), c);
    b.finish("vic_fluted_column")
}

fn build_gothic_arch_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let c = [1.0; 4];
    let span = 4.9;
    let steps = 12;
    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let tm = 0.5 * (t0 + t1);
        let x = (tm * 2.0 - 1.0) * span;
        // Pointed Gothic lancet profile
        let arch_y = 3.55 + (1.0 - (tm * 2.0 - 1.0).abs().powf(1.45)) * 1.38;
        b.add_box(Vec3::new(x, arch_y, 0.0), Vec3::new(span / steps as f32 + 0.08, 0.22, 0.24), c);
    }
    b.finish("vic_gothic_arch")
}

fn build_chandelier_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let iron = [0.22, 0.22, 0.24, 1.0];
    let wax = [0.95, 0.90, 0.76, 1.0];
    // Hanging chain & central finial
    b.add_cylinder(Vec3::new(0.0, 0.0, 0.0), 0.04, 0.04, 1.55, 8, 0.0, iron);
    b.add_cylinder(Vec3::new(0.0, -0.25, 0.0), 0.14, 0.06, 0.35, 10, 0.0, iron);
    // Wrought-iron ring & 6 candle arms
    for k in 0..6 {
        let a = (k as f32 / 6.0) * std::f32::consts::TAU;
        let (ca, sa) = (a.cos(), a.sin());
        let tip = Vec3::new(ca * 0.72, -0.08, sa * 0.72);
        // Arm spoke
        b.add_box(tip * 0.5 + Vec3::new(0.0, -0.08, 0.0), Vec3::new(0.36 * ca.abs().max(0.08), 0.03, 0.36 * sa.abs().max(0.08)), iron);
        // Candle cup
        b.add_cylinder(tip - Vec3::new(0.0, 0.04, 0.0), 0.07, 0.09, 0.04, 8, 0.0, iron);
        // Wax candle
        b.add_cylinder(tip, 0.032, 0.028, 0.22, 8, 0.0, wax);
    }
    b.finish("vic_chandelier")
}

fn build_fireplace_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let stone = [1.0; 4];
    let dark = [0.10, 0.08, 0.08, 1.0];
    // Left & right carved stone jambs
    b.add_box(Vec3::new(-0.92, 0.85, 0.0), Vec3::new(0.32, 0.85, 0.42), stone);
    b.add_box(Vec3::new(0.92, 0.85, 0.0), Vec3::new(0.32, 0.85, 0.42), stone);
    // Hearth floor slab & dark firebox back
    b.add_box(Vec3::new(0.0, 0.08, 0.08), Vec3::new(1.38, 0.08, 0.56), stone);
    b.add_box(Vec3::new(0.0, 0.75, -0.26), Vec3::new(0.68, 0.72, 0.14), dark);
    // Grand mantel frieze & projecting top shelf
    b.add_box(Vec3::new(0.0, 1.62, 0.02), Vec3::new(1.32, 0.24, 0.46), stone);
    b.add_box(Vec3::new(0.0, 1.92, 0.08), Vec3::new(1.48, 0.10, 0.54), stone);
    // Tall chimney breast up to ceiling
    b.add_box(Vec3::new(0.0, 3.45, -0.08), Vec3::new(1.12, 1.48, 0.36), stone);
    // Charred logs inside firebox
    b.add_box(Vec3::new(-0.12, 0.24, 0.02), Vec3::new(0.32, 0.07, 0.08), [0.16, 0.09, 0.06, 1.0]);
    b.add_box(Vec3::new(0.10, 0.32, -0.02), Vec3::new(0.28, 0.07, 0.08), [0.18, 0.09, 0.06, 1.0]);
    b.finish("vic_fireplace")
}

fn build_grandfather_clock_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let wood = [0.32, 0.19, 0.12, 1.0];
    let brass = [0.85, 0.68, 0.24, 1.0];
    let dial = [0.90, 0.86, 0.74, 1.0];
    // Plinth base
    b.add_box(Vec3::new(0.0, 0.22, 0.0), Vec3::new(0.36, 0.22, 0.24), wood);
    // Waist case
    b.add_box(Vec3::new(0.0, 1.05, 0.0), Vec3::new(0.27, 0.62, 0.20), wood);
    // Brass pendulum disk visible on front
    b.add_cylinder(Vec3::new(0.0, 0.82, 0.21), 0.06, 0.06, 0.02, 10, 0.0, brass);
    // Hood & crown pediment
    b.add_box(Vec3::new(0.0, 1.96, 0.0), Vec3::new(0.34, 0.32, 0.24), wood);
    b.add_box(Vec3::new(0.0, 2.34, 0.0), Vec3::new(0.38, 0.08, 0.26), wood);
    // Clock dial face
    b.add_box(Vec3::new(0.0, 1.96, 0.245), Vec3::new(0.20, 0.20, 0.015), dial);
    // Clock hands
    b.add_box(Vec3::new(0.0, 2.02, 0.262), Vec3::new(0.012, 0.08, 0.008), [0.05, 0.05, 0.05, 1.0]);
    b.add_box(Vec3::new(0.05, 1.96, 0.262), Vec3::new(0.06, 0.012, 0.008), [0.05, 0.05, 0.05, 1.0]);
    b.finish("vic_grandfather_clock")
}

fn build_packed_bookshelf_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let wood = [0.28, 0.16, 0.10, 1.0];
    // Frame (sides, back, top crown, 5 shelves)
    b.add_box(Vec3::new(-0.92, 1.45, 0.0), Vec3::new(0.06, 1.45, 0.26), wood);
    b.add_box(Vec3::new(0.92, 1.45, 0.0), Vec3::new(0.06, 1.45, 0.26), wood);
    b.add_box(Vec3::new(0.0, 1.45, -0.22), Vec3::new(0.92, 1.45, 0.04), wood);
    b.add_box(Vec3::new(0.0, 2.94, 0.03), Vec3::new(1.04, 0.09, 0.31), wood);
    let book_colors: [[f32; 4]; 5] = [
        [0.42, 0.10, 0.10, 1.0],
        [0.12, 0.24, 0.16, 1.0],
        [0.14, 0.16, 0.30, 1.0],
        [0.36, 0.24, 0.10, 1.0],
        [0.24, 0.14, 0.20, 1.0],
    ];
    for s in 0..5 {
        let sy = 0.22 + s as f32 * 0.56;
        b.add_box(Vec3::new(0.0, sy, 0.0), Vec3::new(0.88, 0.035, 0.24), wood);
        // Pack antique leather-bound books along each shelf
        let mut bx = -0.78;
        let mut bi = s * 7;
        while bx < 0.76 {
            let bw = 0.045 + (bi % 3) as f32 * 0.015;
            let bh = 0.28 + ((bi * 3) % 4) as f32 * 0.035;
            if bi % 9 != 4 {
                let col = book_colors[bi % book_colors.len()];
                b.add_box(Vec3::new(bx, sy + 0.035 + bh * 0.5, 0.02), Vec3::new(bw * 0.5, bh * 0.5, 0.16), col);
            }
            bx += bw + 0.012;
            bi += 1;
        }
    }
    b.finish("vic_bookshelf_filled")
}

fn build_wall_sconce_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let brass = [0.68, 0.52, 0.20, 1.0];
    let wax = [0.95, 0.90, 0.75, 1.0];
    // Backplate, curved arm, bobeche cup & candle
    b.add_box(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.07, 0.16, 0.025), brass);
    b.add_box(Vec3::new(0.0, -0.02, 0.11), Vec3::new(0.02, 0.02, 0.11), brass);
    b.add_cylinder(Vec3::new(0.0, 0.0, 0.20), 0.055, 0.07, 0.03, 10, 0.0, brass);
    b.add_cylinder(Vec3::new(0.0, 0.03, 0.20), 0.026, 0.022, 0.18, 8, 0.0, wax);
    b.finish("vic_wall_sconce")
}

fn build_gothic_window_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let frame = [0.16, 0.13, 0.12, 1.0];
    // Tall Gothic stone/wood frame + vertical & horizontal mullions
    b.add_box(Vec3::new(-0.78, 0.0, 0.0), Vec3::new(0.08, 1.45, 0.10), frame);
    b.add_box(Vec3::new(0.78, 0.0, 0.0), Vec3::new(0.08, 1.45, 0.10), frame);
    b.add_box(Vec3::new(0.0, -1.42, 0.0), Vec3::new(0.86, 0.08, 0.12), frame);
    b.add_box(Vec3::new(0.0, 1.42, 0.0), Vec3::new(0.86, 0.10, 0.12), frame);
    b.add_box(Vec3::new(0.0, 0.0, 0.02), Vec3::new(0.04, 1.40, 0.05), frame);
    b.add_box(Vec3::new(0.0, 0.45, 0.02), Vec3::new(0.76, 0.04, 0.05), frame);
    b.add_box(Vec3::new(0.0, -0.45, 0.02), Vec3::new(0.76, 0.04, 0.05), frame);
    b.finish("vic_window_gothic")
}

fn build_antique_typewriter_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let iron = [0.14, 0.14, 0.16, 1.0];
    let keys = [0.85, 0.82, 0.72, 1.0];
    let paper = [0.92, 0.89, 0.78, 1.0];
    // Heavy cast-iron body
    b.add_box(Vec3::new(0.0, 0.08, 0.0), Vec3::new(0.22, 0.08, 0.18), iron);
    // Sloped keybank
    b.add_box(Vec3::new(0.0, 0.07, 0.14), Vec3::new(0.18, 0.035, 0.08), keys);
    // Carriage roller
    b.add_box(Vec3::new(0.0, 0.18, -0.07), Vec3::new(0.26, 0.045, 0.045), iron);
    // Paper sheet sticking up from carriage
    b.add_box(Vec3::new(0.0, 0.28, -0.09), Vec3::new(0.13, 0.10, 0.008), paper);
    b.finish("vic_typewriter")
}

fn build_ornate_door_mesh() -> MeshData {
    let mut b = MeshBuilder::new();
    let oak = [0.30, 0.18, 0.11, 1.0];
    let trim = [0.22, 0.13, 0.08, 1.0];
    let brass = [0.85, 0.68, 0.22, 1.0];
    // Main double-leaf slab
    b.add_box(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.92, 1.42, 0.08), oak);
    // Carved recessed panel moldings (4 panels)
    for sx in [-0.44, 0.44] {
        for sy in [-0.62, 0.56] {
            b.add_box(Vec3::new(sx, sy, 0.09), Vec3::new(0.30, 0.44, 0.025), trim);
        }
    }
    // Center stile + brass handles
    b.add_box(Vec3::new(0.0, 0.0, 0.09), Vec3::new(0.04, 1.40, 0.02), trim);
    b.add_box(Vec3::new(-0.12, -0.08, 0.12), Vec3::new(0.035, 0.12, 0.04), brass);
    b.add_box(Vec3::new(0.12, -0.08, 0.12), Vec3::new(0.035, 0.12, 0.04), brass);
    b.finish("vic_ornate_door")
}

// ============================================================================
// 3. COMPLETE VICTORIAN GOTHIC HORROR MANSION SCENE ASSEMBLER
// ============================================================================

pub fn build_victorian_horror_mansion(app: &mut EditorApp) {
    // A. Generate & upload high-resolution PBR textures (Albedo + Normal + Metallic/Roughness)
    let workspace_root = crate::packager::resolve_workspace_root();
    let tex_dir = workspace_root.join("assets").join("textures").join("victorian");
    let pbr_sets = ensure_victorian_textures(&tex_dir);

    {
        let mut mats = app.ctx.materials.write();
        for (key, set) in &pbr_sets {
            let surf = match *key {
                "vic_stone" => PhysicalSurfaceType::Rock,
                "vic_portrait" => PhysicalSurfaceType::Paper,
                _ => PhysicalSurfaceType::Wood,
            };
            let mut m = Material::preset(*key, surf);
            m.base_color = [1.0, 1.0, 1.0, 1.0];
            m.roughness = match *key {
                "vic_parquet" => 0.48,
                "vic_wainscoting" => 0.44,
                "vic_carpet" => 0.88,
                "vic_stone" => 0.82,
                _ => 0.72,
            };
            m.metallic = 0.0;
            m.albedo_texture = Some(set.albedo.to_string_lossy().to_string());
            m.normal_texture = Some(set.normal.to_string_lossy().to_string());
            m.metallic_roughness_texture = Some(set.mr.to_string_lossy().to_string());
            mats.insert(m);
        }

        // Emissive candle flame material
        let mut flame = Material::preset("vic_candle_flame", PhysicalSurfaceType::Custom);
        flame.base_color = [1.0, 0.82, 0.35, 1.0];
        flame.emissive = [1.0, 0.65, 0.18];
        flame.emissive_strength = 6.5;
        flame.roughness = 0.2;
        mats.insert(flame);

        // Glowing fireplace embers
        let mut embers = Material::preset("vic_embers", PhysicalSurfaceType::Rock);
        embers.base_color = [0.22, 0.05, 0.03, 1.0];
        embers.emissive = [1.0, 0.28, 0.04];
        embers.emissive_strength = 4.2;
        embers.roughness = 0.9;
        mats.insert(embers);

        // Eerie moonlit frosted window glass
        let mut moon_glass = Material::preset("vic_moon_glass", PhysicalSurfaceType::Glass);
        moon_glass.base_color = [0.16, 0.24, 0.42, 1.0];
        moon_glass.emissive = [0.22, 0.36, 0.68];
        moon_glass.emissive_strength = 2.4;
        moon_glass.roughness = 0.18;
        mats.insert(moon_glass);

        // Ornate antique brass & dark mahogany & green herb & dark iron
        let mut brass = Material::preset("mansion_gold", PhysicalSurfaceType::Metal);
        brass.base_color = [0.92, 0.74, 0.26, 1.0];
        brass.metallic = 0.92;
        brass.roughness = 0.26;
        mats.insert(brass);

        let mut herb = Material::preset("herb_green", PhysicalSurfaceType::Dirt);
        herb.base_color = [0.14, 0.72, 0.24, 1.0];
        herb.roughness = 0.62;
        mats.insert(herb);

        let mut blood = Material::preset("vic_blood_pool", PhysicalSurfaceType::Fluid);
        blood.base_color = [0.24, 0.02, 0.025, 1.0];
        blood.roughness = 0.12;
        blood.metallic = 0.05;
        mats.insert(blood);

        let mut dark_oak = Material::preset("vic_dark_oak", PhysicalSurfaceType::Wood);
        dark_oak.base_color = [0.24, 0.14, 0.09, 1.0];
        dark_oak.roughness = 0.56;
        mats.insert(dark_oak);

        let mut wrought_iron = Material::preset("vic_wrought_iron", PhysicalSurfaceType::Iron);
        wrought_iron.base_color = [0.16, 0.16, 0.18, 1.0];
        wrought_iron.metallic = 0.88;
        wrought_iron.roughness = 0.44;
        mats.insert(wrought_iron);
    }

    // Upload all Victorian PBR texture maps (Albedo + Normal + Metallic/Roughness) to Vulkan GPU!
    if let Some(r) = app.renderer.as_mut() {
        for (key, set) in &pbr_sets {
            let _ = r.load_material_pbr_maps(
                key,
                Some(&set.albedo),
                Some(&set.normal),
                Some(&set.mr),
                None,
            );
        }
    }

    // B. Register all custom procedural Victorian Gothic 3D meshes
    {
        let mut meshes = app.ctx.meshes.write();
        let custom_meshes = [
            ("vic_fluted_column", build_fluted_column_mesh()),
            ("vic_gothic_arch", build_gothic_arch_mesh()),
            ("vic_chandelier", build_chandelier_mesh()),
            ("vic_fireplace", build_fireplace_mesh()),
            ("vic_grandfather_clock", build_grandfather_clock_mesh()),
            ("vic_bookshelf_filled", build_packed_bookshelf_mesh()),
            ("vic_wall_sconce", build_wall_sconce_mesh()),
            ("vic_window_gothic", build_gothic_window_mesh()),
            ("vic_typewriter", build_antique_typewriter_mesh()),
            ("vic_ornate_door", build_ornate_door_mesh()),
        ];
        for (name, m) in custom_meshes {
            meshes.insert(name.into(), m);
        }
    }

    // C. Floor (Dark Victorian Parquet) + Physics Ground
    let floor = app.ctx.world.write().spawn(
        Entity::new("Mansion_Parquet_Floor")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(0.0, 0.0, 0.0),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(0.56, 1.0, 0.72),
            })
            .with_mesh("plane", "vic_parquet"),
    );
    app.physics.add_body(
        floor,
        Vec3::new(0.0, -0.5, 0.0),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box { half_extents: [25.0, 0.5, 25.0] },
            ..Default::default()
        },
    );

    // D. Enclosed Victorian Hallway Architecture (Lower Carved Wainscoting + Upper Damask Wallpaper + Ceiling)
    let wall_blocks: [(&str, Vec3, Vec3, &str, bool); 14] = [
        // Lower carved mahogany wainscoting (0..1.45m)
        ("Wainscot_Left", Vec3::new(-5.05, 0.72, 0.0), Vec3::new(0.32, 1.45, 14.0), "vic_wainscoting", true),
        ("Wainscot_Right", Vec3::new(5.05, 0.72, 0.0), Vec3::new(0.32, 1.45, 14.0), "vic_wainscoting", true),
        ("Wainscot_Back", Vec3::new(0.0, 0.72, -6.8), Vec3::new(10.5, 1.45, 0.32), "vic_wainscoting", true),
        ("Wainscot_Front", Vec3::new(0.0, 0.72, 6.8), Vec3::new(10.5, 1.45, 0.32), "vic_wainscoting", true),
        // Upper decaying crimson damask wallpaper (1.45..5.1m)
        ("Wallpaper_Left", Vec3::new(-5.15, 3.28, 0.0), Vec3::new(0.32, 3.65, 14.0), "vic_wallpaper", true),
        ("Wallpaper_Right", Vec3::new(5.15, 3.28, 0.0), Vec3::new(0.32, 3.65, 14.0), "vic_wallpaper", true),
        ("Wallpaper_Back", Vec3::new(0.0, 3.28, -6.88), Vec3::new(10.6, 3.65, 0.32), "vic_wallpaper", true),
        ("Wallpaper_Front", Vec3::new(0.0, 3.28, 6.88), Vec3::new(10.6, 3.65, 0.32), "vic_wallpaper", true),
        // Dark mahogany chair-rail & crown molding strips
        ("ChairRail_Left", Vec3::new(-4.92, 1.46, 0.0), Vec3::new(0.14, 0.10, 13.8), "vic_dark_oak", false),
        ("ChairRail_Right", Vec3::new(4.92, 1.46, 0.0), Vec3::new(0.14, 0.10, 13.8), "vic_dark_oak", false),
        ("CrownMold_Left", Vec3::new(-4.88, 4.92, 0.0), Vec3::new(0.24, 0.22, 13.8), "vic_dark_oak", false),
        ("CrownMold_Right", Vec3::new(4.88, 4.92, 0.0), Vec3::new(0.24, 0.22, 13.8), "vic_dark_oak", false),
        // Coffered dark wood ceiling
        ("Mansion_Ceiling", Vec3::new(0.0, 5.12, 0.0), Vec3::new(10.8, 0.24, 14.2), "vic_dark_oak", false),
        // Blood-stained ornate Persian carpet runner
        ("Mansion_Carpet_Runner", Vec3::new(0.0, 0.015, 0.0), Vec3::new(2.45, 0.02, 12.6), "vic_carpet", false),
    ];

    for (name, pos, scale, mat, add_col) in wall_blocks {
        let mut ent = Entity::new(name)
            .with_class("StaticMeshActor")
            .with_transform(Transform { position: pos, rotation: Quat::IDENTITY, scale })
            .with_mesh("cube", mat);
        if !add_col {
            ent = ent.with_tag("NoCollision");
        }
        let eid = app.ctx.world.write().spawn(ent);
        if add_col {
            app.physics.add_body(
                eid,
                pos,
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box {
                        half_extents: [scale.x * 0.5, scale.y * 0.5, scale.z * 0.5],
                    },
                    ..Default::default()
                },
            );
        }
    }

    // E. Fluted Corinthian Columns & Pointed Gothic Vault Arches
    let col_z = [3.6, 0.0, -3.6];
    for (idx, z) in col_z.iter().enumerate() {
        for (side, x) in [("L", -4.45), ("R", 4.45)] {
            let cid = app.ctx.world.write().spawn(
                Entity::new(format!("Gothic_Column_{}_{}", side, idx + 1))
                    .with_class("StaticMeshActor")
                    .with_transform(Transform::from_xyz(x, 0.0, *z))
                    .with_mesh("vic_fluted_column", "vic_stone"),
            );
            app.physics.add_body(
                cid,
                Vec3::new(x, 2.5, *z),
                Quat::IDENTITY,
                &RigidBodyDesc {
                    kind: BodyKind::Static,
                    shape: ColliderShapeDesc::Box { half_extents: [0.42, 2.5, 0.42] },
                    ..Default::default()
                },
            );
        }
        app.ctx.world.write().spawn(
            Entity::new(format!("Gothic_Arch_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(0.0, 0.0, *z))
                .with_mesh("vic_gothic_arch", "vic_stone")
                .with_tag("NoCollision"),
        );
    }

    // F. Hanging Wrought-Iron Chandeliers (2) + Emissive Candle Flames
    for (idx, cz) in [1.8_f32, -2.2_f32].iter().enumerate() {
        app.ctx.world.write().spawn(
            Entity::new(format!("Gothic_Chandelier_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform::from_xyz(0.0, 3.65, *cz))
                .with_mesh("vic_chandelier", "vic_wrought_iron")
                .with_tag("NoCollision"),
        );
        // Glowing emissive flame tips around chandelier
        for k in 0..6 {
            let a = (k as f32 / 6.0) * std::f32::consts::TAU;
            app.ctx.world.write().spawn(
                Entity::new(format!("Chandelier_Flame_{}_{}", idx + 1, k))
                    .with_class("StaticMeshActor")
                    .with_transform(Transform {
                        position: Vec3::new(a.cos() * 0.72, 3.84, *cz + a.sin() * 0.72),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(0.045, 0.09, 0.045),
                    })
                    .with_mesh("sphere", "vic_candle_flame")
                    .with_tag("NoCollision"),
            );
        }
    }

    // G. Grand Carved Stone Victorian Fireplace (Left Wall) + Glowing Embers + Niagara Embers
    let fp_id = app.ctx.world.write().spawn(
        Entity::new("Victorian_Fireplace")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-4.58, 0.0, 1.8),
                rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                scale: Vec3::ONE,
            })
            .with_mesh("vic_fireplace", "vic_stone"),
    );
    app.physics.add_body(
        fp_id,
        Vec3::new(-4.58, 1.2, 1.8),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box { half_extents: [0.48, 1.2, 1.35] },
            ..Default::default()
        },
    );
    app.ctx.world.write().spawn(
        Entity::new("Fireplace_Embers_Glow")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-4.52, 0.24, 1.8),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(0.28, 0.14, 0.72),
            })
            .with_mesh("cube", "vic_embers")
            .with_tag("NoCollision"),
    );

    // H. Antique Grandfather Clock (Left-Back Corner)
    let clk_id = app.ctx.world.write().spawn(
        Entity::new("Victorian_Grandfather_Clock")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-3.85, 0.0, -5.85),
                rotation: Quat::from_rotation_y(0.32),
                scale: Vec3::ONE,
            })
            .with_mesh("vic_grandfather_clock", "vic_dark_oak"),
    );
    app.physics.add_body(
        clk_id,
        Vec3::new(-3.85, 1.2, -5.85),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box { half_extents: [0.38, 1.2, 0.28] },
            ..Default::default()
        },
    );

    // I. Packed Victorian Mahogany Bookshelf (Right Wall)
    let bs_id = app.ctx.world.write().spawn(
        Entity::new("Victorian_Bookshelf")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(4.62, 0.0, -1.8),
                rotation: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                scale: Vec3::ONE,
            })
            .with_mesh("vic_bookshelf_filled", "vic_dark_oak"),
    );
    app.physics.add_body(
        bs_id,
        Vec3::new(4.62, 1.5, -1.8),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box { half_extents: [0.34, 1.5, 1.0] },
            ..Default::default()
        },
    );

    // J. Tall Moonlit Gothic Windows (Right Wall) casting eerie blue light
    for (idx, wz) in [1.8_f32, -5.1_f32].iter().enumerate() {
        app.ctx.world.write().spawn(
            Entity::new(format!("Gothic_Window_Frame_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: Vec3::new(4.94, 2.75, *wz),
                    rotation: Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
                    scale: Vec3::ONE,
                })
                .with_mesh("vic_window_gothic", "vic_dark_oak")
                .with_tag("NoCollision"),
        );
        app.ctx.world.write().spawn(
            Entity::new(format!("Gothic_Window_Glass_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: Vec3::new(4.99, 2.75, *wz),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(0.03, 2.75, 1.48),
                })
                .with_mesh("cube", "vic_moon_glass")
                .with_tag("NoCollision"),
        );
    }

    // K. Haunted Victorian Oil Portraits on the Walls + Creepy Bloodstains on Parquet
    for (idx, (pos, yaw)) in [
        (Vec3::new(-4.94, 2.65, -1.8), std::f32::consts::FRAC_PI_2),
        (Vec3::new(-4.94, 2.65, -5.1), std::f32::consts::FRAC_PI_2),
        (Vec3::new(4.94, 2.65, 5.1), -std::f32::consts::FRAC_PI_2),
    ]
    .iter()
    .enumerate()
    {
        app.ctx.world.write().spawn(
            Entity::new(format!("Haunted_Portrait_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: *pos,
                    rotation: Quat::from_rotation_y(*yaw),
                    scale: Vec3::new(1.15, 1.48, 0.05),
                })
                .with_mesh("cube", "vic_portrait")
                .with_tag("NoCollision"),
        );
    }

    // Dried blood pools / drag marks on floor near zombie patrol zone
    for (idx, (bx, bz, sx, sz)) in [
        (0.65, -3.2, 0.95, 0.65),
        (-0.45, -4.6, 1.25, 0.72),
        (2.4, -4.9, 0.68, 0.55),
    ]
    .iter()
    .enumerate()
    {
        app.ctx.world.write().spawn(
            Entity::new(format!("Blood_Stain_{}", idx + 1))
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: Vec3::new(*bx, 0.022, *bz),
                    rotation: Quat::from_rotation_y(idx as f32 * 0.9),
                    scale: Vec3::new(*sx, 0.01, *sz),
                })
                .with_mesh("cube", "vic_blood_pool")
                .with_tag("NoCollision"),
        );
    }

    // L. Wall Sconces (4) with Emissive Flames
    let sconce_specs = [
        ("Sconce_L1", Vec3::new(-4.95, 2.45, 5.1), std::f32::consts::FRAC_PI_2, Vec3::new(-4.75, 2.69, 5.1)),
        ("Sconce_L2", Vec3::new(-4.95, 2.45, -1.8), std::f32::consts::FRAC_PI_2, Vec3::new(-4.75, 2.69, -1.8)),
        ("Sconce_R1", Vec3::new(4.95, 2.45, 3.6), -std::f32::consts::FRAC_PI_2, Vec3::new(4.75, 2.69, 3.6)),
        ("Sconce_R2", Vec3::new(4.95, 2.45, -3.6), -std::f32::consts::FRAC_PI_2, Vec3::new(4.75, 2.69, -3.6)),
    ];
    for (name, pos, yaw, fpos) in sconce_specs {
        app.ctx.world.write().spawn(
            Entity::new(name)
                .with_class("StaticMeshActor")
                .with_transform(Transform { position: pos, rotation: Quat::from_rotation_y(yaw), scale: Vec3::ONE })
                .with_mesh("vic_wall_sconce", "mansion_gold")
                .with_tag("NoCollision"),
        );
        app.ctx.world.write().spawn(
            Entity::new(format!("{}_Flame", name))
                .with_class("StaticMeshActor")
                .with_transform(Transform { position: fpos, rotation: Quat::IDENTITY, scale: Vec3::new(0.04, 0.08, 0.04) })
                .with_mesh("sphere", "vic_candle_flame")
                .with_tag("NoCollision"),
        );
    }

    // M. Furniture (Save Table, Key Pedestal, Supply Crate) with Physics Colliders
    for (name, pos, scale, mat) in [
        ("Hallway_Table", Vec3::new(-3.4, 0.45, -1.2), Vec3::new(1.1, 0.9, 1.8), "vic_dark_oak"),
        ("Key_Pedestal", Vec3::new(3.6, 0.55, -5.2), Vec3::new(0.68, 1.1, 0.68), "vic_stone"),
        ("Supply_Crate", Vec3::new(-3.8, 0.4, 3.8), Vec3::new(0.82, 0.8, 0.82), "vic_dark_oak"),
    ] {
        let eid = app.ctx.world.write().spawn(
            Entity::new(name)
                .with_class("StaticMeshActor")
                .with_transform(Transform { position: pos, rotation: Quat::IDENTITY, scale })
                .with_mesh("cube", mat),
        );
        app.physics.add_body(
            eid,
            pos,
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box { half_extents: [scale.x * 0.5, scale.y * 0.5, scale.z * 0.5] },
                ..Default::default()
            },
        );
    }

    // N. Interactive Survival Horror Entities (Ornate Double Door, Antique Typewriter, Sword Key, Herbs, Ammo, Ink Ribbon, Diary)
    let door_id = app.ctx.world.write().spawn(
        Entity::new("Locked_Mansion_Door")
            .with_class("DoorActor")
            .with_transform(Transform::from_xyz(0.0, 1.42, -6.58))
            .with_mesh("vic_ornate_door", "vic_dark_oak")
            .with_tag("LockedMansionDoor")
            .with_tag("Interactable"),
    );
    app.physics.add_body(
        door_id,
        Vec3::new(0.0, 1.42, -6.58),
        Quat::IDENTITY,
        &RigidBodyDesc {
            kind: BodyKind::Static,
            shape: ColliderShapeDesc::Box { half_extents: [0.92, 1.42, 0.12] },
            ..Default::default()
        },
    );

    app.ctx.world.write().spawn(
        Entity::new("Old_Save_Typewriter")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-3.35, 0.90, -1.2),
                rotation: Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                scale: Vec3::ONE,
            })
            .with_mesh("vic_typewriter", "vic_wrought_iron")
            .with_tag("SaveTypewriter")
            .with_tag("Interactable"),
    );

    app.ctx.world.write().spawn(
        Entity::new("Key_MansionExit")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(3.6, 1.18, -5.2),
                rotation: Quat::from_rotation_y(0.6),
                scale: Vec3::new(0.22, 0.08, 0.36),
            })
            .with_mesh("cube", "mansion_gold")
            .with_tag("HorrorPickup")
            .with_tag("Item:MansionKey")
            .with_tag("Interactable"),
    );

    app.ctx.world.write().spawn(
        Entity::new("Pickup_GreenHerb")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-3.8, 0.96, 3.8),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(0.26, 0.32, 0.26),
            })
            .with_mesh("cube", "herb_green")
            .with_tag("HorrorPickup")
            .with_tag("Item:GreenHerb")
            .with_tag("Interactable"),
    );

    app.ctx.world.write().spawn(
        Entity::new("Pickup_HandgunAmmo")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(3.8, 0.14, 2.2),
                rotation: Quat::from_rotation_y(0.35),
                scale: Vec3::new(0.28, 0.16, 0.22),
            })
            .with_mesh("cube", "vic_carpet")
            .with_tag("HorrorPickup")
            .with_tag("Item:HandgunAmmo")
            .with_tag("Interactable"),
    );

    app.ctx.world.write().spawn(
        Entity::new("Pickup_InkRibbon")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-3.35, 0.96, -0.58),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(0.18, 0.10, 0.18),
            })
            .with_mesh("cube", "vic_wrought_iron")
            .with_tag("HorrorPickup")
            .with_tag("Item:InkRibbon")
            .with_tag("Interactable"),
    );

    app.ctx.world.write().spawn(
        Entity::new("Lore_CaretakerDiary")
            .with_class("StaticMeshActor")
            .with_transform(Transform {
                position: Vec3::new(-3.2, 0.93, -1.78),
                rotation: Quat::from_rotation_y(-0.25),
                scale: Vec3::new(0.30, 0.04, 0.38),
            })
            .with_mesh("cube", "vic_portrait")
            .with_tag("HorrorNote")
            .with_tag("Interactable"),
    );

    // O. Terrifying Chiaroscuro Victorian Lighting (Oppressive Shadows + Flickering Fire/Candles + Cold Moonlight)
    let moon_rot = Quat::from_euler(glam::EulerRot::YXZ, -1.35, -0.55, 0.0);
    app.spawn_light_actor(
        "DirectionalLight_Moon",
        Vec3::new(6.0, 10.0, 0.0),
        moon_rot,
        LightComponent {
            color: [0.36, 0.48, 0.82],
            intensity: 0.42,
            ..LightComponent::directional()
        },
    );
    app.spawn_light_actor(
        "SkyLight_Night",
        Vec3::new(0.0, 14.0, 0.0),
        Quat::IDENTITY,
        LightComponent::sky_light([0.07, 0.09, 0.16], 0.18),
    );
    // Warm flickering hearth fire
    app.spawn_light_actor(
        "PointLight_Fireplace",
        Vec3::new(-3.85, 0.85, 1.8),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.42, 0.12], 4.8, 8.5),
    );
    // Warm flickering chandelier glow
    app.spawn_light_actor(
        "PointLight_Chandelier_1",
        Vec3::new(0.0, 3.45, 1.8),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.66, 0.28], 2.4, 9.0),
    );
    app.spawn_light_actor(
        "PointLight_Chandelier_2",
        Vec3::new(0.0, 3.45, -2.2),
        Quat::IDENTITY,
        LightComponent::point([0.96, 0.58, 0.24], 1.8, 8.5),
    );
    // Warm save-room typewriter lantern
    app.spawn_light_actor(
        "PointLight_Lantern",
        Vec3::new(-3.1, 1.48, -1.2),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.62, 0.24], 2.8, 6.5),
    );
    // Cold blue moonlight shaft through Gothic window onto the Key Pedestal
    let win_rot = Quat::from_euler(glam::EulerRot::YXZ, 1.45, -0.52, 0.0);
    app.spawn_light_actor(
        "SpotLight_MoonWindow",
        Vec3::new(4.5, 3.2, -5.1),
        win_rot,
        LightComponent::spot([0.42, 0.62, 1.0], 5.2, 12.0, 18.0, 38.0),
    );
    // Subtle golden gleam above the Sword Key
    app.spawn_light_actor(
        "PointLight_KeyGleam",
        Vec3::new(3.6, 1.65, -5.2),
        Quat::IDENTITY,
        LightComponent::point([1.0, 0.82, 0.34], 1.9, 4.2),
    );
    // Tactical Player Flashlight SpotLight (follows Remy in PIE, toggleable with [F]!)
    app.spawn_light_actor(
        "SpotLight_Flashlight",
        Vec3::new(0.0, 1.35, 2.0),
        Quat::IDENTITY,
        LightComponent::spot([1.0, 0.95, 0.86], 9.8, 16.0, 15.0, 30.0),
    );

    // P. Atmospheric Niagara Particles (Slow drifting horror dust + rising fireplace embers)
    app.niagara.add_emitter(engine_render::particles::ParticleEmitterConfig {
        name: "NS_VictorianDust".into(),
        position: Vec3::new(0.0, 2.1, -0.8),
        spawn_rate: 16.0,
        max_particles: 120,
        lifetime: 5.5,
        initial_velocity: Vec3::new(0.04, -0.05, 0.02),
        velocity_spread: Vec3::new(0.22, 0.14, 0.35),
        gravity: Vec3::new(0.0, -0.01, 0.0),
        drag: 0.65,
        start_size: 0.045,
        end_size: 0.015,
        start_color: [0.78, 0.74, 0.68, 0.35],
        end_color: [0.45, 0.48, 0.58, 0.0],
        active: true,
    });
    app.niagara.add_emitter(engine_render::particles::ParticleEmitterConfig {
        name: "NS_FireplaceEmbers".into(),
        position: Vec3::new(-4.45, 0.35, 1.8),
        spawn_rate: 22.0,
        max_particles: 90,
        lifetime: 1.9,
        initial_velocity: Vec3::new(0.18, 0.95, 0.0),
        velocity_spread: Vec3::new(0.25, 0.35, 0.35),
        gravity: Vec3::new(0.0, 0.25, 0.0),
        drag: 0.4,
        start_size: 0.06,
        end_size: 0.01,
        start_color: [1.0, 0.48, 0.10, 0.95],
        end_color: [0.35, 0.05, 0.02, 0.0],
        active: true,
    });

    // Q. Oppressive Horror Post-Processing & Fog Settings
    if let Some(r) = app.renderer.as_mut() {
        r.prerendered_mode = false;
        r.settings.fog_density = 0.048;
        r.settings.vignette = 0.56;
        r.settings.saturation = 0.70;
        r.settings.exposure = 0.92;
        r.settings.bloom_intensity = 0.34;
        r.settings.gi_intensity = 0.32;
        r.settings.sky_color = [0.04, 0.05, 0.09];
    }
}
