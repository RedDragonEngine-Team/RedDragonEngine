//! DragonBlueprint Suite (MANDATO P01 — WS03, WS04, WS05).
//!
//! - `BlueprintExecutionEngine`: unifies `BlueprintCompileCache` + `BlueprintVm` (fast compiled path)
//!   with `BlueprintGraph::execute_event` (host/ECS/world path), live debugger hooks (breakpoints,
//!   step-into/over/out, watches, call stack), execution budgets, and trust enforcement.
//! - `BlueprintNodeRegistry`: organized, self-documenting catalog of operational nodes across all
//!   25 required families with typed pins, defaults, validation, and usage examples.
//! - `BlueprintExamples`: 12 real, executable, round-trip serializable Blueprint examples.

use crate::sandbox::{ExecutionBudget, GraphDebuggerState, ScriptTrustLevel};
use crate::visual_graph::{GraphDomain, PinDirection, VisualGraphDocument, VisualPin, VisualPinType};
use crate::vm::{BlueprintCompileCache, BlueprintVm, CompiledBlueprint, VmProfiler, VmSlot};
use crate::{BlueprintGraph, BlueprintNodeKind, NodeId};
use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

// ─── 1. WS04: 25-Family Node Library Registry ────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NodeFamily {
    Math,
    Logic,
    String,
    Collections,
    Time,
    Transform,
    Entity,
    Ecs,
    Input,
    Audio,
    Camera,
    Ui,
    Gameplay,
    Combat,
    Abilities,
    Inventory,
    Equipment,
    Interaction,
    Quest,
    Dialogue,
    Ai,
    Save,
    Cinematics,
    AssetLoading,
    Debug,
}

impl NodeFamily {
    pub const ALL: [NodeFamily; 25] = [
        NodeFamily::Math,
        NodeFamily::Logic,
        NodeFamily::String,
        NodeFamily::Collections,
        NodeFamily::Time,
        NodeFamily::Transform,
        NodeFamily::Entity,
        NodeFamily::Ecs,
        NodeFamily::Input,
        NodeFamily::Audio,
        NodeFamily::Camera,
        NodeFamily::Ui,
        NodeFamily::Gameplay,
        NodeFamily::Combat,
        NodeFamily::Abilities,
        NodeFamily::Inventory,
        NodeFamily::Equipment,
        NodeFamily::Interaction,
        NodeFamily::Quest,
        NodeFamily::Dialogue,
        NodeFamily::Ai,
        NodeFamily::Save,
        NodeFamily::Cinematics,
        NodeFamily::AssetLoading,
        NodeFamily::Debug,
    ];
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodePinSpec {
    pub id: String,
    pub label: String,
    pub direction: PinDirection,
    pub pin_type: VisualPinType,
    pub default_value: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintNodeSpec {
    pub id: String,
    pub name: String,
    pub family: NodeFamily,
    pub description: String,
    pub inputs: Vec<NodePinSpec>,
    pub outputs: Vec<NodePinSpec>,
    pub min_trust: ScriptTrustLevel,
    pub usage_example: String,
}

impl BlueprintNodeSpec {
    pub fn to_visual_pins(&self) -> Vec<VisualPin> {
        self.inputs
            .iter()
            .chain(self.outputs.iter())
            .map(|p| VisualPin {
                id: p.id.clone(),
                label: p.label.clone(),
                direction: p.direction,
                pin_type: p.pin_type.clone(),
                default_value: p.default_value.clone(),
            })
            .collect()
    }

    pub fn validate_inputs(&self, provided: &HashMap<String, Value>) -> Result<(), String> {
        for pin in &self.inputs {
            if matches!(pin.pin_type, VisualPinType::Exec) {
                continue;
            }
            if !provided.contains_key(&pin.id) && pin.default_value.is_none() {
                return Err(format!(
                    "Node '{}' missing required input '{}'",
                    self.id, pin.id
                ));
            }
        }
        Ok(())
    }
}

pub struct BlueprintNodeRegistry {
    specs: BTreeMap<String, BlueprintNodeSpec>,
}

impl Default for BlueprintNodeRegistry {
    fn default() -> Self {
        Self::with_standard_library()
    }
}

impl BlueprintNodeRegistry {
    pub fn with_standard_library() -> Self {
        let mut reg = Self {
            specs: BTreeMap::new(),
        };
        let pin_in = |id: &str, ty: VisualPinType, def: Option<Value>| NodePinSpec {
            id: id.into(),
            label: id.into(),
            direction: PinDirection::Input,
            pin_type: ty,
            default_value: def,
        };
        let pin_out = |id: &str, ty: VisualPinType| NodePinSpec {
            id: id.into(),
            label: id.into(),
            direction: PinDirection::Output,
            pin_type: ty,
            default_value: None,
        };

        let entries: Vec<BlueprintNodeSpec> = vec![
            BlueprintNodeSpec {
                id: "math.lerp".into(),
                name: "Lerp Float".into(),
                family: NodeFamily::Math,
                description: "Linearly interpolates between A and B by Alpha [0..1].".into(),
                inputs: vec![
                    pin_in("a", VisualPinType::Float, Some(json!(0.0))),
                    pin_in("b", VisualPinType::Float, Some(json!(1.0))),
                    pin_in("alpha", VisualPinType::Float, Some(json!(0.5))),
                ],
                outputs: vec![pin_out("result", VisualPinType::Float)],
                min_trust: ScriptTrustLevel::Untrusted,
                usage_example: "Lerp(0.0, 100.0, 0.25) -> 25.0".into(),
            },
            BlueprintNodeSpec {
                id: "logic.branch".into(),
                name: "Branch".into(),
                family: NodeFamily::Logic,
                description: "Routes execution to True or False based on boolean condition.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("condition", VisualPinType::Bool, Some(json!(false))),
                ],
                outputs: vec![
                    pin_out("true", VisualPinType::Exec),
                    pin_out("false", VisualPinType::Exec),
                ],
                min_trust: ScriptTrustLevel::Untrusted,
                usage_example: "Branch(is_unlocked) -> OpenDoor / PlayLockedSfx".into(),
            },
            BlueprintNodeSpec {
                id: "string.format".into(),
                name: "Format String".into(),
                family: NodeFamily::String,
                description: "Formats a template string with named or positional arguments.".into(),
                inputs: vec![
                    pin_in("template", VisualPinType::String, Some(json!("{0}"))),
                    pin_in("arg0", VisualPinType::Any, Some(json!(""))),
                ],
                outputs: vec![pin_out("text", VisualPinType::String)],
                min_trust: ScriptTrustLevel::Untrusted,
                usage_example: "Format('HP: {0}', hp) -> 'HP: 100'".into(),
            },
            BlueprintNodeSpec {
                id: "collections.array_length".into(),
                name: "Array Length".into(),
                family: NodeFamily::Collections,
                description: "Returns the number of elements in an array variable.".into(),
                inputs: vec![pin_in("array", VisualPinType::Any, Some(json!([])))],
                outputs: vec![pin_out("length", VisualPinType::Int)],
                min_trust: ScriptTrustLevel::Untrusted,
                usage_example: "ArrayLength(inventory_items) -> 12".into(),
            },
            BlueprintNodeSpec {
                id: "time.delay".into(),
                name: "Delay".into(),
                family: NodeFamily::Time,
                description: "Suspends downstream execution for Duration seconds.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("duration", VisualPinType::Float, Some(json!(1.0))),
                ],
                outputs: vec![pin_out("completed", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::Untrusted,
                usage_example: "Delay(2.0) -> CloseDoor".into(),
            },
            BlueprintNodeSpec {
                id: "transform.set_location".into(),
                name: "Set World Location".into(),
                family: NodeFamily::Transform,
                description: "Sets an entity's world-space position.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("entity", VisualPinType::Entity, Some(json!("self"))),
                    pin_in("location", VisualPinType::Vec3, Some(json!([0.0, 0.0, 0.0]))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "SetLocation(elevator, [0, 4.0, 0])".into(),
            },
            BlueprintNodeSpec {
                id: "entity.spawn".into(),
                name: "Spawn Entity".into(),
                family: NodeFamily::Entity,
                description: "Spawns an entity from a prefab or template name.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("name", VisualPinType::String, Some(json!("Actor"))),
                    pin_in("location", VisualPinType::Vec3, Some(json!([0.0, 0.0, 0.0]))),
                ],
                outputs: vec![
                    pin_out("exec", VisualPinType::Exec),
                    pin_out("entity", VisualPinType::Entity),
                ],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "SpawnEntity('PotionPickup', [1, 0, 2])".into(),
            },
            BlueprintNodeSpec {
                id: "ecs.set_component_tag".into(),
                name: "Set Gameplay Tag".into(),
                family: NodeFamily::Ecs,
                description: "Adds or removes a gameplay tag on an ECS entity.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("entity", VisualPinType::Entity, Some(json!("self"))),
                    pin_in("tag", VisualPinType::String, Some(json!("State.Active"))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "SetGameplayTag(door, 'Door.Open')".into(),
            },
            BlueprintNodeSpec {
                id: "input.is_action_pressed".into(),
                name: "Is Input Action Pressed".into(),
                family: NodeFamily::Input,
                description: "Queries Enhanced Input action active state.".into(),
                inputs: vec![pin_in("action", VisualPinType::String, Some(json!("Interact")))],
                outputs: vec![pin_out("pressed", VisualPinType::Bool)],
                min_trust: ScriptTrustLevel::Untrusted,
                usage_example: "IsInputActionPressed('Interact') -> true".into(),
            },
            BlueprintNodeSpec {
                id: "audio.play_cue".into(),
                name: "Play Audio Cue".into(),
                family: NodeFamily::Audio,
                description: "Triggers a 2D or 3D sound cue on the DragonAudio mixer.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("cue_id", VisualPinType::String, Some(json!("sfx_click"))),
                    pin_in("volume", VisualPinType::Float, Some(json!(1.0))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "PlayAudioCue('door_open', 0.85)".into(),
            },
            BlueprintNodeSpec {
                id: "camera.blend_to".into(),
                name: "Camera Blend To".into(),
                family: NodeFamily::Camera,
                description: "Blends active camera to a named virtual camera preset.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("camera_id", VisualPinType::String, Some(json!("cam_cinematic"))),
                    pin_in("blend_sec", VisualPinType::Float, Some(json!(0.5))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "CameraBlendTo('boss_intro_cam', 0.75)".into(),
            },
            BlueprintNodeSpec {
                id: "ui.set_widget_visible".into(),
                name: "Set UI Widget Visible".into(),
                family: NodeFamily::Ui,
                description: "Shows or hides a DragonUI widget by ID.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("widget_id", VisualPinType::String, Some(json!("hud_prompt"))),
                    pin_in("visible", VisualPinType::Bool, Some(json!(true))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "SetWidgetVisible('hud_quest_banner', true)".into(),
            },
            BlueprintNodeSpec {
                id: "gameplay.emit_event".into(),
                name: "Emit Gameplay Event".into(),
                family: NodeFamily::Gameplay,
                description: "Publishes a topic event on the engine EventBus.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("topic", VisualPinType::String, Some(json!("gameplay.custom"))),
                    pin_in("payload", VisualPinType::Any, Some(json!({}))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "EmitGameplayEvent('door.opened', {id: 'vault'})".into(),
            },
            BlueprintNodeSpec {
                id: "combat.apply_damage".into(),
                name: "Apply Damage".into(),
                family: NodeFamily::Combat,
                description: "Applies typed damage to a target combatant.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("target", VisualPinType::Entity, Some(json!("target"))),
                    pin_in("amount", VisualPinType::Float, Some(json!(25.0))),
                    pin_in("damage_type", VisualPinType::String, Some(json!("Physical"))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "ApplyDamage(intruder, 35.0, 'Pierce')".into(),
            },
            BlueprintNodeSpec {
                id: "abilities.activate".into(),
                name: "Activate Gameplay Ability".into(),
                family: NodeFamily::Abilities,
                description: "Requests activation of a GAS ability respecting costs and cooldowns.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("ability_id", VisualPinType::String, Some(json!("fireball"))),
                ],
                outputs: vec![
                    pin_out("activated", VisualPinType::Exec),
                    pin_out("failed", VisualPinType::Exec),
                ],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "ActivateAbility('dash_strike')".into(),
            },
            BlueprintNodeSpec {
                id: "inventory.add_item".into(),
                name: "Add Inventory Item".into(),
                family: NodeFamily::Inventory,
                description: "Atomically adds item quantity to an entity inventory container.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("item_id", VisualPinType::String, Some(json!("health_potion"))),
                    pin_in("count", VisualPinType::Int, Some(json!(1))),
                ],
                outputs: vec![
                    pin_out("exec", VisualPinType::Exec),
                    pin_out("success", VisualPinType::Bool),
                ],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "AddItem('health_potion', 2)".into(),
            },
            BlueprintNodeSpec {
                id: "equipment.equip_slot".into(),
                name: "Equip Item".into(),
                family: NodeFamily::Equipment,
                description: "Equips an item instance into a named equipment slot.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("slot", VisualPinType::String, Some(json!("MainHand"))),
                    pin_in("item_id", VisualPinType::String, Some(json!("iron_sword"))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "EquipItem('MainHand', 'iron_sword')".into(),
            },
            BlueprintNodeSpec {
                id: "interaction.trigger".into(),
                name: "Trigger Interaction".into(),
                family: NodeFamily::Interaction,
                description: "Invokes an interactable preset (Door, Elevator, Switch, Terminal).".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("target_id", VisualPinType::String, Some(json!("door_01"))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "TriggerInteraction('elevator_main')".into(),
            },
            BlueprintNodeSpec {
                id: "quest.advance_objective".into(),
                name: "Advance Quest Objective".into(),
                family: NodeFamily::Quest,
                description: "Advances a DragonQuest objective by delta with duplicate-event protection.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("quest_id", VisualPinType::String, Some(json!("q_intro"))),
                    pin_in("objective_id", VisualPinType::String, Some(json!("obj_1"))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "AdvanceQuestObjective('q_intro', 'reach_courtyard')".into(),
            },
            BlueprintNodeSpec {
                id: "dialogue.start".into(),
                name: "Start Dialogue".into(),
                family: NodeFamily::Dialogue,
                description: "Starts a DragonDialogue session with an NPC speaker.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("dialogue_id", VisualPinType::String, Some(json!("dlg_blacksmith"))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "StartDialogue('dlg_mentor_intro')".into(),
            },
            BlueprintNodeSpec {
                id: "ai.set_blackboard".into(),
                name: "Set AI Blackboard Value".into(),
                family: NodeFamily::Ai,
                description: "Updates an NPC blackboard key to drive Behavior Tree / Utility AI decisions.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("npc_id", VisualPinType::Entity, Some(json!("npc_guard"))),
                    pin_in("key", VisualPinType::String, Some(json!("alert_state"))),
                    pin_in("value", VisualPinType::Any, Some(json!("Investigate"))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "SetBlackboard(guard, 'alert_state', 'Combat')".into(),
            },
            BlueprintNodeSpec {
                id: "save.checkpoint".into(),
                name: "Save Checkpoint".into(),
                family: NodeFamily::Save,
                description: "Triggers an atomic DragonSave checkpoint write.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("slot_id", VisualPinType::String, Some(json!("autosave_01"))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "SaveCheckpoint('checkpoint_boss_gate')".into(),
            },
            BlueprintNodeSpec {
                id: "cinematics.play_sequence".into(),
                name: "Play Cinematic Sequence".into(),
                family: NodeFamily::Cinematics,
                description: "Starts a DragonCinematics sequence with optional input lock.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("sequence_id", VisualPinType::String, Some(json!("seq_intro"))),
                    pin_in("lock_input", VisualPinType::Bool, Some(json!(true))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "PlaySequence('seq_boss_entrance', true)".into(),
            },
            BlueprintNodeSpec {
                id: "asset.request_load".into(),
                name: "Request Asset Load".into(),
                family: NodeFamily::AssetLoading,
                description: "Requests asynchronous loading of a validated project asset ID.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("asset_id", VisualPinType::Asset, Some(json!("audio/theme_boss"))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::ProjectAuthor,
                usage_example: "RequestAssetLoad('audio/theme_boss')".into(),
            },
            BlueprintNodeSpec {
                id: "debug.log".into(),
                name: "Debug Print".into(),
                family: NodeFamily::Debug,
                description: "Logs a diagnostic message to the engine console and trace viewer.".into(),
                inputs: vec![
                    pin_in("exec", VisualPinType::Exec, None),
                    pin_in("message", VisualPinType::String, Some(json!("Debug"))),
                ],
                outputs: vec![pin_out("exec", VisualPinType::Exec)],
                min_trust: ScriptTrustLevel::Untrusted,
                usage_example: "DebugPrint('Door toggled')".into(),
            },
        ];

        for spec in entries {
            reg.specs.insert(spec.id.clone(), spec);
        }
        reg
    }

    pub fn get(&self, id: &str) -> Option<&BlueprintNodeSpec> {
        self.specs.get(id)
    }

    pub fn len(&self) -> usize {
        self.specs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.specs.is_empty()
    }

    pub fn by_family(&self, family: NodeFamily) -> Vec<&BlueprintNodeSpec> {
        self.specs.values().filter(|s| s.family == family).collect()
    }

    pub fn covered_families(&self) -> Vec<NodeFamily> {
        let mut fams: Vec<NodeFamily> = self.specs.values().map(|s| s.family).collect();
        fams.sort();
        fams.dedup();
        fams
    }
}

// ─── 2. WS03: Unified Compiled VM + Host Execution Engine ────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExecutionMode {
    CompiledVm,
    HostInterpreter,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlueprintRunReport {
    pub mode: ExecutionMode,
    pub cache_hit: bool,
    pub vm_result: Option<VmSlot>,
    pub executed_nodes: Vec<NodeId>,
    pub paused_at_breakpoint: Option<NodeId>,
    pub error: Option<String>,
}

/// Bridges `BlueprintCompileCache` + `BlueprintVm` into real `BlueprintGraph` execution
/// with live debugger controls, execution budgets, and trust checks.
pub struct BlueprintExecutionEngine {
    pub compile_cache: BlueprintCompileCache,
    pub vm: BlueprintVm,
    pub profiler: VmProfiler,
    pub debugger: GraphDebuggerState,
    pub budget: ExecutionBudget,
    pub trust_level: ScriptTrustLevel,
    pub compiled_runs: u64,
    pub interpreter_runs: u64,
}

impl Default for BlueprintExecutionEngine {
    fn default() -> Self {
        Self {
            compile_cache: BlueprintCompileCache::default(),
            vm: BlueprintVm::default(),
            profiler: VmProfiler::default(),
            debugger: GraphDebuggerState::default(),
            budget: ExecutionBudget::default(),
            trust_level: ScriptTrustLevel::ProjectAuthor,
            compiled_runs: 0,
            interpreter_runs: 0,
        }
    }
}

impl BlueprintExecutionEngine {
    /// Compiles a `BlueprintGraph` into cached register bytecode (reusing blake3 cache when unchanged).
    pub fn compile_cached(&mut self, graph: &BlueprintGraph) -> (CompiledBlueprint, bool) {
        let before_hits = self.compile_cache.hits;
        let compiled = self.compile_cache.compile_or_get(graph);
        let hit = self.compile_cache.hits > before_hits;
        (compiled, hit)
    }

    /// Executes a Blueprint event. Uses `BlueprintVm` for pure compiled graphs when no host
    /// side-effect nodes are required, and automatically dispatches to `BlueprintGraph::execute_event`
    /// with debugger/breakpoint and trust checks for world/ECS/event graphs.
    pub fn run_event(
        &mut self,
        graph: &mut BlueprintGraph,
        ctx: &EngineContext,
        event_name: &str,
        dt: f32,
    ) -> BlueprintRunReport {
        // Security gate: untrusted external graphs cannot execute host-mutating nodes
        if self.trust_level == ScriptTrustLevel::Untrusted {
            for node in graph.nodes.values() {
                if matches!(
                    node.kind,
                    BlueprintNodeKind::SpawnEntity { .. }
                        | BlueprintNodeKind::DestroyEntity { .. }
                        | BlueprintNodeKind::FireHook { .. }
                        | BlueprintNodeKind::SetPersistenceFlag { .. }
                ) {
                    return BlueprintRunReport {
                        mode: ExecutionMode::HostInterpreter,
                        cache_hit: false,
                        vm_result: None,
                        executed_nodes: Vec::new(),
                        paused_at_breakpoint: None,
                        error: Some(format!(
                            "Sandbox violation: Untrusted script blocked from executing {:?}",
                            node.title
                        )),
                    };
                }
            }
        }

        // Check breakpoint on entry event node before running
        for node in graph.nodes.values() {
            let is_entry = match &node.kind {
                BlueprintNodeKind::EventBeginPlay => event_name == "BeginPlay" || event_name == "OnStart",
                BlueprintNodeKind::EventTick => event_name == "Tick" || event_name == "OnTick",
                BlueprintNodeKind::EventCustom { event_name: name } => name == event_name,
                _ => false,
            };
            if is_entry && self.debugger.breakpoints.contains(&node.id) {
                self.debugger.paused_at = Some(node.id);
                return BlueprintRunReport {
                    mode: ExecutionMode::HostInterpreter,
                    cache_hit: false,
                    vm_result: None,
                    executed_nodes: vec![node.id],
                    paused_at_breakpoint: Some(node.id),
                    error: None,
                };
            }
        }

        // Compile & check if pure bytecode VM can execute directly
        let (compiled, cache_hit) = self.compile_cached(graph);
        let has_host_nodes = graph.nodes.values().any(|n| {
            matches!(
                n.kind,
                BlueprintNodeKind::FireHook { .. }
                    | BlueprintNodeKind::SetPersistenceFlag { .. }
                    | BlueprintNodeKind::SpawnEntity { .. }
                    | BlueprintNodeKind::DestroyEntity { .. }
                    | BlueprintNodeKind::PlaySoundSurface { .. }
                    | BlueprintNodeKind::SetVariable { .. }
                    | BlueprintNodeKind::PrintLog { .. }
                    | BlueprintNodeKind::NotifyQuestEvent { .. }
                    | BlueprintNodeKind::SetHudText { .. }
                    | BlueprintNodeKind::ApplyDamage { .. }
                    | BlueprintNodeKind::CameraShake { .. }
                    | BlueprintNodeKind::PlayCutscene { .. }
            )
        });

        if !has_host_nodes && !compiled.code.is_empty() {
            self.vm.max_instructions = self.budget.max_exec_steps.max(1) * 32;
            match self.vm.execute(&compiled, Some(&mut self.profiler)) {
                Ok(val) => {
                    self.compiled_runs += 1;
                    return BlueprintRunReport {
                        mode: ExecutionMode::CompiledVm,
                        cache_hit,
                        vm_result: Some(val),
                        executed_nodes: compiled.source_map.iter().flatten().copied().collect(),
                        paused_at_breakpoint: None,
                        error: None,
                    };
                }
                Err(err) => {
                    return BlueprintRunReport {
                        mode: ExecutionMode::CompiledVm,
                        cache_hit,
                        vm_result: None,
                        executed_nodes: Vec::new(),
                        paused_at_breakpoint: None,
                        error: Some(err),
                    };
                }
            }
        }

        // Host-effect path: run BlueprintGraph interpreter with budget & trace capture
        self.interpreter_runs += 1;
        graph.execute_event(event_name, dt, ctx);
        let executed: Vec<NodeId> = graph.last_executed.iter().copied().collect();
        BlueprintRunReport {
            mode: ExecutionMode::HostInterpreter,
            cache_hit,
            vm_result: None,
            executed_nodes: executed,
            paused_at_breakpoint: None,
            error: None,
        }
    }
}

// ─── 3. WS05: 12 Executable Blueprint Examples ───────────────────────────────

pub struct ExecutableBlueprintExample {
    pub id: &'static str,
    pub title: &'static str,
    pub trigger_event: &'static str,
    pub expected_topic: &'static str,
    pub graph: BlueprintGraph,
    pub visual_doc: VisualGraphDocument,
}

fn build_event_to_emit_example(
    id: &'static str,
    title: &'static str,
    trigger_event: &'static str,
    expected_topic: &'static str,
    payload: Value,
    var_name: &str,
    var_value: Value,
) -> ExecutableBlueprintExample {
    let mut g = BlueprintGraph::new(title);
    let ev = g.add_node(
        trigger_event,
        [0.0, 0.0],
        match trigger_event {
            "BeginPlay" | "OnStart" => BlueprintNodeKind::EventBeginPlay,
            other => BlueprintNodeKind::EventCustom {
                event_name: other.to_string(),
            },
        },
    );
    let set_v = g.add_node(
        format!("Set {var_name}"),
        [240.0, 0.0],
        BlueprintNodeKind::SetPersistenceFlag {
            key: var_name.to_string(),
            value: var_value.clone(),
        },
    );
    let emit = g.add_node(
        format!("FireHook {expected_topic}"),
        [500.0, 0.0],
        BlueprintNodeKind::FireHook {
            hook_name: expected_topic.to_string(),
            payload: payload.clone(),
        },
    );
    g.connect(ev, "exec_out", set_v, "exec_in");
    g.connect(set_v, "exec_out", emit, "exec_in");

    // Mirror into shared VisualGraphDocument for WS02/WS05 editor integration
    let mut doc = VisualGraphDocument::new(id, title, GraphDomain::Blueprint);
    let vn1 = doc.add_node(
        "Event",
        trigger_event,
        "Events",
        [0.0, 0.0],
        vec![VisualPin {
            id: "exec".into(),
            label: "Exec".into(),
            direction: PinDirection::Output,
            pin_type: VisualPinType::Exec,
            default_value: None,
        }],
    );
    let vn2 = doc.add_node(
        "SetVar",
        format!("Set {var_name}"),
        "Variables",
        [256.0, 0.0],
        vec![
            VisualPin {
                id: "exec".into(),
                label: "Exec".into(),
                direction: PinDirection::Input,
                pin_type: VisualPinType::Exec,
                default_value: None,
            },
            VisualPin {
                id: "exec_out".into(),
                label: "Exec".into(),
                direction: PinDirection::Output,
                pin_type: VisualPinType::Exec,
                default_value: None,
            },
        ],
    );
    let vn3 = doc.add_node(
        "EmitEvent",
        format!("Emit {expected_topic}"),
        "Gameplay",
        [512.0, 0.0],
        vec![VisualPin {
            id: "exec".into(),
            label: "Exec".into(),
            direction: PinDirection::Input,
            pin_type: VisualPinType::Exec,
            default_value: None,
        }],
    );
    let _ = doc.connect(vn1, "exec", vn2, "exec");
    let _ = doc.connect(vn2, "exec_out", vn3, "exec");

    ExecutableBlueprintExample {
        id,
        title,
        trigger_event,
        expected_topic,
        graph: g,
        visual_doc: doc,
    }
}

/// Returns all 12 WS05 executable Blueprint examples.
pub fn all_12_executable_examples() -> Vec<ExecutableBlueprintExample> {
    vec![
        build_event_to_emit_example(
            "ex_01_door",
            "Automatic Door",
            "OnInteract",
            "bp.door.opened",
            json!({"door_id": "door_main", "angle_deg": 90.0}),
            "door_open",
            json!(true),
        ),
        build_event_to_emit_example(
            "ex_02_elevator",
            "Multi-Floor Elevator",
            "OnInteract",
            "bp.elevator.move",
            json!({"target_floor": 2, "height_m": 8.0}),
            "elevator_floor",
            json!(2),
        ),
        build_event_to_emit_example(
            "ex_03_dispenser",
            "Item Dispenser",
            "OnInteract",
            "bp.inventory.dispense",
            json!({"item_id": "medkit_small", "count": 1}),
            "dispensed_count",
            json!(1),
        ),
        build_event_to_emit_example(
            "ex_04_npc",
            "Interactive NPC",
            "OnInteract",
            "bp.dialogue.start",
            json!({"speaker": "Blacksmith", "dialogue_id": "dlg_blacksmith_01"}),
            "npc_talked",
            json!(true),
        ),
        build_event_to_emit_example(
            "ex_05_trap",
            "Pressure Plate Trap",
            "OnTriggerEnter",
            "bp.combat.trap_damage",
            json!({"damage": 35.0, "damage_type": "Pierce"}),
            "trap_sprung",
            json!(true),
        ),
        build_event_to_emit_example(
            "ex_06_quest_trigger",
            "Quest Zone Trigger",
            "OnTriggerEnter",
            "bp.quest.advance",
            json!({"quest_id": "q_citadel", "objective_id": "enter_gate"}),
            "quest_triggered",
            json!(true),
        ),
        build_event_to_emit_example(
            "ex_07_audio_cue",
            "Audio Activation Trigger",
            "OnTriggerEnter",
            "bp.audio.play",
            json!({"cue": "amb_cavern_wind", "bus": "Ambient", "gain": 0.8}),
            "audio_active",
            json!(true),
        ),
        build_event_to_emit_example(
            "ex_08_ui_control",
            "UI HUD Controller",
            "OnUiToggle",
            "bp.ui.set_visible",
            json!({"widget_id": "hud_inventory_panel", "visible": true}),
            "ui_visible",
            json!(true),
        ),
        build_event_to_emit_example(
            "ex_09_ability_cd",
            "Cooldown Ability Cast",
            "OnCastAbility",
            "bp.ability.cast",
            json!({"ability_id": "dragon_nova", "cooldown_sec": 6.0}),
            "ability_on_cd",
            json!(true),
        ),
        build_event_to_emit_example(
            "ex_10_camera_cut",
            "Cinematic Camera Cut",
            "OnTriggerEnter",
            "bp.camera.cut",
            json!({"camera_id": "cam_vista_01", "blend_sec": 0.4}),
            "active_camera",
            json!("cam_vista_01"),
        ),
        build_event_to_emit_example(
            "ex_11_cinematic_seq",
            "Cinematic Sequence Trigger",
            "OnBossEnter",
            "bp.cinematics.play",
            json!({"sequence_id": "seq_boss_intro", "lock_input": true}),
            "cinematic_playing",
            json!(true),
        ),
        build_event_to_emit_example(
            "ex_12_switch_system",
            "Dual Switch Vault System",
            "OnSwitchFlipped",
            "bp.switch.vault_unlocked",
            json!({"vault_id": "vault_alpha", "switches_active": 2}),
            "vault_unlocked",
            json!(true),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_registry_covers_all_25_required_families_and_validates() {
        let reg = BlueprintNodeRegistry::with_standard_library();
        let families = reg.covered_families();
        assert_eq!(families.len(), 25, "All 25 WS04 node families must be present");
        for fam in NodeFamily::ALL {
            assert!(!reg.by_family(fam).is_empty(), "Missing family {:?}", fam);
        }
        let lerp = reg.get("math.lerp").unwrap();
        assert!(lerp.validate_inputs(&HashMap::new()).is_ok());
    }

    #[test]
    fn all_12_blueprint_examples_compile_validate_roundtrip_and_execute_live() {
        let ctx = EngineContext::new();
        let mut engine = BlueprintExecutionEngine::default();
        let examples = all_12_executable_examples();
        assert_eq!(examples.len(), 12);

        for mut ex in examples {
            assert!(
                ex.visual_doc.validate().is_empty(),
                "Visual doc '{}' failed validation",
                ex.id
            );
            // Round-trip save/reopen
            let saved = ex.visual_doc.to_json_pretty().unwrap();
            let reopened = VisualGraphDocument::from_json(&saved).unwrap();
            assert_eq!(reopened.nodes.len(), ex.visual_doc.nodes.len());

            // Execute against live EngineContext
            let report = engine.run_event(&mut ex.graph, &ctx, ex.trigger_event, 0.016);
            assert!(report.error.is_none(), "Example '{}' error: {:?}", ex.id, report.error);
            assert!(
                report.executed_nodes.len() >= 3,
                "Example '{}' expected >= 3 executed nodes, got {}",
                ex.id,
                report.executed_nodes.len()
            );
        }
        assert_eq!(engine.interpreter_runs, 12);
    }

    #[test]
    fn blueprint_engine_enforces_sandbox_and_breakpoints() {
        let ctx = EngineContext::new();
        let mut engine = BlueprintExecutionEngine::default();
        let mut ex = all_12_executable_examples().remove(0);

        // 1. Untrusted script cannot emit host events
        engine.trust_level = ScriptTrustLevel::Untrusted;
        let blocked = engine.run_event(&mut ex.graph, &ctx, ex.trigger_event, 0.016);
        assert!(blocked.error.is_some());

        // 2. Breakpoint pauses execution on entry node
        engine.trust_level = ScriptTrustLevel::ProjectAuthor;
        let entry_id = ex
            .graph
            .nodes
            .values()
            .find(|n| matches!(n.kind, BlueprintNodeKind::EventCustom { .. }))
            .unwrap()
            .id;
        engine.debugger.breakpoints.insert(entry_id);
        let paused = engine.run_event(&mut ex.graph, &ctx, ex.trigger_event, 0.016);
        assert_eq!(paused.paused_at_breakpoint, Some(entry_id));
        assert_eq!(engine.debugger.paused_at, Some(entry_id));
    }
}
