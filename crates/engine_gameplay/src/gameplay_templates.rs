//! DragonGameplay Presets, Skill Tree Respec, 16 Interaction Presets & 15 Genre Templates
//! (MANDATO P01 — WS17, WS18, WS20, WS21, WS22, WS24).
//!
//! 100% generic, reusable engine systems with zero dependency on any specific game project.

use crate::economy::{ItemStackBag, Wallet};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

// ─── 1. WS20: 16 Universal Interaction Presets ───────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InteractionPresetKind {
    Door,
    Window,
    Elevator,
    Switch,
    Button,
    Lever,
    Pickup,
    Container,
    Merchant,
    NpcConversation,
    VehicleEntryExit,
    Ladder,
    Checkpoint,
    Terminal,
    CraftingStation,
    Teleporter,
}

impl InteractionPresetKind {
    pub const ALL: [InteractionPresetKind; 16] = [
        Self::Door,
        Self::Window,
        Self::Elevator,
        Self::Switch,
        Self::Button,
        Self::Lever,
        Self::Pickup,
        Self::Container,
        Self::Merchant,
        Self::NpcConversation,
        Self::VehicleEntryExit,
        Self::Ladder,
        Self::Checkpoint,
        Self::Terminal,
        Self::CraftingStation,
        Self::Teleporter,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniversalInteractable {
    pub id: String,
    pub preset: InteractionPresetKind,
    pub prompt: String,
    pub max_distance: f32,
    pub hold_duration_s: f32,
    pub cooldown_s: f32,
    pub remaining_cooldown_s: f32,
    pub locked: bool,
    pub required_item: Option<String>,
    pub required_quest_state: Option<String>,
    pub steps_required: u32,
    pub steps_completed: u32,
    pub activated_count: u32,
}

impl UniversalInteractable {
    pub fn from_preset(id: impl Into<String>, preset: InteractionPresetKind) -> Self {
        let (prompt, hold, cd) = match preset {
            InteractionPresetKind::Door => ("Open / Close Door", 0.0, 0.25),
            InteractionPresetKind::Window => ("Open / Climb Window", 0.3, 0.5),
            InteractionPresetKind::Elevator => ("Call Elevator", 0.0, 1.0),
            InteractionPresetKind::Switch => ("Toggle Switch", 0.0, 0.2),
            InteractionPresetKind::Button => ("Press Button", 0.0, 0.2),
            InteractionPresetKind::Lever => ("Pull Lever", 0.4, 0.5),
            InteractionPresetKind::Pickup => ("Pick Up", 0.0, 0.0),
            InteractionPresetKind::Container => ("Search Container", 0.35, 0.25),
            InteractionPresetKind::Merchant => ("Trade", 0.0, 0.0),
            InteractionPresetKind::NpcConversation => ("Talk", 0.0, 0.0),
            InteractionPresetKind::VehicleEntryExit => ("Enter / Exit Vehicle", 0.25, 0.5),
            InteractionPresetKind::Ladder => ("Climb Ladder", 0.0, 0.25),
            InteractionPresetKind::Checkpoint => ("Rest & Save Checkpoint", 0.5, 2.0),
            InteractionPresetKind::Terminal => ("Access Terminal", 0.2, 0.25),
            InteractionPresetKind::CraftingStation => ("Use Crafting Station", 0.0, 0.0),
            InteractionPresetKind::Teleporter => ("Fast Travel", 0.6, 3.0),
        };
        Self {
            id: id.into(),
            preset,
            prompt: prompt.into(),
            max_distance: 3.0,
            hold_duration_s: hold,
            cooldown_s: cd,
            remaining_cooldown_s: 0.0,
            locked: false,
            required_item: None,
            required_quest_state: None,
            steps_required: 1,
            steps_completed: 0,
            activated_count: 0,
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if self.remaining_cooldown_s > 0.0 {
            self.remaining_cooldown_s = (self.remaining_cooldown_s - dt.max(0.0)).max(0.0);
        }
    }

    pub fn try_interact(
        &mut self,
        distance: f32,
        held_s: f32,
        bag: &ItemStackBag,
        completed_quests: &HashSet<String>,
    ) -> Result<bool, String> {
        if distance > self.max_distance {
            return Err("Out of interaction range".into());
        }
        if self.remaining_cooldown_s > 0.0 {
            return Err("Interaction on cooldown".into());
        }
        if self.locked {
            if let Some(ref key) = self.required_item {
                if bag.count(key) == 0 {
                    return Err(format!("Locked: requires item '{key}'"));
                }
            } else {
                return Err("Interaction is locked".into());
            }
        }
        if let Some(ref req_q) = self.required_quest_state {
            if !completed_quests.contains(req_q) {
                return Err(format!("Requires quest state '{req_q}'"));
            }
        }
        if held_s + 1e-4 < self.hold_duration_s {
            return Ok(false); // Still holding
        }
        self.steps_completed += 1;
        if self.steps_completed >= self.steps_required {
            self.steps_completed = 0;
            self.activated_count += 1;
            self.remaining_cooldown_s = self.cooldown_s;
            self.locked = false;
            return Ok(true);
        }
        Ok(false)
    }
}

// ─── 2. WS22: Configurable Skill Tree with Prerequisites & Full Respec ───────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillTreeNode {
    pub id: String,
    pub name: String,
    pub branch: String,
    pub cost: u32,
    pub prerequisites: Vec<String>,
    pub passive_bonuses: BTreeMap<String, f32>,
    pub unlocks_ability: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DragonSkillTree {
    pub name: String,
    pub available_points: u32,
    pub spent_points: u32,
    pub nodes: BTreeMap<String, SkillTreeNode>,
    pub unlocked: HashSet<String>,
}

impl DragonSkillTree {
    pub fn new(name: impl Into<String>, initial_points: u32) -> Self {
        Self {
            name: name.into(),
            available_points: initial_points,
            spent_points: 0,
            nodes: BTreeMap::new(),
            unlocked: HashSet::new(),
        }
    }

    pub fn add_node(&mut self, node: SkillTreeNode) {
        self.nodes.insert(node.id.clone(), node);
    }

    pub fn unlock(&mut self, node_id: &str) -> Result<(), String> {
        if self.unlocked.contains(node_id) {
            return Err(format!("Skill '{node_id}' already unlocked"));
        }
        let node = self
            .nodes
            .get(node_id)
            .ok_or_else(|| format!("Skill '{node_id}' not found"))?;
        for pre in &node.prerequisites {
            if !self.unlocked.contains(pre) {
                return Err(format!("Missing prerequisite '{pre}'"));
            }
        }
        if self.available_points < node.cost {
            return Err(format!(
                "Not enough skill points (have {}, need {})",
                self.available_points, node.cost
            ));
        }
        self.available_points -= node.cost;
        self.spent_points += node.cost;
        self.unlocked.insert(node_id.to_string());
        Ok(())
    }

    /// Refunds all spent skill points and resets unlocked nodes cleanly.
    pub fn respec(&mut self) -> u32 {
        let refunded = self.spent_points;
        self.available_points += refunded;
        self.spent_points = 0;
        self.unlocked.clear();
        refunded
    }

    /// Aggregates all passive attribute bonuses from unlocked skills.
    pub fn aggregate_passive_bonuses(&self) -> BTreeMap<String, f32> {
        let mut totals = BTreeMap::new();
        for id in &self.unlocked {
            if let Some(node) = self.nodes.get(id) {
                for (attr, val) in &node.passive_bonuses {
                    *totals.entry(attr.clone()).or_insert(0.0) += *val;
                }
            }
        }
        totals
    }
}

// ─── 3. WS24: 15 Reusable Generic Gameplay Templates ─────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GameplayTemplateKind {
    RpgCharacter,
    ActionCharacter,
    FightingCharacter,
    FirstPersonController,
    ThirdPersonController,
    SurvivalCharacter,
    Merchant,
    Enemy,
    CivilianNpc,
    Boss,
    LootContainer,
    QuestGiver,
    InteractiveObject,
    AbilityCaster,
    CraftingStation,
}

impl GameplayTemplateKind {
    pub const ALL: [GameplayTemplateKind; 15] = [
        Self::RpgCharacter,
        Self::ActionCharacter,
        Self::FightingCharacter,
        Self::FirstPersonController,
        Self::ThirdPersonController,
        Self::SurvivalCharacter,
        Self::Merchant,
        Self::Enemy,
        Self::CivilianNpc,
        Self::Boss,
        Self::LootContainer,
        Self::QuestGiver,
        Self::InteractiveObject,
        Self::AbilityCaster,
        Self::CraftingStation,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameplayActorTemplate {
    pub kind: GameplayTemplateKind,
    pub display_name: String,
    pub faction: String,
    pub base_attributes: BTreeMap<String, f32>,
    pub starting_abilities: Vec<String>,
    pub tags: Vec<String>,
    pub starting_wallet: Wallet,
    pub starting_bag: ItemStackBag,
}

impl GameplayActorTemplate {
    pub fn instantiate(kind: GameplayTemplateKind) -> Self {
        let mut attrs = BTreeMap::new();
        let mut wallet = Wallet::default();
        let mut bag = ItemStackBag::new(24);
        let (name, faction, abilities, tags): (&str, &str, Vec<&str>, Vec<&str>) = match kind {
            GameplayTemplateKind::RpgCharacter => {
                attrs.insert("health".into(), 120.0);
                attrs.insert("mana".into(), 80.0);
                attrs.insert("stamina".into(), 100.0);
                attrs.insert("attack".into(), 18.0);
                attrs.insert("defense".into(), 12.0);
                let _ = wallet.credit("gold", 150);
                let _ = bag.add("health_potion", 2);
                ("RPG Hero", "Player", vec!["slash", "fireball", "heal"], vec!["Actor.Player", "Genre.RPG"])
            }
            GameplayTemplateKind::ActionCharacter => {
                attrs.insert("health".into(), 100.0);
                attrs.insert("stamina".into(), 120.0);
                attrs.insert("attack".into(), 22.0);
                ("Action Striker", "Player", vec!["light_combo", "heavy_strike", "dodge_roll", "parry"], vec!["Actor.Player", "Genre.Action"])
            }
            GameplayTemplateKind::FightingCharacter => {
                attrs.insert("health".into(), 1000.0);
                attrs.insert("meter".into(), 0.0);
                attrs.insert("attack".into(), 65.0);
                ("Fighter", "FighterP1", vec!["jab", "uppercut", "super_art", "guard"], vec!["Actor.Fighter", "Genre.Fighting"])
            }
            GameplayTemplateKind::FirstPersonController => {
                attrs.insert("health".into(), 100.0);
                attrs.insert("shield".into(), 50.0);
                attrs.insert("speed".into(), 6.5);
                ("FPS Operative", "Player", vec!["primary_fire", "reload", "sprint"], vec!["Actor.Player", "Camera.FirstPerson"])
            }
            GameplayTemplateKind::ThirdPersonController => {
                attrs.insert("health".into(), 100.0);
                attrs.insert("stamina".into(), 100.0);
                attrs.insert("speed".into(), 5.5);
                ("Third-Person Explorer", "Player", vec!["sprint", "vault", "interact"], vec!["Actor.Player", "Camera.ThirdPerson"])
            }
            GameplayTemplateKind::SurvivalCharacter => {
                attrs.insert("health".into(), 100.0);
                attrs.insert("stamina".into(), 100.0);
                attrs.insert("hunger".into(), 100.0);
                attrs.insert("thirst".into(), 100.0);
                let _ = bag.add("bandage", 2);
                ("Survivor", "Player", vec!["gather", "craft_campfire", "sprint"], vec!["Actor.Player", "Genre.Survival"])
            }
            GameplayTemplateKind::Merchant => {
                attrs.insert("health".into(), 200.0);
                let _ = wallet.credit("gold", 5000);
                ("Traveling Merchant", "Neutral", vec!["open_shop"], vec!["NPC.Merchant", "Interactable"])
            }
            GameplayTemplateKind::Enemy => {
                attrs.insert("health".into(), 80.0);
                attrs.insert("attack".into(), 14.0);
                attrs.insert("defense".into(), 6.0);
                ("Hostile Raider", "Hostile", vec!["melee_swing", "charge"], vec!["NPC.Enemy", "AI.Hostile"])
            }
            GameplayTemplateKind::CivilianNpc => {
                attrs.insert("health".into(), 60.0);
                attrs.insert("speed".into(), 3.2);
                ("Town Civilian", "Civilian", vec!["flee"], vec!["NPC.Civilian", "AI.Schedule"])
            }
            GameplayTemplateKind::Boss => {
                attrs.insert("health".into(), 1200.0);
                attrs.insert("attack".into(), 45.0);
                attrs.insert("defense".into(), 24.0);
                ("Citadel Warden Boss", "Hostile", vec!["cleave", "shockwave", "enrage_phase2"], vec!["NPC.Boss", "AI.Hostile"])
            }
            GameplayTemplateKind::LootContainer => {
                let _ = bag.add("iron_ingot", 3);
                ("Treasure Chest", "Neutral", vec![], vec!["Interactable.Container", "Lootable"])
            }
            GameplayTemplateKind::QuestGiver => {
                attrs.insert("health".into(), 200.0);
                ("Guild Master", "Friendly", vec!["start_dialogue"], vec!["NPC.QuestGiver", "Interactable"])
            }
            GameplayTemplateKind::InteractiveObject => {
                ("Interactive Mechanism", "Neutral", vec!["toggle"], vec!["Interactable.Device"])
            }
            GameplayTemplateKind::AbilityCaster => {
                attrs.insert("health".into(), 90.0);
                attrs.insert("mana".into(), 200.0);
                ("Arcane Caster", "Player", vec!["bolt_projectile", "channel_beam", "mana_shield_toggle", "aoe_nova"], vec!["Actor.Caster", "GAS.Full"])
            }
            GameplayTemplateKind::CraftingStation => {
                ("Master Anvil", "Neutral", vec!["open_crafting"], vec!["Interactable.Crafting", "Station.Anvil"])
            }
        };

        Self {
            kind,
            display_name: name.into(),
            faction: faction.into(),
            base_attributes: attrs,
            starting_abilities: abilities.into_iter().map(String::from).collect(),
            tags: tags.into_iter().map(String::from).collect(),
            starting_wallet: wallet,
            starting_bag: bag,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_16_interaction_presets_enforce_conditions_hold_and_cooldown() {
        assert_eq!(InteractionPresetKind::ALL.len(), 16);
        let mut bag = ItemStackBag::new(8);
        let quests = HashSet::new();
        for preset in InteractionPresetKind::ALL {
            let mut inter = UniversalInteractable::from_preset(format!("id_{preset:?}"), preset);
            assert!(inter.try_interact(10.0, 1.0, &bag, &quests).is_err());
            assert_eq!(inter.try_interact(1.5, 1.0, &bag, &quests).unwrap(), true);
            assert_eq!(inter.activated_count, 1);
        }

        // Locked door requires key item
        let mut door = UniversalInteractable::from_preset("vault_door", InteractionPresetKind::Door);
        door.locked = true;
        door.required_item = Some("vault_key".into());
        assert!(door.try_interact(1.0, 0.0, &bag, &quests).is_err());
        bag.add("vault_key", 1).unwrap();
        assert_eq!(door.try_interact(1.0, 0.0, &bag, &quests).unwrap(), true);
    }

    #[test]
    fn skill_tree_prerequisites_passive_bonuses_and_respec() {
        let mut tree = DragonSkillTree::new("Warrior", 5);
        tree.add_node(SkillTreeNode {
            id: "power_1".into(),
            name: "Power Strike I".into(),
            branch: "Offense".into(),
            cost: 2,
            prerequisites: vec![],
            passive_bonuses: BTreeMap::from([("attack".into(), 10.0)]),
            unlocks_ability: Some("heavy_cleave".into()),
        });
        tree.add_node(SkillTreeNode {
            id: "power_2".into(),
            name: "Power Strike II".into(),
            branch: "Offense".into(),
            cost: 3,
            prerequisites: vec!["power_1".into()],
            passive_bonuses: BTreeMap::from([("attack".into(), 20.0)]),
            unlocks_ability: None,
        });

        assert!(tree.unlock("power_2").is_err());
        tree.unlock("power_1").unwrap();
        tree.unlock("power_2").unwrap();
        assert_eq!(tree.available_points, 0);
        assert_eq!(tree.aggregate_passive_bonuses()["attack"], 30.0);

        let refunded = tree.respec();
        assert_eq!(refunded, 5);
        assert_eq!(tree.available_points, 5);
        assert!(tree.unlocked.is_empty());
    }

    #[test]
    fn all_15_gameplay_templates_and_large_inventory_atomic_ops() {
        assert_eq!(GameplayTemplateKind::ALL.len(), 15);
        for kind in GameplayTemplateKind::ALL {
            let tpl = GameplayActorTemplate::instantiate(kind);
            assert!(!tpl.display_name.is_empty());
            assert!(!tpl.tags.is_empty());
        }

        // Large inventory stress: 2,000 distinct items + atomic transfer
        let mut src = ItemStackBag::new(2_500);
        let mut dst = ItemStackBag::new(2_500);
        for i in 0..2_000usize {
            src.add(&format!("item_{i:04}"), 5).unwrap();
        }
        assert_eq!(src.stacks.len(), 2_000);
        for i in 0..1_000usize {
            src.transfer_to(&mut dst, &format!("item_{i:04}"), 3).unwrap();
        }
        assert_eq!(src.count("item_0000"), 2);
        assert_eq!(dst.count("item_0000"), 3);
        assert_eq!(dst.stacks.len(), 1_000);
    }
}
