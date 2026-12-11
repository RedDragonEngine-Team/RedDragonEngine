//! Material Instances, Multi-Layer Material Blending & 17-Category Organized Material Library
//! (`engine_core::material_library`).
//!
//! Extends `engine_core::material::Material` without duplicating it:
//! - `MaterialInstance`: inherits from a master `Material` with scalar/vector/texture overrides + dynamic state
//! - `MaterialLayerStack`: composites multi-layer surfaces (e.g., Paint over Metal, Wet Asphalt, Snow on Rock)
//! - `OrganizedMaterialLibrary`: 17 canonical categories (Metal, Wood, Concrete, Stone, Brick, Asphalt,
//!   Plastic, Rubber, Glass, Fabric, Leather, Terrain, Sand, Vegetation, Water, Emissive, Damaged)

use crate::material::{Material, MaterialBlendMode, MaterialShadingModel, PhysicalSurfaceType};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MaterialCategory {
    Metal,
    Wood,
    Concrete,
    Stone,
    Brick,
    Asphalt,
    Plastic,
    Rubber,
    Glass,
    Fabric,
    Leather,
    Terrain,
    Sand,
    Vegetation,
    Water,
    Emissive,
    Damaged,
}

impl MaterialCategory {
    pub const ALL: [Self; 17] = [
        Self::Metal,
        Self::Wood,
        Self::Concrete,
        Self::Stone,
        Self::Brick,
        Self::Asphalt,
        Self::Plastic,
        Self::Rubber,
        Self::Glass,
        Self::Fabric,
        Self::Leather,
        Self::Terrain,
        Self::Sand,
        Self::Vegetation,
        Self::Water,
        Self::Emissive,
        Self::Damaged,
    ];
}

/// Child Material Instance that inherits from a master `Material` and overrides specific parameters.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialInstance {
    pub name: String,
    pub parent_material: String,
    pub category: MaterialCategory,
    pub tags: Vec<String>,
    pub base_color_override: Option<[f32; 4]>,
    pub metallic_override: Option<f32>,
    pub roughness_override: Option<f32>,
    pub emissive_override: Option<[f32; 3]>,
    pub emissive_strength_override: Option<f32>,
    pub wetness_override: Option<f32>,
    pub albedo_texture_override: Option<String>,
    pub scalar_params: HashMap<String, f32>,
    pub vector_params: HashMap<String, [f32; 3]>,
}

impl MaterialInstance {
    pub fn new(
        name: impl Into<String>,
        parent_material: impl Into<String>,
        category: MaterialCategory,
    ) -> Self {
        Self {
            name: name.into(),
            parent_material: parent_material.into(),
            category,
            tags: Vec::new(),
            base_color_override: None,
            metallic_override: None,
            roughness_override: None,
            emissive_override: None,
            emissive_strength_override: None,
            wetness_override: None,
            albedo_texture_override: None,
            scalar_params: HashMap::new(),
            vector_params: HashMap::new(),
        }
    }

    /// Resolves this instance against `parent` + optional runtime weather/damage state into a concrete `Material`.
    pub fn resolve(&self, parent: &Material, rain_wetness: f32, surface_damage: f32) -> Material {
        let mut out = parent.clone();
        out.name = self.name.clone();
        if let Some(c) = self.base_color_override {
            out.base_color = c;
        }
        if let Some(m) = self.metallic_override {
            out.metallic = m.clamp(0.0, 1.0);
        }
        if let Some(r) = self.roughness_override {
            out.roughness = r.clamp(0.02, 1.0);
        }
        if let Some(e) = self.emissive_override {
            out.emissive = e;
        }
        if let Some(es) = self.emissive_strength_override {
            out.emissive_strength = es.max(0.0);
        }
        if let Some(w) = self.wetness_override {
            out.physical.wetness = w.clamp(0.0, 1.0);
        }
        if let Some(ref tex) = self.albedo_texture_override {
            out.albedo_texture = Some(tex.clone());
        }
        // Dynamic environmental reactivity (rain darkens porous albedo & lowers roughness; damage roughens & dulls)
        let rain_wetness = if rain_wetness.is_finite() {
            rain_wetness
        } else {
            0.0
        };
        let surface_damage = if surface_damage.is_finite() {
            surface_damage
        } else {
            0.0
        };
        let eff_wet = (out.physical.wetness + rain_wetness).clamp(0.0, 1.0);
        out.physical.wetness = eff_wet;
        if eff_wet > 0.01 {
            let darken = 1.0 - eff_wet * 0.28;
            out.base_color[0] *= darken;
            out.base_color[1] *= darken;
            out.base_color[2] *= darken;
            out.roughness = (out.roughness * (1.0 - eff_wet * 0.65)).clamp(0.04, 1.0);
        }
        let dmg = surface_damage.clamp(0.0, 1.0);
        if dmg > 0.01 {
            out.roughness = (out.roughness + dmg * 0.35).clamp(0.04, 1.0);
            out.metallic = (out.metallic * (1.0 - dmg * 0.4)).clamp(0.0, 1.0);
        }
        out
    }
}

/// Blending rule for a multi-layer surface coat (e.g., Snow on top slopes, Rust in crevices, Paint over Metal).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum LayerBlendRule {
    ConstantMask(f32),
    UpwardSlope { min_up_dot: f32, sharpness: f32 },
    HeightThreshold { min_height: f32, transition: f32 },
    WetnessDriven,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialLayer {
    pub label: String,
    pub material: Material,
    pub rule: LayerBlendRule,
}

/// Multi-layer material compositor (§24): blends base + ordered overlay layers into an effective `Material`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialLayerStack {
    pub name: String,
    pub base: Material,
    pub layers: Vec<MaterialLayer>,
}

impl MaterialLayerStack {
    pub fn new(name: impl Into<String>, base: Material) -> Self {
        Self {
            name: name.into(),
            base,
            layers: Vec::new(),
        }
    }

    pub fn with_layer(
        mut self,
        label: impl Into<String>,
        material: Material,
        rule: LayerBlendRule,
    ) -> Self {
        self.layers.push(MaterialLayer {
            label: label.into(),
            material,
            rule,
        });
        self
    }

    /// Evaluates the blended material at a surface point with `normal_y` (0..1), `height_m`, and `wetness` (0..1).
    pub fn evaluate(&self, normal_y: f32, height_m: f32, wetness: f32) -> Material {
        let mut acc = self.base.clone();
        acc.name = self.name.clone();
        for layer in &self.layers {
            let w = match layer.rule {
                LayerBlendRule::ConstantMask(m) => m.clamp(0.0, 1.0),
                LayerBlendRule::UpwardSlope {
                    min_up_dot,
                    sharpness,
                } => ((normal_y - min_up_dot) * sharpness.max(0.5)).clamp(0.0, 1.0),
                LayerBlendRule::HeightThreshold {
                    min_height,
                    transition,
                } => ((height_m - min_height) / transition.max(0.01)).clamp(0.0, 1.0),
                LayerBlendRule::WetnessDriven => wetness.clamp(0.0, 1.0),
            };
            if !w.is_finite() || w <= 1e-4 {
                continue;
            }
            for c in 0..4 {
                acc.base_color[c] =
                    acc.base_color[c] * (1.0 - w) + layer.material.base_color[c] * w;
            }
            acc.metallic = acc.metallic * (1.0 - w) + layer.material.metallic * w;
            acc.roughness = acc.roughness * (1.0 - w) + layer.material.roughness * w;
            acc.physical.friction =
                acc.physical.friction * (1.0 - w) + layer.material.physical.friction * w;
            acc.physical.restitution =
                acc.physical.restitution * (1.0 - w) + layer.material.physical.restitution * w;
        }
        acc
    }
}

/// Organized 17-category Material Library with PBR + Physical + Acoustic presets (§27).
pub fn default_17_category_library() -> Vec<(MaterialCategory, Material)> {
    let mk = |name: &str,
              col: [f32; 4],
              met: f32,
              rough: f32,
              st: PhysicalSurfaceType,
              blend: MaterialBlendMode,
              shading: MaterialShadingModel| {
        let mut m = Material::preset(name, st);
        m.base_color = col;
        m.metallic = met;
        m.roughness = rough;
        m.blend_mode = blend;
        m.shading_model = shading;
        m
    };
    let mut emissive = mk(
        "M_Emissive_Neon",
        [0.15, 0.72, 1.0, 1.0],
        0.0,
        0.25,
        PhysicalSurfaceType::Glass,
        MaterialBlendMode::Opaque,
        MaterialShadingModel::Unlit,
    );
    emissive.emissive = [0.2, 0.8, 1.0];
    emissive.emissive_strength = 4.5;

    let mut damaged = mk(
        "M_Damaged_RustyMetal",
        [0.38, 0.21, 0.14, 1.0],
        0.45,
        0.82,
        PhysicalSurfaceType::Iron,
        MaterialBlendMode::Opaque,
        MaterialShadingModel::DefaultLit,
    );
    damaged.physical.friction = 0.78;

    vec![
        (
            MaterialCategory::Metal,
            mk(
                "M_Metal_BrushedSteel",
                [0.76, 0.78, 0.82, 1.0],
                0.95,
                0.28,
                PhysicalSurfaceType::Metal,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Wood,
            mk(
                "M_Wood_OakPlanks",
                [0.46, 0.30, 0.17, 1.0],
                0.0,
                0.68,
                PhysicalSurfaceType::Wood,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Concrete,
            mk(
                "M_Concrete_Poured",
                [0.52, 0.53, 0.54, 1.0],
                0.0,
                0.84,
                PhysicalSurfaceType::Concrete,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Stone,
            mk(
                "M_Stone_Limestone",
                [0.62, 0.59, 0.53, 1.0],
                0.0,
                0.78,
                PhysicalSurfaceType::Stone,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Brick,
            mk(
                "M_Brick_RedMasonry",
                [0.54, 0.23, 0.18, 1.0],
                0.0,
                0.82,
                PhysicalSurfaceType::Brick,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Asphalt,
            mk(
                "M_Asphalt_Road",
                [0.16, 0.16, 0.18, 1.0],
                0.0,
                0.88,
                PhysicalSurfaceType::Asphalt,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Plastic,
            mk(
                "M_Plastic_Polymer",
                [0.82, 0.22, 0.18, 1.0],
                0.0,
                0.34,
                PhysicalSurfaceType::Plastic,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::ClearCoat,
            ),
        ),
        (
            MaterialCategory::Rubber,
            mk(
                "M_Rubber_Tire",
                [0.11, 0.11, 0.12, 1.0],
                0.0,
                0.76,
                PhysicalSurfaceType::Rubber,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Glass,
            mk(
                "M_Glass_Architectural",
                [0.84, 0.94, 0.98, 0.32],
                0.05,
                0.06,
                PhysicalSurfaceType::Glass,
                MaterialBlendMode::Translucent,
                MaterialShadingModel::ClearCoat,
            ),
        ),
        (
            MaterialCategory::Fabric,
            mk(
                "M_Fabric_Canvas",
                [0.48, 0.45, 0.40, 1.0],
                0.0,
                0.92,
                PhysicalSurfaceType::Fabric,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Leather,
            mk(
                "M_Leather_Worn",
                [0.28, 0.17, 0.11, 1.0],
                0.0,
                0.56,
                PhysicalSurfaceType::Leather,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Terrain,
            mk(
                "M_Terrain_Soil",
                [0.32, 0.25, 0.18, 1.0],
                0.0,
                0.90,
                PhysicalSurfaceType::Dirt,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Sand,
            mk(
                "M_Sand_Dune",
                [0.76, 0.67, 0.48, 1.0],
                0.0,
                0.86,
                PhysicalSurfaceType::Sand,
                MaterialBlendMode::Opaque,
                MaterialShadingModel::DefaultLit,
            ),
        ),
        (
            MaterialCategory::Vegetation,
            mk(
                "M_Vegetation_Foliage",
                [0.20, 0.44, 0.18, 1.0],
                0.0,
                0.62,
                PhysicalSurfaceType::Grass,
                MaterialBlendMode::Masked,
                MaterialShadingModel::TwoSidedFoliage,
            ),
        ),
        (
            MaterialCategory::Water,
            mk(
                "M_Water_Clear",
                [0.12, 0.38, 0.52, 0.58],
                0.0,
                0.05,
                PhysicalSurfaceType::Water,
                MaterialBlendMode::Translucent,
                MaterialShadingModel::ClearCoat,
            ),
        ),
        (MaterialCategory::Emissive, emissive),
        (MaterialCategory::Damaged, damaged),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_material_instance_inheritance_and_multilayer_blending() {
        let lib = default_17_category_library();
        assert_eq!(lib.len(), 17);
        let steel = &lib[0].1;
        let mut inst =
            MaterialInstance::new("MI_WetBlueSteel", &steel.name, MaterialCategory::Metal);
        inst.base_color_override = Some([0.2, 0.4, 0.8, 1.0]);
        let resolved = inst.resolve(steel, 0.8, 0.0);
        assert!(
            resolved.roughness < steel.roughness,
            "Rain wetness must lower roughness"
        );
        assert!(
            resolved.base_color[2] < 0.8,
            "Rain wetness must darken base color"
        );

        let mut snow = Material::preset("Snow", PhysicalSurfaceType::Dirt);
        snow.base_color = [0.95, 0.97, 1.0, 1.0];
        snow.roughness = 0.72;
        let stack = MaterialLayerStack::new("M_SnowyRock", lib[3].1.clone()).with_layer(
            "SnowCap",
            snow,
            LayerBlendRule::UpwardSlope {
                min_up_dot: 0.6,
                sharpness: 4.0,
            },
        );
        let top = stack.evaluate(1.0, 5.0, 0.0);
        let cliff = stack.evaluate(0.1, 5.0, 0.0);
        assert!(
            top.base_color[0] > cliff.base_color[0] + 0.25,
            "Flat top should receive snow while vertical cliff stays rock"
        );
    }
}
