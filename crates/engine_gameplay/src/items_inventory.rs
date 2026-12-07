//! Items, Multi-Policy Inventory (with Atomic Transfers), Equipment, Skill Tree & Smart Objects (`engine_gameplay::items_inventory`).
//!
//! Covers:
//! - Item Definitions vs Runtime Instances (§51-§53)
//! - Inventory Foundation supporting Unlimited, SlotLimited, Grid2D (Survival Horror), WeightLimited (RPG), and Combined policies (§54-§56)
//! - Atomic `transfer_item_atomic` with rollback guaranteeing zero item duplication or loss
//! - Equipment Plugin with project-defined custom slots, attribute modifiers & granted abilities (§58)
//! - Skill Tree with ranks, prerequisites, exclusive branches, refund & circular dependency detection (§59-§60)
//! - Smart Objects with occupancy, reservation & interaction conditions (§62-§64)

use crate::foundation::{ConditionContext, ConditionExpr, Modifier};
use crate::gas::{AbilityDefinition, AbilitySystemComponent, AttributeSet};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

// ============================================================================
// 1. ITEM DEFINITIONS & INSTANCES (§51-§53)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemDefinition {
    pub id: String,
    pub name: String,
    pub category: String,
    pub weight_kg: f32,
    pub grid_size: (u8, u8),
    pub max_stack: u32,
    pub equip_slot: Option<String>,
    pub equip_modifiers: Vec<(String, Modifier)>,
    pub granted_abilities: Vec<AbilityDefinition>,
}

impl ItemDefinition {
    pub fn simple(id: impl Into<String>, name: impl Into<String>, weight_kg: f32, max_stack: u32) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            category: "Generic".into(),
            weight_kg,
            grid_size: (1, 1),
            max_stack: max_stack.max(1),
            equip_slot: None,
            equip_modifiers: Vec::new(),
            granted_abilities: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemInstance {
    pub instance_id: u64,
    pub def_id: String,
    pub quantity: u32,
    pub durability: Option<f32>,
}

// ============================================================================
// 2. MULTI-POLICY INVENTORY & ATOMIC TRANSACTIONS (§54-§56)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum InventoryPolicy {
    Unlimited,
    SlotLimited { max_slots: usize },
    Grid2D { width: u8, height: u8 },
    WeightLimited { max_weight_kg: f32 },
    Combined { max_slots: usize, max_weight_kg: f32 },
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
                let (w, h) = defs.get(&inst.def_id).map(|d| d.grid_size).unwrap_or((1, 1));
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

    pub fn can_add(&self, def: &ItemDefinition, qty: u32, defs: &HashMap<String, ItemDefinition>) -> Result<(), String> {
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
                    Err(format!("Slot limit exceeded ({} + {} > {})", self.items.len(), new_slots_needed, max_slots))
                } else {
                    Ok(())
                }
            }
            InventoryPolicy::Grid2D { width, height } => {
                let cap = (width as usize) * (height as usize);
                let add_cells = new_slots_needed * (def.grid_size.0 as usize) * (def.grid_size.1 as usize);
                let used = self.total_grid_cells(defs);
                if used + add_cells > cap {
                    Err(format!("2D Grid capacity exceeded ({} + {} > {} cells)", used, add_cells, cap))
                } else {
                    Ok(())
                }
            }
            InventoryPolicy::WeightLimited { max_weight_kg } => {
                let cur = self.total_weight(defs);
                if cur + add_weight > max_weight_kg + 1e-4 {
                    Err(format!("Weight limit exceeded ({:.1} + {:.1} > {:.1} kg)", cur, add_weight, max_weight_kg))
                } else {
                    Ok(())
                }
            }
            InventoryPolicy::Combined { max_slots, max_weight_kg } => {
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

    pub fn add_item(&mut self, def: &ItemDefinition, mut qty: u32, defs: &HashMap<String, ItemDefinition>) -> Result<(), String> {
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
                durability: Some(1.0),
            });
            qty -= chunk;
        }
        Ok(())
    }

    pub fn remove_item(&mut self, def_id: &str, mut qty: u32) -> Result<(), String> {
        if self.count_of(def_id) < qty {
            return Err(format!("Insufficient '{}' in inventory '{}'", def_id, self.id));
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
}

/// Atomic validated item transfer between two inventories: guarantees zero duplication and zero loss on failure (§56, §115).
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
    // Both pre-checks passed -> commit atomically
    from.remove_item(def_id, qty)?;
    if let Err(e) = to.add_item(def, qty, defs) {
        // Defensive rollback
        let _ = from.add_item(def, qty, defs);
        return Err(e);
    }
    Ok(())
}

// ============================================================================
// 3. EQUIPMENT PLUGIN (CUSTOM SLOTS + MODIFIERS + GRANTED ABILITIES) (§58)
// ============================================================================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EquipmentComponent {
    /// Arbitrary project-defined slot names (`"MainHand"`, `"Head"`, `"VehicleTurret"`, etc.) -> `ItemDefinition.id`.
    pub equipped_slots: BTreeMap<String, String>,
}

impl EquipmentComponent {
    pub fn equip(
        &mut self,
        def: &ItemDefinition,
        attrs: &mut AttributeSet,
        asc: &mut AbilitySystemComponent,
    ) -> Result<(), String> {
        let slot = def
            .equip_slot
            .as_ref()
            .ok_or_else(|| format!("Item '{}' is not equippable", def.id))?;
        if let Some(prev_id) = self.equipped_slots.remove(slot) {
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
        self.equipped_slots.insert(slot.clone(), def.id.clone());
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
        attrs.remove_modifiers_by_source(&format!("equip::{}", prev_id));
        if let Some(def) = defs.get(&prev_id) {
            for ab in &def.granted_abilities {
                asc.revoke_ability(&ab.id);
            }
        }
        Some(prev_id)
    }
}

// ============================================================================
// 4. SKILL TREE WITH CYCLE DETECTION & REFUND (§59-§60)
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
}

impl SkillTree {
    /// Registers a skill node after verifying the tree remains acyclic (§60).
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
                            return Err(format!("Circular skill prerequisite detected at '{}'", start));
                        }
                        stack.push(pre.as_str());
                    }
                }
            }
        }
        self.nodes.insert(node.id.clone(), node);
        Ok(())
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
// 5. INTERACTION & SMART OBJECTS (§62-§64)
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
                return Err(format!("Out of interaction range ({:.1}m > {:.1}m)", d, self.interaction_range));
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
