//! Declarative Physics Prefabs (RON + JSON + Validation) & Physics Laboratory Scenarios (`engine_physics::prefab`).

use crate::materials::{compute_shape_volume_m3, MaterialKind, PhysicalMaterial};
use crate::{BodyKind, ColliderShapeDesc, PhysicsLayer, RigidBodyDesc};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

pub const PHYSICS_PREFAB_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicsPrefab {
    pub version: u32,
    pub name: String,
    pub body_kind: BodyKind,
    pub shape: ColliderShapeDesc,
    pub material: MaterialKind,
    /// Optional explicit mass override (if `None`, auto-computed from `volume_m3 * material.density_kg_m3`).
    pub mass_override_kg: Option<f32>,
    pub ccd_enabled: bool,
    pub destructible: bool,
    pub layer: PhysicsLayer,
}

impl PhysicsPrefab {
    pub fn validate(&self) -> Result<()> {
        if self.version == 0 || self.version > PHYSICS_PREFAB_VERSION {
            bail!("Unsupported PhysicsPrefab version {}", self.version);
        }
        if self.name.trim().is_empty() {
            bail!("PhysicsPrefab name cannot be empty");
        }
        if let Some(m) = self.mass_override_kg {
            if !m.is_finite() || m <= 0.0 {
                bail!("Invalid mass_override_kg {} in '{}'", m, self.name);
            }
        }
        let vol = compute_shape_volume_m3(&self.shape);
        if !vol.is_finite() || vol <= 1e-6 {
            bail!("Degenerate collider volume in '{}'", self.name);
        }
        Ok(())
    }

    pub fn resolved_mass_kg(&self) -> f32 {
        self.mass_override_kg.unwrap_or_else(|| {
            let vol = compute_shape_volume_m3(&self.shape);
            let pm = PhysicalMaterial::preset(self.material);
            (vol * pm.density_kg_m3).max(0.05)
        })
    }

    pub fn to_rigid_body_desc(&self) -> RigidBodyDesc {
        let pm = PhysicalMaterial::preset(self.material);
        RigidBodyDesc {
            kind: self.body_kind,
            shape: self.shape.clone(),
            mass: self.resolved_mass_kg(),
            friction: pm.dynamic_friction,
            restitution: pm.restitution,
            contact_force_threshold_n: 100.0,
            linear_damping: pm.damping,
            angular_damping: pm.damping,
            gravity_scale: 1.0,
            ccd_enabled: self.ccd_enabled,
            is_sensor: false,
            lock_rotations: false,
            lock_translations: false,
            layer: self.layer,
        }
    }

    pub fn to_ron(&self) -> Result<String> {
        Ok(ron::ser::to_string_pretty(
            self,
            ron::ser::PrettyConfig::default(),
        )?)
    }

    pub fn from_ron(text: &str) -> Result<Self> {
        let p: Self = ron::from_str(text)?;
        p.validate()?;
        Ok(p)
    }

    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    pub fn from_json(text: &str) -> Result<Self> {
        let p: Self = serde_json::from_str(text)?;
        p.validate()?;
        Ok(p)
    }

    /// Standard Physics Prefab catalog (auto-derives mass, friction, restitution from SI materials!).
    pub fn builtin_catalog() -> Vec<Self> {
        vec![
            Self {
                version: PHYSICS_PREFAB_VERSION,
                name: "WoodenCrate".into(),
                body_kind: BodyKind::Dynamic,
                shape: ColliderShapeDesc::Box {
                    half_extents: [0.45, 0.45, 0.45],
                },
                material: MaterialKind::WoodLight,
                mass_override_kg: Some(25.0),
                ccd_enabled: false,
                destructible: true,
                layer: PhysicsLayer::Default,
            },
            Self {
                version: PHYSICS_PREFAB_VERSION,
                name: "GlassPane".into(),
                body_kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [1.0, 1.0, 0.02],
                },
                material: MaterialKind::Glass,
                mass_override_kg: None,
                ccd_enabled: false,
                destructible: true,
                layer: PhysicsLayer::Default,
            },
            Self {
                version: PHYSICS_PREFAB_VERSION,
                name: "MetalBarrel".into(),
                body_kind: BodyKind::Dynamic,
                shape: ColliderShapeDesc::CylinderY {
                    half_height: 0.45,
                    radius: 0.28,
                },
                material: MaterialKind::Steel,
                mass_override_kg: Some(45.0),
                ccd_enabled: false,
                destructible: false,
                layer: PhysicsLayer::Default,
            },
            Self {
                version: PHYSICS_PREFAB_VERSION,
                name: "HighSpeedProjectile".into(),
                body_kind: BodyKind::Dynamic,
                shape: ColliderShapeDesc::Sphere { radius: 0.08 },
                material: MaterialKind::Steel,
                mass_override_kg: Some(2.0),
                ccd_enabled: true,
                destructible: false,
                layer: PhysicsLayer::Projectile,
            },
            Self {
                version: PHYSICS_PREFAB_VERSION,
                name: "FloatingBuoy".into(),
                body_kind: BodyKind::Dynamic,
                shape: ColliderShapeDesc::Sphere { radius: 0.40 },
                material: MaterialKind::WoodLight,
                mass_override_kg: None,
                ccd_enabled: false,
                destructible: false,
                layer: PhysicsLayer::Default,
            },
            Self {
                version: PHYSICS_PREFAB_VERSION,
                name: "DestructibleBrickWall".into(),
                body_kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [2.0, 1.2, 0.15],
                },
                material: MaterialKind::Brick,
                mass_override_kg: None,
                ccd_enabled: false,
                destructible: true,
                layer: PhysicsLayer::Default,
            },
        ]
    }
}

/// Reproducible Physics Laboratory scenario identifiers backed by the real Rapier3D solver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicsLabScenario {
    FreeFall,
    MassIndependence,
    InclinedPlaneFriction,
    ElasticBounce,
    MomentumTransfer,
    StackedTower,
    HighSpeedCcd,
    DestructibleGlassImpact,
    ArchimedesBuoyancy,
    Stress1000Bodies,
}
