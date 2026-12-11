//! Quantitative Universal Gameplay Framework Benchmark Suite (`engine-cli bench-gameplay`).
//!
//! Measures end-to-end throughput, latency, and zero-allocation hot-path performance across:
//! 1. Generic Attribute Sets (1,000 actors x 10 attributes + derived formulas x 60 frames)
//! 2. Hierarchical Gameplay Tags & Stacked Periodic Gameplay Effects (1,000 actors x 60 frames)
//! 3. Gameplay Ability System + Unified Combat Swept Capsule Resolution (500 vs 500 combatants x 60 frames)
//! 4. Spatial Hash Universal Interactions (10,000 interactables x 1,000 contextual queries)
//! 5. Multi-Policy Inventory Atomic Transfers & Equipment Loadouts (10,000 operations)

use anyhow::Result;
use engine_gameplay::advanced_combat::{
    evaluate_swept_capsule_hits, CharacterHurtbox, CombatController, ComboGraphAsset,
    ComboInputKind,
};
use engine_gameplay::foundation::{
    GameplayTagContainer, GameplayTagRegistry, Modifier, ModifierOp, ModifierStackPolicy,
};
use engine_gameplay::gas::{
    AbilityCost, AbilityDefinition, AbilitySystemComponent, AttributeDef, AttributeSet,
    DerivedAttributeFormula, EffectContainer, EffectDuration, EffectStackingPolicy,
    GameplayEffectDef,
};
use engine_gameplay::interaction::{
    InteractableComponent, InteractionCondition, InteractionDefinition, InteractionInputMode,
    InteractionQueryContext, InteractionSystem,
};
use engine_gameplay::items_inventory::{
    transfer_item_atomic, EquipmentComponent, InventoryContainer, InventoryPolicy, ItemDefinition,
};
use glam::Vec3;
use serde_json::json;
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

pub fn run_gameplay_benchmarks(out_path: Option<&Path>) -> Result<()> {
    // 1. Attribute System Benchmark (1,000 actors x 10 attributes + 2 derived formulas x 60 frames)
    let mut actors_attrs: Vec<AttributeSet> = (0..1000)
        .map(|_| {
            let mut s = AttributeSet::default();
            for (id, base, max, regen) in [
                ("Health", 120.0, 200.0, 1.5),
                ("Stamina", 80.0, 100.0, 8.0),
                ("Mana", 60.0, 100.0, 3.0),
                ("Energy", 50.0, 100.0, 5.0),
                ("Strength", 18.0, 100.0, 0.0),
                ("Defense", 12.0, 100.0, 0.0),
                ("Speed", 5.5, 20.0, 0.0),
                ("FireResistance", 0.15, 0.90, 0.0),
                ("Experience", 0.0, 1_000_000.0, 0.0),
                ("AttackPower", 0.0, 500.0, 0.0),
            ] {
                s.define(AttributeDef {
                    id: id.into(),
                    base_value: base,
                    min_value: 0.0,
                    max_value: max,
                    regen_per_sec: regen,
                });
            }
            let _ = s.define_derived(DerivedAttributeFormula {
                target_attr: "AttackPower".into(),
                offset: 5.0,
                terms: vec![("Strength".into(), 2.0), ("Speed".into(), 0.5)],
            });
            s.add_modifier(
                "Strength",
                Modifier {
                    id: "buff.might".into(),
                    source_id: "aura".into(),
                    op: ModifierOp::Add,
                    magnitude: 5.0,
                    priority: 0,
                    remaining_seconds: Some(10.0),
                    stack_policy: ModifierStackPolicy::RefreshDuration,
                },
            );
            s
        })
        .collect();

    let t0 = Instant::now();
    let mut attr_events_count = 0usize;
    let mut attr_events_scratch = Vec::with_capacity(16);
    for _frame in 0..60 {
        for s in &mut actors_attrs {
            attr_events_scratch.clear();
            s.tick_into(1.0 / 60.0, &mut attr_events_scratch);
            attr_events_count += attr_events_scratch.len();
        }
    }
    let attribute_tick_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // 2. Hierarchical Tags & Stacked Periodic Gameplay Effects (1,000 actors x 60 frames)
    let mut reg = GameplayTagRegistry::new();
    let t_burn = reg.register("Status.Elemental.Burning");
    let t_immune = reg.register("Immunity.Elemental.Ice");
    let t_state_combat = reg.register("Character.State.InCombat");
    let t_query_parent = reg.register("Status.Elemental");

    let burn_def = GameplayEffectDef {
        id: "effect.burn_dot".into(),
        duration: EffectDuration::Timed {
            duration_sec: 5.0,
            period_sec: Some(0.25),
        },
        stacking: EffectStackingPolicy::RefreshDuration { max_stacks: 3 },
        base_deltas: vec![("Health".into(), -2.0)],
        ongoing_modifiers: vec![("Speed".into(), ModifierOp::Percent, -0.10)],
        granted_tags: vec![t_burn],
        immunity_tags: vec![t_immune],
    };

    let mut actor_tags: Vec<GameplayTagContainer> = (0..1000)
        .map(|_| {
            let mut c = GameplayTagContainer::default();
            c.add_tag(t_state_combat);
            c.add_temporary_tag(t_burn, 5.0);
            c
        })
        .collect();
    let mut actor_effects: Vec<EffectContainer> = (0..1000)
        .map(|i| {
            let mut ec = EffectContainer::default();
            ec.apply(
                burn_def.clone(),
                &reg,
                &mut actor_tags[i],
                &mut actors_attrs[i],
            );
            ec.apply(
                burn_def.clone(),
                &reg,
                &mut actor_tags[i],
                &mut actors_attrs[i],
            );
            ec
        })
        .collect();

    let t1 = Instant::now();
    let mut hierarchical_matches = 0usize;
    let mut expired_tags_scratch = Vec::with_capacity(8);
    for _frame in 0..60 {
        for i in 0..1000 {
            expired_tags_scratch.clear();
            actor_tags[i].tick_into(1.0 / 60.0, &mut expired_tags_scratch);
            if actor_tags[i].has_hierarchical(&reg, t_query_parent) {
                hierarchical_matches += 1;
            }
            actor_effects[i].tick_with_registry(
                1.0 / 60.0,
                Some(&reg),
                &mut actor_tags[i],
                &mut actors_attrs[i],
            );
        }
    }
    let tags_effects_tick_ms = t1.elapsed().as_secs_f64() * 1000.0;

    // 3. Ability System & Unified Combat Swept Capsule Resolution (500 attackers vs 500 defenders x 60 frames)
    let combo_graph = ComboGraphAsset::preset_unarmed_brawler();
    let strike_ability = AbilityDefinition {
        id: "ability.strike".into(),
        name: "Strike".into(),
        cooldown_sec: 0.4,
        global_cooldown_sec: 0.1,
        max_charges: 2,
        costs: vec![AbilityCost {
            attribute_id: "Stamina".into(),
            amount: 5.0,
        }],
        required_tags: vec![t_state_combat],
        blocking_tags: vec![],
        activation_tags: vec![],
        effects_on_self: vec![],
        effects_on_target: vec![],
    };

    let mut ascs: Vec<AbilitySystemComponent> = (0..1000)
        .map(|_| {
            let mut asc = AbilitySystemComponent::default();
            asc.grant_ability(strike_ability.clone());
            asc
        })
        .collect();
    let mut controllers: Vec<CombatController> = (0..1000)
        .map(|i| CombatController::new(i as u64 + 1))
        .collect();
    let defender_hurtboxes: Vec<[CharacterHurtbox; 3]> = (0..500)
        .map(|i| {
            CharacterHurtbox::humanoid_set((501 + i) as u64, Vec3::new((i as f32) * 2.0, 0.0, 1.0))
        })
        .collect();

    let t2 = Instant::now();
    let mut total_hits = 0usize;
    for frame in 0..60 {
        for i in 0..500 {
            ascs[i].tick(1.0 / 60.0);
            if frame % 20 == 0 {
                let _ = ascs[i].try_activate(
                    "ability.strike",
                    &reg,
                    &mut actor_tags[i],
                    &mut actors_attrs[i],
                    &mut actor_effects[i],
                    None,
                );
                let _ = controllers[i].request_attack(ComboInputKind::LightAttack, &combo_graph);
            }
            controllers[i].tick(1.0 / 60.0, &combo_graph);
            if let Some(node) = controllers[i].active_attack_node(&combo_graph) {
                if node.is_hitbox_active(controllers[i].node_elapsed_s) {
                    let x = (i as f32) * 2.0;
                    let max_t = node.max_targets;
                    let hits = evaluate_swept_capsule_hits(
                        (i + 1) as u64,
                        Vec3::new(x, 1.0, 0.2),
                        Vec3::new(x, 1.0, 0.5),
                        Vec3::new(x, 1.0, 0.9),
                        Vec3::new(x, 1.0, 1.3),
                        0.32,
                        max_t,
                        &defender_hurtboxes[i],
                        &mut controllers[i].hit_targets_this_swing,
                    );
                    total_hits += hits.len();
                }
            }
        }
    }
    let combat_gas_tick_ms = t2.elapsed().as_secs_f64() * 1000.0;

    // 4. Spatial Hash Universal Interactions (10,000 registered targets x 1,000 focus queries)
    let mut isys = InteractionSystem::new(8.0);
    for i in 0..10_000u64 {
        let gx = (i % 100) as f32 * 4.0;
        let gz = (i / 100) as f32 * 4.0;
        let mut comp = InteractableComponent::new(
            10_000 + i,
            format!("Interactable_{i}"),
            Vec3::new(gx, 0.0, gz),
            3.0,
        );
        comp.actions.push(InteractionDefinition {
            action_id: "use".into(),
            display_label: "Use".into(),
            input_mode: InteractionInputMode::SinglePress,
            priority: 10,
            visibility_condition: InteractionCondition::Always,
            availability_condition: InteractionCondition::MaxDistance(3.0),
            duration_s: 0.0,
            cooldown_s: 0.0,
            audio_event: None,
            vfx_event: None,
            animation_tag: None,
        });
        isys.register_target(comp);
    }

    let mut qctx = InteractionQueryContext {
        source_id: 1,
        source_pos: Vec3::ZERO,
        source_forward: Vec3::Z,
        source_strength: 20.0,
        has_line_of_sight: true,
        active_participants: 1,
        world_power_available: true,
        ..Default::default()
    };
    let t3 = Instant::now();
    let mut found_candidates = 0usize;
    for q in 0..1000 {
        qctx.source_pos = Vec3::new(((q % 100) as f32) * 4.0, 0.0, ((q / 10) as f32) * 4.0 - 1.2);
        if isys.detect_best_candidate(&qctx, 4.0, 0.15).is_some() {
            found_candidates += 1;
        }
    }
    let interaction_spatial_query_ms = t3.elapsed().as_secs_f64() * 1000.0;

    // 5. Inventory Atomic Transfers & Equipment Loadout Ops (10,000 operations)
    let mut item_defs = HashMap::new();
    let potion_def = ItemDefinition::simple("item.tonic", "Energy Tonic", 0.25, 100);
    let mut blade_def = ItemDefinition::simple("item.blade", "Heavy Blade", 3.5, 1);
    blade_def.equip_slot = Some("MainHand".into());
    blade_def.equip_modifiers.push((
        "Strength".into(),
        Modifier {
            id: "mod.blade_str".into(),
            source_id: "equip::item.blade".into(),
            op: ModifierOp::Add,
            magnitude: 12.0,
            priority: 0,
            remaining_seconds: None,
            stack_policy: ModifierStackPolicy::Replace,
        },
    ));
    item_defs.insert(potion_def.id.clone(), potion_def.clone());
    item_defs.insert(blade_def.id.clone(), blade_def.clone());

    let mut stash = InventoryContainer::new("stash", InventoryPolicy::Unlimited);
    stash.add_item(&potion_def, 50_000, &item_defs).unwrap();
    let mut bag = InventoryContainer::new(
        "player_bag",
        InventoryPolicy::Combined {
            max_slots: 64,
            max_weight_kg: 5000.0,
        },
    );
    let mut equip = EquipmentComponent::default();

    let t4 = Instant::now();
    for step in 0..5000 {
        transfer_item_atomic(&mut stash, &mut bag, "item.tonic", 1, &item_defs).unwrap();
        if step % 2 == 0 {
            equip
                .equip(&blade_def, &mut actors_attrs[0], &mut ascs[0])
                .unwrap();
        } else {
            let _ = equip.unequip("MainHand", &item_defs, &mut actors_attrs[0], &mut ascs[0]);
        }
    }
    let inventory_equip_10k_ops_ms = t4.elapsed().as_secs_f64() * 1000.0;

    let report = json!({
        "benchmark": "universal_gameplay_framework",
        "metrics": {
            "attribute_tick_1000_actors_x60_frames_ms": attribute_tick_ms,
            "attribute_tick_per_frame_1000_actors_ms": attribute_tick_ms / 60.0,
            "tags_and_effects_tick_1000_actors_x60_frames_ms": tags_effects_tick_ms,
            "tags_and_effects_per_frame_1000_actors_ms": tags_effects_tick_ms / 60.0,
            "combat_and_gas_500v500_x60_frames_ms": combat_gas_tick_ms,
            "combat_and_gas_per_frame_1000_actors_ms": combat_gas_tick_ms / 60.0,
            "interaction_spatial_10k_targets_x1000_queries_ms": interaction_spatial_query_ms,
            "inventory_and_equip_10000_atomic_ops_ms": inventory_equip_10k_ops_ms
        },
        "verification_counters": {
            "attribute_events_emitted": attr_events_count,
            "hierarchical_tag_matches": hierarchical_matches,
            "swept_capsule_hits": total_hits,
            "interaction_candidates_found": found_candidates,
            "bag_tonic_count": bag.count_of("item.tonic")
        }
    });

    if let Some(p) = out_path {
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(p, serde_json::to_string_pretty(&report)?)?;
    }
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
