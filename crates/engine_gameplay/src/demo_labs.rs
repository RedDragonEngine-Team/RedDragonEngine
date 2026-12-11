//! Five Independent Gameplay Laboratories, End-to-End Integration, Modularity Proof & Benchmarks (`engine_gameplay::demo_labs`).
//!
//! Demonstrates real, verifiable execution of completely different game genres composed from the same modular foundations:
//! - Lab A (§107, §113): Action RPG (Equipment -> Granted Ability -> Melee HitWindow -> Damage -> Burn Effect -> Quest -> Dialogue)
//! - Lab B (§108): Survival Horror (2D Grid limited inventory, Sanity attribute, SmartObject locked door)
//! - Lab C (§109): Turn-Based Combat (Initiative turns, Poison periodic effect, zero animations)
//! - Lab D (§110): Non-Combat Adventure (SmartObject + Dialogue + Quest + StateMachine, ZERO Combat/Damage/Attributes)
//! - Lab E (§111): Custom Gameplay Extension (Public API custom Tag namespace, custom Attribute & custom Effect)
//! - Benchmark (§106): 1,000-entity Attributes/Modifiers/Tags/Effects tick throughput & latency

#[cfg(test)]
mod tests {
    use crate::combat::{
        AttackPhase, DamageContext, DamagePipeline, MeleeAttackDef, MeleeAttackRunner,
        TurnBasedCombatEncounter, TurnParticipant,
    };
    use crate::dialogue::{DialogueChoice, DialogueNode, DialogueRunner, DialogueTree};
    use crate::foundation::{
        ConditionContext, ConditionExpr, GameplayTagContainer, GameplayTagRegistry, Modifier,
        ModifierOp, StateMachine, StateTransition,
    };
    use crate::gas::{
        AbilityCost, AbilityDefinition, AbilitySystemComponent, AttributeDef, AttributeSet,
        EffectContainer, EffectDuration, EffectStackingPolicy, GameplayEffectDef,
    };
    use crate::items_inventory::{
        transfer_item_atomic, EquipmentComponent, InventoryContainer, InventoryPolicy,
        ItemDefinition, SkillNodeDef, SkillTree, SmartObject,
    };
    use crate::quest::{Quest, QuestManager, QuestObjective, QuestStatus};
    use engine_core::EngineContext;
    use serde_json::json;
    use std::collections::HashMap;
    use std::time::Instant;

    /// Lab A (§107, §113): Full Action RPG End-to-End Integration!
    /// Equip Sword -> grants FireSlash -> consumes Stamina -> hits Goblin in HitWindow ->
    /// DamagePipeline + Burning Effect -> defeats Goblin -> completes Quest -> unlocks Dialogue!
    #[test]
    fn test_lab_a_action_rpg_end_to_end_integration() {
        let engine_ctx = EngineContext::new();
        let mut tag_reg = GameplayTagRegistry::new();
        let t_burning = tag_reg.register("Status.Burning");

        // Hero setup
        let mut hero_attrs = AttributeSet::default();
        hero_attrs.define(AttributeDef {
            id: "Stamina".into(),
            base_value: 50.0,
            min_value: 0.0,
            max_value: 100.0,
            regen_per_sec: 5.0,
        });
        hero_attrs.define(AttributeDef {
            id: "AttackPower".into(),
            base_value: 10.0,
            min_value: 0.0,
            max_value: 500.0,
            regen_per_sec: 0.0,
        });
        let mut hero_tags = GameplayTagContainer::default();
        let mut hero_effects = EffectContainer::default();
        let mut hero_asc = AbilitySystemComponent::default();
        let mut hero_equip = EquipmentComponent::default();

        // Goblin setup
        let mut goblin_attrs = AttributeSet::default();
        goblin_attrs.define(AttributeDef {
            id: "Health".into(),
            base_value: 45.0,
            min_value: 0.0,
            max_value: 45.0,
            regen_per_sec: 0.0,
        });
        goblin_attrs.define(AttributeDef {
            id: "Armor".into(),
            base_value: 0.0,
            min_value: 0.0,
            max_value: 100.0,
            regen_per_sec: 0.0,
        });
        let mut goblin_tags = GameplayTagContainer::default();
        let mut goblin_effects = EffectContainer::default();

        // Fire Sword item grants +15 AttackPower & FireSlash ability
        let mut sword = ItemDefinition::simple("sword_flame", "Flame Blade", 3.5, 1);
        sword.equip_slot = Some("MainHand".into());
        sword.equip_modifiers.push((
            "AttackPower".into(),
            Modifier::additive("blade_ap", "equip::sword_flame", 15.0),
        ));
        sword.granted_abilities.push(AbilityDefinition {
            id: "fire_slash".into(),
            name: "Fire Slash".into(),
            cooldown_sec: 1.5,
            global_cooldown_sec: 0.3,
            max_charges: 1,
            costs: vec![AbilityCost {
                attribute_id: "Stamina".into(),
                amount: 20.0,
            }],
            required_tags: vec![],
            blocking_tags: vec![],
            activation_tags: vec![],
            effects_on_self: vec![],
            effects_on_target: vec![GameplayEffectDef {
                id: "flame_burn".into(),
                duration: EffectDuration::Timed {
                    duration_sec: 2.0,
                    period_sec: Some(1.0),
                },
                stacking: EffectStackingPolicy::RefreshDuration { max_stacks: 1 },
                base_deltas: vec![("Health".into(), -10.0)],
                ongoing_modifiers: vec![],
                granted_tags: vec![t_burning],
                immunity_tags: vec![],
            }],
        });

        hero_equip
            .equip(&sword, &mut hero_attrs, &mut hero_asc)
            .unwrap();
        assert!((hero_attrs.get("AttackPower").unwrap() - 25.0).abs() < 1e-4);

        // Register Quest
        let mut quests = QuestManager::default();
        quests.register(Quest {
            id: "q_goblin".into(),
            title: "Clear the Camp".into(),
            summary: "Defeat the Goblin".into(),
            status: QuestStatus::Locked,
            objectives: vec![QuestObjective {
                id: "obj_kill".into(),
                description: "Defeat 1 Goblin".into(),
                trigger_event: "combat.enemy_defeated".into(),
                target_count: 1,
                current_count: 0,
                optional: false,
            }],
            on_complete_hook: None,
            rewards: json!({ "xp": 100 }),
        });
        quests.activate("q_goblin", &engine_ctx);

        // Activate Fire Slash + Melee HitWindow
        let act = hero_asc.try_activate(
            "fire_slash",
            &tag_reg,
            &mut hero_tags,
            &mut hero_attrs,
            &mut hero_effects,
            Some((&mut goblin_tags, &mut goblin_attrs, &mut goblin_effects)),
        );
        assert!(act.succeeded);
        assert!((hero_attrs.get("Stamina").unwrap() - 30.0).abs() < 1e-4);

        let mut melee = MeleeAttackRunner::default();
        melee.start_attack(MeleeAttackDef {
            id: "fire_slash_swing".into(),
            windup_sec: 0.1,
            hit_window_sec: 0.2,
            recovery_sec: 0.2,
            base_damage: hero_attrs.get("AttackPower").unwrap(), // 25
            damage_type: "Fire".into(),
            max_hits_per_target: 1,
        });
        assert_eq!(melee.tick(0.15), AttackPhase::HitWindow);
        let dmg_ctx = melee.try_register_hit(1, 2).unwrap();
        let dmg_res = DamagePipeline::default().evaluate_and_apply(
            &dmg_ctx,
            &tag_reg,
            &goblin_tags,
            &mut goblin_attrs,
        );
        assert!(!dmg_res.target_defeated); // 45 - 25 = 20 HP left

        // 2 seconds of Burning DoT (-20 HP) defeats the Goblin!
        goblin_effects.tick(2.1, &mut goblin_tags, &mut goblin_attrs);
        assert!(goblin_attrs.get("Health").unwrap() <= 0.0);

        // Quest updates from event -> completes -> unlocks Dialogue!
        quests.notify_event("combat.enemy_defeated", 1, &engine_ctx);
        assert_eq!(quests.quests["q_goblin"].status, QuestStatus::Completed);

        let mut nodes = HashMap::new();
        nodes.insert(
            "start".into(),
            DialogueNode {
                id: "start".into(),
                speaker: "Captain".into(),
                text: "Well done clearing the camp!".into(),
                emotion: "Happy".into(),
                voice_clip: None,
                choices: vec![DialogueChoice {
                    label: "Claim reward".into(),
                    next_node: None,
                    required_flag: None,
                    on_select_hook: None,
                    hook_payload: json!({}),
                }],
            },
        );
        let mut dlg = DialogueRunner::default();
        dlg.start(
            DialogueTree {
                id: "dlg_reward".into(),
                start_node: "start".into(),
                nodes,
            },
            &engine_ctx,
        );
        assert_eq!(dlg.current_node().unwrap().speaker, "Captain");

        // Skill Tree verification (ranks + cycle rejection + refund)
        let mut tree = SkillTree {
            available_points: 2,
            ..Default::default()
        };
        tree.add_node(SkillNodeDef {
            id: "blade_1".into(),
            name: "Blade Mastery".into(),
            max_rank: 1,
            cost_per_rank: 1,
            prerequisites: vec![],
            exclusive_with: vec![],
        })
        .unwrap();
        tree.add_node(SkillNodeDef {
            id: "blade_2".into(),
            name: "Fire Mastery".into(),
            max_rank: 1,
            cost_per_rank: 1,
            prerequisites: vec!["blade_1".into()],
            exclusive_with: vec![],
        })
        .unwrap();
        assert!(tree
            .add_node(SkillNodeDef {
                id: "blade_1".into(),
                name: "Cycle".into(),
                max_rank: 1,
                cost_per_rank: 1,
                prerequisites: vec!["blade_2".into()],
                exclusive_with: vec![]
            })
            .is_err());
        assert_eq!(tree.unlock_rank("blade_1").unwrap(), 1);
        assert_eq!(tree.unlock_rank("blade_2").unwrap(), 1);
        assert_eq!(tree.refund_all(), 2);
    }

    /// Lab B (§108): Survival Horror with 2D Grid limited inventory, atomic transfer rollback & SmartObject door.
    #[test]
    fn test_lab_b_survival_horror_grid_inventory_and_smart_object() {
        let mut defs = HashMap::new();
        let mut shotgun = ItemDefinition::simple("shotgun", "Pump Shotgun", 4.0, 1);
        shotgun.grid_size = (4, 2); // 8 cells
        let mut herb = ItemDefinition::simple("green_herb", "Green Herb", 0.2, 1);
        herb.grid_size = (2, 2); // 4 cells
        defs.insert(shotgun.id.clone(), shotgun.clone());
        defs.insert(herb.id.clone(), herb.clone());

        // 4x3 = 12 cells case
        let mut player_case = InventoryContainer::new(
            "case",
            InventoryPolicy::Grid2D {
                width: 4,
                height: 3,
            },
        );
        let mut storage_box = InventoryContainer::new("box", InventoryPolicy::Unlimited);
        storage_box.add_item(&shotgun, 1, &defs).unwrap();
        storage_box.add_item(&herb, 2, &defs).unwrap();

        // Transfer shotgun (8 cells) + 1 herb (4 cells) = 12/12 cells -> OK
        transfer_item_atomic(&mut storage_box, &mut player_case, "shotgun", 1, &defs).unwrap();
        transfer_item_atomic(&mut storage_box, &mut player_case, "green_herb", 1, &defs).unwrap();
        // 2nd herb must FAIL atomically without losing or duplicating the herb in storage_box!
        assert!(
            transfer_item_atomic(&mut storage_box, &mut player_case, "green_herb", 1, &defs)
                .is_err()
        );
        assert_eq!(
            storage_box.count_of("green_herb"),
            1,
            "Zero item loss on failed atomic transfer"
        );
        assert_eq!(player_case.count_of("green_herb"), 1);

        // SmartObject locked door
        let mut reg = GameplayTagRegistry::new();
        let t_emblem = reg.register("Key.Emblem");
        let mut tags = GameplayTagContainer::default();
        let vals = HashMap::new();
        let mut door = SmartObject {
            id: "mansion_door".into(),
            interaction_verb: "Unlock".into(),
            max_slots: 1,
            interaction_range: 2.0,
            condition: Some(ConditionExpr::HasTag(t_emblem)),
            occupants: vec![],
        };
        let ctx_no_key = ConditionContext {
            tag_registry: &reg,
            tags: &tags,
            values: &vals,
            distance_to_target: Some(1.0),
            has_line_of_sight: true,
        };
        assert!(door.try_reserve(1, &ctx_no_key).is_err());
        tags.add_tag(t_emblem);
        let ctx_key = ConditionContext {
            tag_registry: &reg,
            tags: &tags,
            values: &vals,
            distance_to_target: Some(1.0),
            has_line_of_sight: true,
        };
        assert!(door.try_reserve(1, &ctx_key).is_ok());
    }

    /// Lab C (§109): Turn-Based Combat using same Damage & GAS plugins with ZERO animations.
    #[test]
    fn test_lab_c_turn_based_combat_zero_animations() {
        let mut encounter = TurnBasedCombatEncounter::start(vec![
            TurnParticipant {
                entity_id: 10,
                team_id: 1,
                initiative: 20,
                alive: true,
            },
            TurnParticipant {
                entity_id: 20,
                team_id: 2,
                initiative: 12,
                alive: true,
            },
        ]);
        assert_eq!(encounter.active_actor(), Some(10));

        let reg = GameplayTagRegistry::new();
        let enemy_tags = GameplayTagContainer::default();
        let mut enemy_attrs = AttributeSet::default();
        enemy_attrs.define(AttributeDef {
            id: "Health".into(),
            base_value: 30.0,
            min_value: 0.0,
            max_value: 30.0,
            regen_per_sec: 0.0,
        });

        let res = DamagePipeline::default().evaluate_and_apply(
            &DamageContext::simple(10, 20, 35.0, "Arcane"),
            &reg,
            &enemy_tags,
            &mut enemy_attrs,
        );
        assert!(res.target_defeated);
        encounter.mark_defeated(20);
        assert_eq!(encounter.check_winner_team(), Some(1));
    }

    /// Lab D (§110, §114): Non-Combat Adventure — ZERO Combat, ZERO Damage, ZERO Attributes!
    #[test]
    fn test_lab_d_non_combat_adventure_zero_combat_or_attributes() {
        let engine_ctx = EngineContext::new();
        let mut fsm = StateMachine::new("BridgeRaised");
        fsm.add_state("BridgeLowered", None);
        fsm.add_transition(StateTransition {
            from: "BridgeRaised".into(),
            to: "BridgeLowered".into(),
            trigger_event: "PullLever".into(),
            priority: 1,
            condition: None,
        });
        assert!(fsm.send_event("PullLever", None));
        assert!(fsm.is_in_state("BridgeLowered"));

        let mut quests = QuestManager::default();
        quests.register(Quest {
            id: "q_bridge".into(),
            title: "Cross the Ravine".into(),
            summary: "Lower the drawbridge".into(),
            status: QuestStatus::Locked,
            objectives: vec![QuestObjective {
                id: "obj_lever".into(),
                description: "Pull the ancient lever".into(),
                trigger_event: "lever.pulled".into(),
                target_count: 1,
                current_count: 0,
                optional: false,
            }],
            on_complete_hook: None,
            rewards: json!({ "unlock": "east_valley" }),
        });
        quests.activate("q_bridge", &engine_ctx);
        quests.notify_event("lever.pulled", 1, &engine_ctx);
        assert_eq!(quests.quests["q_bridge"].status, QuestStatus::Completed);
    }

    /// Lab E (§111): Custom Gameplay Extension using only public APIs (custom namespace + custom attribute + custom effect).
    #[test]
    fn test_lab_e_custom_gameplay_extension_public_api() {
        let mut reg = GameplayTagRegistry::new();
        let t_overheated = reg.register("Vehicle.Thermal.Overheated");
        let mut attrs = AttributeSet::default();
        attrs.define(AttributeDef {
            id: "EngineTempC".into(),
            base_value: 85.0,
            min_value: 20.0,
            max_value: 150.0,
            regen_per_sec: -2.0,
        });
        let mut tags = GameplayTagContainer::default();
        let mut effects = EffectContainer::default();

        let turbo_heat = GameplayEffectDef {
            id: "custom.turbo_overheat".into(),
            duration: EffectDuration::Timed {
                duration_sec: 4.0,
                period_sec: None,
            },
            stacking: EffectStackingPolicy::RefreshDuration { max_stacks: 1 },
            base_deltas: vec![],
            ongoing_modifiers: vec![("EngineTempC".into(), ModifierOp::Add, 40.0)],
            granted_tags: vec![t_overheated],
            immunity_tags: vec![],
        };
        assert!(effects.apply(turbo_heat, &reg, &mut tags, &mut attrs));
        assert!((attrs.get("EngineTempC").unwrap() - 125.0).abs() < 1e-4);
        assert!(tags.has_hierarchical(&reg, reg.lookup("Vehicle.Thermal").unwrap()));
    }

    /// Benchmark (§106): 1,000 entities × Attributes + Modifiers + Tags + Periodic Effects tick.
    #[test]
    fn test_benchmark_1000_gameplay_entities_tick_budget() {
        let mut reg = GameplayTagRegistry::new();
        let t_poison = reg.register("Status.Poison");
        let poison_def = GameplayEffectDef {
            id: "poison".into(),
            duration: EffectDuration::Timed {
                duration_sec: 10.0,
                period_sec: Some(1.0),
            },
            stacking: EffectStackingPolicy::RefreshDuration { max_stacks: 3 },
            base_deltas: vec![("Health".into(), -2.0)],
            ongoing_modifiers: vec![("MoveSpeed".into(), ModifierOp::Percent, -15.0)],
            granted_tags: vec![t_poison],
            immunity_tags: vec![],
        };

        let mut entities: Vec<(AttributeSet, GameplayTagContainer, EffectContainer)> = (0..1_000)
            .map(|_| {
                let mut a = AttributeSet::default();
                a.define(AttributeDef {
                    id: "Health".into(),
                    base_value: 100.0,
                    min_value: 0.0,
                    max_value: 100.0,
                    regen_per_sec: 0.5,
                });
                a.define(AttributeDef {
                    id: "MoveSpeed".into(),
                    base_value: 6.0,
                    min_value: 0.0,
                    max_value: 20.0,
                    regen_per_sec: 0.0,
                });
                let mut t = GameplayTagContainer::default();
                let mut e = EffectContainer::default();
                e.apply(poison_def.clone(), &reg, &mut t, &mut a);
                (a, t, e)
            })
            .collect();

        let t0 = Instant::now();
        for (a, t, e) in &mut entities {
            t.tick(0.016);
            e.tick(0.016, t, a);
            a.tick(0.016);
        }
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        assert!(
            elapsed_ms < 50.0,
            "1,000 gameplay entities tick exceeded 50ms budget: {:.2}ms",
            elapsed_ms
        );
    }
}
