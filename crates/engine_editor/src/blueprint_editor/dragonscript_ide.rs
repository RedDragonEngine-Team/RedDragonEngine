//! DragonScript Integrated Code Editor Tab (`blueprint_editor/dragonscript_ide.rs`).
//!
//! Full-height VS Code / Rider–style textual IDE embedded directly as a Blueprint Editor tab
//! right beside `Viewport` and `EventGraph`:
//! - Real-time DragonScript syntax highlighting (`egui::text::LayoutJob`)
//! - Synchronized line-number gutter with live error line highlight
//! - Context-aware IntelliSense & Autocomplete (`Ctrl+Space` or automatic while typing):
//!   - Keywords, Builtin Engine/Math functions with signatures, UE5 Events, Snippets
//!   - Live Blueprint Variables from the currently open `BlueprintGraph` (both bare & inside `bp_get("...")`)
//!   - Keyboard navigation (`Up`/`Down` + `Tab`/`Enter` to accept, `Esc` to close) & click-to-insert
//! - One-click bidirectional sync: `Da Blueprint`, `Compila & Esegui`, `Importa in EventGraph` (Undo-safe).

use super::{ActiveGraphTab, BlueprintEditorState};
use crate::theme;
use egui::text::{CCursor, CCursorRange, LayoutJob, TextFormat};
use egui::{Color32, FontId, Rounding, Stroke, Vec2};
use engine_core::EngineContext;
use engine_scripting::dragonscript_lang::{DragonScriptProgram, ScriptDiagnostic};
use engine_scripting::BlueprintGraph;

#[derive(Clone, Copy, PartialEq, Eq)]
enum CompletionKind {
    Keyword,
    Builtin,
    Variable,
    Event,
    Snippet,
}

impl CompletionKind {
    fn tag(self) -> &'static str {
        match self {
            Self::Keyword => "KW",
            Self::Builtin => "FN",
            Self::Variable => "VAR",
            Self::Event => "EV",
            Self::Snippet => "SNP",
        }
    }
    fn color(self) -> Color32 {
        match self {
            Self::Keyword => Color32::from_rgb(197, 134, 192),
            Self::Builtin => Color32::from_rgb(220, 220, 170),
            Self::Variable => Color32::from_rgb(156, 220, 254),
            Self::Event => Color32::from_rgb(244, 135, 113),
            Self::Snippet => Color32::from_rgb(106, 214, 152),
        }
    }
}

#[derive(Clone)]
struct CompletionItem {
    label: String,
    insert: String,
    detail: String,
    kind: CompletionKind,
}

const KEYWORDS: &[&str] = &[
    "let", "var", "fn", "on", "if", "else", "while", "for", "in", "return", "true", "false",
];

const BUILTINS: &[(&str, &str, &str)] = &[
    (
        "bp_get",
        "bp_get(\"\")",
        "Legge una variabile dal Blueprint corrente",
    ),
    (
        "bp_set",
        "bp_set(\"\", )",
        "Imposta una variabile del Blueprint corrente",
    ),
    (
        "bp_inc",
        "bp_inc(\"\", 1)",
        "Incrementa una variabile numerica del Blueprint",
    ),
    (
        "bp_has",
        "bp_has(\"\")",
        "Restituisce true se la variabile esiste nel Blueprint",
    ),
    (
        "log",
        "log(\"\");",
        "Stampa un messaggio nella console dell'Engine",
    ),
    (
        "emit",
        "emit(\"\");",
        "Lancia un evento custom del Blueprint",
    ),
    (
        "spawn",
        "spawn(\"Actor\", 0, 1, 0);",
        "Spawna un Entity nella scena (richiede permessi Sandbox)",
    ),
    ("abs", "abs()", "Valore assoluto"),
    ("sin", "sin()", "Seno (radianti)"),
    ("cos", "cos()", "Coseno (radianti)"),
    ("min", "min(, )", "Minimo tra due numeri"),
    ("max", "max(, )", "Massimo tra due numeri"),
    ("clamp", "clamp(, 0, 1)", "Limita un valore tra min e max"),
];

const EVENTS: &[(&str, &str)] = &[
    ("BeginPlay", "Eseguito una volta all'avvio dell'Actor"),
    ("Tick", "Eseguito ad ogni frame di gioco"),
    ("OnInteract", "Evento di interazione giocatore"),
    ("ActivateAbility", "Attiva l'abilità principale"),
    ("OnOverlap", "Evento di sovrapposizione volume/trigger"),
    ("OnStateChanged", "Dispatcher di cambio stato"),
];

/// Builds a VS Code Dark+ syntax-highlighted `LayoutJob` for DragonScript source code.
fn highlight_dragonscript(src: &str, bp_vars: &[String], font_size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);

    let fmt = |color: Color32, italics: bool| TextFormat {
        font_id: font.clone(),
        color,
        italics,
        ..Default::default()
    };

    let c_plain = Color32::from_rgb(214, 220, 232);
    let c_kw = Color32::from_rgb(197, 134, 192);
    let c_fn = Color32::from_rgb(220, 220, 170);
    let c_var = Color32::from_rgb(156, 220, 254);
    let c_ev = Color32::from_rgb(244, 135, 113);
    let c_str = Color32::from_rgb(206, 145, 120);
    let c_num = Color32::from_rgb(181, 206, 168);
    let c_cmt = Color32::from_rgb(106, 153, 85);
    let c_punct = Color32::from_rgb(150, 160, 178);

    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut after_on = false;

    while i < bytes.len() {
        let ch = src[i..].chars().next().unwrap();
        let ch_len = ch.len_utf8();

        // Line comment `// ...`
        if ch == '/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            let start = i;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            job.append(&src[start..i], 0.0, fmt(c_cmt, true));
            after_on = false;
            continue;
        }

        // String literal `"..."`
        if ch == '"' {
            let start = i;
            i += 1;
            while i < bytes.len() {
                let b = bytes[i];
                i += 1;
                if b == b'"' || b == b'\n' {
                    break;
                }
            }
            job.append(&src[start..i], 0.0, fmt(c_str, false));
            after_on = false;
            continue;
        }

        // Number literal
        if ch.is_ascii_digit() {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_digit()
                    || (bytes[i] == b'.' && bytes.get(i + 1) != Some(&b'.')))
            {
                i += 1;
            }
            job.append(&src[start..i], 0.0, fmt(c_num, false));
            after_on = false;
            continue;
        }

        // Identifier / Keyword / Builtin / Variable / Event
        if ch.is_ascii_alphabetic() || ch == '_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &src[start..i];
            let col = if KEYWORDS.contains(&word) {
                after_on = word == "on";
                c_kw
            } else if after_on {
                after_on = false;
                c_ev
            } else if BUILTINS.iter().any(|(n, _, _)| *n == word) {
                c_fn
            } else if bp_vars.iter().any(|v| v == word) {
                c_var
            } else if EVENTS.iter().any(|(e, _)| *e == word) {
                c_ev
            } else {
                c_plain
            };
            job.append(word, 0.0, fmt(col, false));
            continue;
        }

        // Whitespace vs punctuation
        if ch.is_whitespace() {
            let start = i;
            i += ch_len;
            while i < bytes.len() {
                let nc = src[i..].chars().next().unwrap();
                if !nc.is_whitespace() {
                    break;
                }
                i += nc.len_utf8();
            }
            job.append(&src[start..i], 0.0, fmt(c_plain, false));
        } else {
            after_on = false;
            job.append(&src[i..i + ch_len], 0.0, fmt(c_punct, false));
            i += ch_len;
        }
    }

    job
}

/// Computes `(byte_start, prefix, in_bp_var_string, after_on_kw)` at the given char cursor index.
fn extract_completion_context(
    src: &str,
    cursor_char_idx: usize,
) -> (usize, usize, String, bool, bool) {
    let byte_idx = src
        .char_indices()
        .nth(cursor_char_idx)
        .map(|(b, _)| b)
        .unwrap_or(src.len());
    let before = &src[..byte_idx];

    let mut start = byte_idx;
    for (idx, c) in before.char_indices().rev() {
        if c.is_ascii_alphanumeric() || c == '_' {
            start = idx;
        } else {
            break;
        }
    }
    let prefix = before[start..].to_string();
    let head = before[..start].trim_end();

    let in_bp_var_string = head.ends_with("bp_get(\"")
        || head.ends_with("bp_set(\"")
        || head.ends_with("bp_inc(\"")
        || head.ends_with("bp_has(\"");

    let after_on_kw = head.ends_with("on")
        && head
            .chars()
            .rev()
            .nth(2)
            .map(|c| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(true);

    (start, byte_idx, prefix, in_bp_var_string, after_on_kw)
}

fn collect_completions(
    prefix: &str,
    in_bp_var_string: bool,
    after_on_kw: bool,
    graph: &BlueprintGraph,
) -> Vec<CompletionItem> {
    let q = prefix.to_lowercase();
    let mut out = Vec::new();

    if in_bp_var_string {
        for vd in &graph.var_defs {
            if q.is_empty() || vd.name.to_lowercase().contains(&q) {
                out.push(CompletionItem {
                    label: vd.name.clone(),
                    insert: vd.name.clone(),
                    detail: format!("Blueprint Var ({:?})", vd.var_type),
                    kind: CompletionKind::Variable,
                });
            }
        }
        for k in graph.variables.keys() {
            if !out.iter().any(|c| c.label == *k) && (q.is_empty() || k.to_lowercase().contains(&q))
            {
                out.push(CompletionItem {
                    label: k.clone(),
                    insert: k.clone(),
                    detail: "Blueprint Variable".into(),
                    kind: CompletionKind::Variable,
                });
            }
        }
        return out;
    }

    if after_on_kw {
        for &(ev, desc) in EVENTS {
            if q.is_empty() || ev.to_lowercase().contains(&q) {
                out.push(CompletionItem {
                    label: ev.into(),
                    insert: format!("{ev} {{\n    \n}}"),
                    detail: desc.into(),
                    kind: CompletionKind::Event,
                });
            }
        }
        return out;
    }

    // Blueprint Variables first when matching
    for vd in &graph.var_defs {
        if q.is_empty() || vd.name.to_lowercase().contains(&q) {
            out.push(CompletionItem {
                label: vd.name.clone(),
                insert: vd.name.clone(),
                detail: format!("Var ({:?})", vd.var_type),
                kind: CompletionKind::Variable,
            });
        }
    }

    // Engine & Math Builtins
    for &(name, ins, desc) in BUILTINS {
        if q.is_empty() || name.to_lowercase().contains(&q) {
            out.push(CompletionItem {
                label: format!("{name}(...)"),
                insert: ins.into(),
                detail: desc.into(),
                kind: CompletionKind::Builtin,
            });
        }
    }

    // Keywords
    for &kw in KEYWORDS {
        if q.is_empty() || kw.starts_with(&q) {
            out.push(CompletionItem {
                label: kw.into(),
                insert: kw.into(),
                detail: "DragonScript keyword".into(),
                kind: CompletionKind::Keyword,
            });
        }
    }

    // Handy Snippets
    let snippets = [
        ("on OnInteract", "on OnInteract {\n    bp_set(\"IsOpen\", !bp_get(\"IsOpen\"));\n    log(\"Interacted!\");\n}", "Handler evento interazione"),
        ("for i in 0..5", "for i in 0..5 {\n    log(\"Step \" + i);\n}", "Ciclo for protetto da Sandbox"),
        ("fn helper", "fn helper(x) {\n    return x * 2;\n}", "Funzione riutilizzabile"),
    ];
    for (lbl, ins, desc) in snippets {
        if !q.is_empty() && lbl.to_lowercase().contains(&q) {
            out.push(CompletionItem {
                label: lbl.into(),
                insert: ins.into(),
                detail: desc.into(),
                kind: CompletionKind::Snippet,
            });
        }
    }

    out.truncate(10);
    out
}

/// Renders the full-height DragonScript IDE inside the Blueprint Editor's central tab area.
pub(super) fn draw_dragonscript_tab(
    ui: &mut egui::Ui,
    graph: &mut BlueprintGraph,
    state: &mut BlueprintEditorState,
    ctx: &EngineContext,
    view_size: Vec2,
) {
    if state.dragonscript_code.trim().is_empty() {
        state.dragonscript_code = graph.export_to_dragonscript();
    }

    let ac_open_id = egui::Id::new("ds_ide_ac_open");
    let ac_sel_id = egui::Id::new("ds_ide_ac_sel");
    let logs_id = egui::Id::new("ds_ide_logs");
    let cursor_id = egui::Id::new("ds_ide_last_cursor");

    let mut ac_force_open: bool = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(ac_open_id).unwrap_or(false));
    let mut ac_sel_idx: usize = ui
        .ctx()
        .data(|d| d.get_temp::<usize>(ac_sel_id).unwrap_or(0));
    let mut exec_logs: Vec<String> = ui
        .ctx()
        .data(|d| d.get_temp::<Vec<String>>(logs_id))
        .unwrap_or_default();
    let mut last_cursor: usize = ui
        .ctx()
        .data(|d| d.get_temp::<usize>(cursor_id).unwrap_or(0));

    // Live syntax validation on current buffer
    let live_diag: Option<ScriptDiagnostic> =
        DragonScriptProgram::compile(&state.dragonscript_code).err();
    let err_line = live_diag.as_ref().map(|d| d.line);

    let bp_vars: Vec<String> = graph
        .var_defs
        .iter()
        .map(|v| v.name.clone())
        .chain(graph.variables.keys().cloned())
        .collect();

    // Handle Ctrl+Space (open IntelliSense) and Escape (close IntelliSense)
    if ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Space)) {
        ac_force_open = true;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        ac_force_open = false;
    }

    egui::Frame::none()
        .fill(Color32::from_rgb(16, 18, 24))
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(40, 46, 58)))
        .rounding(Rounding::same(4.0))
        .inner_margin(egui::Margin::same(6.0))
        .show(ui, |ui| {
            ui.set_min_size(Vec2::new((view_size.x - 14.0).max(200.0), (view_size.y - 14.0).max(160.0)));
            ui.set_max_size(Vec2::new((view_size.x - 14.0).max(200.0), (view_size.y - 14.0).max(160.0)));

            // ── 1. IDE Action Header Bar ──────────────────────────────────────────────
            ui.horizontal(|ui| {
                ui.colored_label(
                    theme::UE5_ACCENT,
                    egui::RichText::new("◆ DragonScript IDE").strong().size(12.5),
                );
                ui.separator();

                if ui
                    .add(
                        egui::Button::new(egui::RichText::new(" ▶ Compila & Esegui ").strong().color(Color32::WHITE).size(11.0))
                            .fill(theme::UE5_PLAY_GREEN),
                    )
                    .on_hover_text("Compila ed esegue lo script su questo Blueprint (rispetta Sandbox & Trust Tier)")
                    .clicked()
                {
                    match DragonScriptProgram::compile(&state.dragonscript_code) {
                        Ok(prog) => {
                            state.dragonscript_diag = None;
                            let logs = prog.execute_on_blueprint("BeginPlay", graph, ctx);
                            exec_logs.clear();
                            if logs.is_empty() {
                                exec_logs.push(format!("✓ Eseguito '{}' (0 log, {} violazioni sandbox).", graph.name, graph.profiler.violations.len()));
                            } else {
                                for l in logs {
                                    exec_logs.push(format!("[DragonScript] {l}"));
                                }
                            }
                            ctx.logger.info("DragonScript", format!("Executed on '{}'", graph.name));
                        }
                        Err(d) => {
                            let msg = format!("Errore riga {}:{} — {}", d.line, d.column, d.message);
                            state.dragonscript_diag = Some(msg.clone());
                            exec_logs.push(format!("✕ {msg}"));
                        }
                    }
                }

                if ui
                    .small_button("↻ Da Blueprint")
                    .on_hover_text("Rigenera codice DragonScript dal grafo visuale corrente")
                    .clicked()
                {
                    state.dragonscript_code = graph.export_to_dragonscript();
                    state.dragonscript_diag = None;
                    exec_logs.push("↻ Codice rigenerato dal Blueprint visuale.".into());
                }

                if ui
                    .small_button("⬇ Importa in EventGraph")
                    .on_hover_text("Converte il codice DragonScript in nodi Blueprint eseguibili (Undo-safe)")
                    .clicked()
                {
                    match DragonScriptProgram::compile(&state.dragonscript_code) {
                        Ok(prog) => {
                            state.dragonscript_diag = None;
                            state.push_root_undo(graph);
                            let name = graph.name.clone();
                            let budget = graph.execution_budget;
                            *graph = prog.to_blueprint_graph(name);
                            graph.execution_budget = budget;
                            state.switch_graph_tab(ActiveGraphTab::EventGraph);
                        }
                        Err(d) => {
                            state.dragonscript_diag = Some(format!("Errore riga {}:{} — {}", d.line, d.column, d.message));
                        }
                    }
                }

                ui.menu_button("✦ Snippet", |ui| {
                    if ui.button("Door Toggle (OnInteract)").clicked() {
                        state.dragonscript_code = "let IsOpen = false;\n\non OnInteract {\n    bp_set(\"IsOpen\", !bp_get(\"IsOpen\"));\n    log(\"Door toggled! IsOpen=\" + bp_get(\"IsOpen\"));\n}\n".into();
                        ui.close_menu();
                    }
                    if ui.button("Ability Burst (Energy)").clicked() {
                        state.dragonscript_code = "let Energy = 100.0;\n\non ActivateAbility {\n    if bp_get(\"Energy\") >= 20.0 {\n        bp_inc(\"Energy\", -20.0);\n        log(\"Ability fired! Energy=\" + bp_get(\"Energy\"));\n    }\n}\n".into();
                        ui.close_menu();
                    }
                    if ui.button("For-Loop Wave Spawner").clicked() {
                        state.dragonscript_code = "let WaveCount = 0;\n\non BeginPlay {\n    for i in 1..4 {\n        bp_inc(\"WaveCount\", 1);\n        log(\"Spawning Wave #\" + i);\n    }\n}\n".into();
                        ui.close_menu();
                    }
                });

                // Live syntax badge on right
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(ref d) = live_diag {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(76, 26, 30))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(235, 88, 92)))
                            .rounding(Rounding::same(3.0))
                            .inner_margin(egui::Margin::symmetric(6.0, 1.5))
                            .show(ui, |ui| {
                                ui.colored_label(
                                    Color32::from_rgb(255, 168, 170),
                                    egui::RichText::new(format!("✕ Ln {}:{} {}", d.line, d.column, d.message)).size(10.0),
                                );
                            });
                    } else {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(22, 56, 38))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(64, 196, 120)))
                            .rounding(Rounding::same(3.0))
                            .inner_margin(egui::Margin::symmetric(6.0, 1.5))
                            .show(ui, |ui| {
                                ui.colored_label(
                                    Color32::from_rgb(138, 240, 178),
                                    egui::RichText::new("✓ Sintassi OK · Ctrl+Space IntelliSense").size(10.0),
                                );
                            });
                    }
                });
            });

            ui.separator();

            // ── 2. Compute IntelliSense Context BEFORE rendering TextEdit ────────────
            let (rep_start, rep_end, prefix, in_bp_str, after_on) =
                extract_completion_context(&state.dragonscript_code, last_cursor);
            let show_ac = ac_force_open || in_bp_str || after_on || prefix.len() >= 2;
            let completions = if show_ac {
                collect_completions(&prefix, in_bp_str, after_on, graph)
            } else {
                Vec::new()
            };
            if !completions.is_empty() && ac_sel_idx >= completions.len() {
                ac_sel_idx = 0;
            }

            let mut accept_completion: Option<CompletionItem> = None;
            if !completions.is_empty() {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
                    ac_sel_idx = (ac_sel_idx + 1) % completions.len();
                }
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
                    ac_sel_idx = (ac_sel_idx + completions.len() - 1) % completions.len();
                }
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
                    accept_completion = completions.get(ac_sel_idx).cloned();
                }
            }

            // ── 3. Main Code Area (Line-Number Gutter + Syntax-Highlighted Editor) ───
            let console_h = 54.0_f32;
            let editor_h = (ui.available_height() - console_h - 10.0).max(120.0);
            let line_count = state.dragonscript_code.lines().count().max(1);
            let code_editor_id = egui::Id::new("ue5_bp_dragonscript_code_editor");
            let mut cursor_pos_screen = ui.cursor().min + Vec2::new(60.0, 28.0);

            egui::ScrollArea::vertical()
                .id_salt("ds_ide_main_scroll")
                .max_height(editor_h)
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        // Line-number gutter
                        let gutter_w = 34.0;
                        let mut gutter_txt = String::new();
                        for ln in 1..=line_count.max(18) {
                            if err_line == Some(ln) {
                                gutter_txt.push_str(&format!("●{:>2}\n", ln));
                            } else {
                                gutter_txt.push_str(&format!("{:>3}\n", ln));
                            }
                        }
                        egui::Frame::none()
                            .fill(Color32::from_rgb(13, 15, 20))
                            .inner_margin(egui::Margin::symmetric(4.0, 4.0))
                            .show(ui, |ui| {
                                ui.set_min_width(gutter_w);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(gutter_txt.trim_end_matches('\n'))
                                            .font(FontId::monospace(12.5))
                                            .color(Color32::from_rgb(98, 108, 128)),
                                    )
                                    .selectable(false),
                                );
                            });

                        // Syntax-highlighted TextEdit
                        let bp_vars_clone = bp_vars.clone();
                        let mut layouter = move |ui: &egui::Ui, string: &str, _wrap_width: f32| {
                            let job = highlight_dragonscript(string, &bp_vars_clone, 12.5);
                            ui.fonts(|f| f.layout_job(job))
                        };
                        let output = egui::TextEdit::multiline(&mut state.dragonscript_code)
                            .id(code_editor_id)
                            .code_editor()
                            .font(FontId::monospace(12.5))
                            .desired_rows(18)
                            .desired_width(ui.available_width())
                            .frame(false)
                            .layouter(&mut layouter)
                            .show(ui);

                        if let Some(cr) = output.cursor_range {
                            last_cursor = cr.primary.ccursor.index;
                            let galley_pos = output.galley_pos;
                            let c_rect = output.galley.pos_from_ccursor(cr.primary.ccursor);
                            cursor_pos_screen = galley_pos + c_rect.left_bottom().to_vec2() + Vec2::new(0.0, 4.0);
                        }
                        if output.response.changed() && prefix.is_empty() && !in_bp_str && !after_on {
                            ac_force_open = false;
                        }
                    });
                });

            // ── 4. Floating VS Code–Style IntelliSense Popup ─────────────────────────
            if !completions.is_empty() {
                let scr = ui.ctx().screen_rect();
                let pop_w = 290.0_f32;
                let pop_x = cursor_pos_screen.x.clamp(scr.left() + 8.0, (scr.right() - pop_w - 8.0).max(scr.left() + 8.0));
                let pop_y = cursor_pos_screen.y.clamp(scr.top() + 8.0, (scr.bottom() - 220.0).max(scr.top() + 8.0));

                egui::Area::new(egui::Id::new("ds_ide_intellisense_popup"))
                    .fixed_pos(egui::pos2(pop_x, pop_y))
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(24, 27, 34))
                            .stroke(Stroke::new(1.2_f32, theme::UE5_ACCENT))
                            .rounding(Rounding::same(5.0))
                            .inner_margin(egui::Margin::same(4.0))
                            .show(ui, |ui| {
                                ui.set_width(pop_w);
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("✦ IntelliSense").size(9.5).strong().color(theme::UE5_ACCENT));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(egui::RichText::new("Tab: Inserisci · Esc: Chiudi").size(9.0).color(theme::UE5_TEXT_MUTED));
                                    });
                                });
                                ui.separator();
                                for (idx, item) in completions.iter().enumerate() {
                                    let is_sel = idx == ac_sel_idx;
                                    let row_bg = if is_sel {
                                        Color32::from_rgb(32, 72, 122)
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let row_resp = egui::Frame::none()
                                        .fill(row_bg)
                                        .rounding(Rounding::same(3.0))
                                        .inner_margin(egui::Margin::symmetric(5.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.set_min_width(pop_w - 14.0);
                                            ui.horizontal(|ui| {
                                                let kcol = item.kind.color();
                                                egui::Frame::none()
                                                    .fill(kcol.linear_multiply(0.22))
                                                    .rounding(Rounding::same(2.0))
                                                    .inner_margin(egui::Margin::symmetric(3.0, 0.5))
                                                    .show(ui, |ui| {
                                                        ui.label(egui::RichText::new(item.kind.tag()).size(8.5).strong().color(kcol));
                                                    });
                                                ui.label(
                                                    egui::RichText::new(&item.label)
                                                        .font(FontId::monospace(11.0))
                                                        .color(Color32::WHITE),
                                                );
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    let d = if item.detail.len() > 22 { format!("{}…", &item.detail[..21]) } else { item.detail.clone() };
                                                    ui.label(egui::RichText::new(d).size(9.0).color(Color32::from_rgb(154, 166, 184)));
                                                });
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click());
                                    if row_resp.clicked() {
                                        accept_completion = Some(item.clone());
                                    }
                                }
                            });
                    });
            }

            // Apply accepted IntelliSense completion cleanly at cursor!
            if let Some(comp) = accept_completion {
                if rep_start <= rep_end && rep_end <= state.dragonscript_code.len() {
                    state.dragonscript_code.replace_range(rep_start..rep_end, &comp.insert);
                    let new_char_pos = state.dragonscript_code[..rep_start].chars().count() + comp.insert.chars().count();
                    last_cursor = new_char_pos;
                    if let Some(mut te_state) = egui::TextEdit::load_state(ui.ctx(), code_editor_id) {
                        te_state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(new_char_pos))));
                        te_state.store(ui.ctx(), code_editor_id);
                    }
                    ui.ctx().memory_mut(|m| m.request_focus(code_editor_id));
                    ac_force_open = false;
                }
            }

            // ── 5. Compact Output & Cursor Status Footer ─────────────────────────────
            ui.separator();
            let (cur_ln, cur_col) = {
                let b = state
                    .dragonscript_code
                    .char_indices()
                    .nth(last_cursor)
                    .map(|(idx, _)| idx)
                    .unwrap_or(state.dragonscript_code.len());
                let slice = &state.dragonscript_code[..b];
                let ln = slice.bytes().filter(|&c| c == b'\n').count() + 1;
                let col = slice.rsplit('\n').next().map(|s| s.chars().count() + 1).unwrap_or(1);
                (ln, col)
            };
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("Ln {}, Col {}  ·  {} righe  ·  {} var Blueprint", cur_ln, cur_col, line_count, graph.var_defs.len()))
                        .size(9.8)
                        .color(theme::UE5_TEXT_MUTED),
                );
                if let Some(last_log) = exec_logs.last() {
                    ui.separator();
                    ui.label(egui::RichText::new(last_log).size(10.0).color(Color32::from_rgb(156, 214, 248)));
                }
            });
        });

    ui.ctx().data_mut(|d| {
        d.insert_temp(ac_open_id, ac_force_open);
        d.insert_temp(ac_sel_id, ac_sel_idx);
        d.insert_temp(logs_id, exec_logs);
        d.insert_temp(cursor_id, last_cursor);
    });
}
