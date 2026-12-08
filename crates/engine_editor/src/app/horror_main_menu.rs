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
    ExecuteNewGame { target_map: String },
    /// Loading screen finished: load exact map, transform, HP, ammo & inventory from slot.
    ExecuteLoadSlot(HorrorSaveSlot),
    /// User chose a slot in Save Mode (Typewriter / `[F5]`): write current state to `slot_index`.
    SaveToSlot(usize),
    /// User deleted a save slot from the bank.
    DeleteSlot(usize),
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
        self.loading_quote = "«La porta si chiude alle tue spalle. Ogni proiettile conta...»".into();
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

/// Builds an editable `WBP_MainMenu` Widget Blueprint tree for `Content/SurvivalHorror/UI/`
/// so users can also inspect or customize the Main Menu inside the UMG Designer.
pub fn build_horror_main_menu_widget_blueprint(project_title: &str) -> UiTree {
    let mut tree = UiTree::new();

    let mut bg = Widget::new(
        "RE_MainMenu_Backdrop",
        WidgetKind::Panel { title: None },
        UiRect { x: 0.0, y: 0.0, width: 1280.0, height: 720.0 },
    )
    .with_anchor(Anchor::Center)
    .with_z(70);
    bg.style.background = UiColor::rgba(0.03, 0.02, 0.03, 0.94);
    bg.style.border_color = UiColor::rgba(0.42, 0.08, 0.10, 0.85);
    bg.style.border_width = 1.5;
    let bg_id = tree.add_root(bg);

    let title = Widget::new(
        "RE_TitleText",
        WidgetKind::Text {
            content: project_title.replace('_', " ").to_uppercase(),
            font_size: 46.0,
            color: UiColor::rgba(0.92, 0.88, 0.86, 1.0),
        },
        UiRect { x: 72.0, y: 96.0, width: 620.0, height: 64.0 },
    )
    .with_anchor(Anchor::TopLeft)
    .with_z(72);
    tree.add_child(bg_id, title);

    let buttons = [
        ("Btn_NewGame", "NUOVA PARTITA", "menu.new_game", 260.0),
        ("Btn_LoadGame", "CARICA PARTITA", "menu.load_game", 322.0),
        ("Btn_Options", "OPZIONI", "menu.options", 384.0),
        ("Btn_Exit", "ESCI", "menu.exit", 446.0),
    ];
    for (name, label, hook, y) in buttons {
        let mut b = Widget::new(
            name,
            WidgetKind::Button {
                label: label.into(),
                on_click_hook: hook.into(),
            },
            UiRect { x: 72.0, y, width: 290.0, height: 44.0 },
        )
        .with_anchor(Anchor::TopLeft)
        .with_z(72);
        b.style.background = UiColor::rgba(0.10, 0.04, 0.05, 0.88);
        b.style.border_color = UiColor::rgba(0.58, 0.12, 0.14, 0.95);
        b.style.border_width = 1.2;
        b.style.corner_radius = 3.0;
        tree.add_child(bg_id, b);
    }

    tree
}

/// Renders the full-viewport Resident Evil–style Main Menu, Loading Screen, Typewriter Save/Load,
/// and Options Panel directly inside `vp_rect`.
pub fn draw_horror_main_menu(
    ui_ctx: &egui::Context,
    vp_rect: Rect,
    state: &mut HorrorMainMenuState,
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

    // Request continuous repaint for smooth drifting fog, pulsing ember glow & loading spinner
    ui_ctx.request_repaint();

    egui::Area::new(egui::Id::new("re_horror_main_menu_fullscreen"))
        .fixed_pos(vp_rect.min)
        .order(egui::Order::Foreground)
        .show(ui_ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vp_rect.size(), Sense::click());
            let p = ui.painter_at(rect);

            // 1. EVOCATIVE GOTHIC HORROR BACKDROP (Procedural Fog, Crimson Glow, Pillars, Dust & Lightning)
            paint_evocative_horror_backdrop(&p, rect, state.anim_time, state.screen == HorrorMenuScreen::Loading);

            // 2. SCREEN CONTENT
            match state.screen {
                HorrorMenuScreen::Hidden => {}
                HorrorMenuScreen::Title => {
                    action = draw_title_screen(ui, &p, rect, state, project_name, start_map_name);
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
                    action = draw_loading_screen(&p, rect, state, dt);
                }
            }

            // 3. SUBTLE STATUS BANNER (e.g. "Partita salvata su File 01", "Opzioni salvate")
            if let Some((ref msg, _)) = state.status_banner {
                let banner_rect = Rect::from_center_size(
                    Pos2::new(rect.center().x, rect.bottom() - 42.0),
                    Vec2::new((msg.len() as f32 * 7.2 + 36.0).clamp(220.0, 520.0), 30.0),
                );
                p.rect_filled(banner_rect, Rounding::same(3.0), Color32::from_rgba_unmultiplied(28, 12, 14, 238));
                p.rect_stroke(banner_rect, Rounding::same(3.0), Stroke::new(1.2_f32, Color32::from_rgb(196, 52, 58)));
                p.text(
                    banner_rect.center(),
                    Align2::CENTER_CENTER,
                    msg,
                    FontId::proportional(12.5),
                    Color32::from_rgb(242, 232, 224),
                );
            }
        });

    action
}

fn paint_evocative_horror_backdrop(p: &egui::Painter, rect: Rect, t: f32, is_loading: bool) {
    // Deep obsidian base
    p.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(7, 6, 8));

    // Subtle vertical dark crimson-to-black atmospheric bands
    let steps = 18;
    for i in 0..steps {
        let f0 = i as f32 / steps as f32;
        let f1 = (i + 1) as f32 / steps as f32;
        let r = Rect::from_min_max(
            Pos2::new(rect.left(), rect.top() + rect.height() * f0),
            Pos2::new(rect.right(), rect.top() + rect.height() * f1 + 1.0),
        );
        let red_glow = if is_loading {
            (1.0 - (f0 - 0.5).abs() * 2.0).max(0.0) * 14.0
        } else {
            (1.0 - f0) * 18.0 + (f0 * std::f32::consts::PI).sin() * 12.0
        };
        let col = Color32::from_rgb((7.0 + red_glow) as u8, (5.0 + red_glow * 0.28) as u8, (8.0 + red_glow * 0.35) as u8);
        p.rect_filled(r, Rounding::ZERO, col);
    }

    // Slow pulsing crimson moon + Gothic pointed-arch cathedral windows on the right side
    if !is_loading {
        let pulse = 0.86 + 0.14 * (t * 0.85).sin();
        let moon_c = Pos2::new(rect.right() - rect.width() * 0.25, rect.top() + rect.height() * 0.34);
        let max_r = rect.height() * 0.44;
        for (mul, alpha) in [(1.0_f32, 16u8), (0.68, 26), (0.42, 40), (0.20, 62)] {
            p.circle_filled(
                moon_c,
                max_r * mul * pulse,
                Color32::from_rgba_unmultiplied(154, 24, 30, alpha),
            );
        }

        // Diagonal pale moonlight shafts streaming from the gothic windows
        for shaft in 0..2 {
            let sx = rect.right() - rect.width() * (0.16 + shaft as f32 * 0.16);
            let shaft_poly = vec![
                Pos2::new(sx - 28.0, rect.top() + rect.height() * 0.14),
                Pos2::new(sx + 34.0, rect.top() + rect.height() * 0.14),
                Pos2::new(sx - 135.0, rect.bottom()),
                Pos2::new(sx - 215.0, rect.bottom()),
            ];
            p.add(egui::Shape::convex_polygon(
                shaft_poly,
                Color32::from_rgba_unmultiplied(158, 174, 206, 9),
                Stroke::NONE,
            ));
        }

        // Gothic pointed-arch window tracery & stone pillars on the right
        let stone_col = Color32::from_rgba_unmultiplied(9, 8, 11, 220);
        let mullion_col = Color32::from_rgba_unmultiplied(54, 42, 34, 150);
        for k in 0..3 {
            let wx = rect.right() - rect.width() * (0.12 + k as f32 * 0.14);
            let ww = rect.width() * 0.085;
            let wy0 = rect.top() + rect.height() * 0.16;
            let wy1 = rect.bottom() - rect.height() * 0.12;
            // Stone pillar between windows
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(wx - ww * 0.72, rect.top()),
                    Pos2::new(wx - ww * 0.44, rect.bottom()),
                ),
                Rounding::ZERO,
                stone_col,
            );
            // Gothic pointed arch outline + vertical/horizontal mullions
            let arch_top = Pos2::new(wx, wy0 - ww * 0.55);
            p.line_segment([Pos2::new(wx - ww * 0.42, wy0), arch_top], Stroke::new(1.5_f32, mullion_col));
            p.line_segment([Pos2::new(wx + ww * 0.42, wy0), arch_top], Stroke::new(1.5_f32, mullion_col));
            p.line_segment([Pos2::new(wx, wy0 - ww * 0.48), Pos2::new(wx, wy1)], Stroke::new(1.1_f32, mullion_col));
            p.line_segment([Pos2::new(wx - ww * 0.42, (wy0 + wy1) * 0.5), Pos2::new(wx + ww * 0.42, (wy0 + wy1) * 0.5)], Stroke::new(1.1_f32, mullion_col));
            p.circle_stroke(Pos2::new(wx, wy0 - ww * 0.16), ww * 0.14, Stroke::new(1.1_f32, mullion_col));
        }

        // Warm flickering antique candle glow in lower-right corner
        let flicker = 0.88 + 0.12 * (t * 6.7).sin() * (t * 11.3).cos();
        let candle_c = Pos2::new(rect.right() - 78.0, rect.bottom() - 88.0);
        p.circle_filled(candle_c, 96.0 * flicker, Color32::from_rgba_unmultiplied(212, 118, 42, 18));
        p.circle_filled(candle_c, 34.0 * flicker, Color32::from_rgba_unmultiplied(245, 164, 68, 28));
    }

    // Layered slowly drifting fog ribbons
    for layer in 0..4 {
        let speed = 14.0 + layer as f32 * 8.0;
        let phase = (t * speed + layer as f32 * 180.0) % (rect.width() + 420.0);
        let fx = rect.left() - 210.0 + phase;
        let fy = rect.bottom() - rect.height() * (0.14 + layer as f32 * 0.16) + (t * 0.4 + layer as f32).sin() * 14.0;
        let rad = 160.0 + layer as f32 * 45.0;
        p.circle_filled(
            Pos2::new(fx, fy),
            rad,
            Color32::from_rgba_unmultiplied(92, 86, 98, 12),
        );
    }

    // Subtle floating ash / dust motes
    for i in 0..28 {
        let seed = i as f32 * 37.13;
        let x = rect.left() + ((seed * 19.7 + t * (8.0 + (i % 5) as f32 * 3.0)) % rect.width().max(1.0));
        let y = rect.top() + ((seed * 41.3 + t * (12.0 + (i % 4) as f32 * 4.5)) % rect.height().max(1.0));
        let alpha = (28.0 + 38.0 * ((t * 1.4 + seed).sin() * 0.5 + 0.5)) as u8;
        let col = if i % 5 == 0 {
            Color32::from_rgba_unmultiplied(215, 76, 56, alpha)
        } else {
            Color32::from_rgba_unmultiplied(195, 190, 185, alpha)
        };
        p.circle_filled(Pos2::new(x, y), if i % 3 == 0 { 1.8 } else { 1.1 }, col);
    }

    // Occasional distant storm lightning flash (brief & atmospheric every ~15s)
    let storm_cycle = t % 15.0;
    if !is_loading && (storm_cycle > 14.55 && storm_cycle < 14.72 || storm_cycle > 14.80 && storm_cycle < 14.88) {
        p.rect_filled(rect, Rounding::ZERO, Color32::from_rgba_unmultiplied(195, 210, 235, 22));
    }

    // Subtle cinema scanlines + dark border vignette
    let vig_h = (rect.height() * 0.12).clamp(24.0, 90.0);
    p.rect_filled(
        Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.top() + vig_h)),
        Rounding::ZERO,
        Color32::from_rgba_unmultiplied(0, 0, 0, 120),
    );
    p.rect_filled(
        Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - vig_h), rect.max),
        Rounding::ZERO,
        Color32::from_rgba_unmultiplied(0, 0, 0, 145),
    );
    // Ornate Gothic Bronze & Crimson Viewport Border Frame with 4 Filigree Corners
    let frame_r = rect.shrink(10.0);
    let bronze = Color32::from_rgba_unmultiplied(154, 124, 78, 165);
    let crimson_line = Color32::from_rgba_unmultiplied(142, 34, 40, 130);
    p.rect_stroke(frame_r, Rounding::ZERO, Stroke::new(1.3_f32, bronze));
    p.rect_stroke(frame_r.shrink(4.0), Rounding::ZERO, Stroke::new(0.8_f32, crimson_line));
    for (pt, dx, dy) in [
        (frame_r.left_top(), Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)),
        (frame_r.right_top(), Vec2::new(-1.0, 0.0), Vec2::new(0.0, 1.0)),
        (frame_r.left_bottom(), Vec2::new(1.0, 0.0), Vec2::new(0.0, -1.0)),
        (frame_r.right_bottom(), Vec2::new(-1.0, 0.0), Vec2::new(0.0, -1.0)),
    ] {
        let p0 = pt + (dx + dy) * 2.0;
        p.line_segment([p0, p0 + dx * 26.0], Stroke::new(2.0_f32, bronze));
        p.line_segment([p0, p0 + dy * 26.0], Stroke::new(2.0_f32, bronze));
        let dc = pt + (dx + dy) * 6.0;
        let d = 3.2_f32;
        p.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(dc.x, dc.y - d),
                Pos2::new(dc.x + d, dc.y),
                Pos2::new(dc.x, dc.y + d),
                Pos2::new(dc.x - d, dc.y),
            ],
            Color32::from_rgb(176, 142, 90),
            Stroke::NONE,
        ));
    }
}

fn draw_title_screen(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    rect: Rect,
    state: &mut HorrorMainMenuState,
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

    let left_x = rect.left() + (rect.width() * 0.085).clamp(38.0, 110.0);
    let title_y = rect.top() + (rect.height() * 0.16).clamp(48.0, 125.0);

    // Tracked Gothic Game Title (e.g. "H O R R O R   G A M E")
    let clean_title = if project_name.trim().is_empty() {
        "SURVIVAL HORROR".to_string()
    } else {
        project_name.replace('_', " ").to_uppercase()
    };
    let tracked: String = clean_title
        .chars()
        .map(|c| if c == ' ' { "   ".to_string() } else { format!("{} ", c) })
        .collect();

    // Soft crimson drop shadow behind title
    p.text(
        Pos2::new(left_x + 2.0, title_y + 2.0),
        Align2::LEFT_TOP,
        &tracked,
        FontId::proportional(38.0),
        Color32::from_rgba_unmultiplied(150, 18, 24, 175),
    );
    p.text(
        Pos2::new(left_x, title_y),
        Align2::LEFT_TOP,
        &tracked,
        FontId::proportional(38.0),
        Color32::from_rgb(236, 228, 222),
    );

    // Antique bronze & crimson gothic divider rule with central diamond crest
    let rule_y = title_y + 52.0;
    let rule_w = (rect.width() * 0.35).clamp(250.0, 440.0);
    p.line_segment(
        [Pos2::new(left_x, rule_y), Pos2::new(left_x + rule_w, rule_y)],
        Stroke::new(1.5_f32, Color32::from_rgb(154, 122, 76)),
    );
    p.line_segment(
        [Pos2::new(left_x, rule_y + 3.0), Pos2::new(left_x + rule_w * 0.72, rule_y + 3.0)],
        Stroke::new(0.9_f32, Color32::from_rgb(148, 34, 40)),
    );
    let crest_c = Pos2::new(left_x + rule_w * 0.5, rule_y);
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(crest_c.x, crest_c.y - 4.5),
            Pos2::new(crest_c.x + 5.5, crest_c.y),
            Pos2::new(crest_c.x, crest_c.y + 4.5),
            Pos2::new(crest_c.x - 5.5, crest_c.y),
        ],
        Color32::from_rgb(188, 152, 96),
        Stroke::NONE,
    ));
    p.text(
        Pos2::new(left_x, rule_y + 11.0),
        Align2::LEFT_TOP,
        "S U R V I V A L   H O R R O R   E X P E R I E N C E",
        FontId::proportional(11.0),
        Color32::from_rgb(190, 168, 138),
    );

    // Classic Resident Evil vertical menu entries
    let saved_count = state.save_bank.slots.iter().filter(|s| s.is_some()).count();
    let load_hint = if saved_count == 0 {
        "Nessun salvataggio".to_string()
    } else if saved_count == 1 {
        "1 File salvato".to_string()
    } else {
        format!("{} File salvati", saved_count)
    };
    let items: [(&str, String); 4] = [
        ("NUOVA PARTITA", format!("Avvia nella mappa '{}'", start_map_name)),
        ("CARICA PARTITA", load_hint),
        ("OPZIONI", "Audio, Risoluzione, Grafica e Controlli".into()),
        ("ESCI", "Torna all'Editor".into()),
    ];

    let menu_y = rule_y + (rect.height() * 0.11).clamp(44.0, 96.0);
    let item_w = (rect.width() * 0.30).clamp(260.0, 360.0);
    let item_h = 46.0;
    let mut activated: Option<usize> = if confirm { Some(state.selected_idx) } else { None };

    for (idx, (label, subtitle)) in items.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(left_x, menu_y + idx as f32 * (item_h + 10.0)), Vec2::new(item_w, item_h));
        let resp = ui.interact(r, ui.id().with(("re_menu_item", idx)), Sense::click());
        if resp.hovered() {
            state.selected_idx = idx;
        }
        let is_sel = state.selected_idx == idx;

        if is_sel {
            // Gothic velvet & tarnished bronze embossed highlight plaque
            p.rect_filled(r, Rounding::same(2.0), Color32::from_rgba_unmultiplied(64, 14, 18, 165));
            p.rect_stroke(r, Rounding::same(2.0), Stroke::new(1.4_f32, Color32::from_rgb(174, 140, 88)));
            p.rect_stroke(r.shrink(2.5), Rounding::same(1.5), Stroke::new(0.8_f32, Color32::from_rgba_unmultiplied(198, 48, 54, 160)));
            p.rect_filled(
                Rect::from_min_max(r.min, Pos2::new(r.left() + 4.0, r.bottom())),
                Rounding::same(1.0),
                Color32::from_rgb(206, 44, 52),
            );
        } else {
            p.rect_filled(r, Rounding::same(2.0), Color32::from_rgba_unmultiplied(14, 11, 14, 155));
            p.rect_stroke(r, Rounding::same(2.0), Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(92, 74, 52, 130)));
        }

        let text_x = r.left() + if is_sel { 24.0 } else { 14.0 };
        if is_sel {
            let dc = Pos2::new(r.left() + 13.0, r.center().y - 5.0);
            p.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(dc.x, dc.y - 4.0),
                    Pos2::new(dc.x + 4.5, dc.y),
                    Pos2::new(dc.x, dc.y + 4.0),
                    Pos2::new(dc.x - 4.5, dc.y),
                ],
                Color32::from_rgb(212, 174, 108),
                Stroke::NONE,
            ));
        }
        p.text(
            Pos2::new(text_x, r.top() + 15.0),
            Align2::LEFT_CENTER,
            *label,
            FontId::proportional(if is_sel { 16.5 } else { 15.0 }),
            if is_sel { Color32::from_rgb(252, 244, 240) } else { Color32::from_rgb(186, 178, 176) },
        );
        p.text(
            Pos2::new(text_x, r.bottom() - 11.0),
            Align2::LEFT_CENTER,
            subtitle,
            FontId::proportional(10.0),
            if is_sel { Color32::from_rgb(220, 165, 162) } else { Color32::from_rgb(122, 116, 120) },
        );

        if resp.clicked() {
            activated = Some(idx);
        }
    }

    // Bottom classic RE footer strip
    p.text(
        Pos2::new(left_x, rect.bottom() - 22.0),
        Align2::LEFT_CENTER,
        format!("Mappa iniziale: {}   |   ↑↓ / Mouse Seleziona   ·   INVIO Conferma", start_map_name),
        FontId::proportional(10.5),
        Color32::from_rgb(138, 130, 132),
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
                ui.label(RichText::new("OPZIONI DI GIOCO").size(18.0).strong().color(Color32::from_rgb(242, 232, 226)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("← Indietro").color(Color32::WHITE)).fill(Color32::from_rgb(56, 32, 36)))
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
                            egui::Button::new(RichText::new(lbl).color(if active { Color32::WHITE } else { Color32::from_gray(180) }).strong())
                                .fill(if active { Color32::from_rgb(154, 36, 42) } else { Color32::from_rgb(32, 28, 34) }),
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
                                ui.add_sized([210.0, 22.0], egui::Label::new(RichText::new(label).color(Color32::from_rgb(222, 216, 214))));
                                let mut pct = (*val * 100.0).round();
                                if ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).suffix("%")).changed() {
                                    *val = (pct / 100.0).clamp(0.0, 1.0);
                                }
                            });
                            ui.add_space(6.0);
                        };
                        vol_row(ui, "Volume Generale (Master)", &mut state.options.master_volume);
                        vol_row(ui, "Volume Musica", &mut state.options.music_volume);
                        vol_row(ui, "Volume Effetti Sonori (SFX)", &mut state.options.sfx_volume);
                        vol_row(ui, "Volume Atmosfera / Ambiente", &mut state.options.ambient_volume);
                    }
                    HorrorOptionsTab::Video => {
                        ui.horizontal(|ui| {
                            ui.add_sized([210.0, 22.0], egui::Label::new(RichText::new("Risoluzione Schermo").color(Color32::from_rgb(222, 216, 214))));
                            let cur_res = format!("{} × {}", state.options.resolution[0], state.options.resolution[1]);
                            egui::ComboBox::from_id_salt("re_opt_resolution")
                                .selected_text(cur_res)
                                .show_ui(ui, |ui| {
                                    for res in HorrorGameOptions::RESOLUTIONS {
                                        let txt = format!("{} × {}", res[0], res[1]);
                                        ui.selectable_value(&mut state.options.resolution, res, txt);
                                    }
                                });
                        });
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            ui.add_sized([210.0, 22.0], egui::Label::new(RichText::new("Modalità Schermo").color(Color32::from_rgb(222, 216, 214))));
                            for mode in [WindowDisplayMode::Windowed, WindowDisplayMode::Borderless, WindowDisplayMode::Fullscreen] {
                                let sel = state.options.window_mode == mode;
                                if ui
                                    .add(
                                        egui::Button::new(RichText::new(mode.label_it()).small().color(Color32::WHITE))
                                            .fill(if sel { Color32::from_rgb(154, 36, 42) } else { Color32::from_rgb(38, 34, 40) }),
                                    )
                                    .clicked()
                                {
                                    state.options.window_mode = mode;
                                }
                            }
                        });
                        ui.add_space(6.0);

                        ui.horizontal(|ui| {
                            ui.add_sized([210.0, 22.0], egui::Label::new(RichText::new("Qualità Grafica").color(Color32::from_rgb(222, 216, 214))));
                            egui::ComboBox::from_id_salt("re_opt_quality")
                                .selected_text(state.options.quality_preset.label_it())
                                .show_ui(ui, |ui| {
                                    for q in [
                                        HorrorQualityPreset::Low,
                                        HorrorQualityPreset::Medium,
                                        HorrorQualityPreset::High,
                                        HorrorQualityPreset::Ultra,
                                        HorrorQualityPreset::RetroPs1,
                                    ] {
                                        ui.selectable_value(&mut state.options.quality_preset, q, q.label_it());
                                    }
                                });
                        });
                        ui.add_space(8.0);

                        ui.horizontal(|ui| {
                            ui.add_sized([210.0, 22.0], egui::Label::new(RichText::new("Luminosità (Esposizione)").color(Color32::from_rgb(222, 216, 214))));
                            ui.add(egui::Slider::new(&mut state.options.brightness, 0.5..=1.6));
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.add_sized([210.0, 22.0], egui::Label::new(RichText::new("Vignetta Cinema Horror").color(Color32::from_rgb(222, 216, 214))));
                            ui.add(egui::Slider::new(&mut state.options.vignette_intensity, 0.0..=0.85));
                        });
                        ui.add_space(6.0);
                        ui.checkbox(&mut state.options.vsync, "Sincronizzazione Verticale (V-Sync)");
                    }
                    HorrorOptionsTab::Controls => {
                        ui.checkbox(&mut state.options.tank_controls, "Tank Controls Classici (A/D ruota, W avanza — stile RE1/RE2)");
                        ui.add_space(4.0);
                        ui.checkbox(&mut state.options.fixed_cameras, "Telecamere Fisse Cinematografiche (Resident Evil)");
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add_sized([210.0, 22.0], egui::Label::new(RichText::new("Sensibilità Mouse").color(Color32::from_rgb(222, 216, 214))));
                            ui.add(egui::Slider::new(&mut state.options.mouse_sensitivity, 0.25..=2.5));
                        });
                        ui.add_space(4.0);
                        ui.checkbox(&mut state.options.invert_y, "Inverti Asse Verticale (Y)");
                        ui.add_space(4.0);
                        ui.checkbox(&mut state.options.subtitles, "Mostra Sottotitoli e Suggerimenti Interazione");
                    }
                });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("✓ Applica e Salva").strong().color(Color32::WHITE))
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
    dt: f32,
) -> HorrorMenuAction {
    state.loading_progress = (state.loading_progress + dt.clamp(0.0, 0.05) * 0.78).min(1.0);

    let center = rect.center();

    // Animated rotating gothic crimson/silver crest spinner (top-center)
    let spin_c = Pos2::new(center.x, center.y - 54.0);
    let r = 28.0_f32;
    p.circle_stroke(spin_c, r, Stroke::new(1.5_f32, Color32::from_rgb(82, 28, 32)));
    for k in 0..8 {
        let a = state.anim_time * 2.2 + (k as f32 / 8.0) * std::f32::consts::TAU;
        let a2 = a + 0.24;
        let col = if k % 2 == 0 {
            Color32::from_rgb(208, 42, 48)
        } else {
            Color32::from_rgb(225, 220, 216)
        };
        let p0 = spin_c + Vec2::new(a.cos() * (r * 0.35), a.sin() * (r * 0.35));
        let p1 = spin_c + Vec2::new(a.cos() * (r * 0.92), a.sin() * (r * 0.92));
        let p2 = spin_c + Vec2::new(a2.cos() * (r * 0.92), a2.sin() * (r * 0.92));
        p.add(egui::Shape::convex_polygon(vec![p0, p1, p2], col, Stroke::NONE));
    }
    p.circle_filled(spin_c, 6.0, Color32::from_rgb(12, 10, 12));

    // Destination Map Title
    p.text(
        Pos2::new(center.x, center.y + 8.0),
        Align2::CENTER_CENTER,
        format!("CARICAMENTO — {}", state.loading_title),
        FontId::proportional(19.0),
        Color32::from_rgb(240, 232, 226),
    );

    // Atmospheric Quote
    p.text(
        Pos2::new(center.x, center.y + 38.0),
        Align2::CENTER_CENTER,
        &state.loading_quote,
        FontId::proportional(12.5),
        Color32::from_rgb(176, 152, 150),
    );

    // Sleek crimson progress bar
    let bar_w = (rect.width() * 0.42).clamp(240.0, 440.0);
    let bar_rect = Rect::from_center_size(Pos2::new(center.x, center.y + 74.0), Vec2::new(bar_w, 6.0));
    p.rect_filled(bar_rect, Rounding::same(3.0), Color32::from_rgb(32, 24, 28));
    let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(bar_w * state.loading_progress, 6.0));
    p.rect_filled(fill_rect, Rounding::same(3.0), Color32::from_rgb(206, 44, 52));

    if state.loading_progress >= 1.0 {
        if let Some(target) = state.pending_target.take() {
            state.screen = HorrorMenuScreen::Hidden;
            return match target {
                PendingLoadTarget::NewGame { target_map } => HorrorMenuAction::ExecuteNewGame { target_map },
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
        self.horror_main_menu.options = HorrorGameOptions::load_from_file(&self.horror_options_path());
    }

    /// Returns the designated start map configured in `BP_HorrorGameMode` (`StartLevelName`)
    /// or falls back to the active level name.
    pub(crate) fn resolve_horror_start_map_name(&self) -> String {
        let bp_start = self
            .blueprints
            .read()
            .graphs
            .get("BP_HorrorGameMode")
            .and_then(|g| g.var_defs.iter().find(|v| v.name == "StartLevelName"))
            .and_then(|v| v.default_value.as_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        bp_start.unwrap_or_else(|| self.ctx.world.read().level_name.clone())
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

    /// Applies `HorrorGameOptions` live to Renderer, EngineSettings, Audio & PlayerController,
    /// and persists them to `projects/<Name>/Saved/game_options.json`.
    pub(crate) fn apply_horror_game_options(&mut self) {
        let opt = self.horror_main_menu.options.clone();
        self.engine_settings.exposure = opt.brightness.clamp(0.5, 1.6);
        self.engine_settings.mouse_sensitivity = opt.mouse_sensitivity.clamp(0.25, 2.5);
        self.engine_settings.invert_y = opt.invert_y;
        self.re_fixed_camera_mode = opt.fixed_cameras;
        self.player_ctrl.scheme = if opt.tank_controls {
            engine_gameplay::player_controller::ControlScheme::TankSurvivalHorror
        } else {
            engine_gameplay::player_controller::ControlScheme::ThirdPerson
        };
        self.player_ctrl.mouse_sensitivity = opt.mouse_sensitivity.clamp(0.25, 2.5);
        self.player_ctrl.invert_y = opt.invert_y;

        if let Some(r) = self.renderer.as_mut() {
            r.settings.exposure = opt.brightness.clamp(0.5, 1.6);
            r.settings.vignette = opt.vignette_intensity.clamp(0.0, 0.85);
            match opt.quality_preset {
                HorrorQualityPreset::Low => {
                    r.settings.gi_intensity = 0.20;
                    r.settings.bloom_intensity = 0.08;
                    r.settings.ps1_vertex_snap = 0.0;
                }
                HorrorQualityPreset::Medium => {
                    r.settings.gi_intensity = 0.35;
                    r.settings.bloom_intensity = 0.16;
                    r.settings.ps1_vertex_snap = 0.0;
                }
                HorrorQualityPreset::High => {
                    r.settings.gi_intensity = 0.50;
                    r.settings.bloom_intensity = 0.24;
                    r.settings.ps1_vertex_snap = 0.0;
                }
                HorrorQualityPreset::Ultra => {
                    r.settings.gi_intensity = 0.72;
                    r.settings.bloom_intensity = 0.30;
                    r.settings.ps1_vertex_snap = 0.0;
                }
                HorrorQualityPreset::RetroPs1 => {
                    r.settings = engine_render::view_mode::RenderSettings::retro_ps1_preset();
                    r.settings.exposure = opt.brightness.clamp(0.5, 1.6);
                    r.settings.vignette = opt.vignette_intensity.clamp(0.0, 0.85);
                }
            }
        }
        let _ = opt.save_to_file(&self.horror_options_path());
        self.horror_main_menu.set_banner("✓ Opzioni applicate e salvate");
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
                    if let Some(lp) = engine_core::level_streaming::LevelStreamingManager::resolve_level_file(
                        &content_dir,
                        &target_map,
                    ) {
                        self.open_project_level(&lp);
                    }
                }
                let active_lvl = self.ctx.world.read().level_name.clone();
                let is_hotel_intro = active_lvl.eq_ignore_ascii_case("HotelRoom_204")
                    || target_map.eq_ignore_ascii_case("HotelRoom_204")
                    || self.project_name.eq_ignore_ascii_case("Horror_Game");

                // Reset fresh survival horror run state at PlayerStart
                self.player_hp = 100.0;
                if is_hotel_intro {
                    // Protagonist starts with NOTHING in inventory except a single Photo of a person!
                    self.horror_ammo = 0;
                    self.horror_pistol_equipped = false;
                    self.remake_inventory = plugin_survival_horror::RemakeInventory::hotel_intro_loadout();
                } else {
                    self.horror_ammo = 12;
                    self.horror_pistol_equipped = true;
                    self.remake_inventory = plugin_survival_horror::RemakeInventory::default_mansion_loadout();
                    self.remake_inventory.slots[5] = None;
                    self.remake_inventory.slots[7] = None;
                    self.remake_inventory.equipped_weapon_slot = Some(0);
                }
                self.horror_main_menu.session_playtime_secs = 0.0;
                self.horror_main_menu.close();
                self.active_widget_name = "WBP_MainHUD".into();
                self.show_hud_overlay = true;
                self.apply_horror_game_options();
                self.enter_pie_at_player_start();
                // Ensure menu stays closed after re-entering at PlayerStart
                self.horror_main_menu.close();

                if is_hotel_intro {
                    // Hide pistol (protagonist has no weapon yet) and launch the Wake-Up Cutscene!
                    {
                        let mut w = self.ctx.world.write();
                        if let Some(pid) = w.find_by_name("Remy_Pistol").map(|e| e.id) {
                            if let Some(pe) = w.get_mut(pid) {
                                pe.active = false;
                            }
                        }
                    }
                    self.re_fixed_camera_mode = false;
                    self.scene_cam_director.reset();
                    self.horror_intro_cutscene
                        .start_hotel_wakeup(self.player_ctrl.position, self.player_ctrl.yaw);
                    self.set_pie_mouse_capture(false);
                } else {
                    self.set_pie_mouse_capture(true);
                    self.show_toast(format!("▶ Nuova Partita avviata — {}", active_lvl));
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
                    d.insert_temp(egui::Id::new("ue5_horror_flashlight_on"), slot.flashlight_on);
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
                let fl_on = self
                    .egui_ctx
                    .data(|d| d.get_temp::<bool>(egui::Id::new("ue5_horror_flashlight_on")).unwrap_or(true));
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
                let _ = self.horror_main_menu.save_bank.save_to_file(&self.horror_saves_path());
                self.audio_mixer.play_surface_impact(engine_core::material::PhysicalSurfaceType::Metal);
                self.horror_main_menu.set_banner(if used_ribbon {
                    format!("✓ Salvato su FILE {:02} (Consumato 1 Ink Ribbon)", slot_idx + 1)
                } else {
                    format!("✓ Salvato su FILE {:02} (Salvataggio rapido)", slot_idx + 1)
                });
            }
            HorrorMenuAction::DeleteSlot(slot_idx) => {
                if self.horror_main_menu.save_bank.delete_slot(slot_idx) {
                    let _ = self.horror_main_menu.save_bank.save_to_file(&self.horror_saves_path());
                    self.horror_main_menu.set_banner(format!("🗑 Eliminato FILE {:02}", slot_idx + 1));
                }
            }
            HorrorMenuAction::ApplyOptions => {
                self.apply_horror_game_options();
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
                self.set_pie_mouse_capture(false);
                self.exit_pie_restore_player_start();
            }
        }
    }
}
