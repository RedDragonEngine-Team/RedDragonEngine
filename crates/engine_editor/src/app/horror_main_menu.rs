//! Evocative Resident Evil–Style Main Menu, Cinematic Loading Screen,
//! 8-Slot Typewriter Save/Load System, and 3-Tab Options Panel (`horror_main_menu.rs`).
//! Reusable across the Survival Horror template and any Survival Horror project.

use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use engine_ui::{Anchor, UiColor, UiRect, UiTree, Widget, WidgetKind};
use plugin_survival_horror::{
    HealthStatus, HorrorGameOptions, HorrorQualityPreset, HorrorSaveBank, HorrorSaveSlot,
    WindowDisplayMode, MAX_SAVE_SLOTS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorrorMenuScreen {
    Hidden,
    Title,
    LoadGame,
    SaveGame,
    Options,
    Loading,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorrorOptionsTab {
    Audio,
    Video,
    Controls,
}

#[derive(Debug, Clone)]
pub enum PendingLoadTarget {
    NewGame { target_map: String },
    LoadSaveSlot(HorrorSaveSlot),
}

/// Action returned by `draw_horror_main_menu` to `EditorApp` for execution.
#[derive(Debug, Clone)]
pub enum HorrorMenuAction {
    None,
    /// Loading screen finished: teleport/open target map for a fresh New Game.
    ExecuteNewGame {
        target_map: String,
    },
    /// Loading screen finished: load exact map, transform, HP, ammo & inventory from slot.
    ExecuteLoadSlot(HorrorSaveSlot),
    /// User chose a slot in Save Mode (Typewriter / `[F5]`): write current state to `slot_index`.
    SaveToSlot(usize),
    /// User deleted a save slot from the bank.
    DeleteSlot(usize),
    /// User opened the video settings and should see the project's current values.
    OpenOptions,
    /// User applied options: apply live to renderer/audio/controls and persist `game_options.json`.
    ApplyOptions,
    /// User closed Save/Pause overlay to return directly to active gameplay.
    ResumeGameplay,
    /// User clicked `ESCI` from the Main Menu (exit PIE back to Editor).
    ExitToEditor,
}

pub struct HorrorMainMenuState {
    pub screen: HorrorMenuScreen,
    pub selected_idx: usize,
    pub options_tab: HorrorOptionsTab,
    pub save_bank: HorrorSaveBank,
    pub options: HorrorGameOptions,
    pub loading_progress: f32,
    pub loading_title: String,
    pub loading_quote: String,
    pub pending_target: Option<PendingLoadTarget>,
    pub return_to_gameplay_on_back: bool,
    pub session_playtime_secs: f32,
    pub anim_time: f32,
    pub status_banner: Option<(String, f32)>,
}

impl Default for HorrorMainMenuState {
    fn default() -> Self {
        Self {
            screen: HorrorMenuScreen::Hidden,
            selected_idx: 0,
            options_tab: HorrorOptionsTab::Audio,
            save_bank: HorrorSaveBank::default(),
            options: HorrorGameOptions::default(),
            loading_progress: 0.0,
            loading_title: String::new(),
            loading_quote: String::new(),
            pending_target: None,
            return_to_gameplay_on_back: false,
            session_playtime_secs: 0.0,
            anim_time: 0.0,
            status_banner: None,
        }
    }
}

impl HorrorMainMenuState {
    pub fn is_open(&self) -> bool {
        self.screen != HorrorMenuScreen::Hidden
    }

    pub fn open_title(&mut self) {
        self.screen = HorrorMenuScreen::Title;
        self.selected_idx = 0;
        self.return_to_gameplay_on_back = false;
        self.pending_target = None;
        self.loading_progress = 0.0;
    }

    pub fn open_typewriter_save(&mut self) {
        self.screen = HorrorMenuScreen::SaveGame;
        self.return_to_gameplay_on_back = true;
    }

    pub fn open_load_from_gameover(&mut self) {
        self.screen = HorrorMenuScreen::LoadGame;
        self.return_to_gameplay_on_back = false;
    }

    pub fn close(&mut self) {
        self.screen = HorrorMenuScreen::Hidden;
        self.pending_target = None;
        self.loading_progress = 0.0;
    }

    pub fn set_banner(&mut self, msg: impl Into<String>) {
        self.status_banner = Some((msg.into(), 3.0));
    }

    pub fn begin_loading_new_game(&mut self, target_map: String) {
        self.loading_title = if target_map.is_empty() {
            "VILLA VITTORIANA".into()
        } else {
            target_map.replace('_', " ").to_uppercase()
        };
        self.loading_quote =
            "«La porta si chiude alle tue spalle. Ogni proiettile conta...»".into();
        self.loading_progress = 0.0;
        self.pending_target = Some(PendingLoadTarget::NewGame { target_map });
        self.screen = HorrorMenuScreen::Loading;
    }

    pub fn begin_loading_slot(&mut self, slot: HorrorSaveSlot) {
        self.loading_title = slot.location_title.to_uppercase();
        self.loading_quote = format!(
            "«Ripristino memoria — File {:02} · Salvataggio #{:02} · {}»",
            slot.slot_index + 1,
            slot.save_count,
            slot.formatted_playtime()
        );
        self.loading_progress = 0.0;
        self.pending_target = Some(PendingLoadTarget::LoadSaveSlot(slot));
        self.screen = HorrorMenuScreen::Loading;
    }
}

/// Builds the complete Resident Evil Zero–style editable `WBP_MainMenu` Widget Blueprint tree
/// for `Content/SurvivalHorror/UI/` so EVERY visual element (backdrop, organic horror cluster,
/// distressed title, slashed emblem, subtitle, menu items & footer) is exposed and WYSIWYG-editable!
pub fn build_horror_main_menu_widget_blueprint(project_title: &str) -> UiTree {
    let mut tree = UiTree::new();
    let title_str = if project_title.trim().is_empty() {
        "HORROR GAME".to_string()
    } else {
        project_title.replace('_', " ").to_lowercase()
    };

    let mut bg = Widget::new(
        "RE0_RootBackdrop",
        WidgetKind::Panel { title: None },
        UiRect {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 720.0,
        },
    )
    .with_anchor(Anchor::Center)
    .with_z(70);
    bg.style.background = UiColor::rgba(0.0, 0.0, 0.0, 1.0);
    bg.style.border_color = UiColor::rgba(0.08, 0.06, 0.06, 0.8);
    bg.style.border_width = 1.0;
    let bg_id = tree.add_root(bg);

    let mut organic = Widget::new(
        "RE0_OrganicBackdrop",
        WidgetKind::Panel { title: None },
        UiRect {
            x: 160.0,
            y: 12.0,
            width: 960.0,
            height: 540.0,
        },
    )
    .with_anchor(Anchor::TopLeft)
    .with_z(71);
    organic.style.background = UiColor::rgba(0.06, 0.05, 0.04, 0.95);
    organic.style.border_width = 0.0;
    tree.add_child(bg_id, organic);

    let title = Widget::new(
        "RE0_TitleText",
        WidgetKind::Text {
            content: title_str.clone(),
            font_size: 56.0,
            color: UiColor::rgba(0.94, 0.93, 0.90, 1.0),
        },
        UiRect {
            x: 260.0,
            y: 278.0,
            width: 640.0,
            height: 74.0,
        },
    )
    .with_anchor(Anchor::TopLeft)
    .with_z(73);
    tree.add_child(bg_id, title);

    let mut emblem = Widget::new(
        "RE0_SlashedEmblem",
        WidgetKind::Panel { title: None },
        UiRect {
            x: 860.0,
            y: 215.0,
            width: 135.0,
            height: 195.0,
        },
    )
    .with_anchor(Anchor::TopLeft)
    .with_z(73);
    emblem.style.background = UiColor::rgba(0.0, 0.0, 0.0, 0.0);
    emblem.style.border_width = 0.0;
    tree.add_child(bg_id, emblem);

    let subtitle = Widget::new(
        "RE0_SubtitleText",
        WidgetKind::Text {
            content: "z e r o   ·   s u r v i v a l   h o r r o r".into(),
            font_size: 16.0,
            color: UiColor::rgba(0.84, 0.82, 0.78, 0.92),
        },
        UiRect {
            x: 380.0,
            y: 364.0,
            width: 520.0,
            height: 28.0,
        },
    )
    .with_anchor(Anchor::TopLeft)
    .with_z(73);
    tree.add_child(bg_id, subtitle);

    let buttons = [
        ("Btn_NewGame", "Nuova Partita", "menu.new_game", 472.0),
        ("Btn_LoadGame", "Carica Partita", "menu.load_game", 514.0),
        ("Btn_Options", "Opzioni", "menu.options", 556.0),
        ("Btn_Exit", "Esci", "menu.exit", 598.0),
    ];
    for (name, label, hook, y) in buttons {
        let mut b = Widget::new(
            name,
            WidgetKind::Button {
                label: label.into(),
                on_click_hook: hook.into(),
            },
            UiRect {
                x: 490.0,
                y,
                width: 300.0,
                height: 36.0,
            },
        )
        .with_anchor(Anchor::TopLeft)
        .with_z(74);
        b.style.background = UiColor::rgba(0.0, 0.0, 0.0, 0.0);
        b.style.border_color = UiColor::rgba(0.0, 0.0, 0.0, 0.0);
        b.style.border_width = 0.0;
        tree.add_child(bg_id, b);
    }

    let footer = Widget::new(
        "RE0_FooterText",
        WidgetKind::Text {
            content: format!("© {} — ALL RIGHTS RESERVED.", title_str.to_uppercase()),
            font_size: 11.5,
            color: UiColor::rgba(0.66, 0.65, 0.62, 0.85),
        },
        UiRect {
            x: 340.0,
            y: 668.0,
            width: 600.0,
            height: 24.0,
        },
    )
    .with_anchor(Anchor::TopLeft)
    .with_z(74);
    tree.add_child(bg_id, footer);

    tree
}

/// Builds the complete 100%-exposed `WBP_MainMenu` Widget Blueprint Graph:
/// - 22 editable Variables (Main Menu, Navigation/Cutscene, 8-Slot Typewriter Save Bank, Audio/Video/Controls Options)
/// - 5 organized EventGraph sections (BeginPlay, Title Actions, Keyboard Navigation, Save/Load, Live Options)
/// - 10 fully wired Functions (`Fn Entry -> Body -> Return Node`)
/// - 2 fully wired Macros (`HasInkRibbon`, `IsSlotOccupied`)
/// - 4 Event Dispatchers (`OnNewGameStarted`, `OnGameSaved`, `OnGameLoaded`, `OnOptionsApplied`)
pub fn make_horror_main_menu_widget_graph() -> engine_scripting::BlueprintGraph {
    use engine_scripting::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};
    use serde_json::json;

    let mut g = BlueprintGraph::new("WBP_MainMenu");
    g.parent_class = "UserWidget".into();

    let mut add_var = |name: &str, pt: PinType, val: serde_json::Value, cat: &str, tip: &str| {
        let mut v = BlueprintVariable::new(name, pt);
        v.default_value = val;
        v.category = cat.into();
        v.tooltip = tip.into();
        v.instance_editable = true;
        g.add_variable(v);
    };
    // Main Menu Visuals & State
    add_var(
        "TitleText",
        PinType::String,
        json!("horror game"),
        "Main Menu",
        "Titolo centrale in stile Resident Evil Zero",
    );
    add_var(
        "SubtitleText",
        PinType::String,
        json!("s u r v i v a l   h o r r o r"),
        "Main Menu",
        "Sottotitolo sotto il logo",
    );
    add_var(
        "FooterText",
        PinType::String,
        json!("© HORROR GAME — ALL RIGHTS RESERVED."),
        "Main Menu",
        "Testo copyright in basso",
    );
    add_var(
        "ActiveScreen",
        PinType::String,
        json!("Title"),
        "Main Menu",
        "Schermata attiva: Title / LoadGame / SaveGame / Options / Loading",
    );
    add_var(
        "SelectedMenuIndex",
        PinType::Int,
        json!(0),
        "Main Menu",
        "Voce selezionata nel menu (0=Nuova, 1=Carica, 2=Opzioni, 3=Esci)",
    );
    add_var(
        "ShowTitleDrips",
        PinType::Bool,
        json!(true),
        "Visuals",
        "Mostra colature organiche sotto le lettere del titolo",
    );
    add_var(
        "BackgroundTexturePath",
        PinType::String,
        json!("SurvivalHorror/UI/textures/re0_mainmenu_bg.jpg"),
        "Visuals",
        "Sfondo fotorealistico inquietante (NanoBanana)",
    );
    // Navigation, Loading & Intro Cutscene
    add_var(
        "StartMapName",
        PinType::String,
        json!("HotelRoom_204"),
        "Navigation",
        "Mappa di destinazione per Nuova Partita",
    );
    add_var(
        "LoadingProgress",
        PinType::Float,
        json!(0.0),
        "Loading",
        "Progresso barra caricamento (0.0..1.0)",
    );
    add_var(
        "LoadingDurationSec",
        PinType::Float,
        json!(1.3),
        "Loading",
        "Durata schermata caricamento (sec)",
    );
    add_var(
        "PlayIntroCutscene",
        PinType::Bool,
        json!(true),
        "Cutscene",
        "Avvia cutscene di risveglio RE_WakeUpFromFloor dopo Nuova Partita",
    );
    add_var(
        "IntroDialogueText",
        PinType::String,
        json!("Dove mi trovo?"),
        "Cutscene",
        "Dialogo pronunciato dal protagonista al risveglio",
    );
    // Typewriter Save System (8 Slots)
    add_var(
        "MaxSaveSlots",
        PinType::Int,
        json!(8),
        "Save System",
        "Numero di slot nella Macchina da Scrivere (FILE 01..08)",
    );
    add_var(
        "ActiveSaveSlot",
        PinType::Int,
        json!(0),
        "Save System",
        "Indice dello slot selezionato (0..7)",
    );
    add_var(
        "RequireInkRibbon",
        PinType::Bool,
        json!(true),
        "Save System",
        "Consuma 1 Ink Ribbon al salvataggio",
    );
    add_var(
        "TotalSavesCount",
        PinType::Int,
        json!(0),
        "Save System",
        "Contatore progressivo dei salvataggi",
    );
    // Game Options (Audio / Video / Controls)
    add_var(
        "MasterVolume",
        PinType::Float,
        json!(0.85),
        "Options | Audio",
        "Volume generale (0.0..1.0)",
    );
    add_var(
        "MusicVolume",
        PinType::Float,
        json!(0.75),
        "Options | Audio",
        "Volume musica (0.0..1.0)",
    );
    add_var(
        "SfxVolume",
        PinType::Float,
        json!(0.90),
        "Options | Audio",
        "Volume effetti sonori (0.0..1.0)",
    );
    add_var(
        "Resolution",
        PinType::String,
        json!("1920x1080"),
        "Options | Video",
        "Risoluzione schermo",
    );
    add_var(
        "QualityPreset",
        PinType::String,
        json!("High"),
        "Options | Video",
        "Preset qualità: Low / Medium / High / Ultra",
    );
    add_var(
        "Brightness",
        PinType::Float,
        json!(1.0),
        "Options | Video",
        "Esposizione / Luminosità (0.5..1.6)",
    );
    add_var(
        "TankControls",
        PinType::Bool,
        json!(true),
        "Options | Controls",
        "Tank Controls classici Resident Evil",
    );
    add_var(
        "FixedCameras",
        PinType::Bool,
        json!(true),
        "Options | Controls",
        "Telecamere Fisse / Semi-Moventi",
    );

    // 1. Initialization (`Event BeginPlay`)
    g.add_comment(
        "1. Inizializzazione Menu Principale (Carica Salvataggi e Opzioni)",
        [20.0, 20.0],
        [780.0, 155.0],
        [76, 48, 92],
    );
    let n_beg = g.add_node(
        "Event BeginPlay",
        [45.0, 75.0],
        BlueprintNodeKind::EventBeginPlay,
    );
    let n_init_log = g.add_node(
        "Print Log",
        [275.0, 75.0],
        BlueprintNodeKind::PrintLog {
            message: "[WBP_MainMenu] Caricati Saved/horror_saves.json e Saved/game_options.json"
                .into(),
        },
    );
    let n_init_val = g.add_node(
        "\"Title\"",
        [272.0, 144.0],
        BlueprintNodeKind::ConstString("Title".into()),
    );
    let n_init_scr = g.add_node(
        "Set ActiveScreen",
        [528.0, 80.0],
        BlueprintNodeKind::SetVariable {
            name: "ActiveScreen".into(),
        },
    );
    g.connect(n_beg, "exec_out", n_init_log, "exec_in");
    g.connect(n_init_log, "exec_out", n_init_scr, "exec_in");
    g.connect(n_init_val, "out", n_init_scr, "value");

    // 2. Title Screen Buttons (`Nuova Partita` | `Carica Partita` | `Opzioni` | `Esci`)
    g.add_comment("2. Azioni Menu Principale (Nuova Partita -> Caricamento -> Cutscene | Carica | Opzioni | Esci)", [20.0, 200.0], [920.0, 345.0], [136, 36, 42]);
    let n_ng = g.add_node(
        "Event: menu.new_game",
        [45.0, 250.0],
        BlueprintNodeKind::EventCustom {
            event_name: "menu.new_game".into(),
        },
    );
    let n_ng_load = g.add_node(
        "Call BeginNewGameLoading",
        [295.0, 250.0],
        BlueprintNodeKind::CallFunction {
            function_name: "BeginNewGameLoading".into(),
        },
    );
    let n_ng_exec = g.add_node(
        "Call ExecuteNewGameAndCutscene",
        [560.0, 250.0],
        BlueprintNodeKind::CallFunction {
            function_name: "ExecuteNewGameAndCutscene".into(),
        },
    );
    let n_ng_disp = g.add_node(
        "Call OnNewGameStarted",
        [800.0, 250.0],
        BlueprintNodeKind::CallDispatcher {
            dispatcher_name: "OnNewGameStarted".into(),
        },
    );
    g.connect(n_ng, "exec_out", n_ng_load, "exec_in");
    g.connect(n_ng_load, "exec_out", n_ng_exec, "exec_in");
    g.connect(n_ng_exec, "exec_out", n_ng_disp, "exec_in");

    let n_lg = g.add_node(
        "Event: menu.load_game",
        [45.0, 330.0],
        BlueprintNodeKind::EventCustom {
            event_name: "menu.load_game".into(),
        },
    );
    let n_lg_fn = g.add_node(
        "Call OpenTypewriterLoadBank",
        [295.0, 330.0],
        BlueprintNodeKind::CallFunction {
            function_name: "OpenTypewriterLoadBank".into(),
        },
    );
    g.connect(n_lg, "exec_out", n_lg_fn, "exec_in");

    let n_op = g.add_node(
        "Event: menu.options",
        [45.0, 405.0],
        BlueprintNodeKind::EventCustom {
            event_name: "menu.options".into(),
        },
    );
    let n_op_fn = g.add_node(
        "Call OpenOptionsPanel",
        [295.0, 405.0],
        BlueprintNodeKind::CallFunction {
            function_name: "OpenOptionsPanel".into(),
        },
    );
    g.connect(n_op, "exec_out", n_op_fn, "exec_in");

    let n_ex = g.add_node(
        "Event: menu.exit",
        [45.0, 480.0],
        BlueprintNodeKind::EventCustom {
            event_name: "menu.exit".into(),
        },
    );
    let n_ex_fn = g.add_node(
        "Call ExitToEditor",
        [295.0, 480.0],
        BlueprintNodeKind::CallFunction {
            function_name: "ExitToEditor".into(),
        },
    );
    g.connect(n_ex, "exec_out", n_ex_fn, "exec_in");

    // 3. Keyboard Navigation (`↑↓ / W-S / Enter`)
    g.add_comment(
        "3. Navigazione Tastiera (↑ / ↓ / W / S / Invio / Esc)",
        [20.0, 570.0],
        [780.0, 175.0],
        [45, 92, 152],
    );
    let n_up = g.add_node(
        "Input: ArrowUp",
        [45.0, 620.0],
        BlueprintNodeKind::EventInputKey {
            key: "ArrowUp".into(),
        },
    );
    let n_dn = g.add_node(
        "Input: ArrowDown",
        [45.0, 685.0],
        BlueprintNodeKind::EventInputKey {
            key: "ArrowDown".into(),
        },
    );
    let n_nav = g.add_node(
        "Call NavigateMenuCursor",
        [295.0, 648.0],
        BlueprintNodeKind::CallFunction {
            function_name: "NavigateMenuCursor".into(),
        },
    );
    let n_tick = g.add_node(
        "Play Menu Tick SFX",
        [550.0, 648.0],
        BlueprintNodeKind::PlaySoundSurface {
            surface: "metal".into(),
        },
    );
    g.connect(n_up, "exec_out", n_nav, "exec_in");
    g.connect(n_dn, "exec_out", n_nav, "exec_in");
    g.connect(n_nav, "exec_out", n_tick, "exec_in");

    // 4. Typewriter 8-Slot Save & Load System
    g.add_comment(
        "4. Sistema Salvataggio & Caricamento Macchina da Scrivere (8 Slot + Ink Ribbon)",
        [20.0, 770.0],
        [840.0, 250.0],
        [146, 108, 42],
    );
    let n_sv = g.add_node(
        "Event: menu.save_slot",
        [45.0, 820.0],
        BlueprintNodeKind::EventCustom {
            event_name: "menu.save_slot".into(),
        },
    );
    let n_sv_fn = g.add_node(
        "Call SaveProgressToSlot",
        [295.0, 820.0],
        BlueprintNodeKind::CallFunction {
            function_name: "SaveProgressToSlot".into(),
        },
    );
    let n_sv_dp = g.add_node(
        "Call OnGameSaved",
        [560.0, 820.0],
        BlueprintNodeKind::CallDispatcher {
            dispatcher_name: "OnGameSaved".into(),
        },
    );
    g.connect(n_sv, "exec_out", n_sv_fn, "exec_in");
    g.connect(n_sv_fn, "exec_out", n_sv_dp, "exec_in");

    let n_ld = g.add_node(
        "Event: menu.load_slot",
        [45.0, 895.0],
        BlueprintNodeKind::EventCustom {
            event_name: "menu.load_slot".into(),
        },
    );
    let n_ld_fn = g.add_node(
        "Call LoadProgressFromSlot",
        [295.0, 895.0],
        BlueprintNodeKind::CallFunction {
            function_name: "LoadProgressFromSlot".into(),
        },
    );
    let n_ld_dp = g.add_node(
        "Call OnGameLoaded",
        [560.0, 895.0],
        BlueprintNodeKind::CallDispatcher {
            dispatcher_name: "OnGameLoaded".into(),
        },
    );
    g.connect(n_ld, "exec_out", n_ld_fn, "exec_in");
    g.connect(n_ld_fn, "exec_out", n_ld_dp, "exec_in");

    let n_del = g.add_node(
        "Event: menu.delete_slot",
        [45.0, 965.0],
        BlueprintNodeKind::EventCustom {
            event_name: "menu.delete_slot".into(),
        },
    );
    let n_del_fn = g.add_node(
        "Call DeleteSaveSlot",
        [295.0, 965.0],
        BlueprintNodeKind::CallFunction {
            function_name: "DeleteSaveSlot".into(),
        },
    );
    g.connect(n_del, "exec_out", n_del_fn, "exec_in");

    // 5. Options Live Apply (`Audio / Video / Controls`)
    g.add_comment(
        "5. Applicazione Live & Salvataggio Opzioni (Audio, Risoluzione, Qualità, Controlli)",
        [20.0, 1045.0],
        [840.0, 145.0],
        [44, 122, 82],
    );
    let n_ap = g.add_node(
        "Event: menu.apply_options",
        [45.0, 1095.0],
        BlueprintNodeKind::EventCustom {
            event_name: "menu.apply_options".into(),
        },
    );
    let n_ap_fn = g.add_node(
        "Call ApplyAndPersistOptions",
        [295.0, 1095.0],
        BlueprintNodeKind::CallFunction {
            function_name: "ApplyAndPersistOptions".into(),
        },
    );
    let n_ap_dp = g.add_node(
        "Call OnOptionsApplied",
        [560.0, 1095.0],
        BlueprintNodeKind::CallDispatcher {
            dispatcher_name: "OnOptionsApplied".into(),
        },
    );
    g.connect(n_ap, "exec_out", n_ap_fn, "exec_in");
    g.connect(n_ap_fn, "exec_out", n_ap_dp, "exec_in");

    // ─── 10 COMPLETE WIRED FUNCTIONS (`Fn Entry -> Body -> Return Node`) ───
    let wire_fn = |bp: &mut BlueprintGraph, fname: &str, cat: &str, hook: &str, log_msg: &str| {
        bp.add_function(fname);
        if let Some(f) = bp.functions.iter_mut().find(|f| f.name == fname) {
            f.category = cat.into();
            let entry_id = f
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::FunctionEntry { .. }))
                .map(|n| n.id);
            let ret_id = f
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::FunctionReturn))
                .map(|n| n.id);
            if let Some(eid) = entry_id {
                if let Some(n) = f.graph.nodes.get_mut(&eid) {
                    n.position = [40.0, 120.0];
                }
            }
            if let Some(rid) = ret_id {
                if let Some(n) = f.graph.nodes.get_mut(&rid) {
                    n.position = [790.0, 120.0];
                }
            }
            if let (Some(eid), Some(rid)) = (entry_id, ret_id) {
                f.graph
                    .links
                    .retain(|l| !(l.from_node == eid && l.to_node == rid));
            }
            let log_n = f.graph.add_node(
                "Print Log",
                [285.0, 120.0],
                BlueprintNodeKind::PrintLog {
                    message: format!("[WBP_MainMenu::{}] {}", fname, log_msg),
                },
            );
            let hook_n = f.graph.add_node(
                format!("Fire Hook: {}", hook),
                [535.0, 120.0],
                BlueprintNodeKind::FireHook {
                    hook_name: hook.into(),
                    payload: json!({ "widget": "WBP_MainMenu", "fn": fname }),
                },
            );
            if let Some(eid) = entry_id {
                f.graph.connect(eid, "exec_out", log_n, "exec_in");
            }
            f.graph.connect(log_n, "exec_out", hook_n, "exec_in");
            if let Some(rid) = ret_id {
                f.graph.connect(hook_n, "exec_out", rid, "exec_in");
            }
        }
    };

    wire_fn(
        &mut g,
        "BeginNewGameLoading",
        "Navigation",
        "menu.begin_loading",
        "Avvio schermata di caricamento atmosferica verso StartMapName",
    );
    wire_fn(
        &mut g,
        "ExecuteNewGameAndCutscene",
        "Navigation",
        "menu.execute_new_game",
        "Apre la mappa di destinazione selezionata nel nodo Open Level qui sotto",
    );
    // Wire a real UE5 `OpenLevelTravel` node inside `ExecuteNewGameAndCutscene` so the user can pick the destination map from a dropdown!
    if let Some(f) = g
        .functions
        .iter_mut()
        .find(|f| f.name == "ExecuteNewGameAndCutscene")
    {
        let ret_id = f
            .graph
            .nodes
            .values()
            .find(|n| matches!(n.kind, BlueprintNodeKind::FunctionReturn))
            .map(|n| n.id);
        let hook_id = f
            .graph
            .nodes
            .values()
            .find(|n| matches!(n.kind, BlueprintNodeKind::FireHook { .. }))
            .map(|n| n.id);
        if let Some(rid) = ret_id {
            if let Some(n) = f.graph.nodes.get_mut(&rid) {
                n.position = [1040.0, 120.0];
            }
        }
        if let (Some(hid), Some(rid)) = (hook_id, ret_id) {
            f.graph
                .links
                .retain(|l| !(l.from_node == hid && l.to_node == rid));
            let open_lvl = f.graph.add_node(
                "Open Level (Mappa Nuova Partita)",
                [768.0, 120.0],
                BlueprintNodeKind::OpenLevelTravel {
                    level_name: "HotelRoom_204".into(),
                    player_start_tag: String::new(),
                    fade_s: 0.6,
                },
            );
            f.graph.connect(hid, "exec_out", open_lvl, "exec_in");
            f.graph.connect(open_lvl, "exec_out", rid, "exec_in");
        }
    }
    wire_fn(
        &mut g,
        "OpenTypewriterLoadBank",
        "Save System",
        "menu.open_load_bank",
        "Mostra gli 8 slot FILE 01..08 della Macchina da Scrivere",
    );
    wire_fn(
        &mut g,
        "SaveProgressToSlot",
        "Save System",
        "menu.write_save_slot",
        "Consuma 1 Ink Ribbon, salva posizione/mappa/HP/inventario in Saved/horror_saves.json",
    );
    wire_fn(
        &mut g,
        "LoadProgressFromSlot",
        "Save System",
        "menu.read_save_slot",
        "Carica mappa, trasformazione, salute, munizioni e inventario dallo slot scelto",
    );
    wire_fn(
        &mut g,
        "DeleteSaveSlot",
        "Save System",
        "menu.delete_save_slot",
        "Elimina il salvataggio dallo slot selezionato e aggiorna horror_saves.json",
    );
    wire_fn(
        &mut g,
        "OpenOptionsPanel",
        "Options",
        "menu.open_options",
        "Apre pannello Opzioni (Audio, Video/Risoluzione, Controlli/Camera)",
    );
    wire_fn(
        &mut g,
        "ApplyAndPersistOptions",
        "Options",
        "menu.apply_options",
        "Applica volume, risoluzione, qualità, luminosità, Tank Controls e salva game_options.json",
    );
    wire_fn(
        &mut g,
        "NavigateMenuCursor",
        "Navigation",
        "menu.navigate_cursor",
        "Aggiorna SelectedMenuIndex (0..3) con tastiera o mouse",
    );
    wire_fn(
        &mut g,
        "ExitToEditor",
        "Navigation",
        "menu.exit_to_editor",
        "Chiude Play-In-Editor e ripristina la scena Editor",
    );

    // ─── 2 COMPLETE WIRED MACROS ───
    g.add_macro("HasInkRibbon");
    if let Some(m) = g.macros.iter_mut().find(|m| m.name == "HasInkRibbon") {
        m.description = "Controlla se è richiesto l'Ink Ribbon prima di scrivere lo slot alla Macchina da Scrivere.".into();
        let eid = m
            .graph
            .nodes
            .values()
            .find(|n| matches!(n.kind, BlueprintNodeKind::MacroEntry { .. }))
            .map(|n| n.id);
        let xid = m
            .graph
            .nodes
            .values()
            .find(|n| matches!(n.kind, BlueprintNodeKind::MacroOutput))
            .map(|n| n.id);
        if let Some(id) = eid {
            if let Some(n) = m.graph.nodes.get_mut(&id) {
                n.position = [40.0, 120.0];
            }
        }
        if let Some(id) = xid {
            if let Some(n) = m.graph.nodes.get_mut(&id) {
                n.position = [820.0, 120.0];
            }
        }
        if let (Some(e), Some(x)) = (eid, xid) {
            m.graph
                .links
                .retain(|l| !(l.from_node == e && l.to_node == x));
        }
        let get_r = m.graph.add_node(
            "Get RequireInkRibbon",
            [80.0, 240.0],
            BlueprintNodeKind::GetVariable {
                name: "RequireInkRibbon".into(),
            },
        );
        let br = m.graph.add_node(
            "Branch (Richiede Ink Ribbon?)",
            [340.0, 120.0],
            BlueprintNodeKind::Branch,
        );
        let log_ok = m.graph.add_node(
            "Log Consume Ribbon",
            [580.0, 80.0],
            BlueprintNodeKind::PrintLog {
                message: "Consuma 1 Ink Ribbon per salvare.".into(),
            },
        );
        let log_free = m.graph.add_node(
            "Log Free Save",
            [580.0, 200.0],
            BlueprintNodeKind::PrintLog {
                message: "Salvataggio libero abilitato.".into(),
            },
        );
        m.graph.connect(get_r, "out", br, "condition");
        if let Some(e) = eid {
            m.graph.connect(e, "exec_out", br, "exec_in");
        }
        m.graph.connect(br, "true", log_ok, "exec_in");
        m.graph.connect(br, "false", log_free, "exec_in");
        if let Some(x) = xid {
            m.graph.connect(log_ok, "exec_out", x, "exec_in");
            m.graph.connect(log_free, "exec_out", x, "exec_in");
        }
    }

    g.add_macro("IsSlotOccupied");
    if let Some(m) = g.macros.iter_mut().find(|m| m.name == "IsSlotOccupied") {
        m.description =
            "Verifica se ActiveSaveSlot è valido (0..7) prima del caricamento/salvataggio.".into();
        let eid = m
            .graph
            .nodes
            .values()
            .find(|n| matches!(n.kind, BlueprintNodeKind::MacroEntry { .. }))
            .map(|n| n.id);
        let xid = m
            .graph
            .nodes
            .values()
            .find(|n| matches!(n.kind, BlueprintNodeKind::MacroOutput))
            .map(|n| n.id);
        if let Some(id) = eid {
            if let Some(n) = m.graph.nodes.get_mut(&id) {
                n.position = [40.0, 120.0];
            }
        }
        if let Some(id) = xid {
            if let Some(n) = m.graph.nodes.get_mut(&id) {
                n.position = [820.0, 120.0];
            }
        }
        if let (Some(e), Some(x)) = (eid, xid) {
            m.graph
                .links
                .retain(|l| !(l.from_node == e && l.to_node == x));
        }
        let get_s = m.graph.add_node(
            "Get ActiveSaveSlot",
            [70.0, 240.0],
            BlueprintNodeKind::GetVariable {
                name: "ActiveSaveSlot".into(),
            },
        );
        let neg1 = m
            .graph
            .add_node("-1.0", [70.0, 330.0], BlueprintNodeKind::ConstFloat(-1.0));
        let cmp = m.graph.add_node(
            "Slot > -1",
            [270.0, 260.0],
            BlueprintNodeKind::CompareGreater,
        );
        let br = m.graph.add_node(
            "Branch (Slot Valido?)",
            [380.0, 120.0],
            BlueprintNodeKind::Branch,
        );
        m.graph.connect(get_s, "out", cmp, "a");
        m.graph.connect(neg1, "out", cmp, "b");
        m.graph.connect(cmp, "out", br, "condition");
        if let Some(e) = eid {
            m.graph.connect(e, "exec_out", br, "exec_in");
        }
        if let Some(x) = xid {
            m.graph.connect(br, "true", x, "exec_in");
            m.graph.connect(br, "false", x, "exec_in");
        }
    }

    g.add_dispatcher("OnNewGameStarted");
    g.add_dispatcher("OnGameSaved");
    g.add_dispatcher("OnGameLoaded");
    g.add_dispatcher("OnOptionsApplied");
    g.compile();
    g
}

/// Builds the UE5 Actor Blueprint `BP_MainMenu` placed inside `MainMenu.scene.json`:
/// `Event BeginPlay -> CreateWidget(WBP_MainMenu) -> AddToViewport(0) -> SetShowMouseCursor(true)`.
pub fn make_bp_main_menu_actor() -> engine_scripting::BlueprintGraph {
    use engine_scripting::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};
    let mut g = BlueprintGraph::new("BP_MainMenu");
    g.parent_class = "Actor".into();
    let mut v_map = BlueprintVariable::new("StartMapName", PinType::String);
    v_map.default_value = serde_json::json!("HotelRoom_204");
    v_map.category = "Menu Principale".into();
    v_map.tooltip = "Nome della mappa (.scene.json) caricata premendo Nuova Partita".into();
    v_map.instance_editable = true;
    g.add_variable(v_map);
    g.add_comment(
        "BP_MainMenu — Avvia il Menu Principale UMG solo quando questo Actor è presente nella scena",
        [16.0, 16.0],
        [960.0, 224.0],
        [136, 36, 48],
    );
    let n_beg = g.add_node(
        "Event BeginPlay",
        [48.0, 80.0],
        BlueprintNodeKind::EventBeginPlay,
    );
    let n_cw = g.add_node(
        "Create Widget (WBP_MainMenu)",
        [272.0, 80.0],
        BlueprintNodeKind::CreateWidget {
            widget_class: "WBP_MainMenu".into(),
        },
    );
    let n_add = g.add_node(
        "Add to Viewport",
        [528.0, 80.0],
        BlueprintNodeKind::AddToViewport {
            widget_class: "WBP_MainMenu".into(),
            z_order: 0,
        },
    );
    let n_cur = g.add_node(
        "Set Show Mouse Cursor (true)",
        [752.0, 80.0],
        BlueprintNodeKind::SetShowMouseCursor { show: true },
    );
    g.connect(n_beg, "exec_out", n_cw, "exec_in");
    g.connect(n_cw, "exec_out", n_add, "exec_in");
    g.connect(n_cw, "widget", n_add, "target");
    g.connect(n_add, "exec_out", n_cur, "exec_in");
    g.compile();
    g
}

/// Builds the dedicated UE5 `MainMenu.scene.json` level containing `BP_MainMenu` and an atmospheric dark camera.
pub fn build_main_menu_level_world() -> engine_core::world::World {
    use engine_core::world::{CameraComponent, Entity, Transform, World};

    let mut w = World::default();
    w.level_name = "MainMenu".into();

    let mut cam_c = CameraComponent::default();
    cam_c.fov_degrees = 46.0;
    cam_c.is_initial_camera = true;
    w.spawn(
        Entity::new("MainMenu_Camera")
            .with_class("CameraActor")
            .with_camera(cam_c)
            .with_transform(Transform::from_xyz(0.0, 1.6, 4.0))
            .with_tag("MainMenuCamera"),
    );

    w.spawn(
        Entity::new("BP_MainMenu")
            .with_class("BP_MainMenu")
            .with_transform(Transform::from_xyz(0.0, 1.0, 0.0))
            .with_tag("MainMenuActor"),
    );
    w
}

/// WYSIWYG Resident Evil Zero renderer inside the UMG Widget Blueprint Designer Canvas
/// so opening `WBP_MainMenu` shows the exact dark organic bio-horror backdrop, distressed dripping
/// title, slashed emblem, and minimalist centered menu!
pub fn try_draw_horror_main_menu_designer_widget(
    painter: &egui::Painter,
    cmd: &engine_ui::UiDrawCommand,
    r: Rect,
    scale: f32,
    t: f32,
) -> bool {
    match cmd.name.as_str() {
        "RE0_RootBackdrop" => {
            painter.rect_filled(r, Rounding::ZERO, Color32::BLACK);
            true
        }
        "RE0_OrganicBackdrop" => {
            let cached_bg = painter
                .ctx()
                .data(|d| {
                    d.get_temp::<MainMenuBgCache>(egui::Id::new("re0_mainmenu_bg_tex_cache_v1"))
                })
                .and_then(|c| c.bg_tex);
            if let Some(tex) = cached_bg {
                painter.image(
                    tex.id(),
                    r,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    Color32::from_rgba_unmultiplied(236, 230, 224, 245),
                );
            } else {
                paint_re0_organic_horror_backdrop(painter, r, t, false);
            }
            true
        }
        "RE0_TitleText" => {
            if let WidgetKind::Text {
                content, font_size, ..
            } = &cmd.kind
            {
                paint_re0_distressed_title(
                    painter,
                    r.center(),
                    content,
                    (*font_size * scale).clamp(14.0, 72.0),
                    t,
                    true,
                );
            }
            true
        }
        "RE0_SlashedEmblem" => {
            paint_re0_slashed_emblem(painter, r);
            true
        }
        "RE0_SubtitleText" => {
            if let WidgetKind::Text {
                content, font_size, ..
            } = &cmd.kind
            {
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    content,
                    FontId::proportional((*font_size * scale).clamp(8.0, 26.0)),
                    Color32::from_rgb(214, 210, 202),
                );
            }
            true
        }
        "Btn_NewGame" | "Btn_LoadGame" | "Btn_Options" | "Btn_Exit" => {
            if let WidgetKind::Button { label, .. } = &cmd.kind {
                let is_first = cmd.name == "Btn_NewGame";
                if is_first {
                    painter.rect_filled(
                        r.shrink2(Vec2::new(16.0 * scale, 4.0 * scale)),
                        Rounding::same(8.0 * scale),
                        Color32::from_rgba_unmultiplied(128, 22, 26, 46),
                    );
                }
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional((20.0 * scale).clamp(9.0, 28.0)),
                    if is_first {
                        Color32::from_rgb(245, 240, 232)
                    } else {
                        Color32::from_rgb(148, 144, 140)
                    },
                );
            }
            true
        }
        "RE0_FooterText" => {
            if let WidgetKind::Text {
                content, font_size, ..
            } = &cmd.kind
            {
                painter.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    content,
                    FontId::proportional((*font_size * scale).clamp(7.0, 16.0)),
                    Color32::from_rgb(174, 170, 164),
                );
            }
            true
        }
        _ => false,
    }
}

#[derive(Clone, Default)]
struct MainMenuBgCache {
    loaded_dir: std::path::PathBuf,
    bg_tex: Option<egui::TextureHandle>,
    loading_tex: Option<egui::TextureHandle>,
}

fn load_horror_ui_texture(
    ctx: &egui::Context,
    tex_dir: &std::path::Path,
    tex_name: &str,
    candidates: &[&str],
) -> Option<egui::TextureHandle> {
    let path = candidates
        .iter()
        .map(|f| tex_dir.join(f))
        .find(|p| p.is_file())?;
    let img = image::open(path).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &img.into_raw());
    Some(ctx.load_texture(tex_name, ci, egui::TextureOptions::LINEAR))
}

fn get_or_load_horror_menu_textures(
    ctx: &egui::Context,
    content_dir: &std::path::Path,
) -> (Option<egui::TextureHandle>, Option<egui::TextureHandle>) {
    let tex_dir = content_dir
        .join("SurvivalHorror")
        .join("UI")
        .join("textures");
    let id = egui::Id::new("re0_mainmenu_bg_tex_cache_v1");
    if let Some(cache) = ctx.data(|d| d.get_temp::<MainMenuBgCache>(id)) {
        if cache.loaded_dir == tex_dir {
            return (cache.bg_tex, cache.loading_tex);
        }
    }
    let bg_tex = load_horror_ui_texture(
        ctx,
        &tex_dir,
        "re0_mainmenu_bg_tex",
        &[
            "re0_mainmenu_bg.png",
            "re0_mainmenu_bg.jpg",
            "re0_mainmenu_bg.webp",
        ],
    );
    let loading_tex = load_horror_ui_texture(
        ctx,
        &tex_dir,
        "re_loading_bg_tex",
        &[
            "re_loading_bg.png",
            "re_loading_bg.jpg",
            "re_loading_bg.jpeg",
            "re_loading_bg.webp",
        ],
    );
    ctx.data_mut(|d| {
        d.insert_temp(
            id,
            MainMenuBgCache {
                loaded_dir: tex_dir,
                bg_tex: bg_tex.clone(),
                loading_tex: loading_tex.clone(),
            },
        )
    });
    (bg_tex, loading_tex)
}

/// Renders the full-viewport Resident Evil Zero–style Main Menu, Loading Screen, Typewriter Save/Load,
/// and Options Panel directly inside `vp_rect` (live-synced with edits made in `WBP_MainMenu`!).
#[allow(clippy::too_many_arguments)]
pub fn draw_horror_main_menu(
    ui_ctx: &egui::Context,
    vp_rect: Rect,
    content_dir: &std::path::Path,
    state: &mut HorrorMainMenuState,
    wbp_tree: Option<&UiTree>,
    project_name: &str,
    start_map_name: &str,
    ink_ribbon_count: u32,
    dt: f32,
) -> HorrorMenuAction {
    if !state.is_open() {
        return HorrorMenuAction::None;
    }

    state.anim_time += dt.clamp(0.0, 0.05);
    if let Some((_, ref mut rem)) = state.status_banner {
        *rem -= dt.clamp(0.0, 0.05);
        if *rem <= 0.0 {
            state.status_banner = None;
        }
    }

    let mut action = HorrorMenuAction::None;
    let (bg_tex, loading_tex) = get_or_load_horror_menu_textures(ui_ctx, content_dir);

    // Request continuous repaint for smooth organic horror breathing & loading spinner
    ui_ctx.request_repaint();

    egui::Area::new(egui::Id::new("re_horror_main_menu_fullscreen"))
        .fixed_pos(vp_rect.min)
        .order(egui::Order::Foreground)
        .show(ui_ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vp_rect.size(), Sense::click());
            let p = ui.painter_at(rect);

            // 1. RESIDENT EVIL ZERO PHOTOREALISTIC NANOBANANA BIO-HORROR BACKDROP (with procedural fallback!)
            if let Some(ref tex) = bg_tex {
                p.rect_filled(rect, Rounding::ZERO, Color32::BLACK);
                if state.screen != HorrorMenuScreen::Loading {
                    // Slow eerie breathing zoom (1.00 .. 1.035) + slight drift for uncanny alive horror feeling!
                    let zoom = 1.018 + 0.018 * (state.anim_time * 0.45).sin();
                    let drift = Vec2::new(
                        (state.anim_time * 0.25).sin() * 6.0,
                        (state.anim_time * 0.32).cos() * 4.0,
                    );
                    let img_r = Rect::from_center_size(rect.center() + drift, rect.size() * zoom);
                    p.image(
                        tex.id(),
                        img_r,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::from_rgba_unmultiplied(236, 230, 224, 245),
                    );
                    // Subtle pitch-black bottom gradient so minimalist menu items float in pure darkness
                    let bot_h = rect.height() * 0.34;
                    for step in 0..5 {
                        let f = step as f32 / 5.0;
                        let h_strip = bot_h * (1.0 - f * 0.72);
                        let alpha = (232.0 * (1.0 - f * 0.65)) as u8;
                        p.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(rect.left(), rect.bottom() - h_strip),
                                rect.max,
                            ),
                            Rounding::ZERO,
                            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
                        );
                    }
                }
            } else {
                paint_re0_organic_horror_backdrop(
                    &p,
                    rect,
                    state.anim_time,
                    state.screen == HorrorMenuScreen::Loading,
                );
            }

            // 2. SCREEN CONTENT
            match state.screen {
                HorrorMenuScreen::Hidden => {}
                HorrorMenuScreen::Title => {
                    action = draw_title_screen(
                        ui,
                        &p,
                        rect,
                        state,
                        wbp_tree,
                        project_name,
                        start_map_name,
                    );
                }
                HorrorMenuScreen::LoadGame => {
                    action = draw_typewriter_slots_screen(ui, rect, state, false, ink_ribbon_count);
                }
                HorrorMenuScreen::SaveGame => {
                    action = draw_typewriter_slots_screen(ui, rect, state, true, ink_ribbon_count);
                }
                HorrorMenuScreen::Options => {
                    action = draw_options_screen(ui, rect, state);
                }
                HorrorMenuScreen::Loading => {
                    action = draw_loading_screen(&p, rect, state, loading_tex.as_ref(), dt);
                }
            }

            // 3. SUBTLE STATUS BANNER
            if let Some((ref msg, _)) = state.status_banner {
                let banner_rect = Rect::from_center_size(
                    Pos2::new(rect.center().x, rect.bottom() - 42.0),
                    Vec2::new((msg.len() as f32 * 7.2 + 36.0).clamp(220.0, 520.0), 30.0),
                );
                p.rect_filled(
                    banner_rect,
                    Rounding::same(2.0),
                    Color32::from_rgba_unmultiplied(18, 12, 12, 240),
                );
                p.rect_stroke(
                    banner_rect,
                    Rounding::same(2.0),
                    Stroke::new(1.1_f32, Color32::from_rgb(154, 128, 92)),
                );
                p.text(
                    banner_rect.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional(12.5),
                    Color32::from_rgb(242, 236, 226),
                );
            }
        });

    action
}

/// Paints the signature Resident Evil Zero pitch-black vignette framing a glistening,
/// slowly writhing dark organic bio-horror core in the center of the screen.
fn paint_re0_organic_horror_backdrop(p: &egui::Painter, rect: Rect, t: f32, is_loading: bool) {
    // Pure pitch-black outer canvas (RE0 iconic deep void)
    p.rect_filled(rect, Rounding::ZERO, Color32::BLACK);

    let c = Pos2::new(rect.center().x, rect.top() + rect.height() * 0.42);
    let rx = rect.width() * 0.36;
    let ry = rect.height() * 0.42;

    if !is_loading {
        // 1. Deep murky brown/olive/crimson organic under-glow in center
        for (mul, col) in [
            (1.15_f32, Color32::from_rgba_unmultiplied(36, 28, 22, 34)),
            (0.86, Color32::from_rgba_unmultiplied(52, 38, 28, 42)),
            (0.58, Color32::from_rgba_unmultiplied(64, 42, 32, 36)),
        ] {
            p.circle_filled(c, rx.min(ry) * mul * (0.96 + 0.04 * (t * 0.7).sin()), col);
        }

        // 2. Layered writhing glossy dark bio-organic lobes / leech-like wet clusters
        let lobes: [(f32, f32, f32, f32, [u8; 3]); 18] = [
            (-0.55, -0.45, 0.24, 0.7, [38, 32, 24]),
            (-0.22, -0.58, 0.28, 0.9, [48, 38, 28]),
            (0.18, -0.55, 0.26, 1.1, [44, 32, 26]),
            (0.52, -0.40, 0.23, 0.8, [56, 36, 30]),
            (-0.62, -0.10, 0.22, 1.0, [34, 28, 24]),
            (-0.34, -0.22, 0.25, 1.3, [58, 48, 32]),
            (0.02, -0.28, 0.27, 0.6, [42, 36, 30]),
            (0.36, -0.18, 0.24, 1.2, [52, 38, 32]),
            (0.60, 0.05, 0.20, 0.9, [36, 26, 24]),
            (-0.48, 0.22, 0.23, 1.1, [46, 38, 26]),
            (-0.14, 0.14, 0.26, 0.8, [34, 30, 28]),
            (0.24, 0.20, 0.25, 1.4, [48, 36, 30]),
            (0.50, 0.36, 0.21, 0.7, [58, 44, 32]),
            (-0.32, 0.44, 0.19, 1.0, [44, 40, 28]),
            (0.06, 0.42, 0.20, 0.9, [32, 26, 24]),
            (0.42, 0.56, 0.18, 1.2, [54, 48, 32]),
            (-0.08, -0.02, 0.22, 0.5, [22, 20, 20]),
            (0.30, -0.02, 0.19, 1.1, [26, 22, 22]),
        ];
        for (i, &(ox, oy, sz, spd, rgb)) in lobes.iter().enumerate() {
            let phase = t * spd * 0.55 + i as f32 * 1.37;
            let lx = c.x + (ox + 0.025 * phase.sin()) * rx;
            let ly = c.y + (oy + 0.022 * phase.cos()) * ry;
            let r_lobe = (rx.min(ry) * sz).max(18.0);

            // Outer dark fleshy hull
            p.circle_filled(
                Pos2::new(lx, ly),
                r_lobe,
                Color32::from_rgba_unmultiplied(rgb[0], rgb[1], rgb[2], 145),
            );
            // Deep obsidian inner shadow fold
            p.circle_filled(
                Pos2::new(lx + r_lobe * 0.14, ly + r_lobe * 0.16),
                r_lobe * 0.72,
                Color32::from_rgba_unmultiplied(8, 7, 9, 195),
            );
            // Wet glossy ochre/bone specular highlight on upper rim (iconic RE0 wet sheen!)
            if i % 2 == 0 {
                let hi_pos = Pos2::new(lx - r_lobe * 0.24, ly - r_lobe * 0.26);
                p.circle_filled(
                    hi_pos,
                    r_lobe * 0.28,
                    Color32::from_rgba_unmultiplied(156, 144, 108, 52),
                );
                p.circle_filled(
                    hi_pos - Vec2::new(r_lobe * 0.06, r_lobe * 0.06),
                    r_lobe * 0.11,
                    Color32::from_rgba_unmultiplied(228, 220, 192, 68),
                );
            }
        }

        // 3. Soft pure-black radial vignette curtains fading left, right, top & bottom into total darkness
        let side_w = rect.width() * 0.22;
        for step in 0..6 {
            let f = step as f32 / 6.0;
            let w_strip = side_w * (1.0 - f * 0.78);
            let alpha = (235.0 * (1.0 - f * 0.72)) as u8;
            p.rect_filled(
                Rect::from_min_max(rect.min, Pos2::new(rect.left() + w_strip, rect.bottom())),
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
            );
            p.rect_filled(
                Rect::from_min_max(Pos2::new(rect.right() - w_strip, rect.top()), rect.max),
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
            );
        }
        // Deep black bottom band where the minimalist menu text floats
        let bot_h = rect.height() * 0.34;
        for step in 0..6 {
            let f = step as f32 / 6.0;
            let h_strip = bot_h * (1.0 - f * 0.72);
            let alpha = (242.0 * (1.0 - f * 0.65)) as u8;
            p.rect_filled(
                Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - h_strip), rect.max),
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
            );
        }
    }
}

/// Paints the iconic Resident Evil Zero weathered bone-white title with subtle wet drips below.
fn paint_re0_distressed_title(
    p: &egui::Painter,
    center: Pos2,
    title: &str,
    font_size: f32,
    t: f32,
    show_drips: bool,
) {
    let tracked: String = title
        .chars()
        .map(|c| {
            if c == ' ' {
                "   ".to_string()
            } else {
                format!("{} ", c)
            }
        })
        .collect();

    // Vertical wet translucent drips hanging beneath the letters (RE0 title screen detail!)
    if show_drips {
        let drip_offsets = [-0.42_f32, -0.26, -0.10, 0.08, 0.24, 0.36];
        let span = (title.len() as f32 * font_size * 0.62).clamp(180.0, 520.0);
        for (i, &ox) in drip_offsets.iter().enumerate() {
            let x = center.x + ox * span;
            let len = font_size * (1.15 + (i % 3) as f32 * 0.55) + (t * 0.4 + i as f32).sin() * 4.0;
            let y0 = center.y + font_size * 0.30;
            p.line_segment(
                [Pos2::new(x, y0), Pos2::new(x, y0 + len)],
                Stroke::new(2.2_f32, Color32::from_rgba_unmultiplied(212, 204, 190, 44)),
            );
            p.line_segment(
                [Pos2::new(x, y0), Pos2::new(x, y0 + len * 0.52)],
                Stroke::new(1.2_f32, Color32::from_rgba_unmultiplied(238, 232, 220, 74)),
            );
        }
    }

    // Heavy ink-black drop shadow for razor readability over the organic texture
    for (dx, dy) in [(-2.0, 2.0), (2.0, 2.0), (0.0, 3.0)] {
        p.text(
            center + Vec2::new(dx, dy),
            Align2::CENTER_CENTER,
            &tracked,
            FontId::proportional(font_size),
            Color32::from_rgba_unmultiplied(0, 0, 0, 225),
        );
    }
    // Weathered bone-white main lettering
    p.text(
        center,
        Align2::CENTER_CENTER,
        &tracked,
        FontId::proportional(font_size),
        Color32::from_rgb(242, 238, 230),
    );
}

/// Paints the distressed diagonally slashed Resident Evil Zero–inspired emblem mark.
fn paint_re0_slashed_emblem(p: &egui::Painter, r: Rect) {
    let c = r.center();
    let rx = r.width() * 0.30;
    let ry = r.height() * 0.34;
    let bone = Color32::from_rgb(232, 228, 220);
    let dark = Color32::from_rgba_unmultiplied(12, 10, 10, 220);

    // Tall weathered oval ring
    let segs = 28;
    let mut prev: Option<Pos2> = None;
    for i in 0..=segs {
        let a = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let pt = Pos2::new(c.x + a.cos() * rx, c.y + a.sin() * ry);
        if let Some(p0) = prev {
            p.line_segment(
                [p0 + Vec2::new(2.0, 2.0), pt + Vec2::new(2.0, 2.0)],
                Stroke::new(5.5_f32, dark),
            );
            p.line_segment([p0, pt], Stroke::new(3.6_f32, bone));
        }
        prev = Some(pt);
    }
    // Dramatic diagonal distressed slash cutting right through the oval
    let s0 = Pos2::new(r.left() + r.width() * 0.10, r.bottom() - r.height() * 0.06);
    let s1 = Pos2::new(r.right() - r.width() * 0.08, r.top() + r.height() * 0.06);
    p.line_segment(
        [s0 + Vec2::new(2.5, 2.5), s1 + Vec2::new(2.5, 2.5)],
        Stroke::new(6.0_f32, dark),
    );
    p.line_segment([s0, s1], Stroke::new(3.8_f32, bone));
}

fn draw_title_screen(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    state: &mut HorrorMainMenuState,
    wbp_tree: Option<&UiTree>,
    project_name: &str,
    start_map_name: &str,
) -> HorrorMenuAction {
    let mut action = HorrorMenuAction::None;

    // Keyboard navigation (W/S, Up/Down, Enter)
    let (up, down, confirm) = ui.ctx().input(|i| {
        (
            i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::W),
            i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S),
            i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space),
        )
    });
    if up {
        state.selected_idx = (state.selected_idx + 3) % 4;
    }
    if down {
        state.selected_idx = (state.selected_idx + 1) % 4;
    }

    // Read live customizable strings directly from `WBP_MainMenu` if present!
    let wbp_text = |widget_name: &str| -> Option<String> {
        let tree = wbp_tree?;
        tree.widgets
            .values()
            .find(|w| w.name == widget_name)
            .and_then(|w| match &w.kind {
                WidgetKind::Text { content, .. } => Some(content.clone()),
                WidgetKind::Button { label, .. } => Some(label.clone()),
                _ => None,
            })
    };

    let default_title = if project_name.trim().is_empty() {
        "horror game".to_string()
    } else {
        project_name.replace('_', " ").to_lowercase()
    };
    let title_str = wbp_text("RE0_TitleText").unwrap_or(default_title);
    let subtitle_str =
        wbp_text("RE0_SubtitleText").unwrap_or_else(|| "s u r v i v a l   h o r r o r".into());
    let footer_str = wbp_text("RE0_FooterText")
        .unwrap_or_else(|| format!("© {} — ALL RIGHTS RESERVED.", title_str.to_uppercase()));

    // Centered Resident Evil Zero Title + Slashed Emblem + Subtitle
    let title_font = (rect.width() * 0.044).clamp(30.0, 56.0);
    let title_center = Pos2::new(
        rect.center().x - title_font * 0.75,
        rect.top() + rect.height() * 0.44,
    );
    paint_re0_distressed_title(
        p,
        title_center,
        &title_str,
        title_font,
        state.anim_time,
        true,
    );

    let emblem_x =
        title_center.x + (title_str.len() as f32 * title_font * 0.34).clamp(135.0, 310.0);
    let emblem_rect = Rect::from_center_size(
        Pos2::new(emblem_x, title_center.y - 6.0),
        Vec2::new(title_font * 1.9, title_font * 2.7),
    );
    paint_re0_slashed_emblem(p, emblem_rect);

    p.text(
        Pos2::new(rect.center().x, title_center.y + title_font * 0.88),
        Align2::CENTER_CENTER,
        &subtitle_str,
        FontId::proportional((title_font * 0.30).clamp(12.0, 18.0)),
        Color32::from_rgb(214, 210, 202),
    );

    // Minimalist Centered Vertical Menu (ZERO boxes — pure RE0 elegance!)
    let lbl_new = wbp_text("Btn_NewGame").unwrap_or_else(|| "Nuova Partita".into());
    let lbl_load = wbp_text("Btn_LoadGame").unwrap_or_else(|| "Carica Partita".into());
    let lbl_opt = wbp_text("Btn_Options").unwrap_or_else(|| "Opzioni".into());
    let lbl_exit = wbp_text("Btn_Exit").unwrap_or_else(|| "Esci".into());
    let items = [lbl_new, lbl_load, lbl_opt, lbl_exit];

    let menu_top = rect.top() + rect.height() * 0.65;
    let item_h = 34.0;
    let item_w = 280.0;
    let mut activated: Option<usize> = if confirm {
        Some(state.selected_idx)
    } else {
        None
    };

    for (idx, label) in items.iter().enumerate() {
        let r = Rect::from_center_size(
            Pos2::new(rect.center().x, menu_top + idx as f32 * (item_h + 6.0)),
            Vec2::new(item_w, item_h),
        );
        let resp = ui.interact(r, ui.id().with(("re_menu_item", idx)), Sense::click());
        if resp.hovered() {
            state.selected_idx = idx;
        }
        let is_sel = state.selected_idx == idx;

        if is_sel {
            // Subtle diffused blood-mist halo behind active text + thin flanking silver wisps
            let pulse = 0.85 + 0.15 * (state.anim_time * 3.0).sin();
            p.rect_filled(
                r.shrink2(Vec2::new(26.0, 4.0)),
                Rounding::same(12.0),
                Color32::from_rgba_unmultiplied(138, 22, 26, (56.0 * pulse) as u8),
            );
            p.line_segment(
                [
                    Pos2::new(r.left() + 18.0, r.center().y),
                    Pos2::new(r.left() + 50.0, r.center().y),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(212, 198, 184, 150)),
            );
            p.line_segment(
                [
                    Pos2::new(r.right() - 50.0, r.center().y),
                    Pos2::new(r.right() - 18.0, r.center().y),
                ],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(212, 198, 184, 150)),
            );
        }

        p.text(
            r.center() + Vec2::new(1.0, 1.5),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(if is_sel { 21.0 } else { 18.5 }),
            Color32::from_rgba_unmultiplied(0, 0, 0, 210),
        );
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(if is_sel { 21.0 } else { 18.5 }),
            if is_sel {
                Color32::from_rgb(248, 244, 236)
            } else {
                Color32::from_rgb(138, 134, 130)
            },
        );

        if resp.clicked() {
            activated = Some(idx);
        }
    }

    // Minimalist Centered Copyright Footer
    p.text(
        Pos2::new(rect.center().x, rect.bottom() - 22.0),
        Align2::CENTER_CENTER,
        &footer_str,
        FontId::proportional(11.0),
        Color32::from_rgb(168, 164, 158),
    );

    if let Some(idx) = activated {
        match idx {
            0 => state.begin_loading_new_game(start_map_name.to_string()),
            1 => {
                state.return_to_gameplay_on_back = false;
                state.screen = HorrorMenuScreen::LoadGame;
            }
            2 => {
                state.return_to_gameplay_on_back = false;
                state.screen = HorrorMenuScreen::Options;
                action = HorrorMenuAction::OpenOptions;
            }
            3 => action = HorrorMenuAction::ExitToEditor,
            _ => {}
        }
    }

    action
}

fn draw_typewriter_slots_screen(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut HorrorMainMenuState,
    is_save_mode: bool,
    ink_ribbon_count: u32,
) -> HorrorMenuAction {
    let mut action = HorrorMenuAction::None;

    if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
        if state.return_to_gameplay_on_back {
            state.close();
            return HorrorMenuAction::ResumeGameplay;
        } else {
            state.screen = HorrorMenuScreen::Title;
            return HorrorMenuAction::None;
        }
    }

    let panel_w = (rect.width() * 0.78).clamp(520.0, 860.0);
    let panel_h = (rect.height() * 0.80).clamp(380.0, 580.0);
    let panel_rect = Rect::from_center_size(rect.center(), Vec2::new(panel_w, panel_h));

    let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(panel_rect));
    egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(13, 10, 13, 246))
        .stroke(Stroke::new(1.8_f32, Color32::from_rgb(148, 118, 76)))
        .rounding(Rounding::same(3.0))
        .inner_margin(egui::Margin::same(16.0))
        .show(&mut child_ui, |ui| {
            ui.set_min_size(Vec2::new(panel_w - 32.0, panel_h - 32.0));
            // Header
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if is_save_mode {
                        "MACCHINA DA SCRIVERE — SALVA PARTITA"
                    } else {
                        "ARCHIVIO SALVATAGGI — CARICA PARTITA"
                    })
                    .size(18.0)
                    .strong()
                    .color(Color32::from_rgb(240, 228, 222)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("← Indietro").color(Color32::WHITE))
                                .fill(Color32::from_rgb(56, 32, 36)),
                        )
                        .clicked()
                    {
                        if state.return_to_gameplay_on_back {
                            state.close();
                            action = HorrorMenuAction::ResumeGameplay;
                        } else {
                            state.screen = HorrorMenuScreen::Title;
                        }
                    }
                    if is_save_mode {
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(format!("Ink Ribbon disponibili: {}", ink_ribbon_count))
                                .size(12.0)
                                .color(if ink_ribbon_count > 0 {
                                    Color32::from_rgb(232, 188, 92)
                                } else {
                                    Color32::from_rgb(224, 72, 72)
                                }),
                        );
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(if is_save_mode {
                    "Seleziona uno slot per registrare i tuoi progressi con un Ink Ribbon (posizione, mappa, salute, munizioni e inventario)."
                } else {
                    "Seleziona un file salvato alla macchina da scrivere per riprendere esattamente da dove avevi lasciato."
                })
                .size(11.0)
                .color(Color32::from_rgb(162, 154, 156)),
            );
            ui.separator();
            ui.add_space(6.0);

            let mut clicked_load: Option<HorrorSaveSlot> = None;
            let mut clicked_save: Option<usize> = None;
            let mut clicked_delete: Option<usize> = None;

            egui::ScrollArea::vertical()
                .id_salt("re_typewriter_slots_scroll")
                .max_height((panel_h - 135.0).max(200.0))
                .show(ui, |ui| {
                    for idx in 0..MAX_SAVE_SLOTS {
                        let slot_opt = state.save_bank.slots.get(idx).and_then(|s| s.clone());
                        let is_occupied = slot_opt.is_some();

                        egui::Frame::none()
                            .fill(if is_occupied {
                                Color32::from_rgba_unmultiplied(28, 22, 26, 225)
                            } else {
                                Color32::from_rgba_unmultiplied(18, 17, 21, 180)
                            })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if is_occupied {
                                    Color32::from_rgb(112, 46, 52)
                                } else {
                                    Color32::from_rgb(52, 48, 56)
                                },
                            ))
                            .rounding(Rounding::same(4.0))
                            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [66.0, 28.0],
                                        egui::Label::new(
                                            RichText::new(format!("FILE {:02}", idx + 1))
                                                .strong()
                                                .size(13.0)
                                                .color(if is_occupied {
                                                    Color32::from_rgb(232, 92, 92)
                                                } else {
                                                    Color32::from_gray(115)
                                                }),
                                        ),
                                    );

                                    if let Some(ref slot) = slot_opt {
                                        let (st_lbl, st_col) = match slot.health_status() {
                                            HealthStatus::Fine => ("FINE", Color32::from_rgb(76, 214, 126)),
                                            HealthStatus::Caution => ("CAUTION", Color32::from_rgb(238, 186, 58)),
                                            HealthStatus::Danger => ("DANGER", Color32::from_rgb(232, 62, 62)),
                                            HealthStatus::Poison => ("POISON", Color32::from_rgb(186, 92, 232)),
                                        };
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(&slot.location_title).strong().size(13.0).color(Color32::WHITE));
                                                ui.add_space(6.0);
                                                ui.label(RichText::new(st_lbl).strong().size(10.5).color(st_col));
                                            });
                                            ui.label(
                                                RichText::new(format!(
                                                    "Salvataggio #{:02}  ·  Tempo {}  ·  9mm: {}  ·  {}",
                                                    slot.save_count,
                                                    slot.formatted_playtime(),
                                                    slot.ammo,
                                                    slot.timestamp
                                                ))
                                                .size(10.5)
                                                .color(Color32::from_rgb(168, 162, 166)),
                                            );
                                        });

                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui
                                                .small_button(RichText::new("🗑").color(Color32::from_rgb(210, 92, 92)))
                                                .on_hover_text("Elimina questo salvataggio")
                                                .clicked()
                                            {
                                                clicked_delete = Some(idx);
                                            }
                                            if is_save_mode {
                                                if ui
                                                    .add(
                                                        egui::Button::new(RichText::new("Sovrascrivi").color(Color32::WHITE))
                                                            .fill(Color32::from_rgb(156, 46, 52)),
                                                    )
                                                    .clicked()
                                                {
                                                    clicked_save = Some(idx);
                                                }
                                            } else if ui
                                                .add(
                                                    egui::Button::new(RichText::new("Carica").strong().color(Color32::WHITE))
                                                        .fill(Color32::from_rgb(164, 42, 48)),
                                                )
                                                .clicked()
                                            {
                                                clicked_load = Some(slot.clone());
                                            }
                                        });
                                    } else {
                                        ui.label(
                                            RichText::new("— SLOT VUOTO —")
                                                .size(12.0)
                                                .color(Color32::from_gray(105)),
                                        );
                                        if is_save_mode {
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(RichText::new("Salva Qui").strong().color(Color32::WHITE))
                                                            .fill(Color32::from_rgb(44, 128, 76)),
                                                    )
                                                    .clicked()
                                                {
                                                    clicked_save = Some(idx);
                                                }
                                            });
                                        }
                                    }
                                });
                            });
                        ui.add_space(4.0);
                    }
                });

            if let Some(slot) = clicked_load {
                state.begin_loading_slot(slot);
            } else if let Some(idx) = clicked_save {
                action = HorrorMenuAction::SaveToSlot(idx);
            } else if let Some(idx) = clicked_delete {
                action = HorrorMenuAction::DeleteSlot(idx);
            }
        });

    action
}

fn draw_options_screen(
    ui: &mut egui::Ui,
    rect: Rect,
    state: &mut HorrorMainMenuState,
) -> HorrorMenuAction {
    let mut action = HorrorMenuAction::None;

    if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
        state.screen = HorrorMenuScreen::Title;
        return HorrorMenuAction::None;
    }

    let panel_w = (rect.width() * 0.72).clamp(480.0, 760.0);
    let panel_h = (rect.height() * 0.78).clamp(380.0, 540.0);
    let panel_rect = Rect::from_center_size(rect.center(), Vec2::new(panel_w, panel_h));

    let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(panel_rect));
    egui::Frame::none()
        .fill(Color32::from_rgba_unmultiplied(13, 10, 13, 246))
        .stroke(Stroke::new(1.8_f32, Color32::from_rgb(148, 118, 76)))
        .rounding(Rounding::same(3.0))
        .inner_margin(egui::Margin::same(18.0))
        .show(&mut child_ui, |ui| {
            ui.set_min_size(Vec2::new(panel_w - 36.0, panel_h - 36.0));

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("OPZIONI DI GIOCO")
                        .size(18.0)
                        .strong()
                        .color(Color32::from_rgb(242, 232, 226)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new("← Indietro").color(Color32::WHITE))
                                .fill(Color32::from_rgb(56, 32, 36)),
                        )
                        .clicked()
                    {
                        state.screen = HorrorMenuScreen::Title;
                    }
                });
            });
            ui.add_space(8.0);

            // 3 Option Category Tabs
            ui.horizontal(|ui| {
                for (tab, lbl) in [
                    (HorrorOptionsTab::Audio, "🔊 Audio"),
                    (HorrorOptionsTab::Video, "🖥 Video e Risoluzione"),
                    (HorrorOptionsTab::Controls, "🎮 Controlli e Camera"),
                ] {
                    let active = state.options_tab == tab;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lbl)
                                    .color(if active {
                                        Color32::WHITE
                                    } else {
                                        Color32::from_gray(180)
                                    })
                                    .strong(),
                            )
                            .fill(if active {
                                Color32::from_rgb(154, 36, 42)
                            } else {
                                Color32::from_rgb(32, 28, 34)
                            }),
                        )
                        .clicked()
                    {
                        state.options_tab = tab;
                    }
                }
            });
            ui.separator();
            ui.add_space(10.0);

            egui::ScrollArea::vertical()
                .id_salt("re_options_scroll")
                .max_height((panel_h - 175.0).max(160.0))
                .show(ui, |ui| match state.options_tab {
                    HorrorOptionsTab::Audio => {
                        let vol_row = |ui: &mut egui::Ui, label: &str, val: &mut f32| {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [210.0, 22.0],
                                    egui::Label::new(
                                        RichText::new(label)
                                            .color(Color32::from_rgb(222, 216, 214)),
                                    ),
                                );
                                let mut pct = (*val * 100.0).round();
                                if ui
                                    .add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix("%"))
                                    .changed()
                                {
                                    *val = (pct / 100.0).clamp(0.0, 1.0);
                                }
                            });
                            ui.add_space(6.0);
                        };
                        vol_row(
                            ui,
                            "Volume Generale (Master)",
                            &mut state.options.master_volume,
                        );
                        vol_row(ui, "Volume Musica", &mut state.options.music_volume);
                        vol_row(
                            ui,
                            "Volume Effetti Sonori (SFX)",
                            &mut state.options.sfx_volume,
                        );
                        vol_row(
                            ui,
                            "Volume Atmosfera / Ambiente",
                            &mut state.options.ambient_volume,
                        );
                    }
                    HorrorOptionsTab::Video => {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [210.0, 22.0],
                                egui::Label::new(
                                    RichText::new("Risoluzione Schermo")
                                        .color(Color32::from_rgb(222, 216, 214)),
                                ),
                            );
                            if state.options.window_mode == WindowDisplayMode::Borderless {
                                ui.label("Risoluzione del monitor");
                            } else {
                                let [width, height] = &mut state.options.resolution;
                                ui.add(egui::DragValue::new(width).range(1..=u32::MAX));
                                ui.label("×");
                                ui.add(egui::DragValue::new(height).range(1..=u32::MAX));
                            }
                        });
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [210.0, 22.0],
                                egui::Label::new(
                                    RichText::new("Modalità Schermo")
                                        .color(Color32::from_rgb(222, 216, 214)),
                                ),
                            );
                            for mode in [
                                WindowDisplayMode::Windowed,
                                WindowDisplayMode::Borderless,
                                WindowDisplayMode::Fullscreen,
                            ] {
                                let sel = state.options.window_mode == mode;
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(mode.label_it())
                                                .small()
                                                .color(Color32::WHITE),
                                        )
                                        .fill(if sel {
                                            Color32::from_rgb(154, 36, 42)
                                        } else {
                                            Color32::from_rgb(38, 34, 40)
                                        }),
                                    )
                                    .clicked()
                                {
                                    state.options.window_mode = mode;
                                }
                            }
                        });
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [210.0, 22.0],
                                egui::Label::new(
                                    RichText::new("Qualità illuminazione globale")
                                        .color(Color32::from_rgb(222, 216, 214)),
                                ),
                            );
                            egui::ComboBox::from_id_salt("re_opt_quality")
                                .selected_text(state.options.quality_preset.label_it())
                                .show_ui(ui, |ui| {
                                    for q in [
                                        HorrorQualityPreset::Low,
                                        HorrorQualityPreset::Medium,
                                        HorrorQualityPreset::High,
                                        HorrorQualityPreset::Ultra,
                                    ] {
                                        ui.selectable_value(
                                            &mut state.options.quality_preset,
                                            q,
                                            q.label_it(),
                                        );
                                    }
                                });
                        });
                        ui.add_space(8.0);

                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [210.0, 22.0],
                                egui::Label::new(
                                    RichText::new("Luminosità (Esposizione)")
                                        .color(Color32::from_rgb(222, 216, 214)),
                                ),
                            );
                            ui.add(
                                egui::DragValue::new(&mut state.options.brightness)
                                    .speed(0.01)
                                    .range(0.0..=f32::MAX),
                            );
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [210.0, 22.0],
                                egui::Label::new(
                                    RichText::new("Vignetta Cinema Horror")
                                        .color(Color32::from_rgb(222, 216, 214)),
                                ),
                            );
                            ui.add(egui::Slider::new(
                                &mut state.options.vignette_intensity,
                                0.0..=1.0,
                            ));
                        });
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut state.options.vsync,
                            "Sincronizzazione verticale (VSync)",
                        )
                        .on_hover_text(
                            "Si applica quando la modalità di presentazione è automatica.",
                        );
                        ui.horizontal(|ui| {
                            ui.label("Limite FPS (0 = illimitato)");
                            ui.add(
                                egui::DragValue::new(&mut state.options.fps_cap)
                                    .range(0..=u32::MAX),
                            );
                        });
                        egui::Grid::new("horror_video_effect_controls").show(ui, |ui| {
                            super::panels::engine_settings_window::draw_video_effect_controls(
                                ui,
                                &mut state.options.video_effects,
                            );
                        });
                    }
                    HorrorOptionsTab::Controls => {
                        ui.checkbox(
                            &mut state.options.tank_controls,
                            "Tank Controls Classici (A/D ruota, W avanza — stile RE1/RE2)",
                        );
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut state.options.fixed_cameras,
                            "Telecamere Fisse Cinematografiche (Resident Evil)",
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [210.0, 22.0],
                                egui::Label::new(
                                    RichText::new("Sensibilità Mouse")
                                        .color(Color32::from_rgb(222, 216, 214)),
                                ),
                            );
                            ui.add(egui::Slider::new(
                                &mut state.options.mouse_sensitivity,
                                0.25..=2.5,
                            ));
                        });
                        ui.add_space(4.0);
                        ui.checkbox(&mut state.options.invert_y, "Inverti Asse Verticale (Y)");
                        ui.add_space(4.0);
                        ui.checkbox(
                            &mut state.options.subtitles,
                            "Mostra Sottotitoli e Suggerimenti Interazione",
                        );
                    }
                });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("✓ Applica e Salva")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(156, 38, 44)),
                    )
                    .clicked()
                {
                    action = HorrorMenuAction::ApplyOptions;
                }
                if ui.button("Ripristina Default").clicked() {
                    state.options = HorrorGameOptions::default();
                    action = HorrorMenuAction::ApplyOptions;
                }
            });
        });

    action
}

fn draw_loading_screen(
    p: &egui::Painter,
    rect: Rect,
    state: &mut HorrorMainMenuState,
    loading_tex: Option<&egui::TextureHandle>,
    dt: f32,
) -> HorrorMenuAction {
    state.loading_progress = (state.loading_progress + dt.clamp(0.0, 0.05) * 0.72).min(1.0);
    let t = state.anim_time;

    // 1. Pitch-black base
    p.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(4, 3, 5));

    // 2. Photorealistic Gothic Horror NanoBanana Loading Artwork (with dark Gothic procedural fallback)
    if let Some(tex) = loading_tex {
        // Slow ominous breathing zoom & faint candle/moonlight flicker
        let zoom = 1.016 + 0.016 * (t * 0.38).sin();
        let drift = Vec2::new((t * 0.18).sin() * 4.0, (t * 0.24).cos() * 3.0);
        let img_r = Rect::from_center_size(rect.center() + drift, rect.size() * zoom);
        let flicker =
            (214.0 + 14.0 * (t * 2.7).sin() + 8.0 * (t * 6.3).cos()).clamp(185.0, 238.0) as u8;
        p.image(
            tex.id(),
            img_r,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(
                flicker,
                (flicker as f32 * 0.94) as u8,
                (flicker as f32 * 0.91) as u8,
                240,
            ),
        );
    } else {
        // Dark Gothic procedural mist & pointed cathedral arch silhouette fallback
        let c = rect.center();
        for i in 0..7 {
            let f = i as f32 / 7.0;
            let rad = rect.height() * (0.48 - f * 0.05);
            let drift_x = (t * 0.25 + f * 3.1).sin() * 28.0;
            p.circle_filled(
                Pos2::new(c.x + drift_x, c.y + rect.height() * 0.08),
                rad,
                Color32::from_rgba_unmultiplied(28, 22, 26, (22.0 * (1.0 - f)) as u8),
            );
        }
        let arch_w = (rect.width() * 0.26).clamp(180.0, 340.0);
        let arch_h = (rect.height() * 0.62).clamp(260.0, 520.0);
        let arch_r = Rect::from_center_size(c, Vec2::new(arch_w, arch_h));
        p.rect_stroke(
            arch_r,
            Rounding::same(arch_w * 0.45),
            Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(92, 76, 56, 70)),
        );
    }

    // 3. Deep Gothic obsidian vignette around all four borders
    let side_w = rect.width() * 0.20;
    let vert_h = rect.height() * 0.22;
    for step in 0..5 {
        let f = step as f32 / 5.0;
        let alpha = (210.0 * (1.0 - f * 0.72)) as u8;
        let ws = side_w * (1.0 - f * 0.74);
        let hs = vert_h * (1.0 - f * 0.74);
        p.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.left() + ws, rect.bottom())),
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
        p.rect_filled(
            Rect::from_min_max(Pos2::new(rect.right() - ws, rect.top()), rect.max),
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
        p.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + hs)),
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
        p.rect_filled(
            Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - hs), rect.max),
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
        );
    }

    // 4. Tarnished Antique-Bronze Gothic Ornamental Frame & Corner Filigree
    let outer_frame = rect.shrink(14.0);
    let inner_frame = rect.shrink(20.0);
    let bronze_dim = Color32::from_rgba_unmultiplied(116, 94, 68, 120);
    let bronze_hi = Color32::from_rgba_unmultiplied(168, 138, 96, 175);
    p.rect_stroke(
        outer_frame,
        Rounding::ZERO,
        Stroke::new(1.0_f32, bronze_dim),
    );
    p.rect_stroke(
        inner_frame,
        Rounding::ZERO,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(72, 24, 28, 115)),
    );
    let arm = 22.0_f32;
    for (corner, dx, dy) in [
        (outer_frame.left_top(), 1.0_f32, 1.0_f32),
        (outer_frame.right_top(), -1.0_f32, 1.0_f32),
        (outer_frame.left_bottom(), 1.0_f32, -1.0_f32),
        (outer_frame.right_bottom(), -1.0_f32, -1.0_f32),
    ] {
        p.line_segment(
            [corner, corner + Vec2::new(dx * arm, 0.0)],
            Stroke::new(2.0_f32, bronze_hi),
        );
        p.line_segment(
            [corner, corner + Vec2::new(0.0, dy * arm)],
            Stroke::new(2.0_f32, bronze_hi),
        );
        let dia = corner + Vec2::new(dx * 8.0, dy * 8.0);
        p.circle_filled(dia, 2.2, Color32::from_rgba_unmultiplied(156, 36, 42, 190));
    }

    // 5. Pure Gothic Horror Loading Emblem (Bottom-Right — ZERO room name, ZERO quotes, ZERO clutter!)
    let spin_c = Pos2::new(inner_frame.right() - 44.0, inner_frame.bottom() - 44.0);
    let r = 20.0_f32;
    p.circle_stroke(spin_c, r + 4.0, Stroke::new(1.0_f32, bronze_dim));
    p.circle_stroke(
        spin_c,
        r * 0.58,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(142, 34, 38, 150)),
    );
    for k in 0..8 {
        let a = t * 1.65 + (k as f32 / 8.0) * std::f32::consts::TAU;
        let a2 = a + 0.18;
        let col = if k % 2 == 0 {
            Color32::from_rgba_unmultiplied(178, 34, 40, 225)
        } else {
            Color32::from_rgba_unmultiplied(186, 162, 128, 210)
        };
        let p0 = spin_c + Vec2::new(a.cos() * (r * 0.28), a.sin() * (r * 0.28));
        let p1 = spin_c + Vec2::new(a.cos() * (r * 0.96), a.sin() * (r * 0.96));
        let p2 = spin_c + Vec2::new(a2.cos() * (r * 0.96), a2.sin() * (r * 0.96));
        p.add(egui::Shape::convex_polygon(
            vec![p0, p1, p2],
            col,
            Stroke::NONE,
        ));
    }
    p.circle_filled(spin_c, 4.5, Color32::from_rgb(10, 8, 10));
    p.circle_stroke(spin_c, 4.5, Stroke::new(1.0_f32, bronze_hi));

    // Ultra-thin dried-blood & antique-bronze progress hairline along the bottom gothic border
    let bar_rect = Rect::from_min_max(
        Pos2::new(inner_frame.left() + 18.0, inner_frame.bottom() - 10.0),
        Pos2::new(inner_frame.right() - 86.0, inner_frame.bottom() - 7.0),
    );
    p.rect_filled(
        bar_rect,
        Rounding::same(1.5),
        Color32::from_rgba_unmultiplied(24, 18, 20, 195),
    );
    let fill_w = bar_rect.width() * state.loading_progress;
    let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
    p.rect_filled(
        fill_rect,
        Rounding::same(1.5),
        Color32::from_rgb(154, 28, 34),
    );
    if fill_w > 4.0 {
        p.circle_filled(
            Pos2::new(fill_rect.right(), fill_rect.center().y),
            2.5,
            bronze_hi,
        );
    }

    // Smooth fade-to-black in the final 15% of loading so the transition into the cutscene is seamless
    if state.loading_progress > 0.85 {
        let fade = ((state.loading_progress - 0.85) / 0.15).clamp(0.0, 1.0);
        p.rect_filled(
            rect,
            Rounding::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, (fade * 255.0) as u8),
        );
    }

    if state.loading_progress >= 1.0 {
        if let Some(target) = state.pending_target.take() {
            state.screen = HorrorMenuScreen::Hidden;
            return match target {
                PendingLoadTarget::NewGame { target_map } => {
                    HorrorMenuAction::ExecuteNewGame { target_map }
                }
                PendingLoadTarget::LoadSaveSlot(slot) => HorrorMenuAction::ExecuteLoadSlot(slot),
            };
        }
    }

    HorrorMenuAction::None
}

// ─── EditorApp Integration (Save/Load Persistence, Map Teleport & Live Options) ───

impl crate::EditorApp {
    pub(crate) fn horror_saves_path(&self) -> std::path::PathBuf {
        self.current_project.saved_dir().join("horror_saves.json")
    }

    pub(crate) fn horror_options_path(&self) -> std::path::PathBuf {
        self.current_project.saved_dir().join("game_options.json")
    }

    /// Loads this project's isolated Resident Evil save bank & game options from `Saved/`.
    pub(crate) fn load_horror_saves_and_options(&mut self) {
        self.horror_main_menu.save_bank = HorrorSaveBank::load_from_file(&self.horror_saves_path());
        self.horror_main_menu.options =
            HorrorGameOptions::load_from_file(&self.horror_options_path());
    }

    pub(crate) fn sync_horror_video_options(&mut self) {
        let settings = &self.engine_settings;
        let options = &mut self.horror_main_menu.options;
        options.quality_preset = settings.gi_quality.into();
        options.video_effects = settings.video_effects;
        options.vsync = settings.frame_pacing.vsync;
        options.fps_cap = settings.frame_pacing.fps_cap;
        options.brightness = settings.exposure;
        options.vignette_intensity = settings.vignette;
    }

    pub(crate) fn restore_horror_window_for_play(&mut self) {
        // Never hijack the Editor's OS window into Exclusive/Borderless Fullscreen during PIE!
        // `window_mode` and `resolution` are persisted in `game_options.json` for Standalone builds.
        self.sync_horror_video_options();
    }

    /// Returns the designated gameplay start map:
    /// 1. `WBP_MainMenu` / `BP_MainMenuController` (`StartMapName`)
    /// 2. `BP_HorrorGameMode` (`StartLevelName`)
    /// 3. Project `Content/Maps/*.scene.json` (preferring `HotelRoom_204`, skipping `MainMenu`)
    /// 4. Fallback to active level name.
    pub(crate) fn resolve_horror_start_map_name(&self) -> String {
        let is_valid_dest =
            |s: &str| -> bool { !s.is_empty() && !s.eq_ignore_ascii_case("MainMenu") };
        let extract_open_level = |g: &engine_scripting::BlueprintGraph| -> Option<String> {
            let find_in_nodes = |bg: &engine_scripting::BlueprintGraph| -> Option<String> {
                bg.nodes.values().find_map(|n| match &n.kind {
                    engine_scripting::BlueprintNodeKind::OpenLevelTravel { level_name, .. }
                    | engine_scripting::BlueprintNodeKind::OpenLevel { level_name }
                        if is_valid_dest(level_name.trim()) =>
                    {
                        Some(level_name.trim().to_string())
                    }
                    _ => None,
                })
            };
            g.functions
                .iter()
                .find(|f| f.name == "ExecuteNewGameAndCutscene")
                .and_then(|f| find_in_nodes(&f.graph))
                .or_else(|| find_in_nodes(g))
        };
        // 1. Check explicit `Open Level` node inside `BP_MainMenuController` / `WBP_MainMenu` / `BP_MainMenu`!
        {
            let bps = self.blueprints.read();
            for bp_name in ["BP_MainMenuController", "BP_MainMenu"] {
                if let Some(g) = bps.graphs.get(bp_name) {
                    if let Some(lvl) = extract_open_level(g) {
                        return lvl;
                    }
                }
            }
            if let Some(s) = bps
                .graphs
                .get("BP_MainMenu")
                .and_then(|g| g.var_defs.iter().find(|v| v.name == "StartMapName"))
                .and_then(|v| v.default_value.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| is_valid_dest(s))
            {
                return s;
            }
        }
        if let Some(wg) = self.widget_graphs.get("WBP_MainMenu") {
            if let Some(lvl) = extract_open_level(wg) {
                return lvl;
            }
        }
        if let Some(wbp_start) = self
            .widget_graphs
            .get("WBP_MainMenu")
            .and_then(|g| g.var_defs.iter().find(|v| v.name == "StartMapName"))
            .and_then(|v| v.default_value.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| is_valid_dest(s))
        {
            return wbp_start;
        }
        let bp_start = {
            let bps = self.blueprints.read();
            bps.graphs
                .get("BP_MainMenuController")
                .and_then(|g| g.var_defs.iter().find(|v| v.name == "StartMapName"))
                .or_else(|| {
                    bps.graphs
                        .get("BP_HorrorGameMode")
                        .and_then(|g| g.var_defs.iter().find(|v| v.name == "StartLevelName"))
                })
                .and_then(|v| v.default_value.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| is_valid_dest(s))
        };
        if let Some(s) = bp_start {
            return s;
        }
        // Discover real gameplay `.scene.json` maps in `Content/SurvivalHorror/Maps/` and `Content/Maps/` (excluding MainMenu!)
        let mut candidates: Vec<String> = Vec::new();
        for maps_dir in [
            self.current_project
                .content_dir()
                .join("SurvivalHorror")
                .join("Maps"),
            self.current_project.content_dir().join("Maps"),
        ] {
            if let Ok(rd) = std::fs::read_dir(&maps_dir) {
                for e in rd.flatten() {
                    let fname = e.file_name().to_string_lossy().to_string();
                    if let Some(stem) = fname.strip_suffix(".scene.json") {
                        if is_valid_dest(stem)
                            && !candidates.iter().any(|c| c.eq_ignore_ascii_case(stem))
                        {
                            candidates.push(stem.to_string());
                        }
                    }
                }
            }
        }
        candidates.sort();
        if let Some(hotel) = candidates
            .iter()
            .find(|c| c.eq_ignore_ascii_case("HotelRoom_204"))
        {
            return hotel.clone();
        }
        if let Some(first) = candidates.into_iter().next() {
            return first;
        }
        self.ctx.world.read().level_name.clone()
    }

    /// Counts how many Ink Ribbons the player currently carries in `RemakeInventory`.
    pub(crate) fn count_ink_ribbons(&self) -> u32 {
        self.remake_inventory
            .slots
            .iter()
            .flatten()
            .filter(|it| it.kind == plugin_survival_horror::RemakeItemKind::InkRibbon)
            .map(|it| it.quantity)
            .sum()
    }

    /// Applies explicitly selected game options to the active renderer and settings.
    fn apply_horror_game_options(&mut self) {
        let opt = self.horror_main_menu.options.clone();
        self.engine_settings.exposure = opt.brightness.max(0.0);
        self.engine_settings.vignette = opt.vignette_intensity.clamp(0.0, 1.0);
        self.engine_settings.video_effects = opt.video_effects;
        self.engine_settings.frame_pacing.vsync = opt.vsync;
        self.engine_settings.frame_pacing.fps_cap = opt.fps_cap;
        self.engine_settings.gi_quality = opt.quality_preset.into();
        self.apply_horror_controls();

        if let Some(r) = self.renderer.as_mut() {
            r.settings.exposure = self.engine_settings.exposure;
            r.settings.vignette = self.engine_settings.vignette;
            r.settings.apply_video_effects(&opt.video_effects);
            r.settings.gi_quality = self.engine_settings.gi_quality;
        }
    }

    pub(crate) fn apply_horror_controls(&mut self) {
        let options = &self.horror_main_menu.options;
        self.engine_settings.mouse_sensitivity = options.mouse_sensitivity.clamp(0.25, 2.5);
        self.engine_settings.invert_y = options.invert_y;
        self.re_fixed_camera_mode = options.fixed_cameras;
        let desired_mode = if options.tank_controls {
            engine_core::settings::MovementMode::Tank
        } else {
            engine_core::settings::MovementMode::Modern
        };
        self.engine_settings.movement_mode = desired_mode;
        self.player_ctrl.movement_mode = desired_mode;
        self.player_ctrl.scheme = if options.tank_controls {
            engine_gameplay::player_controller::ControlScheme::TankSurvivalHorror
        } else {
            engine_gameplay::player_controller::ControlScheme::ThirdPerson
        };
        self.player_ctrl.mouse_sensitivity = self.engine_settings.mouse_sensitivity;
        self.player_ctrl.invert_y = options.invert_y;
    }

    fn apply_horror_window_options(&self) -> Result<(), String> {
        // Play-In-Editor runs inside the Editor viewport and must never hide the OS title bar
        // or taskbar by putting the Editor window into fullscreen. Resolution and window mode
        // are saved in `game_options.json` and applied by the Standalone runtime.
        Ok(())
    }

    /// Dispatches any action emitted by the Resident Evil Main Menu, Loading Screen,
    /// Typewriter Save/Load Bank, or Options Panel.
    pub(crate) fn handle_horror_menu_action(&mut self, action: HorrorMenuAction) {
        match action {
            HorrorMenuAction::None => {}
            HorrorMenuAction::ExecuteNewGame { target_map } => {
                // Ensure Hotel Room 3D assets are registered if starting in HotelRoom_204
                crate::templates::hotel_room::register_hotel_room_assets(&self.ctx);
                // If target_map is another real `.scene.json` in this project's Content/, travel to it!
                let cur_lvl = self.ctx.world.read().level_name.clone();
                if !target_map.is_empty() && !target_map.eq_ignore_ascii_case(&cur_lvl) {
                    let content_dir = self.current_project.content_dir();
                    let resolved =
                        engine_core::level_streaming::LevelStreamingManager::resolve_level_file(
                            &content_dir,
                            &target_map,
                        )
                        .or_else(|| {
                            let sh = content_dir
                                .join("SurvivalHorror")
                                .join("Maps")
                                .join(format!("{}.scene.json", target_map));
                            if sh.is_file() {
                                return Some(sh);
                            }
                            let direct = content_dir
                                .join("Maps")
                                .join(format!("{}.scene.json", target_map));
                            direct.is_file().then_some(direct)
                        });
                    if let Some(lp) = resolved {
                        self.open_project_level(&lp);
                        self.player_ctrl
                            .apply_engine_settings(&self.engine_settings);
                        self.invalidate_collision_cache();
                    }
                }
                self.pie_active = true;
                let active_lvl = self.ctx.world.read().level_name.clone();
                let is_hotel_intro = active_lvl.eq_ignore_ascii_case("HotelRoom_204")
                    || target_map.eq_ignore_ascii_case("HotelRoom_204");

                // Reset fresh survival horror run state at PlayerStart
                self.player_hp = 100.0;
                if is_hotel_intro {
                    // Protagonist starts with NOTHING in inventory except a single Photo of a person!
                    self.horror_ammo = 0;
                    self.horror_pistol_equipped = false;
                    self.remake_inventory =
                        plugin_survival_horror::RemakeInventory::hotel_intro_loadout();
                } else {
                    self.horror_ammo = 12;
                    self.horror_pistol_equipped = true;
                    self.remake_inventory =
                        plugin_survival_horror::RemakeInventory::default_mansion_loadout();
                    self.remake_inventory.slots[5] = None;
                    self.remake_inventory.slots[7] = None;
                    self.remake_inventory.equipped_weapon_slot = Some(0);
                }
                self.horror_main_menu.session_playtime_secs = 0.0;
                self.horror_main_menu.close();
                self.horror_intro_cutscene.reset_session();
                self.active_widget_name = "WBP_MainHUD".into();
                self.show_hud_overlay = !self.horror_weapon_enabled;
                self.enter_pie_at_player_start();
                // Preserve the selected movement mode after the character profile is initialized.
                self.apply_horror_controls();
                // Ensure menu stays closed after re-entering at PlayerStart
                self.horror_main_menu.close();

                if is_hotel_intro {
                    // Hide pistol (protagonist has no weapon yet)
                    let mut w = self.ctx.world.write();
                    if let Some(pid) = w.find_by_name("Remy_Pistol").map(|e| e.id) {
                        if let Some(pe) = w.get_mut(pid) {
                            pe.active = false;
                        }
                    }
                    drop(w);
                }

                // Cutscene plays automatically ONLY if an active `CutsceneActor` with `auto_play == true` is placed in the scene
                // and wasn't already started by `enter_pie_at_player_start()`.
                if self.horror_intro_cutscene.active {
                    self.re_fixed_camera_mode = false;
                    self.set_pie_mouse_capture(false);
                } else {
                    let auto_cutscene = self
                        .ctx
                        .world
                        .read()
                        .entities
                        .values()
                        .find(|e| {
                            e.active && e.cutscene.as_ref().map(|c| c.auto_play).unwrap_or(false)
                        })
                        .and_then(|e| e.cutscene.clone());

                    if let Some(cs) = auto_cutscene {
                        if self.horror_intro_cutscene.start_from_component(
                            &cs,
                            self.player_ctrl.position,
                            self.player_ctrl.yaw,
                        ) {
                            self.re_fixed_camera_mode = false;
                            self.scene_cam_director.reset();
                            self.set_pie_mouse_capture(false);
                        } else {
                            self.set_pie_mouse_capture(true);
                        }
                    } else {
                        self.set_pie_mouse_capture(true);
                        self.show_toast(format!("▶ Nuova Partita avviata — {}", active_lvl));
                    }
                }
            }
            HorrorMenuAction::ExecuteLoadSlot(slot) => {
                // Travel to saved level if different from currently open level
                let cur_lvl = self.ctx.world.read().level_name.clone();
                if !slot.level_name.is_empty() && !slot.level_name.eq_ignore_ascii_case(&cur_lvl) {
                    let content_dir = self.current_project.content_dir();
                    let target_path = slot
                        .level_file
                        .as_deref()
                        .map(|rel| content_dir.join(rel))
                        .filter(|p| p.exists())
                        .or_else(|| {
                            engine_core::level_streaming::LevelStreamingManager::resolve_level_file(
                                &content_dir,
                                &slot.level_name,
                            )
                        });
                    if let Some(lp) = target_path {
                        self.open_project_level(&lp);
                    }
                }
                // Restore exact saved survivor state!
                self.player_hp = slot.player_hp.clamp(1.0, 100.0);
                self.horror_ammo = slot.ammo;
                self.horror_pistol_equipped = slot.pistol_equipped;
                self.remake_inventory = slot.inventory.clone();
                self.horror_main_menu.session_playtime_secs = slot.playtime_secs as f32;
                let saved_pos = glam::Vec3::from_array(slot.player_position);
                self.player_ctrl.position = saved_pos;
                self.player_ctrl.yaw = slot.player_yaw;
                self.player_ctrl.velocity_y = 0.0;
                self.egui_ctx.data_mut(|d| {
                    d.insert_temp(
                        egui::Id::new("ue5_horror_flashlight_on"),
                        slot.flashlight_on,
                    );
                });
                {
                    let mut w = self.ctx.world.write();
                    if let Some(pid) = w.find_by_name("Remy_Player").map(|e| e.id) {
                        if let Some(pe) = w.get_mut(pid) {
                            pe.transform.position = saved_pos;
                            pe.transform.rotation = self.player_ctrl.rotation();
                        }
                    }
                    if let Some(pid) = w.find_by_name("Remy_Pistol").map(|e| e.id) {
                        if let Some(pe) = w.get_mut(pid) {
                            pe.active = slot.pistol_equipped;
                        }
                    }
                }
                self.set_player_visible_in_world(true);
                self.horror_main_menu.close();
                self.active_widget_name = "WBP_MainHUD".into();
                self.show_hud_overlay = true;
                self.set_pie_mouse_capture(true);
                self.show_toast(format!(
                    "✓ Caricato FILE {:02} — {} ({})",
                    slot.slot_index + 1,
                    slot.location_title,
                    slot.formatted_playtime()
                ));
            }
            HorrorMenuAction::SaveToSlot(slot_idx) => {
                let used_ribbon = self
                    .remake_inventory
                    .consume_one(plugin_survival_horror::RemakeItemKind::InkRibbon);
                let lvl_name = self.ctx.world.read().level_name.clone();
                let rel_file = self
                    .active_level_path
                    .as_ref()
                    .and_then(|p| p.strip_prefix(self.current_project.content_dir()).ok())
                    .map(|p| p.to_string_lossy().replace('\\', "/"));
                let fl_on = self.egui_ctx.data(|d| {
                    d.get_temp::<bool>(egui::Id::new("ue5_horror_flashlight_on"))
                        .unwrap_or(true)
                });
                let secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let hh = (secs / 3600) % 24;
                let mm = (secs / 60) % 60;
                let slot = HorrorSaveSlot {
                    slot_index: slot_idx,
                    save_count: self.horror_main_menu.save_bank.total_saves + 1,
                    location_title: lvl_name.replace('_', " "),
                    level_name: lvl_name,
                    level_file: rel_file,
                    player_position: self.player_ctrl.position.to_array(),
                    player_yaw: self.player_ctrl.yaw,
                    player_hp: self.player_hp,
                    ammo: self.horror_ammo,
                    pistol_equipped: self.horror_pistol_equipped,
                    flashlight_on: fl_on,
                    inventory: self.remake_inventory.clone(),
                    playtime_secs: self.horror_main_menu.session_playtime_secs as u64,
                    timestamp: format!("UTC {:02}:{:02}", hh, mm),
                    difficulty: "SURVIVAL".into(),
                };
                self.horror_main_menu.save_bank.write_slot(slot_idx, slot);
                let _ = self
                    .horror_main_menu
                    .save_bank
                    .save_to_file(&self.horror_saves_path());
                self.audio_mixer
                    .play_surface_impact(engine_core::material::PhysicalSurfaceType::Metal);
                self.horror_main_menu.set_banner(if used_ribbon {
                    format!(
                        "✓ Salvato su FILE {:02} (Consumato 1 Ink Ribbon)",
                        slot_idx + 1
                    )
                } else {
                    format!("✓ Salvato su FILE {:02} (Salvataggio rapido)", slot_idx + 1)
                });
            }
            HorrorMenuAction::DeleteSlot(slot_idx) => {
                if self.horror_main_menu.save_bank.delete_slot(slot_idx) {
                    let _ = self
                        .horror_main_menu
                        .save_bank
                        .save_to_file(&self.horror_saves_path());
                    self.horror_main_menu
                        .set_banner(format!("🗑 Eliminato FILE {:02}", slot_idx + 1));
                }
            }
            HorrorMenuAction::OpenOptions => self.sync_horror_video_options(),
            HorrorMenuAction::ApplyOptions => {
                if let Err(message) = self.apply_horror_window_options() {
                    self.horror_main_menu.set_banner(message);
                    return;
                }
                self.apply_horror_game_options();
                let settings_path = self
                    .current_project
                    .saved_dir()
                    .join("engine_settings.json");
                let save = self
                    .engine_settings
                    .save_to_file(&settings_path)
                    .and_then(|_| {
                        self.horror_main_menu
                            .options
                            .save_to_file(&self.horror_options_path())
                            .map_err(Into::into)
                    });
                match save {
                    Ok(()) => self
                        .horror_main_menu
                        .set_banner("✓ Opzioni applicate e salvate"),
                    Err(error) => self.horror_main_menu.set_banner(format!(
                        "Opzioni applicate. Salvataggio non riuscito: {error}"
                    )),
                }
            }
            HorrorMenuAction::ResumeGameplay => {
                self.horror_main_menu.close();
                if self.pie_active {
                    self.set_pie_mouse_capture(true);
                }
            }
            HorrorMenuAction::ExitToEditor => {
                self.horror_main_menu.close();
                self.pie_active = false;
                self.show_hud_overlay = false;
                self.active_widget_name = "WBP_MainHUD".into();
                self.set_pie_mouse_capture(false);
                self.exit_pie_restore_player_start();
            }
        }
    }
}
