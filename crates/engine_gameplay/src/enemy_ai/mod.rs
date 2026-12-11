//! Modular UE5-Style Enemy AI System (`engine_gameplay::enemy_ai`).
//! Combines `EnemyAIConfig` (Data Asset), `Blackboard`, `AIPerceptionComponent` (Sight/Hearing/Damage),
//! `CombatCoordinator` (Attack Tokens), `EqsQuery` (Flanking), and `EnemyBehaviorTree` (Observer Aborts).

pub mod behavior_tree;
pub mod blackboard;
pub mod config;
pub mod perception;
pub mod tactical;

pub use behavior_tree::{BTStatus, EnemyAICommand, EnemyBehaviorTree, ObserverAborts};
pub use blackboard::{bb_keys, Blackboard, BlackboardValue, EnemyAIState};
pub use config::{
    AcousticPerceptionConfig, EnemyAIConfig, EnemyArchetype, NpcCommunicationConfig,
    PerceptionMemoryConfig, RecognitionConfig,
};
pub use perception::{
    recognized_as_hostile, AIPerceptionComponent, NpcCommunicationEndpoint, NpcPerceptionBus,
    NpcPerceptionMessage, PerceptionMemory, PerceptionStimulus, PerceptionTarget, PerceptionUpdate,
    RecognitionMetadata, SenseStimulus, StimulusKind,
};
pub use tactical::{CombatCoordinator, EqsQuery};

use engine_core::world::EntityId;
use glam::Vec3;

/// Equivalent of UE5 `BP_BaseEnemyAIController`: owns Blackboard, Perception, Config & Behavior Tree.
#[derive(Debug, Clone)]
pub struct EnemyAIController {
    pub config: EnemyAIConfig,
    pub blackboard: Blackboard,
    pub perception: AIPerceptionComponent,
    pub behavior_tree: EnemyBehaviorTree,
}

impl EnemyAIController {
    pub fn new(config: EnemyAIConfig) -> Self {
        Self {
            config,
            blackboard: Blackboard::new(),
            perception: AIPerceptionComponent::new(),
            behavior_tree: EnemyBehaviorTree::new(),
        }
    }

    /// Runs 1 complete AI frame: Perception -> Blackboard Sync -> Behavior Tree + EQS + Tokens.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        dt: f32,
        enemy_id: EntityId,
        self_pos: Vec3,
        self_fwd: Vec3,
        hp_ratio: f32,
        target_id: Option<EntityId>,
        target_pos: Option<Vec3>,
        ally_positions: &[Vec3],
        stimuli: &[PerceptionStimulus],
        coordinator: &mut CombatCoordinator,
    ) -> EnemyAICommand {
        let legacy_target = target_pos.map(|position| {
            let id = target_id.unwrap_or_else(|| EntityId::from_u128(0));
            PerceptionTarget::new(id, position)
        });
        let targets = legacy_target.into_iter().collect::<Vec<_>>();
        let rich_stimuli = stimuli
            .iter()
            .copied()
            .map(SenseStimulus::from)
            .collect::<Vec<_>>();
        self.tick_with_queries(
            dt,
            enemy_id,
            self_pos,
            self_fwd,
            hp_ratio,
            &targets,
            &rich_stimuli,
            ally_positions,
            coordinator,
            |_, _, _| true,
            |_, _| 1.0,
        )
    }

    /// Full AI tick with caller-provided physics visibility and material/audio transmission
    /// queries. This keeps engine-specific query ownership outside the generic AI controller.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_with_queries<LOS, Acoustic>(
        &mut self,
        dt: f32,
        enemy_id: EntityId,
        self_pos: Vec3,
        self_fwd: Vec3,
        hp_ratio: f32,
        targets: &[PerceptionTarget],
        stimuli: &[SenseStimulus],
        ally_positions: &[Vec3],
        coordinator: &mut CombatCoordinator,
        line_of_sight: LOS,
        acoustic_transmission: Acoustic,
    ) -> EnemyAICommand
    where
        LOS: FnMut(EntityId, Vec3, Vec3) -> bool,
        Acoustic: FnMut(Vec3, Vec3) -> f32,
    {
        let p = self.perception.update_with_entity_queries(
            dt,
            self_pos,
            self_fwd,
            targets,
            stimuli,
            &self.config,
            line_of_sight,
            acoustic_transmission,
        );

        self.blackboard
            .set_bool(bb_keys::HAS_LINE_OF_SIGHT, p.sees_target);
        self.blackboard
            .set_float(bb_keys::THREAT_SCORE, p.threat_score);

        if let Some(target) = p.target {
            self.blackboard
                .set_entity(bb_keys::TARGET_ACTOR, Some(target));
            if let Some(memory) = self.perception.memory(target) {
                self.blackboard
                    .set_vec3(bb_keys::TARGET_LOCATION, memory.last_known_location);
                self.blackboard
                    .set_vec3(bb_keys::LAST_KNOWN_LOCATION, memory.last_known_location);
            }
        }
        if p.sees_target {
            self.blackboard
                .set_float(bb_keys::INVESTIGATE_TIMER, self.config.investigate_duration);
        } else if p.heard_noise || p.perceived_impact || p.took_damage {
            if let Some(loc) = p.last_known_location {
                self.blackboard.set_vec3(bb_keys::LAST_KNOWN_LOCATION, loc);
            }
            self.blackboard
                .set_float(bb_keys::INVESTIGATE_TIMER, self.config.investigate_duration);
        }

        self.behavior_tree.tick(
            dt,
            enemy_id,
            self_pos,
            hp_ratio,
            ally_positions,
            &self.config,
            &mut self.blackboard,
            coordinator,
        )
    }

    /// Convenience integration with the engine's Rapier physics world. The ray ends at the
    /// target and ignores its own collider; all intervening non-sensor colliders block sight.
    /// Acoustic/material transmission is still supplied by the owning audio/environment system.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_with_physics<Acoustic>(
        &mut self,
        dt: f32,
        enemy_id: EntityId,
        self_pos: Vec3,
        self_fwd: Vec3,
        hp_ratio: f32,
        targets: &[PerceptionTarget],
        stimuli: &[SenseStimulus],
        ally_positions: &[Vec3],
        coordinator: &mut CombatCoordinator,
        physics: &mut engine_physics::PhysicsWorld,
        acoustic_transmission: Acoustic,
    ) -> EnemyAICommand
    where
        Acoustic: FnMut(Vec3, Vec3) -> f32,
    {
        self.tick_with_queries(
            dt,
            enemy_id,
            self_pos,
            self_fwd,
            hp_ratio,
            targets,
            stimuli,
            ally_positions,
            coordinator,
            |target_id, from, to| {
                let delta = to - from;
                let distance = delta.length();
                if distance <= 1e-3 {
                    return true;
                }
                physics
                    .raycast_closest(from, delta / distance, distance, Some(enemy_id))
                    .is_none_or(|hit| hit.entity == Some(target_id))
            },
            acoustic_transmission,
        )
    }

    pub fn on_death(&mut self, enemy_id: EntityId, coordinator: &mut CombatCoordinator) {
        self.behavior_tree
            .on_abort(enemy_id, &mut self.blackboard, coordinator);
        self.blackboard
            .set_state(bb_keys::AI_STATE, EnemyAIState::Idle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_physics::{BodyKind, ColliderShapeDesc, PhysicsWorld, RigidBodyDesc};
    use glam::Quat;

    #[test]
    fn test_ai_perception_hearing_damage_tokens_eqs_and_aborts() {
        let mut coord = CombatCoordinator::new(1); // Max 1 concurrent attacker!
        let e1 = EntityId::from_u128(1);
        let e2 = EntityId::from_u128(2);
        let player = EntityId::from_u128(3);

        let mut ai1 = EnemyAIController::new(EnemyAIConfig::melee_zombie());
        let mut ai2 = EnemyAIController::new(EnemyAIConfig::ranged_shooter());

        // 1. Enemy 1 hears a gunshot from behind -> transitions to Investigate!
        let shot = [PerceptionStimulus {
            kind: StimulusKind::Hearing { loudness: 1.0 },
            location: Vec3::new(0.0, 0.0, 6.0),
        }];
        let cmd1 = ai1.tick(
            0.1,
            e1,
            Vec3::new(0.0, 0.0, 0.0),
            -Vec3::Z, // Facing away
            1.0,
            Some(player),
            Some(Vec3::new(0.0, 0.0, 6.0)),
            &[],
            &shot,
            &mut coord,
        );
        assert_eq!(cmd1.state, EnemyAIState::Investigate);
        assert!(ai1
            .blackboard
            .get_vec3(bb_keys::LAST_KNOWN_LOCATION)
            .is_some());

        // 2. Enemy 1 takes damage -> Observer Abort interrupts Investigate into Combat & acquires Token!
        let hit = [PerceptionStimulus {
            kind: StimulusKind::Damage { amount: 34.0 },
            location: Vec3::new(0.0, 0.0, 1.2),
        }];
        let cmd1_combat = ai1.tick(
            0.1,
            e1,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::Z,
            0.66,
            Some(player),
            Some(Vec3::new(0.0, 0.0, 1.2)),
            &[],
            &hit,
            &mut coord,
        );
        assert!(matches!(
            cmd1_combat.state,
            EnemyAIState::Combat | EnemyAIState::Attack
        ));
        assert!(coord.has_token(e1));
        assert!(ai1.behavior_tree.abort_count >= 1);

        // 3. Enemy 2 (Ranged) sees player while token is taken by Enemy 1 -> flanks via EQS without stealing token!
        let cmd2 = ai2.tick(
            0.1,
            e2,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::Z,
            1.0,
            Some(player),
            Some(Vec3::new(0.0, 0.0, 6.0)),
            &[Vec3::ZERO],
            &[],
            &mut coord,
        );
        assert_eq!(cmd2.state, EnemyAIState::Combat);
        assert!(
            !coord.has_token(e2),
            "CombatCoordinator must cap concurrent attack tokens at 1"
        );
        assert!(cmd2.move_target.is_some());

        // 4. Low HP triggers Retreat on Ranged archetype & releases state cleanly
        let cmd2_retreat = ai2.tick(
            0.1,
            e2,
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::Z,
            0.15, // Below 0.25 retreat threshold
            Some(player),
            Some(Vec3::new(0.0, 0.0, 6.0)),
            &[Vec3::ZERO],
            &[],
            &mut coord,
        );
        assert_eq!(cmd2_retreat.state, EnemyAIState::Retreat);
    }

    #[test]
    fn physics_query_tick_blocks_sight_behind_world_collider() {
        let enemy_id = EntityId::from_u128(500);
        let target_id = EntityId::from_u128(501);
        let wall_id = EntityId::from_u128(502);
        let mut physics = PhysicsWorld::default();
        physics.add_body(
            wall_id,
            Vec3::new(0.0, 1.2, 2.5),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [1.5, 0.8, 0.15],
                },
                ..Default::default()
            },
        );
        let mut controller = EnemyAIController::new(EnemyAIConfig::melee_zombie());
        let target = PerceptionTarget::new(target_id, Vec3::new(0.0, 0.0, 5.0));
        let mut coordinator = CombatCoordinator::default();
        controller.tick_with_physics(
            0.1,
            enemy_id,
            Vec3::ZERO,
            Vec3::Z,
            1.0,
            &[target],
            &[],
            &[],
            &mut coordinator,
            &mut physics,
            |_, _| 1.0,
        );
        assert!(!controller.blackboard.get_bool(bb_keys::HAS_LINE_OF_SIGHT));
        assert!(
            controller.perception.memory(target_id).is_none(),
            "occluded target must not be remembered as visually observed"
        );

        let mut clear_physics = PhysicsWorld::default();
        clear_physics.add_body(
            target_id,
            Vec3::new(0.0, 0.9, 5.0),
            Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [0.5, 0.5, 0.5],
                },
                ..Default::default()
            },
        );
        let mut visible_controller = EnemyAIController::new(EnemyAIConfig::melee_zombie());
        let target = PerceptionTarget::new(target_id, Vec3::new(0.0, 0.0, 5.0));
        visible_controller.tick_with_physics(
            0.1,
            enemy_id,
            Vec3::ZERO,
            Vec3::Z,
            1.0,
            &[target],
            &[],
            &[],
            &mut coordinator,
            &mut clear_physics,
            |_, _| 1.0,
        );
        assert!(
            visible_controller
                .blackboard
                .get_bool(bb_keys::HAS_LINE_OF_SIGHT),
            "the target's own collider must not count as an occluder"
        );
        assert!(visible_controller.perception.memory(target_id).is_some());
    }
}
