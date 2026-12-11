//! UE5-Style Typed Blackboard & Enemy AI State Enumeration (`E_EnemyAIState`).

use engine_core::world::EntityId;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Equivalent of UE5 Enumeration `E_EnemyAIState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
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

impl BlackboardValue {
    pub fn value_type(&self) -> BlackboardType {
        match self {
            Self::Bool(_) => BlackboardType::Bool,
            Self::Float(_) => BlackboardType::Float,
            Self::Int(_) => BlackboardType::Int,
            Self::Vector(_) => BlackboardType::Vector,
            Self::Entity(_) => BlackboardType::Entity,
            Self::State(_) => BlackboardType::State,
            Self::String(_) => BlackboardType::String,
        }
    }
}

/// Stable schema identity for reusable AI assets and blackboard inspection.
/// IDs are deterministic across runs and independent of process-local hash seeds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BlackboardKeyId(pub u64);

impl BlackboardKeyId {
    pub fn from_name(name: &str) -> Self {
        // FNV-1a 64-bit, with an explicit namespace salt to avoid a zero sentinel.
        let mut hash = 0xcbf29ce484222325_u64;
        for byte in b"red-dragon/blackboard/v1/".iter().chain(name.as_bytes()) {
            hash ^= *byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
        Self(hash.max(1))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlackboardType {
    Bool,
    Float,
    Int,
    Vector,
    Entity,
    State,
    String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlackboardKeyDef {
    pub id: BlackboardKeyId,
    pub name: String,
    pub value_type: BlackboardType,
    pub default_value: Option<BlackboardValue>,
    pub required: bool,
    pub persistent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlackboardSchemaError {
    EmptyName,
    DuplicateName(String),
    IdCollision {
        id: BlackboardKeyId,
        first: String,
        second: String,
    },
    DefaultTypeMismatch {
        name: String,
        expected: BlackboardType,
        actual: BlackboardType,
    },
}

impl std::fmt::Display for BlackboardSchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptyName => write!(f, "blackboard key name cannot be empty"),
            Self::DuplicateName(name) => write!(f, "blackboard key '{name}' is already registered"),
            Self::IdCollision { id, first, second } => write!(
                f,
                "blackboard key id {} collides for '{first}' and '{second}'",
                id.0
            ),
            Self::DefaultTypeMismatch {
                name,
                expected,
                actual,
            } => write!(
                f,
                "blackboard key '{name}' default is {actual:?}, expected {expected:?}"
            ),
        }
    }
}

impl std::error::Error for BlackboardSchemaError {}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BlackboardSchema {
    definitions: BTreeMap<BlackboardKeyId, BlackboardKeyDef>,
    names: BTreeMap<String, BlackboardKeyId>,
}

impl BlackboardSchema {
    pub fn register(
        &mut self,
        name: impl Into<String>,
        value_type: BlackboardType,
        default_value: Option<BlackboardValue>,
        required: bool,
        persistent: bool,
    ) -> Result<BlackboardKeyId, BlackboardSchemaError> {
        let name = name.into();
        if name.trim().is_empty() {
            return Err(BlackboardSchemaError::EmptyName);
        }
        if self.names.contains_key(&name) {
            return Err(BlackboardSchemaError::DuplicateName(name));
        }
        if let Some(default) = &default_value {
            if default.value_type() != value_type {
                return Err(BlackboardSchemaError::DefaultTypeMismatch {
                    name,
                    expected: value_type,
                    actual: default.value_type(),
                });
            }
        }
        let id = BlackboardKeyId::from_name(&name);
        if let Some(existing) = self.definitions.get(&id) {
            return Err(BlackboardSchemaError::IdCollision {
                id,
                first: existing.name.clone(),
                second: name,
            });
        }
        self.names.insert(name.clone(), id);
        self.definitions.insert(
            id,
            BlackboardKeyDef {
                id,
                name,
                value_type,
                default_value,
                required,
                persistent,
            },
        );
        Ok(id)
    }

    pub fn get(&self, id: BlackboardKeyId) -> Option<&BlackboardKeyDef> {
        self.definitions.get(&id)
    }

    pub fn get_by_name(&self, name: &str) -> Option<&BlackboardKeyDef> {
        self.names.get(name).and_then(|id| self.definitions.get(id))
    }

    pub fn iter(&self) -> impl Iterator<Item = &BlackboardKeyDef> {
        self.definitions.values()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlackboardValueError {
    UnknownKey(BlackboardKeyId),
    TypeMismatch {
        key: String,
        expected: BlackboardType,
        actual: BlackboardType,
    },
}

impl std::fmt::Display for BlackboardValueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownKey(id) => write!(f, "unknown blackboard key id {}", id.0),
            Self::TypeMismatch {
                key,
                expected,
                actual,
            } => write!(
                f,
                "blackboard key '{key}' requires {expected:?}, received {actual:?}"
            ),
        }
    }
}

impl std::error::Error for BlackboardValueError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlackboardValidationIssue {
    pub key: String,
    pub kind: BlackboardValidationKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlackboardValidationKind {
    MissingRequired,
    WrongType,
    UnknownKey,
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
    #[serde(default)]
    typed_values: BTreeMap<BlackboardKeyId, BlackboardValue>,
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
        self.values
            .insert(key.to_string(), BlackboardValue::Bool(v));
    }
    pub fn get_bool(&self, key: &str) -> bool {
        match self.values.get(key) {
            Some(BlackboardValue::Bool(v)) => *v,
            _ => false,
        }
    }

    pub fn set_float(&mut self, key: &str, v: f32) {
        self.values
            .insert(key.to_string(), BlackboardValue::Float(v));
    }
    pub fn get_float(&self, key: &str) -> f32 {
        match self.values.get(key) {
            Some(BlackboardValue::Float(v)) => *v,
            _ => 0.0,
        }
    }

    pub fn set_vec3(&mut self, key: &str, v: Vec3) {
        self.values
            .insert(key.to_string(), BlackboardValue::Vector(v));
    }
    pub fn get_vec3(&self, key: &str) -> Option<Vec3> {
        match self.values.get(key) {
            Some(BlackboardValue::Vector(v)) => Some(*v),
            _ => None,
        }
    }

    pub fn set_entity(&mut self, key: &str, id: Option<EntityId>) {
        self.values
            .insert(key.to_string(), BlackboardValue::Entity(id));
    }
    pub fn get_entity(&self, key: &str) -> Option<EntityId> {
        match self.values.get(key) {
            Some(BlackboardValue::Entity(id)) => *id,
            _ => None,
        }
    }

    pub fn set_state(&mut self, key: &str, s: EnemyAIState) {
        self.values
            .insert(key.to_string(), BlackboardValue::State(s));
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

    pub fn set_typed(
        &mut self,
        schema: &BlackboardSchema,
        key: BlackboardKeyId,
        value: BlackboardValue,
    ) -> Result<(), BlackboardValueError> {
        let Some(def) = schema.get(key) else {
            return Err(BlackboardValueError::UnknownKey(key));
        };
        let actual = value.value_type();
        if actual != def.value_type {
            return Err(BlackboardValueError::TypeMismatch {
                key: def.name.clone(),
                expected: def.value_type,
                actual,
            });
        }
        self.typed_values.insert(key, value);
        Ok(())
    }

    pub fn get_typed(&self, key: BlackboardKeyId) -> Option<&BlackboardValue> {
        self.typed_values.get(&key)
    }

    pub fn typed_values(&self) -> &BTreeMap<BlackboardKeyId, BlackboardValue> {
        &self.typed_values
    }

    /// Validates required keys and all stored entries against a schema without coercion.
    pub fn validate_schema(&self, schema: &BlackboardSchema) -> Vec<BlackboardValidationIssue> {
        let mut issues = Vec::new();
        for def in schema.iter() {
            match self.typed_values.get(&def.id) {
                None if def.required => issues.push(BlackboardValidationIssue {
                    key: def.name.clone(),
                    kind: BlackboardValidationKind::MissingRequired,
                }),
                Some(value) if value.value_type() != def.value_type => {
                    issues.push(BlackboardValidationIssue {
                        key: def.name.clone(),
                        kind: BlackboardValidationKind::WrongType,
                    })
                }
                _ => {}
            }
        }
        for key in self.typed_values.keys() {
            if schema.get(*key).is_none() {
                issues.push(BlackboardValidationIssue {
                    key: format!("#{}", key.0),
                    kind: BlackboardValidationKind::UnknownKey,
                });
            }
        }
        issues
    }
}

#[cfg(test)]
mod schema_tests {
    use super::*;

    #[test]
    fn typed_schema_uses_stable_ids_and_rejects_bad_types() {
        let mut schema = BlackboardSchema::default();
        let target = schema
            .register("Target", BlackboardType::Entity, None, true, true)
            .unwrap();
        assert_eq!(target, BlackboardKeyId::from_name("Target"));
        assert_eq!(
            schema.register("Target", BlackboardType::Entity, None, false, false),
            Err(BlackboardSchemaError::DuplicateName("Target".into()))
        );

        let mut bb = Blackboard::default();
        assert!(bb
            .set_typed(&schema, target, BlackboardValue::Bool(true))
            .is_err());
        assert_eq!(
            bb.validate_schema(&schema)[0].kind,
            BlackboardValidationKind::MissingRequired
        );
        bb.set_typed(&schema, target, BlackboardValue::Entity(None))
            .unwrap();
        assert!(bb.validate_schema(&schema).is_empty());
    }
}
