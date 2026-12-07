//! Advanced Impact Physics Analysis & Debug Telemetry Recorder (`engine_physics::impact`).
//!
//! Differentiates physical consequences by material pair (e.g., Wood vs Metal != Glass vs Concrete),
//! computing SI effective mass, relative normal/tangential velocity, incidence angle, kinetic energy,
//! normal impulse, and structural outcome (`Rebound`, `Slide`, `PlasticDent`, `Crack`, `FractureShatter`).

use crate::materials::{ImpactEffectProfile, MaterialInteractionMatrix, MaterialKind, PhysicalMaterial};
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

/// Evaluates an SI impact event using pairwise material interaction rules.
pub fn analyze_impact(input: &ImpactInput) -> ImpactReport {
    let mat_a = PhysicalMaterial::preset(input.material_a);
    let mat_b = PhysicalMaterial::preset(input.material_b);
    let pair = MaterialInteractionMatrix::default().resolve(input.material_a, input.material_b);

    let n = if input.contact_normal.is_finite() {
        input.contact_normal.normalize_or_zero()
    } else {
        Vec3::Y
    };
    let n = if n.length_squared() < 1e-6 { Vec3::Y } else { n };

    let va = if input.vel_a.is_finite() { input.vel_a } else { Vec3::ZERO };
    let vb = if input.vel_b.is_finite() { input.vel_b } else { Vec3::ZERO };
    let rel_vel = va - vb;
    let vn = rel_vel.dot(n).abs();
    let vt_vec = rel_vel - n * rel_vel.dot(n);
    let vt = vt_vec.length();
    let speed = rel_vel.length().max(1e-6);
    let incidence_angle_deg = (vn / speed).clamp(0.0, 1.0).acos().to_degrees();

    let inv_ma = if input.mass_a_kg.is_finite() && input.mass_a_kg > 0.0 { 1.0 / input.mass_a_kg } else { 0.0 };
    let inv_mb = if input.mass_b_kg.is_finite() && input.mass_b_kg > 0.0 { 1.0 / input.mass_b_kg } else { 0.0 };
    let inv_sum = inv_ma + inv_mb;
    let eff_mass = if inv_sum > 1e-9 { 1.0 / inv_sum } else { 0.0 };

    let ke_j = 0.5 * eff_mass * vn * vn;
    let impulse = (1.0 + pair.restitution) * eff_mass * vn;

    let classify = |mat: &PhysicalMaterial, existing_dmg: f32| -> (ImpactOutcome, f32) {
        let strength_scale = (1.0 - existing_dmg.clamp(0.0, 0.9)).max(0.1);
        let eff_fracture = (mat.fracture_energy_j * strength_scale).max(1.0);
        if vn < 0.25 && vt > 0.5 {
            return (ImpactOutcome::Slide, 0.0);
        }
        if ke_j >= eff_fracture {
            let dmg = (ke_j / eff_fracture).clamp(0.25, 1.0);
            if mat.brittleness >= 0.72 {
                (ImpactOutcome::FractureShatter, dmg)
            } else if mat.brittleness >= 0.35 {
                (ImpactOutcome::Crack, dmg * 0.75)
            } else {
                (ImpactOutcome::PlasticDent, dmg * 0.45)
            }
        } else if ke_j >= eff_fracture * 0.35 {
            let dmg = (ke_j / eff_fracture) * 0.35;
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
    let (outcome_b, damage_delta_b) = if input.mass_b_kg > 0.0 {
        classify(&mat_b, 0.0)
    } else {
        (ImpactOutcome::Rebound, 0.0)
    };

    let primary_fx = if mat_a.brittleness >= mat_b.brittleness {
        mat_a.effect_profile
    } else {
        mat_b.effect_profile
    };
    let audio_tag = format!(
        "impact_{:?}_{:?}",
        input.material_a, input.material_b
    )
    .to_lowercase();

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
        });
        assert_ne!(steel_hit.outcome_a, ImpactOutcome::FractureShatter);
        assert_ne!(steel_hit.audio_tag, glass_hit.audio_tag);
    }
}
