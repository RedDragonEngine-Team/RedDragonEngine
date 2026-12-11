//! Universal Capability System & Authoritative API Registry (Mandato 12 §11, §26).
//!
//! - `CapabilitySet`: compact zero-allocation `u32` bitmask representing functional contracts
//!   (`Damageable`, `Interactable`, `Drivable`, `Destructible`, `Equipable`, etc.) so systems
//!   operate on any entity possessing a capability in O(1) without knowing concrete types.
//! - `UnifiedApiRegistry`: single authoritative metadata registry describing high-level engine
//!   operations for Editor, CLI, MCP, Blueprint, Scripting & auto-generated docs.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Zero-allocation O(1) entity capability bitmask (Mandato 12 §11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
pub struct CapabilitySet(pub u32);

impl CapabilitySet {
    pub const NONE: u32 = 0;
    pub const DAMAGEABLE: u32 = 1 << 0;
    pub const HEALABLE: u32 = 1 << 1;
    pub const INTERACTABLE: u32 = 1 << 2;
    pub const EQUIPABLE: u32 = 1 << 3;
    pub const COLLECTIBLE: u32 = 1 << 4;
    pub const USABLE: u32 = 1 << 5;
    pub const DRIVABLE: u32 = 1 << 6;
    pub const CONTROLLABLE: u32 = 1 << 7;
    pub const DESTRUCTIBLE: u32 = 1 << 8;
    pub const CARRYABLE: u32 = 1 << 9;
    pub const OPENABLE: u32 = 1 << 10;
    pub const LOCKABLE: u32 = 1 << 11;
    pub const CLIMBABLE: u32 = 1 << 12;
    pub const TALKABLE: u32 = 1 << 13;
    pub const ANIMATABLE: u32 = 1 << 14;
    pub const SAVEABLE: u32 = 1 << 15;
    pub const OFFENSIVE: u32 = 1 << 16;

    #[inline]
    pub const fn new(bits: u32) -> Self {
        Self(bits)
    }

    #[inline]
    pub fn with(mut self, flag: u32) -> Self {
        self.0 |= flag;
        self
    }

    #[inline]
    pub fn insert(&mut self, flag: u32) {
        self.0 |= flag;
    }

    #[inline]
    pub fn remove(&mut self, flag: u32) {
        self.0 &= !flag;
    }

    #[inline]
    pub const fn contains(&self, flag: u32) -> bool {
        (self.0 & flag) == flag
    }

    #[inline]
    pub const fn any(&self, mask: u32) -> bool {
        (self.0 & mask) != 0
    }

    pub fn names(&self) -> Vec<&'static str> {
        let table: &[(u32, &'static str)] = &[
            (Self::DAMAGEABLE, "Damageable"),
            (Self::HEALABLE, "Healable"),
            (Self::INTERACTABLE, "Interactable"),
            (Self::EQUIPABLE, "Equipable"),
            (Self::COLLECTIBLE, "Collectible"),
            (Self::USABLE, "Usable"),
            (Self::DRIVABLE, "Drivable"),
            (Self::CONTROLLABLE, "Controllable"),
            (Self::DESTRUCTIBLE, "Destructible"),
            (Self::CARRYABLE, "Carryable"),
            (Self::OPENABLE, "Openable"),
            (Self::LOCKABLE, "Lockable"),
            (Self::CLIMBABLE, "Climbable"),
            (Self::TALKABLE, "Talkable"),
            (Self::ANIMATABLE, "Animatable"),
            (Self::SAVEABLE, "Saveable"),
            (Self::OFFENSIVE, "Offensive"),
        ];
        table
            .iter()
            .filter_map(|&(bit, name)| if self.contains(bit) { Some(name) } else { None })
            .collect()
    }
}

/// Availability scope of a registered high-level engine API operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApiAvailability {
    RuntimeAndEditor,
    EditorOnly,
    RuntimeOnly,
}

/// Parameter specification for `UnifiedApiRegistry`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiParamSpec {
    pub name: String,
    pub param_type: String,
    pub required: bool,
    pub default_value: Option<String>,
}

/// Authoritative metadata entry describing a high-level engine operation (Mandato 12 §26).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiOperationSpec {
    pub id: String,
    pub name: String,
    pub description: String,
    pub params: Vec<ApiParamSpec>,
    pub returns: String,
    pub required_capabilities: CapabilitySet,
    pub required_plugin: Option<String>,
    pub supports_undo: bool,
    pub availability: ApiAvailability,
}

/// Single authoritative API metadata registry feeding Editor, CLI, MCP, Blueprint & Docs (Mandato 12 §26).
#[derive(Debug, Default, Clone)]
pub struct UnifiedApiRegistry {
    ops: BTreeMap<String, ApiOperationSpec>,
}

impl UnifiedApiRegistry {
    pub fn with_core_operations() -> Self {
        let mut reg = Self::default();
        let core_ops = [
            (
                "world.spawn",
                "Spawn Entity",
                "Creates a composed entity in the authoritative World",
                "EntityId",
                CapabilitySet::NONE,
                true,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "world.despawn",
                "Despawn Entity",
                "Removes an entity and cleans up physics/indexes",
                "bool",
                CapabilitySet::NONE,
                true,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "gameplay.move",
                "Move Entity",
                "Moves a controllable character or object via physics/locomotion",
                "Vec3",
                CapabilitySet::CONTROLLABLE,
                false,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "gameplay.jump",
                "Jump",
                "Triggers jump impulse on a controllable character",
                "bool",
                CapabilitySet::CONTROLLABLE,
                false,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "gameplay.attack",
                "Attack",
                "Executes a melee/ability attack using an offensive capability",
                "Option<String>",
                CapabilitySet::OFFENSIVE,
                false,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "gameplay.apply_damage",
                "Apply Damage",
                "Resolves damage against any Damageable/Destructible entity",
                "f32",
                CapabilitySet::DAMAGEABLE,
                false,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "gameplay.interact",
                "Interact",
                "Triggers contextual interaction on any Interactable entity",
                "bool",
                CapabilitySet::INTERACTABLE,
                false,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "gameplay.equip",
                "Equip Item",
                "Equips an Equipable entity/item onto a character",
                "bool",
                CapabilitySet::EQUIPABLE,
                false,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "gameplay.enter_vehicle",
                "Enter Vehicle",
                "Mounts a driver onto any Drivable vehicle",
                "bool",
                CapabilitySet::DRIVABLE,
                false,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "gameplay.exit_vehicle",
                "Exit Vehicle",
                "Dismounts a driver safely from a vehicle",
                "bool",
                CapabilitySet::DRIVABLE,
                false,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "persistence.save",
                "Save Session",
                "Persists Saveable world & gameplay state to disk/slot",
                "String",
                CapabilitySet::SAVEABLE,
                false,
                ApiAvailability::RuntimeAndEditor,
            ),
            (
                "persistence.load",
                "Load Session",
                "Restores world & gameplay state from disk/slot",
                "bool",
                CapabilitySet::SAVEABLE,
                false,
                ApiAvailability::RuntimeAndEditor,
            ),
        ];
        for (id, name, desc, ret, cap, undo, avail) in core_ops {
            reg.register(ApiOperationSpec {
                id: id.into(),
                name: name.into(),
                description: desc.into(),
                params: Vec::new(),
                returns: ret.into(),
                required_capabilities: CapabilitySet::new(cap),
                required_plugin: None,
                supports_undo: undo,
                availability: avail,
            });
        }
        reg
    }

    pub fn register(&mut self, op: ApiOperationSpec) {
        self.ops.insert(op.id.clone(), op);
    }

    pub fn get(&self, id: &str) -> Option<&ApiOperationSpec> {
        self.ops.get(id)
    }

    pub fn len(&self) -> usize {
        self.ops.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    pub fn all(&self) -> impl Iterator<Item = &ApiOperationSpec> {
        self.ops.values()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capability_set_is_compact_o1_and_composable() {
        assert_eq!(std::mem::size_of::<CapabilitySet>(), 4);
        let mut caps = CapabilitySet::default()
            .with(CapabilitySet::DAMAGEABLE)
            .with(CapabilitySet::DESTRUCTIBLE)
            .with(CapabilitySet::INTERACTABLE);
        assert!(caps.contains(CapabilitySet::DAMAGEABLE | CapabilitySet::DESTRUCTIBLE));
        assert!(!caps.contains(CapabilitySet::DRIVABLE));
        caps.remove(CapabilitySet::DESTRUCTIBLE);
        assert!(!caps.contains(CapabilitySet::DESTRUCTIBLE));
        assert_eq!(caps.names(), vec!["Damageable", "Interactable"]);
    }

    #[test]
    fn unified_api_registry_exposes_authoritative_core_operations() {
        let reg = UnifiedApiRegistry::with_core_operations();
        assert!(reg.len() >= 12);
        let dmg = reg.get("gameplay.apply_damage").unwrap();
        assert!(dmg
            .required_capabilities
            .contains(CapabilitySet::DAMAGEABLE));
        assert_eq!(dmg.availability, ApiAvailability::RuntimeAndEditor);
    }
}
