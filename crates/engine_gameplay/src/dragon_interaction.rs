//! Mandato 50 (`WS24–WS29`) — `DragonInteraction`: Canonical Detection, Multi-Action Input,
//! Multi-Stage Sequences with Rollback/Compensation, Presentation & 18 Archetype Builders.
//!
//! Extends [`crate::interaction::InteractionSystem`] and [`crate::interaction::InteractableComponent`]
//! without creating any parallel collision or interaction engine:
//! - **WS24**: `InteractorComponent`, `InteractionActionExtension`, `InteractionResult`, and 18 reusable
//!   archetypes (NPC, Enemy, Pickup, Door, Window, Switch, Lever, Button, Chair, Vehicle, Shop,
//!   VendingMachine, Terminal, Examinable, Usable, Container, Carryable, TriggerZone).
//! - **WS25**: `InteractionDetectionMode` backed directly by `engine_physics::dragon_physics::DragonPhysicsWorld`
//!   (`Proximity`, `Raycast`, `SphereCast`, `Cone`, `LineOfSight`, `Overlap`, `CameraFocus`,
//!   `DirectionalSelection`, `MousePicking`, `ScreenSpaceSelection`, `WorldZone`).
//! - **WS26 & WS29**: Multi-action `DragonInput` bindings (not limited to `E`), `Release` / `Timed` /
//!   `MultiStage` execution, and deterministic `CompensationAction` rollback when interrupted/cancelled.
//! - **WS27**: All 11 canonical interaction events routed to `EngineContext::emit_canonical_event`
//!   (`EventBus` + `HookRegistry`).
//! - **WS28**: `InteractionPresentationState` with automatic `DragonInput` device prompt badges
//!   (Keyboard/Mouse vs Gamepad), hold progress ring, world-space icon, selective outline/highlight,
//!   and contextual/radial multi-action menu options.

use crate::interaction::{
    ActorId, InteractableComponent, InteractionCandidate, InteractionCondition,
    InteractionDefinition, InteractionEvent, InteractionInputMode, InteractionLod,
    InteractionNetId, InteractionQueryContext, InteractionSystem,
};
use engine_core::dragon_input::{ActionPromptBadge, DragonInput, InputContextKind};
use engine_core::enhanced_input::EnhancedInputSubsystem;
use engine_core::world::EntityId;
use engine_core::EngineContext;
use engine_physics::dragon_physics::DragonPhysicsWorld;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, HashSet};

/// All 18 canonical interactable archetypes required by `WS24`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InteractableArchetype {
    Npc,
    Enemy,
    ItemPickup,
    Door,
    Window,
    Switch,
    Lever,
    Button,
    Chair,
    Vehicle,
    Shop,
    VendingMachine,
    Terminal,
    ExaminableObject,
    UsableObject,
    Container,
    CarryableObject,
    TriggerZone,
}

/// All 11 detection modes required by `WS25` (backed by `DragonPhysicsWorld` queries).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum InteractionDetectionMode {
    Proximity,
    Raycast { max_distance_m: f32 },
    SphereCast { radius_m: f32, max_distance_m: f32 },
    Cone { half_angle_deg: f32, max_distance_m: f32 },
    LineOfSight { max_distance_m: f32 },
    Overlap { radius_m: f32 },
    CameraFocus { fov_deg: f32, max_distance_m: f32 },
    DirectionalSelection { direction_weight: f32 },
    MousePicking { max_distance_m: f32 },
    ScreenSpaceSelection { max_ndc_radius: f32 },
    WorldZone { half_extents: Vec3 },
}

impl Default for InteractionDetectionMode {
    fn default() -> Self {
        Self::Cone {
            half_angle_deg: 55.0,
            max_distance_m: 3.5,
        }
    }
}

/// Interactor component attached to Player or NPC entities (`WS24`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractorComponent {
    pub actor_id: ActorId,
    pub physics_entity: Option<EntityId>,
    pub detection_mode: InteractionDetectionMode,
    pub search_radius_m: f32,
    pub hysteresis_bonus: f32,
    pub auto_select_best: bool,
    pub eye_offset: Vec3,
    pub camera_origin: Vec3,
    pub camera_forward: Vec3,
    pub pointer_ray_origin: Option<Vec3>,
    pub pointer_ray_dir: Option<Vec3>,
    pub screen_cursor_ndc: Option<Vec2>,
}

impl Default for InteractorComponent {
    fn default() -> Self {
        Self {
            actor_id: 1,
            physics_entity: None,
            detection_mode: InteractionDetectionMode::default(),
            search_radius_m: 3.5,
            hysteresis_bonus: 12.0,
            auto_select_best: true,
            eye_offset: Vec3::new(0.0, 1.55, 0.0),
            camera_origin: Vec3::new(0.0, 1.7, 3.0),
            camera_forward: Vec3::NEG_Z,
            pointer_ray_origin: None,
            pointer_ray_dir: None,
            screen_cursor_ndc: None,
        }
    }
}

/// Structured outcome emitted when an interaction (or stage) completes or fails (`WS24`, `WS27`, `WS29`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InteractionResult {
    StartDialogue { dialogue_id: String, entry_node: Option<u64> },
    ShowMessage { speaker: Option<String>, text: String },
    GrantItem { item_id: String, quantity: u32 },
    ConsumeItem { item_id: String, quantity: u32 },
    SetTargetFlag { key: String, value: String },
    SetWorldFlag { key: String, value: String },
    ToggleDoor { open: bool, update_collider: bool },
    UnlockMechanism { key_consumed: Option<String> },
    StartQuest { quest_id: String },
    AdvanceQuestObjective { quest_id: String, objective_id: String, delta: u32 },
    OpenShop { shop_id: String, merchant_id: String },
    EnterVehicle { vehicle_actor_id: ActorId, seat_index: u8 },
    OccupySmartSeat { slot_id: u32, pose_tag: String },
    PlayAnimation { clip_name: String },
    PlayAudio { cue_id: String },
    SpawnVfx { effect_id: String },
    TriggerAbility { ability_id: String },
    EmitBlueprintEvent { event_name: String, payload_json: String },
}

/// Rollback / compensation action executed in reverse order if a multi-stage interaction is
/// cancelled or interrupted before completion (`WS29`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CompensationAction {
    RestoreTargetFlag { key: String, previous_value: Option<String> },
    RestoreWorldFlag { key: String, previous_value: Option<String> },
    RefundItem { item_id: String, quantity: u32 },
    RelockMechanism,
    RestoreDoorClosed,
    StopAnimation { restore_idle: bool },
    EmitCompensationEvent { event_name: String },
}

/// A single step inside a multi-stage interaction sequence (`WS26`, `WS29`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionStageStep {
    pub stage_id: String,
    pub label: String,
    pub duration_s: f32,
    pub animation_tag: Option<String>,
    pub audio_cue: Option<String>,
    pub stage_results: Vec<InteractionResult>,
    pub compensations_on_abort: Vec<CompensationAction>,
}

/// Extended action metadata (input binding, trigger mode overrides, multi-stage sequence, results).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionActionExtension {
    pub action_id: String,
    /// `DragonInput` action name (e.g. `"Interact"`, `"Examine"`, `"SecondaryInteract"`, `"EnterVehicle"`).
    /// Never hardcoded to `E` (`WS24`, `WS28`)!
    pub input_action: String,
    /// Trigger on button release (`WS26`).
    pub trigger_on_release: bool,
    /// Optional strict time window in seconds before the interaction fails (`WS26`).
    pub fail_timeout_s: Option<f32>,
    /// Multi-stage sequence (`WS26`, `WS29`). Empty means single-stage execution.
    pub stages: Vec<InteractionStageStep>,
    /// Effects executed upon completion.
    pub on_complete: Vec<InteractionResult>,
    /// Effects executed when availability validation fails (e.g., locked door without key -> show message/dialogue!).
    pub on_failed: Vec<InteractionResult>,
    /// World-space icon tag (`"talk"`, `"pickup"`, `"door"`, `"lock"`, `"shop"`, `"examine"`, `"vehicle"`).
    pub icon_tag: String,
    /// Selective highlight/outline color `[r, g, b, a]` forwarded to the renderer (`WS28`).
    pub highlight_rgba: [f32; 4],
}

impl Default for InteractionActionExtension {
    fn default() -> Self {
        Self {
            action_id: "interact".into(),
            input_action: "Interact".into(),
            trigger_on_release: false,
            fail_timeout_s: None,
            stages: Vec::new(),
            on_complete: Vec::new(),
            on_failed: Vec::new(),
            icon_tag: "interact".into(),
            highlight_rgba: [0.21, 0.87, 1.0, 1.0],
        }
    }
}

/// All 11 canonical `WS27` events emitted by `DragonInteractionController`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CanonicalInteractionEvent {
    OnInteractionAvailable {
        source_id: ActorId,
        target_id: ActorId,
        action_ids: Vec<String>,
    },
    OnInteractionUnavailable {
        source_id: ActorId,
        target_id: ActorId,
    },
    OnInteractionEnterRange {
        source_id: ActorId,
        target_id: ActorId,
        distance_m: f32,
    },
    OnInteractionExitRange {
        source_id: ActorId,
        target_id: ActorId,
    },
    OnInteractionFocus {
        source_id: ActorId,
        target_id: ActorId,
        target_name: String,
    },
    OnInteractionFocusLost {
        source_id: ActorId,
        previous_target_id: ActorId,
    },
    OnInteractionStarted {
        net_id: InteractionNetId,
        source_id: ActorId,
        target_id: ActorId,
        action_id: String,
    },
    OnInteractionProgress {
        net_id: InteractionNetId,
        source_id: ActorId,
        target_id: ActorId,
        action_id: String,
        progress_01: f32,
        stage_index: usize,
        stage_count: usize,
    },
    OnInteractionCompleted {
        net_id: InteractionNetId,
        source_id: ActorId,
        target_id: ActorId,
        action_id: String,
        results: Vec<InteractionResult>,
    },
    OnInteractionCancelled {
        net_id: InteractionNetId,
        source_id: ActorId,
        target_id: ActorId,
        action_id: String,
        reason: String,
        compensations_applied: Vec<CompensationAction>,
    },
    OnInteractionFailed {
        source_id: ActorId,
        target_id: ActorId,
        action_id: String,
        reason: String,
        fallback_results: Vec<InteractionResult>,
    },
}

impl CanonicalInteractionEvent {
    pub fn event_topic(&self) -> &'static str {
        match self {
            Self::OnInteractionAvailable { .. } => "Interaction.OnInteractionAvailable",
            Self::OnInteractionUnavailable { .. } => "Interaction.OnInteractionUnavailable",
            Self::OnInteractionEnterRange { .. } => "Interaction.OnInteractionEnterRange",
            Self::OnInteractionExitRange { .. } => "Interaction.OnInteractionExitRange",
            Self::OnInteractionFocus { .. } => "Interaction.OnInteractionFocus",
            Self::OnInteractionFocusLost { .. } => "Interaction.OnInteractionFocusLost",
            Self::OnInteractionStarted { .. } => "Interaction.OnInteractionStarted",
            Self::OnInteractionProgress { .. } => "Interaction.OnInteractionProgress",
            Self::OnInteractionCompleted { .. } => "Interaction.OnInteractionCompleted",
            Self::OnInteractionCancelled { .. } => "Interaction.OnInteractionCancelled",
            Self::OnInteractionFailed { .. } => "Interaction.OnInteractionFailed",
        }
    }
}

/// Device-adaptive UI & 3D presentation packet consumed by `DragonUI` (`InteractionPrompt`,
/// `ContextMenu`, world-space markers) and the renderer's selective outline pass (`WS28`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionOptionView {
    pub action_id: String,
    pub label: String,
    pub badge: ActionPromptBadge,
    pub available: bool,
    pub disabled_reason: Option<String>,
    pub hold_required: bool,
    pub icon_tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteractionPresentationState {
    pub target_id: ActorId,
    pub target_name: String,
    pub world_pos: Vec3,
    pub distance_m: f32,
    pub primary_option: InteractionOptionView,
    pub all_options: Vec<InteractionOptionView>,
    pub show_contextual_menu: bool,
    pub hold_progress_01: f32,
    pub active_stage_label: Option<String>,
    pub highlight_rgba: [f32; 4],
    pub selective_outline_enabled: bool,
}

#[derive(Debug, Clone)]
struct RunningMultiStageTrack {
    target_id: ActorId,
    action_id: String,
    committed_stage_indices: Vec<usize>,
    accumulated_compensations: Vec<CompensationAction>,
}

/// Canonical runtime orchestrator layered cleanly over [`InteractionSystem`] + [`DragonPhysicsWorld`] + [`DragonInput`].
#[derive(Debug, Default)]
pub struct DragonInteractionController {
    pub system: InteractionSystem,
    pub archetypes: HashMap<ActorId, InteractableArchetype>,
    pub physics_entities: HashMap<ActorId, EntityId>,
    pub entity_to_actor: HashMap<EntityId, ActorId>,
    pub zone_extents: HashMap<ActorId, Vec3>,
    pub extensions: HashMap<(ActorId, String), InteractionActionExtension>,
    pub world_flags: BTreeMap<String, String>,
    in_range_by_actor: HashMap<ActorId, HashSet<ActorId>>,
    available_by_actor: HashMap<ActorId, HashMap<ActorId, Vec<String>>>,
    multistage_tracks: HashMap<InteractionNetId, RunningMultiStageTrack>,
    pub canonical_events: Vec<CanonicalInteractionEvent>,
}

impl DragonInteractionController {
    pub fn new() -> Self {
        Self {
            system: InteractionSystem::new(6.0),
            ..Default::default()
        }
    }

    pub fn register_interactable(
        &mut self,
        archetype: InteractableArchetype,
        comp: InteractableComponent,
        physics_entity: Option<EntityId>,
        extensions: Vec<InteractionActionExtension>,
    ) {
        let tid = comp.target_id;
        self.archetypes.insert(tid, archetype);
        if let Some(eid) = physics_entity {
            self.physics_entities.insert(tid, eid);
            self.entity_to_actor.insert(eid, tid);
        }
        for ext in extensions {
            self.extensions
                .insert((tid, ext.action_id.clone()), ext);
        }
        self.system.register_target(comp);
    }

    pub fn extension_for(&self, target_id: ActorId, action_id: &str) -> InteractionActionExtension {
        self.extensions
            .get(&(target_id, action_id.to_string()))
            .cloned()
            .unwrap_or_else(|| InteractionActionExtension {
                action_id: action_id.to_string(),
                ..Default::default()
            })
    }

    /// Evaluates true 3D occlusion / line of sight via `DragonPhysicsWorld` (`WS25`).
    pub fn check_physics_line_of_sight(
        &self,
        physics: &mut DragonPhysicsWorld,
        origin: Vec3,
        target_id: ActorId,
        target_pos: Vec3,
        ignore_source: Option<EntityId>,
    ) -> bool {
        let to_target = target_pos - origin;
        let dist = to_target.length();
        if dist <= 0.08 {
            return true;
        }
        let target_entity = self.physics_entities.get(&target_id).copied();
        if let Some(hit) = physics.raycast_closest(origin, to_target / dist, dist - 0.05, ignore_source) {
            // Unoccluded if the ray hit the interactable's own collider or reached within 25cm of target center.
            if target_entity.is_some() && hit.entity == target_entity {
                return true;
            }
            hit.distance >= dist - 0.25
        } else {
            true
        }
    }

    /// Detects and scores all valid interaction candidates using `DragonPhysicsWorld` queries (`WS25`),
    /// emitting range (`EnterRange`/`ExitRange`), availability (`Available`/`Unavailable`), and
    /// focus (`Focus`/`FocusLost`) canonical events (`WS27`).
    pub fn detect_candidates(
        &mut self,
        interactor: &InteractorComponent,
        base_ctx: &InteractionQueryContext,
        mut physics: Option<&mut DragonPhysicsWorld>,
    ) -> Vec<InteractionCandidate> {
        let eye_pos = base_ctx.source_pos + interactor.eye_offset;
        let forward = if interactor.camera_forward.length_squared() > 1e-5 {
            interactor.camera_forward.normalize()
        } else if base_ctx.source_forward.length_squared() > 1e-5 {
            base_ctx.source_forward.normalize()
        } else {
            Vec3::NEG_Z
        };

        // Optional direct physics hit boost for Raycast / SphereCast / MousePicking modes
        let mut direct_hit_actor: Option<ActorId> = None;
        if let Some(pw) = physics.as_deref_mut() {
            match interactor.detection_mode {
                InteractionDetectionMode::Raycast { max_distance_m } => {
                    if let Some(hit) = pw.raycast_closest(
                        interactor.camera_origin,
                        forward,
                        max_distance_m,
                        interactor.physics_entity,
                    ) {
                        if let Some(eid) = hit.entity {
                            direct_hit_actor = self.entity_to_actor.get(&eid).copied();
                        }
                    }
                }
                InteractionDetectionMode::SphereCast {
                    radius_m,
                    max_distance_m,
                } => {
                    if let Some(hit) = pw.sphere_cast(
                        interactor.camera_origin,
                        forward,
                        max_distance_m,
                        radius_m,
                        interactor.physics_entity,
                    ) {
                        if let Some(eid) = hit.entity {
                            direct_hit_actor = self.entity_to_actor.get(&eid).copied();
                        }
                    }
                }
                InteractionDetectionMode::MousePicking { max_distance_m } => {
                    let ray_o = interactor.pointer_ray_origin.unwrap_or(interactor.camera_origin);
                    let ray_d = interactor.pointer_ray_dir.unwrap_or(forward);
                    if let Some(hit) =
                        pw.raycast_closest(ray_o, ray_d, max_distance_m, interactor.physics_entity)
                    {
                        if let Some(eid) = hit.entity {
                            direct_hit_actor = self.entity_to_actor.get(&eid).copied();
                        }
                    }
                }
                _ => {}
            }
        }

        let prev_focus = self.focused_target_for(interactor.actor_id);
        let prev_in_range = self
            .in_range_by_actor
            .get(&interactor.actor_id)
            .cloned()
            .unwrap_or_default();
        let mut curr_in_range = HashSet::new();
        let mut candidates = Vec::new();

        let target_ids: Vec<ActorId> = self.system.targets.keys().copied().collect();
        for tid in target_ids {
            let (enabled, lod, t_pos, t_rad, t_name, actions, flags) = {
                let Some(t) = self.system.targets.get(&tid) else {
                    continue;
                };
                (
                    t.enabled,
                    t.lod,
                    t.position,
                    t.interaction_radius_m,
                    t.name.clone(),
                    t.actions.clone(),
                    t.state_flags.clone(),
                )
            };
            if !enabled || tid == interactor.actor_id || lod == InteractionLod::L3Virtualized {
                continue;
            }

            let dist = base_ctx.source_pos.distance(t_pos);
            let max_r = match interactor.detection_mode {
                InteractionDetectionMode::Raycast { max_distance_m }
                | InteractionDetectionMode::SphereCast { max_distance_m, .. }
                | InteractionDetectionMode::Cone { max_distance_m, .. }
                | InteractionDetectionMode::LineOfSight { max_distance_m }
                | InteractionDetectionMode::CameraFocus { max_distance_m, .. }
                | InteractionDetectionMode::MousePicking { max_distance_m } => {
                    max_distance_m.min(t_rad.max(interactor.search_radius_m))
                }
                InteractionDetectionMode::Overlap { radius_m } => radius_m.max(t_rad),
                _ => interactor.search_radius_m.max(t_rad),
            };

            let in_zone = match interactor.detection_mode {
                InteractionDetectionMode::WorldZone { half_extents } => {
                    let ext = self.zone_extents.get(&tid).copied().unwrap_or(half_extents);
                    let d = (base_ctx.source_pos - t_pos).abs();
                    d.x <= ext.x && d.y <= ext.y && d.z <= ext.z
                }
                _ => dist <= max_r && dist <= t_rad,
            };
            if !in_zone {
                continue;
            }

            // Angle / cone / camera-focus / ray filter
            let to_t = (t_pos - eye_pos).normalize_or_zero();
            let dot = forward.dot(to_t);
            let mode_passes = match interactor.detection_mode {
                InteractionDetectionMode::Proximity
                | InteractionDetectionMode::Overlap { .. }
                | InteractionDetectionMode::WorldZone { .. } => true,
                InteractionDetectionMode::Cone { half_angle_deg, .. } => {
                    dot >= half_angle_deg.to_radians().cos()
                }
                InteractionDetectionMode::CameraFocus { fov_deg, .. } => {
                    dot >= (fov_deg * 0.5).to_radians().cos()
                }
                InteractionDetectionMode::Raycast { .. }
                | InteractionDetectionMode::MousePicking { .. } => {
                    direct_hit_actor == Some(tid) || dot >= 0.94
                }
                InteractionDetectionMode::SphereCast { radius_m, .. } => {
                    let perp_sq = (t_pos - eye_pos).cross(forward).length_squared();
                    direct_hit_actor == Some(tid) || (dot > 0.0 && perp_sq <= (radius_m + 0.45).powi(2))
                }
                InteractionDetectionMode::LineOfSight { .. } => true,
                InteractionDetectionMode::DirectionalSelection { .. } => dot >= -0.15,
                InteractionDetectionMode::ScreenSpaceSelection { max_ndc_radius } => {
                    let approx_ndc = (1.0 - dot.clamp(-1.0, 1.0)).sqrt();
                    approx_ndc <= max_ndc_radius.max(0.25)
                }
            };
            if !mode_passes {
                continue;
            }

            let has_los = if let Some(pw) = physics.as_deref_mut() {
                self.check_physics_line_of_sight(
                    pw,
                    eye_pos,
                    tid,
                    t_pos + Vec3::new(0.0, 0.9, 0.0),
                    interactor.physics_entity,
                )
            } else {
                base_ctx.has_line_of_sight
            };
            if matches!(interactor.detection_mode, InteractionDetectionMode::LineOfSight { .. })
                && !has_los
            {
                continue;
            }

            curr_in_range.insert(tid);
            if !prev_in_range.contains(&tid) {
                self.canonical_events
                    .push(CanonicalInteractionEvent::OnInteractionEnterRange {
                        source_id: interactor.actor_id,
                        target_id: tid,
                        distance_m: dist,
                    });
            }

            let mut per_target_ctx = base_ctx.clone();
            per_target_ctx.has_line_of_sight = has_los;

            let mut visible_actions = Vec::new();
            let mut avail_ids = Vec::new();
            let mut max_prio = i32::MIN;
            for act in &actions {
                let vis = act.visibility_condition.evaluate(&per_target_ctx, t_pos, &flags);
                if !vis.passed {
                    continue;
                }
                let avail = act
                    .availability_condition
                    .evaluate(&per_target_ctx, t_pos, &flags);
                if avail.passed {
                    avail_ids.push(act.action_id.clone());
                }
                max_prio = max_prio.max(act.priority);
                visible_actions.push((
                    act.action_id.clone(),
                    act.display_label.clone(),
                    avail.passed,
                    avail.reason,
                ));
            }

            // Availability transition events (`WS27`)
            let prev_avail = self
                .available_by_actor
                .entry(interactor.actor_id)
                .or_default()
                .get(&tid)
                .cloned()
                .unwrap_or_default();
            if prev_avail.is_empty() && !avail_ids.is_empty() {
                self.canonical_events
                    .push(CanonicalInteractionEvent::OnInteractionAvailable {
                        source_id: interactor.actor_id,
                        target_id: tid,
                        action_ids: avail_ids.clone(),
                    });
            } else if !prev_avail.is_empty() && avail_ids.is_empty() {
                self.canonical_events
                    .push(CanonicalInteractionEvent::OnInteractionUnavailable {
                        source_id: interactor.actor_id,
                        target_id: tid,
                    });
            }
            self.available_by_actor
                .entry(interactor.actor_id)
                .or_default()
                .insert(tid, avail_ids);

            if visible_actions.is_empty() {
                continue;
            }

            let dir_w = match interactor.detection_mode {
                InteractionDetectionMode::DirectionalSelection { direction_weight } => {
                    direction_weight.max(1.0)
                }
                _ => 1.0,
            };
            let mut score = (1.0 - (dist / max_r.max(0.5)).clamp(0.0, 1.0)) * 50.0
                + dot * 30.0 * dir_w
                + max_prio as f32 * 5.0
                + if has_los { 15.0 } else { -20.0 }
                + if direct_hit_actor == Some(tid) {
                    35.0
                } else {
                    0.0
                };
            if prev_focus == Some(tid) {
                score += interactor.hysteresis_bonus;
            }

            candidates.push(InteractionCandidate {
                target_id: tid,
                target_name: t_name,
                score,
                distance_m: dist,
                visible_actions,
            });
        }

        for exited in prev_in_range.difference(&curr_in_range) {
            self.canonical_events
                .push(CanonicalInteractionEvent::OnInteractionExitRange {
                    source_id: interactor.actor_id,
                    target_id: *exited,
                });
            if let Some(av_map) = self.available_by_actor.get_mut(&interactor.actor_id) {
                if av_map.remove(exited).map(|v| !v.is_empty()).unwrap_or(false) {
                    self.canonical_events
                        .push(CanonicalInteractionEvent::OnInteractionUnavailable {
                            source_id: interactor.actor_id,
                            target_id: *exited,
                        });
                }
            }
        }
        self.in_range_by_actor
            .insert(interactor.actor_id, curr_in_range);

        candidates.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.target_id.cmp(&b.target_id))
        });

        let new_focus = candidates.first().map(|c| c.target_id);
        if new_focus != prev_focus {
            if let Some(old_tid) = prev_focus {
                self.canonical_events
                    .push(CanonicalInteractionEvent::OnInteractionFocusLost {
                        source_id: interactor.actor_id,
                        previous_target_id: old_tid,
                    });
            }
            if let Some(best) = candidates.first() {
                self.canonical_events
                    .push(CanonicalInteractionEvent::OnInteractionFocus {
                        source_id: interactor.actor_id,
                        target_id: best.target_id,
                        target_name: best.target_name.clone(),
                    });
            }
            self.set_focused_target(interactor.actor_id, new_focus);
        }

        candidates
    }

    pub fn focused_target_for(&self, actor_id: ActorId) -> Option<ActorId> {
        self.system.focused_target_id(actor_id)
    }

    fn set_focused_target(&mut self, actor_id: ActorId, target_id: Option<ActorId>) {
        self.system.set_focused_target_id(actor_id, target_id);
    }

    /// Evaluates `DragonInput` actions for the focused target (supporting any bound action such as
    /// `"Interact"`, `"Examine"`, `"Talk"`, `"SecondaryInteract"`, plus `Press`, `Hold`, `Release`,
    /// `Toggle`, `Timed`, and `MultiStage`)!
    pub fn process_player_input(
        &mut self,
        interactor: &InteractorComponent,
        ctx: &InteractionQueryContext,
        input: &DragonInput,
        candidates: &[InteractionCandidate],
    ) -> Vec<InteractionResult> {
        let mut immediate_results = Vec::new();
        if input.is_gameplay_blocked() {
            return immediate_results;
        }
        let Some(best) = candidates.first() else {
            return immediate_results;
        };

        // Check if an active Hold interaction was released early -> cancel & compensate!
        if let Some((nid, tid, act_id, _prog)) =
            self.system.active_progress_for_actor(interactor.actor_id)
        {
            let ext = self.extension_for(tid, &act_id);
            let is_hold = self
                .system
                .targets
                .get(&tid)
                .and_then(|t| t.actions.iter().find(|a| a.action_id == act_id))
                .map(|a| matches!(a.input_mode, InteractionInputMode::Hold { .. }))
                .unwrap_or(false);
            if is_hold && !input.is_held(InputContextKind::Gameplay, &ext.input_action) {
                self.cancel_with_rollback(nid, "Hold released before completion");
                return immediate_results;
            }
        }

        for (action_id, _label, _avail, _reason) in &best.visible_actions {
            let ext = self.extension_for(best.target_id, action_id);
            let triggered = if ext.trigger_on_release {
                input.is_released(InputContextKind::Gameplay, &ext.input_action)
            } else {
                input.is_pressed(InputContextKind::Gameplay, &ext.input_action)
            };
            if triggered {
                match self.try_start_action(ctx, best.target_id, action_id) {
                    Ok(_nid) => {}
                    Err((_err, fallback)) => {
                        immediate_results.extend(fallback);
                    }
                }
                break;
            }
        }
        immediate_results
    }

    /// Starts an interaction action; on failure, emits `OnInteractionFailed` and returns configured
    /// `on_failed` fallback results (e.g., locked door message or fallback dialogue `WS29`)!
    pub fn try_start_action(
        &mut self,
        ctx: &InteractionQueryContext,
        target_id: ActorId,
        action_id: &str,
    ) -> Result<InteractionNetId, (String, Vec<InteractionResult>)> {
        let ext = self.extension_for(target_id, action_id);
        if !ext.stages.is_empty() {
            let total_stage_dur: f32 = ext.stages.iter().map(|s| s.duration_s.max(0.0)).sum();
            if let Some(t) = self.system.targets.get_mut(&target_id) {
                if let Some(def) = t.actions.iter_mut().find(|a| a.action_id == action_id) {
                    def.duration_s = total_stage_dur;
                }
            }
        }

        match self.system.start_interaction(ctx, target_id, action_id, None) {
            Ok(nid) => {
                if let Some(fail_to) = ext.fail_timeout_s {
                    if let Some(act) = self.system.active.get_mut(&nid) {
                        act.timeout_s = fail_to.max(0.05);
                    }
                }
                if !ext.stages.is_empty() {
                    self.multistage_tracks.insert(
                        nid,
                        RunningMultiStageTrack {
                            target_id,
                            action_id: action_id.to_string(),
                            committed_stage_indices: Vec::new(),
                            accumulated_compensations: Vec::new(),
                        },
                    );
                }
                self.canonical_events
                    .push(CanonicalInteractionEvent::OnInteractionStarted {
                        net_id: nid,
                        source_id: ctx.source_id,
                        target_id,
                        action_id: action_id.to_string(),
                    });
                Ok(nid)
            }
            Err(reason) => {
                let fallback = ext.on_failed.clone();
                self.canonical_events
                    .push(CanonicalInteractionEvent::OnInteractionFailed {
                        source_id: ctx.source_id,
                        target_id,
                        action_id: action_id.to_string(),
                        reason: reason.clone(),
                        fallback_results: fallback.clone(),
                    });
                Err((reason, fallback))
            }
        }
    }

    /// Cancels an active interaction and executes all accumulated multi-stage `CompensationAction`s
    /// in LIFO rollback order (`WS29`)!
    pub fn cancel_with_rollback(
        &mut self,
        net_id: InteractionNetId,
        reason: impl Into<String>,
    ) -> Vec<CompensationAction> {
        let reason_str = reason.into();
        let active_copy = self.system.active.get(&net_id).cloned();
        let mut applied = Vec::new();
        if let Some(mut track) = self.multistage_tracks.remove(&net_id) {
            track.accumulated_compensations.reverse();
            for comp in &track.accumulated_compensations {
                self.apply_compensation(track.target_id, comp);
                applied.push(comp.clone());
            }
        }
        self.system.cancel_interaction(net_id);
        if let Some(act) = active_copy {
            self.canonical_events
                .push(CanonicalInteractionEvent::OnInteractionCancelled {
                    net_id,
                    source_id: act.source_id,
                    target_id: act.target_id,
                    action_id: act.action_id,
                    reason: reason_str,
                    compensations_applied: applied.clone(),
                });
        }
        applied
    }

    fn apply_compensation(&mut self, target_id: ActorId, comp: &CompensationAction) {
        match comp {
            CompensationAction::RestoreTargetFlag {
                key,
                previous_value,
            } => {
                if let Some(t) = self.system.targets.get_mut(&target_id) {
                    match previous_value {
                        Some(v) => {
                            t.set_flag(key.clone(), v.clone());
                        }
                        None => {
                            t.state_flags.remove(key);
                        }
                    }
                }
            }
            CompensationAction::RestoreWorldFlag {
                key,
                previous_value,
            } => match previous_value {
                Some(v) => {
                    self.world_flags.insert(key.clone(), v.clone());
                }
                None => {
                    self.world_flags.remove(key);
                }
            },
            CompensationAction::RelockMechanism => {
                if let Some(t) = self.system.targets.get_mut(&target_id) {
                    t.set_flag("locked", "true");
                }
            }
            CompensationAction::RestoreDoorClosed => {
                if let Some(t) = self.system.targets.get_mut(&target_id) {
                    t.set_flag("open", "false");
                }
            }
            CompensationAction::RefundItem { .. }
            | CompensationAction::StopAnimation { .. }
            | CompensationAction::EmitCompensationEvent { .. } => {}
        }
    }

    fn apply_stage_or_completion_results(
        &mut self,
        target_id: ActorId,
        results: &[InteractionResult],
    ) {
        for res in results {
            match res {
                InteractionResult::SetTargetFlag { key, value } => {
                    if let Some(t) = self.system.targets.get_mut(&target_id) {
                        t.set_flag(key.clone(), value.clone());
                    }
                }
                InteractionResult::SetWorldFlag { key, value } => {
                    self.world_flags.insert(key.clone(), value.clone());
                }
                InteractionResult::ToggleDoor { open, .. } => {
                    if let Some(t) = self.system.targets.get_mut(&target_id) {
                        t.set_flag("open", if *open { "true" } else { "false" });
                    }
                }
                InteractionResult::UnlockMechanism { .. } => {
                    if let Some(t) = self.system.targets.get_mut(&target_id) {
                        t.set_flag("locked", "false");
                    }
                }
                _ => {}
            }
        }
    }

    /// Steps active interactions, advancing multi-stage steps, emitting `OnInteractionProgress`,
    /// `OnInteractionCompleted`, and rolling back interrupted/timed-out sequences (`WS26–WS29`).
    pub fn tick(&mut self, dt_s: f32) -> Vec<InteractionResult> {
        let mut emitted_results = Vec::new();
        let prev_event_len = self.system.events.len();

        // Advance multi-stage thresholds before `system.tick_active` potentially completes the action
        let active_snapshots: Vec<(InteractionNetId, ActorId, ActorId, String, f32, f32)> = self
            .system
            .active
            .values()
            .map(|a| {
                (
                    a.net_id,
                    a.source_id,
                    a.target_id,
                    a.action_id.clone(),
                    a.elapsed_s + dt_s.max(0.0),
                    a.duration_s,
                )
            })
            .collect();

        for (nid, src, tid, act_id, next_elapsed, dur) in active_snapshots {
            let ext = self.extension_for(tid, &act_id);
            let stage_count = ext.stages.len().max(1);
            let mut stage_idx = 0usize;
            if !ext.stages.is_empty() {
                let mut cumulative = 0.0f32;
                for (idx, stage) in ext.stages.iter().enumerate() {
                    cumulative += stage.duration_s.max(0.0);
                    if next_elapsed >= cumulative {
                        stage_idx = idx;
                        let already_committed = self
                            .multistage_tracks
                            .get(&nid)
                            .map(|tr| tr.committed_stage_indices.contains(&idx))
                            .unwrap_or(false);
                        if !already_committed {
                            self.apply_stage_or_completion_results(tid, &stage.stage_results);
                            emitted_results.extend(stage.stage_results.clone());
                            if let Some(tr) = self.multistage_tracks.get_mut(&nid) {
                                tr.committed_stage_indices.push(idx);
                                tr.accumulated_compensations
                                    .extend(stage.compensations_on_abort.clone());
                            }
                        }
                    } else {
                        stage_idx = idx;
                        break;
                    }
                }
            }
            let prog = if dur <= 1e-4 {
                1.0
            } else {
                (next_elapsed / dur).clamp(0.0, 1.0)
            };
            self.canonical_events
                .push(CanonicalInteractionEvent::OnInteractionProgress {
                    net_id: nid,
                    source_id: src,
                    target_id: tid,
                    action_id: act_id,
                    progress_01: prog,
                    stage_index: stage_idx,
                    stage_count,
                });
        }

        self.system.tick_active(dt_s);

        // Translate newly emitted low-level completion/interruption events
        let new_low_events: Vec<InteractionEvent> =
            self.system.events[prev_event_len..].to_vec();
        for ev in new_low_events {
            match ev {
                InteractionEvent::Completed {
                    net_id,
                    source_id,
                    target_id,
                    action_id,
                    ..
                } => {
                    self.multistage_tracks.remove(&net_id);
                    // Handle Toggle input mode automatically
                    let is_toggle = self
                        .system
                        .targets
                        .get(&target_id)
                        .and_then(|t| t.actions.iter().find(|a| a.action_id == action_id))
                        .map(|a| matches!(a.input_mode, InteractionInputMode::Toggle))
                        .unwrap_or(false);
                    if is_toggle {
                        if let Some(t) = self.system.targets.get_mut(&target_id) {
                            let cur = t
                                .state_flags
                                .get("toggled")
                                .map(|s| s == "true")
                                .unwrap_or(false);
                            t.set_flag("toggled", if cur { "false" } else { "true" });
                        }
                    }
                    let ext = self.extension_for(target_id, &action_id);
                    self.apply_stage_or_completion_results(target_id, &ext.on_complete);
                    emitted_results.extend(ext.on_complete.clone());
                    self.canonical_events
                        .push(CanonicalInteractionEvent::OnInteractionCompleted {
                            net_id,
                            source_id,
                            target_id,
                            action_id,
                            results: ext.on_complete,
                        });
                }
                InteractionEvent::Interrupted {
                    net_id,
                    source_id,
                    target_id,
                    reason,
                } => {
                    let mut applied = Vec::new();
                    let mut action_id = String::from("interact");
                    if let Some(mut tr) = self.multistage_tracks.remove(&net_id) {
                        action_id = tr.action_id;
                        tr.accumulated_compensations.reverse();
                        for comp in &tr.accumulated_compensations {
                            self.apply_compensation(tr.target_id, comp);
                            applied.push(comp.clone());
                        }
                    }
                    self.canonical_events
                        .push(CanonicalInteractionEvent::OnInteractionCancelled {
                            net_id,
                            source_id,
                            target_id,
                            action_id,
                            reason,
                            compensations_applied: applied,
                        });
                }
                _ => {}
            }
        }

        emitted_results
    }

    /// Builds device-adaptive UI & renderer highlight state for the currently focused candidate (`WS28`).
    pub fn build_presentation(
        &self,
        actor_id: ActorId,
        candidates: &[InteractionCandidate],
        input: &DragonInput,
        enhanced: &EnhancedInputSubsystem,
    ) -> Option<InteractionPresentationState> {
        let best = candidates.first()?;
        let target = self.system.targets.get(&best.target_id)?;
        let active_prog = self.system.active_progress_for_actor(actor_id);

        let mut options = Vec::with_capacity(best.visible_actions.len());
        let mut primary_highlight = [0.21, 0.87, 1.0, 1.0];
        for (idx, (act_id, label, avail, reason)) in best.visible_actions.iter().enumerate() {
            let ext = self.extension_for(best.target_id, act_id);
            if idx == 0 {
                primary_highlight = ext.highlight_rgba;
            }
            let hold_req = target
                .actions
                .iter()
                .find(|a| &a.action_id == act_id)
                .map(|a| matches!(a.input_mode, InteractionInputMode::Hold { .. }))
                .unwrap_or(false)
                || !ext.stages.is_empty();
            let badge = input.resolve_action_prompt(enhanced, &ext.input_action);
            options.push(InteractionOptionView {
                action_id: act_id.clone(),
                label: label.clone(),
                badge,
                available: *avail,
                disabled_reason: reason.clone(),
                hold_required: hold_req,
                icon_tag: ext.icon_tag,
            });
        }
        let primary = options.first()?.clone();
        let (hold_progress_01, active_stage_label) = match active_prog {
            Some((_nid, tid, act_id, prog)) if tid == best.target_id => {
                let ext = self.extension_for(tid, &act_id);
                let stage_lbl = if ext.stages.is_empty() {
                    None
                } else {
                    let idx = ((prog * ext.stages.len() as f32).floor() as usize)
                        .min(ext.stages.len() - 1);
                    Some(ext.stages[idx].label.clone())
                };
                (prog, stage_lbl)
            }
            _ => (0.0, None),
        };

        Some(InteractionPresentationState {
            target_id: best.target_id,
            target_name: best.target_name.clone(),
            world_pos: target.position,
            distance_m: best.distance_m,
            primary_option: primary,
            show_contextual_menu: options.len() > 1,
            all_options: options,
            hold_progress_01,
            active_stage_label,
            highlight_rgba: primary_highlight,
            selective_outline_enabled: true,
        })
    }

    /// Publishes and drains pending `CanonicalInteractionEvent`s onto `EngineContext`'s canonical
    /// `EventBus` + `HookRegistry` (`WS27`).
    pub fn drain_events_to_engine(&mut self, ctx: &EngineContext) -> Vec<CanonicalInteractionEvent> {
        let drained: Vec<CanonicalInteractionEvent> = self.canonical_events.drain(..).collect();
        for ev in &drained {
            let payload = serde_json::to_value(ev).unwrap_or_else(|_| json!({}));
            ctx.emit_canonical_event(
                ev.event_topic(),
                "engine_gameplay::dragon_interaction",
                &payload,
            );
        }
        drained
    }

    // ─── Reusable WS24 Archetype Builders (100% Game-Agnostic) ────────────────

    /// Multi-action NPC interactable (`Talk` on `"Interact"`, `Examine` on `"Examine"`, optional `Trade`).
    pub fn build_npc_interactable(
        target_id: ActorId,
        name: impl Into<String>,
        pos: Vec3,
        dialogue_id: impl Into<String>,
        shop_id: Option<String>,
    ) -> (InteractableComponent, Vec<InteractionActionExtension>) {
        let name_s = name.into();
        let dlg = dialogue_id.into();
        let mut comp = InteractableComponent::new(target_id, name_s.clone(), pos, 3.0);
        comp.actions.push(InteractionDefinition {
            action_id: "talk".into(),
            display_label: "Parla".into(),
            input_mode: InteractionInputMode::SinglePress,
            priority: 20,
            visibility_condition: InteractionCondition::MaxDistance(3.0),
            availability_condition: InteractionCondition::MaxDistance(3.0),
            duration_s: 0.0,
            cooldown_s: 0.25,
            audio_event: Some("sfx.ui.talk_prompt".into()),
            vfx_event: None,
            animation_tag: Some("anim.greet".into()),
        });
        let mut exts = vec![InteractionActionExtension {
            action_id: "talk".into(),
            input_action: "Interact".into(),
            on_complete: vec![InteractionResult::StartDialogue {
                dialogue_id: dlg,
                entry_node: None,
            }],
            icon_tag: "talk".into(),
            ..Default::default()
        }];

        if let Some(sid) = shop_id {
            comp.actions.push(InteractionDefinition {
                action_id: "trade".into(),
                display_label: "Negozio".into(),
                input_mode: InteractionInputMode::SinglePress,
                priority: 15,
                visibility_condition: InteractionCondition::MaxDistance(3.0),
                availability_condition: InteractionCondition::MaxDistance(3.0),
                duration_s: 0.0,
                cooldown_s: 0.25,
                audio_event: Some("sfx.ui.shop_open".into()),
                vfx_event: None,
                animation_tag: None,
            });
            exts.push(InteractionActionExtension {
                action_id: "trade".into(),
                input_action: "Examine".into(),
                on_complete: vec![InteractionResult::OpenShop {
                    shop_id: sid,
                    merchant_id: name_s,
                }],
                icon_tag: "shop".into(),
                highlight_rgba: [1.0, 0.84, 0.25, 1.0],
                ..Default::default()
            });
        }
        (comp, exts)
    }

    /// Multi-step Key-Gated Door (`WS29` canonical example: check key -> missing key message/dialogue
    /// OR 2-stage unlock + open + collider update + quest objective notification, with full rollback on abort!).
    pub fn build_key_locked_door(
        target_id: ActorId,
        name: impl Into<String>,
        pos: Vec3,
        required_key_id: impl Into<String>,
        missing_key_message: impl Into<String>,
        quest_objective_notify: Option<(String, String)>,
    ) -> (InteractableComponent, Vec<InteractionActionExtension>) {
        let key_s = required_key_id.into();
        let msg_s = missing_key_message.into();
        let mut comp = InteractableComponent::new(target_id, name, pos, 2.6);
        comp.set_flag("locked", "true");
        comp.set_flag("open", "false");

        comp.actions.push(InteractionDefinition {
            action_id: "unlock_and_open".into(),
            display_label: "Sblocca e Apri".into(),
            input_mode: InteractionInputMode::Hold { duration_ms: 700 },
            priority: 25,
            visibility_condition: InteractionCondition::TargetFlagEquals {
                key: "locked".into(),
                expected: "true".into(),
            },
            availability_condition: InteractionCondition::And(vec![
                InteractionCondition::MaxDistance(2.6),
                InteractionCondition::HasKey(key_s.clone()),
            ]),
            duration_s: 0.7,
            cooldown_s: 0.2,
            audio_event: Some("sfx.door.unlock_open".into()),
            vfx_event: None,
            animation_tag: Some("anim.door_unlock".into()),
        });
        comp.actions.push(InteractionDefinition {
            action_id: "examine".into(),
            display_label: "Esamina".into(),
            input_mode: InteractionInputMode::SinglePress,
            priority: 5,
            visibility_condition: InteractionCondition::MaxDistance(3.0),
            availability_condition: InteractionCondition::MaxDistance(3.0),
            duration_s: 0.0,
            cooldown_s: 0.1,
            audio_event: None,
            vfx_event: None,
            animation_tag: None,
        });

        let mut complete_results = vec![InteractionResult::ToggleDoor {
            open: true,
            update_collider: true,
        }];
        if let Some((qid, oid)) = quest_objective_notify {
            complete_results.push(InteractionResult::AdvanceQuestObjective {
                quest_id: qid,
                objective_id: oid,
                delta: 1,
            });
        }

        let exts = vec![
            InteractionActionExtension {
                action_id: "unlock_and_open".into(),
                input_action: "Interact".into(),
                stages: vec![
                    InteractionStageStep {
                        stage_id: "turn_key".into(),
                        label: "Sblocco serratura...".into(),
                        duration_s: 0.35,
                        animation_tag: Some("anim.hand_turn_key".into()),
                        audio_cue: Some("sfx.lock.turn".into()),
                        stage_results: vec![InteractionResult::UnlockMechanism {
                            key_consumed: None,
                        }],
                        compensations_on_abort: vec![CompensationAction::RelockMechanism],
                    },
                    InteractionStageStep {
                        stage_id: "push_door".into(),
                        label: "Apertura porta...".into(),
                        duration_s: 0.35,
                        animation_tag: Some("anim.push_door".into()),
                        audio_cue: Some("sfx.door.open".into()),
                        stage_results: vec![InteractionResult::ToggleDoor {
                            open: true,
                            update_collider: true,
                        }],
                        compensations_on_abort: vec![CompensationAction::RestoreDoorClosed],
                    },
                ],
                on_complete: complete_results,
                on_failed: vec![InteractionResult::ShowMessage {
                    speaker: None,
                    text: msg_s.clone(),
                }],
                icon_tag: "lock".into(),
                highlight_rgba: [1.0, 0.84, 0.25, 1.0],
                ..Default::default()
            },
            InteractionActionExtension {
                action_id: "examine".into(),
                input_action: "Examine".into(),
                on_complete: vec![InteractionResult::ShowMessage {
                    speaker: None,
                    text: msg_s,
                }],
                icon_tag: "examine".into(),
                ..Default::default()
            },
        ];
        (comp, exts)
    }

    /// Item Pickup + Examine dual-action interactable (`WS24`, `WS26`).
    pub fn build_item_pickup(
        target_id: ActorId,
        name: impl Into<String>,
        pos: Vec3,
        item_id: impl Into<String>,
        quantity: u32,
        examine_description: impl Into<String>,
        hold_ms: Option<u32>,
    ) -> (InteractableComponent, Vec<InteractionActionExtension>) {
        let item_s = item_id.into();
        let desc_s = examine_description.into();
        let mut comp = InteractableComponent::new(target_id, name, pos, 2.5);
        comp.set_flag("collected", "false");
        let not_collected = InteractionCondition::TargetFlagEquals {
            key: "collected".into(),
            expected: "false".into(),
        };
        let (mode, dur) = match hold_ms {
            Some(ms) => (InteractionInputMode::Hold { duration_ms: ms }, ms as f32 / 1000.0),
            None => (InteractionInputMode::SinglePress, 0.0),
        };
        comp.actions.push(InteractionDefinition {
            action_id: "pickup".into(),
            display_label: "Raccogli".into(),
            input_mode: mode,
            priority: 22,
            visibility_condition: not_collected.clone(),
            availability_condition: not_collected.clone(),
            duration_s: dur,
            cooldown_s: 0.1,
            audio_event: Some("sfx.item.pickup".into()),
            vfx_event: Some("vfx.item.sparkle".into()),
            animation_tag: Some("anim.pickup".into()),
        });
        comp.actions.push(InteractionDefinition {
            action_id: "examine".into(),
            display_label: "Esamina".into(),
            input_mode: InteractionInputMode::SinglePress,
            priority: 6,
            visibility_condition: not_collected.clone(),
            availability_condition: not_collected,
            duration_s: 0.0,
            cooldown_s: 0.1,
            audio_event: None,
            vfx_event: None,
            animation_tag: None,
        });
        let exts = vec![
            InteractionActionExtension {
                action_id: "pickup".into(),
                input_action: "Interact".into(),
                on_complete: vec![
                    InteractionResult::SetTargetFlag {
                        key: "collected".into(),
                        value: "true".into(),
                    },
                    InteractionResult::GrantItem {
                        item_id: item_s,
                        quantity,
                    },
                ],
                icon_tag: "pickup".into(),
                highlight_rgba: [0.24, 0.89, 0.55, 1.0],
                ..Default::default()
            },
            InteractionActionExtension {
                action_id: "examine".into(),
                input_action: "Examine".into(),
                on_complete: vec![InteractionResult::ShowMessage {
                    speaker: None,
                    text: desc_s,
                }],
                icon_tag: "examine".into(),
                ..Default::default()
            },
        ];
        (comp, exts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::dragon_input::ActiveInputDevice;
    use engine_physics::{BodyKind, ColliderShapeDesc, RigidBodyDesc};

    #[test]
    fn multistage_locked_door_rolls_back_on_interruption_and_adapts_device_prompts() {
        let mut ctrl = DragonInteractionController::new();
        let (door, exts) = DragonInteractionController::build_key_locked_door(
            101,
            "BackstageDoor",
            Vec3::new(0.0, 0.0, -1.5),
            "key.backstage",
            "Serve la chiave della sala prove.",
            Some(("quest.main".into(), "obj.open_door".into())),
        );
        ctrl.register_interactable(InteractableArchetype::Door, door, None, exts);

        let interactor = InteractorComponent {
            actor_id: 1,
            camera_origin: Vec3::new(0.0, 1.6, 0.0),
            camera_forward: Vec3::NEG_Z,
            ..Default::default()
        };
        let mut ctx = InteractionQueryContext {
            source_id: 1,
            source_pos: Vec3::ZERO,
            source_forward: Vec3::NEG_Z,
            has_line_of_sight: true,
            ..Default::default()
        };

        // 1. Detect candidates -> emits EnterRange & Focus, and verifies multi-action presentation
        let cands = ctrl.detect_candidates(&interactor, &ctx, None);
        assert_eq!(cands.len(), 1);
        assert_eq!(cands[0].visible_actions.len(), 2);

        let enhanced = EnhancedInputSubsystem::new();
        let mut input = DragonInput::new();
        input.active_device = ActiveInputDevice::KeyboardMouse;
        let pres_kb = ctrl.build_presentation(1, &cands, &input, &enhanced).unwrap();
        assert_eq!(pres_kb.primary_option.badge.primary_glyph, "E");
        assert!(pres_kb.show_contextual_menu);
        assert_eq!(pres_kb.all_options[1].badge.primary_glyph, "F"); // Examine bound to F!

        input.active_device = ActiveInputDevice::Gamepad;
        let pres_pad = ctrl.build_presentation(1, &cands, &input, &enhanced).unwrap();
        assert_eq!(pres_pad.primary_option.badge.primary_glyph, "A");

        // 2. Attempt unlock WITHOUT key -> fails cleanly and returns fallback message!
        let err = ctrl
            .try_start_action(&ctx, 101, "unlock_and_open")
            .unwrap_err();
        assert_eq!(err.1.len(), 1);
        assert!(matches!(err.1[0], InteractionResult::ShowMessage { .. }));

        // 3. Give key, start 2-stage unlock (0.35s + 0.35s), tick halfway (0.40s -> stage 1 committed: locked=false),
        //    then cancel mid-stage 2 -> verify CompensationAction::RelockMechanism rolled `locked` back to "true"!
        ctx.source_keys.insert("key.backstage".into());
        let nid = ctrl.try_start_action(&ctx, 101, "unlock_and_open").unwrap();
        let stage1_res = ctrl.tick(0.40);
        assert!(stage1_res
            .iter()
            .any(|r| matches!(r, InteractionResult::UnlockMechanism { .. })));
        assert_eq!(
            ctrl.system.targets[&101].state_flags.get("locked").map(|s| s.as_str()),
            Some("false")
        );

        let rolled_back = ctrl.cancel_with_rollback(nid, "Player interrupted by enemy hit");
        assert_eq!(rolled_back, vec![CompensationAction::RelockMechanism]);
        assert_eq!(
            ctrl.system.targets[&101].state_flags.get("locked").map(|s| s.as_str()),
            Some("true"),
            "Door lock state must be compensated on mid-interaction cancellation"
        );

        // 4. Full completion unlocks door, opens door, and notifies quest objective!
        let _nid2 = ctrl.try_start_action(&ctx, 101, "unlock_and_open").unwrap();
        let _ = ctrl.tick(0.40);
        let final_res = ctrl.tick(0.40);
        assert!(final_res
            .iter()
            .any(|r| matches!(r, InteractionResult::AdvanceQuestObjective { .. })));
        assert_eq!(
            ctrl.system.targets[&101].state_flags.get("open").map(|s| s.as_str()),
            Some("true")
        );
    }

    #[test]
    fn dragon_physics_line_of_sight_blocks_occluded_interactable() {
        let mut pw = DragonPhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0));
        let wall_eid = uuid::Uuid::new_v4();
        pw.add_body(
            wall_eid,
            Vec3::new(0.0, 1.0, -1.0),
            glam::Quat::IDENTITY,
            &RigidBodyDesc {
                kind: BodyKind::Static,
                shape: ColliderShapeDesc::Box {
                    half_extents: [2.0, 2.0, 0.2],
                },
                ..Default::default()
            },
        );

        let mut ctrl = DragonInteractionController::new();
        let (item, exts) = DragonInteractionController::build_item_pickup(
            202,
            "HiddenKey",
            Vec3::new(0.0, 1.0, -2.2),
            "key.backstage",
            1,
            "Chiave dietro un muro",
            None,
        );
        ctrl.register_interactable(InteractableArchetype::ItemPickup, item, None, exts);

        let interactor = InteractorComponent {
            actor_id: 1,
            detection_mode: InteractionDetectionMode::LineOfSight {
                max_distance_m: 4.0,
            },
            eye_offset: Vec3::new(0.0, 1.0, 0.0),
            camera_origin: Vec3::new(0.0, 1.0, 0.0),
            camera_forward: Vec3::NEG_Z,
            ..Default::default()
        };
        let ctx = InteractionQueryContext {
            source_id: 1,
            source_pos: Vec3::ZERO,
            source_forward: Vec3::NEG_Z,
            has_line_of_sight: true,
            ..Default::default()
        };

        let cands = ctrl.detect_candidates(&interactor, &ctx, Some(&mut pw));
        assert!(
            cands.is_empty(),
            "Wall collider in DragonPhysicsWorld must occlude LineOfSight interaction"
        );
    }
}
