//! Unified Advanced Material Physics, 5 Fracture Models, Progressive Damage,
//! Layered Composites, Graph Structural Integrity, Thermal/Combustion & Aging (`engine_physics::destruction`).
//!
//! Built directly on top of `engine_physics::materials` (SI units) with zero duplication:
//! - 5 distinct material fracture behaviors (`Brittle`, `Ductile`, `Fibrous`, `Granular`, `Elastic`) (§9)
//! - `ProgressiveDamageState` (`Intact -> SurfaceDamage -> MicroFractures -> StructuralDamage -> PartialFailure -> Destroyed`) (§10)
//! - `LayeredMaterialStack` (e.g. Car ClearCoat/Paint/Primer/Steel, Laminated Glass, Plaster/Masonry Wall) (§12)
//! - Event-driven `StructuralGraph` load-bearing integrity & collapse propagation (§14)
//! - `ThermalMaterialState` (heating, cooling, ignition, Wood->Charred->Ash, Ice->Water) & analytical aging (§16–§18)
//! - `MaterialSimLod` (Level 0 VisualOnly .. Level 5 HighPrecision) & `DestructionBudgetManager` (§25, §33)

use crate::materials::MaterialKind;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet, VecDeque};

// ============================================================================
// 1. MATERIAL SIMULATION LOD & 5 FRACTURE MODELS (§8–§9, §25)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[repr(u8)]
pub enum MaterialSimLod {
    VisualOnly = 0,
    BasicPhysical = 1,
    InteractiveSurface = 2,
    Destructible = 3,
    AdvancedSimulation = 4,
    HighPrecision = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FractureModel {
    /// Glass, Ceramic, Ice: cracks & shatters with minimal plastic deformation.
    Brittle,
    /// Steel, Aluminum, Copper: permanently dents/bends before tearing.
    Ductile,
    /// Wood, Composites, Fabric: splits directionally along fiber grain.
    Fibrous,
    /// Concrete, Stone, Brick: crumbles into granular chunks + dust.
    Granular,
    /// Rubber, Silicone: stretches elastically and recovers until tear limit.
    Elastic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialMechanics {
    pub kind: MaterialKind,
    pub fracture_model: FractureModel,
    pub youngs_modulus_gpa: f32,
    pub yield_strength_mpa: f32,
    pub ultimate_strength_mpa: f32,
    /// Directional strength ratio across vs along grain/fibers (`1.0` = isotropic, `0.35` = orthotropic wood).
    pub anisotropy_cross_ratio: f32,
    pub ignition_temp_c: Option<f32>,
    pub melting_temp_c: Option<f32>,
    pub specific_heat_j_kg_k: f32,
    pub corrosion_rate_per_hour: f32,
}

impl MaterialMechanics {
    pub fn for_kind(kind: MaterialKind) -> Self {
        match kind {
            MaterialKind::Glass
            | MaterialKind::TemperedGlass
            | MaterialKind::Ceramic
            | MaterialKind::Ice => Self {
                kind,
                fracture_model: FractureModel::Brittle,
                youngs_modulus_gpa: if kind == MaterialKind::Ice { 9.0 } else { 70.0 },
                yield_strength_mpa: if kind == MaterialKind::TemperedGlass {
                    120.0
                } else {
                    35.0
                },
                ultimate_strength_mpa: if kind == MaterialKind::TemperedGlass {
                    130.0
                } else {
                    40.0
                },
                anisotropy_cross_ratio: 1.0,
                ignition_temp_c: None,
                melting_temp_c: Some(if kind == MaterialKind::Ice {
                    0.0
                } else {
                    1400.0
                }),
                specific_heat_j_kg_k: if kind == MaterialKind::Ice {
                    2090.0
                } else {
                    840.0
                },
                corrosion_rate_per_hour: 0.0,
            },
            MaterialKind::Steel
            | MaterialKind::StructuralSteel
            | MaterialKind::HighStrengthSteel
            | MaterialKind::Iron
            | MaterialKind::Aluminum
            | MaterialKind::Copper => Self {
                kind,
                fracture_model: FractureModel::Ductile,
                youngs_modulus_gpa: match kind {
                    MaterialKind::Aluminum => 69.0,
                    MaterialKind::Copper => 117.0,
                    _ => 205.0,
                },
                yield_strength_mpa: match kind {
                    MaterialKind::HighStrengthSteel => 690.0,
                    MaterialKind::StructuralSteel => 355.0,
                    MaterialKind::Steel => 250.0,
                    MaterialKind::Iron => 210.0,
                    MaterialKind::Copper => 70.0,
                    _ => 150.0,
                },
                ultimate_strength_mpa: match kind {
                    MaterialKind::HighStrengthSteel => 880.0,
                    MaterialKind::StructuralSteel => 510.0,
                    MaterialKind::Steel => 420.0,
                    MaterialKind::Iron => 340.0,
                    MaterialKind::Copper => 220.0,
                    _ => 260.0,
                },
                anisotropy_cross_ratio: 1.0,
                ignition_temp_c: None,
                melting_temp_c: Some(match kind {
                    MaterialKind::Aluminum => 660.0,
                    MaterialKind::Copper => 1085.0,
                    _ => 1450.0,
                }),
                specific_heat_j_kg_k: if kind == MaterialKind::Copper {
                    385.0
                } else {
                    490.0
                },
                corrosion_rate_per_hour: if kind == MaterialKind::Iron {
                    0.008
                } else {
                    0.002
                },
            },
            MaterialKind::LaminatedGlass => Self {
                kind,
                fracture_model: FractureModel::Brittle,
                youngs_modulus_gpa: 68.0,
                yield_strength_mpa: 95.0,
                ultimate_strength_mpa: 125.0,
                anisotropy_cross_ratio: 1.0,
                ignition_temp_c: None,
                melting_temp_c: Some(1350.0),
                specific_heat_j_kg_k: 880.0,
                corrosion_rate_per_hour: 0.0,
            },
            MaterialKind::CarbonFiber | MaterialKind::Fiberglass => Self {
                kind,
                fracture_model: FractureModel::Fibrous,
                youngs_modulus_gpa: if kind == MaterialKind::CarbonFiber {
                    135.0
                } else {
                    38.0
                },
                yield_strength_mpa: if kind == MaterialKind::CarbonFiber {
                    600.0
                } else {
                    310.0
                },
                ultimate_strength_mpa: if kind == MaterialKind::CarbonFiber {
                    780.0
                } else {
                    420.0
                },
                anisotropy_cross_ratio: 0.45,
                ignition_temp_c: Some(450.0),
                melting_temp_c: None,
                specific_heat_j_kg_k: 1100.0,
                corrosion_rate_per_hour: 0.0,
            },
            MaterialKind::WoodLight
            | MaterialKind::WoodHard
            | MaterialKind::Fabric
            | MaterialKind::Leather
            | MaterialKind::Paper
            | MaterialKind::Cardboard => Self {
                kind,
                fracture_model: FractureModel::Fibrous,
                youngs_modulus_gpa: match kind {
                    MaterialKind::Paper => 4.0,
                    MaterialKind::Cardboard => 2.5,
                    _ => 11.0,
                },
                yield_strength_mpa: match kind {
                    MaterialKind::Paper => 4.0,
                    MaterialKind::Cardboard => 7.0,
                    _ => 45.0,
                },
                ultimate_strength_mpa: match kind {
                    MaterialKind::Paper => 8.0,
                    MaterialKind::Cardboard => 16.0,
                    _ => 75.0,
                },
                anisotropy_cross_ratio: if matches!(
                    kind,
                    MaterialKind::Paper | MaterialKind::Cardboard
                ) {
                    0.55
                } else {
                    0.35
                },
                ignition_temp_c: Some(
                    if matches!(kind, MaterialKind::Paper | MaterialKind::Cardboard) {
                        230.0
                    } else {
                        280.0
                    },
                ),
                melting_temp_c: None,
                specific_heat_j_kg_k: 1700.0,
                corrosion_rate_per_hour: 0.004,
            },
            MaterialKind::Rubber
            | MaterialKind::TireRubber
            | MaterialKind::Plastic
            | MaterialKind::Polycarbonate
            | MaterialKind::SoftPlastic
            | MaterialKind::FoamPadding => Self {
                kind,
                fracture_model: FractureModel::Elastic,
                youngs_modulus_gpa: 0.1,
                yield_strength_mpa: 18.0,
                ultimate_strength_mpa: 30.0,
                anisotropy_cross_ratio: 1.0,
                ignition_temp_c: Some(360.0),
                melting_temp_c: Some(180.0),
                specific_heat_j_kg_k: 1900.0,
                corrosion_rate_per_hour: 0.001,
            },
            _ => Self {
                kind,
                fracture_model: FractureModel::Granular,
                youngs_modulus_gpa: 30.0,
                yield_strength_mpa: 25.0,
                ultimate_strength_mpa: 38.0,
                anisotropy_cross_ratio: 1.0,
                ignition_temp_c: None,
                melting_temp_c: None,
                specific_heat_j_kg_k: 880.0,
                corrosion_rate_per_hour: 0.001,
            },
        }
    }
}

// ============================================================================
// 2. PROGRESSIVE DAMAGE & FRACTURE RESPONSE (§9–§10)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DamageStage {
    Intact,
    SurfaceDamage,
    MicroFracturesOrDent,
    StructuralDamage,
    PartialFailure,
    Destroyed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactResponse {
    pub fracture_model: FractureModel,
    pub new_stage: DamageStage,
    pub plastic_dent_mm: f32,
    pub fragments_spawned: u32,
    pub dust_or_sparks: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressiveDamageState {
    pub sim_lod: MaterialSimLod,
    pub mechanics: MaterialMechanics,
    pub thickness_m: f32,
    pub integrity: f32, // 1.0 = intact, 0.0 = destroyed
    pub plastic_dent_mm: f32,
    pub stage: DamageStage,
    pub wear_corrosion: f32, // 0.0..1.0
}

impl ProgressiveDamageState {
    pub fn new(kind: MaterialKind, thickness_m: f32, sim_lod: MaterialSimLod) -> Self {
        Self {
            sim_lod,
            mechanics: MaterialMechanics::for_kind(kind),
            thickness_m: thickness_m.max(0.001),
            integrity: 1.0,
            plastic_dent_mm: 0.0,
            stage: DamageStage::Intact,
            wear_corrosion: 0.0,
        }
    }

    /// Evaluates an impact energy (Joules) & cross-grain alignment (`0.0` = along grain, `1.0` = across grain).
    /// Respects `MaterialSimLod` (Level 0 VisualOnly incurs ZERO simulation cost!) and `DestructionBudgetManager`.
    pub fn apply_impact(
        &mut self,
        impact_energy_j: f32,
        cross_grain_factor: f32,
        budget: &mut DestructionBudgetManager,
    ) -> ImpactResponse {
        if self.sim_lod < MaterialSimLod::InteractiveSurface
            || !impact_energy_j.is_finite()
            || impact_energy_j <= 0.0
        {
            return ImpactResponse {
                fracture_model: self.mechanics.fracture_model,
                new_stage: self.stage,
                plastic_dent_mm: self.plastic_dent_mm,
                fragments_spawned: 0,
                dust_or_sparks: "none",
            };
        }

        let aniso = 1.0
            - (1.0 - self.mechanics.anisotropy_cross_ratio) * cross_grain_factor.clamp(0.0, 1.0);
        let corrosion_penalty = (1.0 - self.wear_corrosion * 0.5).max(0.25);
        let effective_capacity_j = (self.mechanics.ultimate_strength_mpa
            * self.thickness_m
            * 120.0
            * aniso
            * corrosion_penalty)
            .max(1.0);
        let dmg_frac = (impact_energy_j / effective_capacity_j).clamp(0.0, 1.5);

        let mut desired_frags = 0u32;
        let vfx_tag = match self.mechanics.fracture_model {
            FractureModel::Brittle => {
                // Brittle materials shatter sharply once threshold is exceeded
                self.integrity = (self.integrity - dmg_frac * 1.25).clamp(0.0, 1.0);
                if self.integrity < 0.45 {
                    desired_frags = 12;
                }
                "glass_shatter"
            }
            FractureModel::Ductile => {
                // Ductile metals absorb energy via permanent plastic denting before tearing
                self.plastic_dent_mm += (dmg_frac * 25.0).min(80.0);
                self.integrity = (self.integrity - dmg_frac * 0.65).clamp(0.0, 1.0);
                if self.integrity < 0.2 {
                    desired_frags = 3;
                }
                "metal_sparks"
            }
            FractureModel::Fibrous => {
                self.integrity = (self.integrity - dmg_frac).clamp(0.0, 1.0);
                if self.integrity < 0.5 {
                    desired_frags = 6;
                }
                "wood_splinters"
            }
            FractureModel::Granular => {
                self.integrity = (self.integrity - dmg_frac * 0.9).clamp(0.0, 1.0);
                if self.integrity < 0.55 {
                    desired_frags = 8;
                }
                "stone_dust"
            }
            FractureModel::Elastic => {
                // Elastic materials recover below 0.7x threshold, tear only past limit
                if dmg_frac > 0.7 {
                    self.integrity = (self.integrity - (dmg_frac - 0.5)).clamp(0.0, 1.0);
                }
                "rubber_scuff"
            }
        };

        self.stage = if self.integrity <= 0.01 {
            DamageStage::Destroyed
        } else if self.integrity < 0.25 {
            DamageStage::PartialFailure
        } else if self.integrity < 0.50 {
            DamageStage::StructuralDamage
        } else if self.integrity < 0.75 {
            DamageStage::MicroFracturesOrDent
        } else if self.integrity < 0.98 {
            DamageStage::SurfaceDamage
        } else {
            DamageStage::Intact
        };

        let spawned = if self.sim_lod >= MaterialSimLod::Destructible {
            budget.allocate_fragments(desired_frags)
        } else {
            0
        };

        ImpactResponse {
            fracture_model: self.mechanics.fracture_model,
            new_stage: self.stage,
            plastic_dent_mm: self.plastic_dent_mm,
            fragments_spawned: spawned,
            dust_or_sparks: vfx_tag,
        }
    }

    pub fn repair(&mut self, amount: f32) {
        self.integrity = (self.integrity + amount.max(0.0)).clamp(0.0, 1.0);
        if self.integrity > 0.98 {
            self.stage = DamageStage::Intact;
            self.plastic_dent_mm = 0.0;
        }
    }

    /// Analytical aging over `hours_elapsed` under `humidity` (0..1) without per-second simulation (§18).
    pub fn apply_analytical_aging(&mut self, hours_elapsed: f32, humidity: f32) {
        let rate = self.mechanics.corrosion_rate_per_hour * (0.3 + 1.4 * humidity.clamp(0.0, 1.0));
        self.wear_corrosion = (self.wear_corrosion + rate * hours_elapsed.max(0.0)).clamp(0.0, 1.0);
    }
}

// ============================================================================
// 3. LAYERED COMPOSITE MATERIALS (§12)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialLayer {
    pub name: String,
    pub kind: MaterialKind,
    pub thickness_mm: f32,
    pub integrity: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayeredCompositeMaterial {
    pub name: String,
    /// Ordered outer-to-inner (e.g. ClearCoat -> Paint -> Primer -> SheetSteel).
    pub layers: Vec<MaterialLayer>,
}

impl LayeredCompositeMaterial {
    pub fn car_body_panel() -> Self {
        Self {
            name: "CarBodyPanel".into(),
            layers: vec![
                MaterialLayer {
                    name: "ClearCoat".into(),
                    kind: MaterialKind::Plastic,
                    thickness_mm: 0.05,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "ColorPaint".into(),
                    kind: MaterialKind::Plastic,
                    thickness_mm: 0.04,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "Primer".into(),
                    kind: MaterialKind::Plastic,
                    thickness_mm: 0.03,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "SheetSteel".into(),
                    kind: MaterialKind::Steel,
                    thickness_mm: 0.90,
                    integrity: 1.0,
                },
            ],
        }
    }

    pub fn laminated_windshield() -> Self {
        Self {
            name: "LaminatedWindshield".into(),
            layers: vec![
                MaterialLayer {
                    name: "OuterGlass".into(),
                    kind: MaterialKind::TemperedGlass,
                    thickness_mm: 2.1,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "PvbInterlayer".into(),
                    kind: MaterialKind::Polycarbonate,
                    thickness_mm: 0.76,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "InnerGlass".into(),
                    kind: MaterialKind::Glass,
                    thickness_mm: 2.1,
                    integrity: 1.0,
                },
            ],
        }
    }

    pub fn upholstered_seat() -> Self {
        Self {
            name: "UpholsteredSeat".into(),
            layers: vec![
                MaterialLayer {
                    name: "LeatherCover".into(),
                    kind: MaterialKind::Leather,
                    thickness_mm: 1.4,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "ComfortFoam".into(),
                    kind: MaterialKind::FoamPadding,
                    thickness_mm: 45.0,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "ShellFrame".into(),
                    kind: MaterialKind::Polycarbonate,
                    thickness_mm: 4.0,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "SteelRail".into(),
                    kind: MaterialKind::StructuralSteel,
                    thickness_mm: 3.0,
                    integrity: 1.0,
                },
            ],
        }
    }

    pub fn radial_tire_assembly() -> Self {
        Self {
            name: "RadialTireAssembly".into(),
            layers: vec![
                MaterialLayer {
                    name: "TreadCompound".into(),
                    kind: MaterialKind::TireRubber,
                    thickness_mm: 9.5,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "ReinforcementBelt".into(),
                    kind: MaterialKind::CarbonFiber,
                    thickness_mm: 2.2,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "InnerLiner".into(),
                    kind: MaterialKind::Rubber,
                    thickness_mm: 2.0,
                    integrity: 1.0,
                },
                MaterialLayer {
                    name: "AlloyRim".into(),
                    kind: MaterialKind::Aluminum,
                    thickness_mm: 6.5,
                    integrity: 1.0,
                },
            ],
        }
    }

    /// Penetrates layers sequentially outer-to-inner, returning the deepest exposed layer name.
    pub fn apply_surface_penetration(&mut self, energy_j: f32) -> Option<String> {
        let mut rem = energy_j.max(0.0);
        for layer in &mut self.layers {
            let mech = MaterialMechanics::for_kind(layer.kind);
            let layer_cap =
                (mech.ultimate_strength_mpa * (layer.thickness_mm * 0.001) * 150.0).max(0.5);
            if rem >= layer_cap * layer.integrity {
                rem -= layer_cap * layer.integrity;
                layer.integrity = 0.0;
            } else {
                layer.integrity = (layer.integrity - rem / layer_cap).clamp(0.0, 1.0);
                return Some(layer.name.clone());
            }
        }
        None // Fully penetrated all layers!
    }
}

// ============================================================================
// 4. EVENT-DRIVEN GRAPH STRUCTURAL INTEGRITY (§14)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructuralNode {
    pub id: u32,
    pub is_foundation_anchor: bool,
    pub intact: bool,
    pub neighbors: Vec<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StructuralGraph {
    pub nodes: BTreeMap<u32, StructuralNode>,
}

impl StructuralGraph {
    pub fn add_node(&mut self, id: u32, is_foundation_anchor: bool) {
        self.nodes.insert(
            id,
            StructuralNode {
                id,
                is_foundation_anchor,
                intact: true,
                neighbors: Vec::new(),
            },
        );
    }

    pub fn connect(&mut self, a: u32, b: u32) {
        if let Some(na) = self.nodes.get_mut(&a) {
            if !na.neighbors.contains(&b) {
                na.neighbors.push(b);
            }
        }
        if let Some(nb) = self.nodes.get_mut(&b) {
            if !nb.neighbors.contains(&a) {
                nb.neighbors.push(a);
            }
        }
    }

    /// Breaks `node_id` and returns all newly unsupported structural nodes that detach/collapse!
    pub fn break_node_and_propagate(&mut self, node_id: u32) -> Vec<u32> {
        if let Some(n) = self.nodes.get_mut(&node_id) {
            n.intact = false;
        }
        let mut supported: HashSet<u32> = HashSet::new();
        let mut queue: VecDeque<u32> = VecDeque::new();
        for n in self.nodes.values() {
            if n.intact && n.is_foundation_anchor {
                supported.insert(n.id);
                queue.push_back(n.id);
            }
        }
        while let Some(cur) = queue.pop_front() {
            if let Some(node) = self.nodes.get(&cur) {
                for &nb in &node.neighbors {
                    if self.nodes.get(&nb).is_some_and(|x| x.intact) && supported.insert(nb) {
                        queue.push_back(nb);
                    }
                }
            }
        }
        let mut collapsed = Vec::new();
        for n in self.nodes.values_mut() {
            if n.intact && !supported.contains(&n.id) {
                n.intact = false;
                collapsed.push(n.id);
            }
        }
        collapsed
    }
}

// ============================================================================
// 5. THERMAL, COMBUSTION & PHASE TRANSFORMATION (§16–§17)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThermalPhase {
    Solid,
    Burning,
    Charred,
    Ash,
    MeltedLiquid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThermalMaterialState {
    pub mechanics: MaterialMechanics,
    pub temperature_c: f32,
    pub moisture: f32,       // 0.0..1.0
    pub fuel_remaining: f32, // 1.0..0.0
    pub phase: ThermalPhase,
}

impl ThermalMaterialState {
    pub fn new(kind: MaterialKind, initial_temp_c: f32, moisture: f32) -> Self {
        Self {
            mechanics: MaterialMechanics::for_kind(kind),
            temperature_c: initial_temp_c,
            moisture: moisture.clamp(0.0, 1.0),
            fuel_remaining: 1.0,
            phase: ThermalPhase::Solid,
        }
    }

    /// Applies heat flux and advances phase transitions (`Ice -> MeltedLiquid`, `Wood -> Burning -> Charred -> Ash`).
    pub fn step_thermal(&mut self, heat_input_c_per_sec: f32, ambient_temp_c: f32, dt: f32) {
        let cooling = (ambient_temp_c - self.temperature_c) * 0.08;
        self.temperature_c += (heat_input_c_per_sec + cooling) * dt;

        // Moisture evaporates above 100 C before ignition
        if self.temperature_c > 100.0 && self.moisture > 0.0 {
            self.moisture = (self.moisture - dt * 0.25).max(0.0);
        }

        if let Some(melt) = self.mechanics.melting_temp_c {
            if self.temperature_c >= melt && self.phase == ThermalPhase::Solid {
                self.phase = ThermalPhase::MeltedLiquid;
                return;
            }
        }

        if let Some(ign) = self.mechanics.ignition_temp_c {
            if self.moisture < 0.15 && self.temperature_c >= ign && self.fuel_remaining > 0.0 {
                self.phase = ThermalPhase::Burning;
            }
        }

        if self.phase == ThermalPhase::Burning {
            self.fuel_remaining = (self.fuel_remaining - dt * 0.2).max(0.0);
            if self.fuel_remaining <= 0.01 {
                self.phase = ThermalPhase::Ash;
            } else if self.fuel_remaining < 0.4 {
                self.phase = ThermalPhase::Charred;
            }
        }
    }
}

// ============================================================================
// 6. DESTRUCTION BUDGET MANAGER (§33)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DestructionBudgetManager {
    pub max_active_fragments: u32,
    pub max_fractures_per_frame: u32,
    pub active_fragments: u32,
    pub fractures_this_frame: u32,
}

impl Default for DestructionBudgetManager {
    fn default() -> Self {
        Self {
            max_active_fragments: 256,
            max_fractures_per_frame: 16,
            active_fragments: 0,
            fractures_this_frame: 0,
        }
    }
}

impl DestructionBudgetManager {
    pub fn begin_frame(&mut self) {
        self.fractures_this_frame = 0;
    }

    pub fn allocate_fragments(&mut self, requested: u32) -> u32 {
        if requested == 0 || self.fractures_this_frame >= self.max_fractures_per_frame {
            return 0;
        }
        let room = self
            .max_active_fragments
            .saturating_sub(self.active_fragments);
        let granted = requested.min(room);
        if granted > 0 {
            self.active_fragments += granted;
            self.fractures_this_frame += 1;
        }
        granted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// Showcases: 5 Fracture Models, Anisotropic Wood, Layered Car Panel, Structural Collapse, Thermal/Combustion & Aging.
    #[test]
    fn test_material_fracture_models_layered_structural_thermal_and_aging() {
        let mut budget = DestructionBudgetManager::default();
        budget.begin_frame();

        // Brittle Glass shatters vs Ductile Steel dents under identical 500J impact!
        let mut glass =
            ProgressiveDamageState::new(MaterialKind::Glass, 0.01, MaterialSimLod::Destructible);
        let mut steel =
            ProgressiveDamageState::new(MaterialKind::Steel, 0.01, MaterialSimLod::Destructible);
        let r_glass = glass.apply_impact(500.0, 0.0, &mut budget);
        let r_steel = steel.apply_impact(500.0, 0.0, &mut budget);
        assert_eq!(r_glass.fracture_model, FractureModel::Brittle);
        assert_eq!(r_steel.fracture_model, FractureModel::Ductile);
        assert!(r_glass.fragments_spawned > r_steel.fragments_spawned);
        assert!(r_steel.plastic_dent_mm > 0.0);

        // Anisotropic wood breaks faster across grain than along grain
        let mut wood_along =
            ProgressiveDamageState::new(MaterialKind::WoodHard, 0.05, MaterialSimLod::Destructible);
        let mut wood_across =
            ProgressiveDamageState::new(MaterialKind::WoodHard, 0.05, MaterialSimLod::Destructible);
        wood_along.apply_impact(200.0, 0.0, &mut budget);
        wood_across.apply_impact(200.0, 1.0, &mut budget);
        assert!(wood_across.integrity < wood_along.integrity);

        // Layered Car Body Panel: scratch penetrates ClearCoat+Paint+Primer -> exposes SheetSteel!
        let mut panel = LayeredCompositeMaterial::car_body_panel();
        let exposed = panel.apply_surface_penetration(5.0);
        assert_eq!(exposed.as_deref(), Some("SheetSteel"));

        // Graph Structural Integrity: foundation (1) -> column (2) -> roof beam (3); breaking (2) collapses (3)!
        let mut sg = StructuralGraph::default();
        sg.add_node(1, true);
        sg.add_node(2, false);
        sg.add_node(3, false);
        sg.connect(1, 2);
        sg.connect(2, 3);
        let collapsed = sg.break_node_and_propagate(2);
        assert_eq!(collapsed, vec![3]);

        // Thermal: Ice melts -> MeltedLiquid; Wood ignites -> Burning -> Charred -> Ash!
        let mut ice = ThermalMaterialState::new(MaterialKind::Ice, -5.0, 0.0);
        ice.step_thermal(10.0, 20.0, 1.0);
        assert_eq!(ice.phase, ThermalPhase::MeltedLiquid);

        let mut wood = ThermalMaterialState::new(MaterialKind::WoodLight, 25.0, 0.0);
        for _ in 0..8 {
            wood.step_thermal(120.0, 25.0, 1.0);
        }
        assert!(matches!(
            wood.phase,
            ThermalPhase::Charred | ThermalPhase::Ash
        ));

        // Analytical aging: Iron corrodes in high humidity
        let mut iron = ProgressiveDamageState::new(
            MaterialKind::Iron,
            0.02,
            MaterialSimLod::AdvancedSimulation,
        );
        iron.apply_analytical_aging(50.0, 0.9);
        assert!(iron.wear_corrosion > 0.4);
    }

    /// Stress Test (§39): 10,000 objects with MaterialSimLod::VisualOnly vs Destructible budget enforcement.
    #[test]
    fn test_stress_10000_material_objects_lod_and_budget_cap() {
        let mut budget = DestructionBudgetManager::default();
        budget.begin_frame();
        let mut objs: Vec<ProgressiveDamageState> = (0..10_000)
            .map(|i| {
                let lod = if i < 50 {
                    MaterialSimLod::Destructible
                } else {
                    MaterialSimLod::VisualOnly
                };
                ProgressiveDamageState::new(MaterialKind::Concrete, 0.2, lod)
            })
            .collect();

        let t0 = Instant::now();
        for o in &mut objs {
            o.apply_impact(1500.0, 0.0, &mut budget);
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(budget.active_fragments <= budget.max_active_fragments);
        assert!(ms < 25.0, "10k material LOD impact pass took {:.2}ms", ms);
    }
}
