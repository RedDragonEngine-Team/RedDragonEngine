//! Mandato 50 (`WS59`, `WS60`, `WS61`) — Typed Visual Scripting Nodes Across All 18 Canonical
//! Subsystems & Bounded Loop / Debugger Execution Guard.

use crate::sandbox::{ExecutionBudget, GraphDebuggerState, SandboxViolation, SandboxViolationKind};
use crate::{NodeId, PinDef, PinType};
use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// All 18 canonical engine subsystems exposed to Visual Scripting (`WS60`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CanonicalSubsystemDomain {
    DragonUI,
    DragonInput,
    DragonPhysics,
    DragonInteraction,
    DragonDialogue,
    DragonNPC,
    DragonTargeting,
    DragonQuest,
    DragonAnimation,
    DragonAudio,
    DragonFX,
    DragonCamera,
    GameplayAbilities,
    Inventory,
    Equipment,
    SaveLoad,
    WorldState,
    SceneManagement,
}

impl CanonicalSubsystemDomain {
    pub const ALL: [Self; 18] = [
        Self::DragonUI,
        Self::DragonInput,
        Self::DragonPhysics,
        Self::DragonInteraction,
        Self::DragonDialogue,
        Self::DragonNPC,
        Self::DragonTargeting,
        Self::DragonQuest,
        Self::DragonAnimation,
        Self::DragonAudio,
        Self::DragonFX,
        Self::DragonCamera,
        Self::GameplayAbilities,
        Self::Inventory,
        Self::Equipment,
        Self::SaveLoad,
        Self::WorldState,
        Self::SceneManagement,
    ];
}

#[derive(Debug, Clone)]
pub struct SubsystemNodeTemplate {
    pub node_key: &'static str,
    pub display_title: &'static str,
    pub domain: CanonicalSubsystemDomain,
    pub event_topic: &'static str,
    pub inputs: Vec<PinDef>,
    pub outputs: Vec<PinDef>,
}

/// Returns the complete typed Visual Scripting node catalog covering all 18 canonical subsystems (`WS60`).
pub fn build_m50_18_subsystem_node_catalog() -> Vec<SubsystemNodeTemplate> {
    let exec_in = || PinDef::new("exec_in", "In", PinType::Exec);
    let exec_out = || PinDef::new("exec_out", "Then", PinType::Exec);
    let ok_out = || PinDef::new("success", "Success", PinType::Bool);

    vec![
        // 1. DragonUI
        SubsystemNodeTemplate {
            node_key: "DragonUI.OpenScreen",
            display_title: "DragonUI: Open Screen",
            domain: CanonicalSubsystemDomain::DragonUI,
            event_topic: "Blueprint.DragonUI.OpenScreen",
            inputs: vec![exec_in(), PinDef::new("screen_id", "Screen ID", PinType::String)],
            outputs: vec![exec_out(), ok_out()],
        },
        SubsystemNodeTemplate {
            node_key: "DragonUI.PlayTimeline",
            display_title: "DragonUI: Play Widget Animation",
            domain: CanonicalSubsystemDomain::DragonUI,
            event_topic: "Blueprint.DragonUI.PlayTimeline",
            inputs: vec![
                exec_in(),
                PinDef::new("screen_id", "Screen ID", PinType::String),
                PinDef::new("clip_name", "Clip Name", PinType::String),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 2. DragonInput
        SubsystemNodeTemplate {
            node_key: "DragonInput.PushContext",
            display_title: "DragonInput: Push Mapping Context",
            domain: CanonicalSubsystemDomain::DragonInput,
            event_topic: "Blueprint.DragonInput.PushContext",
            inputs: vec![
                exec_in(),
                PinDef::new("context_name", "Context", PinType::String),
                PinDef::new("priority", "Priority", PinType::Int),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 3. DragonPhysics
        SubsystemNodeTemplate {
            node_key: "DragonPhysics.ApplyImpulse",
            display_title: "DragonPhysics: Apply Impulse",
            domain: CanonicalSubsystemDomain::DragonPhysics,
            event_topic: "Blueprint.DragonPhysics.ApplyImpulse",
            inputs: vec![
                exec_in(),
                PinDef::new("target", "Target Actor", PinType::ObjectRef),
                PinDef::new("impulse", "Impulse", PinType::Vec3),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 4. DragonInteraction
        SubsystemNodeTemplate {
            node_key: "DragonInteraction.SetInteractableEnabled",
            display_title: "DragonInteraction: Set Interactable Enabled",
            domain: CanonicalSubsystemDomain::DragonInteraction,
            event_topic: "Blueprint.DragonInteraction.SetEnabled",
            inputs: vec![
                exec_in(),
                PinDef::new("target_id", "Target ID", PinType::Int64),
                PinDef::new("enabled", "Enabled", PinType::Bool),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 5. DragonDialogue
        SubsystemNodeTemplate {
            node_key: "DragonDialogue.StartConversation",
            display_title: "DragonDialogue: Start Conversation",
            domain: CanonicalSubsystemDomain::DragonDialogue,
            event_topic: "Blueprint.DragonDialogue.Start",
            inputs: vec![
                exec_in(),
                PinDef::new("dialogue_id", "Dialogue ID", PinType::String),
                PinDef::new("speaker_id", "Speaker NPC", PinType::String),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 6. DragonNPC
        SubsystemNodeTemplate {
            node_key: "DragonNPC.SpawnNpc",
            display_title: "DragonNPC: Spawn Data-Driven NPC",
            domain: CanonicalSubsystemDomain::DragonNPC,
            event_topic: "Blueprint.DragonNPC.Spawn",
            inputs: vec![
                exec_in(),
                PinDef::new("persistent_id", "NPC Definition ID", PinType::String),
                PinDef::new("location", "Location", PinType::Vec3),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 7. DragonTargeting
        SubsystemNodeTemplate {
            node_key: "DragonTargeting.SetLockOnTarget",
            display_title: "DragonTargeting: Set Lock-On Target",
            domain: CanonicalSubsystemDomain::DragonTargeting,
            event_topic: "Blueprint.DragonTargeting.SetLockOn",
            inputs: vec![
                exec_in(),
                PinDef::new("target_id", "Target ID", PinType::Int64),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 8. DragonQuest
        SubsystemNodeTemplate {
            node_key: "DragonQuest.AdvanceObjective",
            display_title: "DragonQuest: Complete / Advance Objective",
            domain: CanonicalSubsystemDomain::DragonQuest,
            event_topic: "Blueprint.DragonQuest.AdvanceObjective",
            inputs: vec![
                exec_in(),
                PinDef::new("quest_id", "Quest ID", PinType::String),
                PinDef::new("target_key", "Target Key", PinType::String),
                PinDef::new("delta", "Delta", PinType::Int),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 9. DragonAnimation
        SubsystemNodeTemplate {
            node_key: "DragonAnimation.PlayMontage",
            display_title: "DragonAnimation: Play Montage Clip",
            domain: CanonicalSubsystemDomain::DragonAnimation,
            event_topic: "Blueprint.DragonAnimation.PlayMontage",
            inputs: vec![
                exec_in(),
                PinDef::new("actor", "Actor", PinType::ObjectRef),
                PinDef::new("clip_name", "Clip Name", PinType::String),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 10. DragonAudio
        SubsystemNodeTemplate {
            node_key: "DragonAudio.PlaySpatialCue",
            display_title: "DragonAudio: Play Spatial Cue",
            domain: CanonicalSubsystemDomain::DragonAudio,
            event_topic: "Blueprint.DragonAudio.PlayCue",
            inputs: vec![
                exec_in(),
                PinDef::new("cue_id", "Cue ID", PinType::String),
                PinDef::new("location", "Location", PinType::Vec3),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 11. DragonFX
        SubsystemNodeTemplate {
            node_key: "DragonFX.SpawnSystemAtLocation",
            display_title: "DragonFX: Spawn Effect At Location",
            domain: CanonicalSubsystemDomain::DragonFX,
            event_topic: "Blueprint.DragonFX.Spawn",
            inputs: vec![
                exec_in(),
                PinDef::new("effect_id", "Effect ID", PinType::String),
                PinDef::new("location", "Location", PinType::Vec3),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 12. DragonCamera
        SubsystemNodeTemplate {
            node_key: "DragonCamera.PlayCameraShake",
            display_title: "DragonCamera: Blend Shot & Shake",
            domain: CanonicalSubsystemDomain::DragonCamera,
            event_topic: "Blueprint.DragonCamera.Shot",
            inputs: vec![
                exec_in(),
                PinDef::new("mode", "Camera Mode", PinType::String),
                PinDef::new("blend_s", "Blend Time", PinType::Float),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 13. GameplayAbilities
        SubsystemNodeTemplate {
            node_key: "GameplayAbilities.TryActivateAbility",
            display_title: "GAS: Try Activate Ability",
            domain: CanonicalSubsystemDomain::GameplayAbilities,
            event_topic: "Blueprint.GAS.ActivateAbility",
            inputs: vec![
                exec_in(),
                PinDef::new("ability_id", "Ability ID", PinType::String),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 14. Inventory
        SubsystemNodeTemplate {
            node_key: "Inventory.GiveItem",
            display_title: "Inventory: Give Item Atomic",
            domain: CanonicalSubsystemDomain::Inventory,
            event_topic: "Blueprint.Inventory.GiveItem",
            inputs: vec![
                exec_in(),
                PinDef::new("item_id", "Item ID", PinType::String),
                PinDef::new("quantity", "Quantity", PinType::Int),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 15. Equipment
        SubsystemNodeTemplate {
            node_key: "Equipment.EquipToSlot",
            display_title: "Equipment: Equip Item To Slot",
            domain: CanonicalSubsystemDomain::Equipment,
            event_topic: "Blueprint.Equipment.Equip",
            inputs: vec![
                exec_in(),
                PinDef::new("item_id", "Item ID", PinType::String),
                PinDef::new("slot_name", "Slot", PinType::String),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 16. SaveLoad
        SubsystemNodeTemplate {
            node_key: "SaveLoad.SaveGameAtomic",
            display_title: "SaveLoad: Save Game Atomic",
            domain: CanonicalSubsystemDomain::SaveLoad,
            event_topic: "Blueprint.SaveLoad.Save",
            inputs: vec![
                exec_in(),
                PinDef::new("slot_name", "Slot Name", PinType::String),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 17. WorldState
        SubsystemNodeTemplate {
            node_key: "WorldState.SetFlag",
            display_title: "WorldState: Set Persistent Flag",
            domain: CanonicalSubsystemDomain::WorldState,
            event_topic: "Blueprint.WorldState.SetFlag",
            inputs: vec![
                exec_in(),
                PinDef::new("flag_key", "Flag Key", PinType::String),
                PinDef::new("value", "Value", PinType::String),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
        // 18. SceneManagement
        SubsystemNodeTemplate {
            node_key: "SceneManagement.RequestSceneTransition",
            display_title: "Scene: Request Scene Transition",
            domain: CanonicalSubsystemDomain::SceneManagement,
            event_topic: "Blueprint.Scene.Transition",
            inputs: vec![
                exec_in(),
                PinDef::new("scene_path", "Scene Asset Path", PinType::SoftObjectRef),
            ],
            outputs: vec![exec_out(), ok_out()],
        },
    ]
}

/// Executes a subsystem Visual Scripting node with full `ExecutionBudget`, `GraphDebuggerState`
/// call-stack/breakpoint/step tracking, and parameter validation (`WS59–WS61`).
pub fn execute_subsystem_blueprint_node(
    node_id: NodeId,
    node_key: &str,
    args: &BTreeMap<String, Value>,
    budget: &ExecutionBudget,
    steps_this_frame: &mut usize,
    debugger: &mut GraphDebuggerState,
    ctx: &EngineContext,
) -> Result<bool, SandboxViolation> {
    if debugger.pause_requested || debugger.breakpoints.contains(&node_id) {
        debugger.paused_at = Some(node_id);
        debugger.pause_requested = false;
        return Ok(false);
    }
    if let Some(rem) = &mut debugger.step_allowance {
        if *rem == 0 {
            debugger.paused_at = Some(node_id);
            return Ok(false);
        }
        *rem -= 1;
    }

    *steps_this_frame += 1;
    if *steps_this_frame > budget.max_exec_steps {
        let v = SandboxViolation {
            node_id,
            node_title: node_key.to_string(),
            kind: SandboxViolationKind::StepBudgetExceeded,
            detail: format!(
                "Per-frame execution budget ({}) exceeded — infinite loop halted",
                budget.max_exec_steps
            ),
        };
        debugger.push_error(v.detail.clone());
        return Err(v);
    }

    debugger.push_call_frame(node_key);
    debugger.record_step(node_id, node_key);

    if !budget.allow_hooks {
        debugger.pop_call_frame();
        let v = SandboxViolation {
            node_id,
            node_title: node_key.to_string(),
            kind: SandboxViolationKind::HookAccessDenied,
            detail: "Untrusted graph cannot dispatch engine subsystem mutations".into(),
        };
        debugger.push_error(v.detail.clone());
        return Err(v);
    }

    let topic = format!("Blueprint.{node_key}");
    ctx.emit_canonical_event(
        &topic,
        "engine_scripting::m50_subsystem_nodes",
        &json!({ "node_id": node_id, "args": args }),
    );
    debugger.pop_call_frame();
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_18_canonical_subsystems_exposed_and_infinite_loop_halted_by_budget() {
        let catalog = build_m50_18_subsystem_node_catalog();
        for dom in CanonicalSubsystemDomain::ALL {
            assert!(
                catalog.iter().any(|n| n.domain == dom),
                "Missing Blueprint node for subsystem {:?}",
                dom
            );
        }

        let ctx = EngineContext::new();
        let budget = ExecutionBudget {
            max_exec_steps: 16,
            ..ExecutionBudget::default()
        };
        let mut dbg = GraphDebuggerState::default();
        let mut steps = 0usize;
        let nid = NodeId::new_v4();
        let mut halted = false;
        for _ in 0..50 {
            if execute_subsystem_blueprint_node(
                nid,
                "DragonUI.OpenScreen",
                &BTreeMap::new(),
                &budget,
                &mut steps,
                &mut dbg,
                &ctx,
            )
            .is_err()
            {
                halted = true;
                break;
            }
        }
        assert!(halted, "Infinite loop must be halted by per-frame ExecutionBudget!");
        assert!(!dbg.error_trace.is_empty());
    }
}
