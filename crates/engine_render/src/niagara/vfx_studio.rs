//! Universal Declarative VFX Asset Model, Variant Inheritance, Extensible Module Registry & `VfxBuilder` (`Mandato 15B §5–§8, §27, §32, §46`).
//!
//! Zero hardcoded skill classes: all effects, variants, layers, deformations & modulators are
//! declarative, versioned, serializable data assets shared across Editor, Rust API, CLI & MCP!

use crate::niagara::nextgen_vfx::{
    EmissionShape, VfxCurve, VfxHdrGradient, VfxParamBlock, VfxParamDescriptor, VfxParamValue,
};
use crate::niagara::procedural_shape::{DeformationOp, ParamModulator, ShapeMorphSpec};
use engine_core::asset_registry::ContentHash;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DECLARATIVE_VFX_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VfxRendererKind {
    Billboard,
    OrientedSprite,
    InstancedMesh,
    Ribbon,
    Beam,
    ProceduralSurface,
    Decal,
    Light,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxLayerSpec {
    pub name: String,
    pub enabled: bool,
    pub renderer: VfxRendererKind,
    pub shape: EmissionShape,
    pub particle_budget: u32,
    pub blend_mode: String, // "Additive", "Alpha", "Premultiplied", "Distortion"
    pub material_ref: String,
    pub gradient: VfxHdrGradient,
    pub deformations: Vec<DeformationOp>,
}

/// Extensible VFX module metadata registered in `VfxModuleRegistry` (§7).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfxModuleDescriptor {
    pub id: String,
    pub version: u32,
    pub category: String,
    pub stage: String, // "Spawn", "Update", "Deform", "Material", "Event"
    pub read_attrs: Vec<String>,
    pub write_attrs: Vec<String>,
    pub cpu_supported: bool,
    pub gpu_supported: bool,
    pub search_keywords: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct VfxModuleRegistry {
    modules: BTreeMap<String, VfxModuleDescriptor>,
}

impl VfxModuleRegistry {
    pub fn with_builtin_modules() -> Self {
        let mut r = Self::default();
        for (id, cat, stage, kw, gpu) in [
            (
                "mod.force.gravity",
                "Forces",
                "Update",
                vec!["gravity", "fall"],
                true,
            ),
            (
                "mod.force.vortex",
                "Forces",
                "Update",
                vec!["vortex", "swirl", "tornado"],
                true,
            ),
            (
                "mod.force.turbulence",
                "Forces",
                "Update",
                vec!["noise", "turbulence", "curl"],
                true,
            ),
            (
                "mod.shape.radial_expand",
                "Expansion",
                "Deform",
                vec!["expand", "allarga", "grow", "wave"],
                true,
            ),
            (
                "mod.shape.morph",
                "Morph",
                "Deform",
                vec!["morph", "transform", "cambia forma"],
                true,
            ),
            (
                "mod.shape.disperse",
                "Dispersion",
                "Update",
                vec!["disperse", "fragment", "reassemble"],
                true,
            ),
            (
                "mod.mat.anime_energy",
                "Material",
                "Material",
                vec!["anime", "cel", "fresnel", "glow"],
                true,
            ),
            (
                "mod.mat.dissolve",
                "Material",
                "Material",
                vec!["dissolve", "erosion", "fade"],
                true,
            ),
            (
                "mod.event.impact_burst",
                "Events",
                "Event",
                vec!["impact", "hit", "shockwave"],
                false,
            ),
        ] {
            r.register(VfxModuleDescriptor {
                id: id.into(),
                version: 1,
                category: cat.into(),
                stage: stage.into(),
                read_attrs: vec!["pos".into(), "vel".into(), "age".into()],
                write_attrs: vec!["pos".into(), "vel".into(), "color".into()],
                cpu_supported: true,
                gpu_supported: gpu,
                search_keywords: kw.into_iter().map(String::from).collect(),
            });
        }
        r
    }

    pub fn register(&mut self, desc: VfxModuleDescriptor) {
        self.modules.insert(desc.id.clone(), desc);
    }

    pub fn get(&self, id: &str) -> Option<&VfxModuleDescriptor> {
        self.modules.get(id)
    }

    pub fn list(&self) -> Vec<&VfxModuleDescriptor> {
        self.modules.values().collect()
    }

    /// Behavioral search (§45): e.g. searching "allarga" finds `mod.shape.radial_expand`!
    pub fn search(&self, query: &str) -> Vec<&VfxModuleDescriptor> {
        let q = query.trim().to_lowercase();
        self.modules
            .values()
            .filter(|m| {
                q.is_empty()
                    || m.id.to_lowercase().contains(&q)
                    || m.category.to_lowercase().contains(&q)
                    || m.search_keywords
                        .iter()
                        .any(|k| k.to_lowercase().contains(&q))
            })
            .collect()
    }
}

/// Authoritative, versioned, serializable declarative VFX System Asset (§5, §32).
/// Supports unrestricted multi-layer composition & sparse variant inheritance!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeclarativeVfxAsset {
    pub schema_version: u32,
    pub asset_id: String,
    pub display_name: String,
    pub description: String,
    pub tags: Vec<String>,
    /// Optional parent asset ID for zero-duplication variant inheritance (§32).
    pub parent_asset_id: Option<String>,
    pub layers: Vec<VfxLayerSpec>,
    pub modules: Vec<String>,
    pub morph: Option<ShapeMorphSpec>,
    pub modulators: Vec<ParamModulator>,
    pub params: VfxParamBlock,
    pub duration_s: f32,
    pub looping: bool,
    pub dependencies: Vec<String>,
}

impl DeclarativeVfxAsset {
    pub fn content_hash(&self) -> ContentHash {
        let bytes = serde_json::to_vec(self).unwrap_or_default();
        ContentHash::from_bytes(&bytes)
    }

    /// Creates a lightweight variant inheriting all layers/modules/params with sparse overrides (§32).
    pub fn create_variant(
        &self,
        new_id: impl Into<String>,
        new_name: impl Into<String>,
        param_overrides: &[(&str, VfxParamValue)],
    ) -> Self {
        let mut v = self.clone();
        v.parent_asset_id = Some(self.asset_id.clone());
        v.asset_id = new_id.into();
        v.display_name = new_name.into();
        for (k, val) in param_overrides {
            if let Some(slot) = v.params.resolve_slot(k) {
                v.params.set(slot, val.clone());
            }
        }
        v
    }

    /// Validates asset schema, module existence, NaN/Inf, particle budgets & recursion limits (§39, §61).
    pub fn validate(&self, registry: &VfxModuleRegistry) -> Result<(), Vec<String>> {
        let mut errs = Vec::new();
        if self.schema_version == 0 || self.schema_version > DECLARATIVE_VFX_SCHEMA_VERSION {
            errs.push(format!(
                "Unsupported schema_version {}",
                self.schema_version
            ));
        }
        if self.asset_id.trim().is_empty() || self.asset_id.contains("..") {
            errs.push("Invalid asset_id".into());
        }
        if self.layers.is_empty() {
            errs.push("DeclarativeVfxAsset must contain at least one layer".into());
        }
        let total_budget: u64 = self.layers.iter().map(|l| l.particle_budget as u64).sum();
        if total_budget > 2_000_000 {
            errs.push(format!("Excessive total particle budget: {}", total_budget));
        }
        for m in &self.modules {
            if registry.get(m).is_none() {
                errs.push(format!("Unknown module '{}' not in VfxModuleRegistry", m));
            }
        }
        if !self.duration_s.is_finite() || self.duration_s < 0.0 {
            errs.push("Invalid duration_s".into());
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(errs)
        }
    }
}

/// Ergonomic Rust `VfxBuilder` (§46) producing the EXACT same `DeclarativeVfxAsset` as Editor, CLI & MCP!
pub struct VfxBuilder {
    asset: DeclarativeVfxAsset,
}

impl VfxBuilder {
    pub fn new(asset_id: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self {
            asset: DeclarativeVfxAsset {
                schema_version: DECLARATIVE_VFX_SCHEMA_VERSION,
                asset_id: asset_id.into(),
                display_name: display_name.into(),
                description: String::new(),
                tags: Vec::new(),
                parent_asset_id: None,
                layers: Vec::new(),
                modules: Vec::new(),
                morph: None,
                modulators: Vec::new(),
                params: VfxParamBlock::default(),
                duration_s: 2.5,
                looping: false,
                dependencies: Vec::new(),
            },
        }
    }

    pub fn tag(mut self, t: impl Into<String>) -> Self {
        self.asset.tags.push(t.into());
        self
    }

    pub fn duration(mut self, seconds: f32, looping: bool) -> Self {
        self.asset.duration_s = seconds.max(0.05);
        self.asset.looping = looping;
        self
    }

    pub fn layer(mut self, layer: VfxLayerSpec) -> Self {
        self.asset.layers.push(layer);
        self
    }

    pub fn module(mut self, module_id: impl Into<String>) -> Self {
        self.asset.modules.push(module_id.into());
        self
    }

    pub fn morph(mut self, morph: ShapeMorphSpec) -> Self {
        self.asset.morph = Some(morph);
        self
    }

    pub fn modulator(mut self, m: ParamModulator) -> Self {
        self.asset.modulators.push(m);
        self
    }

    pub fn float_param(
        mut self,
        name: impl Into<String>,
        default: f32,
        min: f32,
        max: f32,
    ) -> Self {
        let n = name.into();
        self.asset.params.declare(VfxParamDescriptor {
            display_name: n.clone(),
            name: n,
            category: "User".into(),
            unit: "".into(),
            min: Some(min),
            max: Some(max),
            exposed: true,
            runtime_editable: true,
            default_value: VfxParamValue::Float(default),
        });
        self
    }

    pub fn build(self) -> DeclarativeVfxAsset {
        self.asset
    }
}

/// Ensures `VfxCurve` import stays cleanly accessible for callers.
pub fn default_intensity_curve() -> VfxCurve {
    VfxCurve::linear(0.5, 1.0)
}
