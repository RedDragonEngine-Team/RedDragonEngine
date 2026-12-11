//! AI-Assisted VFX Generation, Variation, and GPU Budget Optimization (`§18`).
//!
//! Converts natural-language prompts (Italian and English, e.g. *"fuoco blu alto 2 metri con scintille e vento"*,
//! *"aura energetica dorata con scariche elettriche"*, *"esplosione anime con onda d'urto, fumo e detriti"*)
//! into deterministic, schema-validated, editable `NiagaraSystemAsset`s + 9-stage `VfxGraph`s +
//! `VfxVersionedEnvelope`s, and provides an automated visual-density-preserving GPU cost optimizer.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::niagara::assets::{
    EmitterBlendMode, EmitterRenderTopology, NiagaraEmitterAsset, NiagaraEmitterRole,
    NiagaraModuleScript, NiagaraSystemAsset,
};
use crate::niagara::graph::{VfxEdge, VfxGraph, VfxNode, VfxNodeKind, VfxPortType};
use crate::niagara::interop::{ExternalVfxFormat, VfxAssetProvenance, VfxVersionedEnvelope};
use crate::niagara::preset_catalog::{
    build_complete_vfx_preset_catalog, SimpleModeControls, VfxPresetCategory,
};
use crate::niagara::soa_sim::EmissionShape;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GeneratedVfxBundle {
    pub prompt: String,
    pub detected_archetype: String,
    pub category: VfxPresetCategory,
    pub system: NiagaraSystemAsset,
    pub graph: VfxGraph,
    pub envelope: VfxVersionedEnvelope<NiagaraSystemAsset>,
    pub simple_controls: SimpleModeControls,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VfxOptimizationReport {
    pub system_name: String,
    pub particles_before: usize,
    pub particles_after: usize,
    pub dynamic_lights_before: usize,
    pub dynamic_lights_after: usize,
    pub cull_distance_before: f32,
    pub cull_distance_after: f32,
    pub actions_applied: Vec<String>,
}

fn parse_metric_number_after(lower: &str, keywords: &[&str]) -> Option<f32> {
    let tokens: Vec<&str> = lower
        .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .filter(|s| !s.is_empty())
        .collect();
    for (idx, tok) in tokens.iter().enumerate() {
        if keywords.iter().any(|k| tok.contains(k)) {
            for offset in [1isize, -1, 2, -2] {
                let target = idx as isize + offset;
                if target >= 0 && (target as usize) < tokens.len() {
                    let cleaned: String = tokens[target as usize]
                        .chars()
                        .filter(|c| c.is_ascii_digit() || *c == '.')
                        .collect();
                    if let Ok(v) = cleaned.parse::<f32>() {
                        if v > 0.0 && v.is_finite() {
                            return Some(v);
                        }
                    }
                }
            }
        }
    }
    None
}

fn parse_prompt_color(lower: &str) -> Option<([f32; 4], f32)> {
    if lower.contains("blu")
        || lower.contains("blue")
        || lower.contains("azzurr")
        || lower.contains("ciano")
        || lower.contains("cyan")
    {
        Some(([0.22, 0.72, 1.0, 0.95], 8800.0))
    } else if lower.contains("dorat")
        || lower.contains("oro")
        || lower.contains("gold")
        || lower.contains("giall")
        || lower.contains("yellow")
    {
        Some(([1.0, 0.84, 0.22, 0.95], 4500.0))
    } else if lower.contains("viola")
        || lower.contains("purple")
        || lower.contains("violet")
        || lower.contains("maledett")
        || lower.contains("cursed")
    {
        Some(([0.68, 0.18, 1.0, 0.95], 6800.0))
    } else if lower.contains("verd")
        || lower.contains("green")
        || lower.contains("smeraldo")
        || lower.contains("acid")
    {
        Some(([0.22, 1.0, 0.42, 0.95], 5400.0))
    } else if lower.contains("ross")
        || lower.contains("red")
        || lower.contains("cremisi")
        || lower.contains("crimson")
    {
        Some(([1.0, 0.18, 0.14, 0.95], 2600.0))
    } else if lower.contains("bianc")
        || lower.contains("white")
        || lower.contains("argento")
        || lower.contains("silver")
    {
        Some(([0.95, 0.97, 1.0, 0.95], 6500.0))
    } else if lower.contains("aranc") || lower.contains("orange") {
        Some(([1.0, 0.52, 0.12, 0.95], 2900.0))
    } else {
        None
    }
}

/// Generates an editable, validated `NiagaraSystemAsset` + 9-stage `VfxGraph` from natural language (`§18`).
pub fn generate_vfx_from_prompt(prompt: &str) -> GeneratedVfxBundle {
    let lower = prompt.trim().to_lowercase();
    let (_catalog, all_systems) = build_complete_vfx_preset_catalog();

    // 1. Select best base archetype from the 115+ production library
    let (base_id, archetype, category) = if lower.contains("esplosion")
        || lower.contains("explosion")
        || lower.contains("onda d'urto")
        || lower.contains("shockwave")
    {
        if lower.contains("anime") || lower.contains("energi") {
            (
                "NS_Anime_EnergyExplosion",
                "AnimeExplosion",
                VfxPresetCategory::AnimeEnergy,
            )
        } else {
            (
                "NS_Hit_Explosion",
                "PhysicalExplosion",
                VfxPresetCategory::ImpactsDestruction,
            )
        }
    } else if lower.contains("sfera")
        || lower.contains("sphere")
        || lower.contains("caricament")
        || lower.contains("charge")
    {
        (
            "NS_Anime_EnergyCharge",
            "EnergyChargeSphere",
            VfxPresetCategory::AnimeEnergy,
        )
    } else if lower.contains("aura")
        || lower.contains("trasformazion")
        || lower.contains("ki")
        || lower.contains("chakra")
    {
        (
            "NS_Anime_Aura",
            "CombatAura",
            VfxPresetCategory::AnimeEnergy,
        )
    } else if lower.contains("scia")
        || lower.contains("trail")
        || lower.contains("spada")
        || lower.contains("sword")
        || lower.contains("fendente")
        || lower.contains("slash")
    {
        (
            "NS_Anime_SwordTrail",
            "WeaponSlashTrail",
            VfxPresetCategory::AnimeEnergy,
        )
    } else if lower.contains("raggio")
        || lower.contains("beam")
        || lower.contains("kame")
        || lower.contains("laser")
    {
        (
            "NS_Anime_EnergyBeam",
            "ConcentratedEnergyBeam",
            VfxPresetCategory::AnimeEnergy,
        )
    } else if lower.contains("cerchio magico")
        || lower.contains("magic circle")
        || lower.contains("sigil")
        || lower.contains("runa")
    {
        (
            "NS_Anime_MagicCircle",
            "SdfMagicCircle",
            VfxPresetCategory::AnimeEnergy,
        )
    } else if lower.contains("fulmin")
        || lower.contains("lightning")
        || lower.contains("elettric")
        || lower.contains("scaric")
    {
        (
            "NS_Elec_LightningStrike",
            "HighVoltageLightning",
            VfxPresetCategory::Electricity,
        )
    } else if lower.contains("acqua")
        || lower.contains("water")
        || lower.contains("pioggia")
        || lower.contains("rain")
        || lower.contains("splash")
    {
        (
            "NS_Water_Splash",
            "FluidSplash",
            VfxPresetCategory::WaterLiquids,
        )
    } else if lower.contains("fumo") && !lower.contains("fuoco") && !lower.contains("esplosion") {
        (
            "NS_Smoke_Dense",
            "VolumetricSmoke",
            VfxPresetCategory::SmokeAtmosphere,
        )
    } else {
        (
            "NS_Fire_Campfire",
            "RealisticCombustionFire",
            VfxPresetCategory::FireCombustion,
        )
    };

    let mut sys = all_systems
        .into_iter()
        .find(|s| s.name == base_id)
        .unwrap_or_else(|| {
            NiagaraSystemAsset::default_library()
                .into_iter()
                .next()
                .unwrap()
        });

    let slug: String = lower
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect::<String>()
        .split('_')
        .filter(|s| !s.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join("_");
    sys.name = format!(
        "NS_AI_{}",
        if slug.is_empty() {
            "CustomEffect"
        } else {
            &slug
        }
    );

    // 2. Semantic modifiers from prompt (height/radius/duration/color/sparks/smoke/wind/lightning/debris)
    let mut controls = SimpleModeControls::default();
    if let Some(meters) = parse_metric_number_after(
        &lower,
        &[
            "metr", "meter", "alto", "tall", "height", "raggio", "radius",
        ],
    ) {
        controls.size = (meters / 1.5).clamp(0.25, 6.0);
    }
    if let Some(secs) = parse_metric_number_after(&lower, &["second", "sec", "durata", "duration"])
    {
        controls.duration_s = secs.clamp(0.15, 30.0);
        sys.looping = lower.contains("continu") || lower.contains("loop");
    }
    if let Some((rgba, kelvin)) = parse_prompt_color(&lower) {
        controls.color = rgba;
        controls.temperature_kelvin = kelvin;
        sys.default_params.color = rgba;
        for em in &mut sys.emitters {
            if em.blend_mode == EmitterBlendMode::Additive {
                em.start_color = rgba;
                em.temperature_kelvin = kelvin;
            }
        }
    }
    if lower.contains("vento") || lower.contains("wind") {
        controls.wind_direction = Vec3::new(2.8, 0.25, 0.8);
        controls.turbulence = 1.65;
    }
    if lower.contains("scintill") || lower.contains("spark") {
        controls.spark_amount = 1.8;
        let has_sparks = sys
            .emitters
            .iter()
            .any(|e| e.topology == EmitterRenderTopology::VelocityStreak);
        if !has_sparks {
            sys.emitters.push(NiagaraEmitterAsset {
                name: "NE_AI_Sparks".into(),
                role: NiagaraEmitterRole::SparksDebris,
                topology: EmitterRenderTopology::VelocityStreak,
                blend_mode: EmitterBlendMode::Additive,
                enabled: true,
                max_particles: 256,
                spawn_rate: if sys.looping { 28.0 } else { 0.0 },
                burst_count: if sys.looping { 0 } else { 36 },
                lifetime: 0.95,
                start_size: 0.045,
                end_size: 0.01,
                start_color: [1.0, 0.85, 0.35, 1.0],
                end_color: [1.0, 0.25, 0.05, 0.0],
                initial_velocity: Vec3::new(0.0, 3.2, 0.0),
                velocity_spread: Vec3::new(2.2, 1.8, 2.2),
                gravity: Vec3::new(0.0, -7.5, 0.0),
                drag: 0.9,
                dynamic_light_intensity: 0.0,
                temperature_kelvin: controls.temperature_kelvin,
                modules: vec![NiagaraModuleScript::GroundCollisionBounce {
                    floor_y: 0.02,
                    restitution: 0.45,
                    export_to_bp: false,
                }],
                data_interfaces: Vec::new(),
            });
        }
    }
    if lower.contains("scaric") || lower.contains("elettric") || lower.contains("lightning") {
        let has_beam = sys
            .emitters
            .iter()
            .any(|e| e.topology == EmitterRenderTopology::ElectricBeam);
        if !has_beam {
            sys.emitters.push(NiagaraEmitterAsset {
                name: "NE_AI_ElectricArcs".into(),
                role: NiagaraEmitterRole::CoreBurst,
                topology: EmitterRenderTopology::ElectricBeam,
                blend_mode: EmitterBlendMode::Additive,
                enabled: true,
                max_particles: 96,
                spawn_rate: if sys.looping { 18.0 } else { 0.0 },
                burst_count: if sys.looping { 4 } else { 14 },
                lifetime: 0.22,
                start_size: 0.09,
                end_size: 0.02,
                start_color: [0.55, 0.88, 1.0, 1.0],
                end_color: [0.20, 0.45, 1.0, 0.0],
                initial_velocity: Vec3::new(0.0, 1.2, 0.0),
                velocity_spread: Vec3::new(1.4, 0.9, 1.4),
                gravity: Vec3::ZERO,
                drag: 1.5,
                dynamic_light_intensity: 1.4,
                temperature_kelvin: 9500.0,
                modules: Vec::new(),
                data_interfaces: Vec::new(),
            });
        }
    }
    if lower.contains("detrit") || lower.contains("debris") || lower.contains("rocce") {
        let has_debris = sys
            .emitters
            .iter()
            .any(|e| e.topology == EmitterRenderTopology::MeshOctahedron);
        if !has_debris {
            sys.emitters.push(NiagaraEmitterAsset {
                name: "NE_AI_MeshDebris".into(),
                role: NiagaraEmitterRole::SparksDebris,
                topology: EmitterRenderTopology::MeshOctahedron,
                blend_mode: EmitterBlendMode::Alpha,
                enabled: true,
                max_particles: 96,
                spawn_rate: 0.0,
                burst_count: 22,
                lifetime: 1.6,
                start_size: 0.14,
                end_size: 0.12,
                start_color: [0.36, 0.34, 0.32, 1.0],
                end_color: [0.25, 0.24, 0.22, 0.0],
                initial_velocity: Vec3::new(0.0, 4.8, 0.0),
                velocity_spread: Vec3::new(4.5, 2.5, 4.5),
                gravity: Vec3::new(0.0, -12.0, 0.0),
                drag: 0.4,
                dynamic_light_intensity: 0.0,
                temperature_kelvin: 0.0,
                modules: vec![NiagaraModuleScript::GroundCollisionBounce {
                    floor_y: 0.03,
                    restitution: 0.38,
                    export_to_bp: true,
                }],
                data_interfaces: Vec::new(),
            });
        }
    }

    controls.apply_to_system(&mut sys);

    // 3. Build matching Visual Effect Graph so the user can inspect/edit every node in Advanced Mode!
    let graph = VfxGraph {
        name: format!("{}_Graph", sys.name),
        nodes: vec![
            VfxNode::new(
                1,
                "ExposedIntensity",
                VfxNodeKind::ExposedParameter {
                    name: "User.Intensity".into(),
                    default_float: sys.default_params.intensity,
                },
                VfxPortType::Float,
            ),
            VfxNode::new(
                2,
                "SpawnShape",
                VfxNodeKind::SpawnShape(EmissionShape::Sphere {
                    radius: sys.default_params.radius.max(0.25),
                    surface_only: false,
                }),
                VfxPortType::Vec3,
            ),
            VfxNode::new(
                3,
                "ThermalBuoyancy",
                VfxNodeKind::ThermalBuoyancy {
                    ambient_kelvin: 295.0,
                    buoyancy_coeff: if category == VfxPresetCategory::FireCombustion {
                        2.4
                    } else {
                        0.4
                    },
                    cooling_rate: 320.0,
                },
                VfxPortType::Vec3,
            ),
            VfxNode::new(
                4,
                "CurlTurbulence",
                VfxNodeKind::ProceduralNoise {
                    frequency: 1.6,
                    strength: 2.2 * controls.turbulence,
                    octaves: 3,
                    curl: true,
                },
                VfxPortType::Vec3,
            ),
            VfxNode::new(
                5,
                "WindForce",
                VfxNodeKind::WindForce {
                    velocity: controls.wind_direction.to_array(),
                    drag: 0.85,
                },
                VfxPortType::Vec3,
            ),
            VfxNode::new(
                6,
                "FloorCollision",
                VfxNodeKind::PlaneBounce {
                    plane_y: 0.0,
                    restitution: 0.42,
                },
                VfxPortType::Vec3,
            ),
            VfxNode::new(
                7,
                "SimulationOutput",
                VfxNodeKind::OutputUpdate,
                VfxPortType::Vec3,
            ),
        ],
        edges: vec![
            VfxEdge {
                from_node: 2,
                to_node: 3,
                port_type: VfxPortType::Vec3,
            },
            VfxEdge {
                from_node: 3,
                to_node: 4,
                port_type: VfxPortType::Vec3,
            },
            VfxEdge {
                from_node: 4,
                to_node: 5,
                port_type: VfxPortType::Vec3,
            },
            VfxEdge {
                from_node: 5,
                to_node: 6,
                port_type: VfxPortType::Vec3,
            },
            VfxEdge {
                from_node: 6,
                to_node: 7,
                port_type: VfxPortType::Vec3,
            },
        ],
    };

    let provenance = VfxAssetProvenance {
        asset_id: sys.name.clone(),
        source_tool: "RedDragon AI VFX Authoring v2".into(),
        source_path: format!("ai_prompt://{}", sys.name),
        format: ExternalVfxFormat::NativeVfxJson,
        license: "Proprietary Project Asset".into(),
        author: prompt.to_string(),
        content_hash_fnv64: graph.content_hash(),
    };
    let mut envelope = VfxVersionedEnvelope::wrap("NiagaraSystemAsset", &sys.name, sys.clone());
    envelope.provenance = Some(provenance);

    let summary = format!(
        "Generated '{}' (archetype: {}, category: {}, {} emitters, looping={})",
        sys.name,
        archetype,
        category.label(),
        sys.emitters.len(),
        sys.looping
    );

    GeneratedVfxBundle {
        prompt: prompt.to_string(),
        detected_archetype: archetype.into(),
        category,
        system: sys,
        graph,
        envelope,
        simple_controls: controls,
        summary,
    }
}

/// Optimizes a `NiagaraSystemAsset` for GPU/CPU budget while preserving perceived optical density (`§18`, `§22`).
pub fn optimize_vfx_gpu_cost(
    sys: &mut NiagaraSystemAsset,
    target_reduction_01: f32,
) -> VfxOptimizationReport {
    let reduction = target_reduction_01.clamp(0.10, 0.85);
    let keep_ratio = 1.0 - reduction;
    let size_compensation = (1.0 / keep_ratio).sqrt().min(1.55);

    let est_count = |s: &NiagaraSystemAsset| -> usize {
        s.emitters
            .iter()
            .map(|e| (e.burst_count as usize).max((e.spawn_rate * e.lifetime) as usize))
            .sum()
    };

    let particles_before = est_count(sys);
    let lights_before = sys
        .emitters
        .iter()
        .filter(|e| e.dynamic_light_intensity > 0.05)
        .count();
    let cull_before = sys.effect_type.max_cull_distance;
    let mut actions = Vec::new();

    let mut kept_primary_light = false;
    for em in &mut sys.emitters {
        if em.spawn_rate > 4.0 {
            em.spawn_rate = (em.spawn_rate * keep_ratio).max(2.0);
        }
        if em.burst_count > 4 {
            em.burst_count = ((em.burst_count as f32 * keep_ratio).round() as u32).max(3);
        }
        em.start_size *= size_compensation;
        em.end_size *= size_compensation * 0.96;

        if em.dynamic_light_intensity > 0.05 {
            if !kept_primary_light {
                kept_primary_light = true;
            } else {
                em.dynamic_light_intensity = 0.0;
                actions.push(format!(
                    "Consolidated redundant dynamic point light on secondary emitter '{}'",
                    em.name
                ));
            }
        }
    }

    if sys.effect_type.max_cull_distance > 55.0 {
        sys.effect_type.max_cull_distance = (sys.effect_type.max_cull_distance * 0.78).max(40.0);
        sys.effect_type.max_active_instances = sys.effect_type.max_active_instances.min(12);
        actions.push(format!(
            "Tightened max_cull_distance {:.1}m -> {:.1}m",
            cull_before, sys.effect_type.max_cull_distance
        ));
    }

    actions.insert(
        0,
        format!(
            "Reduced spawn/burst rate by {:.0}% with {:.2}x sqrt optical-area compensation",
            reduction * 100.0,
            size_compensation
        ),
    );

    let particles_after = est_count(sys);
    let lights_after = sys
        .emitters
        .iter()
        .filter(|e| e.dynamic_light_intensity > 0.05)
        .count();

    VfxOptimizationReport {
        system_name: sys.name.clone(),
        particles_before,
        particles_after,
        dynamic_lights_before: lights_before,
        dynamic_lights_after: lights_after,
        cull_distance_before: cull_before,
        cull_distance_after: sys.effect_type.max_cull_distance,
        actions_applied: actions,
    }
}
