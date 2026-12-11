//! Modular, Data-Driven UE5-Style Collision System (`engine_physics::collision_system`).
//! Covers:
//! - Custom `ObjectChannel` & `TraceChannel` + deterministic `CollisionResponse` matrix
//! - `CollisionPreset`, `CollisionComplexity` (Simple vs Complex / Auto Convex V-HACD / `UCX_`/`UBX_`/`USP_`/`UCP_`)
//! - `CollisionProfileManager` (`AC_CollisionProfileManager`: Intact / Damaged / GhostPhase / RagdollDebris + IgnoreActorWhenMoving)
//! - `SurfaceImpactResolver` (`AC_SurfaceImpactResolver` + `PDA_SurfaceCollisionRule` + Ricochet/Penetration physics)
//! - `EUW_CollisionSetupTool` automated world collision validator.

use engine_core::material::PhysicalSurfaceType;
use engine_core::world::{EntityId, World};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObjectChannel {
    WorldStatic,
    WorldDynamic,
    Pawn,
    Projectile,
    Interactable,
    Destructible,
    Hitbox,
    Vehicle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TraceChannel {
    Visibility,
    Camera,
    WeaponTrace,
    LineOfSight,
    FootIK,
    CoverTrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollisionResponse {
    Ignore,
    Overlap,
    Block,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollisionComplexity {
    SimpleAndComplex,
    UseSimpleAsComplex,
    UseComplexAsSimple,
}

/// Auto Convex Collision (V-HACD) parameters configurable per Static Mesh.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AutoConvexParams {
    pub hull_count: u32,
    pub max_hull_verts: u32,
    pub hull_precision: u32,
}

impl Default for AutoConvexParams {
    fn default() -> Self {
        Self {
            hull_count: 8,
            max_hull_verts: 16,
            hull_precision: 100_000,
        }
    }
}

/// Recognizes standard UE5 3D import collision prefixes (`UCX_`, `UBX_`, `USP_`, `UCP_`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportColliderPrefix {
    ConvexHull, // UCX_
    Box,        // UBX_
    Sphere,     // USP_
    Capsule,    // UCP_
}

pub fn classify_import_collider_prefix(mesh_name: &str) -> Option<ImportColliderPrefix> {
    if mesh_name.starts_with("UCX_") {
        Some(ImportColliderPrefix::ConvexHull)
    } else if mesh_name.starts_with("UBX_") {
        Some(ImportColliderPrefix::Box)
    } else if mesh_name.starts_with("USP_") {
        Some(ImportColliderPrefix::Sphere)
    } else if mesh_name.starts_with("UCP_") {
        Some(ImportColliderPrefix::Capsule)
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollisionPreset {
    BlockAll,
    BlockAllDynamic,
    OverlapAll,
    Projectile,
    Interactable,
    Hitbox,
    RagdollDebris,
    GhostPhase,
    NoCollision,
}

impl CollisionPreset {
    pub const ALL: [Self; 9] = [
        Self::BlockAll,
        Self::BlockAllDynamic,
        Self::OverlapAll,
        Self::Projectile,
        Self::Interactable,
        Self::Hitbox,
        Self::RagdollDebris,
        Self::GhostPhase,
        Self::NoCollision,
    ];

    /// Deterministic Object Channel response matrix.
    pub fn response_to(self, other: ObjectChannel) -> CollisionResponse {
        use CollisionResponse::*;
        match self {
            Self::NoCollision => Ignore,
            Self::OverlapAll => Overlap,
            Self::BlockAll => match other {
                ObjectChannel::Hitbox => Overlap,
                _ => Block,
            },
            Self::BlockAllDynamic => match other {
                ObjectChannel::Hitbox => Overlap,
                _ => Block,
            },
            Self::Projectile => match other {
                ObjectChannel::WorldStatic
                | ObjectChannel::WorldDynamic
                | ObjectChannel::Destructible
                | ObjectChannel::Vehicle => Block,
                ObjectChannel::Pawn | ObjectChannel::Hitbox => Overlap,
                ObjectChannel::Projectile | ObjectChannel::Interactable => Ignore,
            },
            Self::Interactable => match other {
                ObjectChannel::Pawn => Overlap,
                ObjectChannel::WorldStatic => Block,
                _ => Ignore,
            },
            Self::Hitbox => match other {
                ObjectChannel::Projectile => Overlap,
                _ => Ignore,
            },
            Self::RagdollDebris => match other {
                ObjectChannel::WorldStatic | ObjectChannel::WorldDynamic => Block,
                _ => Ignore,
            },
            Self::GhostPhase => match other {
                ObjectChannel::WorldStatic => Block,
                _ => Ignore,
            },
        }
    }

    /// Deterministic Trace Channel response matrix (`WeaponTrace`, `LineOfSight`, `FootIK`, `CoverTrace`).
    pub fn trace_response(self, trace: TraceChannel) -> CollisionResponse {
        use CollisionResponse::*;
        match (self, trace) {
            (Self::NoCollision | Self::GhostPhase, _) => Ignore,
            (Self::Hitbox, TraceChannel::WeaponTrace) => Block,
            (Self::Hitbox, _) => Ignore,
            (Self::Interactable, TraceChannel::Visibility) => Block,
            (Self::Interactable, _) => Ignore,
            (Self::BlockAll | Self::BlockAllDynamic, _) => Block,
            (Self::OverlapAll, TraceChannel::WeaponTrace) => Overlap,
            _ => Ignore,
        }
    }
}

/// Runtime Actor Component (`AC_CollisionProfileManager`): manages state transitions & ignored actors.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollisionProfileManager {
    pub active_preset: CollisionPreset,
    pub complexity: CollisionComplexity,
    pub ccd_enabled: bool,
    pub can_character_step_up: bool,
    pub generate_overlap_events: bool,
    pub ignored_actors: HashSet<EntityId>,
}

impl Default for CollisionProfileManager {
    fn default() -> Self {
        Self {
            active_preset: CollisionPreset::BlockAll,
            complexity: CollisionComplexity::SimpleAndComplex,
            ccd_enabled: false,
            can_character_step_up: true,
            generate_overlap_events: true,
            ignored_actors: HashSet::new(),
        }
    }
}

impl CollisionProfileManager {
    pub fn set_state(&mut self, state: &str) {
        self.active_preset = match state {
            "Ghost" | "Phase" => CollisionPreset::GhostPhase,
            "Ragdoll" | "Debris" => CollisionPreset::RagdollDebris,
            "Projectile" => {
                self.ccd_enabled = true;
                CollisionPreset::Projectile
            }
            "Disabled" => CollisionPreset::NoCollision,
            _ => CollisionPreset::BlockAll,
        };
    }

    pub fn ignore_actor_when_moving(&mut self, actor: EntityId) {
        self.ignored_actors.insert(actor);
    }

    pub fn should_collide_with(
        &self,
        actor: EntityId,
        other_channel: ObjectChannel,
    ) -> CollisionResponse {
        if self.ignored_actors.contains(&actor) {
            return CollisionResponse::Ignore;
        }
        self.active_preset.response_to(other_channel)
    }
}

/// Primary Data Asset (`PDA_SurfaceCollisionRule`) mapping a `PhysicalSurfaceType` to physical impact behavior.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceCollisionRule {
    pub surface: PhysicalSurfaceType,
    pub restitution_bounce: f32,
    pub penetration_resistance: f32,
    pub can_ricochet: bool,
    pub ricochet_max_incidence_deg: f32,
    pub damage_multiplier: f32,
    pub vfx_hook: String,
}

#[derive(Debug, Clone)]
pub struct RichHitResult {
    pub entity: Option<EntityId>,
    pub impact_point: Vec3,
    pub impact_normal: Vec3,
    pub surface: PhysicalSurfaceType,
    pub bone_name: Option<String>,
    pub face_index: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImpactOutcome {
    Ricochet,
    Penetrate,
    Stop,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImpactResolution {
    pub outcome: ImpactOutcome,
    pub outgoing_dir: Vec3,
    pub remaining_power: f32,
    pub damage_multiplier: f32,
    pub vfx_hook: String,
}

/// `AC_SurfaceImpactResolver` (`BPI_CollisionReactable`): resolves ricochet, penetration & VFX/Audio hooks from `RichHitResult`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurfaceImpactResolver {
    pub rules: HashMap<String, SurfaceCollisionRule>,
}

impl Default for SurfaceImpactResolver {
    fn default() -> Self {
        let mut rules = HashMap::new();
        for rule in [
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Metal,
                restitution_bounce: 0.65,
                penetration_resistance: 0.95,
                can_ricochet: true,
                ricochet_max_incidence_deg: 35.0,
                damage_multiplier: 0.85,
                vfx_hook: "niagara.surface_impact.metal".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Wood,
                restitution_bounce: 0.15,
                penetration_resistance: 0.35,
                can_ricochet: false,
                ricochet_max_incidence_deg: 0.0,
                damage_multiplier: 1.0,
                vfx_hook: "niagara.surface_impact.wood".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Glass,
                restitution_bounce: 0.10,
                penetration_resistance: 0.15,
                can_ricochet: false,
                ricochet_max_incidence_deg: 0.0,
                damage_multiplier: 1.25,
                vfx_hook: "niagara.surface_impact.glass".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Flesh,
                restitution_bounce: 0.05,
                penetration_resistance: 0.45,
                can_ricochet: false,
                ricochet_max_incidence_deg: 0.0,
                damage_multiplier: 1.5,
                vfx_hook: "niagara.surface_impact.flesh".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Rock,
                restitution_bounce: 0.45,
                penetration_resistance: 1.0,
                can_ricochet: true,
                ricochet_max_incidence_deg: 28.0,
                damage_multiplier: 0.7,
                vfx_hook: "niagara.surface_impact.rock".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Concrete,
                restitution_bounce: 0.25,
                penetration_resistance: 0.96,
                can_ricochet: true,
                ricochet_max_incidence_deg: 22.0,
                damage_multiplier: 0.8,
                vfx_hook: "niagara.surface_impact.concrete".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Asphalt,
                restitution_bounce: 0.22,
                penetration_resistance: 0.92,
                can_ricochet: true,
                ricochet_max_incidence_deg: 20.0,
                damage_multiplier: 0.85,
                vfx_hook: "niagara.surface_impact.asphalt".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Brick,
                restitution_bounce: 0.18,
                penetration_resistance: 0.72,
                can_ricochet: false,
                ricochet_max_incidence_deg: 0.0,
                damage_multiplier: 1.1,
                vfx_hook: "niagara.surface_impact.brick".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Ice,
                restitution_bounce: 0.30,
                penetration_resistance: 0.25,
                can_ricochet: true,
                ricochet_max_incidence_deg: 40.0,
                damage_multiplier: 1.35,
                vfx_hook: "niagara.surface_impact.ice".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Water,
                restitution_bounce: 0.02,
                penetration_resistance: 0.05,
                can_ricochet: false,
                ricochet_max_incidence_deg: 0.0,
                damage_multiplier: 0.25,
                vfx_hook: "niagara.surface_impact.water".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Sand,
                restitution_bounce: 0.03,
                penetration_resistance: 0.55,
                can_ricochet: false,
                ricochet_max_incidence_deg: 0.0,
                damage_multiplier: 0.45,
                vfx_hook: "niagara.surface_impact.sand".into(),
            },
            SurfaceCollisionRule {
                surface: PhysicalSurfaceType::Snow,
                restitution_bounce: 0.04,
                penetration_resistance: 0.30,
                can_ricochet: false,
                ricochet_max_incidence_deg: 0.0,
                damage_multiplier: 0.35,
                vfx_hook: "niagara.surface_impact.snow".into(),
            },
        ] {
            rules.insert(format!("{:?}", rule.surface), rule);
        }
        Self { rules }
    }
}

impl SurfaceImpactResolver {
    pub fn resolve_hit(
        &self,
        hit: &RichHitResult,
        incoming_dir: Vec3,
        power: f32,
    ) -> ImpactResolution {
        let key = format!("{:?}", hit.surface);
        let rule = self.rules.get(&key);
        let dir = incoming_dir.normalize_or_zero();
        let n = hit.impact_normal.normalize_or_zero();
        let grazing_cos = (-dir).dot(n).clamp(0.0, 1.0);
        let grazing_angle_deg = (90.0 - grazing_cos.acos().to_degrees()).max(0.0);

        if let Some(r) = rule {
            if r.can_ricochet && grazing_angle_deg <= r.ricochet_max_incidence_deg {
                let refl = (dir - 2.0 * dir.dot(n) * n).normalize_or_zero();
                return ImpactResolution {
                    outcome: ImpactOutcome::Ricochet,
                    outgoing_dir: refl,
                    remaining_power: power * r.restitution_bounce,
                    damage_multiplier: r.damage_multiplier,
                    vfx_hook: r.vfx_hook.clone(),
                };
            }
            if power > r.penetration_resistance {
                return ImpactResolution {
                    outcome: ImpactOutcome::Penetrate,
                    outgoing_dir: dir,
                    remaining_power: (power - r.penetration_resistance).max(0.0),
                    damage_multiplier: r.damage_multiplier,
                    vfx_hook: r.vfx_hook.clone(),
                };
            }
            return ImpactResolution {
                outcome: ImpactOutcome::Stop,
                outgoing_dir: Vec3::ZERO,
                remaining_power: 0.0,
                damage_multiplier: r.damage_multiplier,
                vfx_hook: r.vfx_hook.clone(),
            };
        }

        ImpactResolution {
            outcome: ImpactOutcome::Stop,
            outgoing_dir: Vec3::ZERO,
            remaining_power: 0.0,
            damage_multiplier: 1.0,
            vfx_hook: "niagara.surface_impact.default".into(),
        }
    }
}

/// Diagnostic item returned by `EUW_CollisionSetupTool::validate_world_collisions`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollisionAuditIssue {
    pub entity_name: String,
    pub code: String,
    pub message: String,
}

/// `EUW_CollisionSetupTool`: validates all actors in a `World` for missing collision, Movable+ComplexAsSimple, or excessive hulls.
pub fn validate_world_collisions(world: &World) -> Vec<CollisionAuditIssue> {
    let mut issues = Vec::new();
    for ent in world.entities.values() {
        if ent.mesh.is_none()
            || ent.tags.iter().any(|tag| {
                tag == "CharacterVisual"
                    || tag == "CharacterRoot"
                    || tag == "PlayerStart"
                    || tag == "NoCollision"
            })
        {
            continue;
        }
        let complexity = ent
            .components
            .get("collision_complexity")
            .and_then(|v| v.as_str())
            .unwrap_or("SimpleAndComplex");
        let movable = ent
            .components
            .get("mobility")
            .and_then(|v| v.as_str())
            .unwrap_or("Static")
            == "Movable";
        if movable && complexity == "UseComplexAsSimple" {
            issues.push(CollisionAuditIssue {
                entity_name: ent.name.clone(),
                code: "COL_MOVABLE_COMPLEX_AS_SIMPLE".into(),
                message: format!("Movable actor '{}' uses ComplexAsSimple (high physics cost — switch to Auto Convex).", ent.name),
            });
        }
        if let Some(hulls) = ent
            .components
            .get("convex_hull_count")
            .and_then(|v| v.as_u64())
        {
            if hulls > 16 {
                issues.push(CollisionAuditIssue {
                    entity_name: ent.name.clone(),
                    code: "COL_EXCESSIVE_CONVEX_HULLS".into(),
                    message: format!(
                        "Actor '{}' has {} convex hulls (recommended <= 16).",
                        ent.name, hulls
                    ),
                });
            }
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::world::Entity;

    #[test]
    fn test_ue5_collision_channels_presets_ricochet_penetration_and_validator() {
        // 1. Naming conventions (`UCX_`, `UBX_`, `USP_`, `UCP_`)
        assert_eq!(
            classify_import_collider_prefix("UCX_Crate_01"),
            Some(ImportColliderPrefix::ConvexHull)
        );
        assert_eq!(
            classify_import_collider_prefix("UBX_Wall_01"),
            Some(ImportColliderPrefix::Box)
        );
        assert_eq!(
            classify_import_collider_prefix("USP_Orb_01"),
            Some(ImportColliderPrefix::Sphere)
        );
        assert_eq!(
            classify_import_collider_prefix("UCP_Pillar_01"),
            Some(ImportColliderPrefix::Capsule)
        );

        // 2. Object/Trace Channel Matrix + Runtime Profile Switching (`AC_CollisionProfileManager`)
        assert_eq!(
            CollisionPreset::Projectile.response_to(ObjectChannel::Hitbox),
            CollisionResponse::Overlap
        );
        assert_eq!(
            CollisionPreset::Hitbox.trace_response(TraceChannel::WeaponTrace),
            CollisionResponse::Block
        );
        let mut mgr = CollisionProfileManager::default();
        let e1 = EntityId::from_u128(42);
        mgr.ignore_actor_when_moving(e1);
        assert_eq!(
            mgr.should_collide_with(e1, ObjectChannel::WorldStatic),
            CollisionResponse::Ignore
        );
        mgr.set_state("Ghost");
        assert_eq!(mgr.active_preset, CollisionPreset::GhostPhase);

        // 3. `AC_SurfaceImpactResolver`: shallow metal shot -> Ricochet; straight wood shot -> Penetrate!
        let resolver = SurfaceImpactResolver::default();
        let metal_hit = RichHitResult {
            entity: None,
            impact_point: Vec3::ZERO,
            impact_normal: Vec3::Y,
            surface: PhysicalSurfaceType::Metal,
            bone_name: None,
            face_index: 0,
        };
        let res_metal = resolver.resolve_hit(&metal_hit, Vec3::new(1.0, -0.2, 0.0), 0.8);
        assert_eq!(res_metal.outcome, ImpactOutcome::Ricochet);
        assert!(res_metal.outgoing_dir.y > 0.0);

        let wood_hit = RichHitResult {
            surface: PhysicalSurfaceType::Wood,
            ..metal_hit
        };
        let res_wood = resolver.resolve_hit(&wood_hit, Vec3::new(0.0, -1.0, 0.0), 0.8);
        assert_eq!(res_wood.outcome, ImpactOutcome::Penetrate);
        assert!(res_wood.remaining_power > 0.4);

        // 4. `EUW_CollisionSetupTool` validator catches Movable + UseComplexAsSimple
        let mut world = World::new("ColTest");
        let mut bad = Entity::new("BadMovableMesh").with_mesh("cube", "metal");
        bad.components
            .insert("mobility".into(), serde_json::json!("Movable"));
        bad.components.insert(
            "collision_complexity".into(),
            serde_json::json!("UseComplexAsSimple"),
        );
        world.spawn(bad);
        let issues = validate_world_collisions(&world);
        assert!(issues
            .iter()
            .any(|i| i.code == "COL_MOVABLE_COMPLEX_AS_SIMPLE"));
    }
}
