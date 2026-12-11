//! Reusable bridge from authored action attacks to the shared damage pipeline.
//!
//! This module deliberately resolves only numeric damage. The returned request
//! keeps combat metadata intact so a runtime can apply reaction, impulse, VFX,
//! and audio after the pipeline has computed the final damage.

use crate::action_combat::{AttackData, HitReaction};
use crate::combat::{DamageContext, DamagePipeline, DamageResult};
use crate::foundation::{GameplayTagContainer, GameplayTagRegistry, TagId};
use crate::gas::AttributeSet;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatDamageRequest {
    /// Full pipeline input, including correlation, damage type, tags and hit region.
    pub context: DamageContext,
    /// World-space impulse to apply if the hit is accepted.
    pub impulse: Vec3,
    pub reaction: HitReaction,
    pub attack_id: String,
    pub vfx_tag: Option<String>,
    pub audio_tag: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CombatDamageResolution {
    /// Retains all original damage and presentation metadata for downstream systems.
    pub request: CombatDamageRequest,
    pub result: DamageResult,
}

impl CombatDamageRequest {
    /// Adapts a game-agnostic `AttackData` into the existing GAS-compatible
    /// `DamagePipeline` contract. Tags and hit region are supplied by the caller
    /// because `AttackData` intentionally does not own target-specific metadata.
    #[allow(clippy::too_many_arguments)]
    pub fn from_attack(
        attack: &AttackData,
        correlation_id: u64,
        source_entity: u64,
        target_entity: u64,
        damage_type: impl Into<String>,
        hit_region: impl Into<String>,
        tags: Vec<TagId>,
        impulse_direction: Vec3,
        is_critical: bool,
        crit_multiplier: f32,
    ) -> Self {
        let direction = impulse_direction.normalize_or_zero();
        let impulse = direction * attack.knockback_impulse + Vec3::Y * attack.launch_up_impulse;
        let mut context = DamageContext::simple(
            source_entity,
            target_entity,
            attack.base_damage,
            damage_type,
        );
        context.correlation_id = correlation_id;
        context.tags = tags;
        context.hit_region = hit_region.into();
        context.physical_impulse = impulse.length();
        context.is_critical = is_critical;
        context.crit_multiplier = crit_multiplier;

        Self {
            context,
            impulse,
            reaction: attack.reaction,
            attack_id: attack.attack_id.clone(),
            vfx_tag: attack.vfx_tag.clone(),
            audio_tag: attack.audio_tag.clone(),
        }
    }

    /// Applies numeric damage through the existing pipeline and returns the
    /// unchanged request alongside its computed result.
    pub fn resolve(
        self,
        pipeline: &DamagePipeline,
        tag_registry: &GameplayTagRegistry,
        target_tags: &GameplayTagContainer,
        target_attributes: &mut AttributeSet,
    ) -> CombatDamageResolution {
        let result = pipeline.evaluate_and_apply(
            &self.context,
            tag_registry,
            target_tags,
            target_attributes,
        );
        CombatDamageResolution {
            request: self,
            result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action_combat::HitboxShape;
    use crate::gas::AttributeDef;

    fn attack() -> AttackData {
        AttackData {
            attack_id: "test.guitar_strike".into(),
            display_name: "Guitar Strike".into(),
            animation_tag: "anim.guitar".into(),
            startup_s: 0.1,
            active_s: 0.2,
            recovery_s: 0.3,
            base_damage: 40.0,
            stamina_cost: 5.0,
            energy_cost: 0.0,
            cooldown_s: 1.0,
            hitbox: HitboxShape::ArcSweep {
                range_mm: 2000,
                half_angle_deg: 90,
            },
            max_targets: 2,
            knockback_impulse: 6.0,
            launch_up_impulse: 2.0,
            reaction: HitReaction::LaunchAir,
            hitstop_s: 0.05,
            camera_shake: 0.2,
            vfx_tag: Some("vfx.guitar_hit".into()),
            audio_tag: Some("sfx.guitar_hit".into()),
            next_combo_ids: vec!["test.finisher".into()],
            cinematic_fov_deg: None,
            cinematic_time_scale: None,
        }
    }

    #[test]
    fn attack_request_routes_damage_and_preserves_combat_metadata() {
        let mut registry = GameplayTagRegistry::new();
        let attack_tag = registry.register("Damage.Melee.Guitar");
        let request = CombatDamageRequest::from_attack(
            &attack(),
            77,
            10,
            20,
            "Physical",
            "Head",
            vec![attack_tag],
            Vec3::Z,
            true,
            1.5,
        );

        let mut attributes = AttributeSet::default();
        attributes.define(AttributeDef {
            id: "Health".into(),
            base_value: 200.0,
            min_value: 0.0,
            max_value: 200.0,
            regen_per_sec: 0.0,
        });
        attributes.define(AttributeDef {
            id: "Armor".into(),
            base_value: 0.0,
            min_value: 0.0,
            max_value: 100.0,
            regen_per_sec: 0.0,
        });
        let mut pipeline = DamagePipeline::default();
        pipeline.armor_attribute = None;
        let resolution = request.resolve(
            &pipeline,
            &registry,
            &GameplayTagContainer::default(),
            &mut attributes,
        );

        assert_eq!(resolution.result.final_damage, 120.0); // 40 * crit 1.5 * Head 2.0
        assert_eq!(attributes.get("Health"), Some(80.0));
        assert_eq!(resolution.request.context.correlation_id, 77);
        assert_eq!(resolution.request.context.source_entity, 10);
        assert_eq!(resolution.request.context.target_entity, 20);
        assert_eq!(resolution.request.context.tags, vec![attack_tag]);
        assert_eq!(resolution.request.context.hit_region, "Head");
        assert!(
            (resolution.request.context.physical_impulse - resolution.request.impulse.length())
                .abs()
                < 1e-5
        );
        assert_eq!(resolution.request.impulse, Vec3::new(0.0, 2.0, 6.0));
        assert_eq!(resolution.request.reaction, HitReaction::LaunchAir);
        assert_eq!(resolution.request.attack_id, "test.guitar_strike");
        assert_eq!(
            resolution.request.vfx_tag.as_deref(),
            Some("vfx.guitar_hit")
        );
        assert_eq!(
            resolution.request.audio_tag.as_deref(),
            Some("sfx.guitar_hit")
        );
    }

    #[test]
    fn attack_request_preserves_tags_for_pipeline_immunity() {
        let mut registry = GameplayTagRegistry::new();
        let attack_tag = registry.register("Damage.Melee");
        let immunity_tag = registry.register("Damage");
        let request = CombatDamageRequest::from_attack(
            &attack(),
            1,
            2,
            3,
            "Physical",
            "Body",
            vec![attack_tag],
            Vec3::X,
            false,
            1.5,
        );
        let mut pipeline = DamagePipeline::default();
        pipeline.immunity_tag = Some(immunity_tag);
        let mut target_tags = GameplayTagContainer::default();
        target_tags.add_tag(registry.register("Damage.Fire"));
        let mut attributes = AttributeSet::default();
        attributes.define(AttributeDef {
            id: "Health".into(),
            base_value: 100.0,
            min_value: 0.0,
            max_value: 100.0,
            regen_per_sec: 0.0,
        });

        // This request's `Damage.Melee` tags are preserved, and hierarchical
        // target immunity remains handled by the existing pipeline.
        let resolution = request.resolve(&pipeline, &registry, &target_tags, &mut attributes);
        assert_eq!(resolution.request.context.tags, vec![attack_tag]);
        assert!(resolution.result.was_immune);
        assert_eq!(resolution.result.final_damage, 0.0);
        assert_eq!(attributes.get("Health"), Some(100.0));
    }
}
