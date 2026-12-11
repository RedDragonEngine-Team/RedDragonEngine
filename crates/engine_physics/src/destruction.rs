//! Impact Energy Transfer, Structural Damage Foundation, Momentum-Preserving Fracture & Debris Budget (`engine_physics::destruction`).

use crate::materials::{MaterialInteractionMatrix, MaterialKind, PhysicalMaterial};
use engine_core::world::EntityId;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImpactSeverity {
    Touch,
    LightBump,
    HeavyImpact,
    StructuralBreak,
}

/// Complete physical impact analysis derived from masses, relative velocity, and materials.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ImpactAnalysis {
    pub effective_mass_kg: f32,
    pub normal_speed_m_s: f32,
    pub impulse_n_s: f32,
    pub kinetic_energy_j: f32,
    pub absorbed_energy_j: f32,
    pub severity: ImpactSeverity,
}

impl ImpactAnalysis {
    /// Computes physical impact energy & severity using reduced (effective) mass and material properties.
    /// Pass `mass_b = None` for static world surfaces (infinite mass).
    #[allow(clippy::too_many_arguments)]
    pub fn compute(
        mass_a: f32,
        vel_a: Vec3,
        mat_a: MaterialKind,
        mass_b: Option<f32>,
        vel_b: Vec3,
        mat_b: MaterialKind,
        contact_normal: Vec3,
        matrix: &MaterialInteractionMatrix,
    ) -> Self {
        let n = contact_normal.normalize_or_zero();
        let rel_v = vel_a - vel_b;
        let normal_speed = rel_v.dot(n).abs();
        let m_a = mass_a.max(1e-4);
        let m_eff = match mass_b {
            Some(m_b) if m_b > 1e-4 => (m_a * m_b) / (m_a + m_b),
            _ => m_a,
        };
        let inter = matrix.resolve(mat_a, mat_b);
        let impulse = m_eff * (1.0 + inter.restitution) * normal_speed;
        let kinetic_j = 0.5 * m_eff * normal_speed * normal_speed;
        let absorbed_j = kinetic_j * inter.impact_absorption.clamp(0.05, 1.0);

        let prop_a = PhysicalMaterial::preset(mat_a);
        let severity = if absorbed_j >= prop_a.fracture_energy_j && prop_a.fracture_energy_j > 0.0 {
            ImpactSeverity::StructuralBreak
        } else if absorbed_j >= prop_a.fracture_energy_j * 0.35 {
            ImpactSeverity::HeavyImpact
        } else if normal_speed >= 0.8 {
            ImpactSeverity::LightBump
        } else {
            ImpactSeverity::Touch
        };

        Self {
            effective_mass_kg: m_eff,
            normal_speed_m_s: normal_speed,
            impulse_n_s: impulse,
            kinetic_energy_j: kinetic_j,
            absorbed_energy_j: absorbed_j,
            severity,
        }
    }
}

/// General-purpose physical damage state (decoupled from gameplay HP!).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DamageableState {
    pub material: MaterialKind,
    pub integrity: f32, // 1.0 = intact, 0.0 = fractured
    pub deformation_threshold_j: f32,
    pub fracture_threshold_j: f32,
    pub accumulated_energy_j: f32,
    pub deformed: bool,
    pub fractured: bool,
    pub damage_scale: f32, // 1.0 = realistic, >1.0 = arcade
}

impl DamageableState {
    pub fn for_material(material: MaterialKind) -> Self {
        let pm = PhysicalMaterial::preset(material);
        let frac = pm.fracture_energy_j.max(10.0);
        Self {
            material,
            integrity: 1.0,
            deformation_threshold_j: frac * 0.25,
            fracture_threshold_j: frac,
            accumulated_energy_j: 0.0,
            deformed: false,
            fractured: false,
            damage_scale: 1.0,
        }
    }

    /// Applies an `ImpactAnalysis` and returns `true` on the exact frame the object fractures!
    pub fn apply_impact(&mut self, impact: &ImpactAnalysis) -> bool {
        if self.fractured {
            return false;
        }
        let eff_j = impact.absorbed_energy_j * self.damage_scale;
        if eff_j < self.deformation_threshold_j * 0.25 {
            return false;
        }
        self.accumulated_energy_j += eff_j;
        if self.accumulated_energy_j >= self.deformation_threshold_j {
            self.deformed = true;
        }
        self.integrity =
            (1.0 - self.accumulated_energy_j / self.fracture_threshold_j).clamp(0.0, 1.0);
        if self.integrity <= 0.0 {
            self.fractured = true;
            return true;
        }
        false
    }

    pub fn repair(&mut self, amount_0_to_1: f32) {
        if !self.fractured {
            self.integrity = (self.integrity + amount_0_to_1.max(0.0)).clamp(0.0, 1.0);
            self.accumulated_energy_j = (1.0 - self.integrity) * self.fracture_threshold_j;
            if self.integrity > 0.75 {
                self.deformed = false;
            }
        }
    }
}

/// Single fractured sub-piece ready to be spawned as a simplified dynamic rigid body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FractureFragment {
    pub local_offset: Vec3,
    pub half_extents: Vec3,
    pub mass_kg: f32,
    pub linear_velocity: Vec3,
}

/// Subdivides a box of `half_extents`, `total_mass_kg`, and `parent_vel` into `nx * ny * nz` fragments
/// while strictly conserving **total mass** (`Σ m_i == M`) and **linear momentum** (`Σ m_i v_i == M v`,
/// ZERO artificial energy creation!).
pub fn fracture_box_preserving_momentum(
    half_extents: Vec3,
    total_mass_kg: f32,
    parent_vel: Vec3,
    subdivisions: [u32; 3],
) -> Vec<FractureFragment> {
    let nx = subdivisions[0].max(1);
    let ny = subdivisions[1].max(1);
    let nz = subdivisions[2].max(1);
    let count = (nx * ny * nz) as usize;
    let frag_mass = total_mass_kg.max(0.01) / count as f32;
    let frag_half = Vec3::new(
        half_extents.x / nx as f32,
        half_extents.y / ny as f32,
        half_extents.z / nz as f32,
    );

    let mut out = Vec::with_capacity(count);
    for ix in 0..nx {
        for iy in 0..ny {
            for iz in 0..nz {
                let ox = -half_extents.x + frag_half.x * (2.0 * ix as f32 + 1.0);
                let oy = -half_extents.y + frag_half.y * (2.0 * iy as f32 + 1.0);
                let oz = -half_extents.z + frag_half.z * (2.0 * iz as f32 + 1.0);
                out.push(FractureFragment {
                    local_offset: Vec3::new(ox, oy, oz),
                    half_extents: frag_half * 0.96, // slight clearance prevents initial interpenetration pop!
                    mass_kg: frag_mass,
                    linear_velocity: parent_vel,
                });
            }
        }
    }
    out
}

/// Enforces hard fragment budgets, lifetimes, and FIFO/distance eviction so destruction
/// never floods the Rapier3D solver with thousands of unbounded rigid bodies.
#[derive(Debug, Clone)]
pub struct DebrisBudgetManager {
    pub max_active_fragments: usize,
    pub default_lifetime_s: f32,
    active: VecDeque<(EntityId, f32)>, // (entity, remaining_life_s)
}

impl Default for DebrisBudgetManager {
    fn default() -> Self {
        Self {
            max_active_fragments: 128,
            default_lifetime_s: 12.0,
            active: VecDeque::new(),
        }
    }
}

impl DebrisBudgetManager {
    pub fn new(max_active_fragments: usize, default_lifetime_s: f32) -> Self {
        Self {
            max_active_fragments: max_active_fragments.max(1),
            default_lifetime_s: default_lifetime_s.max(0.1),
            active: VecDeque::new(),
        }
    }

    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Registers a new debris fragment and returns any evicted oldest `EntityId` if budget was exceeded.
    pub fn register_fragment(&mut self, id: EntityId) -> Option<EntityId> {
        let evicted = if self.active.len() >= self.max_active_fragments.max(1) {
            self.active.pop_front().map(|(old_id, _)| old_id)
        } else {
            None
        };
        self.active.push_back((id, self.default_lifetime_s));
        evicted
    }

    /// Advances debris lifetimes by `dt` and returns expired `EntityId`s to remove cleanly.
    pub fn tick(&mut self, dt: f32) -> Vec<EntityId> {
        let mut expired = Vec::new();
        let mut keep = VecDeque::with_capacity(self.active.len());
        while let Some((id, life)) = self.active.pop_front() {
            let rem = life - dt.max(0.0);
            if rem <= 0.0 {
                expired.push(id);
            } else {
                keep.push_back((id, rem));
            }
        }
        self.active = keep;
        expired
    }
}
