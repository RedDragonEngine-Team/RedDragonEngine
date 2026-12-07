//! UE5-Style Typed Blackboard & Enemy AI State Enumeration (`E_EnemyAIState`).

use engine_core::world::EntityId;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Equivalent of UE5 Enumeration `E_EnemyAIState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[derive(Default)]
pub enum EnemyAIState {
    #[default]
    Idle,
    Patrol,
    Investigate,
    Combat,
    Attack,
    Retreat,
}


/// Strongly typed Blackboard value (mirrors UE5 Blackboard Key Types).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BlackboardValue {
    Bool(bool),
    Float(f32),
    Int(i32),
    Vector(Vec3),
    Entity(Option<EntityId>),
    State(EnemyAIState),
    String(String),
}

/// Standard Blackboard key constants so Controllers, Services & Tasks never suffer string typos.
pub mod bb_keys {
    pub const TARGET_ACTOR: &str = "TargetActor";
    pub const TARGET_LOCATION: &str = "TargetLocation";
    pub const LAST_KNOWN_LOCATION: &str = "LastKnownLocation";
    pub const TACTICAL_GOAL: &str = "TacticalGoalLocation";
    pub const AI_STATE: &str = "AIState";
    pub const HAS_LINE_OF_SIGHT: &str = "HasLineOfSight";
    pub const THREAT_SCORE: &str = "ThreatScore";
    pub const HAS_ATTACK_TOKEN: &str = "HasAttackToken";
    pub const DISTANCE_TO_TARGET: &str = "DistanceToTarget";
    pub const INVESTIGATE_TIMER: &str = "InvestigateTimer";
}

/// Key-value typed memory owned by `EnemyAIController` (mirrors UE5 `UBlackboardComponent`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Blackboard {
    values: HashMap<String, BlackboardValue>,
}

impl Blackboard {
    pub fn new() -> Self {
        let mut bb = Self::default();
        bb.set_state(bb_keys::AI_STATE, EnemyAIState::Idle);
        bb.set_bool(bb_keys::HAS_LINE_OF_SIGHT, false);
        bb.set_bool(bb_keys::HAS_ATTACK_TOKEN, false);
        bb.set_float(bb_keys::THREAT_SCORE, 0.0);
        bb.set_float(bb_keys::DISTANCE_TO_TARGET, f32::MAX);
        bb.set_float(bb_keys::INVESTIGATE_TIMER, 0.0);
        bb
    }

    pub fn set_bool(&mut self, key: &str, v: bool) {
        self.values.insert(key.to_string(), BlackboardValue::Bool(v));
    }
    pub fn get_bool(&self, key: &str) -> bool {
        match self.values.get(key) {
            Some(BlackboardValue::Bool(v)) => *v,
            _ => false,
        }
    }

    pub fn set_float(&mut self, key: &str, v: f32) {
        self.values.insert(key.to_string(), BlackboardValue::Float(v));
    }
    pub fn get_float(&self, key: &str) -> f32 {
        match self.values.get(key) {
            Some(BlackboardValue::Float(v)) => *v,
            _ => 0.0,
        }
    }

    pub fn set_vec3(&mut self, key: &str, v: Vec3) {
        self.values.insert(key.to_string(), BlackboardValue::Vector(v));
    }
    pub fn get_vec3(&self, key: &str) -> Option<Vec3> {
        match self.values.get(key) {
            Some(BlackboardValue::Vector(v)) => Some(*v),
            _ => None,
        }
    }

    pub fn set_entity(&mut self, key: &str, id: Option<EntityId>) {
        self.values.insert(key.to_string(), BlackboardValue::Entity(id));
    }
    pub fn get_entity(&self, key: &str) -> Option<EntityId> {
        match self.values.get(key) {
            Some(BlackboardValue::Entity(id)) => *id,
            _ => None,
        }
    }

    pub fn set_state(&mut self, key: &str, s: EnemyAIState) {
        self.values.insert(key.to_string(), BlackboardValue::State(s));
    }
    pub fn get_state(&self, key: &str) -> EnemyAIState {
        match self.values.get(key) {
            Some(BlackboardValue::State(s)) => *s,
            _ => EnemyAIState::Idle,
        }
    }

    pub fn clear_key(&mut self, key: &str) {
        self.values.remove(key);
    }
}
