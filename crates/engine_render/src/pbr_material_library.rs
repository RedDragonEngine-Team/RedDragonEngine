//! Mandato 21 Part V §14 — Official 20 Production-Ready PBR Material Library with Real Texture Maps
//! (Albedo + Tangent-Space Normal Map + Packed Roughness/Metallic/AO) & DragonVault Manifest.
//!
//! All 20 materials are procedurally synthesized (original RedDragonEngine CC0-1.0 assets, zero
//! third-party copyright risk) and shared identically by both the Vulkan Rasterizer and the
//! `PersistentRtxEngine` hardware ray-tracing pipeline.

use anyhow::Result;
use engine_core::material::{
    Material, MaterialBlendMode, MaterialShadingModel, PhysicalSurfaceType,
};
use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy)]
pub enum SurfacePattern {
    Plaster,
    Concrete,
    StoneBlocks,
    MarbleVeins,
    Basolato,
    Asphalt,
    WetAsphalt,
    WoodGrain,
    VarnishedWood,
    CeramicTile,
    BrushedMetal,
    PolishedMetal,
    Rubber,
    Leather,
    FabricWeave,
    Glass,
    CarPaint,
    Foliage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonVaultMaterialRecord {
    pub id: String,
    pub display_name: String,
    pub license: String,
    pub provenance: String,
    pub albedo_map: String,
    pub normal_map: String,
    pub orm_map: String,
    pub metallic: f32,
    pub roughness: f32,
}

pub struct OfficialMaterialSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub shading_model: MaterialShadingModel,
    pub surface_type: PhysicalSurfaceType,
    pub pattern: SurfacePattern,
}

pub const OFFICIAL_20_PBR_SPECS: &[OfficialMaterialSpec] = &[
    OfficialMaterialSpec {
        id: "pbr_intonaco",
        display_name: "Intonaco Mediterraneo",
        base_color: [0.85, 0.79, 0.68, 1.0],
        metallic: 0.0,
        roughness: 0.86,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Concrete,
        pattern: SurfacePattern::Plaster,
    },
    OfficialMaterialSpec {
        id: "pbr_cemento",
        display_name: "Cemento Architettonico",
        base_color: [0.48, 0.49, 0.50, 1.0],
        metallic: 0.0,
        roughness: 0.88,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Concrete,
        pattern: SurfacePattern::Concrete,
    },
    OfficialMaterialSpec {
        id: "pbr_pietra",
        display_name: "Pietra Calcarea",
        base_color: [0.56, 0.52, 0.45, 1.0],
        metallic: 0.0,
        roughness: 0.82,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Stone,
        pattern: SurfacePattern::StoneBlocks,
    },
    OfficialMaterialSpec {
        id: "pbr_marmo",
        display_name: "Marmo Carrara Lucido",
        base_color: [0.91, 0.90, 0.87, 1.0],
        metallic: 0.0,
        roughness: 0.14,
        shading_model: MaterialShadingModel::ClearCoat,
        surface_type: PhysicalSurfaceType::Stone,
        pattern: SurfacePattern::MarbleVeins,
    },
    OfficialMaterialSpec {
        id: "pbr_basolato",
        display_name: "Basolato Siciliano",
        base_color: [0.34, 0.34, 0.36, 1.0],
        metallic: 0.0,
        roughness: 0.56,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Stone,
        pattern: SurfacePattern::Basolato,
    },
    OfficialMaterialSpec {
        id: "pbr_asfalto",
        display_name: "Asfalto Urbano",
        base_color: [0.16, 0.17, 0.19, 1.0],
        metallic: 0.0,
        roughness: 0.72,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Concrete,
        pattern: SurfacePattern::Asphalt,
    },
    OfficialMaterialSpec {
        id: "pbr_asfalto_bagnato",
        display_name: "Asfalto Bagnato",
        base_color: [0.09, 0.10, 0.12, 1.0],
        metallic: 0.0,
        roughness: 0.06,
        shading_model: MaterialShadingModel::ClearCoat,
        surface_type: PhysicalSurfaceType::Concrete,
        pattern: SurfacePattern::WetAsphalt,
    },
    OfficialMaterialSpec {
        id: "pbr_legno_naturale",
        display_name: "Legno Naturale",
        base_color: [0.46, 0.28, 0.15, 1.0],
        metallic: 0.0,
        roughness: 0.70,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Wood,
        pattern: SurfacePattern::WoodGrain,
    },
    OfficialMaterialSpec {
        id: "pbr_legno_verniciato",
        display_name: "Legno Verniciato",
        base_color: [0.32, 0.17, 0.09, 1.0],
        metallic: 0.0,
        roughness: 0.22,
        shading_model: MaterialShadingModel::ClearCoat,
        surface_type: PhysicalSurfaceType::Wood,
        pattern: SurfacePattern::VarnishedWood,
    },
    OfficialMaterialSpec {
        id: "pbr_ceramica",
        display_name: "Ceramica Smaltata",
        base_color: [0.92, 0.93, 0.94, 1.0],
        metallic: 0.0,
        roughness: 0.12,
        shading_model: MaterialShadingModel::ClearCoat,
        surface_type: PhysicalSurfaceType::Stone,
        pattern: SurfacePattern::CeramicTile,
    },
    OfficialMaterialSpec {
        id: "pbr_acciaio",
        display_name: "Acciaio Spazzolato",
        base_color: [0.76, 0.78, 0.81, 1.0],
        metallic: 1.0,
        roughness: 0.24,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Metal,
        pattern: SurfacePattern::BrushedMetal,
    },
    OfficialMaterialSpec {
        id: "pbr_alluminio",
        display_name: "Alluminio Satinato",
        base_color: [0.89, 0.91, 0.93, 1.0],
        metallic: 1.0,
        roughness: 0.16,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Metal,
        pattern: SurfacePattern::PolishedMetal,
    },
    OfficialMaterialSpec {
        id: "pbr_oro",
        display_name: "Oro 24K",
        base_color: [0.98, 0.78, 0.30, 1.0],
        metallic: 1.0,
        roughness: 0.09,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Metal,
        pattern: SurfacePattern::PolishedMetal,
    },
    OfficialMaterialSpec {
        id: "pbr_rame",
        display_name: "Rame Spazzolato",
        base_color: [0.94, 0.56, 0.42, 1.0],
        metallic: 1.0,
        roughness: 0.18,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Metal,
        pattern: SurfacePattern::BrushedMetal,
    },
    OfficialMaterialSpec {
        id: "pbr_gomma",
        display_name: "Gomma Pneumatico",
        base_color: [0.08, 0.08, 0.09, 1.0],
        metallic: 0.0,
        roughness: 0.84,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Rubber,
        pattern: SurfacePattern::Rubber,
    },
    OfficialMaterialSpec {
        id: "pbr_pelle",
        display_name: "Pelle Conciata",
        base_color: [0.22, 0.12, 0.08, 1.0],
        metallic: 0.0,
        roughness: 0.44,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Leather,
        pattern: SurfacePattern::Leather,
    },
    OfficialMaterialSpec {
        id: "pbr_tessuto",
        display_name: "Tessuto Denim",
        base_color: [0.20, 0.32, 0.48, 1.0],
        metallic: 0.0,
        roughness: 0.92,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Fabric,
        pattern: SurfacePattern::FabricWeave,
    },
    OfficialMaterialSpec {
        id: "pbr_vetro",
        display_name: "Vetro Architettonico",
        base_color: [0.12, 0.18, 0.22, 0.85],
        metallic: 0.15,
        roughness: 0.04,
        shading_model: MaterialShadingModel::DefaultLit,
        surface_type: PhysicalSurfaceType::Glass,
        pattern: SurfacePattern::Glass,
    },
    OfficialMaterialSpec {
        id: "pbr_vernice_auto",
        display_name: "Vernice Automobilistica ClearCoat",
        base_color: [0.82, 0.06, 0.10, 1.0],
        metallic: 0.72,
        roughness: 0.08,
        shading_model: MaterialShadingModel::ClearCoat,
        surface_type: PhysicalSurfaceType::Metal,
        pattern: SurfacePattern::CarPaint,
    },
    OfficialMaterialSpec {
        id: "pbr_vegetazione",
        display_name: "Vegetazione Mediterranea",
        base_color: [0.18, 0.48, 0.19, 1.0],
        metallic: 0.0,
        roughness: 0.68,
        shading_model: MaterialShadingModel::StylizedAnime,
        surface_type: PhysicalSurfaceType::Custom,
        pattern: SurfacePattern::Foliage,
    },
];

fn hash2(x: f32, y: f32) -> f32 {
    let n = (x * 127.1 + y * 311.7).sin() * 43758.5453;
    n - n.floor()
}

fn height_sample(u: f32, v: f32, pat: SurfacePattern) -> f32 {
    let pi2 = std::f32::consts::TAU;
    match pat {
        SurfacePattern::Basolato | SurfacePattern::StoneBlocks => {
            let cols = if matches!(pat, SurfacePattern::Basolato) {
                6.0
            } else {
                4.0
            };
            let rows = cols;
            let row_i = (v * rows).floor();
            let sx = (u * cols + (row_i % 2.0) * 0.5).fract();
            let sy = (v * rows).fract();
            let edge = sx.min(1.0 - sx).min(sy.min(1.0 - sy));
            let mortar = (edge * 16.0).clamp(0.0, 1.0);
            let grain = (u * pi2 * 8.0).sin() * (v * pi2 * 8.0).cos() * 0.12;
            (mortar * (0.78 + grain)).clamp(0.0, 1.0)
        }
        SurfacePattern::WoodGrain | SurfacePattern::VarnishedWood => {
            let warp = (v * pi2 * 3.0).sin() * 0.18;
            let rings = ((u + warp) * pi2 * 14.0).sin() * 0.5 + 0.5;
            (0.35 + rings * 0.55).clamp(0.0, 1.0)
        }
        SurfacePattern::MarbleVeins => {
            let vein = ((u * 2.0 + v * 1.5 + (u * pi2 * 3.0).sin() * 0.25) * pi2)
                .sin()
                .abs();
            (1.0 - vein.powf(0.25) * 0.45).clamp(0.0, 1.0)
        }
        SurfacePattern::BrushedMetal => {
            let streak = hash2((u * 4.0).floor(), (v * 128.0).floor());
            (0.45 + streak * 0.35).clamp(0.0, 1.0)
        }
        SurfacePattern::FabricWeave => {
            let wx = (u * pi2 * 32.0).sin();
            let wy = (v * pi2 * 32.0).sin();
            (0.5 + (wx * wy) * 0.35).clamp(0.0, 1.0)
        }
        SurfacePattern::CeramicTile => {
            let gx = (u * 4.0).fract();
            let gy = (v * 4.0).fract();
            let e = gx.min(1.0 - gx).min(gy.min(1.0 - gy));
            (e * 28.0).clamp(0.15, 1.0)
        }
        SurfacePattern::Asphalt
        | SurfacePattern::WetAsphalt
        | SurfacePattern::Concrete
        | SurfacePattern::Plaster => {
            let n1 = (u * pi2 * 12.0).sin() * (v * pi2 * 12.0).cos();
            let n2 = hash2((u * 64.0).floor(), (v * 64.0).floor());
            (0.5 + n1 * 0.18 + (n2 - 0.5) * 0.28).clamp(0.0, 1.0)
        }
        _ => {
            let n1 = (u * pi2 * 6.0).sin() * (v * pi2 * 6.0).cos();
            (0.5 + n1 * 0.15).clamp(0.0, 1.0)
        }
    }
}

/// Generates & writes real Albedo + Tangent Normal + Packed ORM (R=AO, G=Roughness, B=Metallic)
/// PNG texture maps for all 20 Official Reference PBR Materials into `vault_dir` (cached if present),
/// registers them into `ctx.materials`, and writes `dragonvault_pbr20_manifest.json`.
pub fn generate_and_register_official_20_pbr_materials(
    ctx: &EngineContext,
    vault_dir: &Path,
    tex_size: u32,
) -> Result<Vec<DragonVaultMaterialRecord>> {
    std::fs::create_dir_all(vault_dir)?;
    let mut records = Vec::with_capacity(OFFICIAL_20_PBR_SPECS.len());
    let mut mats = ctx.materials.write();

    for spec in OFFICIAL_20_PBR_SPECS {
        let alb_path = vault_dir.join(format!("{}_albedo.png", spec.id));
        let nrm_path = vault_dir.join(format!("{}_normal.png", spec.id));
        let orm_path = vault_dir.join(format!("{}_orm.png", spec.id));

        if !alb_path.exists() || !nrm_path.exists() || !orm_path.exists() {
            let w = tex_size.clamp(64, 512);
            let h = w;
            let mut heights = vec![0.0f32; (w * h) as usize];
            for y in 0..h {
                for x in 0..w {
                    heights[(y * w + x) as usize] =
                        height_sample(x as f32 / w as f32, y as f32 / h as f32, spec.pattern);
                }
            }
            let mut alb_img = image::RgbaImage::new(w, h);
            let mut nrm_img = image::RgbaImage::new(w, h);
            let mut orm_img = image::RgbaImage::new(w, h);

            let bump_str = match spec.pattern {
                SurfacePattern::Basolato
                | SurfacePattern::StoneBlocks
                | SurfacePattern::FabricWeave => 2.8,
                SurfacePattern::PolishedMetal
                | SurfacePattern::Glass
                | SurfacePattern::CarPaint => 0.35,
                _ => 1.5,
            };

            for y in 0..h {
                for x in 0..w {
                    let idx = (y * w + x) as usize;
                    let hc = heights[idx];
                    let hl = heights[(y * w + (x + w - 1) % w) as usize];
                    let hr = heights[(y * w + (x + 1) % w) as usize];
                    let hu = heights[(((y + h - 1) % h) * w + x) as usize];
                    let hd = heights[(((y + 1) % h) * w + x) as usize];

                    // Tangent-space normal from Sobel height gradient
                    let dx = (hl - hr) * bump_str;
                    let dy = (hu - hd) * bump_str;
                    let len = (dx * dx + dy * dy + 1.0).sqrt();
                    let nx = ((dx / len) * 0.5 + 0.5).clamp(0.0, 1.0);
                    let ny = ((dy / len) * 0.5 + 0.5).clamp(0.0, 1.0);
                    let nz = ((1.0 / len) * 0.5 + 0.5).clamp(0.0, 1.0);
                    nrm_img.put_pixel(
                        x,
                        y,
                        image::Rgba([
                            (nx * 255.0) as u8,
                            (ny * 255.0) as u8,
                            (nz * 255.0) as u8,
                            255,
                        ]),
                    );

                    // Micro-modulated albedo
                    let mod_c = 0.84 + hc * 0.30;
                    let r = (spec.base_color[0] * mod_c).clamp(0.0, 1.0);
                    let g = (spec.base_color[1] * mod_c).clamp(0.0, 1.0);
                    let b = (spec.base_color[2] * mod_c).clamp(0.0, 1.0);
                    let a = spec.base_color[3].clamp(0.0, 1.0);
                    alb_img.put_pixel(
                        x,
                        y,
                        image::Rgba([
                            (r * 255.0) as u8,
                            (g * 255.0) as u8,
                            (b * 255.0) as u8,
                            (a * 255.0) as u8,
                        ]),
                    );

                    // Packed ORM: R = AO, G = Roughness, B = Metallic
                    let ao = (0.55 + hc * 0.45).clamp(0.0, 1.0);
                    let rgh = (spec.roughness + (0.5 - hc) * 0.16).clamp(0.03, 0.98);
                    let met = spec.metallic.clamp(0.0, 1.0);
                    orm_img.put_pixel(
                        x,
                        y,
                        image::Rgba([
                            (ao * 255.0) as u8,
                            (rgh * 255.0) as u8,
                            (met * 255.0) as u8,
                            255,
                        ]),
                    );
                }
            }
            alb_img.save(&alb_path)?;
            nrm_img.save(&nrm_path)?;
            orm_img.save(&orm_path)?;
        }

        let mut m = Material::preset(spec.id, spec.surface_type);
        // The PNGs contain absolute channel values, including glass opacity.
        // Apply each authored value once and let the sRGB view filter color in linear light.
        m.base_color = [1.0; 4];
        m.linear_color_factors = true;
        m.opacity = 1.0;
        m.metallic = 1.0;
        m.roughness = 1.0;
        m.blend_mode = if spec.base_color[3] < 0.99 {
            MaterialBlendMode::Translucent
        } else {
            MaterialBlendMode::Opaque
        };
        m.shading_model = spec.shading_model;
        m.albedo_texture = Some(alb_path.to_string_lossy().replace('\\', "/"));
        m.normal_texture = Some(nrm_path.to_string_lossy().replace('\\', "/"));
        m.metallic_roughness_texture = Some(orm_path.to_string_lossy().replace('\\', "/"));
        mats.insert(m);

        records.push(DragonVaultMaterialRecord {
            id: spec.id.to_string(),
            display_name: spec.display_name.to_string(),
            license: "CC0-1.0 (Original RedDragonEngine Procedural PBR)".to_string(),
            provenance: "engine_render::pbr_material_library".to_string(),
            albedo_map: alb_path.to_string_lossy().replace('\\', "/"),
            normal_map: nrm_path.to_string_lossy().replace('\\', "/"),
            orm_map: orm_path.to_string_lossy().replace('\\', "/"),
            metallic: spec.metallic,
            roughness: spec.roughness,
        });
    }

    let manifest_path: PathBuf = vault_dir.join("dragonvault_pbr20_manifest.json");
    std::fs::write(&manifest_path, serde_json::to_string_pretty(&records)?)?;
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_official_20_pbr_materials_have_real_texture_maps_and_manifest() {
        assert_eq!(OFFICIAL_20_PBR_SPECS.len(), 20);
        let ctx = EngineContext::new();
        let dir = std::env::temp_dir().join("rde_test_pbr20_vault");
        let recs = generate_and_register_official_20_pbr_materials(&ctx, &dir, 64).unwrap();
        assert_eq!(recs.len(), 20);
        let mats = ctx.materials.read();
        for r in &recs {
            let m = mats.get(&r.id).expect("material registered");
            assert!(
                m.albedo_texture.is_some()
                    && m.normal_texture.is_some()
                    && m.metallic_roughness_texture.is_some()
            );
            assert!(Path::new(&r.albedo_map).exists());
            assert!(Path::new(&r.normal_map).exists());
            assert!(Path::new(&r.orm_map).exists());
            assert!(m.linear_color_factors);
            assert_eq!(m.base_color, [1.0; 4]);
            assert_eq!(m.opacity, 1.0);
            assert_eq!(m.metallic, 1.0);
            assert_eq!(m.effective_roughness(), 1.0);
        }
        let glass = mats.get("pbr_vetro").unwrap();
        assert_eq!(glass.blend_mode, MaterialBlendMode::Translucent);
        let glass_albedo = image::open(glass.albedo_texture.as_ref().unwrap())
            .unwrap()
            .to_rgba8();
        let alpha = f32::from(glass_albedo.get_pixel(0, 0).0[3]) / 255.0 * glass.opacity;
        assert!((alpha - 0.85).abs() <= 1.0 / 255.0);

        let car_paint = mats.get("pbr_vernice_auto").unwrap();
        let orm = image::open(car_paint.metallic_roughness_texture.as_ref().unwrap())
            .unwrap()
            .to_rgba8();
        let metallic = f32::from(orm.get_pixel(0, 0).0[2]) / 255.0 * car_paint.metallic;
        assert!((metallic - 0.72).abs() <= 1.0 / 255.0);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
