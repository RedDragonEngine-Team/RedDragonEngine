//! Modular AI Agents Hub Panel (`app/panels/ai_agents_hub.rs`).
//! Studio-grade AI Integration Center inside the Editor Bottom Drawer:
//! - Tab 1: **MCP Playground** — Browse all registered MCP tools, edit JSON args, execute live against the Engine!
//! - Tab 2: **Hooks Inspector** — Inspect recent WordPress-style hooks & fire custom Action hooks with JSON payloads!
//! - Tab 3: **CLI & Configs** — One-click export for Antigravity, Claude Code, Codex, LM Studio, Unsloth + CLI cheat sheet!
//! - Tab 4: **Agent Activity** — Real-time multi-agent coordinator feed!

use crate::{theme, EditorApp};
use egui::Color32;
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
    pub tool_args_json: String,
    pub last_tool_result: String,
    pub hook_name_input: String,
    pub hook_payload_json: String,
    pub last_hook_status: String,
}

impl Default for AiAgentsHubState {
    fn default() -> Self {
        Self {
            tab: AiHubSubTab::McpPlayground,
            selected_tool: "engine.get_scene_snapshot".into(),
            tool_args_json: "{}".into(),
            last_tool_result: "Select any MCP tool and click '▶ Execute MCP Tool' to run it live.".into(),
            hook_name_input: "ui.remake_use".into(),
            hook_payload_json: "{\"source\":\"editor_hub\"}".into(),
            last_hook_status: String::new(),
        }
    }
}

impl EditorApp {
    /// Renders the complete, modular AI Agents Hub (MCP Playground, Hooks Inspector, CLI & Activity).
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
            ui.selectable_value(&mut self.ai_hub_state.tab, AiHubSubTab::McpPlayground, "🛠 MCP Playground");
            ui.selectable_value(&mut self.ai_hub_state.tab, AiHubSubTab::HooksInspector, "🪝 Hooks Inspector");
            ui.selectable_value(&mut self.ai_hub_state.tab, AiHubSubTab::CliConfigs, "⌨ CLI & Configs");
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
            AiHubSubTab::CliConfigs => self.draw_ai_hub_cli_configs(ui),
            AiHubSubTab::ActivityFeed => self.draw_ai_hub_activity_feed(ui),
        }
    }

    fn draw_ai_hub_mcp_playground(&mut self, ui: &mut egui::Ui, mcp: &engine_ai::McpServer) {
        let manifest = mcp.tools_manifest();
        let tool_names: Vec<(String, String)> = manifest
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| {
                        let n = t.get("name")?.as_str()?.to_string();
                        let d = t.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string();
                        Some((n, d))
                    })
                    .collect()
            })
            .unwrap_or_default();

        ui.horizontal(|ui| {
            ui.small("MCP Tool:");
            egui::ComboBox::from_id_salt("ai_hub_mcp_tool")
                .selected_text(&self.ai_hub_state.selected_tool)
                .width(230.0)
                .show_ui(ui, |ui| {
                    for (tn, _) in &tool_names {
                        ui.selectable_value(&mut self.ai_hub_state.selected_tool, tn.clone(), tn);
                    }
                });
            ui.small("Args JSON:");
            ui.add_sized(
                [220.0, 20.0],
                egui::TextEdit::singleline(&mut self.ai_hub_state.tool_args_json).code_editor(),
            );
            if ui
                .add(egui::Button::new("▶ Execute MCP Tool").fill(theme::UE5_PLAY_GREEN))
                .clicked()
            {
                let parsed: Value = serde_json::from_str(&self.ai_hub_state.tool_args_json).unwrap_or_else(|_| json!({}));
                match mcp.call_tool(&self.ai_hub_state.selected_tool, &parsed) {
                    Ok(res) => {
                        self.ai_hub_state.last_tool_result =
                            serde_json::to_string_pretty(&res).unwrap_or_else(|_| res.to_string());
                        self.show_toast(format!("✓ MCP '{}' executed", self.ai_hub_state.selected_tool));
                    }
                    Err(e) => {
                        self.ai_hub_state.last_tool_result = format!("ERROR: {}", e);
                    }
                }
            }
            ui.small(format!("({} tools)", tool_names.len()));
        });

        if let Some((_, desc)) = tool_names.iter().find(|(n, _)| n == &self.ai_hub_state.selected_tool) {
            ui.small(desc);
        }
        egui::ScrollArea::vertical().id_salt("ai_hub_mcp_out").show(ui, |ui| {
            ui.monospace(&self.ai_hub_state.last_tool_result);
        });
    }

    fn draw_ai_hub_hooks_inspector(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.small("Hook:");
            ui.add_sized(
                [170.0, 20.0],
                egui::TextEdit::singleline(&mut self.ai_hub_state.hook_name_input),
            );
            ui.small("Payload JSON:");
            ui.add_sized(
                [210.0, 20.0],
                egui::TextEdit::singleline(&mut self.ai_hub_state.hook_payload_json).code_editor(),
            );
            if ui
                .add(egui::Button::new("⚡ Fire Hook").fill(theme::UE5_ACCENT))
                .clicked()
            {
                let payload: Value =
                    serde_json::from_str(&self.ai_hub_state.hook_payload_json).unwrap_or_else(|_| json!({}));
                self.ctx
                    .hooks
                    .do_action(&self.ai_hub_state.hook_name_input, "ai_hub", &payload);
                self.blueprints
                    .write()
                    .dispatch_hook(&self.ai_hub_state.hook_name_input, &self.ctx);
                self.ai_hub_state.last_hook_status = format!(
                    "Fired '{}' with {}",
                    self.ai_hub_state.hook_name_input, payload
                );
                self.show_toast(format!("⚡ Fired Hook '{}'", self.ai_hub_state.hook_name_input));
            }
            if !self.ai_hub_state.last_hook_status.is_empty() {
                ui.colored_label(Color32::from_rgb(122, 224, 156), &self.ai_hub_state.last_hook_status);
            }
        });
        ui.separator();
        let recent = self.ctx.hooks.recent_hooks();
        ui.small(format!("Recent Hook Executions ({}):", recent.len()));
        egui::ScrollArea::vertical().id_salt("ai_hub_hooks_list").show(ui, |ui| {
            for (h, src) in recent.iter().rev().take(30) {
                ui.monospace(format!("  ⚡ {:<32}  (source: {})", h, src));
            }
        });
    }

    fn draw_ai_hub_cli_configs(&mut self, ui: &mut egui::Ui) {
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
                        self.ctx.logger.info("AI-MCP", format!("Exported {} AI integration files", paths.len()));
                    }
                    Err(e) => self.ctx.logger.error("AI-MCP", format!("Export failed: {}", e)),
                }
            }
            if ui.button("Copy Antigravity").clicked() {
                ui.ctx().copy_text(engine_ai::integrations::antigravity_mcp_json(&cli_exe, "127.0.0.1:7777"));
                self.show_toast("✓ Config MCP Antigravity copiata!");
            }
            if ui.button("Copy Claude Code").clicked() {
                ui.ctx().copy_text(engine_ai::integrations::claude_code_mcp_json(&cli_exe, "127.0.0.1:7777"));
                self.show_toast("✓ Config .mcp.json Claude Code copiata!");
            }
            if ui.button("Copy Codex TOML").clicked() {
                ui.ctx().copy_text(engine_ai::integrations::codex_config_toml(&cli_exe, "127.0.0.1:7777"));
                self.show_toast("✓ Config Codex TOML copiata!");
            }
            if ui.button("Copy LM Studio").clicked() {
                ui.ctx().copy_text(engine_ai::integrations::lmstudio_mcp_json(&cli_exe, "127.0.0.1:7777"));
                self.show_toast("✓ Config MCP LM Studio copiata!");
            }
            if ui.button("Copy Unsloth Agent (.py)").clicked() {
                ui.ctx().copy_text(engine_ai::integrations::unsloth_lmstudio_python_agent("127.0.0.1:7777"));
                self.show_toast("✓ Script Python Unsloth/LM Studio copiato!");
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().id_salt("ai_hub_cli_ref").show(ui, |ui| {
            ui.small("engine-cli Quick Reference (HTTP MCP: /mcp | OpenAI Tools: /openai/tools | Stdio: engine-cli mcp-stdio):");
            for cmd in [
                "engine-cli status                                 # Live Editor status & endpoints",
                "engine-cli tools --openai                         # Export OpenAI Function-Calling JSON schema",
                "engine-cli hooks                                  # List recent WordPress-style hooks",
                "engine-cli fire-hook ui.remake_use --payload '{}' # Fire any Action hook live into Editor",
                "engine-cli call engine.get_scene_snapshot         # Inspect full 3D scene via MCP",
                "engine-cli mcp-stdio                              # Start MCP JSON-RPC 2.0 stdio transport",
            ] {
                ui.monospace(cmd);
            }
        });
    }

    fn draw_ai_hub_activity_feed(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().id_salt("ai_hub_activity").show(ui, |ui| {
            let recent = self.ai_coord.recent_activity(30);
            if recent.is_empty() {
                ui.small("In attesa di connessioni AI... Usa 'MCP Playground' oppure collega Antigravity / Claude Code / Codex / LM Studio su http://127.0.0.1:7777");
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
