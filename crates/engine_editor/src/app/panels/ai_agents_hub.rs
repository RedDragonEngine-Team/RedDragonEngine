//! Modular AI Agents Hub Panel (`app/panels/ai_agents_hub.rs`).
//! Studio-grade AI Integration Center inside the Editor:
//! - Tab 1: **MCP Playground** — Searchable 60+ MCP tools, Auto-Fill JSON templates, 1-click MCP Resources reader, Copy JSON
//! - Tab 2: **Hooks Inspector** — Live filtered WordPress-style hook feed + Quick-Fire presets & custom JSON payloads
//! - Tab 3: **Live CLI & Configs** — Embedded interactive Engine CLI (`diag`, `tools`, `hooks`, `folders`, `mkdir`, `call`, `undo`, `redo`) + 1-click AI configs
//! - Tab 4: **Agent Activity** — Real-time multi-agent coordinator roster & activity stream.

use crate::{theme, EditorApp};
use egui::{Color32, RichText};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AiHubSubTab {
    McpPlayground,
    HooksInspector,
    CliConfigs,
    ActivityFeed,
}

pub(crate) struct AiAgentsHubState {
    pub tab: AiHubSubTab,
    pub selected_tool: String,
    pub tool_search: String,
    pub tool_args_json: String,
    pub last_tool_result: String,
    pub hook_name_input: String,
    pub hook_payload_json: String,
    pub hook_filter: String,
    pub last_hook_status: String,
    pub cli_input: String,
    pub cli_output: String,
}

impl Default for AiAgentsHubState {
    fn default() -> Self {
        Self {
            tab: AiHubSubTab::McpPlayground,
            selected_tool: "engine.engine_diagnostics".into(),
            tool_search: String::new(),
            tool_args_json: "{}".into(),
            last_tool_result: "Seleziona un tool MCP e clicca '▶ Execute MCP Tool' oppure clicca una risorsa engine://world/* qui sotto.".into(),
            hook_name_input: "ui.remake_use".into(),
            hook_payload_json: "{\"source\":\"editor_hub\"}".into(),
            hook_filter: String::new(),
            last_hook_status: String::new(),
            cli_input: String::new(),
            cli_output: "RedDragonEngine Interactive CLI — Digita 'help' per l'elenco comandi.\n".into(),
        }
    }
}

fn example_args_for_tool(tool: &str) -> &'static str {
    match tool {
        "engine.batch_execute" => {
            "{\"operations\":[{\"tool\":\"engine.engine_diagnostics\",\"args\":{}},{\"tool\":\"engine.list_materials\",\"args\":{}}],\"stop_on_error\":false}"
        }
        "engine.query_entities" => "{\"name_contains\":\"Mansion\",\"limit\":25}",
        "engine.inspect_entity" => "{\"name\":\"Locked_Mansion_Door\"}",
        "engine.clone_entity" => "{\"name\":\"Hallway_Table\",\"new_name\":\"Hallway_Table_2\",\"offset\":[1.8,0.0,0.0]}",
        "engine.create_content_folder" => "{\"path\":\"Characters/Enemies, Props/Victorian\"}",
        "engine.spawn_entity" => "{\"name\":\"AI_Pillar\",\"mesh\":\"cube\",\"material\":\"stone\",\"position\":[0,1,0],\"scale\":[0.8,2.5,0.8]}",
        "engine.fire_hook" => "{\"hook\":\"horror.pickup_item\",\"payload\":{\"level\":\"Mansion\",\"item\":\"SwordKey\"}}",
        _ => "{}",
    }
}

impl EditorApp {
    /// Renders the complete, modular AI Agents Hub (MCP Playground, Hooks Inspector, Live CLI & Activity).
    pub(crate) fn draw_ai_agents_hub(&mut self, ui: &mut egui::Ui) {
        let agent_count = self.ai_coord.agents.read().len();
        let mcp = engine_ai::McpServer::with_blueprints(
            self.ctx.clone(),
            std::sync::Arc::clone(&self.ai_coord),
            std::sync::Arc::clone(&self.blueprints),
        );

        ui.horizontal_wrapped(|ui| {
            ui.colored_label(
                Color32::from_rgb(76, 214, 128),
                "● LIVE AI Bridge: http://127.0.0.1:7777",
            );
            ui.separator();
            ui.selectable_value(
                &mut self.ai_hub_state.tab,
                AiHubSubTab::McpPlayground,
                "🛠 MCP Playground",
            );
            ui.selectable_value(
                &mut self.ai_hub_state.tab,
                AiHubSubTab::HooksInspector,
                "🪝 Hooks Inspector",
            );
            ui.selectable_value(
                &mut self.ai_hub_state.tab,
                AiHubSubTab::CliConfigs,
                "⌨ Live CLI & Configs",
            );
            ui.selectable_value(
                &mut self.ai_hub_state.tab,
                AiHubSubTab::ActivityFeed,
                format!("📡 Activity ({})", agent_count),
            );
        });
        ui.separator();

        match self.ai_hub_state.tab {
            AiHubSubTab::McpPlayground => self.draw_ai_hub_mcp_playground(ui, &mcp),
            AiHubSubTab::HooksInspector => self.draw_ai_hub_hooks_inspector(ui),
            AiHubSubTab::CliConfigs => self.draw_ai_hub_cli_configs(ui, &mcp),
            AiHubSubTab::ActivityFeed => self.draw_ai_hub_activity_feed(ui),
        }
    }

    fn draw_ai_hub_mcp_playground(&mut self, ui: &mut egui::Ui, mcp: &engine_ai::McpServer) {
        let manifest = mcp.tools_manifest();
        let all_tools: Vec<(String, String)> = manifest
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| {
                        let n = t.get("name")?.as_str()?.to_string();
                        let d = t
                            .get("description")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        Some((n, d))
                    })
                    .collect()
            })
            .unwrap_or_default();

        let fq = self.ai_hub_state.tool_search.trim().to_lowercase();
        let filtered: Vec<&(String, String)> = all_tools
            .iter()
            .filter(|(n, d)| {
                fq.is_empty() || n.to_lowercase().contains(&fq) || d.to_lowercase().contains(&fq)
            })
            .collect();

        ui.horizontal_wrapped(|ui| {
            ui.add_sized(
                [135.0, 20.0],
                egui::TextEdit::singleline(&mut self.ai_hub_state.tool_search)
                    .hint_text("🔍 Filter tools..."),
            );
            egui::ComboBox::from_id_salt("ai_hub_mcp_tool")
                .selected_text(&self.ai_hub_state.selected_tool)
                .width(215.0)
                .show_ui(ui, |ui| {
                    for (tn, _) in &filtered {
                        ui.selectable_value(&mut self.ai_hub_state.selected_tool, tn.clone(), tn);
                    }
                });
            if ui
                .small_button("📋 Example")
                .on_hover_text("Compila automaticamente un esempio JSON valido per questo tool")
                .clicked()
            {
                self.ai_hub_state.tool_args_json =
                    example_args_for_tool(&self.ai_hub_state.selected_tool).to_string();
            }
            ui.add_sized(
                [210.0, 20.0],
                egui::TextEdit::singleline(&mut self.ai_hub_state.tool_args_json).code_editor(),
            );
            if ui
                .add(egui::Button::new("▶ Execute MCP Tool").fill(theme::UE5_PLAY_GREEN))
                .clicked()
            {
                let parsed: Value = serde_json::from_str(&self.ai_hub_state.tool_args_json)
                    .unwrap_or_else(|_| json!({}));
                match mcp.call_tool(&self.ai_hub_state.selected_tool, &parsed) {
                    Ok(res) => {
                        self.ai_hub_state.last_tool_result =
                            serde_json::to_string_pretty(&res).unwrap_or_else(|_| res.to_string());
                        self.show_toast(format!(
                            "✓ MCP '{}' executed",
                            self.ai_hub_state.selected_tool
                        ));
                    }
                    Err(e) => {
                        self.ai_hub_state.last_tool_result = format!("ERROR: {}", e);
                    }
                }
            }
            if ui.small_button("Copy JSON").clicked() {
                ui.ctx()
                    .copy_text(self.ai_hub_state.last_tool_result.clone());
                self.show_toast("✓ Output JSON copiato!");
            }
            ui.small(format!("({}/{} tools)", filtered.len(), all_tools.len()));
        });

        // Quick 1-click MCP Resources bar (`engine://world/*`)
        ui.horizontal_wrapped(|ui| {
            ui.small(RichText::new("Resources:").color(theme::UE5_TEXT_MUTED));
            for (lbl, uri) in [
                ("Diagnostics", "engine://world/diagnostics"),
                ("Scene", "engine://world/scene"),
                ("Entities", "engine://world/entities"),
                ("Lights", "engine://world/lights"),
                ("Materials", "engine://world/materials"),
                ("Blueprints", "engine://world/blueprints"),
                ("Folders", "engine://world/folders"),
                ("Animation", "engine://animation/assets"),
                ("Hooks", "engine://world/hooks"),
            ] {
                if ui.small_button(lbl).on_hover_text(uri).clicked() {
                    match mcp.read_resource(uri) {
                        Ok(res) => {
                            self.ai_hub_state.last_tool_result = res
                                .pointer("/contents/0/text")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string())
                                .unwrap_or_else(|| {
                                    serde_json::to_string_pretty(&res).unwrap_or_default()
                                });
                        }
                        Err(e) => self.ai_hub_state.last_tool_result = format!("ERROR: {}", e),
                    }
                }
            }
        });

        if let Some((_, desc)) = all_tools
            .iter()
            .find(|(n, _)| n == &self.ai_hub_state.selected_tool)
        {
            ui.small(RichText::new(desc).color(Color32::from_rgb(168, 182, 202)));
        }
        ui.separator();
        egui::ScrollArea::vertical()
            .id_salt("ai_hub_mcp_out")
            .show(ui, |ui| {
                ui.monospace(&self.ai_hub_state.last_tool_result);
            });
    }

    fn draw_ai_hub_hooks_inspector(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.small("Hook:");
            ui.add_sized(
                [160.0, 20.0],
                egui::TextEdit::singleline(&mut self.ai_hub_state.hook_name_input),
            );
            ui.small("Payload JSON:");
            ui.add_sized(
                [195.0, 20.0],
                egui::TextEdit::singleline(&mut self.ai_hub_state.hook_payload_json).code_editor(),
            );
            if ui
                .add(egui::Button::new("⚡ Fire Hook").fill(theme::UE5_ACCENT))
                .clicked()
            {
                let payload: Value = serde_json::from_str(&self.ai_hub_state.hook_payload_json)
                    .unwrap_or_else(|_| json!({}));
                self.ctx
                    .hooks
                    .do_action(&self.ai_hub_state.hook_name_input, "ai_hub", &payload);
                self.blueprints
                    .write()
                    .dispatch_hook(&self.ai_hub_state.hook_name_input, &self.ctx);
                self.ai_hub_state.last_hook_status =
                    format!("✓ Fired '{}'", self.ai_hub_state.hook_name_input);
                self.show_toast(format!(
                    "⚡ Fired Hook '{}'",
                    self.ai_hub_state.hook_name_input
                ));
            }
            if !self.ai_hub_state.last_hook_status.is_empty() {
                ui.colored_label(
                    Color32::from_rgb(122, 224, 156),
                    &self.ai_hub_state.last_hook_status,
                );
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.small(RichText::new("Quick Presets:").color(theme::UE5_TEXT_MUTED));
            for (h, pl) in [
                (
                    "horror.pickup_item",
                    "{\"level\":\"Mansion\",\"item\":\"SwordKey\"}",
                ),
                ("ui.remake_use", "{\"slot\":0,\"source\":\"hub\"}"),
                ("physics.impact", "{\"impulse\":12.5,\"surface\":\"stone\"}"),
            ] {
                if ui.small_button(h).clicked() {
                    self.ai_hub_state.hook_name_input = h.into();
                    self.ai_hub_state.hook_payload_json = pl.into();
                }
            }
            ui.separator();
            ui.add_sized(
                [140.0, 18.0],
                egui::TextEdit::singleline(&mut self.ai_hub_state.hook_filter)
                    .hint_text("🔍 Filter feed..."),
            );
        });
        ui.separator();
        let recent = self.ctx.hooks.recent_hooks();
        let hf = self.ai_hub_state.hook_filter.trim().to_lowercase();
        ui.small(format!("Recent Hook Executions ({}):", recent.len()));
        egui::ScrollArea::vertical()
            .id_salt("ai_hub_hooks_list")
            .show(ui, |ui| {
                for (h, src) in recent.iter().rev().take(40) {
                    if !hf.is_empty()
                        && !h.to_lowercase().contains(&hf)
                        && !src.to_lowercase().contains(&hf)
                    {
                        continue;
                    }
                    ui.monospace(format!("  ⚡ {:<34}  (source: {})", h, src));
                }
            });
    }

    fn draw_ai_hub_cli_configs(&mut self, ui: &mut egui::Ui, mcp: &engine_ai::McpServer) {
        let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let cli_exe = engine_ai::integrations::detect_cli_exe(&cwd);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(egui::Button::new("⚡ Export All AI Configs").fill(theme::UE5_ADD_GREEN))
                .on_hover_text("Write .mcp.json + ai_configs/* for Antigravity, Claude Code, Codex, LM Studio & Unsloth")
                .clicked()
            {
                match engine_ai::integrations::write_all_ai_configs(&cwd, &cli_exe, "127.0.0.1:7777") {
                    Ok(paths) => {
                        self.show_toast(format!("✓ Esportati {} file AI in .mcp.json & ai_configs/", paths.len()));
                    }
                    Err(e) => self.ctx.logger.error("AI-MCP", format!("Export failed: {}", e)),
                }
            }
            if ui.small_button("Copy Antigravity").clicked() {
                ui.ctx().copy_text(engine_ai::integrations::antigravity_mcp_json(&cli_exe, "127.0.0.1:7777"));
                self.show_toast("✓ Config MCP Antigravity copiata!");
            }
            if ui.small_button("Copy Claude Code").clicked() {
                ui.ctx().copy_text(engine_ai::integrations::claude_code_mcp_json(&cli_exe, "127.0.0.1:7777"));
                self.show_toast("✓ Config .mcp.json Claude Code copiata!");
            }
            if ui.small_button("Copy Codex TOML").clicked() {
                ui.ctx().copy_text(engine_ai::integrations::codex_config_toml(&cli_exe, "127.0.0.1:7777"));
                self.show_toast("✓ Config Codex TOML copiata!");
            }
            if ui.small_button("Copy LM Studio").clicked() {
                ui.ctx().copy_text(engine_ai::integrations::lmstudio_mcp_json(&cli_exe, "127.0.0.1:7777"));
                self.show_toast("✓ Config MCP LM Studio copiata!");
            }
            if ui.small_button("Copy Unsloth (.py)").clicked() {
                ui.ctx().copy_text(engine_ai::integrations::unsloth_lmstudio_python_agent("127.0.0.1:7777"));
                self.show_toast("✓ Script Python Unsloth copiato!");
            }
        });
        ui.separator();

        // Embedded Interactive Engine CLI Console
        ui.horizontal(|ui| {
            ui.strong(">_ CLI:");
            let te = ui.add_sized(
                [(ui.available_width() - 120.0).max(180.0), 22.0],
                egui::TextEdit::singleline(&mut self.ai_hub_state.cli_input)
                    .code_editor()
                    .hint_text("help | diag | tools | hooks | folders | mkdir A/B | call engine.list_entities {} | undo"),
            );
            let run = ui.button("Run").clicked()
                || (te.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
            if ui.small_button("Clear").clicked() {
                self.ai_hub_state.cli_output.clear();
            }
            if run {
                let line = std::mem::take(&mut self.ai_hub_state.cli_input);
                let out = run_embedded_cli_command(&line, mcp);
                self.ai_hub_state.cli_output.push_str(&format!("$ {}\n{}\n", line, out));
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("ai_hub_cli_ref")
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.monospace(&self.ai_hub_state.cli_output);
            });
    }

    fn draw_ai_hub_activity_feed(&mut self, ui: &mut egui::Ui) {
        let agents: Vec<(String, String)> = self
            .ai_coord
            .agents
            .read()
            .values()
            .map(|a| (a.agent_id.clone(), a.role.clone()))
            .collect();
        if !agents.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.small("Connected Agents:");
                for (id, role) in &agents {
                    ui.colored_label(
                        Color32::from_rgb(92, 224, 152),
                        format!("● {} ({})", id, role),
                    );
                }
            });
            ui.separator();
        }
        egui::ScrollArea::vertical().id_salt("ai_hub_activity").show(ui, |ui| {
            let recent = self.ai_coord.recent_activity(40);
            if recent.is_empty() {
                ui.small("In attesa di connessioni AI... Usa 'MCP Playground', 'Live CLI' oppure collega Antigravity / Claude Code / Codex / LM Studio su http://127.0.0.1:7777");
            }
            for act in recent {
                ui.monospace(format!(
                    "[{}] {}: {} -> {}",
                    act.timestamp.format("%H:%M:%S"),
                    act.agent_id,
                    act.tool,
                    act.summary
                ));
            }
        });
    }
}

fn run_embedded_cli_command(raw: &str, mcp: &engine_ai::McpServer) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut parts = trimmed.splitn(3, ' ');
    let cmd = parts.next().unwrap_or("").to_lowercase();
    let arg1 = parts.next().unwrap_or("");
    let arg2 = parts.next().unwrap_or("");

    match cmd.as_str() {
        "help" => [
            "Commands:",
            "  diag | status          -> Live engine telemetry (entities, lights, materials, BPs, hooks)",
            "  tools [filter]         -> List registered MCP tools",
            "  hooks                  -> Show recent WordPress-style hook activity",
            "  folders                -> List recursive Content/ folders",
            "  mkdir <A/B, C>         -> Create nested or batch Content/ folders",
            "  call <tool> [json]     -> Execute any MCP tool directly",
            "  undo | redo            -> Undo or redo last world edit",
        ]
        .join("\n"),
        "diag" | "status" => mcp
            .call_tool("engine.engine_diagnostics", &json!({}))
            .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
            .unwrap_or_else(|e| format!("ERR: {}", e)),
        "tools" => {
            let f = arg1.to_lowercase();
            let list: Vec<String> = mcp
                .tools_manifest()
                .as_array()
                .cloned()
                .unwrap_or_default()
                .into_iter()
                .filter_map(|t| t.get("name")?.as_str().map(|s| s.to_string()))
                .filter(|n| f.is_empty() || n.to_lowercase().contains(&f))
                .collect();
            format!("{} tools:\n  {}", list.len(), list.join("\n  "))
        }
        "hooks" => mcp
            .call_tool("engine.list_hooks", &json!({ "limit": 20 }))
            .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
            .unwrap_or_else(|e| format!("ERR: {}", e)),
        "folders" => mcp
            .call_tool("engine.list_content_folders", &json!({}))
            .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
            .unwrap_or_else(|e| format!("ERR: {}", e)),
        "mkdir" => mcp
            .call_tool("engine.create_content_folder", &json!({ "path": format!("{} {}", arg1, arg2).trim() }))
            .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
            .unwrap_or_else(|e| format!("ERR: {}", e)),
        "skmeshes" => mcp
            .call_tool("engine.list_skeletal_meshes", &json!({}))
            .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
            .unwrap_or_else(|e| format!("ERR: {}", e)),
        "anims" => mcp
            .call_tool("engine.list_animation_assets", &json!({}))
            .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
            .unwrap_or_else(|e| format!("ERR: {}", e)),
        "mkabp" => {
            let name = if arg1.is_empty() { "ABP_Character" } else { arg1 };
            let sk = if arg2.is_empty() { "SK_Mannequin_UE5" } else { arg2 };
            mcp.call_tool("engine.create_anim_blueprint", &json!({ "name": name, "target_skeletal_mesh": sk }))
                .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
                .unwrap_or_else(|e| format!("ERR: {}", e))
        }
        "mkmontage" => {
            let name = if arg1.is_empty() { "AM_Montage" } else { arg1 };
            let args = if arg2.is_empty() {
                json!({ "name": name })
            } else {
                json!({ "name": name, "source_animation": arg2 })
            };
            mcp.call_tool("engine.create_anim_montage", &args)
                .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
                .unwrap_or_else(|e| format!("ERR: {}", e))
        }
        "undo" => mcp
            .call_tool("engine.undo", &json!({}))
            .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
            .unwrap_or_else(|e| format!("ERR: {}", e)),
        "redo" => mcp
            .call_tool("engine.redo", &json!({}))
            .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
            .unwrap_or_else(|e| format!("ERR: {}", e)),
        "call" => {
            let json_str = if arg2.is_empty() { "{}" } else { arg2 };
            let parsed: Value = serde_json::from_str(json_str).unwrap_or_else(|_| json!({}));
            mcp.call_tool(arg1, &parsed)
                .map(|v| serde_json::to_string_pretty(&v).unwrap_or_default())
                .unwrap_or_else(|e| format!("ERR: {}", e))
        }
        _ => format!("Unknown CLI command '{}'. Type 'help' for available commands.", cmd),
    }
}
