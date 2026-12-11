//! Reusable UE5-Style Template Blueprint Actors (`template_blueprints.rs`).
//! Exposes template gameplay systems (Pre-Rendered Camera Zones, Level Manager, Locked Doors,
//! Flickering Lanterns, Save Typewriter, Pickup Items, Target Pillars, Jump Pads) as full,
//! editable Blueprint Classes in the Content Browser (`Blueprints/`) and Outliner!

use crate::EditorApp;
use engine_core::actor_class::{ClassCategory, ClassDef};
use engine_scripting::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};
use serde_json::json;

fn add_bp_var(
    bp: &mut BlueprintGraph,
    name: &str,
    vt: PinType,
    val: serde_json::Value,
    cat: &str,
    tip: &str,
) {
    let mut v = BlueprintVariable::new(name, vt);
    v.default_value = val;
    v.category = cat.into();
    v.tooltip = tip.into();
    v.instance_editable = true;
    bp.add_variable(v);
}

fn register_bp_class(
    app: &mut EditorApp,
    name: &str,
    parent: &str,
    icon: &str,
    color: [u8; 3],
    description: &str,
    components: &[&str],
) {
    let mut reg = app.ctx.classes.write();
    if reg.get(name).is_none() {
        let mut cls = ClassDef::new(name, Some(parent), ClassCategory::Custom, description);
        cls.icon = icon.into();
        cls.color = color;
        cls.blueprint_name = Some(name.into());
        cls.folder = "Blueprints".into();
        cls.default_components = components.iter().map(|s| (*s).to_string()).collect();
        reg.register(cls);
    }
}

impl EditorApp {
    /// Installs all reusable Survival Horror & Pre-Rendered Camera Blueprint Actors into the Content Browser.
    pub(crate) fn install_survival_horror_blueprint_actors(&mut self) {
        self.install_bp_prerendered_level_manager();
        self.install_bp_prerendered_camera_zone();
        self.install_bp_locked_door();
        self.install_bp_flickering_lantern();
        self.install_bp_save_typewriter();
        self.install_bp_pickup_item();
    }

    /// Installs reusable First-Person template Blueprint Actors (`BP_TargetPillar`, `BP_PickupItem`).
    #[allow(dead_code)]
    pub(crate) fn install_first_person_blueprint_actors(&mut self) {
        self.install_bp_target_pillar();
        self.install_bp_pickup_item();
    }

    /// Installs reusable Third-Person / StarterBase Blueprint Actors (`BP_JumpPad`, `BP_PickupItem`).
    #[allow(dead_code)]
    pub(crate) fn install_third_person_blueprint_actors(&mut self) {
        self.install_bp_jump_pad();
        self.install_bp_pickup_item();
    }

    /// `BP_PreRenderedLevelManager` — Controls 2D pre-rendered mode, initial plate, shadow-catcher & zone events.
    pub(crate) fn install_bp_prerendered_level_manager(&mut self) {
        let mut bp = BlueprintGraph::new("BP_PreRenderedLevelManager");
        add_bp_var(
            &mut bp,
            "EnablePreRenderedMode",
            PinType::Bool,
            json!(true),
            "Pre-Rendered",
            "Attiva i fondali prerenderizzati 2D + Z-depth Vulkan",
        );
        add_bp_var(
            &mut bp,
            "InitialPlatePath",
            PinType::String,
            json!("assets/prerendered/victorian_library/cam01_entry.png"),
            "Pre-Rendered",
            "Percorso della tavola 2D iniziale",
        );
        add_bp_var(
            &mut bp,
            "ShadowCatcherOpacity",
            PinType::Float,
            json!(0.80),
            "Shadows",
            "Opacità delle ombre dinamiche 3D proiettate sul pavimento 2D",
        );

        let ev_begin = bp.add_node(
            "Event BeginPlay",
            [40.0, 60.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let set_mode = bp.add_node(
            "Set Pre-Rendered Mode",
            [260.0, 60.0],
            BlueprintNodeKind::SetPreRenderedMode { enabled: true },
        );
        let set_plate = bp.add_node(
            "Set Pre-Rendered Plate",
            [500.0, 60.0],
            BlueprintNodeKind::SetPreRenderedPlate {
                plate_path: "assets/prerendered/victorian_library/cam01_entry.png".into(),
                depth_mask_path: String::new(),
            },
        );
        let set_shadow = bp.add_node(
            "Set Shadow-Catcher Opacity",
            [740.0, 60.0],
            BlueprintNodeKind::SetShadowCatcherOpacity { opacity: 0.80 },
        );
        bp.connect(ev_begin, "exec_out", set_mode, "exec_in");
        bp.connect(set_mode, "exec_out", set_plate, "exec_in");
        bp.connect(set_plate, "exec_out", set_shadow, "exec_in");

        let ev_zone = bp.add_node(
            "Event On Camera Zone Changed",
            [40.0, 240.0],
            BlueprintNodeKind::EventOnCameraZoneChanged,
        );
        let log_zone = bp.add_node(
            "Print String",
            [320.0, 240.0],
            BlueprintNodeKind::PrintLog {
                message: "Cambio inquadratura fissa!".into(),
            },
        );
        bp.connect(ev_zone, "exec_out", log_zone, "exec_in");

        bp.add_comment(
            "Setup Fondali Pre-Renderizzati & Ombre Dinamiche",
            [20.0, 18.0],
            [920.0, 170.0],
            [46, 98, 165],
        );
        bp.add_comment(
            "Evento Cambio Inquadratura Fissa",
            [20.0, 200.0],
            [520.0, 150.0],
            [132, 62, 168],
        );
        bp.compile();
        self.blueprints.write().insert(bp);

        register_bp_class(
            self,
            "BP_PreRenderedLevelManager",
            "Actor",
            "PR",
            [68, 132, 212],
            "Gestore dei fondali 2D pre-renderizzati (Resident Evil GC), Shadow-Catcher e cambi inquadratura.",
            &["PreRenderedBackgroundComponent", "ShadowCatcherController"],
        );
    }

    /// `BP_PreRenderedCameraZone` — Reusable trigger volume that switches fixed camera angle & 2D plate on player overlap.
    pub(crate) fn install_bp_prerendered_camera_zone(&mut self) {
        let mut bp = BlueprintGraph::new("BP_PreRenderedCameraZone");
        add_bp_var(
            &mut bp,
            "ZoneId",
            PinType::String,
            json!("cam01_entry"),
            "Camera Zone",
            "ID univoco dell'inquadratura fissa",
        );
        add_bp_var(
            &mut bp,
            "PlatePath",
            PinType::String,
            json!("assets/prerendered/victorian_library/cam01_entry.png"),
            "Camera Zone",
            "Immagine 2D prerenderizzata per questa camera",
        );
        add_bp_var(
            &mut bp,
            "CameraFOV",
            PinType::Float,
            json!(44.0),
            "Camera Zone",
            "Campo visivo della telecamera fissa",
        );
        add_bp_var(
            &mut bp,
            "FadeDuration",
            PinType::Float,
            json!(0.0),
            "Camera Zone",
            "Durata dissolvenza in secondi (0 = stacco netto RE)",
        );

        let ev_begin = bp.add_node(
            "Event BeginPlay",
            [40.0, 50.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let add_zone = bp.add_node(
            "Add Fixed Camera Trigger Zone",
            [270.0, 50.0],
            BlueprintNodeKind::AddFixedCameraZone {
                zone_id: "cam_custom_01".into(),
                plate_path: "assets/prerendered/victorian_library/cam01_entry.png".into(),
                fov_deg: 44.0,
            },
        );
        bp.connect(ev_begin, "exec_out", add_zone, "exec_in");

        let ev_ov = bp.add_node(
            "Event OnOverlap (Player)",
            [40.0, 230.0],
            BlueprintNodeKind::EventOnOverlap {
                tag_filter: "Player".into(),
            },
        );
        let cut = bp.add_node(
            "Trigger Fixed Camera Cut",
            [290.0, 230.0],
            BlueprintNodeKind::TriggerCameraCut {
                zone_id: "cam02_fireplace".into(),
                fade_s: 0.0,
            },
        );
        let plate = bp.add_node(
            "Set Pre-Rendered Plate",
            [540.0, 230.0],
            BlueprintNodeKind::SetPreRenderedPlate {
                plate_path: "assets/prerendered/victorian_library/cam02_fireplace.png".into(),
                depth_mask_path: String::new(),
            },
        );
        bp.connect(ev_ov, "exec_out", cut, "exec_in");
        bp.connect(cut, "exec_out", plate, "exec_in");

        bp.add_comment(
            "Registrazione Zona Trigger Camera Fissa",
            [20.0, 12.0],
            [490.0, 165.0],
            [44, 130, 96],
        );
        bp.add_comment(
            "Stacco Camera Fissa su Ingresso Giocatore",
            [20.0, 192.0],
            [740.0, 165.0],
            [168, 92, 38],
        );
        bp.compile();
        self.blueprints.write().insert(bp);

        register_bp_class(
            self,
            "BP_PreRenderedCameraZone",
            "TriggerVolume",
            "CZ",
            [176, 102, 46],
            "Zona Trigger riutilizzabile per cambio inquadratura fissa e fondale 2D prerenderizzato.",
            &["BoxTriggerComponent", "FixedCameraComponent"],
        );
    }

    /// `BP_LockedDoor` — Interactive Survival Horror locked door requiring a key item or flag.
    pub(crate) fn install_bp_locked_door(&mut self) {
        let mut bp = BlueprintGraph::new("BP_LockedDoor");
        add_bp_var(
            &mut bp,
            "DoorEntity",
            PinType::String,
            json!("Locked_Mansion_Door"),
            "Door",
            "Nome entità porta nella scena",
        );
        add_bp_var(
            &mut bp,
            "RequiredKey",
            PinType::String,
            json!("MansionKey"),
            "Door",
            "Chiave richiesta per aprire",
        );
        add_bp_var(
            &mut bp,
            "IsLocked",
            PinType::Bool,
            json!(true),
            "Door",
            "Se true la porta è chiusa a chiave",
        );

        let ev = bp.add_node(
            "Event OnOverlap (Player)",
            [40.0, 90.0],
            BlueprintNodeKind::EventOnOverlap {
                tag_filter: "Player".into(),
            },
        );
        let get_l = bp.add_node(
            "Get IsLocked",
            [40.0, 210.0],
            BlueprintNodeKind::GetVariable {
                name: "IsLocked".into(),
            },
        );
        let br = bp.add_node(
            "Branch (IsLocked?)",
            [280.0, 90.0],
            BlueprintNodeKind::Branch,
        );
        let msg_locked = bp.add_node(
            "Set HUD Text (Locked)",
            [530.0, 40.0],
            BlueprintNodeKind::SetHudText {
                widget_name: "TitleText".into(),
                text: "Porta chiusa a chiave!".into(),
            },
        );
        let rot = bp.add_node(
            "Open Door (Rotate Yaw)",
            [530.0, 160.0],
            BlueprintNodeKind::RotateEntityYaw {
                entity_name: "Locked_Mansion_Door".into(),
                degrees_per_sec: 90.0,
            },
        );
        let sfx = bp.add_node(
            "Play Wood Creak SFX",
            [760.0, 160.0],
            BlueprintNodeKind::PlaySoundSurface {
                surface: "wood".into(),
            },
        );
        bp.connect(ev, "exec_out", br, "exec_in");
        bp.connect(get_l, "value", br, "condition");
        bp.connect(br, "true", msg_locked, "exec_in");
        bp.connect(br, "false", rot, "exec_in");
        bp.connect(rot, "exec_out", sfx, "exec_in");

        bp.add_comment(
            "Logica Porta Chiusa a Chiave (Survival Horror)",
            [20.0, 10.0],
            [940.0, 280.0],
            [148, 86, 42],
        );
        bp.compile();
        self.blueprints.write().insert(bp);

        register_bp_class(
            self,
            "BP_LockedDoor",
            "StaticMeshActor",
            "DR",
            [148, 92, 52],
            "Porta Survival Horror chiusa a chiave con controllo inventario, rotazione e audio.",
            &["StaticMeshComponent (Door)", "BoxTriggerComponent"],
        );
    }

    /// `BP_FlickeringLantern` — Dynamic flickering oil lantern / candle light actor.
    pub(crate) fn install_bp_flickering_lantern(&mut self) {
        let mut bp = BlueprintGraph::new("BP_FlickeringLantern");
        add_bp_var(
            &mut bp,
            "LightName",
            PinType::String,
            json!("PointLight_Lantern"),
            "Lighting",
            "Nome della luce dinamica da animare",
        );
        add_bp_var(
            &mut bp,
            "FlickerSpeed",
            PinType::Float,
            json!(6.5),
            "Lighting",
            "Frequenza tremolio fiamma",
        );
        add_bp_var(
            &mut bp,
            "FlickerAmount",
            PinType::Float,
            json!(0.16),
            "Lighting",
            "Ampiezza tremolio (0..0.5)",
        );

        let ev = bp.add_node(
            "Event BeginPlay",
            [40.0, 80.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let fl = bp.add_node(
            "Set Zone Light Flicker",
            [270.0, 80.0],
            BlueprintNodeKind::SetZoneLightFlicker {
                light_name: "PointLight_Lantern".into(),
                speed: 6.5,
                amount: 0.16,
            },
        );
        bp.connect(ev, "exec_out", fl, "exec_in");
        bp.add_comment(
            "Lanterna a Olio con Luce Dinamica Tremolante",
            [20.0, 36.0],
            [490.0, 155.0],
            [195, 130, 38],
        );
        bp.compile();
        self.blueprints.write().insert(bp);

        register_bp_class(
            self,
            "BP_FlickeringLantern",
            "PointLight",
            "LN",
            [218, 156, 48],
            "Lanterna a olio con luce dinamica tremolante e proiezione ombre morbide.",
            &["PointLightComponent", "FlickerController"],
        );
    }

    /// `BP_SaveTypewriter` — Classic Survival Horror Typewriter Save Station.
    pub(crate) fn install_bp_save_typewriter(&mut self) {
        let mut bp = BlueprintGraph::new("BP_SaveTypewriter");
        add_bp_var(
            &mut bp,
            "SaveSlot",
            PinType::String,
            json!("mansion_slot1"),
            "Save",
            "Nome slot di salvataggio",
        );
        let ev = bp.add_node(
            "Event OnOverlap (Player)",
            [40.0, 80.0],
            BlueprintNodeKind::EventOnOverlap {
                tag_filter: "Player".into(),
            },
        );
        let save = bp.add_node(
            "Save Game Slot",
            [290.0, 80.0],
            BlueprintNodeKind::SaveGameSlot {
                slot_name: "mansion_slot1".into(),
            },
        );
        let sfx = bp.add_node(
            "Play Key Click SFX",
            [520.0, 80.0],
            BlueprintNodeKind::PlaySoundSurface {
                surface: "metal".into(),
            },
        );
        let hud = bp.add_node(
            "Set HUD Text",
            [750.0, 80.0],
            BlueprintNodeKind::SetHudText {
                widget_name: "TitleText".into(),
                text: "Partita salvata con Ink Ribbon!".into(),
            },
        );
        bp.connect(ev, "exec_out", save, "exec_in");
        bp.connect(save, "exec_out", sfx, "exec_in");
        bp.connect(sfx, "exec_out", hud, "exec_in");
        bp.add_comment(
            "Macchina da Scrivere — Salvataggio Classico RE",
            [20.0, 36.0],
            [930.0, 150.0],
            [58, 128, 178],
        );
        bp.compile();
        self.blueprints.write().insert(bp);

        register_bp_class(
            self,
            "BP_SaveTypewriter",
            "StaticMeshActor",
            "SV",
            [62, 134, 186],
            "Macchina da scrivere classica per salvataggio su slot in stile Resident Evil.",
            &["StaticMeshComponent (Typewriter)", "InteractionTrigger"],
        );
    }

    /// `BP_PickupItem` — Universal spinning collectible pickup (Herb, Ammo, Key, Coin).
    pub(crate) fn install_bp_pickup_item(&mut self) {
        let mut bp = BlueprintGraph::new("BP_PickupItem");
        add_bp_var(
            &mut bp,
            "ItemName",
            PinType::String,
            json!("GreenHerb"),
            "Pickup",
            "Nome dell'oggetto raccolto",
        );
        add_bp_var(
            &mut bp,
            "SpinSpeed",
            PinType::Float,
            json!(65.0),
            "Pickup",
            "Velocità rotazione (deg/s)",
        );

        let tick = bp.add_node("Event Tick", [40.0, 60.0], BlueprintNodeKind::EventTick);
        let rot = bp.add_node(
            "Rotate Pickup Yaw",
            [260.0, 60.0],
            BlueprintNodeKind::RotateEntityYaw {
                entity_name: "BP_PickupItem".into(),
                degrees_per_sec: 65.0,
            },
        );
        bp.connect(tick, "exec_out", rot, "exec_in");

        let ov = bp.add_node(
            "Event OnOverlap (Player)",
            [40.0, 210.0],
            BlueprintNodeKind::EventOnOverlap {
                tag_filter: "Player".into(),
            },
        );
        let once = bp.add_node("DoOnce", [280.0, 210.0], BlueprintNodeKind::DoOnce);
        let quest = bp.add_node(
            "Notify Quest / Inventory",
            [490.0, 210.0],
            BlueprintNodeKind::NotifyQuestEvent {
                event_key: "pickup_collected".into(),
                amount: 1,
            },
        );
        let hide = bp.add_node(
            "Hide Collected Actor",
            [730.0, 210.0],
            BlueprintNodeKind::SetEntityActive {
                entity_name: "BP_PickupItem".into(),
                active: false,
            },
        );
        bp.connect(ov, "exec_out", once, "exec_in");
        bp.connect(once, "exec_out", quest, "exec_in");
        bp.connect(quest, "exec_out", hide, "exec_in");

        bp.add_comment(
            "Oggetto Raccoglibile Riutilizzabile",
            [20.0, 20.0],
            [920.0, 300.0],
            [42, 152, 92],
        );
        bp.compile();
        self.blueprints.write().insert(bp);

        register_bp_class(
            self,
            "BP_PickupItem",
            "StaticMeshActor",
            "PK",
            [52, 168, 98],
            "Oggetto raccoglibile rotante riutilizzabile (Erba, Munizioni, Chiave, Oggetto Quest).",
            &["StaticMeshComponent (Item)", "SphereTriggerComponent"],
        );
    }

    /// `BP_TargetPillar` — Destructible First-Person target pillar with Voronoi fracture & score hook.
    pub(crate) fn install_bp_target_pillar(&mut self) {
        let mut bp = BlueprintGraph::new("BP_TargetPillar");
        add_bp_var(
            &mut bp,
            "MaxHealth",
            PinType::Float,
            json!(50.0),
            "Combat",
            "Punti vita del bersaglio",
        );
        add_bp_var(
            &mut bp,
            "FractureEnergy",
            PinType::Float,
            json!(250.0),
            "Destruction",
            "Energia di frattura Voronoi (Joule)",
        );

        let ev = bp.add_node(
            "On Hit Hook",
            [40.0, 80.0],
            BlueprintNodeKind::EventOnHook {
                hook_name: "combat.hit".into(),
            },
        );
        let frac = bp.add_node(
            "Trigger Voronoi Fracture",
            [280.0, 80.0],
            BlueprintNodeKind::TriggerFracture {
                entity_name: "BP_TargetPillar".into(),
                energy_j: 250.0,
            },
        );
        let quest = bp.add_node(
            "Notify Score Objective",
            [530.0, 80.0],
            BlueprintNodeKind::NotifyQuestEvent {
                event_key: "target_destroyed".into(),
                amount: 1,
            },
        );
        bp.connect(ev, "exec_out", frac, "exec_in");
        bp.connect(frac, "exec_out", quest, "exec_in");

        bp.add_comment(
            "Bersaglio Distruttibile FPS",
            [20.0, 36.0],
            [720.0, 155.0],
            [192, 62, 62],
        );
        bp.compile();
        self.blueprints.write().insert(bp);

        register_bp_class(
            self,
            "BP_TargetPillar",
            "StaticMeshActor",
            "TG",
            [196, 68, 68],
            "Bersaglio FPS distruttibile con frattura Voronoi e notifica punteggio.",
            &["StaticMeshComponent (Pillar)", "DestructibleComponent"],
        );
    }

    /// `BP_JumpPad` — Physics impulse launch pad for ThirdPerson & StarterBase levels.
    pub(crate) fn install_bp_jump_pad(&mut self) {
        let mut bp = BlueprintGraph::new("BP_JumpPad");
        add_bp_var(
            &mut bp,
            "LaunchPower",
            PinType::Float,
            json!(12.0),
            "Physics",
            "Forza impulso verticale",
        );

        let ev = bp.add_node(
            "Event OnOverlap (Player)",
            [40.0, 80.0],
            BlueprintNodeKind::EventOnOverlap {
                tag_filter: "Player".into(),
            },
        );
        let imp = bp.add_node(
            "Add Physics Impulse",
            [290.0, 80.0],
            BlueprintNodeKind::AddPhysicsImpulse {
                entity_name: "Remy_Player".into(),
                impulse: [0.0, 12.0, 0.0],
            },
        );
        let shake = bp.add_node(
            "Camera Shake",
            [530.0, 80.0],
            BlueprintNodeKind::CameraShake { intensity: 0.25 },
        );
        bp.connect(ev, "exec_out", imp, "exec_in");
        bp.connect(imp, "exec_out", shake, "exec_in");

        bp.add_comment(
            "Pedana di Salto Fisica (ThirdPerson / Starter)",
            [20.0, 36.0],
            [720.0, 155.0],
            [42, 138, 196],
        );
        bp.compile();
        self.blueprints.write().insert(bp);

        register_bp_class(
            self,
            "BP_JumpPad",
            "StaticMeshActor",
            "JP",
            [48, 146, 206],
            "Pedana di salto fisica riutilizzabile con impulso verticale e camera shake.",
            &["StaticMeshComponent (Pad)", "BoxTriggerComponent"],
        );
    }
}
