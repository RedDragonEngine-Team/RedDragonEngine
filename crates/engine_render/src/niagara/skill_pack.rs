//! Declarative Skill Assets, Multi-Phase Skill Composition, 8 Data-Driven Showcases (§57–§58)
//! & Secure Content Pack Ecosystem (`ContentPackArchive`, `ContentPackValidator`, §36–§39, §59).

use crate::niagara::nextgen_vfx::{EmissionShape, HdrColorStop, VfxCurve, VfxHdrGradient};
use crate::niagara::procedural_shape::{
    DeformationOp, ModulatorBlend, ModulatorKind, MorphStrategy, ParamModulator, ShapeMorphSpec,
};
use crate::niagara::vfx_studio::{
    DeclarativeVfxAsset, VfxBuilder, VfxLayerSpec, VfxModuleRegistry, VfxRendererKind,
};
use serde::{Deserialize, Serialize};

// ============================================================================
// 1. DECLARATIVE SKILL ASSET & MULTI-PHASE COMPOSITION (§33–§35)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SkillPhaseKind {
    Activation,
    Charge,
    Aim,
    Release,
    ProjectileOrBeam,
    Hit,
    Impact,
    Recovery,
    Cooldown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillPhaseSpec {
    pub phase: SkillPhaseKind,
    pub duration_s: f32,
    pub cancellable: bool,
    pub animation_clip: Option<String>,
    pub vfx_asset_id: Option<String>,
    pub audio_event: Option<String>,
    pub hitbox_radius_m: Option<f32>,
    pub damage_multiplier: f32,
}

/// Authoritative declarative Skill Asset separating gameplay rules from replaceable VFX presentation (§35).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillAsset {
    pub schema_version: u32,
    pub skill_id: String,
    pub display_name: String,
    pub category: String,
    pub tags: Vec<String>,
    pub resource_cost: f32,
    pub cooldown_s: f32,
    pub charges: u32,
    pub base_damage: f32,
    pub phases: Vec<SkillPhaseSpec>,
}

impl SkillAsset {
    /// Authoritative gameplay duration derived strictly from `phases` — NEVER from particle lifetime (§34)!
    pub fn authoritative_duration_s(&self) -> f32 {
        self.phases.iter().map(|p| p.duration_s.max(0.0)).sum()
    }

    pub fn referenced_vfx_ids(&self) -> Vec<String> {
        self.phases
            .iter()
            .filter_map(|p| p.vfx_asset_id.clone())
            .collect()
    }
}

// ============================================================================
// 2. SECURE CONTENT PACK ECOSYSTEM (§36–§39, §59)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentPackManifest {
    pub schema_version: u32,
    pub pack_id: String,
    pub version: String,
    pub author: String,
    pub license: String,
    pub min_engine_version: String,
    pub dependencies: Vec<String>,
    pub declarative_only: bool, // True = zero executable native code (§39)!
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentPackArchive {
    pub manifest: ContentPackManifest,
    pub vfx_assets: Vec<DeclarativeVfxAsset>,
    pub skill_assets: Vec<SkillAsset>,
}

impl ContentPackArchive {
    pub fn to_json(&self) -> anyhow::Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json_validated(text: &str, registry: &VfxModuleRegistry) -> anyhow::Result<Self> {
        // Guard against oversized decompression/JSON bombs (§39)
        if text.len() > 16 * 1024 * 1024 {
            anyhow::bail!("ContentPack payload exceeds 16 MB safety limit");
        }
        let pack: Self = serde_json::from_str(text)?;
        pack.validate_security(registry)?;
        Ok(pack)
    }

    /// Strict security & dependency validator treating external packs as untrusted (§39).
    pub fn validate_security(&self, registry: &VfxModuleRegistry) -> anyhow::Result<()> {
        if self.manifest.schema_version == 0 || self.manifest.schema_version > 1 {
            anyhow::bail!(
                "Unsupported ContentPack schema_version {}",
                self.manifest.schema_version
            );
        }
        if !self.manifest.declarative_only {
            anyhow::bail!(
                "Refusing non-declarative ContentPack without explicit native plugin authorization"
            );
        }
        for s in [
            &self.manifest.pack_id,
            &self.manifest.author,
            &self.manifest.license,
        ] {
            if s.trim().is_empty() || s.contains("..") || s.starts_with('/') || s.starts_with('\\')
            {
                anyhow::bail!("Unsafe or empty manifest field '{}'", s);
            }
        }
        for vfx in &self.vfx_assets {
            if let Err(errs) = vfx.validate(registry) {
                anyhow::bail!(
                    "Invalid VFX '{}' in pack: {}",
                    vfx.asset_id,
                    errs.join("; ")
                );
            }
        }
        // Verify every SkillAsset VFX dependency resolves inside the pack or declared dependencies!
        let local_ids: std::collections::HashSet<&str> = self
            .vfx_assets
            .iter()
            .map(|v| v.asset_id.as_str())
            .collect();
        for sk in &self.skill_assets {
            for dep in sk.referenced_vfx_ids() {
                if dep.contains("..") {
                    anyhow::bail!("Path traversal in skill VFX ref '{}'", dep);
                }
                if !local_ids.contains(dep.as_str()) && !self.manifest.dependencies.contains(&dep) {
                    anyhow::bail!(
                        "Unresolved skill dependency '{}' in skill '{}'",
                        dep,
                        sk.skill_id
                    );
                }
            }
        }
        Ok(())
    }
}

// ============================================================================
// 3. ALL 8 MANDATORY SHOWCASES (§57), 3 SKILL ASSETS (§58) & DEMO PACK (§59)
// ============================================================================

fn hdr_grad(c0: [f32; 3], i0: f32, c1: [f32; 3], i1: f32) -> VfxHdrGradient {
    VfxHdrGradient {
        stops: vec![
            HdrColorStop {
                t: 0.0,
                rgb: c0,
                hdr_intensity: i0,
                alpha: 1.0,
            },
            HdrColorStop {
                t: 1.0,
                rgb: c1,
                hdr_intensity: i1,
                alpha: 0.0,
            },
        ],
    }
}

/// Builds all 8 mandatory Mandato 15B Showcases purely through `VfxBuilder` data assets (zero hardcoded skill classes!).
pub fn build_mandato_15b_showcase_assets() -> Vec<DeclarativeVfxAsset> {
    let base_slash = VfxBuilder::new("vfx.eclipse_crescent", "Eclipse Crescent")
        .tag("slash")
        .tag("anime")
        .duration(1.4, false)
        .float_param("Intensity", 4.5, 0.1, 12.0)
        .float_param("Curvature", 1.2, 0.1, 4.0)
        .module("mod.mat.anime_energy")
        .module("mod.mat.dissolve")
        .layer(VfxLayerSpec {
            name: "DarkCoreSlash".into(),
            enabled: true,
            renderer: VfxRendererKind::ProceduralSurface,
            shape: EmissionShape::Arc {
                radius: 3.2,
                angle_deg: 170.0,
            },
            particle_budget: 256,
            blend_mode: "Additive".into(),
            material_ref: "mat.anime_energy".into(),
            gradient: hdr_grad([0.08, 0.02, 0.12], 1.2, [0.98, 0.12, 0.25], 5.0),
            deformations: vec![DeformationOp::Bend {
                curvature: 0.45,
                weight: 1.0,
            }],
        })
        .build();

    let infinite_blade = base_slash.create_variant(
        "vfx.infinite_blade",
        "Infinite Blade",
        &[(
            "Intensity",
            crate::niagara::nextgen_vfx::VfxParamValue::Float(6.5),
        )],
    );

    vec![
        // 1. Celestial Wave (sphere -> beam morph!)
        VfxBuilder::new("vfx.celestial_wave", "Celestial Wave")
            .tag("beam")
            .tag("charged")
            .duration(3.5, false)
            .float_param("Intensity", 6.0, 0.1, 15.0)
            .module("mod.shape.morph")
            .module("mod.shape.radial_expand")
            .module("mod.mat.anime_energy")
            .morph(ShapeMorphSpec {
                from_shape: "Sphere".into(),
                to_shape: "Beam".into(),
                strategy: MorphStrategy::CompatibleVertexLerp,
                transition_curve: VfxCurve::linear(0.0, 1.0),
            })
            .modulator(ParamModulator {
                target_param: "Intensity".into(),
                kind: ModulatorKind::Sine {
                    frequency: 4.0,
                    amplitude: 0.8,
                    phase: 0.0,
                },
                blend: ModulatorBlend::Add,
            })
            .layer(VfxLayerSpec {
                name: "WaveCore".into(),
                enabled: true,
                renderer: VfxRendererKind::Beam,
                shape: EmissionShape::Cylinder {
                    radius: 0.6,
                    height: 18.0,
                    surface_only: true,
                },
                particle_budget: 1024,
                blend_mode: "Additive".into(),
                material_ref: "mat.anime_energy".into(),
                gradient: hdr_grad([1.0, 1.0, 1.0], 6.0, [0.15, 0.75, 1.0], 3.5),
                deformations: vec![DeformationOp::Stretch {
                    axis: [0.0, 0.0, 1.0],
                    factor: 2.5,
                    weight: 1.0,
                }],
            })
            .build(),
        // 2. Eclipse Crescent
        base_slash,
        // 3. Solar Ascension
        VfxBuilder::new("vfx.solar_ascension", "Solar Ascension")
            .tag("aura")
            .tag("transformation")
            .duration(5.0, true)
            .float_param("Intensity", 5.0, 0.1, 12.0)
            .module("mod.force.vortex")
            .module("mod.force.turbulence")
            .layer(VfxLayerSpec {
                name: "GoldenAuraShell".into(),
                enabled: true,
                renderer: VfxRendererKind::ProceduralSurface,
                shape: EmissionShape::Cylinder {
                    radius: 0.8,
                    height: 2.8,
                    surface_only: true,
                },
                particle_budget: 2048,
                blend_mode: "Additive".into(),
                material_ref: "mat.anime_energy".into(),
                gradient: hdr_grad([1.0, 0.96, 0.78], 5.0, [1.0, 0.55, 0.05], 2.5),
                deformations: vec![DeformationOp::Wave {
                    amplitude: 0.15,
                    frequency: 4.0,
                    speed: 6.0,
                    weight: 1.0,
                }],
            })
            .build(),
        // 4. Astral Vortex
        VfxBuilder::new("vfx.astral_vortex", "Astral Vortex")
            .tag("sphere")
            .tag("vortex")
            .duration(2.8, false)
            .float_param("Intensity", 5.5, 0.1, 12.0)
            .module("mod.force.vortex")
            .layer(VfxLayerSpec {
                name: "VortexCore".into(),
                enabled: true,
                renderer: VfxRendererKind::Billboard,
                shape: EmissionShape::Sphere {
                    radius: 1.1,
                    surface_only: false,
                },
                particle_budget: 1500,
                blend_mode: "Additive".into(),
                material_ref: "mat.anime_energy".into(),
                gradient: hdr_grad([0.9, 0.98, 1.0], 5.5, [0.1, 0.45, 1.0], 2.5),
                deformations: vec![DeformationOp::Swirl {
                    strength: 3.0,
                    falloff: 0.5,
                    weight: 1.0,
                }],
            })
            .build(),
        // 5. Fractured Nova (dispersion & reassembly)
        VfxBuilder::new("vfx.fractured_nova", "Fractured Nova")
            .tag("explosion")
            .tag("reassembly")
            .duration(3.0, false)
            .module("mod.shape.disperse")
            .module("mod.event.impact_burst")
            .layer(VfxLayerSpec {
                name: "NovaFragments".into(),
                enabled: true,
                renderer: VfxRendererKind::InstancedMesh,
                shape: EmissionShape::Sphere {
                    radius: 1.5,
                    surface_only: true,
                },
                particle_budget: 1200,
                blend_mode: "Additive".into(),
                material_ref: "mat.anime_energy".into(),
                gradient: hdr_grad([1.0, 0.92, 0.65], 6.0, [0.95, 0.2, 0.05], 2.0),
                deformations: vec![],
            })
            .build(),
        // 6. Serpent Arc (dynamic spline beam)
        VfxBuilder::new("vfx.serpent_arc", "Serpent Arc")
            .tag("spline")
            .tag("electric")
            .duration(2.2, false)
            .module("mod.force.turbulence")
            .layer(VfxLayerSpec {
                name: "SplineArc".into(),
                enabled: true,
                renderer: VfxRendererKind::Ribbon,
                shape: EmissionShape::Helix {
                    radius: 0.8,
                    height: 8.0,
                    turns: 3.0,
                },
                particle_budget: 512,
                blend_mode: "Additive".into(),
                material_ref: "mat.anime_energy".into(),
                gradient: hdr_grad([0.95, 0.88, 1.0], 5.5, [0.55, 0.12, 1.0], 3.0),
                deformations: vec![DeformationOp::Twist {
                    angle_deg_per_unit: 45.0,
                    weight: 1.0,
                }],
            })
            .build(),
        // 7. Elemental Morph
        VfxBuilder::new("vfx.elemental_morph", "Elemental Morph")
            .tag("morph")
            .tag("elemental")
            .duration(4.0, true)
            .module("mod.shape.morph")
            .morph(ShapeMorphSpec {
                from_shape: "Torus".into(),
                to_shape: "Sphere".into(),
                strategy: MorphStrategy::ParticleDispersionReassembly,
                transition_curve: VfxCurve::linear(0.0, 1.0),
            })
            .layer(VfxLayerSpec {
                name: "ElementalFlow".into(),
                enabled: true,
                renderer: VfxRendererKind::Billboard,
                shape: EmissionShape::Torus {
                    major_radius: 1.4,
                    minor_radius: 0.3,
                },
                particle_budget: 1000,
                blend_mode: "Additive".into(),
                material_ref: "mat.anime_energy".into(),
                gradient: hdr_grad([0.2, 0.95, 0.65], 4.0, [0.95, 0.35, 0.1], 3.0),
                deformations: vec![],
            })
            .build(),
        // 8. Infinite Blade (variant of Eclipse Crescent!)
        infinite_blade,
    ]
}

/// Builds the 3 generic showcase Skill Assets (§58) referencing the declarative VFX assets above.
pub fn build_mandato_15b_showcase_skills() -> Vec<SkillAsset> {
    vec![
        SkillAsset {
            schema_version: 1,
            skill_id: "skill.charged_energy_attack".into(),
            display_name: "Charged Energy Attack".into(),
            category: "Offense".into(),
            tags: vec!["beam".into(), "charged".into()],
            resource_cost: 40.0,
            cooldown_s: 8.0,
            charges: 1,
            base_damage: 180.0,
            phases: vec![
                SkillPhaseSpec {
                    phase: SkillPhaseKind::Charge,
                    duration_s: 0.9,
                    cancellable: true,
                    animation_clip: Some("Anim_Charge".into()),
                    vfx_asset_id: Some("vfx.astral_vortex".into()),
                    audio_event: Some("sfx.charge".into()),
                    hitbox_radius_m: None,
                    damage_multiplier: 0.0,
                },
                SkillPhaseSpec {
                    phase: SkillPhaseKind::ProjectileOrBeam,
                    duration_s: 1.4,
                    cancellable: false,
                    animation_clip: Some("Anim_BeamRelease".into()),
                    vfx_asset_id: Some("vfx.celestial_wave".into()),
                    audio_event: Some("sfx.beam".into()),
                    hitbox_radius_m: Some(1.2),
                    damage_multiplier: 1.0,
                },
                SkillPhaseSpec {
                    phase: SkillPhaseKind::Recovery,
                    duration_s: 0.4,
                    cancellable: true,
                    animation_clip: None,
                    vfx_asset_id: None,
                    audio_event: None,
                    hitbox_radius_m: None,
                    damage_multiplier: 0.0,
                },
            ],
        },
        SkillAsset {
            schema_version: 1,
            skill_id: "skill.crescent_projectile".into(),
            display_name: "Crescent Projectile".into(),
            category: "Offense".into(),
            tags: vec!["slash".into(), "projectile".into()],
            resource_cost: 20.0,
            cooldown_s: 3.5,
            charges: 2,
            base_damage: 95.0,
            phases: vec![
                SkillPhaseSpec {
                    phase: SkillPhaseKind::Activation,
                    duration_s: 0.2,
                    cancellable: true,
                    animation_clip: Some("Anim_Slash".into()),
                    vfx_asset_id: Some("vfx.eclipse_crescent".into()),
                    audio_event: Some("sfx.slash".into()),
                    hitbox_radius_m: Some(2.5),
                    damage_multiplier: 1.0,
                },
                SkillPhaseSpec {
                    phase: SkillPhaseKind::Impact,
                    duration_s: 0.3,
                    cancellable: false,
                    animation_clip: None,
                    vfx_asset_id: Some("vfx.fractured_nova".into()),
                    audio_event: Some("sfx.impact".into()),
                    hitbox_radius_m: Some(3.0),
                    damage_multiplier: 0.5,
                },
            ],
        },
        SkillAsset {
            schema_version: 1,
            skill_id: "skill.energy_transformation".into(),
            display_name: "Energy Transformation".into(),
            category: "Buff".into(),
            tags: vec!["aura".into(), "transformation".into()],
            resource_cost: 60.0,
            cooldown_s: 25.0,
            charges: 1,
            base_damage: 0.0,
            phases: vec![SkillPhaseSpec {
                phase: SkillPhaseKind::Activation,
                duration_s: 1.2,
                cancellable: false,
                animation_clip: Some("Anim_PowerUp".into()),
                vfx_asset_id: Some("vfx.solar_ascension".into()),
                audio_event: Some("sfx.ascend".into()),
                hitbox_radius_m: Some(4.0),
                damage_multiplier: 0.25,
            }],
        },
    ]
}

/// Builds the complete demo Content Pack (§59) ready for export/import/validation without Rust recompilation.
pub fn build_demo_content_pack() -> ContentPackArchive {
    ContentPackArchive {
        manifest: ContentPackManifest {
            schema_version: 1,
            pack_id: "pack.reddragon.anime_combat_fx".into(),
            version: "1.0.0".into(),
            author: "RedDragonEngine Core".into(),
            license: "MIT".into(),
            min_engine_version: "0.1.0".into(),
            dependencies: vec![],
            declarative_only: true,
        },
        vfx_assets: build_mandato_15b_showcase_assets(),
        skill_assets: build_mandato_15b_showcase_skills(),
    }
}
