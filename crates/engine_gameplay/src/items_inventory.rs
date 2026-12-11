//! Universal Inventory, Containers, Configurable Equipment Slots, Consumables, Durability,
//! Metadata & Skeletal Bone-Socket Attachments (`engine_gameplay::items_inventory`) — Mandate §5.
//!
//! 100% data-driven and game-agnostic:
//! - `ItemCapabilityFlags`: configures via data whether any object is `usable`, `equippable`,
//!   `carriable`, `interactable`, or `destructible`.
//! - `SocketAttachmentSpec`: data-driven 3D mesh/material + drawn (`RightHand`) and holstered (`Spine2`)
//!   bone socket transforms.
//! - `ItemDefinition` & `ProjectItemCatalog`: serializable to/from `Content/Data/items.json` so weapons
//!   (such as a project's electric guitar, blade, or plasma rifle), accessories, and consumables are
//!   authored purely as project data assets without touching engine Rust code.
//! - `InventoryContainer` (`Unlimited`, `SlotLimited`, `Grid2D`, `WeightLimited`, `Combined`),
//!   `transfer_item_atomic`, stack split/merge, durability wear, pickup/drop, and `EquipmentComponent`.

use crate::advanced_combat::{compute_bone_socket_transform, MeleeWeaponAsset};
use crate::equipment_attach::{
    AttachmentPoseSpec, EquipmentGripMode, HeldObjectColliderSpec, SecondaryHandGripSpec,
};
use crate::foundation::{
    ConditionContext, ConditionExpr, GameplayTagContainer, GameplayTagRegistry, Modifier,
};
use crate::gas::{
    AbilityDefinition, AbilitySystemComponent, AttributeSet, EffectContainer, GameplayEffectAsset,
};
use crate::unified_combat::RangedWeaponProfile;
use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

// ============================================================================
// 1. DATA-DRIVEN ITEM CAPABILITIES, BONE SOCKETS & DEFINITIONS (§5)
// ============================================================================

/// Component/data flags configuring how an item behaves in the world and inventory (`§5`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemCapabilityFlags {
    pub usable: bool,
    pub equippable: bool,
    pub carriable: bool,
    pub interactable: bool,
    pub destructible: bool,
}

impl Default for ItemCapabilityFlags {
    fn default() -> Self {
        Self {
            usable: false,
            equippable: false,
            carriable: true,
            interactable: true,
            destructible: false,
        }
    }
}

/// Skeletal bone/socket attachment & 3D visual representation for equipped/holstered items (`§5`, `§6`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SocketAttachmentSpec {
    #[serde(default)]
    pub mesh_asset_path: Option<String>,
    #[serde(default)]
    pub mesh_key: Option<String>,
    #[serde(default)]
    pub material_name: Option<String>,
    #[serde(default = "default_unit_scale")]
    pub world_scale: [f32; 3],
    #[serde(default)]
    pub grip_mode: EquipmentGripMode,
    #[serde(default = "default_right_hand")]
    pub drawn_socket_bone: String,
    #[serde(default)]
    pub drawn_local_offset: [f32; 3],
    #[serde(default)]
    pub drawn_local_euler_rad: [f32; 3],
    #[serde(default)]
    pub holstered_socket_bone: Option<String>,
    #[serde(default)]
    pub holstered_local_offset: [f32; 3],
    #[serde(default)]
    pub holstered_local_euler_rad: [f32; 3],
    /// Secondary off-hand IK grip point in item local space (e.g. guitar neck, rifle foregrip, greatsword hilt).
    #[serde(default)]
    pub off_hand_grip: Option<SecondaryHandGripSpec>,
    /// Named alternate attachment stances (`"Rest"`, `"CombatReady"`, `"Playing"`, `"Aiming"`, `"HolsteredHip"`, etc.).
    #[serde(default)]
    pub alternate_poses: BTreeMap<String, AttachmentPoseSpec>,
    /// Transition duration (`s`) when switching between Holstered, Rest, CombatReady, and ActiveUse.
    #[serde(default = "default_attach_transition_s")]
    pub transition_duration_s: f32,
    /// Optional physical collision & swept-contact capsule for the held item.
    #[serde(default)]
    pub held_collision: Option<HeldObjectColliderSpec>,
}

fn default_attach_transition_s() -> f32 {
    0.16
}

fn default_unit_scale() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_right_hand() -> String {
    "RightHand".into()
}

impl Default for SocketAttachmentSpec {
    fn default() -> Self {
        Self {
            mesh_asset_path: None,
            mesh_key: None,
            material_name: None,
            world_scale: [1.0, 1.0, 1.0],
            grip_mode: EquipmentGripMode::OneHanded,
            drawn_socket_bone: "RightHand".into(),
            drawn_local_offset: [0.0, 0.0, 0.0],
            drawn_local_euler_rad: [0.0, 0.0, 0.0],
            holstered_socket_bone: Some("Spine2".into()),
            holstered_local_offset: [0.0, 0.12, -0.18],
            holstered_local_euler_rad: [0.0, 0.0, 0.65],
            off_hand_grip: None,
            alternate_poses: BTreeMap::new(),
            transition_duration_s: 0.16,
            held_collision: None,
        }
    }
}

impl SocketAttachmentSpec {
    /// Evaluates the exact 3D world position and rotation for this item in either drawn or holstered state.
    pub fn evaluate_world_transform(
        &self,
        drawn_in_hand: bool,
        character_pos: Vec3,
        character_rot: Quat,
        rig_scale: f32,
        bone_model_matrix: Option<Mat4>,
    ) -> (Vec3, Quat) {
        let (offset, euler) = if drawn_in_hand || self.holstered_socket_bone.is_none() {
            (self.drawn_local_offset, self.drawn_local_euler_rad)
        } else {
            (self.holstered_local_offset, self.holstered_local_euler_rad)
        };
        compute_bone_socket_transform(
            character_pos,
            character_rot,
            rig_scale,
            bone_model_matrix,
            offset,
            euler,
        )
    }
}

/// Optional initial world pickup placement authored in a project's `Content/Data/items.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldItemPlacementSpec {
    pub entity_name: String,
    pub item_def_id: String,
    /// Offset relative to player start (or world origin if `relative_to_player_start == false`).
    pub position: [f32; 3],
    #[serde(default)]
    pub euler_rad: [f32; 3],
    #[serde(default = "default_true_bool")]
    pub relative_to_player_start: bool,
    #[serde(default = "default_one_qty")]
    pub quantity: u32,
}

fn default_true_bool() -> bool {
    true
}

fn default_one_qty() -> u32 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemDefinition {
    pub id: String,
    pub name: String,
    pub category: String,
    pub weight_kg: f32,
    #[serde(default = "default_grid_1x1")]
    pub grid_size: (u8, u8),
    #[serde(default = "default_one_qty")]
    pub max_stack: u32,
    #[serde(default)]
    pub capabilities: ItemCapabilityFlags,
    pub equip_slot: Option<String>,
    /// Additional compatible slots (e.g. `["Accessory1", "Accessory2"]` or `["MainHand", "OffHand"]`).
    #[serde(default)]
    pub compatible_slots: Vec<String>,
    #[serde(default)]
    pub max_durability: Option<f32>,
    #[serde(default)]
    pub durability_wear_per_use: f32,
    #[serde(default)]
    pub destructible_health: Option<f32>,
    #[serde(default)]
    pub equip_modifiers: Vec<(String, Modifier)>,
    #[serde(default)]
    pub granted_abilities: Vec<AbilityDefinition>,
    /// IDs of `UniversalAbilityAsset` unlocked when this item is equipped.
    #[serde(default)]
    pub granted_universal_ability_ids: Vec<String>,
    /// Effects applied when consumed / used (`capabilities.usable == true`).
    #[serde(default)]
    pub consumable_effects: Vec<GameplayEffectAsset>,
    #[serde(default)]
    pub socket_attachment: Option<SocketAttachmentSpec>,
    #[serde(default)]
    pub melee_weapon_profile: Option<MeleeWeaponAsset>,
    #[serde(default)]
    pub ranged_weapon_profile: Option<RangedWeaponProfile>,
    #[serde(default)]
    pub metadata: BTreeMap<String, Value>,
}

fn default_grid_1x1() -> (u8, u8) {
    (1, 1)
}

impl ItemDefinition {
    pub fn simple(
        id: impl Into<String>,
        name: impl Into<String>,
        weight_kg: f32,
        max_stack: u32,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            category: "Generic".into(),
            weight_kg,
            grid_size: (1, 1),
            max_stack: max_stack.max(1),
            capabilities: ItemCapabilityFlags::default(),
            equip_slot: None,
            compatible_slots: Vec::new(),
            max_durability: None,
            durability_wear_per_use: 0.0,
            destructible_health: None,
            equip_modifiers: Vec::new(),
            granted_abilities: Vec::new(),
            granted_universal_ability_ids: Vec::new(),
            consumable_effects: Vec::new(),
            socket_attachment: None,
            melee_weapon_profile: None,
            ranged_weapon_profile: None,
            metadata: BTreeMap::new(),
        }
    }

    pub fn is_equippable_in_slot(&self, slot: &str) -> bool {
        if !self.capabilities.equippable
            && self.equip_slot.is_none()
            && self.compatible_slots.is_empty()
        {
            return false;
        }
        self.equip_slot.as_deref() == Some(slot) || self.compatible_slots.iter().any(|s| s == slot)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemInstance {
    pub instance_id: u64,
    pub def_id: String,
    pub quantity: u32,
    pub durability: Option<f32>,
    #[serde(default)]
    pub structural_health: Option<f32>,
    #[serde(default)]
    pub metadata: BTreeMap<String, Value>,
}

impl ItemInstance {
    pub fn is_broken(&self) -> bool {
        self.durability.is_some_and(|d| d <= 0.0)
            || self.structural_health.is_some_and(|h| h <= 0.0)
    }

    /// Applies durability wear and returns `true` if the item just broke!
    pub fn apply_wear(&mut self, wear_amount: f32) -> bool {
        if let Some(d) = &mut self.durability {
            let was_ok = *d > 0.0;
            *d = (*d - wear_amount.max(0.0)).max(0.0);
            return was_ok && *d <= 0.0;
        }
        false
    }
}

/// Complete serializable Project Item & Equipment Catalog (`Content/Data/items.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectItemCatalog {
    #[serde(default = "default_one_qty")]
    pub schema_version: u32,
    #[serde(default)]
    pub equipment_slots: Vec<String>,
    #[serde(default)]
    pub items: Vec<ItemDefinition>,
    #[serde(default)]
    pub world_placements: Vec<WorldItemPlacementSpec>,
}

impl ProjectItemCatalog {
    pub fn default_slots() -> Vec<String> {
        vec![
            "MainHand".into(),
            "OffHand".into(),
            "Head".into(),
            "Body".into(),
            "Accessory1".into(),
            "Accessory2".into(),
        ]
    }

    pub fn into_definition_map(&self) -> HashMap<String, ItemDefinition> {
        self.items
            .iter()
            .map(|d| (d.id.clone(), d.clone()))
            .collect()
    }

    pub fn validate(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let mut seen = HashSet::new();
        for item in &self.items {
            if item.id.trim().is_empty() {
                errors.push("ItemDefinition has empty id".into());
            } else if !seen.insert(item.id.clone()) {
                errors.push(format!("Duplicate ItemDefinition id '{}'", item.id));
            }
            if !item.weight_kg.is_finite() || item.weight_kg < 0.0 {
                errors.push(format!("Item '{}' has invalid weight_kg", item.id));
            }
            if item.max_stack == 0 {
                errors.push(format!("Item '{}' must have max_stack >= 1", item.id));
            }
            if item.capabilities.equippable
                && item.equip_slot.is_none()
                && item.compatible_slots.is_empty()
            {
                errors.push(format!(
                    "Equippable item '{}' has no equip_slot or compatible_slots",
                    item.id
                ));
            }
        }
        for wp in &self.world_placements {
            if !seen.contains(&wp.item_def_id) {
                errors.push(format!(
                    "World placement '{}' references unknown item_def_id '{}'",
                    wp.entity_name, wp.item_def_id
                ));
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
        let catalog: Self = serde_json::from_str(&raw)
            .map_err(|e| format!("Failed parsing '{}': {e}", path.display()))?;
        catalog.validate().map_err(|errs| errs.join("; "))?;
        Ok(catalog)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        self.validate().map_err(|errs| errs.join("; "))?;
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed creating dir '{}': {e}", parent.display()))?;
            }
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json)
            .map_err(|e| format!("Failed writing temp '{}': {e}", tmp.display()))?;
        std::fs::rename(&tmp, path)
            .map_err(|e| format!("Failed committing '{}': {e}", path.display()))
    }
}

// ============================================================================
// 2. MULTI-POLICY INVENTORY & ATOMIC TRANSACTIONS (§5)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum InventoryPolicy {
    Unlimited,
    SlotLimited {
        max_slots: usize,
    },
    Grid2D {
        width: u8,
        height: u8,
    },
    WeightLimited {
        max_weight_kg: f32,
    },
    Combined {
        max_slots: usize,
        max_weight_kg: f32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DroppedItemDescriptor {
    pub def_id: String,
    pub quantity: u32,
    pub durability: Option<f32>,
    pub metadata: BTreeMap<String, Value>,
    pub drop_world_pos: Vec3,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryContainer {
    pub id: String,
    pub policy: InventoryPolicy,
    pub items: Vec<ItemInstance>,
    next_instance_id: u64,
}

impl InventoryContainer {
    pub fn new(id: impl Into<String>, policy: InventoryPolicy) -> Self {
        Self {
            id: id.into(),
            policy,
            items: Vec::new(),
            next_instance_id: 1,
        }
    }

    pub fn total_weight(&self, defs: &HashMap<String, ItemDefinition>) -> f32 {
        self.items
            .iter()
            .map(|inst| {
                let w = defs.get(&inst.def_id).map(|d| d.weight_kg).unwrap_or(0.0);
                w * inst.quantity as f32
            })
            .sum()
    }

    pub fn total_grid_cells(&self, defs: &HashMap<String, ItemDefinition>) -> usize {
        self.items
            .iter()
            .map(|inst| {
                let (w, h) = defs
                    .get(&inst.def_id)
                    .map(|d| d.grid_size)
                    .unwrap_or((1, 1));
                (w as usize) * (h as usize)
            })
            .sum()
    }

    pub fn count_of(&self, def_id: &str) -> u32 {
        self.items
            .iter()
            .filter(|i| i.def_id == def_id)
            .map(|i| i.quantity)
            .sum()
    }

    pub fn can_add(
        &self,
        def: &ItemDefinition,
        qty: u32,
        defs: &HashMap<String, ItemDefinition>,
    ) -> Result<(), String> {
        if qty == 0 {
            return Err("Quantity must be > 0".into());
        }
        let add_weight = def.weight_kg * qty as f32;
        let existing_room: u32 = self
            .items
            .iter()
            .filter(|i| i.def_id == def.id)
            .map(|i| def.max_stack.saturating_sub(i.quantity))
            .sum();
        let remaining_for_new_slots = qty.saturating_sub(existing_room);
        let new_slots_needed = if remaining_for_new_slots == 0 {
            0
        } else {
            remaining_for_new_slots.div_ceil(def.max_stack.max(1)) as usize
        };

        match self.policy {
            InventoryPolicy::Unlimited => Ok(()),
            InventoryPolicy::SlotLimited { max_slots } => {
                if self.items.len() + new_slots_needed > max_slots {
                    Err(format!(
                        "Slot limit exceeded ({} + {} > {})",
                        self.items.len(),
                        new_slots_needed,
                        max_slots
                    ))
                } else {
                    Ok(())
                }
            }
            InventoryPolicy::Grid2D { width, height } => {
                let cap = (width as usize) * (height as usize);
                let add_cells =
                    new_slots_needed * (def.grid_size.0 as usize) * (def.grid_size.1 as usize);
                let used = self.total_grid_cells(defs);
                if used + add_cells > cap {
                    Err(format!(
                        "2D Grid capacity exceeded ({} + {} > {} cells)",
                        used, add_cells, cap
                    ))
                } else {
                    Ok(())
                }
            }
            InventoryPolicy::WeightLimited { max_weight_kg } => {
                let cur = self.total_weight(defs);
                if cur + add_weight > max_weight_kg + 1e-4 {
                    Err(format!(
                        "Weight limit exceeded ({:.1} + {:.1} > {:.1} kg)",
                        cur, add_weight, max_weight_kg
                    ))
                } else {
                    Ok(())
                }
            }
            InventoryPolicy::Combined {
                max_slots,
                max_weight_kg,
            } => {
                if self.items.len() + new_slots_needed > max_slots {
                    return Err("Combined slot limit exceeded".into());
                }
                let cur = self.total_weight(defs);
                if cur + add_weight > max_weight_kg + 1e-4 {
                    return Err("Combined weight limit exceeded".into());
                }
                Ok(())
            }
        }
    }

    pub fn add_item(
        &mut self,
        def: &ItemDefinition,
        mut qty: u32,
        defs: &HashMap<String, ItemDefinition>,
    ) -> Result<(), String> {
        self.can_add(def, qty, defs)?;
        for inst in &mut self.items {
            if inst.def_id == def.id && inst.quantity < def.max_stack {
                let add = (def.max_stack - inst.quantity).min(qty);
                inst.quantity += add;
                qty -= add;
                if qty == 0 {
                    return Ok(());
                }
            }
        }
        while qty > 0 {
            let chunk = qty.min(def.max_stack.max(1));
            let id = self.next_instance_id;
            self.next_instance_id += 1;
            self.items.push(ItemInstance {
                instance_id: id,
                def_id: def.id.clone(),
                quantity: chunk,
                durability: Some(def.max_durability.unwrap_or(100.0)),
                structural_health: def.destructible_health,
                metadata: def.metadata.clone(),
            });
            qty -= chunk;
        }
        Ok(())
    }

    pub fn remove_item(&mut self, def_id: &str, mut qty: u32) -> Result<(), String> {
        if self.count_of(def_id) < qty {
            return Err(format!(
                "Insufficient '{}' in inventory '{}'",
                def_id, self.id
            ));
        }
        for inst in &mut self.items {
            if inst.def_id == def_id && qty > 0 {
                let take = inst.quantity.min(qty);
                inst.quantity -= take;
                qty -= take;
            }
        }
        self.items.retain(|i| i.quantity > 0);
        Ok(())
    }

    /// Splits `split_qty` off an existing stack instance into a separate stack (`§5`).
    pub fn split_stack(&mut self, instance_id: u64, split_qty: u32) -> Result<u64, String> {
        if split_qty == 0 {
            return Err("Split quantity must be > 0".into());
        }
        let pos = self
            .items
            .iter()
            .position(|i| i.instance_id == instance_id)
            .ok_or_else(|| format!("Instance {} not found", instance_id))?;
        if self.items[pos].quantity <= split_qty {
            return Err("Cannot split entire stack".into());
        }
        if let InventoryPolicy::SlotLimited { max_slots }
        | InventoryPolicy::Combined { max_slots, .. } = self.policy
        {
            if self.items.len() + 1 > max_slots {
                return Err("No free slot to split stack".into());
            }
        }
        self.items[pos].quantity -= split_qty;
        let new_id = self.next_instance_id;
        self.next_instance_id += 1;
        let cloned = ItemInstance {
            instance_id: new_id,
            def_id: self.items[pos].def_id.clone(),
            quantity: split_qty,
            durability: self.items[pos].durability,
            structural_health: self.items[pos].structural_health,
            metadata: self.items[pos].metadata.clone(),
        };
        self.items.push(cloned);
        Ok(new_id)
    }

    /// Consumes 1 unit of a usable item (`capabilities.usable == true`), applying all `consumable_effects`!
    pub fn use_consumable(
        &mut self,
        def_id: &str,
        defs: &HashMap<String, ItemDefinition>,
        tag_reg: &mut GameplayTagRegistry,
        actor_tags: &mut GameplayTagContainer,
        actor_attrs: &mut AttributeSet,
        actor_effects: &mut EffectContainer,
    ) -> Result<(), String> {
        let def = defs
            .get(def_id)
            .ok_or_else(|| format!("Unknown item '{}'", def_id))?;
        if !def.capabilities.usable && def.consumable_effects.is_empty() {
            return Err(format!("Item '{}' is not usable", def_id));
        }
        self.remove_item(def_id, 1)?;
        for eff_asset in &def.consumable_effects {
            let (eff_def, rules) = eff_asset.compile(tag_reg);
            actor_effects.apply_with_rules(eff_def, rules, None, tag_reg, actor_tags, actor_attrs);
        }
        Ok(())
    }

    /// Drops `qty` of `def_id` out of the inventory at `drop_world_pos`, preserving durability & metadata (`§5`).
    pub fn drop_item(
        &mut self,
        def_id: &str,
        qty: u32,
        drop_world_pos: Vec3,
    ) -> Result<DroppedItemDescriptor, String> {
        if qty == 0 || self.count_of(def_id) < qty {
            return Err(format!("Cannot drop {}x '{}'", qty, def_id));
        }
        let sample = self
            .items
            .iter()
            .find(|i| i.def_id == def_id)
            .cloned()
            .unwrap();
        self.remove_item(def_id, qty)?;
        Ok(DroppedItemDescriptor {
            def_id: def_id.to_string(),
            quantity: qty,
            durability: sample.durability,
            metadata: sample.metadata,
            drop_world_pos,
        })
    }
}

/// Atomic validated item transfer between two inventories: guarantees zero duplication and zero loss on failure.
pub fn transfer_item_atomic(
    from: &mut InventoryContainer,
    to: &mut InventoryContainer,
    def_id: &str,
    qty: u32,
    defs: &HashMap<String, ItemDefinition>,
) -> Result<(), String> {
    let def = defs
        .get(def_id)
        .ok_or_else(|| format!("Unknown item definition '{}'", def_id))?;
    if from.count_of(def_id) < qty {
        return Err(format!("Source '{}' lacks {}x '{}'", from.id, qty, def_id));
    }
    to.can_add(def, qty, defs)?;
    from.remove_item(def_id, qty)?;
    if let Err(e) = to.add_item(def, qty, defs) {
        let _ = from.add_item(def, qty, defs);
        return Err(e);
    }
    Ok(())
}

// ============================================================================
// 3. EQUIPMENT LOADOUT (CUSTOM SLOTS + MODIFIERS + SOCKETS + ABILITIES) (§5)
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EquipmentComponent {
    /// Arbitrary project-defined slot names (`"MainHand"`, `"OffHand"`, `"Head"`, `"Body"`, `"Accessory1"`, `"Strap"`, etc.) -> `ItemDefinition.id`.
    pub equipped_slots: BTreeMap<String, String>,
    /// Allowed slot schema for this actor (if empty, any slot name is accepted).
    #[serde(default)]
    pub configured_slots: Vec<String>,
}

impl EquipmentComponent {
    pub fn with_slots(slots: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            equipped_slots: BTreeMap::new(),
            configured_slots: slots.into_iter().map(Into::into).collect(),
        }
    }

    pub fn equip(
        &mut self,
        def: &ItemDefinition,
        attrs: &mut AttributeSet,
        asc: &mut AbilitySystemComponent,
    ) -> Result<(), String> {
        let slot = def
            .equip_slot
            .as_deref()
            .or_else(|| def.compatible_slots.first().map(String::as_str))
            .ok_or_else(|| format!("Item '{}' is not equippable", def.id))?;
        self.equip_into_slot(slot, def, attrs, asc)
    }

    pub fn equip_into_slot(
        &mut self,
        slot: &str,
        def: &ItemDefinition,
        attrs: &mut AttributeSet,
        asc: &mut AbilitySystemComponent,
    ) -> Result<(), String> {
        if !self.configured_slots.is_empty() && !self.configured_slots.iter().any(|s| s == slot) {
            return Err(format!("Slot '{}' is not configured on this actor", slot));
        }
        if !def.is_equippable_in_slot(slot) {
            return Err(format!(
                "Item '{}' cannot be equipped in slot '{}'",
                def.id, slot
            ));
        }
        if let Some(prev_id) = self.equipped_slots.remove(slot) {
            attrs.remove_modifiers_by_source(&format!("equip::{}::{}", slot, prev_id));
            attrs.remove_modifiers_by_source(&format!("equip::{}", prev_id));
        }
        let src = format!("equip::{}", def.id);
        for (attr_id, m) in &def.equip_modifiers {
            let mut tagged = m.clone();
            tagged.source_id = src.clone();
            attrs.add_modifier(attr_id, tagged);
        }
        for ab in &def.granted_abilities {
            asc.grant_ability(ab.clone());
        }
        self.equipped_slots.insert(slot.to_string(), def.id.clone());
        Ok(())
    }

    pub fn unequip(
        &mut self,
        slot: &str,
        defs: &HashMap<String, ItemDefinition>,
        attrs: &mut AttributeSet,
        asc: &mut AbilitySystemComponent,
    ) -> Option<String> {
        let prev_id = self.equipped_slots.remove(slot)?;
        attrs.remove_modifiers_by_source(&format!("equip::{}::{}", slot, prev_id));
        attrs.remove_modifiers_by_source(&format!("equip::{}", prev_id));
        if let Some(def) = defs.get(&prev_id) {
            for ab in &def.granted_abilities {
                asc.revoke_ability(&ab.id);
            }
        }
        Some(prev_id)
    }

    pub fn equipped_item<'a>(
        &self,
        slot: &str,
        defs: &'a HashMap<String, ItemDefinition>,
    ) -> Option<&'a ItemDefinition> {
        let id = self.equipped_slots.get(slot)?;
        defs.get(id)
    }
}

// ============================================================================
// 4. SKILL TREE WITH CYCLE DETECTION & REFUND (§7)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillNodeDef {
    pub id: String,
    pub name: String,
    pub max_rank: u32,
    pub cost_per_rank: u32,
    pub prerequisites: Vec<String>,
    pub exclusive_with: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillTree {
    pub nodes: BTreeMap<String, SkillNodeDef>,
    pub ranks: HashMap<String, u32>,
    pub available_points: u32,
    /// Optional data-driven rewards granted per skill ID `(granted_ability_ids, attribute_bonuses)`.
    #[serde(default)]
    pub node_grants: HashMap<String, (Vec<String>, Vec<(String, f32)>)>,
}

impl SkillTree {
    /// Registers a skill node after verifying the tree remains acyclic.
    pub fn add_node(&mut self, node: SkillNodeDef) -> Result<(), String> {
        let mut temp = self.nodes.clone();
        temp.insert(node.id.clone(), node.clone());
        for start in temp.keys() {
            let mut visited = HashSet::new();
            let mut stack = vec![start.as_str()];
            while let Some(cur) = stack.pop() {
                if !visited.insert(cur) {
                    continue;
                }
                if let Some(n) = temp.get(cur) {
                    for pre in &n.prerequisites {
                        if pre == start {
                            return Err(format!(
                                "Circular skill prerequisite detected at '{}'",
                                start
                            ));
                        }
                        stack.push(pre.as_str());
                    }
                }
            }
        }
        self.nodes.insert(node.id.clone(), node);
        Ok(())
    }

    pub fn bind_node_grants(
        &mut self,
        skill_id: impl Into<String>,
        ability_ids: Vec<String>,
        attribute_deltas: Vec<(String, f32)>,
    ) {
        self.node_grants
            .insert(skill_id.into(), (ability_ids, attribute_deltas));
    }

    pub fn unlock_rank(&mut self, skill_id: &str) -> Result<u32, String> {
        let node = self
            .nodes
            .get(skill_id)
            .ok_or_else(|| format!("Unknown skill '{}'", skill_id))?;
        let cur = self.ranks.get(skill_id).copied().unwrap_or(0);
        if cur >= node.max_rank {
            return Err(format!("Skill '{}' already at max rank", skill_id));
        }
        if self.available_points < node.cost_per_rank {
            return Err("Insufficient skill points".into());
        }
        for pre in &node.prerequisites {
            if self.ranks.get(pre).copied().unwrap_or(0) == 0 {
                return Err(format!("Missing prerequisite skill '{}'", pre));
            }
        }
        for excl in &node.exclusive_with {
            if self.ranks.get(excl).copied().unwrap_or(0) > 0 {
                return Err(format!("Exclusive branch conflict with '{}'", excl));
            }
        }
        self.available_points -= node.cost_per_rank;
        let next = cur + 1;
        self.ranks.insert(skill_id.to_string(), next);
        Ok(next)
    }

    pub fn refund_all(&mut self) -> u32 {
        let mut refunded = 0u32;
        for (id, rank) in self.ranks.drain() {
            if let Some(node) = self.nodes.get(&id) {
                refunded += rank * node.cost_per_rank;
            }
        }
        self.available_points += refunded;
        refunded
    }
}

// ============================================================================
// 5. SMART OBJECT RESERVATION HELPER
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SmartObject {
    pub id: String,
    pub interaction_verb: String,
    pub max_slots: usize,
    pub interaction_range: f32,
    pub condition: Option<ConditionExpr>,
    pub occupants: Vec<u64>,
}

impl SmartObject {
    pub fn try_reserve(
        &mut self,
        entity_id: u64,
        ctx: &ConditionContext<'_>,
    ) -> Result<(), String> {
        if self.occupants.contains(&entity_id) {
            return Ok(());
        }
        if self.occupants.len() >= self.max_slots.max(1) {
            return Err(format!("SmartObject '{}' is full", self.id));
        }
        if let Some(d) = ctx.distance_to_target {
            if d > self.interaction_range {
                return Err(format!(
                    "Out of interaction range ({:.1}m > {:.1}m)",
                    d, self.interaction_range
                ));
            }
        }
        if let Some(cond) = &self.condition {
            if !cond.evaluate(ctx) {
                return Err(format!("Interaction condition not met for '{}'", self.id));
            }
        }
        self.occupants.push(entity_id);
        Ok(())
    }

    pub fn release(&mut self, entity_id: u64) {
        self.occupants.retain(|&id| id != entity_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::TagQuerySpec;
    use crate::gas::{EffectDuration, EffectStackingPolicy};

    #[test]
    fn test_data_driven_weapon_accessory_consumable_durability_split_drop_and_socket() {
        let mut reg = GameplayTagRegistry::preset_common_gameplay_tags();
        let mut tags = GameplayTagContainer::default();
        let mut attrs = AttributeSet::from_template();
        let mut effects = EffectContainer::default();
        let mut asc = AbilitySystemComponent::default();

        // 1. Author a two-handed instrument weapon purely as data (zero hardcoded game struct!)
        let mut instrument =
            ItemDefinition::simple("wpn.custom_instrument", "Electric Axesaber", 4.2, 1);
        instrument.category = "Weapon".into();
        instrument.capabilities = ItemCapabilityFlags {
            usable: false,
            equippable: true,
            carriable: true,
            interactable: true,
            destructible: true,
        };
        instrument.equip_slot = Some("MainHand".into());
        instrument.max_durability = Some(50.0);
        instrument.durability_wear_per_use = 25.0;
        instrument.equip_modifiers.push((
            "Strength".into(),
            Modifier::additive("mod.wpn_str", "equip", 10.0),
        ));
        instrument.socket_attachment = Some(SocketAttachmentSpec {
            mesh_asset_path: Some("Content/Models/custom_weapon.glb".into()),
            drawn_socket_bone: "RightHand".into(),
            drawn_local_offset: [0.02, 0.04, 0.08],
            drawn_local_euler_rad: [0.1, 1.2, 0.0],
            holstered_socket_bone: Some("Spine2".into()),
            ..Default::default()
        });
        instrument
            .metadata
            .insert("tuning".into(), serde_json::json!("Drop-D"));

        // 2. Author a multi-slot accessory & a healing consumable
        let mut ring = ItemDefinition::simple("acc.iron_band", "Iron Band", 0.1, 1);
        ring.capabilities.equippable = true;
        ring.compatible_slots = vec!["Accessory1".into(), "Accessory2".into()];
        ring.equip_modifiers.push((
            "Defense".into(),
            Modifier::additive("mod.ring_def", "equip", 5.0),
        ));

        let mut drink = ItemDefinition::simple("cons.energy_drink", "Energy Drink", 0.35, 10);
        drink.capabilities.usable = true;
        drink.consumable_effects.push(GameplayEffectAsset {
            id: "eff.restore_hp".into(),
            duration: EffectDuration::Instant,
            stacking: EffectStackingPolicy::Independent,
            priority: 0,
            base_deltas: vec![("Health".into(), 35.0)],
            ongoing_modifiers: vec![],
            granted_tags: vec![],
            immunity_tags: vec![],
            application_query: TagQuerySpec::default(),
            removal_query: None,
            dispel_tags_on_apply: vec![],
            resistance_attribute: None,
            source_scale: None,
        });

        let catalog = ProjectItemCatalog {
            schema_version: 1,
            equipment_slots: ProjectItemCatalog::default_slots(),
            items: vec![instrument.clone(), ring.clone(), drink.clone()],
            world_placements: vec![],
        };
        assert!(catalog.validate().is_ok());
        let defs = catalog.into_definition_map();

        let mut bag = InventoryContainer::new(
            "player",
            InventoryPolicy::Combined {
                max_slots: 12,
                max_weight_kg: 30.0,
            },
        );
        bag.add_item(&instrument, 1, &defs).unwrap();
        bag.add_item(&ring, 1, &defs).unwrap();
        bag.add_item(&drink, 4, &defs).unwrap();

        // Split consumable stack 4 -> 2 + 2
        let drink_inst_id = bag
            .items
            .iter()
            .find(|i| i.def_id == "cons.energy_drink")
            .unwrap()
            .instance_id;
        assert!(bag.split_stack(drink_inst_id, 2).is_ok());
        assert_eq!(bag.count_of("cons.energy_drink"), 4);

        // Damage player to 50 HP, then consume 1 Energy Drink -> 85 HP!
        attrs.set_base("Health", 50.0);
        bag.use_consumable(
            "cons.energy_drink",
            &defs,
            &mut reg,
            &mut tags,
            &mut attrs,
            &mut effects,
        )
        .unwrap();
        assert_eq!(attrs.get("Health"), Some(85.0));
        assert_eq!(bag.count_of("cons.energy_drink"), 3);

        // Equip weapon in MainHand and ring in Accessory2
        let mut equip = EquipmentComponent::with_slots(ProjectItemCatalog::default_slots());
        equip.equip(&instrument, &mut attrs, &mut asc).unwrap();
        equip
            .equip_into_slot("Accessory2", &ring, &mut attrs, &mut asc)
            .unwrap();
        assert_eq!(attrs.get("Strength"), Some(25.0));
        assert_eq!(attrs.get("Defense"), Some(15.0));

        // Evaluate drawn vs holstered bone socket transforms
        let sock = instrument.socket_attachment.as_ref().unwrap();
        let (drawn_pos, _) = sock.evaluate_world_transform(
            true,
            Vec3::ZERO,
            Quat::IDENTITY,
            1.0,
            Some(Mat4::IDENTITY),
        );
        let (holster_pos, _) = sock.evaluate_world_transform(
            false,
            Vec3::ZERO,
            Quat::IDENTITY,
            1.0,
            Some(Mat4::IDENTITY),
        );
        assert_ne!(drawn_pos, holster_pos);

        // Apply durability wear twice -> breaks on second strike, then drop item preserving metadata!
        let wpn_inst = bag
            .items
            .iter_mut()
            .find(|i| i.def_id == "wpn.custom_instrument")
            .unwrap();
        assert!(!wpn_inst.apply_wear(25.0));
        assert!(wpn_inst.apply_wear(25.0));
        assert!(wpn_inst.is_broken());

        let dropped = bag
            .drop_item("wpn.custom_instrument", 1, Vec3::new(2.0, 0.5, 3.0))
            .unwrap();
        assert_eq!(
            dropped.metadata.get("tuning"),
            Some(&serde_json::json!("Drop-D"))
        );
        assert_eq!(bag.count_of("wpn.custom_instrument"), 0);
    }
}
