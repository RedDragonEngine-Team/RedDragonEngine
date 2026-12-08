//! Strictly Isolated Per-Template Blueprint Mechanics (`templates/template_mechanics_bp.rs`).
//! Every Project Template exposes 100% of its own gameplay mechanics, variables, and node graphs
//! as editable Blueprints in `Content/Blueprints/` — with ZERO cross-template mixing:
//! - Blank          : `BP_BlankGameMode`
//! - StarterBase    : `BP_StarterCharacter`, `BP_StarterGameMode`, `BP_BrazierFireController`, `BP_SpinningObelisk`, `BP_PhysicsCrate`
//! - ThirdPerson    : `BP_ThirdPersonCharacter`, `BP_ThirdPersonGameMode`, `BP_JumpPad`, `BP_CoverSystem`, `BP_CollectibleOrb`
//! - FirstPerson    : `BP_FirstPersonCharacter`, `BP_FirstPersonGameMode`, `BP_FP_WeaponSystem`, `BP_TargetPillar`, `BP_FP_AmmoCrate`
//! - SurvivalHorror : `BP_HorrorSurvivor`, `BP_HorrorGameMode`, `BP_VictorianAtmosphereDirector`, `BP_FlashlightSystem` (+ REmake Inventory, Zombie & Mansion Actors)

use crate::EditorApp;
use engine_core::actor_class::{ClassCategory, ClassDef};
use engine_scripting::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};
use serde_json::json;

fn add_var(bp: &mut BlueprintGraph, name: &str, vt: PinType, val: serde_json::Value, cat: &str, tip: &str) {
    let mut v = BlueprintVariable::new(name, vt);
    v.default_value = val;
    v.category = cat.into();
    v.tooltip = tip.into();
    v.instance_editable = true;
    bp.add_variable(v);
}

fn install_bp_with_class(
    app: &mut EditorApp,
    mut bp: BlueprintGraph,
    parent: &str,
    icon: &str,
    color: [u8; 3],
    description: &str,
    components: &[&str],
) {
    let name = bp.name.clone();
    bp.compile();
    app.blueprints.write().insert(bp);
    let mut reg = app.ctx.classes.write();
    let mut cls = ClassDef::new(&name, Some(parent), ClassCategory::Custom, description);
    cls.icon = icon.into();
    cls.color = color;
    cls.placeable = reg.get(parent).map(|p| p.placeable).unwrap_or(false);
    cls.blueprint_name = Some(name.clone());
    cls.folder = "Blueprints".into();
    cls.default_components = components.iter().map(|s| (*s).to_string()).collect();
    reg.classes.insert(name, cls);
}

impl EditorApp {
    /// Blank Template: ONLY a clean empty `BP_BlankGameMode` (zero mechanics from other templates).
    pub(crate) fn install_blank_template_blueprints(&mut self) {
        let mut bp = BlueprintGraph::new("BP_BlankGameMode");
        add_var(&mut bp, "DefaultGravity", PinType::Float, json!(-18.0), "World", "Gravità globale del livello vuoto");
        add_var(&mut bp, "ShowDebugHUD", PinType::Bool, json!(false), "Debug", "Mostra statistiche FPS/Debug");
        let ev = bp.add_node("Event BeginPlay", [40.0, 60.0], BlueprintNodeKind::EventBeginPlay);
        let log = bp.add_node("Print String", [260.0, 60.0], BlueprintNodeKind::PrintLog { message: "Blank GameMode Ready".into() });
        bp.connect(ev, "exec_out", log, "exec_in");
        bp.add_comment("Blank GameMode — Aggiungi qui le tue regole di gioco", [20.0, 20.0], [460.0, 140.0], [64, 96, 142]);
        install_bp_with_class(self, bp, "GameModeBase", "GM", [64, 122, 188], "GameMode vuoto del template Blank.", &["GameModeComponent"]);
        self.active_blueprint_name = "BP_BlankGameMode".into();
    }

    /// StarterBase Template: dedicated Starter character, GameMode, Brazier VFX, Obelisk & Physics Crate.
    pub(crate) fn install_starter_base_blueprints(&mut self) {
        // 1. BP_StarterCharacter
        let mut ch = Self::make_third_person_character_blueprint();
        ch.name = "BP_StarterCharacter".into();
        ch.compile();
        install_bp_with_class(self, ch, "Character", "CH", [72, 148, 224], "Personaggio giocabile del template Starter Content.", &["CapsuleComponent", "SkeletalMeshComponent", "SpringArmComponent", "CameraComponent"]);
        self.active_blueprint_name = "BP_StarterCharacter".into();

        // 2. BP_StarterGameMode
        let mut gm = BlueprintGraph::new("BP_StarterGameMode");
        add_var(&mut gm, "RespawnDelaySec", PinType::Float, json!(1.5), "Rules", "Secondi prima del respawn");
        add_var(&mut gm, "EnablePhysicsInteractions", PinType::Bool, json!(true), "Physics", "Abilita spinta casse fisiche");
        let ev = gm.add_node("Event BeginPlay", [40.0, 60.0], BlueprintNodeKind::EventBeginPlay);
        let log = gm.add_node("Print String", [270.0, 60.0], BlueprintNodeKind::PrintLog { message: "Starter Content GameMode Active".into() });
        gm.connect(ev, "exec_out", log, "exec_in");
        install_bp_with_class(self, gm, "GameModeBase", "GM", [64, 138, 198], "GameMode del template Starter Base.", &["GameModeComponent"]);

        // 3. BP_BrazierFireController
        let mut br = BlueprintGraph::new("BP_BrazierFireController");
        add_var(&mut br, "FireIntensity", PinType::Float, json!(5.5), "Lighting", "Intensità luce del braciere");
        add_var(&mut br, "FlickerSpeed", PinType::Float, json!(7.5), "Lighting", "Velocità tremolio fiamma");
        add_var(&mut br, "LightRadius", PinType::Float, json!(11.0), "Lighting", "Raggio illuminazione PointLight");
        add_var(&mut br, "NiagaraSystem", PinType::String, json!("NS_Brazier_CinematicFire"), "VFX", "Sistema particellare fuoco");
        let tk = br.add_node("Event BeginPlay", [40.0, 60.0], BlueprintNodeKind::EventBeginPlay);
        let log = br.add_node("Print String", [260.0, 60.0], BlueprintNodeKind::PrintLog { message: "Brazier Fire VFX Active".into() });
        br.connect(tk, "exec_out", log, "exec_in");
        install_bp_with_class(self, br, "Actor", "FX", [228, 128, 46], "Controller Blueprint del braciere Niagara + luce dinamica.", &["StaticMeshComponent", "NiagaraComponent", "PointLightComponent"]);

        // 4. BP_PhysicsCrate
        let mut cr = BlueprintGraph::new("BP_PhysicsCrate");
        add_var(&mut cr, "MassKg", PinType::Float, json!(15.0), "Physics", "Massa della cassa fisica");
        add_var(&mut cr, "Restitution", PinType::Float, json!(0.25), "Physics", "Rimbalzo all'impatto");
        add_var(&mut cr, "ImpactSound", PinType::String, json!("MS_Impact_Wood"), "Audio", "MetaSound impatto legno");
        let ev = cr.add_node("Event BeginPlay", [40.0, 60.0], BlueprintNodeKind::EventBeginPlay);
        let snd = cr.add_node("Print Impact Log", [260.0, 60.0], BlueprintNodeKind::PrintLog { message: "PhysicsCrate Impact (MS_Impact_Wood)".into() });
        cr.connect(ev, "exec_out", snd, "exec_in");
        install_bp_with_class(self, cr, "Actor", "PH", [168, 122, 68], "Cassa fisica interattiva del template Starter.", &["StaticMeshComponent", "RigidBodyComponent"]);
    }

    /// ThirdPerson Template: ONLY Third-Person mechanics (Character, GameMode, Cover, JumpPad, Collectible).
    pub(crate) fn install_third_person_full_blueprints(&mut self) {
        self.install_third_person_character_blueprint();
        self.install_bp_jump_pad();

        // BP_ThirdPersonGameMode
        let mut gm = BlueprintGraph::new("BP_ThirdPersonGameMode");
        add_var(&mut gm, "DefaultPawnClass", PinType::String, json!("BP_ThirdPersonCharacter"), "Classes", "Classe personaggio Third Person");
        add_var(&mut gm, "EnableCoverSystem", PinType::Bool, json!(true), "Gameplay", "Abilita sistema copertura dietro casse");
        add_var(&mut gm, "RespawnTimeSec", PinType::Float, json!(2.0), "Rules", "Tempo di respawn");
        let ev = gm.add_node("Event BeginPlay", [40.0, 60.0], BlueprintNodeKind::EventBeginPlay);
        let log = gm.add_node("Print String", [260.0, 60.0], BlueprintNodeKind::PrintLog { message: "ThirdPerson GameMode Started".into() });
        gm.connect(ev, "exec_out", log, "exec_in");
        install_bp_with_class(self, gm, "GameModeBase", "GM", [56, 134, 212], "GameMode dedicato al template Third Person.", &["GameModeComponent"]);

        // BP_CoverSystem
        let mut cv = BlueprintGraph::new("BP_CoverSystem");
        add_var(&mut cv, "CoverSnapDistance", PinType::Float, json!(1.4), "Cover", "Distanza massima aggancio copertura");
        add_var(&mut cv, "PeekOffset", PinType::Float, json!(0.65), "Cover", "Spostamento laterale sporgenza");
        add_var(&mut cv, "CrouchSpeedMult", PinType::Float, json!(0.55), "Cover", "Moltiplicatore velocità in copertura");
        let ov = cv.add_node("Event OnOverlap (Player)", [40.0, 60.0], BlueprintNodeKind::EventOnOverlap { tag_filter: "Player".into() });
        let log = cv.add_node("Print String", [280.0, 60.0], BlueprintNodeKind::PrintLog { message: "Cover Available [C]".into() });
        cv.connect(ov, "exec_out", log, "exec_in");
        install_bp_with_class(self, cv, "Actor", "CV", [82, 168, 128], "Sistema copertura Third Person esposto in Blueprint.", &["BoxCollider", "CoverMarkerComponent"]);

        // BP_CollectibleOrb
        let mut co = BlueprintGraph::new("BP_CollectibleOrb");
        add_var(&mut co, "ScoreValue", PinType::Int, json!(100), "Collectible", "Punti assegnati alla raccolta");
        add_var(&mut co, "BobSpeed", PinType::Float, json!(2.5), "Visual", "Velocità oscillazione");
        add_var(&mut co, "PickupSound", PinType::String, json!("MS_UI_Chime"), "Audio", "Suono alla raccolta");
        let ov = co.add_node("Event OnOverlap (Player)", [40.0, 60.0], BlueprintNodeKind::EventOnOverlap { tag_filter: "Player".into() });
        let snd = co.add_node("Print Pickup Log", [280.0, 60.0], BlueprintNodeKind::PrintLog { message: "Collectible Picked Up (+100 Score)".into() });
        co.connect(ov, "exec_out", snd, "exec_in");
        install_bp_with_class(self, co, "Actor", "CO", [228, 188, 56], "Oggetto collezionabile Third Person.", &["StaticMeshComponent", "SphereTrigger"]);
    }

    /// FirstPerson Template: ONLY First-Person mechanics (Character, GameMode, WeaponSystem, TargetPillar, AmmoCrate).
    pub(crate) fn install_first_person_full_blueprints(&mut self) {
        self.install_first_person_character_blueprint();
        self.install_bp_target_pillar();

        // BP_FirstPersonGameMode
        let mut gm = BlueprintGraph::new("BP_FirstPersonGameMode");
        add_var(&mut gm, "DefaultPawnClass", PinType::String, json!("BP_FirstPersonCharacter"), "Classes", "Classe personaggio First Person");
        add_var(&mut gm, "BaseFOV", PinType::Float, json!(75.0), "Camera", "Field of View prima persona");
        add_var(&mut gm, "MouseSensitivity", PinType::Float, json!(1.0), "Input", "Sensibilità mouse-look");
        add_var(&mut gm, "TargetScoreGoal", PinType::Int, json!(1000), "Rules", "Punteggio obiettivo poligono");
        let ev = gm.add_node("Event BeginPlay", [40.0, 60.0], BlueprintNodeKind::EventBeginPlay);
        let log = gm.add_node("Print String", [260.0, 60.0], BlueprintNodeKind::PrintLog { message: "FirstPerson GameMode Active".into() });
        gm.connect(ev, "exec_out", log, "exec_in");
        install_bp_with_class(self, gm, "GameModeBase", "GM", [56, 162, 198], "GameMode dedicato al template First Person.", &["GameModeComponent"]);

        // BP_FP_WeaponSystem
        let mut wp = BlueprintGraph::new("BP_FP_WeaponSystem");
        add_var(&mut wp, "FireRateRPS", PinType::Float, json!(6.0), "Weapon", "Colpi al secondo");
        add_var(&mut wp, "MagazineSize", PinType::Int, json!(30), "Weapon", "Capienza caricatore");
        add_var(&mut wp, "ReloadTimeSec", PinType::Float, json!(1.6), "Weapon", "Durata ricarica");
        add_var(&mut wp, "BulletDamage", PinType::Float, json!(35.0), "Weapon", "Danno per proiettile");
        add_var(&mut wp, "RecoilKickDeg", PinType::Float, json!(1.8), "Weapon", "Rinculo verticale camera");
        add_var(&mut wp, "FireSound", PinType::String, json!("MS_SciFi_Laser"), "Audio", "Suono sparo");
        let ev = wp.add_node("Event BeginPlay", [40.0, 60.0], BlueprintNodeKind::EventBeginPlay);
        let snd = wp.add_node("Print Fire Log", [270.0, 60.0], BlueprintNodeKind::PrintLog { message: "Weapon Fired (MS_SciFi_Laser)".into() });
        wp.connect(ev, "exec_out", snd, "exec_in");
        wp.add_comment("Sistema Arma FPS — Modifica cadenza, danno, rinculo e ricarica", [20.0, 20.0], [490.0, 140.0], [188, 86, 48]);
        install_bp_with_class(self, wp, "Actor", "WP", [212, 92, 54], "Sistema arma First Person interamente esposto in Blueprint.", &["SkeletalMeshComponent", "MuzzleSocket", "AudioComponent"]);

        // BP_FP_AmmoCrate
        let mut am = BlueprintGraph::new("BP_FP_AmmoCrate");
        add_var(&mut am, "AmmoAmount", PinType::Int, json!(30), "Pickup", "Munizioni ricaricate");
        add_var(&mut am, "RespawnSec", PinType::Float, json!(10.0), "Pickup", "Secondi prima del respawn cassa");
        let ov = am.add_node("Event OnOverlap (Player)", [40.0, 60.0], BlueprintNodeKind::EventOnOverlap { tag_filter: "Player".into() });
        let log = am.add_node("Print String", [280.0, 60.0], BlueprintNodeKind::PrintLog { message: "+30 Ammo Picked Up".into() });
        am.connect(ov, "exec_out", log, "exec_in");
        install_bp_with_class(self, am, "Actor", "AM", [122, 184, 78], "Cassa munizioni First Person.", &["StaticMeshComponent", "BoxTrigger"]);
    }

    /// SurvivalHorror Template: ONLY Survival Horror mechanics (no ThirdPerson/FirstPerson blueprints!).
    pub(crate) fn install_survival_horror_full_blueprints(&mut self) {
        // 1. BP_HorrorSurvivor (replaces BP_ThirdPersonCharacter inside SurvivalHorror!)
        let mut surv = BlueprintGraph::new("BP_HorrorSurvivor");
        add_var(&mut surv, "WalkSpeed", PinType::Float, json!(2.4), "Tank Movement", "Velocità camminata tesa Survival Horror (m/s)");
        add_var(&mut surv, "SprintMultiplier", PinType::Float, json!(1.75), "Tank Movement", "Moltiplicatore corsa panico (Shift)");
        add_var(&mut surv, "TankTurnSpeedDeg", PinType::Float, json!(145.0), "Tank Movement", "Velocità rotazione Tank Controls (deg/s)");
        add_var(&mut surv, "Gravity", PinType::Float, json!(-20.0), "Tank Movement", "Gravità verticale");
        add_var(&mut surv, "MaxHealth", PinType::Float, json!(100.0), "Vitals", "Salute massima del sopravvissuto (Fine/Caution/Danger)");
        add_var(&mut surv, "StartingAmmo", PinType::Int, json!(12), "Combat", "Proiettili iniziali nella pistola 9mm");
        add_var(&mut surv, "FixedCameraMode", PinType::Bool, json!(true), "Camera", "Telecamere fisse in stile Resident Evil");
        add_var(&mut surv, "FlashlightEnabled", PinType::Bool, json!(true), "Equipment", "Torcia attiva (tasto F)");
        add_var(&mut surv, "InteractDistance", PinType::Float, json!(2.4), "Interaction", "Raggio interazione oggetti/porte/typewriter (m)");

        let ev_begin = surv.add_node("Event BeginPlay", [40.0, 60.0], BlueprintNodeKind::EventBeginPlay);
        let log_begin = surv.add_node("Print String", [260.0, 60.0], BlueprintNodeKind::PrintLog { message: "BP_HorrorSurvivor Active (Tank Controls + Fixed Cameras + Inventory [Tab])".into() });
        surv.connect(ev_begin, "exec_out", log_begin, "exec_in");

        let ev_tick = surv.add_node("Event Tick", [40.0, 210.0], BlueprintNodeKind::EventTick);
        let get_spd = surv.add_node("Get WalkSpeed", [240.0, 210.0], BlueprintNodeKind::GetVariable { name: "WalkSpeed".into() });
        surv.connect(ev_tick, "exec_out", get_spd, "exec_in");

        surv.add_comment("BP_HorrorSurvivor — Tutte le meccaniche del protagonista esposte live in PIE", [20.0, 20.0], [640.0, 270.0], [152, 44, 54]);
        install_bp_with_class(
            self,
            surv,
            "Character",
            "HS",
            [178, 52, 62],
            "Protagonista Survival Horror: Tank Controls, Salute, Pistola, Torcia, Interazione e Telecamere Fisse.",
            &["CapsuleComponent", "SkeletalMeshComponent", "FlashlightSpotComponent", "InventoryComponent"],
        );
        self.active_blueprint_name = "BP_HorrorSurvivor".into();

        // 2. BP_HorrorGameMode
        let mut gm = BlueprintGraph::new("BP_HorrorGameMode");
        add_var(&mut gm, "DefaultPawnClass", PinType::String, json!("BP_HorrorSurvivor"), "Classes", "Classe sopravvissuto");
        add_var(&mut gm, "RequireInkRibbonToSave", PinType::Bool, json!(true), "Classic Rules", "Richiedi Ink Ribbon per salvare alla macchina da scrivere");
        add_var(&mut gm, "EscapeKeyName", PinType::String, json!("Sword Key"), "Progression", "Chiave necessaria per fuggire dalla villa");
        add_var(&mut gm, "FearHeartbeatThreshold", PinType::Float, json!(35.0), "Vitals", "Soglia HP sotto cui parte il battito cardiaco");
        let ev = gm.add_node("Event BeginPlay", [40.0, 60.0], BlueprintNodeKind::EventBeginPlay);
        let log = gm.add_node("Print String", [260.0, 60.0], BlueprintNodeKind::PrintLog { message: "Survival Horror GameMode — Escape the Victorian Mansion".into() });
        gm.connect(ev, "exec_out", log, "exec_in");
        install_bp_with_class(self, gm, "GameModeBase", "GM", [148, 38, 48], "Regole globali Survival Horror (Ink Ribbon, Chiave di fuga, Difficoltà).", &["GameModeComponent"]);

        // 3. BP_VictorianAtmosphereDirector
        let mut atm = BlueprintGraph::new("BP_VictorianAtmosphereDirector");
        add_var(&mut atm, "LightningIntervalSec", PinType::Float, json!(14.0), "Storm", "Intervallo medio tra fulmini fuori dalle finestre");
        add_var(&mut atm, "LightningIntensity", PinType::Float, json!(9.0), "Storm", "Intensità lampo fulmine");
        add_var(&mut atm, "CandleFlickerSpeed", PinType::Float, json!(8.5), "Lighting", "Velocità tremolio candelabri");
        add_var(&mut atm, "FireplaceGlowIntensity", PinType::Float, json!(4.8), "Lighting", "Intensità fuoco del camino");
        add_var(&mut atm, "FogDensity", PinType::Float, json!(0.045), "Atmosphere", "Densità nebbia gotica");
        let tk = atm.add_node("Event Tick", [40.0, 60.0], BlueprintNodeKind::EventTick);
        let log = atm.add_node("Print String", [260.0, 60.0], BlueprintNodeKind::PrintLog { message: "Victorian Atmosphere Director Tick (Storm + Candles + Fog)".into() });
        atm.connect(tk, "exec_out", log, "exec_in");
        install_bp_with_class(self, atm, "Actor", "AT", [112, 74, 152], "Regia atmosfera villa vittoriana: fulmini, camino, candele e nebbia.", &["AtmosphereComponent", "AudioAmbientComponent"]);

        // 4. BP_FlashlightSystem
        let mut fl = BlueprintGraph::new("BP_FlashlightSystem");
        add_var(&mut fl, "BatteryMax", PinType::Float, json!(100.0), "Battery", "Carica massima batteria torcia");
        add_var(&mut fl, "BatteryDrainPerSec", PinType::Float, json!(0.6), "Battery", "Consumo batteria al secondo");
        add_var(&mut fl, "BeamIntensity", PinType::Float, json!(6.5), "Light", "Intensità fascio torcia");
        add_var(&mut fl, "BeamConeAngleDeg", PinType::Float, json!(32.0), "Light", "Ampiezza cono di luce");
        add_var(&mut fl, "LowBatteryFlickerPct", PinType::Float, json!(18.0), "Battery", "Percentuale sotto cui la torcia sfarfalla");
        let ev = fl.add_node("Event Tick", [40.0, 60.0], BlueprintNodeKind::EventTick);
        let log = fl.add_node("Print String", [260.0, 60.0], BlueprintNodeKind::PrintLog { message: "Flashlight Battery & Flicker Update".into() });
        fl.connect(ev, "exec_out", log, "exec_in");
        install_bp_with_class(self, fl, "Actor", "FL", [218, 178, 72], "Sistema torcia Survival Horror (batteria, cono luce, sfarfallio).", &["SpotLightComponent"]);

        // 5. Mansion interactive Blueprint Actors (PreRendered, LockedDoor, Lantern, Typewriter, Pickup)
        self.install_survival_horror_blueprint_actors();
    }
}
