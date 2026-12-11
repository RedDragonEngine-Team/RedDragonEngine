//! Machine-Readable UI Agent MCP Tools (`engine_ai::ui_tools`).
//! Exposes deterministic, idempotent tools for AI Agents to inspect, refactor, theme, validate,
//! and runtime-control UMG Widget Blueprints (`.ui.json`) with Pre/Post Validation Hooks:
//! - `ui.inspect_tree`
//! - `ui.apply_theme`
//! - `ui.validate_layout`
//! - `ui.refactor_widget`
//! - `ui.control_view`

use crate::McpServer;
use engine_ui::agent_ui::{apply_theme_to_tree, lint_ui_layout, UiThemeAsset};
use engine_ui::UiTree;
use serde_json::{json, Value};
use std::path::Path;

impl McpServer {
    /// Dispatches `ui.*` MCP tools. Returns `Some(Result<Value>)` if handled.
    pub(crate) fn try_call_ui_tool(
        &self,
        agent_id: &str,
        name: &str,
        args: &Value,
    ) -> Option<anyhow::Result<Value>> {
        match name {
            "ui.inspect_tree" => Some(self.tool_ui_inspect_tree(agent_id, args)),
            "ui.apply_theme" => Some(self.tool_ui_apply_theme(agent_id, args)),
            "ui.validate_layout" => Some(self.tool_ui_validate_layout(agent_id, args)),
            "ui.refactor_widget" => Some(self.tool_ui_refactor_widget(agent_id, args)),
            "ui.control_view" => Some(self.tool_ui_control_view(agent_id, args)),
            "ui.profile_tree" => Some(self.tool_ui_profile_tree(agent_id, args)),
            "ui.list_themes" => Some(self.tool_ui_list_themes(agent_id)),
            "engine.memory_inspector" => Some(self.tool_engine_memory_inspector(agent_id, args)),
            "vfx.list_modules" => Some(self.tool_vfx_list_modules(agent_id, args)),
            "vfx.validate_pack" => Some(self.tool_vfx_validate_pack(agent_id, args)),
            "vault.search" => Some(self.tool_vault_search(agent_id, args)),
            "vault.list_categories" => Some(self.tool_vault_list_categories(agent_id)),
            "vault.inspect" => Some(self.tool_vault_inspect(agent_id, args)),
            "vault.resolve_dependencies" => {
                Some(self.tool_vault_resolve_dependencies(agent_id, args))
            }
            "vault.validate" => Some(self.tool_vault_validate(agent_id, args)),
            "vfx.create_variant" => Some(self.tool_vfx_create_variant(agent_id, args)),
            "skill.create_asset" => Some(self.tool_skill_create_asset(agent_id, args)),
            _ => None,
        }
    }

    fn tool_ui_inspect_tree(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let path = args
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'path' to .ui.json asset"))?;
        let tree = UiTree::load_from_file(Path::new(path))?;
        self.coordinator.record_activity(
            agent_id,
            "ui.inspect_tree",
            format!("Inspected UI asset {}", path),
            &self.ctx,
        );
        Ok(json!({
            "path": path,
            "widget_count": tree.widgets.len(),
            "roots": tree.roots,
            "widgets": tree.widgets,
            "theme_presets": ["ue5_dark", "survival_horror", "high_contrast"]
        }))
    }

    fn tool_ui_apply_theme(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let path = args
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'path' to .ui.json asset"))?;
        let theme_name = args
            .get("theme")
            .and_then(|v| v.as_str())
            .unwrap_or("ue5_dark");
        let theme = UiThemeAsset::by_name(theme_name);

        let mut tree = UiTree::load_from_file(Path::new(path))?;
        let modified = apply_theme_to_tree(&mut tree, &theme);

        // Pre-save validation hook + save
        let report = lint_ui_layout(&tree, 1920.0, 1080.0, "16:9");
        self.ctx.hooks.do_action(
            "ui.pre_save_validate",
            agent_id,
            &json!({ "path": path, "errors": report.error_count, "warnings": report.warning_count }),
        );
        tree.save_to_file(Path::new(path))?;
        self.ctx.hooks.do_action(
            "ui.post_modify_lint",
            agent_id,
            &json!({ "path": path, "theme": theme.name, "modified": modified, "report": report }),
        );
        self.coordinator.record_activity(
            agent_id,
            "ui.apply_theme",
            format!("Applied {} to {} ({} widgets)", theme.name, path, modified),
            &self.ctx,
        );
        Ok(json!({
            "path": path,
            "theme": theme.name,
            "widgets_modified": modified,
            "validation": report
        }))
    }

    fn tool_ui_validate_layout(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let path = args
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'path' to .ui.json asset"))?;
        let tree = UiTree::load_from_file(Path::new(path))?;
        let presets = [
            (1920.0, 1080.0, "16:9"),
            (2560.0, 1080.0, "21:9"),
            (1920.0, 1200.0, "16:10"),
            (1280.0, 960.0, "4:3"),
        ];
        let reports: Vec<_> = presets
            .iter()
            .map(|(w, h, lbl)| lint_ui_layout(&tree, *w, *h, lbl))
            .collect();
        let total_errors: usize = reports.iter().map(|r| r.error_count).sum();
        let total_warnings: usize = reports.iter().map(|r| r.warning_count).sum();
        self.ctx.hooks.do_action(
            "ui.post_modify_lint",
            agent_id,
            &json!({ "path": path, "total_errors": total_errors, "total_warnings": total_warnings }),
        );
        self.coordinator.record_activity(
            agent_id,
            "ui.validate_layout",
            format!(
                "Validated {} ({} errors, {} warnings)",
                path, total_errors, total_warnings
            ),
            &self.ctx,
        );
        Ok(json!({
            "path": path,
            "total_errors": total_errors,
            "total_warnings": total_warnings,
            "reports": reports
        }))
    }

    fn tool_ui_refactor_widget(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let path = args
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'path' to .ui.json asset"))?;
        let target = args
            .get("target")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'target' (semantic_tag or widget name)"))?;

        let mut tree = UiTree::load_from_file(Path::new(path))?;
        let mut found = false;
        for w in tree.widgets.values_mut() {
            if w.semantic_tag.as_deref() == Some(target) || w.name == target {
                if let Some(tag) = args.get("semantic_tag").and_then(|v| v.as_str()) {
                    w.semantic_tag = Some(tag.into());
                }
                if let Some(op) = args.get("opacity").and_then(|v| v.as_f64()) {
                    w.style.opacity = (op as f32).clamp(0.0, 1.0);
                }
                if let Some(vis) = args.get("visible").and_then(|v| v.as_bool()) {
                    w.visible = vis;
                }
                if let Some(r) = args.get("rect").and_then(|v| v.as_array()) {
                    if r.len() == 4 {
                        w.rect.x = r[0].as_f64().unwrap_or(w.rect.x as f64) as f32;
                        w.rect.y = r[1].as_f64().unwrap_or(w.rect.y as f64) as f32;
                        w.rect.width = r[2].as_f64().unwrap_or(w.rect.width as f64) as f32;
                        w.rect.height = r[3].as_f64().unwrap_or(w.rect.height as f64) as f32;
                    }
                }
                found = true;
                break;
            }
        }
        if !found {
            anyhow::bail!(
                "Widget '{}' not found by semantic_tag or name in '{}'",
                target,
                path
            );
        }
        tree.save_to_file(Path::new(path))?;
        let report = lint_ui_layout(&tree, 1920.0, 1080.0, "16:9");
        self.coordinator.record_activity(
            agent_id,
            "ui.refactor_widget",
            format!("Refactored '{}' in {}", target, path),
            &self.ctx,
        );
        Ok(json!({ "updated": true, "target": target, "validation": report }))
    }

    fn tool_ui_control_view(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let semantic_tag = args
            .get("semantic_tag")
            .and_then(|v| v.as_str())
            .unwrap_or("UI.Screen.MainMenu");
        let command = args
            .get("command")
            .and_then(|v| v.as_str())
            .unwrap_or("OpenView");
        self.ctx.hooks.do_action(
            "ui.control_view",
            agent_id,
            &json!({ "semantic_tag": semantic_tag, "command": command }),
        );
        self.coordinator
            .pending_editor_actions
            .write()
            .push_back(json!({
                "action": "ui_control_view",
                "semantic_tag": semantic_tag,
                "command": command
            }));
        Ok(json!({ "queued": true, "semantic_tag": semantic_tag, "command": command }))
    }

    fn tool_ui_profile_tree(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let path = args
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'path' to .ui.json asset"))?;
        let w = args.get("width").and_then(|v| v.as_f64()).unwrap_or(1920.0) as f32;
        let h = args
            .get("height")
            .and_then(|v| v.as_f64())
            .unwrap_or(1080.0) as f32;
        let tree = UiTree::load_from_file(Path::new(path))?;
        let mut cache = engine_ui::layout::UiLayoutCache::default();
        let mut paint = engine_ui::paint::UiPaintCompiler::new();
        let draw_list = cache.get_or_build(&tree, w, h).to_vec();
        let vp = engine_ui::UiRect {
            x: 0.0,
            y: 0.0,
            width: w,
            height: h,
        };
        let pstats = paint.compile(&draw_list, vp, 1);
        let snap =
            engine_ui::builder::UiDebuggerSnapshot::capture(&tree, &cache, &draw_list, pstats, vp);
        self.coordinator.record_activity(
            agent_id,
            "ui.profile_tree",
            format!("Profiled UI asset {}", path),
            &self.ctx,
        );
        Ok(json!(snap))
    }

    fn tool_ui_list_themes(&self, agent_id: &str) -> anyhow::Result<Value> {
        let reg = engine_ui::style::ThemeRegistry::with_builtin_themes();
        let names: Vec<&String> = reg.themes.keys().collect();
        self.coordinator.record_activity(
            agent_id,
            "ui.list_themes",
            "Listed built-in UI themes",
            &self.ctx,
        );
        Ok(json!({ "active": reg.active_theme, "themes": names }))
    }

    fn tool_engine_memory_inspector(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let top_n = args.get("top_n").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
        let snap = self.ctx.memory_inspector_snapshot(top_n);
        self.coordinator.record_activity(
            agent_id,
            "engine.memory_inspector",
            "Captured live AssetRegistry memory snapshot",
            &self.ctx,
        );
        Ok(json!(snap))
    }

    fn tool_vfx_list_modules(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
        let reg = engine_render::niagara::vfx_studio::VfxModuleRegistry::with_builtin_modules();
        let found: Vec<_> = reg.search(query).into_iter().cloned().collect();
        self.coordinator.record_activity(
            agent_id,
            "vfx.list_modules",
            format!("Listed {} VFX modules", found.len()),
            &self.ctx,
        );
        Ok(json!({ "query": query, "modules": found }))
    }

    fn tool_vfx_validate_pack(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let path = args
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'path' to ContentPack JSON"))?;
        let text = std::fs::read_to_string(path)?;
        let reg = engine_render::niagara::vfx_studio::VfxModuleRegistry::with_builtin_modules();
        let pack = engine_render::niagara::skill_pack::ContentPackArchive::from_json_validated(
            &text, &reg,
        )?;
        self.coordinator.record_activity(
            agent_id,
            "vfx.validate_pack",
            format!("Validated ContentPack {}", pack.manifest.pack_id),
            &self.ctx,
        );
        Ok(json!({
            "valid": true,
            "pack_id": pack.manifest.pack_id,
            "vfx_count": pack.vfx_assets.len(),
            "skill_count": pack.skill_assets.len()
        }))
    }

    fn tool_vault_search(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let index = engine_assets::dragonvault::open_default_dragonvault(None)?;
        let q = engine_assets::dragonvault::VaultQuery {
            text: args
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            category: args
                .get("category")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            content_type: args
                .get("content_type")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            provider: args
                .get("provider")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
            limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(25) as usize,
            offset: args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize,
            ..Default::default()
        };
        let page = index.search(&q);
        self.coordinator.record_activity(
            agent_id,
            "vault.search",
            format!(
                "DragonVault search '{}' -> {} matches",
                q.text, page.total_matches
            ),
            &self.ctx,
        );
        Ok(json!(page))
    }

    fn tool_vault_list_categories(&self, agent_id: &str) -> anyhow::Result<Value> {
        let index = engine_assets::dragonvault::open_default_dragonvault(None)?;
        let counts = index.category_counts();
        let all_types = index.type_registry.all_categories();
        self.coordinator.record_activity(
            agent_id,
            "vault.list_categories",
            format!("Listed {} DragonVault categories", counts.len()),
            &self.ctx,
        );
        Ok(json!({
            "indexed_total": index.len(),
            "indexed_categories": counts,
            "registered_categories": all_types,
        }))
    }

    fn tool_vault_inspect(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let id = args
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'id' (ContentId)"))?;
        let index = engine_assets::dragonvault::open_default_dragonvault(None)?;
        let meta = index
            .get(id)
            .ok_or_else(|| anyhow::anyhow!("Asset '{}' not found in DragonVault", id))?;
        let caps: std::collections::HashSet<String> = [
            "render.vfx",
            "render.vulkan",
            "render.pbr",
            "gameplay.gas",
            "ui.core",
            "audio.core",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let compat = engine_assets::dragonvault::inspect_compatibility(
            &index,
            id,
            &engine_core::plugin_sdk::SemVer::new(0, 2, 0),
            &caps,
        )?;
        self.coordinator.record_activity(
            agent_id,
            "vault.inspect",
            format!("Inspected DragonVault asset {}", id),
            &self.ctx,
        );
        Ok(json!({ "metadata": meta, "compatibility": compat }))
    }

    fn tool_vault_resolve_dependencies(
        &self,
        agent_id: &str,
        args: &Value,
    ) -> anyhow::Result<Value> {
        let roots: Vec<String> = args
            .get("root_ids")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let index = engine_assets::dragonvault::open_default_dragonvault(None)?;
        let closure = engine_assets::dragonvault::resolve_selective_package_closure(&index, &roots);
        self.coordinator.record_activity(
            agent_id,
            "vault.resolve_dependencies",
            format!(
                "Resolved {} assets ({} excluded from catalog)",
                closure.included_ids.len(),
                closure.excluded_catalog_count
            ),
            &self.ctx,
        );
        Ok(json!(closure))
    }

    fn tool_vault_validate(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let path = args
            .get("path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'path' to VaultContentPack JSON"))?;
        let text = std::fs::read_to_string(path)?;
        let pack: engine_assets::dragonvault::VaultContentPack = serde_json::from_str(&text)?;
        let reg = engine_assets::dragonvault::ContentTypeRegistry::with_builtin_types();
        pack.validate(&reg)?;
        self.coordinator.record_activity(
            agent_id,
            "vault.validate",
            format!("Validated VaultContentPack {}", pack.pack_id),
            &self.ctx,
        );
        Ok(json!({
            "valid": true,
            "pack_id": pack.pack_id,
            "entries": pack.entries.len(),
            "declarative_only": pack.declarative_only,
        }))
    }

    fn tool_vfx_create_variant(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let base_id = args
            .get("base_id")
            .and_then(|v| v.as_str())
            .unwrap_or("rde.official.vfx.eclipse_crescent");
        let new_id = args
            .get("new_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'new_id'"))?;
        let _ = engine_assets::dragonvault::ContentId::parse(new_id)?;
        let intensity = args
            .get("intensity")
            .and_then(|v| v.as_f64())
            .unwrap_or(6.5) as f32;
        let out_path = args.get("out_path").and_then(|v| v.as_str());
        let variant = json!({
            "schema_version": 1,
            "asset_id": new_id,
            "base_asset_id": base_id,
            "overrides": { "Intensity": intensity },
            "shared_base_resources": true
        });
        if let Some(p) = out_path {
            if let Some(parent) = Path::new(p).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(p, serde_json::to_string_pretty(&variant)?)?;
        }
        self.coordinator.record_activity(
            agent_id,
            "vfx.create_variant",
            format!("Created VFX variant {} from {}", new_id, base_id),
            &self.ctx,
        );
        Ok(variant)
    }

    fn tool_skill_create_asset(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let skill_id = args
            .get("skill_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("Missing 'skill_id'"))?;
        let _ = engine_assets::dragonvault::ContentId::parse(skill_id)?;
        let display_name = args
            .get("display_name")
            .and_then(|v| v.as_str())
            .unwrap_or("Custom Skill");
        let vfx_id = args
            .get("vfx_asset_id")
            .and_then(|v| v.as_str())
            .unwrap_or("rde.official.vfx.celestial_wave");
        let skill = json!({
            "schema_version": 1,
            "skill_id": skill_id,
            "display_name": display_name,
            "category": args.get("category").and_then(|v| v.as_str()).unwrap_or("Offense"),
            "cooldown_s": args.get("cooldown_s").and_then(|v| v.as_f64()).unwrap_or(6.0),
            "base_damage": args.get("base_damage").and_then(|v| v.as_f64()).unwrap_or(120.0),
            "phases": [
                { "phase": "Release", "duration_s": 1.0, "vfx_asset_id": vfx_id, "damage_multiplier": 1.0 }
            ]
        });
        if let Some(p) = args.get("out_path").and_then(|v| v.as_str()) {
            if let Some(parent) = Path::new(p).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(p, serde_json::to_string_pretty(&skill)?)?;
        }
        self.coordinator.record_activity(
            agent_id,
            "skill.create_asset",
            format!("Created SkillAsset {} referencing {}", skill_id, vfx_id),
            &self.ctx,
        );
        Ok(skill)
    }
}
