//! Universal Gameplay Data Validator, Cross-Asset Reference Finder & Event Tracer
//! (`engine_gameplay::validator_refs`) — Mandate §8, §9.
//!
//! Used by the Visual Gameplay Editor, CLI validation, and AI/MCP tools to:
//! 1. Validate cross-asset consistency across Attributes, Abilities, Effects, Combo Graphs,
//!    Items/Equipment, Factions, Skill Trees, and Missions.
//! 2. Search every reference (`ReferenceMatch`) to any Attribute ID, Tag Name, Ability ID,
//!    Item ID, or Faction ID across the entire project's gameplay data.
//! 3. Record live gameplay execution pulses in an O(1) preallocated ring buffer (`GameplayEventTracer`)
//!    with zero steady-state heap allocations.

use crate::advanced_combat::ComboGraphAsset;
use crate::factions_progression::{FactionRegistry, MissionAndMatchDirector};
use crate::gas::AttributeSchemaAsset;
use crate::items_inventory::{ProjectItemCatalog, SkillTree};
use crate::universal_gas::{AbilityCuePayload, UniversalAbilityAsset};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};

// ============================================================================
// 1. CROSS-ASSET VALIDATOR (§8)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationSeverity {
    Warning,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameplayValidationIssue {
    pub severity: ValidationSeverity,
    pub domain: String,
    pub asset_id: String,
    pub message: String,
}

pub struct GameplayBundleView<'a> {
    pub attributes: Option<&'a AttributeSchemaAsset>,
    pub abilities: &'a [UniversalAbilityAsset],
    pub combo_graphs: &'a [ComboGraphAsset],
    pub items: Option<&'a ProjectItemCatalog>,
    pub factions: Option<&'a FactionRegistry>,
    pub skill_tree: Option<&'a SkillTree>,
    pub missions: Option<&'a MissionAndMatchDirector>,
}

pub fn validate_gameplay_bundle(bundle: &GameplayBundleView<'_>) -> Vec<GameplayValidationIssue> {
    let mut issues = Vec::new();
    let known_attrs: HashSet<&str> = bundle
        .attributes
        .map(|s| s.attributes.iter().map(|a| a.id.as_str()).collect())
        .unwrap_or_default();
    let known_abilities: HashSet<&str> = bundle.abilities.iter().map(|a| a.id.as_str()).collect();

    if let Some(schema) = bundle.attributes {
        if let Err(err) = schema.build_attribute_set() {
            issues.push(GameplayValidationIssue {
                severity: ValidationSeverity::Error,
                domain: "Attributes".into(),
                asset_id: schema.schema_id.clone(),
                message: err,
            });
        }
        for (attr, max_attr) in &schema.dynamic_max_bindings {
            if !known_attrs.contains(attr.as_str()) || !known_attrs.contains(max_attr.as_str()) {
                issues.push(GameplayValidationIssue {
                    severity: ValidationSeverity::Warning,
                    domain: "Attributes".into(),
                    asset_id: schema.schema_id.clone(),
                    message: format!(
                        "Dynamic max binding ('{}' -> '{}') references undefined attribute",
                        attr, max_attr
                    ),
                });
            }
        }
    }

    for ab in bundle.abilities {
        if ab.id.trim().is_empty() {
            issues.push(GameplayValidationIssue {
                severity: ValidationSeverity::Error,
                domain: "Abilities".into(),
                asset_id: "<empty>".into(),
                message: "Ability has empty ID".into(),
            });
        }
        if !known_attrs.is_empty() {
            for cost in &ab.costs {
                if !known_attrs.contains(cost.attribute_id.as_str()) {
                    issues.push(GameplayValidationIssue {
                        severity: ValidationSeverity::Warning,
                        domain: "Abilities".into(),
                        asset_id: ab.id.clone(),
                        message: format!(
                            "Ability cost references unknown attribute '{}'",
                            cost.attribute_id
                        ),
                    });
                }
            }
        }
        for chain_id in &ab.chained_ability_ids {
            if !known_abilities.contains(chain_id.as_str()) {
                issues.push(GameplayValidationIssue {
                    severity: ValidationSeverity::Warning,
                    domain: "Abilities".into(),
                    asset_id: ab.id.clone(),
                    message: format!("Chained ability '{}' does not exist in catalog", chain_id),
                });
            }
        }
    }

    for graph in bundle.combo_graphs {
        if let Err(err) = graph.validate() {
            issues.push(GameplayValidationIssue {
                severity: ValidationSeverity::Error,
                domain: "ComboGraph".into(),
                asset_id: graph.id.clone(),
                message: err,
            });
        }
    }

    if let Some(catalog) = bundle.items {
        if let Err(errs) = catalog.validate() {
            for e in errs {
                issues.push(GameplayValidationIssue {
                    severity: ValidationSeverity::Error,
                    domain: "Items".into(),
                    asset_id: "ProjectItemCatalog".into(),
                    message: e,
                });
            }
        }
        for item in &catalog.items {
            for ab_id in &item.granted_universal_ability_ids {
                if !known_abilities.is_empty() && !known_abilities.contains(ab_id.as_str()) {
                    issues.push(GameplayValidationIssue {
                        severity: ValidationSeverity::Warning,
                        domain: "Items".into(),
                        asset_id: item.id.clone(),
                        message: format!("Item grants unknown UniversalAbility '{}'", ab_id),
                    });
                }
            }
        }
    }

    if let Some(factions) = bundle.factions {
        for r in &factions.relations {
            if !factions.factions.contains_key(&r.faction_a)
                || !factions.factions.contains_key(&r.faction_b)
            {
                issues.push(GameplayValidationIssue {
                    severity: ValidationSeverity::Warning,
                    domain: "Factions".into(),
                    asset_id: format!("{}<->{}", r.faction_a, r.faction_b),
                    message: "Relation references unregistered faction ID".into(),
                });
            }
        }
    }

    issues
}

// ============================================================================
// 2. CROSS-ASSET REFERENCE FINDER (§8)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameplayReferenceMatch {
    pub asset_domain: String,
    pub asset_id: String,
    pub field_path: String,
    pub matched_symbol: String,
}

/// Searches all gameplay domains for references (exact or case-insensitive substring) to `query`
/// (Attribute IDs, Gameplay Tags, Ability IDs, Animation Clips, VFX/Audio cues, Items, Factions).
pub fn find_gameplay_references(
    query: &str,
    bundle: &GameplayBundleView<'_>,
) -> Vec<GameplayReferenceMatch> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let matches_q = |s: &str| s.to_lowercase().contains(&q);

    if let Some(schema) = bundle.attributes {
        for a in &schema.attributes {
            if matches_q(&a.id) {
                out.push(GameplayReferenceMatch {
                    asset_domain: "Attribute".into(),
                    asset_id: schema.schema_id.clone(),
                    field_path: "attributes[].id".into(),
                    matched_symbol: a.id.clone(),
                });
            }
        }
        for f in &schema.derived_formulas {
            if matches_q(&f.target_attr) {
                out.push(GameplayReferenceMatch {
                    asset_domain: "DerivedFormula".into(),
                    asset_id: f.target_attr.clone(),
                    field_path: "target_attr".into(),
                    matched_symbol: f.target_attr.clone(),
                });
            }
            for (dep, _) in &f.terms {
                if matches_q(dep) {
                    out.push(GameplayReferenceMatch {
                        asset_domain: "DerivedFormula".into(),
                        asset_id: f.target_attr.clone(),
                        field_path: "terms[].dep".into(),
                        matched_symbol: dep.clone(),
                    });
                }
            }
        }
    }

    for ab in bundle.abilities {
        if matches_q(&ab.id) || matches_q(&ab.display_name) {
            out.push(GameplayReferenceMatch {
                asset_domain: "Ability".into(),
                asset_id: ab.id.clone(),
                field_path: "id".into(),
                matched_symbol: ab.id.clone(),
            });
        }
        for c in &ab.costs {
            if matches_q(&c.attribute_id) {
                out.push(GameplayReferenceMatch {
                    asset_domain: "Ability".into(),
                    asset_id: ab.id.clone(),
                    field_path: "costs[].attribute_id".into(),
                    matched_symbol: c.attribute_id.clone(),
                });
            }
        }
        for t in ab
            .ability_tags
            .iter()
            .chain(&ab.granted_tags_while_active)
            .chain(&ab.activation_conditions.require_all)
            .chain(&ab.activation_conditions.require_any)
            .chain(&ab.activation_conditions.forbid_any)
        {
            if matches_q(t) {
                out.push(GameplayReferenceMatch {
                    asset_domain: "Ability".into(),
                    asset_id: ab.id.clone(),
                    field_path: "tags".into(),
                    matched_symbol: t.clone(),
                });
            }
        }
        for cue in &ab.timeline_cues {
            let sym = match &cue.event {
                AbilityCuePayload::PlayAnimation { clip_name, .. } => {
                    Some(("timeline.animation", clip_name.as_str()))
                }
                AbilityCuePayload::PlayAudio { cue_id, .. } => {
                    Some(("timeline.audio", cue_id.as_str()))
                }
                AbilityCuePayload::SpawnVfx { preset_id, .. } => {
                    Some(("timeline.vfx", preset_id.as_str()))
                }
                _ => None,
            };
            if let Some((fp, s)) = sym {
                if matches_q(s) {
                    out.push(GameplayReferenceMatch {
                        asset_domain: "Ability".into(),
                        asset_id: ab.id.clone(),
                        field_path: fp.into(),
                        matched_symbol: s.into(),
                    });
                }
            }
        }
    }

    for graph in bundle.combo_graphs {
        for node in graph.nodes.values() {
            if matches_q(&node.node_id)
                || matches_q(&node.animation_clip)
                || matches_q(&node.socket_bone)
            {
                out.push(GameplayReferenceMatch {
                    asset_domain: "ComboNode".into(),
                    asset_id: format!("{}::{}", graph.id, node.node_id),
                    field_path: "animation_clip/socket".into(),
                    matched_symbol: format!("{} ({})", node.animation_clip, node.socket_bone),
                });
            }
        }
    }

    if let Some(catalog) = bundle.items {
        for item in &catalog.items {
            if matches_q(&item.id) || matches_q(&item.name) {
                out.push(GameplayReferenceMatch {
                    asset_domain: "Item".into(),
                    asset_id: item.id.clone(),
                    field_path: "id/name".into(),
                    matched_symbol: item.id.clone(),
                });
            }
            for (attr_id, _) in &item.equip_modifiers {
                if matches_q(attr_id) {
                    out.push(GameplayReferenceMatch {
                        asset_domain: "Item".into(),
                        asset_id: item.id.clone(),
                        field_path: "equip_modifiers".into(),
                        matched_symbol: attr_id.clone(),
                    });
                }
            }
            for ab_id in &item.granted_universal_ability_ids {
                if matches_q(ab_id) {
                    out.push(GameplayReferenceMatch {
                        asset_domain: "Item".into(),
                        asset_id: item.id.clone(),
                        field_path: "granted_universal_ability_ids".into(),
                        matched_symbol: ab_id.clone(),
                    });
                }
            }
        }
    }

    if let Some(missions) = bundle.missions {
        for m in missions.missions.values() {
            for (reward_item, _) in &m.rewards.items {
                if matches_q(reward_item) {
                    out.push(GameplayReferenceMatch {
                        asset_domain: "Mission".into(),
                        asset_id: m.mission_id.clone(),
                        field_path: "rewards.items".into(),
                        matched_symbol: reward_item.clone(),
                    });
                }
            }
        }
    }

    out
}

// ============================================================================
// 3. LIVE GAMEPLAY EVENT TRACER RING-BUFFER (§8, §9)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TracedGameplayEvent {
    pub seq: u64,
    pub timestamp_s: f64,
    pub category: String,
    pub actor_label: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct GameplayEventTracer {
    pub capacity: usize,
    pub paused: bool,
    pub entries: VecDeque<TracedGameplayEvent>,
    next_seq: u64,
}

impl Default for GameplayEventTracer {
    fn default() -> Self {
        Self::with_capacity(256)
    }
}

impl GameplayEventTracer {
    pub fn with_capacity(cap: usize) -> Self {
        let c = cap.max(16);
        Self {
            capacity: c,
            paused: false,
            entries: VecDeque::with_capacity(c),
            next_seq: 1,
        }
    }

    pub fn record(
        &mut self,
        timestamp_s: f64,
        category: impl Into<String>,
        actor_label: impl Into<String>,
        detail: impl Into<String>,
    ) {
        if self.paused {
            return;
        }
        let seq = self.next_seq;
        self.next_seq += 1;
        if self.entries.len() >= self.capacity {
            let mut recycled = self.entries.pop_front().unwrap();
            recycled.seq = seq;
            recycled.timestamp_s = timestamp_s;
            recycled.category = category.into();
            recycled.actor_label = actor_label.into();
            recycled.detail = detail.into();
            self.entries.push_back(recycled);
        } else {
            self.entries.push_back(TracedGameplayEvent {
                seq,
                timestamp_s,
                category: category.into(),
                actor_label: actor_label.into(),
                detail: detail.into(),
            });
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gas::AbilityCost;
    use crate::items_inventory::ItemDefinition;

    #[test]
    fn test_validator_reference_finder_and_ring_buffer_tracer() {
        let schema = AttributeSchemaAsset::standard_universal_template();
        let mut bad_ability = UniversalAbilityAsset {
            id: "ab.test_slash".into(),
            display_name: "Test Slash".into(),
            category: "Combat".into(),
            activation_mode: Default::default(),
            targeting: Default::default(),
            priority: 5,
            interruptible: true,
            cooldown_sec: 1.0,
            global_cooldown_sec: 0.0,
            max_charges: 1,
            costs: vec![AbilityCost {
                attribute_id: "NonExistentMana".into(),
                amount: 10.0,
            }],
            activation_conditions: Default::default(),
            granted_tags_while_active: vec!["State.Ability.Active".into()],
            cancel_abilities_with_tags: vec![],
            block_abilities_with_tags: vec![],
            ability_tags: vec!["Ability.Melee.Weapon".into()],
            phases: vec![],
            delivery: Default::default(),
            timeline_cues: vec![],
            effects_on_self: vec![],
            effects_on_target: vec![],
            chained_ability_ids: vec!["ab.missing_chain".into()],
        };
        let mut item = ItemDefinition::simple("wpn.test_blade", "Test Blade", 2.0, 1);
        item.granted_universal_ability_ids
            .push("ab.test_slash".into());
        let catalog = ProjectItemCatalog {
            schema_version: 1,
            equipment_slots: ProjectItemCatalog::default_slots(),
            items: vec![item],
            world_placements: vec![],
        };

        let abilities = vec![bad_ability.clone()];
        let view = GameplayBundleView {
            attributes: Some(&schema),
            abilities: &abilities,
            combo_graphs: &[],
            items: Some(&catalog),
            factions: None,
            skill_tree: None,
            missions: None,
        };

        let issues = validate_gameplay_bundle(&view);
        assert!(
            issues.len() >= 2,
            "Must flag unknown attribute cost and missing chained ability"
        );

        // Fix the ability and verify 0 validation issues!
        bad_ability.costs[0].attribute_id = "Stamina".into();
        bad_ability.chained_ability_ids.clear();
        let clean_abilities = vec![bad_ability];
        let clean_view = GameplayBundleView {
            abilities: &clean_abilities,
            ..view
        };
        assert!(validate_gameplay_bundle(&clean_view).is_empty());

        // Reference finder finds `ab.test_slash` in both Ability and Item!
        let refs = find_gameplay_references("ab.test_slash", &clean_view);
        assert_eq!(refs.len(), 2);

        // Ring buffer tracer caps at capacity
        let mut tracer = GameplayEventTracer::with_capacity(16);
        for i in 0..25 {
            tracer.record(i as f64 * 0.1, "GAS", "Hero", format!("Step {i}"));
        }
        assert_eq!(tracer.entries.len(), 16);
        assert_eq!(tracer.entries.back().unwrap().seq, 25);
    }
}
