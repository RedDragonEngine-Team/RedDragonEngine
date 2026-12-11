//! UE5-Style Behavior Tree Runtime (`Selector`, `Sequence`, `Decorator` with `ObserverAborts`,
//! `Service` ticks & async `Task` with clean `on_abort` cancellation).

use super::blackboard::{bb_keys, Blackboard, EnemyAIState};
use super::config::EnemyAIConfig;
use super::tactical::{CombatCoordinator, EqsQuery};
use crate::ai_framework::DecisionRuntime;
use engine_core::world::EntityId;
use glam::Vec3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObserverAborts {
    None,
    SelfOnly,
    LowerPriority,
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BTStatus {
    Success,
    Failure,
    Running,
}

/// High-level steering & action command returned by the Behavior Tree each frame.
/// Keeps `BP_BaseEnemyCharacter` strictly decoupled from AI decision logic!
#[derive(Debug, Clone, Copy)]
pub struct EnemyAICommand {
    pub state: EnemyAIState,
    pub move_target: Option<Vec3>,
    pub move_speed: f32,
    pub face_target: Option<Vec3>,
    pub trigger_attack: bool,
}

impl Default for EnemyAICommand {
    fn default() -> Self {
        Self {
            state: EnemyAIState::Idle,
            move_target: None,
            move_speed: 0.0,
            face_target: None,
            trigger_attack: false,
        }
    }
}

/// Evaluates the prioritized UE5 Enemy Behavior Tree (`Selector` with `ObserverAborts::Both`):
/// 1. `[Retreat]` (if HP ratio <= config.retreat_hp_ratio)
/// 2. `[Combat / Attack]` (if `AIState == Combat || Attack`, uses Attack Token + EQS Flanking)
/// 3. `[Investigate]` (if `AIState == Investigate`, moves to `LastKnownLocation` until timer expires)
/// 4. `[Idle / Patrol]` (fallback)
///
/// Tracks `active_branch` so any higher-priority interruption invokes `on_abort()` cleanly
/// (releasing Attack Tokens & resetting timers, mirroring UE5 `Receive Abort AI`).
#[derive(Debug, Clone, Default)]
pub struct EnemyBehaviorTree {
    pub active_branch: Option<EnemyAIState>,
    pub attack_cooldown_rem: f32,
    pub abort_count: u32,
}

impl EnemyBehaviorTree {
    pub fn new() -> Self {
        Self::default()
    }

    /// Equivalent of UE5 `Receive Abort AI`: cancels active timers and releases Combat Tokens.
    pub fn on_abort(
        &mut self,
        enemy_id: EntityId,
        bb: &mut Blackboard,
        coord: &mut CombatCoordinator,
    ) {
        coord.release_attack_token(enemy_id);
        bb.set_bool(bb_keys::HAS_ATTACK_TOKEN, false);
        self.abort_count += 1;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        dt: f32,
        enemy_id: EntityId,
        self_pos: Vec3,
        hp_ratio: f32,
        ally_positions: &[Vec3],
        cfg: &EnemyAIConfig,
        bb: &mut Blackboard,
        coord: &mut CombatCoordinator,
    ) -> EnemyAICommand {
        if self.attack_cooldown_rem > 0.0 {
            self.attack_cooldown_rem = (self.attack_cooldown_rem - dt).max(0.0);
        }

        // Determine highest-priority valid branch (UE5 Decorator + ObserverAborts::Both)
        // The same deterministic priority arbitration is available to BT, StateTree,
        // State Machine and Utility agents; this tree contributes its branch conditions.
        let visible_or_threatened =
            bb.get_bool(bb_keys::HAS_LINE_OF_SIGHT) || bb.get_float(bb_keys::THREAT_SCORE) > 10.0;
        let desired_state = DecisionRuntime::select_highest_priority([
            (
                EnemyAIState::Retreat,
                100,
                if cfg.retreat_hp_ratio > 0.0
                    && hp_ratio <= cfg.retreat_hp_ratio
                    && visible_or_threatened
                {
                    1.0
                } else {
                    f32::NAN
                },
            ),
            (
                EnemyAIState::Combat,
                80,
                if bb.get_bool(bb_keys::HAS_LINE_OF_SIGHT)
                    || bb.get_float(bb_keys::THREAT_SCORE) >= 45.0
                {
                    1.0
                } else {
                    f32::NAN
                },
            ),
            (
                EnemyAIState::Investigate,
                40,
                if bb.get_vec3(bb_keys::LAST_KNOWN_LOCATION).is_some()
                    && bb.get_float(bb_keys::INVESTIGATE_TIMER) > 0.0
                {
                    1.0
                } else {
                    f32::NAN
                },
            ),
            (EnemyAIState::Idle, 0, 1.0),
        ])
        .unwrap_or(EnemyAIState::Idle);

        // Observer Abort: if branch changed, cleanly abort previous branch!
        if self.active_branch != Some(desired_state) {
            if self.active_branch.is_some() {
                self.on_abort(enemy_id, bb, coord);
            }
            self.active_branch = Some(desired_state);
        }
        bb.set_state(bb_keys::AI_STATE, desired_state);

        match desired_state {
            EnemyAIState::Retreat => {
                let away = bb
                    .get_vec3(bb_keys::TARGET_LOCATION)
                    .or_else(|| bb.get_vec3(bb_keys::LAST_KNOWN_LOCATION))
                    .map(|t| {
                        let d = (self_pos - t).normalize_or_zero();
                        self_pos + d * 6.0
                    });
                EnemyAICommand {
                    state: EnemyAIState::Retreat,
                    move_target: away,
                    move_speed: cfg.chase_speed,
                    face_target: away,
                    trigger_attack: false,
                }
            }
            EnemyAIState::Combat | EnemyAIState::Attack => {
                let target_loc = bb
                    .get_vec3(bb_keys::TARGET_LOCATION)
                    .or_else(|| bb.get_vec3(bb_keys::LAST_KNOWN_LOCATION))
                    .unwrap_or(self_pos);
                let dist = self_pos.distance(target_loc);
                bb.set_float(bb_keys::DISTANCE_TO_TARGET, dist);

                let has_token = coord.request_attack_token(enemy_id);
                bb.set_bool(bb_keys::HAS_ATTACK_TOKEN, has_token);
                let has_los = bb.get_bool(bb_keys::HAS_LINE_OF_SIGHT);

                if has_los && has_token && dist <= cfg.preferred_attack_range + 0.15 {
                    let trigger = if self.attack_cooldown_rem <= 0.0 {
                        self.attack_cooldown_rem = cfg.attack_cooldown;
                        true
                    } else {
                        false
                    };
                    bb.set_state(bb_keys::AI_STATE, EnemyAIState::Attack);
                    EnemyAICommand {
                        state: EnemyAIState::Attack,
                        move_target: None,
                        move_speed: 0.0,
                        face_target: Some(target_loc),
                        trigger_attack: trigger,
                    }
                } else {
                    // Run EQS Query to find an uncluttered flanking/engagement slot!
                    let desired_r = if has_token {
                        cfg.preferred_attack_range
                    } else {
                        cfg.preferred_attack_range + 2.2
                    };
                    let goal = EqsQuery::find_tactical_position(
                        self_pos,
                        target_loc,
                        desired_r,
                        ally_positions,
                    );
                    bb.set_vec3(bb_keys::TACTICAL_GOAL, goal);
                    EnemyAICommand {
                        state: EnemyAIState::Combat,
                        move_target: Some(goal),
                        move_speed: cfg.chase_speed,
                        face_target: Some(target_loc),
                        trigger_attack: false,
                    }
                }
            }
            EnemyAIState::Investigate => {
                let timer = (bb.get_float(bb_keys::INVESTIGATE_TIMER) - dt).max(0.0);
                bb.set_float(bb_keys::INVESTIGATE_TIMER, timer);
                let last_loc = bb.get_vec3(bb_keys::LAST_KNOWN_LOCATION);
                let arrived = last_loc.map(|p| self_pos.distance(p) < 1.1).unwrap_or(true);
                if timer <= 0.0 {
                    bb.clear_key(bb_keys::LAST_KNOWN_LOCATION);
                }
                EnemyAICommand {
                    state: EnemyAIState::Investigate,
                    move_target: if arrived { None } else { last_loc },
                    move_speed: if arrived { 0.0 } else { cfg.walk_speed },
                    face_target: last_loc,
                    trigger_attack: false,
                }
            }
            EnemyAIState::Idle | EnemyAIState::Patrol => {
                coord.release_attack_token(enemy_id);
                bb.set_bool(bb_keys::HAS_ATTACK_TOKEN, false);
                EnemyAICommand::default()
            }
        }
    }
}
