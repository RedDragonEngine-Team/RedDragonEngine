//! Procedural 512x512 Victorian Gothic PBR Texture Generator (Albedo + Normal + Metallic/Roughness).

use glam::Vec3;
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

pub(super) struct GeneratedPbrSet {
    pub albedo: PathBuf,
    pub normal: PathBuf,
    pub mr: PathBuf,
}

pub(super) fn ensure_victorian_textures(dir: &Path) -> Vec<(&'static str, GeneratedPbrSet)> {
    let _ = std::fs::create_dir_all(dir);
    let sz: u32 = 512;
    let mut sets = Vec::new();

    // Helper: only regenerate if albedo PNG doesn't exist yet (instant subsequent loads!)
    let mut make_set =
        |key: &'static str,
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
                let seam = if pu < 0.015 || pu > 0.985 || pv < 0.025 || pv > 0.975 {
                    0.0
                } else {
                    1.0
                };
                let plank_seed = hash2(plank_row, (u * 3.0 + stagger).floor() as i32);
                let grain = fbm(u * 10.0 + plank_seed * 17.0, v * 70.0, 4);
                let grime = fbm(u * 5.0, v * 5.0, 3);
                let tone = (0.14 + 0.12 * plank_seed + 0.09 * grain)
                    * (0.68 + 0.32 * grime)
                    * (0.28 + 0.72 * seam);
                let r = (tone * 1.15 * 255.0).clamp(0.0, 255.0) as u8;
                let g = (tone * 0.76 * 255.0).clamp(0.0, 255.0) as u8;
                let b = (tone * 0.48 * 255.0).clamp(0.0, 255.0) as u8;
                let i = (y * w + x) as usize;
                alb[i] = [r, g, b, 255];
                hgt[i] = seam * (0.45 + 0.35 * grain);
                let rough = ((0.42 + 0.36 * (1.0 - grime) + 0.2 * (1.0 - seam)).clamp(0.18, 0.95)
                    * 255.0) as u8;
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
                let rough =
                    ((0.76 - 0.18 * filigree + 0.18 * damp).clamp(0.35, 0.96) * 255.0) as u8;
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
                let elev = if in_bevel {
                    0.85
                } else if in_panel {
                    0.35
                } else {
                    0.65
                };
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
                let mortar = if bu < 0.03 || bu > 0.97 || bv < 0.045 || bv > 0.955 {
                    0.0
                } else {
                    1.0
                };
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
                let blood_spot = (((u - 0.55).powi(2) * 5.0 + (v - 0.42).powi(2) * 2.5).sqrt()
                    < 0.36 + 0.12 * stain_n) as i32 as f32;
                let (mut r, mut g, mut b): (f32, f32, f32) = if border || inner_line {
                    (
                        0.54 * (0.75 + 0.25 * weave),
                        0.39 * (0.75 + 0.25 * weave),
                        0.12,
                    )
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
                    alb[i] = [
                        (g_val * 255.0) as u8,
                        (g_val * 0.78 * 255.0) as u8,
                        (g_val * 0.28 * 255.0) as u8,
                        255,
                    ];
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
                        let shade =
                            (1.0 - (dx * dx * 18.0 + dy_head * dy_head * 10.0)).clamp(0.25, 1.0);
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
