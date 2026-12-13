//! Blueprint Typed Pins & 65+ Visual Scripting Node Definitions (PinType, PinDef, BlueprintNodeKind).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

pub type NodeId = Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinType {
    Exec,
    Bool,
    Byte,
    Int,
    Int64,
    Float,
    Name,
    String,
    Text,
    Vec3,
    Rotator,
    Transform,
    Struct,
    Enum,
    Interface,
    /// UE5 Hard Object Reference (live Actor/Object instance pointer in scene).
    ObjectRef,
    /// UE5 Class Reference (`TSubclassOf<T>`, spawnable Blueprint/Native class).
    ClassRef,
    /// UE5 Soft Object Reference (`TSoftObjectPtr<T>`, lazy path/ID without hard load).
    SoftObjectRef,
    /// UE5 Soft Class Reference (`TSoftClassPtr<T>`, lazy class path without hard load).
    SoftClassRef,
    /// UE5 Event Delegate pin (red rounded square in top-right of Event header & on Bind/Unbind nodes).
    Delegate,
    Any,
}

impl PinType {
    /// True if this pin type represents a UE5 Reference (`ObjectRef`, `ClassRef`, `SoftObjectRef`, `SoftClassRef`).
    pub const fn is_reference(self) -> bool {
        matches!(
            self,
            Self::ObjectRef | Self::ClassRef | Self::SoftObjectRef | Self::SoftClassRef
        )
    }

    /// UE5 human-readable display name shown in Variable Type pickers & tooltips.
    pub const fn ue5_name(self) -> &'static str {
        match self {
            Self::Exec => "Exec",
            Self::Bool => "Boolean",
            Self::Byte => "Byte",
            Self::Int => "Integer",
            Self::Int64 => "Integer64",
            Self::Float => "Float",
            Self::Name => "Name",
            Self::String => "String",
            Self::Text => "Text",
            Self::Vec3 => "Vector",
            Self::Rotator => "Rotator",
            Self::Transform => "Transform",
            Self::Struct => "Structure",
            Self::Enum => "Enum",
            Self::Interface => "Interface",
            Self::ObjectRef => "Object Reference",
            Self::ClassRef => "Class Reference",
            Self::SoftObjectRef => "Soft Object Reference",
            Self::SoftClassRef => "Soft Class Reference",
            Self::Delegate => "Delegate",
            Self::Any => "Wildcard",
        }
    }

    /// All 11 core UE5 primitive & math types displayed at the top of the UE5 Type Picker.
    pub const fn core_types() -> &'static [Self] {
        &[
            Self::Bool,
            Self::Byte,
            Self::Int,
            Self::Int64,
            Self::Float,
            Self::Name,
            Self::String,
            Self::Text,
            Self::Vec3,
            Self::Rotator,
            Self::Transform,
        ]
    }

    /// All 4 UE5 Reference modes shown in the `Change to:` section at the bottom of the Type Picker.
    pub const fn reference_types() -> &'static [Self] {
        &[
            Self::ObjectRef,
            Self::ClassRef,
            Self::SoftObjectRef,
            Self::SoftClassRef,
        ]
    }
}

#[derive(Debug, Clone)]
pub struct PinDef {
    pub name: std::borrow::Cow<'static, str>,
    pub label: std::borrow::Cow<'static, str>,
    pub pin_type: PinType,
}

impl PinDef {
    pub const fn new(name: &'static str, label: &'static str, pin_type: PinType) -> Self {
        Self {
            name: std::borrow::Cow::Borrowed(name),
            label: std::borrow::Cow::Borrowed(label),
            pin_type,
        }
    }

    pub fn dynamic(name: impl Into<String>, label: impl Into<String>, pin_type: PinType) -> Self {
        Self {
            name: std::borrow::Cow::Owned(name.into()),
            label: std::borrow::Cow::Owned(label.into()),
            pin_type,
        }
    }
}

fn default_trace_channel() -> String {
    "Visibility".into()
}
fn default_true() -> bool {
    true
}
fn default_draw_debug() -> String {
    "None".into()
}
fn default_debug_duration() -> f32 {
    2.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BlueprintNodeKind {
    // Events
    EventBeginPlay,
    EventTick,
    EventOnHook {
        hook_name: String,
    },
    EventCustom {
        event_name: String,
    },
    EventInputKey {
        key: String,
    },
    EventOnOverlap {
        tag_filter: String,
    },
    EventTimer {
        timer_name: String,
        interval: f32,
    },

    // Flow Control
    Branch,
    Sequence {
        count: usize,
    },
    ForLoop {
        start: i64,
        end: i64,
    },
    ForLoopWithBreak {
        start: i64,
        end: i64,
    },
    WhileLoop {
        max_iterations: usize,
    },
    FlipFlop,
    DoOnce,
    Gate {
        start_open: bool,
    },
    SwitchOnInt,
    SwitchOnIntCases {
        start_index: i64,
        case_count: usize,
        has_default: bool,
    },
    SwitchOnString {
        case_a: String,
        case_b: String,
    },
    SwitchOnStringList {
        cases: Vec<String>,
        case_sensitive: bool,
        has_default: bool,
    },
    SwitchOnName {
        cases: Vec<String>,
        has_default: bool,
    },
    SwitchOnEnum {
        enum_name: String,
        cases: Vec<String>,
        has_default: bool,
    },
    Select,
    Delay {
        seconds: f32,
    },
    CallCustomEvent {
        event_name: String,
    },

    // Variables, Constants & Arrays
    ConstFloat(f64),
    ConstInt(i64),
    ConstBool(bool),
    ConstString(String),
    ConstVec3([f32; 3]),
    GetVariable {
        name: String,
    },
    SetVariable {
        name: String,
    },
    /// UE5 `Get a reference to self` (`Self`) pure node returning this Blueprint/Actor reference.
    GetSelf,
    /// UE5 Component Variable getter (`Get FlashlightSpotComponent`, `Get SkeletalMesh`, etc.).
    GetComponentRef {
        component_name: String,
    },
    IncrementVar {
        name: String,
        delta: f64,
    },
    ArrayPush {
        array_var: String,
    },
    ArrayAddUnique {
        array_var: String,
    },
    ArraySetElem {
        array_var: String,
    },
    ArrayGet {
        array_var: String,
    },
    ArrayLength {
        array_var: String,
    },
    ArrayClear {
        array_var: String,
    },
    MapClear {
        map_var: String,
    },
    MapKeys {
        map_var: String,
    },
    MapValues {
        map_var: String,
    },

    // Math, Logic, Vector3 & String
    MathAdd,
    MathSub,
    MathMul,
    MathDiv,
    MathMod,
    MathAbs,
    MathSin,
    MathCos,
    MathPow,
    MathMin,
    MathMax,
    MathLerp,
    MathClamp {
        min: f64,
        max: f64,
    },
    RandomFloat {
        min: f64,
        max: f64,
    },
    RandomInt {
        min: i64,
        max: i64,
    },
    GetDistance {
        entity_a: String,
        entity_b: String,
    },
    CompareGreater,
    CompareLess,
    CompareGreaterEq,
    CompareLessEq,
    CompareEqual,
    CompareNotEqual,
    LogicAnd,
    LogicOr,
    LogicXor,
    LogicNot,
    MakeVec3,
    BreakVec3,
    Vec3Add,
    Vec3Sub,
    Vec3Scale,
    Vec3Normalize,
    Vec3Distance,
    Vec3Lerp,
    // Complete UE5 Vector3 Math
    Vec3Mul,
    Vec3Div,
    Vec3Negate,
    Vec3LengthSquared,
    Vec3Distance2D,
    Vec3ProjectOnTo,
    Vec3ClampSize,
    Vec3VInterpTo,
    Vec3MoveTowards,
    Vec3RotateByRotator,
    Vec3UnrotateByRotator,
    // Complete UE5 Rotator Math
    ConstRotator([f32; 3]),
    MakeRotator,
    BreakRotator,
    CombineRotators,
    DeltaRotator,
    InvertRotator,
    RotatorLerp,
    RInterpTo,
    FindLookAtRotation,
    GetForwardVector,
    GetRightVector,
    GetUpVector,
    MakeRotFromX,
    // Complete UE5 Transform Math
    MakeTransform,
    BreakTransform,
    ComposeTransforms,
    InvertTransform,
    TransformLocation,
    InverseTransformLocation,
    TransformDirection,
    InverseTransformDirection,
    TransformLerp,
    // Complete UE5 Actor Transform & Orientation
    GetActorRotation {
        entity_name: String,
    },
    SetActorRotation {
        entity_name: String,
        rotation: [f32; 3],
    },
    GetActorScale3D {
        entity_name: String,
    },
    GetActorTransform {
        entity_name: String,
    },
    SetActorTransform {
        entity_name: String,
    },
    AddActorWorldOffset {
        entity_name: String,
        delta: [f32; 3],
    },
    AddActorWorldRotation {
        entity_name: String,
        delta: [f32; 3],
    },
    GetActorRightVector {
        entity_name: String,
    },
    GetActorUpVector {
        entity_name: String,
    },
    // Essential UE5 Scalar Math
    MathFInterpTo,
    MathMapRangeClamped,
    StringAppend,
    StringContains,
    ToString,

    // World, Entities, Prefabs, Physics, Animation, AI, UI & Gameplay
    PrintLog {
        message: String,
    },
    SpawnEntity {
        name: String,
        mesh: String,
        material: String,
        position: [f32; 3],
    },
    SpawnPrefab {
        prefab_name: String,
        position: [f32; 3],
    },
    DestroyEntity {
        entity_name: String,
    },
    GetActorLocation {
        entity_name: String,
    },
    MoveEntity {
        entity_name: String,
        delta: [f32; 3],
    },
    SetEntityPosition {
        entity_name: String,
        position: [f32; 3],
    },
    RotateEntityYaw {
        entity_name: String,
        degrees_per_sec: f32,
    },
    SetActorScale {
        entity_name: String,
        scale: [f32; 3],
    },
    LookAtTarget {
        entity_name: String,
        target_name: String,
    },
    SetEntityMaterial {
        entity_name: String,
        material: String,
    },
    SetEntityActive {
        entity_name: String,
        active: bool,
    },
    ApplyDamage {
        target_name: String,
        amount: f64,
    },
    AddPhysicsImpulse {
        entity_name: String,
        impulse: [f32; 3],
    },
    PlayAnimation {
        entity_name: String,
        state_name: String,
    },
    /// Plays a placed `CutsceneActor` (Level Sequence) in the active level (UE5 Level Blueprint workflow).
    PlayCutscene {
        cutscene_actor: String,
    },
    // UE5 UMG User Interface Blueprint Nodes
    CreateWidget {
        widget_class: String,
    },
    AddToViewport {
        widget_class: String,
        z_order: i32,
    },
    RemoveFromParent {
        widget_class: String,
    },
    SetShowMouseCursor {
        show: bool,
    },
    // UE5 Reflected Component & Object Reference Property Getters / Setters
    GetTargetProperty {
        target_name: String,
        property_name: String,
        value_type: PinType,
    },
    SetTargetProperty {
        target_name: String,
        property_name: String,
        value_type: PinType,
        #[serde(default)]
        default_value: Value,
    },
    /// UE5 Level Blueprint direct reference to an Actor placed in the Persistent Level.
    LevelActorRef {
        actor_name: String,
        actor_class: String,
    },
    // Essential UE5 Core Utility, Validation, Flow, Gameplay Statics, Timers, Array & String Nodes
    IsValid,
    IsValidPure,
    DoN {
        n: i64,
    },
    MultiGate {
        start_index: i64,
        is_loop: bool,
    },
    RetriggerableDelay {
        seconds: f32,
    },
    ForEachLoop {
        array_var: String,
    },
    GetPlayerCharacter,
    GetPlayerController,
    GetGameMode,
    GetGameInstance,
    GetAllActorsOfClass {
        actor_class: String,
        out_array_var: String,
    },
    GetAllActorsWithTag {
        tag: String,
        out_array_var: String,
    },
    ActorHasTag {
        entity_name: String,
        tag: String,
    },
    AddActorTag {
        entity_name: String,
        tag: String,
    },
    RemoveActorTag {
        entity_name: String,
        tag: String,
    },
    GetWorldDeltaSeconds,
    GetTimeSeconds,
    SetGamePaused {
        paused: bool,
    },
    SetGlobalTimeDilation {
        dilation: f32,
    },
    SetTimerByEvent {
        event_name: String,
        time: f32,
        looping: bool,
        #[serde(default)]
        max_once_per_frame: bool,
        #[serde(default)]
        initial_start_delay: f32,
        #[serde(default)]
        initial_start_delay_variance: f32,
    },
    SetTimerByFunctionName {
        function_name: String,
        time: f32,
        looping: bool,
        #[serde(default)]
        max_once_per_frame: bool,
        #[serde(default)]
        initial_start_delay: f32,
        #[serde(default)]
        initial_start_delay_variance: f32,
    },
    ClearTimer {
        event_name: String,
    },
    PauseTimerByHandle {
        event_name: String,
    },
    UnPauseTimerByHandle {
        event_name: String,
    },
    IsTimerActiveByHandle {
        event_name: String,
    },
    IsTimerPausedByHandle {
        event_name: String,
    },
    TimerExistsByHandle {
        event_name: String,
    },
    GetTimerElapsedTimeByHandle {
        event_name: String,
    },
    GetTimerRemainingTimeByHandle {
        event_name: String,
    },
    InvalidateTimerHandle,
    // ── UE5 Enhanced Input System Nodes ──
    EventEnhancedInput {
        action_name: String,
    },
    AddMappingContext {
        context_name: String,
        priority: i32,
    },
    RemoveMappingContext {
        context_name: String,
    },
    ClearAllMappingContexts,
    HasMappingContext {
        context_name: String,
    },
    GetInputActionValue {
        action_name: String,
    },
    RebindInputAction {
        context_name: String,
        action_name: String,
        #[serde(default)]
        mapping_index: usize,
        new_key: String,
    },
    InjectInputForAction {
        action_name: String,
        #[serde(default)]
        value: [f32; 3],
    },
    SetInputSensitivity {
        action_name: String,
        sensitivity: f32,
    },
    SetInputDeadzone {
        action_name: String,
        deadzone: f32,
    },
    ResetInputRebindings,
    GetActiveMappingContexts,
    ArrayContains {
        array_var: String,
    },
    ArrayFind {
        array_var: String,
    },
    ArrayRemoveIndex {
        array_var: String,
    },
    ArrayLastIndex {
        array_var: String,
    },
    RandomBool,
    RandomBoolWithWeight {
        weight: f32,
    },
    NearlyEqualFloat {
        tolerance: f64,
    },
    InRangeFloat {
        min: f64,
        max: f64,
        inclusive: bool,
    },
    ClampInt {
        min: i64,
        max: i64,
    },
    MoveNpcTo {
        entity_name: String,
        destination: [f32; 3],
    },
    LineTraceByChannel {
        origin_entity: String,
        distance: f32,
        out_hit_actor_var: String,
        out_hit_distance_var: String,
        log_hit: bool,
        #[serde(default = "default_trace_channel")]
        trace_channel: String,
        #[serde(default)]
        trace_complex: bool,
        #[serde(default = "default_true")]
        ignore_self: bool,
        #[serde(default)]
        ignore_actors: String,
        #[serde(default = "default_draw_debug")]
        draw_debug: String,
        #[serde(default = "default_debug_duration")]
        debug_duration: f32,
    },
    /// UE5 Multi Line Trace By Channel: returns ALL hits along the ray sorted by distance.
    MultiLineTraceByChannel {
        origin_entity: String,
        distance: f32,
        #[serde(default = "default_trace_channel")]
        trace_channel: String,
        #[serde(default = "default_true")]
        ignore_self: bool,
        #[serde(default)]
        ignore_actors: String,
        #[serde(default = "default_draw_debug")]
        draw_debug: String,
        #[serde(default = "default_debug_duration")]
        debug_duration: f32,
    },
    /// UE5 Line Trace For Objects: raycast filtered by UE5 Object Type (WorldStatic, WorldDynamic, Pawn, Interactable, PhysicsBody...).
    LineTraceForObjects {
        origin_entity: String,
        distance: f32,
        object_type: String,
        #[serde(default = "default_true")]
        ignore_self: bool,
        #[serde(default)]
        ignore_actors: String,
        #[serde(default = "default_draw_debug")]
        draw_debug: String,
        #[serde(default = "default_debug_duration")]
        debug_duration: f32,
    },
    /// UE5 Sphere Trace By Channel: swept 3D sphere raycast (ideal for melee, interaction cones & forgiving aiming).
    SphereTraceByChannel {
        origin_entity: String,
        distance: f32,
        radius: f32,
        #[serde(default = "default_trace_channel")]
        trace_channel: String,
        #[serde(default = "default_true")]
        ignore_self: bool,
        #[serde(default)]
        ignore_actors: String,
        #[serde(default = "default_draw_debug")]
        draw_debug: String,
        #[serde(default = "default_debug_duration")]
        debug_duration: f32,
    },
    /// UE5 Multi Sphere Trace By Channel: swept 3D sphere returning ALL intersected actors.
    MultiSphereTraceByChannel {
        origin_entity: String,
        distance: f32,
        radius: f32,
        #[serde(default = "default_trace_channel")]
        trace_channel: String,
        #[serde(default = "default_true")]
        ignore_self: bool,
        #[serde(default)]
        ignore_actors: String,
        #[serde(default = "default_draw_debug")]
        draw_debug: String,
        #[serde(default = "default_debug_duration")]
        debug_duration: f32,
    },
    /// UE5 Box Trace By Channel: swept 3D oriented/AABB box trace.
    BoxTraceByChannel {
        origin_entity: String,
        distance: f32,
        half_size: [f32; 3],
        #[serde(default = "default_trace_channel")]
        trace_channel: String,
        #[serde(default = "default_true")]
        ignore_self: bool,
        #[serde(default)]
        ignore_actors: String,
        #[serde(default = "default_draw_debug")]
        draw_debug: String,
        #[serde(default = "default_debug_duration")]
        debug_duration: f32,
    },
    /// UE5 Capsule Trace By Channel: swept 3D capsule trace (character clearance / mantle / crouch checks).
    CapsuleTraceByChannel {
        origin_entity: String,
        distance: f32,
        radius: f32,
        half_height: f32,
        #[serde(default = "default_trace_channel")]
        trace_channel: String,
        #[serde(default = "default_true")]
        ignore_self: bool,
        #[serde(default)]
        ignore_actors: String,
        #[serde(default = "default_draw_debug")]
        draw_debug: String,
        #[serde(default = "default_debug_duration")]
        debug_duration: f32,
    },
    /// UE5 Sphere Overlap Actors: instant 3D spatial overlap around a center point or actor.
    SphereOverlapActors {
        origin_entity: String,
        radius: f32,
        object_filter: String,
        #[serde(default = "default_true")]
        ignore_self: bool,
        #[serde(default)]
        ignore_actors: String,
    },
    /// UE5 Pure `Break Hit Result`: unpacks every field of `FHitResult` (BlockingHit, Time, Distance, Location, ImpactPoint, ImpactNormal, HitActor, HitComponent, PhysMat, TraceStart, TraceEnd).
    BreakHitResult,
    /// UE5 Pure `Get Actor Forward Vector`: returns normalized forward `Vec3` of an Actor.
    GetActorForwardVector {
        entity_name: String,
    },
    /// UE5 Pure `Get Camera Ray`: returns active camera `Location`, `Forward`, and `End` point at `distance`.
    GetCameraRay {
        distance: f32,
    },
    SetHudText {
        widget_name: String,
        text: String,
    },
    OpenLevel {
        level_name: String,
    },
    SaveGameSlot {
        slot_name: String,
    },
    LoadGameSlot {
        slot_name: String,
    },
    CameraShake {
        intensity: f32,
    },
    NotifyQuestEvent {
        event_key: String,
        amount: u32,
    },

    // Geographic Location, Cartography, Action HUD & Surface Materials
    GetGeographicLocation,
    GetCurrentStreet,
    GetCurrentDistrict,
    GetCurrentCity,
    GetNearestAddress,
    AddMapMarker {
        marker_id: String,
        label: String,
        location: [f32; 3],
        category: String,
    },
    RemoveMapMarker {
        marker_id: String,
    },
    SetWaypoint {
        location: [f32; 3],
        label: String,
    },
    SetMinimapZoom {
        zoom_m: f32,
    },
    ShowLocationBanner {
        title: String,
        subtitle: String,
    },
    ShowBossHud {
        boss_name: String,
        visible: bool,
    },
    UpdateMissionTracker {
        quest_id: String,
        objective_text: String,
        progress: u32,
        total: u32,
    },
    SetSurfaceMaterial {
        target_id: String,
        material_name: String,
    },

    // Audio, Niagara VFX, Animation Blueprint, Hooks & Persistence
    PlaySoundSurface {
        surface: String,
    },
    NiagaraSpawnAtLocation {
        system_name: String,
        location: [f32; 3],
        scale: f32,
        tag: String,
    },
    NiagaraSetUserParam {
        instance_tag: String,
        param_name: String,
        value: f32,
    },
    NiagaraTriggerSurfaceImpact {
        surface: String,
        location: [f32; 3],
        intensity: f32,
    },
    AbpLinkAnimLayer {
        layer_name: String,
        blend_time: f32,
    },
    AbpPlayMontage {
        montage_name: String,
        slot: String,
        blend_in: f32,
        blend_out: f32,
    },
    FireHook {
        hook_name: String,
        payload: Value,
    },
    SetPersistenceFlag {
        key: String,
        value: Value,
    },

    // UE5 Functions, Macros & Event Dispatchers
    FunctionEntry {
        function_name: String,
    },
    FunctionReturn,
    CallFunction {
        function_name: String,
    },
    MacroEntry {
        macro_name: String,
    },
    MacroOutput,
    CallMacro {
        macro_name: String,
    },
    CallDispatcher {
        dispatcher_name: String,
    },
    BindEventToDispatcher {
        target_blueprint: String,
        dispatcher_name: String,
        bound_event: String,
    },
    UnbindEventFromDispatcher {
        target_blueprint: String,
        dispatcher_name: String,
        bound_event: String,
    },
    UnbindAllFromDispatcher {
        target_blueprint: String,
        dispatcher_name: String,
    },
    /// UE5 Reroute Node ("ponte sul filo") created by double-clicking any wire to organize graphs cleanly.
    Reroute {
        pin_type: PinType,
    },

    // Urban World Editor & Semantic City Queries
    GetNearbyBuildings {
        radius: f32,
    },
    SetBuildingFloors {
        building_id: u64,
        floors: u32,
    },
    AddBalcony {
        building_id: u64,
        floor: u32,
        facade_index: u8,
    },
    SetTrafficLightState {
        light_id: u64,
        phase: String,
    },
    GetAvailableParking {
        radius: f32,
    },

    // Advanced Dialogue & Narrative Framework
    StartDialogue {
        dialogue_id: String,
    },
    EndDialogue {
        session_id: u64,
    },
    SelectDialogueChoice {
        session_id: u64,
        choice_id: String,
    },
    SetDialogueVariable {
        name: String,
        value: bool,
    },
    GetRelationship {
        character_id: String,
    },
    HasDialogueOccurred {
        dialogue_id: String,
    },

    // Vehicle, Driving & Traffic System
    SpawnVehicle {
        kind: String,
        position: [f32; 3],
    },
    EnterVehicle {
        vehicle_id: u64,
    },
    ExitVehicle {
        vehicle_id: u64,
    },
    SetVehicleThrottle {
        vehicle_id: u64,
        throttle: f32,
    },
    GetVehicleSpeedKmh {
        vehicle_id: u64,
    },
    SetTrafficDestination {
        agent_id: u64,
        destination: [f32; 3],
    },

    // High-Fidelity Vehicle Parts, Paint, Interiors, Cameras & Destruction
    SetVehiclePaint {
        vehicle_id: u64,
        finish: String,
        rgb: [f32; 3],
    },
    SetVehiclePartOpen {
        vehicle_id: u64,
        part_id: String,
        open: bool,
    },
    ApplyVehiclePartDamage {
        vehicle_id: u64,
        part_id: String,
        energy_j: f32,
    },
    RepairVehicle {
        vehicle_id: u64,
    },
    SetActiveVehicleCamera {
        vehicle_id: u64,
        camera_id: String,
    },
    SetDashboardIndicator {
        vehicle_id: u64,
        indicator_id: String,
        mode: String,
    },
    SetVehicleWeatherDirt {
        vehicle_id: u64,
        wetness: f32,
        dirt: f32,
        wear: f32,
    },

    // Advanced 3D Combat, Combo Graph, Equipment, Defense & Character Lifecycle
    StartCombatAttack {
        input_kind: String,
    },
    CancelCombatAttack,
    EquipWeaponAsset {
        weapon_id: String,
    },
    DropEquippedWeapon,
    PerformCombatDodge,
    PerformCombatParry,
    SetCombatLockOn {
        target_id: Option<u64>,
    },
    KillCharacter {
        entity_id: u64,
    },
    ReviveCharacter {
        entity_id: u64,
    },

    // === FULL RUST LANGUAGE NODES ===
    // Option & Result (Error handling without panics)
    RustOptionSome,
    RustOptionNone,
    RustOptionIsSome,
    RustOptionUnwrapOr,
    RustResultOk,
    RustResultErr,
    RustResultIsOk,
    RustTryPropagate,

    // Enum, Struct, Tuple & Exhaustive Pattern Matching
    RustMakeStruct {
        struct_name: String,
        field_a: String,
        field_b: String,
    },
    RustBreakStruct {
        struct_name: String,
        field: String,
    },
    RustMakeEnum {
        enum_name: String,
        variant: String,
    },
    RustMatchEnum {
        enum_name: String,
        arm_a: String,
        arm_b: String,
        arm_c: String,
    },
    RustMakeTuple,
    RustBreakTuple,

    // Ownership, Borrowing & Mutability
    RustBorrowRef {
        var_name: String,
    },
    RustBorrowMut {
        var_name: String,
    },
    RustCloneValue,
    RustMoveValue {
        from_var: String,
        to_var: String,
    },

    // Traits, Interfaces & Generics
    RustCallTraitMethod {
        trait_name: String,
        method_name: String,
    },
    RustImplementsTrait {
        trait_name: String,
    },
    RustGenericCast {
        target_type: String,
    },

    // Iterators, Vec & HashMap Collections
    RustForEach {
        array_var: String,
    },
    RustVecPop {
        array_var: String,
    },
    RustVecRemove {
        array_var: String,
    },
    RustVecContains {
        array_var: String,
    },
    RustVecFilterGt {
        array_var: String,
        threshold: f64,
    },
    RustVecMapScale {
        array_var: String,
        factor: f64,
    },
    RustMapInsert {
        map_var: String,
    },
    RustMapGet {
        map_var: String,
    },
    RustMapRemove {
        map_var: String,
    },
    RustMapContainsKey {
        map_var: String,
    },
    RustMapLen {
        map_var: String,
    },
    RustLoopBreak,
    RustLoopContinue,

    // Bitwise & Advanced Math / Trigonometry / Quaternions
    BitAnd,
    BitOr,
    BitXor,
    BitNot,
    BitShl,
    BitShr,
    MathSqrt,
    MathFloor,
    MathCeil,
    MathRound,
    MathTan,
    MathAtan2,
    MathSignum,
    MathDegToRad,
    MathRadToDeg,
    MathSmoothStep,
    Vec3Dot,
    Vec3Cross,
    Vec3Length,
    Vec3Reflect,
    Vec3Project,
    QuatFromEuler,
    QuatMultiply,
    QuatSlerp,
    QuatRotateVec3,

    // Advanced String Operations
    StringLen,
    StringSplit {
        delimiter: String,
    },
    StringReplace {
        from: String,
        to: String,
    },
    StringToLower,
    StringToUpper,
    StringTrim,
    StringFormat,

    // Engine-Wide APIs (Camera, Weather, Materials, Audio, Destruction, Input & Time)
    SetCameraFov {
        fov_deg: f32,
    },
    BlendToVirtualCamera {
        camera_name: String,
        blend_s: f32,
    },
    PlayCinematicSequence {
        sequence_name: String,
    },
    SetWeatherPreset {
        preset: String,
    },
    SetTimeOfDay {
        hour: f32,
    },
    /// Mandato 58 WS148: Complete DragonSky & DragonWeather Blueprint Nodes
    SetDate {
        day_of_year: u16,
    },
    TransitionWeather {
        preset: String,
        duration_s: f32,
    },
    SetCloudCoverage {
        coverage: f32,
    },
    SetWind {
        speed_mps: f32,
        direction: [f32; 3],
    },
    SpawnWeatherVolume {
        name: String,
        preset: String,
        radius_m: f32,
    },
    TriggerLightning {
        strike_pos: [f32; 3],
        peak_intensity: f32,
    },
    StartRain {
        intensity: f32,
    },
    StopRain,
    StartSnow {
        intensity: f32,
    },
    SetFog {
        density: f32,
    },
    GetTemperature,
    GetWeatherState,
    GetSunDirection,
    EventOnWeatherChanged,
    EventOnSunrise,
    EventOnSunset,
    EventOnStormStarted,
    SampleWindAt,
    SetSurfaceWetness {
        entity_name: String,
        wetness: f32,
    },
    PlaySpatialSound {
        cue_id: String,
    },
    SetAcousticPortal {
        portal_name: String,
        openness: f32,
    },
    TriggerFracture {
        entity_name: String,
        energy_j: f32,
    },
    GetInputAxis {
        axis_name: String,
    },
    IsKeyDown {
        key: String,
    },
    SetTimeDilation {
        scale: f32,
    },
    GetDeltaTime,
    GetGameTime,

    // Pre-Rendered Backgrounds & Fixed Camera
    EventOnCameraZoneChanged,
    SetPreRenderedMode {
        enabled: bool,
    },
    SetPreRenderedPlate {
        plate_path: String,
        depth_mask_path: String,
    },
    AddFixedCameraZone {
        zone_id: String,
        plate_path: String,
        fov_deg: f32,
    },
    SetFixedCamera {
        fov_deg: f32,
    },
    GetActiveCameraZone,
    IsPlayerInCameraZone {
        zone_id: String,
    },
    SetShadowCatcherOpacity {
        opacity: f32,
    },
    SetZoneLightFlicker {
        light_name: String,
        speed: f32,
        amount: f32,
    },
    TriggerCameraCut {
        zone_id: String,
        fade_s: f32,
    },

    // UE5 Level Travel (`OpenLevel`), Level Streaming & Global `GameInstance` Singleton Persistence
    OpenLevelTravel {
        level_name: String,
        player_start_tag: String,
        fade_s: f32,
    },
    LoadStreamLevel {
        level_name: String,
        make_visible: bool,
    },
    UnloadStreamLevel {
        level_name: String,
    },
    GetGameInstanceVar {
        key: String,
    },
    SetGameInstanceVar {
        key: String,
        value: String,
    },

    // Decoupled Blueprint Interfaces (UE5 BPI) & Class Hierarchy Casting
    EventOnInterfaceMessage {
        interface_name: String,
        function_name: String,
    },
    SendInterfaceMessage {
        interface_name: String,
        function_name: String,
        target_entity: String,
    },
    DoesImplementInterface {
        interface_name: String,
        target_entity: String,
    },
    CastToClass {
        target_class: String,
        target_entity: String,
    },

    // Game-Dev Optimized Rust Nodes (AI, Combat, Movement, Cooldowns, Loot, Gameplay Tags)
    GameFindNearestActorByTag {
        tag: String,
    },
    GameCheckLineOfSight {
        from_entity: String,
        to_entity: String,
        max_dist: f32,
    },
    /// Loads a shared decision asset and evaluates its conditions against Blueprint Bool variables.
    GameEvaluateDecisionAsset {
        asset_path: String,
    },
    GameSmoothDampVec3 {
        speed: f32,
    },
    GameCooldownGate {
        cooldown_s: f32,
    },
    GameWeightedRandom,
    GameApplyArmorDamage {
        armor_pct: f32,
    },
    GamePredictInterceptPos {
        projectile_speed: f32,
    },
    GameHasGameplayTag {
        entity_name: String,
        tag: String,
    },

    // Advanced VFX Engine Complete Blueprint API (§14 — 24 Nodes)
    SpawnVfx {
        system_name: String,
        tag: String,
    },
    SpawnVfxAttached {
        system_name: String,
        entity_name: String,
        socket_name: String,
        tag: String,
    },
    SpawnVfxAtLocation {
        system_name: String,
        location: [f32; 3],
        scale: f32,
        tag: String,
    },
    SpawnVfxComposition {
        composition_id: String,
        location: [f32; 3],
        scale: f32,
    },
    PlayVfx {
        instance_tag: String,
    },
    PauseVfx {
        instance_tag: String,
    },
    StopVfx {
        instance_tag: String,
    },
    DestroyVfx {
        instance_tag: String,
    },
    SetVfxParameter {
        instance_tag: String,
        param_name: String,
        value: f32,
    },
    SetVfxColor {
        instance_tag: String,
        rgba: [f32; 4],
    },
    SetVfxIntensity {
        instance_tag: String,
        intensity: f32,
    },
    SetVfxDirection {
        instance_tag: String,
        direction: [f32; 3],
    },
    SetVfxScale {
        instance_tag: String,
        scale: f32,
    },
    SetVfxQuality {
        instance_tag: String,
        quality: String,
    },
    TriggerVfxBurst {
        instance_tag: String,
        count: u32,
    },
    EnableVfxEmitter {
        instance_tag: String,
        emitter_name: String,
    },
    DisableVfxEmitter {
        instance_tag: String,
        emitter_name: String,
    },
    AttachVfxToSocket {
        instance_tag: String,
        entity_name: String,
        socket_name: String,
    },
    SetVfxVectorField {
        instance_tag: String,
        strength: f32,
        frequency: f32,
    },
    SetVfxCollisionMode {
        instance_tag: String,
        enabled: bool,
        restitution: f32,
    },
    GetVfxStatus {
        instance_tag: String,
    },
    EventOnVfxFinished {
        tag_filter: String,
    },
    EventOnVfxCollision {
        tag_filter: String,
    },
    EventOnVfxEvent {
        event_name: String,
    },

    // Universal Gameplay Framework Blueprint API (§1–§8)
    GasGetAttribute {
        entity_name: String,
        attribute_id: String,
    },
    GasSetAttributeBase {
        entity_name: String,
        attribute_id: String,
        value: f32,
    },
    GasActivateAbility {
        entity_name: String,
        ability_id: String,
    },
    GasApplyEffect {
        entity_name: String,
        effect_id: String,
        magnitude: f32,
        duration_s: f32,
    },
    GasAddGameplayTag {
        entity_name: String,
        tag: String,
    },
    GasRemoveGameplayTag {
        entity_name: String,
        tag: String,
    },
    InventoryGiveItem {
        entity_name: String,
        item_id: String,
        quantity: u32,
    },
    InventoryEquipItem {
        entity_name: String,
        item_id: String,
        slot: String,
    },
    InteractionTrigger {
        actor_name: String,
        target_name: String,
        action_id: String,
    },
    FactionGetAttitude {
        faction_a: String,
        faction_b: String,
    },
}

impl BlueprintNodeKind {
    /// Return `(input_pins, output_pins)` for UE5 multi-pin rendering & typed wiring.
    pub fn pins(&self) -> (Vec<PinDef>, Vec<PinDef>) {
        use PinType::*;
        match self {
            Self::EventCustom { .. } => (
                vec![],
                vec![
                    PinDef::new("exec_out", "", Exec),
                    PinDef::new("delegate_out", "", Delegate),
                ],
            ),
            Self::Reroute { pin_type } => {
                if *pin_type == Exec {
                    (
                        vec![PinDef::new("exec_in", "", Exec)],
                        vec![PinDef::new("exec_out", "", Exec)],
                    )
                } else {
                    (
                        vec![PinDef::new("in", "", *pin_type)],
                        vec![PinDef::new("out", "", *pin_type)],
                    )
                }
            }
            Self::EventBeginPlay
            | Self::EventOnHook { .. }
            | Self::EventInputKey { .. }
            | Self::EventOnOverlap { .. }
            | Self::EventTimer { .. }
            | Self::FunctionEntry { .. }
            | Self::MacroEntry { .. }
            | Self::EventOnVfxFinished { .. }
            | Self::EventOnVfxEvent { .. } => (vec![], vec![PinDef::new("exec_out", "Exec", Exec)]),
            Self::EventOnVfxCollision { .. } => (
                vec![],
                vec![
                    PinDef::new("exec_out", "Exec", Exec),
                    PinDef::new("hit_location", "Hit Location", Vec3),
                ],
            ),
            Self::FunctionReturn | Self::MacroOutput => {
                (vec![PinDef::new("exec_in", "In", Exec)], vec![])
            }
            Self::EventTick => (
                vec![],
                vec![
                    PinDef::new("exec_out", "Exec", Exec),
                    PinDef::new("dt", "DeltaTime", Float),
                ],
            ),
            Self::Branch => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("condition", "Cond", Bool),
                ],
                vec![
                    PinDef::new("true", "True", Exec),
                    PinDef::new("false", "False", Exec),
                ],
            ),
            Self::LineTraceByChannel { .. }
            | Self::LineTraceForObjects { .. }
            | Self::SphereTraceByChannel { .. }
            | Self::BoxTraceByChannel { .. }
            | Self::CapsuleTraceByChannel { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("start", "Start", Vec3),
                    PinDef::new("end", "End", Vec3),
                    PinDef::new("ignore_actor", "Ignore Actor", String),
                ],
                vec![
                    PinDef::new("hit", "Hit", Exec),
                    PinDef::new("miss", "Miss", Exec),
                    PinDef::new("return_value", "Return Value", Bool),
                    PinDef::new("out_hit", "Out Hit", Struct),
                    PinDef::new("hit_actor", "Hit Actor", String),
                    PinDef::new("hit_location", "Impact Point", Vec3),
                    PinDef::new("hit_normal", "Impact Normal", Vec3),
                    PinDef::new("hit_distance", "Distance", Float),
                    PinDef::new("hit_surface", "Phys Mat", String),
                ],
            ),
            Self::MultiLineTraceByChannel { .. } | Self::MultiSphereTraceByChannel { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("start", "Start", Vec3),
                    PinDef::new("end", "End", Vec3),
                    PinDef::new("ignore_actor", "Ignore Actor", String),
                ],
                vec![
                    PinDef::new("hit", "Hit", Exec),
                    PinDef::new("miss", "Miss", Exec),
                    PinDef::new("return_value", "Return Value", Bool),
                    PinDef::new("hit_count", "Hit Count", Int),
                    PinDef::new("out_hit", "First Hit", Struct),
                    PinDef::new("hit_actor", "First Actor", String),
                    PinDef::new("all_actors", "All Hit Actors", String),
                ],
            ),
            Self::SphereOverlapActors { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("center", "Sphere Pos", Vec3),
                    PinDef::new("radius", "Radius", Float),
                ],
                vec![
                    PinDef::new("hit", "Overlapped", Exec),
                    PinDef::new("miss", "None", Exec),
                    PinDef::new("return_value", "Return Value", Bool),
                    PinDef::new("count", "Count", Int),
                    PinDef::new("nearest_actor", "Nearest Actor", String),
                    PinDef::new("all_actors", "Out Actors", String),
                ],
            ),
            Self::BreakHitResult => (
                vec![PinDef::new("hit", "Hit", Struct)],
                vec![
                    PinDef::new("blocking_hit", "Blocking Hit", Bool),
                    PinDef::new("time", "Time", Float),
                    PinDef::new("distance", "Distance", Float),
                    PinDef::new("location", "Location", Vec3),
                    PinDef::new("impact_point", "Impact Point", Vec3),
                    PinDef::new("impact_normal", "Impact Normal", Vec3),
                    PinDef::new("hit_actor", "Hit Actor", String),
                    PinDef::new("hit_component", "Hit Component", String),
                    PinDef::new("phys_mat", "Phys Mat", String),
                    PinDef::new("trace_start", "Trace Start", Vec3),
                    PinDef::new("trace_end", "Trace End", Vec3),
                ],
            ),
            Self::GetActorForwardVector { .. } => {
                (vec![], vec![PinDef::new("out", "Forward", Vec3)])
            }
            Self::GetCameraRay { .. } => (
                vec![PinDef::new("distance", "Distance", Float)],
                vec![
                    PinDef::new("start", "Location", Vec3),
                    PinDef::new("forward", "Forward", Vec3),
                    PinDef::new("end", "End", Vec3),
                ],
            ),
            Self::Sequence { count } => {
                let n = (*count).clamp(2, 12);
                let outs = (0..n)
                    .map(|i| PinDef::dynamic(format!("then_{i}"), format!("Then {i}"), Exec))
                    .collect();
                (vec![PinDef::new("exec_in", "In", Exec)], outs)
            }
            Self::ForLoop { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("first_index", "First Index", Int),
                    PinDef::new("last_index", "Last Index", Int),
                ],
                vec![
                    PinDef::new("loop_body", "Loop Body", Exec),
                    PinDef::new("index", "Index", Int),
                    PinDef::new("completed", "Completed", Exec),
                ],
            ),
            Self::ForLoopWithBreak { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("first_index", "First Index", Int),
                    PinDef::new("last_index", "Last Index", Int),
                    PinDef::new("break_in", "Break", Exec),
                ],
                vec![
                    PinDef::new("loop_body", "Loop Body", Exec),
                    PinDef::new("index", "Index", Int),
                    PinDef::new("completed", "Completed", Exec),
                ],
            ),
            Self::WhileLoop { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("condition", "Cond", Bool),
                ],
                vec![
                    PinDef::new("loop_body", "Loop Body", Exec),
                    PinDef::new("completed", "Completed", Exec),
                ],
            ),
            Self::FlipFlop => (
                vec![PinDef::new("exec_in", "In", Exec)],
                vec![
                    PinDef::new("a", "A", Exec),
                    PinDef::new("b", "B", Exec),
                    PinDef::new("is_a", "Is A", Bool),
                ],
            ),
            Self::DoOnce => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("reset", "Reset", Exec),
                ],
                vec![PinDef::new("exec_out", "Completed", Exec)],
            ),
            Self::Gate { .. } => (
                vec![
                    PinDef::new("exec_in", "Enter", Exec),
                    PinDef::new("open", "Open", Exec),
                    PinDef::new("close", "Close", Exec),
                    PinDef::new("toggle", "Toggle", Exec),
                ],
                vec![PinDef::new("exec_out", "Exit", Exec)],
            ),
            Self::SwitchOnInt => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("selection", "Selection", Int),
                ],
                vec![
                    PinDef::new("case_0", "0", Exec),
                    PinDef::new("case_1", "1", Exec),
                    PinDef::new("case_2", "2", Exec),
                    PinDef::new("default", "Default", Exec),
                ],
            ),
            Self::SwitchOnIntCases {
                start_index,
                case_count,
                has_default,
            } => {
                let n = (*case_count).clamp(1, 16);
                let mut outs = Vec::with_capacity(n + 1);
                if *has_default {
                    outs.push(PinDef::new("default", "Default", Exec));
                }
                for i in 0..n {
                    let val = *start_index + i as i64;
                    outs.push(PinDef::dynamic(format!("case_{i}"), val.to_string(), Exec));
                }
                (
                    vec![
                        PinDef::new("exec_in", "In", Exec),
                        PinDef::new("selection", "Selection", Int),
                    ],
                    outs,
                )
            }
            Self::SwitchOnString { case_a, case_b } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("selection", "Selection", String),
                ],
                vec![
                    PinDef::new("default", "Default", Exec),
                    PinDef::dynamic(
                        "case_a",
                        if case_a.is_empty() {
                            "Case A".to_string()
                        } else {
                            case_a.clone()
                        },
                        Exec,
                    ),
                    PinDef::dynamic(
                        "case_b",
                        if case_b.is_empty() {
                            "Case B".to_string()
                        } else {
                            case_b.clone()
                        },
                        Exec,
                    ),
                ],
            ),
            Self::SwitchOnStringList {
                cases, has_default, ..
            } => {
                let mut outs = Vec::with_capacity(cases.len() + 1);
                if *has_default {
                    outs.push(PinDef::new("default", "Default", Exec));
                }
                for (i, c) in cases.iter().enumerate() {
                    let lbl = if c.is_empty() {
                        format!("Case {i}")
                    } else {
                        c.clone()
                    };
                    outs.push(PinDef::dynamic(format!("case_{i}"), lbl, Exec));
                }
                (
                    vec![
                        PinDef::new("exec_in", "In", Exec),
                        PinDef::new("selection", "Selection", String),
                    ],
                    outs,
                )
            }
            Self::SwitchOnName { cases, has_default } => {
                let mut outs = Vec::with_capacity(cases.len() + 1);
                if *has_default {
                    outs.push(PinDef::new("default", "Default", Exec));
                }
                for (i, c) in cases.iter().enumerate() {
                    let lbl = if c.is_empty() {
                        format!("Name_{i}")
                    } else {
                        c.clone()
                    };
                    outs.push(PinDef::dynamic(format!("case_{i}"), lbl, Exec));
                }
                (
                    vec![
                        PinDef::new("exec_in", "In", Exec),
                        PinDef::new("selection", "Selection", Name),
                    ],
                    outs,
                )
            }
            Self::SwitchOnEnum {
                cases, has_default, ..
            } => {
                let mut outs = Vec::with_capacity(cases.len() + 1);
                if *has_default {
                    outs.push(PinDef::new("default", "Default", Exec));
                }
                for (i, c) in cases.iter().enumerate() {
                    let lbl = if c.is_empty() {
                        format!("Enum_{i}")
                    } else {
                        c.clone()
                    };
                    outs.push(PinDef::dynamic(format!("case_{i}"), lbl, Exec));
                }
                (
                    vec![
                        PinDef::new("exec_in", "In", Exec),
                        PinDef::new("selection", "Selection", Enum),
                    ],
                    outs,
                )
            }
            Self::Select => (
                vec![
                    PinDef::new("condition", "Pick A", Bool),
                    PinDef::new("a", "True (A)", Any),
                    PinDef::new("b", "False (B)", Any),
                ],
                vec![PinDef::new("out", "Result", Any)],
            ),
            Self::Delay { .. } | Self::RetriggerableDelay { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("duration", "Duration", Float),
                ],
                vec![PinDef::new("completed", "Completed", Exec)],
            ),
            Self::ConstFloat(_) => (vec![], vec![PinDef::new("out", "Float", Float)]),
            Self::ConstInt(_) => (vec![], vec![PinDef::new("out", "Int", Int)]),
            Self::ConstBool(_) => (vec![], vec![PinDef::new("out", "Bool", Bool)]),
            Self::ConstString(_) => (vec![], vec![PinDef::new("out", "Str", String)]),
            Self::ConstVec3(_) => (vec![], vec![PinDef::new("out", "Vec3", Vec3)]),
            Self::GetVariable { .. } => (vec![], vec![PinDef::new("out", "Val", Any)]),
            Self::SetVariable { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("value", "Val", Any),
                ],
                vec![PinDef::new("exec_out", "Out", Exec)],
            ),
            Self::IncrementVar { .. } => (
                vec![PinDef::new("exec_in", "In", Exec)],
                vec![
                    PinDef::new("exec_out", "Out", Exec),
                    PinDef::new("out", "NewVal", Float),
                ],
            ),
            Self::ArrayPush { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("item", "Item", Any),
                ],
                vec![PinDef::new("exec_out", "Out", Exec)],
            ),
            Self::ArrayAddUnique { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("item", "Item", Any),
                ],
                vec![
                    PinDef::new("exec_out", "Out", Exec),
                    PinDef::new("index", "Index", Int),
                ],
            ),
            Self::ArraySetElem { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("index", "Index", Int),
                    PinDef::new("item", "Item", Any),
                ],
                vec![PinDef::new("exec_out", "Out", Exec)],
            ),
            Self::ArrayGet { .. } => (
                vec![PinDef::new("index", "Index", Int)],
                vec![PinDef::new("out", "Item", Any)],
            ),
            Self::ArrayLength { .. } => (vec![], vec![PinDef::new("out", "Length", Int)]),
            Self::ArrayClear { .. } | Self::MapClear { .. } => (
                vec![PinDef::new("exec_in", "In", Exec)],
                vec![PinDef::new("exec_out", "Out", Exec)],
            ),
            Self::MapKeys { .. } => (vec![], vec![PinDef::new("out", "Keys", Any)]),
            Self::MapValues { .. } => (vec![], vec![PinDef::new("out", "Values", Any)]),
            Self::MathAdd
            | Self::MathSub
            | Self::MathMul
            | Self::MathDiv
            | Self::MathMod
            | Self::MathPow
            | Self::MathMin
            | Self::MathMax => (
                vec![PinDef::new("a", "A", Float), PinDef::new("b", "B", Float)],
                vec![PinDef::new("out", "Res", Float)],
            ),
            Self::MathSin | Self::MathCos | Self::MathAbs => (
                vec![PinDef::new("a", "In", Float)],
                vec![PinDef::new("out", "Res", Float)],
            ),
            Self::MathLerp => (
                vec![
                    PinDef::new("a", "A", Float),
                    PinDef::new("b", "B", Float),
                    PinDef::new("alpha", "Alpha", Float),
                ],
                vec![PinDef::new("out", "Res", Float)],
            ),
            Self::MathClamp { .. } => (
                vec![PinDef::new("a", "Val", Float)],
                vec![PinDef::new("out", "Res", Float)],
            ),
            Self::RandomFloat { .. } | Self::GetDistance { .. } => {
                (vec![], vec![PinDef::new("out", "Float", Float)])
            }
            Self::RandomInt { .. } => (vec![], vec![PinDef::new("out", "Int", Int)]),
            Self::CompareGreater
            | Self::CompareLess
            | Self::CompareGreaterEq
            | Self::CompareLessEq
            | Self::CompareEqual
            | Self::CompareNotEqual => (
                vec![PinDef::new("a", "A", Float), PinDef::new("b", "B", Float)],
                vec![PinDef::new("out", "Bool", Bool)],
            ),
            Self::LogicAnd | Self::LogicOr | Self::LogicXor => (
                vec![PinDef::new("a", "A", Bool), PinDef::new("b", "B", Bool)],
                vec![PinDef::new("out", "Bool", Bool)],
            ),
            Self::LogicNot => (
                vec![PinDef::new("a", "In", Bool)],
                vec![PinDef::new("out", "Not", Bool)],
            ),
            Self::MakeVec3 => (
                vec![
                    PinDef::new("x", "X", Float),
                    PinDef::new("y", "Y", Float),
                    PinDef::new("z", "Z", Float),
                ],
                vec![PinDef::new("out", "Vec3", Vec3)],
            ),
            Self::BreakVec3 => (
                vec![PinDef::new("vec", "Vec3", Vec3)],
                vec![
                    PinDef::new("x", "X", Float),
                    PinDef::new("y", "Y", Float),
                    PinDef::new("z", "Z", Float),
                ],
            ),
            Self::Vec3Add | Self::Vec3Sub => (
                vec![PinDef::new("a", "A", Vec3), PinDef::new("b", "B", Vec3)],
                vec![PinDef::new("out", "Vec3", Vec3)],
            ),
            Self::Vec3Scale => (
                vec![
                    PinDef::new("vec", "Vec", Vec3),
                    PinDef::new("scale", "Scale", Float),
                ],
                vec![PinDef::new("out", "Vec3", Vec3)],
            ),
            Self::Vec3Normalize => (
                vec![PinDef::new("vec", "Vec", Vec3)],
                vec![PinDef::new("out", "Norm", Vec3)],
            ),
            Self::Vec3Distance => (
                vec![PinDef::new("a", "A", Vec3), PinDef::new("b", "B", Vec3)],
                vec![PinDef::new("out", "Dist", Float)],
            ),
            Self::Vec3Lerp => (
                vec![
                    PinDef::new("a", "A", Vec3),
                    PinDef::new("b", "B", Vec3),
                    PinDef::new("alpha", "Alpha", Float),
                ],
                vec![PinDef::new("out", "Vec3", Vec3)],
            ),
            Self::StringAppend => (
                vec![PinDef::new("a", "A", String), PinDef::new("b", "B", String)],
                vec![PinDef::new("out", "Str", String)],
            ),
            Self::StringContains => (
                vec![
                    PinDef::new("a", "Text", String),
                    PinDef::new("b", "Sub", String),
                ],
                vec![PinDef::new("out", "Found", Bool)],
            ),
            Self::ToString => (
                vec![PinDef::new("a", "Val", Any)],
                vec![PinDef::new("out", "Str", String)],
            ),
            Self::GetActorLocation { .. } => (vec![], vec![PinDef::new("out", "Loc", Vec3)]),
            Self::PrintLog { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("msg", "Text", Any),
                ],
                vec![PinDef::new("exec_out", "Out", Exec)],
            ),
            Self::NiagaraSpawnAtLocation { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("location", "Location", Vec3),
                    PinDef::new("scale", "Scale", Float),
                ],
                vec![PinDef::new("exec_out", "Out", Exec)],
            ),
            Self::NiagaraSetUserParam { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("value", "Value", Float),
                ],
                vec![PinDef::new("exec_out", "Out", Exec)],
            ),
            Self::NiagaraTriggerSurfaceImpact { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("location", "Location", Vec3),
                    PinDef::new("intensity", "Intensity", Float),
                ],
                vec![PinDef::new("exec_out", "Out", Exec)],
            ),
            Self::GetGeographicLocation => (
                vec![],
                vec![
                    PinDef::new("city", "City", String),
                    PinDef::new("district", "District", String),
                    PinDef::new("street", "Street", String),
                ],
            ),
            Self::GetCurrentStreet
            | Self::GetCurrentDistrict
            | Self::GetCurrentCity
            | Self::GetNearestAddress => (vec![], vec![PinDef::new("value", "Value", String)]),
            Self::AddMapMarker { .. } | Self::SetWaypoint { .. } => (
                vec![
                    PinDef::new("exec_in", "In", Exec),
                    PinDef::new("location", "Location", Vec3),
                ],
                vec![PinDef::new("exec_out", "Out", Exec)],
            ),
            Self::RemoveMapMarker { .. }
            | Self::SetMinimapZoom { .. }
            | Self::ShowLocationBanner { .. }
            | Self::ShowBossHud { .. }
            | Self::UpdateMissionTracker { .. }
            | Self::SetSurfaceMaterial { .. } => (
                vec![PinDef::new("exec_in", "In", Exec)],
                vec![PinDef::new("exec_out", "Out", Exec)],
            ),
            _ => crate::nodes_rust::rust_node_pins(self),
        }
    }
}
