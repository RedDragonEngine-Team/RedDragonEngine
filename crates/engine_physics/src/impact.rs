//! Advanced Impact Physics Analysis & Debug Telemetry Recorder (`engine_physics::impact`).
//!
//! Differentiates physical consequences by material pair (e.g., Wood vs Metal != Glass vs Concrete),
//! computing SI effective mass, relative normal/tangential velocity, incidence angle, kinetic energy,
//! normal impulse, and structural outcome (`Rebound`, `Slide`, `PlasticDent`, `Crack`, `FractureShatter`).

use crate::materials::{
    ImpactEffectProfile, MaterialInteraction, MaterialInteractionMatrix, MaterialKind,
    PhysicalMaterial,
};
use engine_core::material::Material;
use engine_core::world::EntityId;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImpactOutcome {
    /// Clean elastic/semi-elastic bounce with no permanent damage.
    Rebound,
    /// Glancing / tangential contact dominated by sliding friction.
    Slide,
    /// Ductile surface dent / plastic deformation (e.g., steel/aluminum).
    PlasticDent,
    /// Surface cracking / splintering (e.g., concrete, brick, wood).
    Crack,
    /// Brittle fracture / shattering into fragments (e.g., glass, ceramic).
    FractureShatter,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactInput {
    pub entity_a: Option<EntityId>,
    pub entity_b: Option<EntityId>,
    pub mass_a_kg: f32,
    pub mass_b_kg: f32, // <= 0.0 means static / infinite mass
    pub vel_a: Vec3,
    pub vel_b: Vec3,
    pub contact_point: Vec3,
    pub contact_normal: Vec3,
    pub material_a: MaterialKind,
    pub material_b: MaterialKind,
    pub existing_damage_a: f32, // 0.0..=1.0
    #[serde(default)]
    pub existing_damage_b: f32, // 0.0..=1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactReport {
    pub entity_a: Option<EntityId>,
    pub entity_b: Option<EntityId>,
    pub contact_point: Vec3,
    pub contact_normal: Vec3,
    pub effective_mass_kg: f32,
    pub normal_speed_m_s: f32,
    pub tangential_speed_m_s: f32,
    pub incidence_angle_deg: f32,
    pub kinetic_energy_j: f32,
    pub absorbed_energy_j: f32,
    pub normal_impulse_n_s: f32,
    pub outcome_a: ImpactOutcome,
    pub outcome_b: ImpactOutcome,
    pub damage_delta_a: f32,
    pub damage_delta_b: f32,
    pub effect_profile: ImpactEffectProfile,
    pub audio_tag: String,
    pub combined_friction: f32,
    pub combined_restitution: f32,
}

/// Returns every dynamic entity side classified for fracture by this contact report.
/// Both bodies can fracture in one impact, so callers must not treat it as a single target.
pub fn shattered_entity_ids(report: &ImpactReport) -> Vec<EntityId> {
    [
        (report.entity_a, report.outcome_a),
        (report.entity_b, report.outcome_b),
    ]
    .into_iter()
    .filter_map(|(entity, outcome)| {
        if outcome == ImpactOutcome::FractureShatter {
            entity
        } else {
            None
        }
    })
    .collect()
}

/// Evaluates an SI impact event using pairwise material interaction rules.
pub fn analyze_impact(input: &ImpactInput) -> ImpactReport {
    let mat_a = PhysicalMaterial::preset(input.material_a);
    let mat_b = PhysicalMaterial::preset(input.material_b);
    let pair = MaterialInteractionMatrix::default().resolve(input.material_a, input.material_b);
    analyze_impact_with_profiles(input, mat_a, mat_b, pair)
}

/// Evaluates a contact using editor-authored material overrides plus the shared SI pair rules.
pub fn analyze_impact_with_core_materials(
    input: &ImpactInput,
    material_a: &Material,
    material_b: &Material,
) -> ImpactReport {
    analyze_impact_with_core_materials_and_matrix(
        input,
        material_a,
        material_b,
        &MaterialInteractionMatrix::default(),
    )
}

/// Evaluates a contact with editor-authored materials and the world's authored pair matrix.
pub fn analyze_impact_with_core_materials_and_matrix(
    input: &ImpactInput,
    material_a: &Material,
    material_b: &Material,
    matrix: &MaterialInteractionMatrix,
) -> ImpactReport {
    let mat_a = PhysicalMaterial::from_core_material(material_a);
    let mat_b = PhysicalMaterial::from_core_material(material_b);
    let kind_a = MaterialKind::from_core_material(material_a).unwrap_or(input.material_a);
    let kind_b = MaterialKind::from_core_material(material_b).unwrap_or(input.material_b);
    let resolved = matrix.resolve(kind_a, kind_b);
    let has_authored_pair = matrix.has_override(kind_a, kind_b);
    let pair = MaterialInteraction {
        static_friction: if has_authored_pair {
            resolved.static_friction
        } else {
            (mat_a.static_friction * mat_b.static_friction).sqrt()
        },
        dynamic_friction: if has_authored_pair {
            resolved.dynamic_friction
        } else {
            (mat_a.dynamic_friction * mat_b.dynamic_friction).sqrt()
        },
        restitution: if has_authored_pair {
            resolved.restitution
        } else {
            mat_a.restitution.max(mat_b.restitution) * 0.5
                + (mat_a.restitution * mat_b.restitution).sqrt() * 0.5
        },
        rolling_resistance: resolved.rolling_resistance,
        // Project-authored pair absorption is an exact interaction coefficient; calibrated
        // engine defaults continue to defer to the two materials' structural profiles.
        impact_absorption: if matrix.has_authored_override(kind_a, kind_b) {
            resolved.impact_absorption
        } else {
            (mat_a.energy_absorption + mat_b.energy_absorption) * 0.5
        },
        effect: resolved.effect,
    };
    analyze_impact_with_profiles(input, mat_a, mat_b, pair)
}

fn analyze_impact_with_profiles(
    input: &ImpactInput,
    mat_a: PhysicalMaterial,
    mat_b: PhysicalMaterial,
    pair: MaterialInteraction,
) -> ImpactReport {
    let n = if input.contact_normal.is_finite() {
        input.contact_normal.normalize_or_zero()
    } else {
        Vec3::Y
    };
    let n = if n.length_squared() < 1e-6 {
        Vec3::Y
    } else {
        n
    };

    let va = if input.vel_a.is_finite() {
        input.vel_a
    } else {
        Vec3::ZERO
    };
    let vb = if input.vel_b.is_finite() {
        input.vel_b
    } else {
        Vec3::ZERO
    };
    let rel_vel = va - vb;
    let vn = rel_vel.dot(n).abs();
    let vt_vec = rel_vel - n * rel_vel.dot(n);
    let vt = vt_vec.length();
    let speed = rel_vel.length().max(1e-6);
    let incidence_angle_deg = (vn / speed).clamp(0.0, 1.0).acos().to_degrees();

    let inv_ma = if input.mass_a_kg.is_finite() && input.mass_a_kg > 0.0 {
        1.0 / input.mass_a_kg
    } else {
        0.0
    };
    let inv_mb = if input.mass_b_kg.is_finite() && input.mass_b_kg > 0.0 {
        1.0 / input.mass_b_kg
    } else {
        0.0
    };
    let inv_sum = inv_ma + inv_mb;
    let eff_mass = if inv_sum > 1e-9 { 1.0 / inv_sum } else { 0.0 };

    let ke_j = 0.5 * eff_mass * vn * vn;
    let absorbed_energy_j = ke_j * pair.impact_absorption.clamp(0.0, 1.0);
    let classification_energy_j = ke_j + absorbed_energy_j * 0.25;
    let impulse = (1.0 + pair.restitution) * eff_mass * vn;

    let classify = |mat: &PhysicalMaterial, existing_dmg: f32| -> (ImpactOutcome, f32) {
        let strength_scale = (1.0 - existing_dmg.clamp(0.0, 0.9)).max(0.1);
        let eff_fracture = (mat.fracture_energy_j * strength_scale).max(1.0);
        if vn < 0.25 && vt > 0.5 {
            return (ImpactOutcome::Slide, 0.0);
        }
        if classification_energy_j >= eff_fracture {
            let dmg = (classification_energy_j / eff_fracture).clamp(0.25, 1.0);
            if mat.brittleness >= 0.72 {
                (ImpactOutcome::FractureShatter, dmg)
            } else if mat.brittleness >= 0.35 {
                (ImpactOutcome::Crack, dmg * 0.75)
            } else {
                (ImpactOutcome::PlasticDent, dmg * 0.45)
            }
        } else if mat.brittleness < 0.35
            && classification_energy_j
                >= (mat.yield_strength_mpa * 0.02).clamp(0.5, eff_fracture * 0.75)
        {
            let dmg = (classification_energy_j / eff_fracture * 0.45).clamp(0.01, 0.45);
            (ImpactOutcome::PlasticDent, dmg)
        } else if classification_energy_j >= eff_fracture * 0.35 {
            let dmg = (classification_energy_j / eff_fracture) * 0.35;
            if mat.brittleness < 0.35 {
                (ImpactOutcome::PlasticDent, dmg)
            } else {
                (ImpactOutcome::Crack, dmg)
            }
        } else if vt > vn * 1.8 {
            (ImpactOutcome::Slide, 0.0)
        } else {
            (ImpactOutcome::Rebound, 0.0)
        }
    };

    let (outcome_a, damage_delta_a) = classify(&mat_a, input.existing_damage_a);
    let (outcome_b, damage_delta_b) = classify(&mat_b, input.existing_damage_b);

    let primary_fx = if mat_a.brittleness >= mat_b.brittleness {
        mat_a.effect_profile
    } else {
        mat_b.effect_profile
    };
    let audio_tag = format!("impact_{:?}_{:?}", input.material_a, input.material_b).to_lowercase();

    ImpactReport {
        entity_a: input.entity_a,
        entity_b: input.entity_b,
        contact_point: input.contact_point,
        contact_normal: n,
        effective_mass_kg: eff_mass,
        normal_speed_m_s: vn,
        tangential_speed_m_s: vt,
        incidence_angle_deg,
        kinetic_energy_j: ke_j,
        absorbed_energy_j,
        normal_impulse_n_s: impulse,
        outcome_a,
        outcome_b,
        damage_delta_a,
        damage_delta_b,
        effect_profile: primary_fx,
        audio_tag,
        combined_friction: pair.dynamic_friction,
        combined_restitution: pair.restitution,
    }
}

/// Ring-buffer impact & diagnostic recorder for the Physics Editor (§12).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactRecorder {
    pub max_records: usize,
    pub records: VecDeque<ImpactReport>,
}

impl Default for ImpactRecorder {
    fn default() -> Self {
        Self::new(64)
    }
}

impl ImpactRecorder {
    pub fn new(max_records: usize) -> Self {
        Self {
            max_records: max_records.max(16),
            records: VecDeque::with_capacity(max_records.max(16)),
        }
    }

    pub fn push(&mut self, report: ImpactReport) {
        if self.records.len() >= self.max_records {
            self.records.pop_front();
        }
        self.records.push_back(report);
    }

    pub fn clear(&mut self) {
        self.records.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fracture_dispatch_includes_both_entities_when_both_sides_shatter() {
        let a = EntityId::new_v4();
        let b = EntityId::new_v4();
        let report = ImpactReport {
            entity_a: Some(a),
            entity_b: Some(b),
            contact_point: Vec3::ZERO,
            contact_normal: Vec3::Y,
            effective_mass_kg: 1.0,
            normal_speed_m_s: 1.0,
            tangential_speed_m_s: 0.0,
            incidence_angle_deg: 0.0,
            kinetic_energy_j: 1.0,
            absorbed_energy_j: 1.0,
            normal_impulse_n_s: 1.0,
            outcome_a: ImpactOutcome::FractureShatter,
            outcome_b: ImpactOutcome::FractureShatter,
            damage_delta_a: 1.0,
            damage_delta_b: 1.0,
            effect_profile: ImpactEffectProfile::GlassShatter,
            audio_tag: "impact_glass_glass".into(),
            combined_friction: 0.0,
            combined_restitution: 0.0,
        };

        let mut targets = shattered_entity_ids(&report);
        targets.sort_unstable();
        let mut expected = vec![a, b];
        expected.sort_unstable();
        assert_eq!(targets, expected);
    }

    #[test]
    fn test_glass_vs_concrete_shatters_while_steel_vs_wood_differs() {
        let glass_hit = analyze_impact(&ImpactInput {
            entity_a: None,
            entity_b: None,
            mass_a_kg: 5.0,
            mass_b_kg: 0.0, // static concrete wall
            vel_a: Vec3::new(0.0, -8.0, 0.0),
            vel_b: Vec3::ZERO,
            contact_point: Vec3::ZERO,
            contact_normal: Vec3::Y,
            material_a: MaterialKind::Glass,
            material_b: MaterialKind::Concrete,
            existing_damage_a: 0.0,
            existing_damage_b: 0.0,
        });
        assert_eq!(glass_hit.outcome_a, ImpactOutcome::FractureShatter);
        assert_eq!(glass_hit.effect_profile, ImpactEffectProfile::GlassShatter);
        assert!((glass_hit.kinetic_energy_j - 160.0).abs() < 1e-2);

        let steel_hit = analyze_impact(&ImpactInput {
            entity_a: None,
            entity_b: None,
            mass_a_kg: 5.0,
            mass_b_kg: 10.0,
            vel_a: Vec3::new(0.0, -4.0, 0.0),
            vel_b: Vec3::ZERO,
            contact_point: Vec3::ZERO,
            contact_normal: Vec3::Y,
            material_a: MaterialKind::Steel,
            material_b: MaterialKind::WoodHard,
            existing_damage_a: 0.0,
            existing_damage_b: 0.0,
        });
        assert_ne!(steel_hit.outcome_a, ImpactOutcome::FractureShatter);
        assert_ne!(steel_hit.audio_tag, glass_hit.audio_tag);
    }

    #[test]
    fn authored_interaction_matrix_drives_impact_friction_restitution_and_absorption() {
        use crate::materials::MaterialInteraction;
        use engine_core::material::{Material, PhysicalSurfaceType};

        let input = ImpactInput {
            entity_a: None,
            entity_b: None,
            mass_a_kg: 2.0,
            mass_b_kg: 0.0,
            vel_a: Vec3::new(0.0, -4.0, 0.0),
            vel_b: Vec3::ZERO,
            contact_point: Vec3::ZERO,
            contact_normal: Vec3::Y,
            material_a: MaterialKind::Steel,
            material_b: MaterialKind::Stone,
            existing_damage_a: 0.0,
            existing_damage_b: 0.0,
        };
        let steel = Material::preset("steel", PhysicalSurfaceType::Metal);
        let stone = Material::preset("stone", PhysicalSurfaceType::Rock);
        let mut matrix = MaterialInteractionMatrix::default();
        matrix.set_override(
            MaterialKind::Steel,
            MaterialKind::Stone,
            MaterialInteraction {
                static_friction: 0.2,
                dynamic_friction: 0.17,
                restitution: 0.11,
                rolling_resistance: 0.02,
                impact_absorption: 0.9,
                effect: ImpactEffectProfile::StoneDust,
            },
        );

        let report = analyze_impact_with_core_materials_and_matrix(&input, &steel, &stone, &matrix);
        assert_eq!(report.combined_friction, 0.17);
        assert_eq!(report.combined_restitution, 0.11);
        assert!(report.absorbed_energy_j > 0.0);
    }

    #[test]
    fn editor_authored_fracture_energy_changes_impact_outcome() {
        use engine_core::material::{Material, PhysicalSurfaceType};

        let input = ImpactInput {
            entity_a: None,
            entity_b: None,
            mass_a_kg: 1.0,
            mass_b_kg: 0.0,
            vel_a: Vec3::new(0.0, -6.0, 0.0),
            vel_b: Vec3::ZERO,
            contact_point: Vec3::ZERO,
            contact_normal: Vec3::Y,
            material_a: MaterialKind::Glass,
            material_b: MaterialKind::Concrete,
            existing_damage_a: 0.0,
            existing_damage_b: 0.0,
        };
        let default_glass = Material::preset("default_glass", PhysicalSurfaceType::Glass);
        let concrete = Material::preset("concrete", PhysicalSurfaceType::Rock);
        let default_report = analyze_impact_with_core_materials(&input, &default_glass, &concrete);

        let mut fragile_glass = default_glass.clone();
        fragile_glass.structural.fracture_energy_j = 12.0;
        fragile_glass.structural.brittleness = 1.0;
        fragile_glass.structural.energy_absorption = 0.8;
        let tuned_report = analyze_impact_with_core_materials(&input, &fragile_glass, &concrete);

        assert_eq!(default_report.outcome_a, ImpactOutcome::Crack);
        assert_eq!(tuned_report.outcome_a, ImpactOutcome::FractureShatter);
        assert!(tuned_report.absorbed_energy_j > default_report.absorbed_energy_j);
    }

    #[test]
    fn editor_authored_yield_strength_controls_ductile_denting() {
        use engine_core::material::{Material, PhysicalSurfaceType};

        let input = ImpactInput {
            entity_a: None,
            entity_b: None,
            mass_a_kg: 1.0,
            mass_b_kg: 0.0,
            vel_a: Vec3::new(0.0, -2.0, 0.0),
            vel_b: Vec3::ZERO,
            contact_point: Vec3::ZERO,
            contact_normal: Vec3::Y,
            material_a: MaterialKind::Steel,
            material_b: MaterialKind::Concrete,
            existing_damage_a: 0.0,
            existing_damage_b: 0.0,
        };
        let default_steel = Material::preset("steel", PhysicalSurfaceType::Metal);
        let rock = Material::preset("rock", PhysicalSurfaceType::Rock);
        let default_report = analyze_impact_with_core_materials(&input, &default_steel, &rock);
        let mut soft_steel = default_steel.clone();
        soft_steel.structural.yield_strength_mpa = 10.0;
        let softened_report = analyze_impact_with_core_materials(&input, &soft_steel, &rock);

        assert_eq!(default_report.outcome_a, ImpactOutcome::Rebound);
        assert_eq!(softened_report.outcome_a, ImpactOutcome::PlasticDent);
    }

    #[test]
    fn vehicle_and_material_interaction_matrix_differentiate_impacts() {
        let matrix = MaterialInteractionMatrix::default();
        let dry = matrix.resolve(MaterialKind::Rubber, MaterialKind::Asphalt);
        let wet = matrix.resolve(MaterialKind::Rubber, MaterialKind::AsphaltWet);
        assert!(
            dry.dynamic_friction > wet.dynamic_friction,
            "wet asphalt must reduce rubber grip"
        );

        // High-speed Metal vs Glass -> Glass shatters
        let glass_hit = analyze_impact(&ImpactInput {
            entity_a: None,
            entity_b: None,
            mass_a_kg: 1200.0,
            mass_b_kg: 8.0,
            vel_a: Vec3::new(0.0, 0.0, 14.0),
            vel_b: Vec3::ZERO,
            contact_point: Vec3::ZERO,
            contact_normal: Vec3::NEG_Z,
            material_a: MaterialKind::Steel,
            material_b: MaterialKind::Glass,
            existing_damage_a: 0.0,
            existing_damage_b: 0.0,
        });
        assert_eq!(glass_hit.outcome_b, ImpactOutcome::FractureShatter);
        assert!(glass_hit.kinetic_energy_j > 500.0);

        // Vehicle (1300kg Steel, 12m/s) vs Concrete wall -> significant kinetic energy & vehicle damage
        let wall_hit = analyze_impact(&ImpactInput {
            entity_a: None,
            entity_b: None,
            mass_a_kg: 1300.0,
            mass_b_kg: 0.0,
            vel_a: Vec3::new(0.0, 0.0, 12.0),
            vel_b: Vec3::ZERO,
            contact_point: Vec3::ZERO,
            contact_normal: Vec3::NEG_Z,
            material_a: MaterialKind::Steel,
            material_b: MaterialKind::Concrete,
            existing_damage_a: 0.0,
            existing_damage_b: 0.0,
        });
        assert!(wall_hit.kinetic_energy_j > 50_000.0);
        assert!(wall_hit.normal_impulse_n_s > 10_000.0);
    }
}
