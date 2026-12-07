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
pub use config::{EnemyAIConfig, EnemyArchetype};
pub use perception::{AIPerceptionComponent, PerceptionStimulus, PerceptionUpdate, StimulusKind};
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
        let p = self
            .perception
            .update(dt, self_pos, self_fwd, target_pos, stimuli, &self.config);

        self.blackboard.set_bool(bb_keys::HAS_LINE_OF_SIGHT, p.sees_target);
        self.blackboard.set_float(bb_keys::THREAT_SCORE, p.threat_score);

        if p.sees_target {
            self.blackboard.set_entity(bb_keys::TARGET_ACTOR, target_id);
            if let Some(tp) = target_pos {
                self.blackboard.set_vec3(bb_keys::TARGET_LOCATION, tp);
                self.blackboard.set_vec3(bb_keys::LAST_KNOWN_LOCATION, tp);
            }
            self.blackboard
                .set_float(bb_keys::INVESTIGATE_TIMER, self.config.investigate_duration);
        } else if p.heard_noise || p.took_damage {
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

    pub fn on_death(&mut self, enemy_id: EntityId, coordinator: &mut CombatCoordinator) {
        self.behavior_tree.on_abort(enemy_id, &mut self.blackboard, coordinator);
        self.blackboard.set_state(bb_keys::AI_STATE, EnemyAIState::Idle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(ai1.blackboard.get_vec3(bb_keys::LAST_KNOWN_LOCATION).is_some());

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
        assert!(matches!(cmd1_combat.state, EnemyAIState::Combat | EnemyAIState::Attack));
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
        assert!(!coord.has_token(e2), "CombatCoordinator must cap concurrent attack tokens at 1");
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
}
