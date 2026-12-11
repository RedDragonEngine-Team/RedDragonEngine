//! SI Physical Units, Physical Material Catalog (20+ materials), Pairwise Material Interaction Matrix,
//! and Exact Geometric Volume / Mass / Compound Center-of-Mass Computation (`engine_physics::materials`).

use crate::ColliderShapeDesc;
use engine_core::mesh::MeshData;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// Standard SI physical constants shared across the entire engine (zero duplicated magic numbers).
pub const STANDARD_GRAVITY_M_S2: f32 = 9.80665;
pub const WATER_DENSITY_KG_M3: f32 = 1000.0;
pub const AIR_DENSITY_KG_M3: f32 = 1.225;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MaterialKind {
    Steel,
    Iron,
    Aluminum,
    Concrete,
    ReinforcedConcrete,
    Brick,
    Stone,
    Marble,
    Tuff,
    WoodLight,
    WoodHard,
    Glass,
    TemperedGlass,
    Ceramic,
    Plastic,
    Rubber,
    Fabric,
    Dirt,
    Sand,
    Gravel,
    Asphalt,
    AsphaltWet,
    Grass,
    Mud,
    Snow,
    Ice,
    Water,
    StructuralSteel,
    HighStrengthSteel,
    LaminatedGlass,
    CarbonFiber,
    Fiberglass,
    Polycarbonate,
    Leather,
    FoamPadding,
    TireRubber,
    Copper,
    SoftPlastic,
    Paper,
    Cardboard,
    Flesh,
}

impl MaterialKind {
    pub const ALL: [Self; 41] = [
        Self::Steel,
        Self::Iron,
        Self::Aluminum,
        Self::Concrete,
        Self::ReinforcedConcrete,
        Self::Brick,
        Self::Stone,
        Self::Marble,
        Self::Tuff,
        Self::WoodLight,
        Self::WoodHard,
        Self::Glass,
        Self::TemperedGlass,
        Self::Ceramic,
        Self::Plastic,
        Self::Rubber,
        Self::Fabric,
        Self::Dirt,
        Self::Sand,
        Self::Gravel,
        Self::Asphalt,
        Self::AsphaltWet,
        Self::Grass,
        Self::Mud,
        Self::Snow,
        Self::Ice,
        Self::Water,
        Self::StructuralSteel,
        Self::HighStrengthSteel,
        Self::LaminatedGlass,
        Self::CarbonFiber,
        Self::Fiberglass,
        Self::Polycarbonate,
        Self::Leather,
        Self::FoamPadding,
        Self::TireRubber,
        Self::Copper,
        Self::SoftPlastic,
        Self::Paper,
        Self::Cardboard,
        Self::Flesh,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImpactEffectProfile {
    MetalSparks,
    StoneDust,
    WoodSplinters,
    GlassShatter,
    SoftThud,
    WaterSplash,
    MudSpray,
    SnowPuff,
}

/// Complete SI physical material definition distinguishing solver properties from destruction/audio/VFX properties.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicalMaterial {
    pub kind: MaterialKind,
    pub name: String,
    // --- Solver properties ---
    pub density_kg_m3: f32,
    pub static_friction: f32,
    pub dynamic_friction: f32,
    pub restitution: f32,
    pub rolling_resistance: f32,
    pub damping: f32,
    // --- Structural / Damage / Destruction properties ---
    pub yield_strength_mpa: f32,
    pub fracture_energy_j: f32,
    pub brittleness: f32, // 0.0 = ductile (steel), 1.0 = brittle (glass)
    pub energy_absorption: f32,
    // --- Audio / VFX / Surface properties ---
    pub effect_profile: ImpactEffectProfile,
}

impl PhysicalMaterial {
    /// Resolve editor-authored visual/physical material data into the SI impact profile.
    /// Core values remain authoritative where the editor exposes them; SI preset
    /// properties provide structural values until a material overrides them.
    pub fn from_core_material(material: &engine_core::material::Material) -> Self {
        let kind = MaterialKind::from_core_material(material).unwrap_or(MaterialKind::Plastic);
        let mut profile = Self::preset(kind);
        profile.name = material.name.clone();
        if material.physical.density_kg_m3.is_finite() && material.physical.density_kg_m3 > 0.0 {
            profile.density_kg_m3 = material.physical.density_kg_m3;
        }
        if material.physical.friction.is_finite() {
            let friction = material.effective_friction().clamp(0.0, 2.0);
            profile.static_friction = friction;
            profile.dynamic_friction = friction;
        }
        if material.physical.restitution.is_finite() {
            profile.restitution = material.physical.restitution.clamp(0.0, 1.0);
        }
        let structural = &material.structural;
        if structural.yield_strength_mpa.is_finite() {
            profile.yield_strength_mpa = structural.yield_strength_mpa.max(0.0);
        }
        if structural.fracture_energy_j.is_finite() {
            profile.fracture_energy_j = structural.fracture_energy_j.max(0.0);
        }
        if structural.brittleness.is_finite() {
            profile.brittleness = structural.brittleness.clamp(0.0, 1.0);
        }
        if structural.energy_absorption.is_finite() {
            profile.energy_absorption = structural.energy_absorption.clamp(0.0, 1.0);
        }
        profile
    }

    pub fn preset(kind: MaterialKind) -> Self {
        let mk = |name: &str, d, sf, df, r, rr, damp, ys, fe, brit, ea, fx| Self {
            kind,
            name: name.into(),
            density_kg_m3: d,
            static_friction: sf,
            dynamic_friction: df,
            restitution: r,
            rolling_resistance: rr,
            damping: damp,
            yield_strength_mpa: ys,
            fracture_energy_j: fe,
            brittleness: brit,
            energy_absorption: ea,
            effect_profile: fx,
        };
        use ImpactEffectProfile::*;
        match kind {
            MaterialKind::Steel => mk(
                "Steel",
                7850.0,
                0.74,
                0.57,
                0.35,
                0.005,
                0.02,
                250.0,
                4500.0,
                0.10,
                0.25,
                MetalSparks,
            ),
            MaterialKind::Iron => mk(
                "Iron",
                7870.0,
                0.72,
                0.55,
                0.30,
                0.006,
                0.03,
                210.0,
                3200.0,
                0.25,
                0.30,
                MetalSparks,
            ),
            MaterialKind::Aluminum => mk(
                "Aluminum",
                2700.0,
                0.61,
                0.47,
                0.38,
                0.006,
                0.03,
                95.0,
                1800.0,
                0.15,
                0.35,
                MetalSparks,
            ),
            MaterialKind::Concrete => mk(
                "Concrete", 2400.0, 0.85, 0.70, 0.15, 0.015, 0.05, 30.0, 900.0, 0.82, 0.55,
                StoneDust,
            ),
            MaterialKind::ReinforcedConcrete => mk(
                "Reinforced Concrete",
                2500.0,
                0.85,
                0.70,
                0.15,
                0.015,
                0.05,
                55.0,
                2600.0,
                0.55,
                0.50,
                StoneDust,
            ),
            MaterialKind::Brick => mk(
                "Brick", 1920.0, 0.80, 0.65, 0.12, 0.020, 0.06, 18.0, 420.0, 0.85, 0.60, StoneDust,
            ),
            MaterialKind::Stone => mk(
                "Stone", 2650.0, 0.82, 0.68, 0.18, 0.018, 0.05, 45.0, 1400.0, 0.78, 0.50, StoneDust,
            ),
            MaterialKind::Marble => mk(
                "Marble", 2710.0, 0.65, 0.50, 0.25, 0.010, 0.04, 40.0, 1100.0, 0.80, 0.45,
                StoneDust,
            ),
            MaterialKind::Tuff => mk(
                "Tuff", 1600.0, 0.78, 0.64, 0.10, 0.025, 0.08, 10.0, 260.0, 0.88, 0.68, StoneDust,
            ),
            MaterialKind::WoodLight => mk(
                "Light Wood",
                450.0,
                0.55,
                0.42,
                0.22,
                0.020,
                0.08,
                25.0,
                160.0,
                0.45,
                0.58,
                WoodSplinters,
            ),
            MaterialKind::WoodHard => mk(
                "Hard Wood",
                780.0,
                0.62,
                0.48,
                0.25,
                0.015,
                0.06,
                50.0,
                420.0,
                0.40,
                0.50,
                WoodSplinters,
            ),
            MaterialKind::Glass => mk(
                "Glass",
                2500.0,
                0.40,
                0.25,
                0.45,
                0.005,
                0.02,
                33.0,
                35.0,
                0.98,
                0.15,
                GlassShatter,
            ),
            MaterialKind::TemperedGlass => mk(
                "Tempered Glass",
                2500.0,
                0.40,
                0.25,
                0.50,
                0.005,
                0.02,
                120.0,
                140.0,
                0.95,
                0.18,
                GlassShatter,
            ),
            MaterialKind::Ceramic => mk(
                "Ceramic",
                2300.0,
                0.50,
                0.38,
                0.32,
                0.008,
                0.03,
                28.0,
                55.0,
                0.95,
                0.25,
                GlassShatter,
            ),
            MaterialKind::Plastic => mk(
                "Plastic", 1150.0, 0.42, 0.32, 0.40, 0.012, 0.06, 40.0, 220.0, 0.30, 0.45, SoftThud,
            ),
            MaterialKind::Rubber => mk(
                "Rubber", 1200.0, 1.05, 0.88, 0.78, 0.018, 0.12, 15.0, 600.0, 0.05, 0.35, SoftThud,
            ),
            MaterialKind::Fabric => mk(
                "Fabric", 320.0, 0.68, 0.55, 0.05, 0.080, 0.28, 8.0, 90.0, 0.10, 0.85, SoftThud,
            ),
            MaterialKind::Dirt => mk(
                "Dirt", 1500.0, 0.72, 0.58, 0.06, 0.065, 0.18, 4.0, 120.0, 0.60, 0.82, StoneDust,
            ),
            MaterialKind::Sand => mk(
                "Sand", 1600.0, 0.62, 0.48, 0.03, 0.120, 0.26, 2.0, 80.0, 0.70, 0.92, StoneDust,
            ),
            MaterialKind::Gravel => mk(
                "Gravel", 1750.0, 0.68, 0.54, 0.08, 0.090, 0.20, 5.0, 140.0, 0.75, 0.84, StoneDust,
            ),
            MaterialKind::Asphalt => mk(
                "Asphalt", 2350.0, 0.92, 0.78, 0.14, 0.012, 0.05, 25.0, 750.0, 0.72, 0.58,
                StoneDust,
            ),
            MaterialKind::AsphaltWet => mk(
                "Wet Asphalt",
                2350.0,
                0.58,
                0.44,
                0.10,
                0.016,
                0.07,
                25.0,
                750.0,
                0.72,
                0.62,
                WaterSplash,
            ),
            MaterialKind::Grass => mk(
                "Grass", 900.0, 0.56, 0.42, 0.08, 0.055, 0.16, 3.0, 80.0, 0.20, 0.80, SoftThud,
            ),
            MaterialKind::Mud => mk(
                "Mud", 1730.0, 0.36, 0.24, 0.02, 0.180, 0.35, 1.5, 50.0, 0.10, 0.95, MudSpray,
            ),
            MaterialKind::Snow => mk(
                "Snow", 400.0, 0.30, 0.20, 0.04, 0.140, 0.30, 1.0, 40.0, 0.35, 0.92, SnowPuff,
            ),
            MaterialKind::Ice => mk(
                "Ice",
                917.0,
                0.09,
                0.04,
                0.22,
                0.004,
                0.01,
                6.0,
                95.0,
                0.90,
                0.30,
                GlassShatter,
            ),
            MaterialKind::Water => mk(
                "Water",
                WATER_DENSITY_KG_M3,
                0.02,
                0.01,
                0.0,
                0.0,
                0.40,
                0.0,
                0.0,
                0.0,
                0.98,
                WaterSplash,
            ),
            MaterialKind::StructuralSteel => mk(
                "Structural Steel",
                7850.0,
                0.74,
                0.57,
                0.32,
                0.005,
                0.02,
                355.0,
                6200.0,
                0.08,
                0.28,
                MetalSparks,
            ),
            MaterialKind::HighStrengthSteel => mk(
                "High-Strength Steel",
                7860.0,
                0.75,
                0.58,
                0.34,
                0.005,
                0.02,
                690.0,
                8800.0,
                0.12,
                0.24,
                MetalSparks,
            ),
            MaterialKind::LaminatedGlass => mk(
                "Laminated Safety Glass",
                2520.0,
                0.42,
                0.28,
                0.30,
                0.006,
                0.08,
                95.0,
                380.0,
                0.72,
                0.48,
                GlassShatter,
            ),
            MaterialKind::CarbonFiber => mk(
                "Carbon Fiber Composite",
                1600.0,
                0.55,
                0.42,
                0.35,
                0.007,
                0.04,
                600.0,
                3400.0,
                0.65,
                0.38,
                WoodSplinters,
            ),
            MaterialKind::Fiberglass => mk(
                "Fiberglass Composite",
                1850.0,
                0.52,
                0.40,
                0.32,
                0.009,
                0.05,
                310.0,
                2100.0,
                0.58,
                0.42,
                WoodSplinters,
            ),
            MaterialKind::Polycarbonate => mk(
                "Polycarbonate",
                1200.0,
                0.45,
                0.35,
                0.44,
                0.010,
                0.06,
                65.0,
                950.0,
                0.18,
                0.52,
                SoftThud,
            ),
            MaterialKind::Leather => mk(
                "Leather Upholstery",
                860.0,
                0.65,
                0.52,
                0.08,
                0.050,
                0.22,
                18.0,
                240.0,
                0.08,
                0.80,
                SoftThud,
            ),
            MaterialKind::FoamPadding => mk(
                "Polyurethane Foam",
                85.0,
                0.70,
                0.58,
                0.12,
                0.120,
                0.45,
                0.8,
                110.0,
                0.04,
                0.94,
                SoftThud,
            ),
            MaterialKind::TireRubber => mk(
                "Automotive Tire Rubber",
                1180.0,
                1.15,
                0.96,
                0.62,
                0.011,
                0.14,
                22.0,
                850.0,
                0.04,
                0.42,
                SoftThud,
            ),
            MaterialKind::Copper => mk(
                "Copper",
                8960.0,
                0.62,
                0.47,
                0.28,
                0.006,
                0.04,
                70.0,
                1300.0,
                0.12,
                0.32,
                MetalSparks,
            ),
            MaterialKind::SoftPlastic => mk(
                "Soft Plastic",
                950.0,
                0.48,
                0.36,
                0.48,
                0.018,
                0.12,
                12.0,
                180.0,
                0.12,
                0.68,
                SoftThud,
            ),
            MaterialKind::Paper => mk(
                "Paper", 800.0, 0.55, 0.42, 0.05, 0.080, 0.24, 4.0, 18.0, 0.35, 0.88, SoftThud,
            ),
            MaterialKind::Cardboard => mk(
                "Cardboard",
                650.0,
                0.58,
                0.44,
                0.08,
                0.060,
                0.20,
                7.0,
                45.0,
                0.40,
                0.82,
                WoodSplinters,
            ),
            MaterialKind::Flesh => mk(
                "Flesh", 1050.0, 0.65, 0.52, 0.10, 0.050, 0.22, 18.0, 250.0, 0.10, 0.80, SoftThud,
            ),
        }
    }
}

impl MaterialKind {
    /// Resolves the core surface tag plus live wetness to the closest SI profile.
    pub fn from_core_material(material: &engine_core::material::Material) -> Option<Self> {
        let kind = Self::from_surface_type(material.physical.surface_type)?;
        Some(match (kind, material.physical.wetness.clamp(0.0, 1.0)) {
            (Self::Asphalt, wetness) if wetness >= 0.15 => Self::AsphaltWet,
            (Self::Dirt, wetness) if wetness >= 0.45 => Self::Mud,
            _ => kind,
        })
    }

    /// Maps editor/runtime core surface presets to the closest SI physics profile.
    /// Visual and gameplay-specific variants stay in engine_core; this mapping
    /// keeps density and impact analysis on one shared physical vocabulary.
    pub fn from_surface_type(surface: engine_core::material::PhysicalSurfaceType) -> Option<Self> {
        use engine_core::material::PhysicalSurfaceType as Surface;
        Some(match surface {
            Surface::Metal => Self::Steel,
            Surface::Iron => Self::Iron,
            Surface::Copper => Self::Copper,
            Surface::Wood => Self::WoodHard,
            Surface::Plastic => Self::Plastic,
            Surface::SoftPlastic => Self::SoftPlastic,
            Surface::Paper => Self::Paper,
            Surface::Cardboard => Self::Cardboard,
            Surface::Aluminum => Self::Aluminum,
            Surface::Concrete => Self::Concrete,
            Surface::ReinforcedConcrete => Self::ReinforcedConcrete,
            Surface::Brick => Self::Brick,
            Surface::Stone => Self::Stone,
            Surface::Marble => Self::Marble,
            Surface::Tuff => Self::Tuff,
            Surface::TemperedGlass => Self::TemperedGlass,
            Surface::Ceramic => Self::Ceramic,
            Surface::WoodLight => Self::WoodLight,
            Surface::WoodHard => Self::WoodHard,
            Surface::Sand => Self::Sand,
            Surface::Gravel => Self::Gravel,
            Surface::Asphalt => Self::Asphalt,
            Surface::AsphaltWet => Self::AsphaltWet,
            Surface::Grass => Self::Grass,
            Surface::Mud => Self::Mud,
            Surface::Snow => Self::Snow,
            Surface::Ice => Self::Ice,
            Surface::Water => Self::Water,
            Surface::StructuralSteel => Self::StructuralSteel,
            Surface::HighStrengthSteel => Self::HighStrengthSteel,
            Surface::LaminatedGlass => Self::LaminatedGlass,
            Surface::CarbonFiber => Self::CarbonFiber,
            Surface::Fiberglass => Self::Fiberglass,
            Surface::Polycarbonate => Self::Polycarbonate,
            Surface::Leather => Self::Leather,
            Surface::FoamPadding => Self::FoamPadding,
            Surface::TireRubber => Self::TireRubber,
            Surface::Fabric => Self::Fabric,
            Surface::Dirt => Self::Dirt,
            Surface::Fluid => Self::Water,
            Surface::Rock => Self::Stone,
            Surface::Glass => Self::Glass,
            Surface::Rubber => Self::TireRubber,
            Surface::Flesh => Self::Flesh,
            Surface::Custom => return None,
        })
    }
}

/// Combined interaction parameters for a specific pair `(A, B)` of materials.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MaterialInteraction {
    pub static_friction: f32,
    pub dynamic_friction: f32,
    pub restitution: f32,
    pub rolling_resistance: f32,
    pub impact_absorption: f32,
    pub effect: ImpactEffectProfile,
}

/// Authored, serializable material-pair rule. The pair is unordered when resolved.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MaterialInteractionOverride {
    pub material_a: MaterialKind,
    pub material_b: MaterialKind,
    pub interaction: MaterialInteraction,
    #[serde(default)]
    is_authored: bool,
}

/// Pairwise material interaction resolver with automatic geometric combination + explicit pair overrides
/// (avoids maintaining a mandatory N×N manual matrix!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialInteractionMatrix {
    #[serde(default)]
    overrides: Vec<MaterialInteractionOverride>,
}

impl Default for MaterialInteractionMatrix {
    fn default() -> Self {
        let mut m = Self {
            overrides: Vec::new(),
        };
        // Real-world calibrated pair overrides
        m.set_preset_override(
            MaterialKind::Rubber,
            MaterialKind::Asphalt,
            MaterialInteraction {
                static_friction: 1.05,
                dynamic_friction: 0.90,
                restitution: 0.25,
                rolling_resistance: 0.015,
                impact_absorption: 0.45,
                effect: ImpactEffectProfile::SoftThud,
            },
        );
        m.set_preset_override(
            MaterialKind::Rubber,
            MaterialKind::AsphaltWet,
            MaterialInteraction {
                static_friction: 0.62,
                dynamic_friction: 0.48,
                restitution: 0.20,
                rolling_resistance: 0.022,
                impact_absorption: 0.50,
                effect: ImpactEffectProfile::WaterSplash,
            },
        );
        m.set_preset_override(
            MaterialKind::TireRubber,
            MaterialKind::AsphaltWet,
            MaterialInteraction {
                static_friction: 0.62,
                dynamic_friction: 0.48,
                restitution: 0.20,
                rolling_resistance: 0.022,
                impact_absorption: 0.50,
                effect: ImpactEffectProfile::WaterSplash,
            },
        );
        m.set_preset_override(
            MaterialKind::TireRubber,
            MaterialKind::Asphalt,
            MaterialInteraction {
                static_friction: 1.05,
                dynamic_friction: 0.90,
                restitution: 0.25,
                rolling_resistance: 0.015,
                impact_absorption: 0.45,
                effect: ImpactEffectProfile::SoftThud,
            },
        );
        m.set_preset_override(
            MaterialKind::Rubber,
            MaterialKind::Ice,
            MaterialInteraction {
                static_friction: 0.10,
                dynamic_friction: 0.06,
                restitution: 0.22,
                rolling_resistance: 0.006,
                impact_absorption: 0.35,
                effect: ImpactEffectProfile::SoftThud,
            },
        );
        m.set_preset_override(
            MaterialKind::Rubber,
            MaterialKind::Mud,
            MaterialInteraction {
                static_friction: 0.38,
                dynamic_friction: 0.26,
                restitution: 0.05,
                rolling_resistance: 0.180,
                impact_absorption: 0.85,
                effect: ImpactEffectProfile::MudSpray,
            },
        );
        m.set_preset_override(
            MaterialKind::Steel,
            MaterialKind::Steel,
            MaterialInteraction {
                static_friction: 0.74,
                dynamic_friction: 0.57,
                restitution: 0.42,
                rolling_resistance: 0.004,
                impact_absorption: 0.20,
                effect: ImpactEffectProfile::MetalSparks,
            },
        );
        m.set_preset_override(
            MaterialKind::Glass,
            MaterialKind::Stone,
            MaterialInteraction {
                static_friction: 0.45,
                dynamic_friction: 0.32,
                restitution: 0.20,
                rolling_resistance: 0.010,
                impact_absorption: 0.25,
                effect: ImpactEffectProfile::GlassShatter,
            },
        );
        m
    }
}

impl MaterialInteractionMatrix {
    /// Dedicated contact asset. Older projects shared a filename with gameplay surface effects.
    pub const PROJECT_FILENAME: &'static str = "ContactMaterialInteractions.json";

    pub fn load_project_contacts(&mut self, physics_dir: &std::path::Path) -> std::io::Result<()> {
        let current = physics_dir.join(Self::PROJECT_FILENAME);
        match std::fs::read_to_string(&current) {
            Ok(text) => return self.merge_json(&text).map_err(std::io::Error::from),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let legacy = match std::fs::read_to_string(physics_dir.join("MaterialInteractions.json")) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        let value: serde_json::Value = serde_json::from_str(&legacy)?;
        if value
            .get("overrides")
            .and_then(|entries| entries.as_array())
            .is_some_and(|entries| {
                !entries.is_empty()
                    && entries.iter().all(|entry| {
                        entry.get("surface_a").is_some_and(|v| v.is_string())
                            && entry.get("surface_b").is_some_and(|v| v.is_string())
                            && entry.get("material_a").is_none()
                            && entry.get("material_b").is_none()
                            && entry.get("interaction").is_none()
                    })
            })
        {
            return Ok(());
        }
        self.merge_json(&legacy).map_err(std::io::Error::from)
    }

    fn canonical(a: MaterialKind, b: MaterialKind) -> (MaterialKind, MaterialKind) {
        if (a as u32) <= (b as u32) {
            (a, b)
        } else {
            (b, a)
        }
    }

    pub fn set_override(
        &mut self,
        a: MaterialKind,
        b: MaterialKind,
        interaction: MaterialInteraction,
    ) {
        self.insert_override(a, b, interaction, true);
    }

    fn set_preset_override(
        &mut self,
        a: MaterialKind,
        b: MaterialKind,
        interaction: MaterialInteraction,
    ) {
        self.insert_override(a, b, interaction, false);
    }

    fn insert_override(
        &mut self,
        a: MaterialKind,
        b: MaterialKind,
        interaction: MaterialInteraction,
        is_authored: bool,
    ) {
        let pair = Self::canonical(a, b);
        if let Some(existing) = self
            .overrides
            .iter_mut()
            .find(|entry| Self::canonical(entry.material_a, entry.material_b) == pair)
        {
            existing.interaction = interaction;
            existing.is_authored = is_authored;
        } else {
            self.overrides.push(MaterialInteractionOverride {
                material_a: a,
                material_b: b,
                interaction,
                is_authored,
            });
        }
    }

    /// Loads an authored interaction matrix asset encoded as JSON.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let mut matrix: Self = serde_json::from_str(json)?;
        for entry in &mut matrix.overrides {
            entry.is_authored = true;
        }
        Ok(matrix)
    }

    /// Merges the rules from an authored asset into built-in calibrated defaults.
    pub fn merge_json(&mut self, json: &str) -> Result<(), serde_json::Error> {
        let authored = Self::from_json(json)?;
        for entry in authored.overrides {
            self.set_override(entry.material_a, entry.material_b, entry.interaction);
        }
        Ok(())
    }

    /// Serializes the current matrix for an editor or project asset.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        let authored = Self {
            overrides: self
                .overrides
                .iter()
                .copied()
                .filter(|entry| entry.is_authored)
                .collect(),
        };
        serde_json::to_string_pretty(&authored)
    }

    pub fn resolve(&self, a: MaterialKind, b: MaterialKind) -> MaterialInteraction {
        let pair = Self::canonical(a, b);
        if let Some(ov) = self
            .overrides
            .iter()
            .rev()
            .find(|entry| Self::canonical(entry.material_a, entry.material_b) == pair)
        {
            return ov.interaction;
        }
        let ma = PhysicalMaterial::preset(a);
        let mb = PhysicalMaterial::preset(b);
        MaterialInteraction {
            static_friction: (ma.static_friction * mb.static_friction).sqrt(),
            dynamic_friction: (ma.dynamic_friction * mb.dynamic_friction).sqrt(),
            restitution: ma.restitution.max(mb.restitution) * 0.5
                + (ma.restitution * mb.restitution).sqrt() * 0.5,
            rolling_resistance: (ma.rolling_resistance + mb.rolling_resistance) * 0.5,
            impact_absorption: (ma.energy_absorption + mb.energy_absorption) * 0.5,
            effect: if ma.brittleness >= mb.brittleness {
                ma.effect_profile
            } else {
                mb.effect_profile
            },
        }
    }

    /// Returns whether this pair has an explicit authored rule (as opposed to a preset fallback).
    pub fn has_override(&self, a: MaterialKind, b: MaterialKind) -> bool {
        let pair = Self::canonical(a, b);
        self.overrides
            .iter()
            .any(|entry| Self::canonical(entry.material_a, entry.material_b) == pair)
    }

    pub fn has_authored_override(&self, a: MaterialKind, b: MaterialKind) -> bool {
        let pair = Self::canonical(a, b);
        self.overrides.iter().any(|entry| {
            entry.is_authored && Self::canonical(entry.material_a, entry.material_b) == pair
        })
    }

    pub fn remove_override(&mut self, a: MaterialKind, b: MaterialKind) -> bool {
        let pair = Self::canonical(a, b);
        let before = self.overrides.len();
        self.overrides
            .retain(|entry| Self::canonical(entry.material_a, entry.material_b) != pair);
        self.overrides.len() != before
    }
}

/// Computes exact geometric volume in `m³` for primitive collider shapes (never approximates with AABB!).
pub fn compute_shape_volume_m3(shape: &ColliderShapeDesc) -> f32 {
    match *shape {
        ColliderShapeDesc::Box {
            half_extents: [hx, hy, hz],
        } => (2.0 * hx) * (2.0 * hy) * (2.0 * hz),
        ColliderShapeDesc::Sphere { radius: r } => (4.0 / 3.0) * PI * r * r * r,
        ColliderShapeDesc::CapsuleY {
            half_height: hh,
            radius: r,
        } => PI * r * r * (2.0 * hh) + (4.0 / 3.0) * PI * r * r * r,
        ColliderShapeDesc::CylinderY {
            half_height: hh,
            radius: r,
        } => PI * r * r * (2.0 * hh),
        ColliderShapeDesc::ConeY {
            half_height: hh,
            radius: r,
        } => (1.0 / 3.0) * PI * r * r * (2.0 * hh),
    }
    .max(1e-5)
}

/// Computes exact signed volume in `m³` of a closed triangle mesh using divergence theorem (`1/6 Σ v0 · (v1 × v2)`).
pub fn compute_closed_mesh_volume_m3(mesh: &MeshData) -> f32 {
    let mut vol6 = 0.0f64;
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if i0 < mesh.vertices.len() && i1 < mesh.vertices.len() && i2 < mesh.vertices.len() {
            let v0 = Vec3::from_array(mesh.vertices[i0].position).as_dvec3();
            let v1 = Vec3::from_array(mesh.vertices[i1].position).as_dvec3();
            let v2 = Vec3::from_array(mesh.vertices[i2].position).as_dvec3();
            vol6 += v0.dot(v1.cross(v2));
        }
    }
    (vol6.abs() / 6.0) as f32
}

/// Aggregates total mass and combined center-of-mass for multi-material compound objects (e.g. chassis + engine + wheels).
pub fn compute_compound_mass_and_com(parts: &[(Vec3, f32)]) -> (f32, Vec3) {
    let mut total_mass = 0.0f32;
    let mut weighted_pos = Vec3::ZERO;
    for &(local_com, mass) in parts {
        let m = mass.max(0.0);
        total_mass += m;
        weighted_pos += local_com * m;
    }
    if total_mass <= 1e-6 {
        (0.0, Vec3::ZERO)
    } else {
        (total_mass, weighted_pos / total_mass)
    }
}

#[cfg(test)]
mod tests {
    use super::{MaterialInteractionMatrix, MaterialKind, PhysicalMaterial};
    use crate::material_physics::{FractureModel, MaterialMechanics};

    #[test]
    fn project_contact_assets_coexist_with_gameplay_surface_rules() {
        let dir = std::env::temp_dir().join(format!("contact-assets-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let legacy = dir.join("MaterialInteractions.json");
        let current = dir.join(MaterialInteractionMatrix::PROJECT_FILENAME);
        let gameplay =
            r#"{"overrides":[{"surface_a":"Metal","surface_b":"Flesh","damage_multiplier":1.18}]}"#;
        std::fs::write(&legacy, gameplay).unwrap();
        let mut matrix = MaterialInteractionMatrix::default();
        matrix.load_project_contacts(&dir).unwrap();
        let mut rule = matrix.resolve(MaterialKind::Steel, MaterialKind::Glass);
        rule.static_friction = 0.123;
        matrix.set_override(MaterialKind::Steel, MaterialKind::Glass, rule);
        let contact = matrix.to_json().unwrap();
        std::fs::write(&current, &contact).unwrap();
        let mut loaded = MaterialInteractionMatrix::default();
        loaded.load_project_contacts(&dir).unwrap();
        assert_eq!(
            loaded
                .resolve(MaterialKind::Steel, MaterialKind::Glass)
                .static_friction,
            0.123
        );
        assert_eq!(std::fs::read_to_string(&legacy).unwrap(), gameplay);
        std::fs::remove_file(&current).unwrap();
        std::fs::write(&legacy, contact).unwrap();
        let mut migrated = MaterialInteractionMatrix::default();
        migrated.load_project_contacts(&dir).unwrap();
        assert_eq!(
            migrated
                .resolve(MaterialKind::Steel, MaterialKind::Glass)
                .static_friction,
            0.123
        );
        std::fs::write(&legacy, r#"{"overrides":[{"material_a":"Steel"}]}"#).unwrap();
        assert!(migrated.load_project_contacts(&dir).is_err());
        std::fs::remove_file(&legacy).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn paper_copper_and_soft_plastic_have_distinct_physical_profiles() {
        let paper = PhysicalMaterial::preset(MaterialKind::Paper);
        let cardboard = PhysicalMaterial::preset(MaterialKind::Cardboard);
        let copper = PhysicalMaterial::preset(MaterialKind::Copper);
        let soft_plastic = PhysicalMaterial::preset(MaterialKind::SoftPlastic);

        assert!(paper.density_kg_m3 > cardboard.density_kg_m3);
        assert!(copper.density_kg_m3 > 8_000.0);
        assert!(
            soft_plastic.brittleness < PhysicalMaterial::preset(MaterialKind::Plastic).brittleness
        );
        assert_eq!(
            MaterialMechanics::for_kind(MaterialKind::Copper).fracture_model,
            FractureModel::Ductile
        );
        assert_eq!(
            MaterialMechanics::for_kind(MaterialKind::Paper).fracture_model,
            FractureModel::Fibrous
        );
        assert_eq!(
            MaterialMechanics::for_kind(MaterialKind::SoftPlastic).fracture_model,
            FractureModel::Elastic
        );

        let pair = MaterialInteractionMatrix::default()
            .resolve(MaterialKind::Paper, MaterialKind::Concrete);
        assert!(pair.static_friction.is_finite() && pair.static_friction > 0.0);
    }

    #[test]
    fn interaction_matrix_json_roundtrips_and_replaces_order_independent_pairs() {
        use super::{ImpactEffectProfile, MaterialInteraction};

        let mut matrix = MaterialInteractionMatrix::default();
        matrix.set_override(
            MaterialKind::AsphaltWet,
            MaterialKind::TireRubber,
            MaterialInteraction {
                static_friction: 0.31,
                dynamic_friction: 0.22,
                restitution: 0.08,
                rolling_resistance: 0.04,
                impact_absorption: 0.73,
                effect: ImpactEffectProfile::MudSpray,
            },
        );
        let restored = MaterialInteractionMatrix::from_json(&matrix.to_json().unwrap()).unwrap();
        assert!(restored.has_override(MaterialKind::TireRubber, MaterialKind::AsphaltWet));
        let pair = restored.resolve(MaterialKind::TireRubber, MaterialKind::AsphaltWet);
        assert_eq!(pair.static_friction, 0.31);
        assert_eq!(pair.dynamic_friction, 0.22);
        assert_eq!(pair.impact_absorption, 0.73);
        assert_eq!(pair.effect, ImpactEffectProfile::MudSpray);

        let mut defaults = MaterialInteractionMatrix::default();
        defaults.merge_json(&matrix.to_json().unwrap()).unwrap();
        assert!(defaults.has_authored_override(MaterialKind::AsphaltWet, MaterialKind::TireRubber));
        assert!(defaults.has_override(MaterialKind::Ice, MaterialKind::Rubber));
        assert!(!MaterialInteractionMatrix::default()
            .has_authored_override(MaterialKind::Ice, MaterialKind::Rubber));
    }

    #[test]
    fn editor_surface_presets_map_to_matching_si_profiles() {
        use engine_core::material::{Material, PhysicalSurfaceType as Surface};

        for (name, surface, kind) in [
            ("copper", Surface::Copper, MaterialKind::Copper),
            (
                "soft_plastic",
                Surface::SoftPlastic,
                MaterialKind::SoftPlastic,
            ),
            ("paper", Surface::Paper, MaterialKind::Paper),
            ("cardboard", Surface::Cardboard, MaterialKind::Cardboard),
        ] {
            let core = Material::preset(name, surface);
            assert_eq!(MaterialKind::from_surface_type(surface), Some(kind));
            assert_eq!(
                core.physical.density_kg_m3,
                PhysicalMaterial::preset(kind).density_kg_m3
            );
            assert_eq!(
                core.physical.restitution,
                PhysicalMaterial::preset(kind).restitution
            );
        }
    }

    #[test]
    fn every_assignable_editor_surface_maps_to_an_si_material_profile() {
        use engine_core::material::{Material, PhysicalSurfaceType};

        for surface in PhysicalSurfaceType::ALL {
            if surface == PhysicalSurfaceType::Custom {
                continue;
            }
            let material = Material::preset(format!("surface_{surface:?}"), surface);
            let expected = MaterialKind::from_surface_type(surface)
                .unwrap_or_else(|| panic!("missing SI mapping for {surface:?}"));
            let profile = PhysicalMaterial::from_core_material(&material);
            assert_eq!(profile.kind, expected, "wrong SI kind for {surface:?}");
            assert_eq!(profile.density_kg_m3, material.physical.density_kg_m3);
            assert!(profile.static_friction.is_finite() && profile.dynamic_friction.is_finite());
        }
        assert_eq!(
            MaterialKind::from_surface_type(PhysicalSurfaceType::AsphaltWet),
            Some(MaterialKind::AsphaltWet)
        );
        assert_eq!(
            MaterialKind::from_surface_type(PhysicalSurfaceType::TireRubber),
            Some(MaterialKind::TireRubber)
        );
        let wet_tire_pair = MaterialInteractionMatrix::default()
            .resolve(MaterialKind::TireRubber, MaterialKind::AsphaltWet);
        assert_eq!(wet_tire_pair.dynamic_friction, 0.48);
    }

    #[test]
    fn live_wetness_resolves_asphalt_and_dirt_to_wet_physics_profiles() {
        use engine_core::material::{Material, PhysicalSurfaceType};

        let mut asphalt = Material::preset("road", PhysicalSurfaceType::Asphalt);
        assert_eq!(
            MaterialKind::from_core_material(&asphalt),
            Some(MaterialKind::Asphalt)
        );
        asphalt.physical.wetness = 0.5;
        assert_eq!(
            MaterialKind::from_core_material(&asphalt),
            Some(MaterialKind::AsphaltWet)
        );
        let mut dirt = Material::preset("ground", PhysicalSurfaceType::Dirt);
        dirt.physical.wetness = 0.6;
        assert_eq!(
            MaterialKind::from_core_material(&dirt),
            Some(MaterialKind::Mud)
        );
        let wet_profile = PhysicalMaterial::from_core_material(&asphalt);
        assert!(
            wet_profile.dynamic_friction
                < PhysicalMaterial::preset(MaterialKind::Asphalt).dynamic_friction
        );
    }

    #[test]
    fn editor_structural_overrides_reach_the_si_impact_profile() {
        use engine_core::material::{Material, PhysicalSurfaceType};

        let mut glass = Material::preset("custom_glass", PhysicalSurfaceType::Glass);
        glass.physical.density_kg_m3 = 2440.0;
        glass.structural.fracture_energy_j = 52.0;
        glass.structural.brittleness = 0.91;
        glass.structural.energy_absorption = 0.23;
        let profile = PhysicalMaterial::from_core_material(&glass);
        assert_eq!(profile.kind, MaterialKind::Glass);
        assert_eq!(profile.density_kg_m3, 2440.0);
        assert_eq!(profile.fracture_energy_j, 52.0);
        assert_eq!(profile.brittleness, 0.91);
        assert_eq!(profile.energy_absorption, 0.23);
    }
}
