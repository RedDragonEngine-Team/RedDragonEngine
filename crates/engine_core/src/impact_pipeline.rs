//! Unified Cross-Subsystem Physical Impact Contract & Typed Event Pipeline (`engine_core::impact_pipeline`).
//!
//! Covers Mandate §4:
//! A single physical/combat impact deterministically produces typed, coherent cues for:
//! 1. Damage (`DamageImpactCue`)
//! 2. Animation Hit Reaction (`AnimReactionCue`)
//! 3. Spatial Audio / MetaSound (`SpatialAudioImpactCue`)
//! 4. Surface VFX (`SurfaceVfxImpactCue`)
//! 5. Camera Shake / Hitstop Feedback (`CameraFeedbackCue`)
//! 6. Structural Destruction / Fracture (`FractureDestructionCue`)
//!
//! Eliminates duplicate `serde_json::Value` serialization/deserialization queues across physics,
//! gameplay, audio, VFX, and runtime runners while remaining inspectable by Blueprints & hooks.

use crate::hooks::core_hooks;
use crate::material::PhysicalSurfaceType;
use crate::world::EntityId;
use crate::EngineContext;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicalImpactContract {
    pub primary_entity: Option<EntityId>,
    pub secondary_entity: Option<EntityId>,
    pub world_point: Vec3,
    pub world_normal: Vec3,
    pub relative_speed_mps: f32,
    pub absorbed_energy_j: f32,
    pub impulse_ns: f32,
    pub primary_surface: PhysicalSurfaceType,
    pub secondary_surface: PhysicalSurfaceType,
    pub computed_damage: f32,
    pub should_fracture: bool,
    pub source_tag: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DamageImpactCue {
    pub target_entity: EntityId,
    pub instigator_entity: Option<EntityId>,
    pub damage: f32,
    pub hit_point: Vec3,
    pub hit_normal: Vec3,
    pub impulse_ns: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct AnimReactionCue {
    pub target_entity: EntityId,
    pub hit_direction_world: Vec3,
    pub normalized_severity: f32,
    pub knockdown: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SpatialAudioImpactCue {
    pub position: Vec3,
    pub primary_surface: PhysicalSurfaceType,
    pub secondary_surface: PhysicalSurfaceType,
    pub intensity_01: f32,
    pub fractured: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SurfaceVfxImpactCue {
    pub position: Vec3,
    pub normal: Vec3,
    pub surface: PhysicalSurfaceType,
    pub intensity: f32,
    pub energy_j: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CameraFeedbackCue {
    pub epicentre: Vec3,
    pub trauma_01: f32,
    pub hitstop_seconds: f32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FractureDestructionCue {
    pub target_entity: EntityId,
    pub impact_point: Vec3,
    pub impact_normal: Vec3,
    pub absorbed_energy_j: f32,
    pub surface: PhysicalSurfaceType,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ImpactDispatchSummary {
    pub damage_emitted: bool,
    pub anim_emitted: bool,
    pub audio_emitted: bool,
    pub vfx_emitted: bool,
    pub camera_emitted: bool,
    pub fracture_emitted: bool,
}

/// Evaluates and publishes all typed cross-subsystem impact cues in a single zero-duplication pass.
pub fn dispatch_physical_impact(
    ctx: &EngineContext,
    impact: &PhysicalImpactContract,
) -> ImpactDispatchSummary {
    let mut summary = ImpactDispatchSummary::default();
    let intensity = (impact.absorbed_energy_j / 250.0).sqrt().clamp(0.10, 3.0);
    let intensity_01 = (intensity / 2.0).clamp(0.05, 1.0);
    let safe_normal = impact.world_normal.try_normalize().unwrap_or(Vec3::Y);

    // 1. Damage + 2. Animation Hit Reaction
    if let Some(target) = impact.primary_entity {
        if impact.computed_damage > 0.05 {
            ctx.events.publish_typed(DamageImpactCue {
                target_entity: target,
                instigator_entity: impact.secondary_entity,
                damage: impact.computed_damage,
                hit_point: impact.world_point,
                hit_normal: safe_normal,
                impulse_ns: impact.impulse_ns,
            });
            summary.damage_emitted = true;
        }
        if impact.impulse_ns > 5.0 || impact.computed_damage > 1.0 {
            ctx.events.publish_typed(AnimReactionCue {
                target_entity: target,
                hit_direction_world: -safe_normal,
                normalized_severity: intensity_01,
                knockdown: impact.computed_damage >= 45.0 || impact.impulse_ns >= 350.0,
            });
            summary.anim_emitted = true;
        }
    }

    // 3. Spatial Audio Cue
    if impact.absorbed_energy_j >= 1.0 || impact.relative_speed_mps >= 0.75 {
        ctx.events.publish_typed(SpatialAudioImpactCue {
            position: impact.world_point,
            primary_surface: impact.primary_surface,
            secondary_surface: impact.secondary_surface,
            intensity_01,
            fractured: impact.should_fracture,
        });
        summary.audio_emitted = true;
    }

    // 4. Surface VFX Cue
    if impact.absorbed_energy_j >= 1.5 || impact.computed_damage > 0.0 {
        ctx.events.publish_typed(SurfaceVfxImpactCue {
            position: impact.world_point,
            normal: safe_normal,
            surface: impact.primary_surface,
            intensity,
            energy_j: impact.absorbed_energy_j,
        });
        summary.vfx_emitted = true;
    }

    // 5. Camera Shake / Hitstop Feedback
    if intensity >= 0.45 || impact.should_fracture {
        let trauma =
            (intensity * 0.28 + if impact.should_fracture { 0.22 } else { 0.0 }).clamp(0.0, 1.0);
        let hitstop = if impact.should_fracture || impact.computed_damage >= 35.0 {
            0.035
        } else {
            0.0
        };
        ctx.events.publish_typed(CameraFeedbackCue {
            epicentre: impact.world_point,
            trauma_01: trauma,
            hitstop_seconds: hitstop,
        });
        summary.camera_emitted = true;
    }

    // 6. Destruction / Fracture Cue
    if impact.should_fracture {
        if let Some(target) = impact.primary_entity {
            ctx.events.publish_typed(FractureDestructionCue {
                target_entity: target,
                impact_point: impact.world_point,
                impact_normal: safe_normal,
                absorbed_energy_j: impact.absorbed_energy_j,
                surface: impact.primary_surface,
            });
            summary.fracture_emitted = true;
        }
    }

    // Fire JSON hook ONLY when not already emitted by `PhysicsWorld::step` and at least one script/plugin listener exists!
    if impact.source_tag != "engine_physics"
        && ctx.hooks.has_action_listeners(core_hooks::PHYSICS_IMPACT)
    {
        ctx.hooks.do_action(
            core_hooks::PHYSICS_IMPACT,
            &impact.source_tag,
            &json!({
                "point": impact.world_point.to_array(),
                "normal": safe_normal.to_array(),
                "energy_j": impact.absorbed_energy_j,
                "damage": impact.computed_damage,
                "surface": format!("{:?}", impact.primary_surface),
                "fracture": impact.should_fracture,
            }),
        );
    }

    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_physical_impact_emits_coherent_damage_anim_audio_vfx_camera_and_fracture_cues() {
        let ctx = EngineContext::new();
        let target_id = EntityId::new_v4();
        let contract = PhysicalImpactContract {
            primary_entity: Some(target_id),
            secondary_entity: None,
            world_point: Vec3::new(2.0, 1.0, -3.0),
            world_normal: Vec3::Y,
            relative_speed_mps: 14.0,
            absorbed_energy_j: 620.0,
            impulse_ns: 410.0,
            primary_surface: PhysicalSurfaceType::Glass,
            secondary_surface: PhysicalSurfaceType::Metal,
            computed_damage: 55.0,
            should_fracture: true,
            source_tag: "physics_solver".into(),
        };

        let summary = dispatch_physical_impact(&ctx, &contract);
        assert!(summary.damage_emitted);
        assert!(summary.anim_emitted);
        assert!(summary.audio_emitted);
        assert!(summary.vfx_emitted);
        assert!(summary.camera_emitted);
        assert!(summary.fracture_emitted);

        assert_eq!(ctx.events.drain_typed::<DamageImpactCue>().len(), 1);
        assert_eq!(ctx.events.drain_typed::<AnimReactionCue>().len(), 1);
        assert_eq!(ctx.events.drain_typed::<SpatialAudioImpactCue>().len(), 1);
        assert_eq!(ctx.events.drain_typed::<SurfaceVfxImpactCue>().len(), 1);
        assert_eq!(ctx.events.drain_typed::<CameraFeedbackCue>().len(), 1);
        assert_eq!(ctx.events.drain_typed::<FractureDestructionCue>().len(), 1);
    }
}
