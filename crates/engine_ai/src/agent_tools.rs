//! Extended Agentic MCP Tools (`agent_tools.rs`):
//! Batch execution, spatial entity queries, deep entity inspection & cloning,
//! PBR material catalog, WordPress-style Hook inspection/firing, Undo/Redo,
//! recursive Content folder management, and live engine diagnostics.

use crate::McpServer;
use engine_core::project::ProjectManifest;
use glam::Vec3;
use serde_json::{json, Value};

impl McpServer {
    /// Dispatches the extended agentic MCP toolset. Returns `None` if `name` is not handled here.
    pub(crate) fn try_call_agent_tool(
        &self,
        agent_id: &str,
        name: &str,
        args: &Value,
    ) -> Option<anyhow::Result<Value>> {
        match name {
            "engine.batch_execute" => Some(self.tool_batch_execute(agent_id, args)),
            "engine.query_entities" => Some(self.tool_query_entities(args)),
            "engine.inspect_entity" => Some(self.tool_inspect_entity(args)),
            "engine.clone_entity" => Some(self.tool_clone_entity(agent_id, args)),
            "engine.undo" => Some(self.tool_undo(agent_id)),
            "engine.redo" => Some(self.tool_redo(agent_id)),
            "engine.list_content_folders" => Some(self.tool_list_content_folders(args)),
            "engine.create_content_folder" => Some(self.tool_create_content_folder(agent_id, args)),
            "engine.engine_diagnostics" => Some(self.tool_engine_diagnostics()),
            "engine.ai_evaluate_decision" => Some(tool_ai_evaluate_decision(args)),
            _ => None,
        }
    }

    fn tool_batch_execute(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        if let Err(reason) = self.coordinator.can_agent_mutate(agent_id, None) {
            anyhow::bail!("{reason}");
        }
        let ops = args
            .get("operations")
            .and_then(|v| v.as_array())
            .ok_or_else(|| anyhow::anyhow!("'operations' array is required"))?;
        let stop_on_error = args
            .get("stop_on_error")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let rollback_on_error = args
            .get("rollback_on_error")
            .and_then(|v| v.as_bool())
            .unwrap_or(stop_on_error);

        // Capture transactional snapshot for atomic rollback if any step fails (§8)
        let world_snap = self.ctx.world.read().clone();
        let mats_snap = self.ctx.materials.read().clone();

        let mut results = Vec::with_capacity(ops.len());
        let mut ok_count = 0usize;
        let mut err_count = 0usize;

        for (idx, op) in ops.iter().enumerate() {
            let tool = op.get("tool").and_then(|v| v.as_str()).unwrap_or("");
            if tool == "engine.batch_execute" {
                err_count += 1;
                results.push(json!({ "index": idx, "tool": tool, "ok": false, "error": "Nested batch_execute is disallowed" }));
                if stop_on_error || rollback_on_error {
                    break;
                }
                continue;
            }
            let op_args = op.get("args").cloned().unwrap_or_else(|| json!({}));
            if let Some(target_ent) = op_args
                .get("entity_name")
                .and_then(|v| v.as_str())
                .or_else(|| op_args.get("name").and_then(|v| v.as_str()))
            {
                if let Err(reason) = self
                    .coordinator
                    .can_agent_mutate(agent_id, Some(target_ent))
                {
                    err_count += 1;
                    results
                        .push(json!({ "index": idx, "tool": tool, "ok": false, "error": reason }));
                    if stop_on_error || rollback_on_error {
                        break;
                    }
                    continue;
                }
            }
            match self.call_tool(tool, &op_args) {
                Ok(val) => {
                    ok_count += 1;
                    results.push(json!({ "index": idx, "tool": tool, "ok": true, "result": val }));
                }
                Err(e) => {
                    err_count += 1;
                    results.push(
                        json!({ "index": idx, "tool": tool, "ok": false, "error": e.to_string() }),
                    );
                    if stop_on_error || rollback_on_error {
                        break;
                    }
                }
            }
        }
        let mut rolled_back = false;
        if err_count > 0 && rollback_on_error {
            *self.ctx.world.write() = world_snap;
            *self.ctx.materials.write() = mats_snap;
            rolled_back = true;
        }
        self.coordinator.record_activity(
            agent_id,
            "engine.batch_execute",
            format!(
                "Batch ran {} ops ({} ok, {} err, rolled_back={})",
                results.len(),
                ok_count,
                err_count,
                rolled_back
            ),
            &self.ctx,
        );
        Ok(json!({
            "executed": results.len(),
            "ok_count": ok_count,
            "error_count": err_count,
            "rolled_back": rolled_back,
            "results": results
        }))
    }

    fn tool_query_entities(&self, args: &Value) -> anyhow::Result<Value> {
        let tag_filter = args.get("tag").and_then(|v| v.as_str());
        let class_filter = args.get("class_name").and_then(|v| v.as_str());
        let name_sub = args
            .get("name_contains")
            .and_then(|v| v.as_str())
            .map(|s| s.to_lowercase());
        let near = args.get("near").and_then(|v| v.as_array()).and_then(|a| {
            if a.len() >= 3 {
                Some(Vec3::new(
                    a[0].as_f64()? as f32,
                    a[1].as_f64()? as f32,
                    a[2].as_f64()? as f32,
                ))
            } else {
                None
            }
        });
        let radius = args.get("radius").and_then(|v| v.as_f64()).unwrap_or(100.0) as f32;
        let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(100) as usize;

        let world = self.ctx.world.read();
        let mut out = Vec::new();
        for e in world.entities.values() {
            if let Some(t) = tag_filter {
                if !e.tags.contains(t) {
                    continue;
                }
            }
            if let Some(c) = class_filter {
                if e.class_name != c {
                    continue;
                }
            }
            if let Some(ref sub) = name_sub {
                if !e.name.to_lowercase().contains(sub) {
                    continue;
                }
            }
            let dist = near.map(|p| e.transform.position.distance(p));
            if let Some(d) = dist {
                if d > radius {
                    continue;
                }
            }
            out.push(json!({
                "id": e.id.to_string(),
                "name": e.name,
                "class_name": e.class_name,
                "position": e.transform.position.to_array(),
                "distance": dist,
                "mesh": e.mesh,
                "material": e.material,
                "has_light": e.light.is_some(),
                "tags": e.tags,
            }));
            if out.len() >= limit {
                break;
            }
        }
        Ok(json!({ "count": out.len(), "entities": out }))
    }

    fn tool_inspect_entity(&self, args: &Value) -> anyhow::Result<Value> {
        let name = args.get("name").and_then(|v| v.as_str());
        let id_str = args.get("id").and_then(|v| v.as_str());
        let world = self.ctx.world.read();
        let ent = if let Some(n) = name {
            world.find_by_name(n)
        } else if let Some(id_s) = id_str {
            world.entities.values().find(|e| e.id.to_string() == id_s)
        } else {
            anyhow::bail!("Provide either 'name' or 'id'")
        };
        let Some(e) = ent else {
            anyhow::bail!("Entity not found")
        };
        Ok(serde_json::to_value(e)?)
    }

    fn tool_clone_entity(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let src_name = args
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("'name' is required"))?;
        let offset = args
            .get("offset")
            .and_then(|v| v.as_array())
            .filter(|a| a.len() >= 3)
            .map(|a| {
                Vec3::new(
                    a[0].as_f64().unwrap_or(0.0) as f32,
                    a[1].as_f64().unwrap_or(0.0) as f32,
                    a[2].as_f64().unwrap_or(0.0) as f32,
                )
            })
            .unwrap_or(Vec3::new(1.5, 0.0, 0.0));

        let mut cloned = {
            let world = self.ctx.world.read();
            world
                .find_by_name(src_name)
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("Entity '{}' not found", src_name))?
        };
        cloned.id = uuid::Uuid::new_v4();
        cloned.name = args
            .get("new_name")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("{}_Clone", src_name));
        cloned.transform.position += offset;
        let out_name = cloned.name.clone();
        self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
        let new_id = self.ctx.world.write().spawn(cloned);
        self.coordinator.record_activity(
            agent_id,
            "engine.clone_entity",
            format!("Cloned '{}' -> '{}'", src_name, out_name),
            &self.ctx,
        );
        Ok(json!({ "entity_id": new_id.to_string(), "name": out_name }))
    }

    fn tool_undo(&self, agent_id: &str) -> anyhow::Result<Value> {
        let applied = {
            let mut w = self.ctx.world.write();
            self.ctx.undo.write().undo(&mut w)
        };
        if applied {
            self.coordinator.record_activity(
                agent_id,
                "engine.undo",
                "Reverted last world edit",
                &self.ctx,
            );
            Ok(json!({ "applied": true }))
        } else {
            Ok(json!({ "applied": false, "reason": "Undo stack empty" }))
        }
    }

    fn tool_redo(&self, agent_id: &str) -> anyhow::Result<Value> {
        let applied = {
            let mut w = self.ctx.world.write();
            self.ctx.undo.write().redo(&mut w)
        };
        if applied {
            self.coordinator.record_activity(
                agent_id,
                "engine.redo",
                "Re-applied world edit",
                &self.ctx,
            );
            Ok(json!({ "applied": true }))
        } else {
            Ok(json!({ "applied": false, "reason": "Redo stack empty" }))
        }
    }

    fn tool_list_content_folders(&self, args: &Value) -> anyhow::Result<Value> {
        let proj_name = args.get("project").and_then(|v| v.as_str());
        let projects = ProjectManifest::list_existing_projects();
        let proj = if let Some(pn) = proj_name {
            projects.into_iter().find(|p| p.name == pn)
        } else {
            projects.into_iter().next()
        };
        let Some(p) = proj else {
            return Ok(json!({ "project": null, "folders": [] }));
        };
        let folders = p.list_content_folders();
        Ok(json!({ "project": p.name, "count": folders.len(), "folders": folders }))
    }

    fn tool_create_content_folder(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let folder_spec = args.get("path").and_then(|v| v.as_str()).ok_or_else(|| {
            anyhow::anyhow!("'path' is required (supports nested A/B and comma-separated batches)")
        })?;
        let parent = args.get("parent").and_then(|v| v.as_str()).unwrap_or("");
        let proj_name = args.get("project").and_then(|v| v.as_str());
        let projects = ProjectManifest::list_existing_projects();
        let proj = if let Some(pn) = proj_name {
            projects.into_iter().find(|p| p.name == pn)
        } else {
            projects.into_iter().next()
        }
        .ok_or_else(|| anyhow::anyhow!("No existing project found on disk"))?;
        let created = proj.create_subfolders_batch(parent, folder_spec)?;
        self.coordinator.record_activity(
            agent_id,
            "engine.create_content_folder",
            format!("Created {} folders in {}", created.len(), proj.name),
            &self.ctx,
        );
        Ok(json!({ "project": proj.name, "created": created }))
    }

    fn tool_engine_diagnostics(&self) -> anyhow::Result<Value> {
        let (ent_count, light_count, level) = {
            let w = self.ctx.world.read();
            let lights = w.entities.values().filter(|e| e.light.is_some()).count();
            (w.entities.len(), lights, w.level_name.clone())
        };
        let mat_count = self.ctx.materials.read().list().len();
        let mesh_count = self.ctx.named_mesh_count();
        let bp_count = self.blueprints.read().graphs.len();
        let hooks_recent = self.ctx.hooks.recent_hooks().len();
        let agents = self.coordinator.agents.read().len();
        Ok(json!({
            "level": level,
            "entities": ent_count,
            "lights": light_count,
            "materials": mat_count,
            "meshes": mesh_count,
            "blueprints": bp_count,
            "recent_hooks": hooks_recent,
            "connected_agents": agents,
        }))
    }
}

/// JSON Schema declarations for the extended agentic MCP toolset.
pub fn agent_tools_manifest() -> Vec<Value> {
    vec![
        json!({
            "name": "engine.batch_execute",
            "description": "Execute multiple MCP tool calls sequentially in a single atomic request for high-speed scene/level generation.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "operations": { "type": "array", "items": { "type": "object", "properties": { "tool": { "type": "string" }, "args": { "type": "object" } }, "required": ["tool"] } },
                    "stop_on_error": { "type": "boolean" }
                },
                "required": ["operations"]
            }
        }),
        json!({
            "name": "engine.query_entities",
            "description": "Search/filter entities by tag, class_name, name_contains, or 3D spatial radius around near=[x,y,z].",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tag": { "type": "string" },
                    "class_name": { "type": "string" },
                    "name_contains": { "type": "string" },
                    "near": { "type": "array", "items": { "type": "number" } },
                    "radius": { "type": "number" },
                    "limit": { "type": "integer" }
                }
            }
        }),
        json!({
            "name": "engine.inspect_entity",
            "description": "Return full JSON details of a specific entity by name or id.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" }, "id": { "type": "string" } }
            }
        }),
        json!({
            "name": "engine.clone_entity",
            "description": "Duplicate an existing entity with optional new_name and [dx,dy,dz] offset.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "new_name": { "type": "string" },
                    "offset": { "type": "array", "items": { "type": "number" } }
                },
                "required": ["name"]
            }
        }),
        json!({
            "name": "engine.undo",
            "description": "Undo the last world edit on the undo stack.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "engine.redo",
            "description": "Redo the last undone world edit.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "engine.list_content_folders",
            "description": "Recursively list all Content/ folders and subfolders for a project on disk.",
            "inputSchema": { "type": "object", "properties": { "project": { "type": "string" } } }
        }),
        json!({
            "name": "engine.create_content_folder",
            "description": "Create nested (A/B/C) or batch comma-separated (Meshes, Textures) folders in Content/.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": { "type": "string" }, "parent": { "type": "string" }, "project": { "type": "string" } },
                "required": ["path"]
            }
        }),
        json!({
            "name": "engine.engine_diagnostics",
            "description": "Return live engine telemetry (entities, lights, materials, meshes, blueprints, hooks, agents).",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "engine.ai_evaluate_decision",
            "description": "Evaluate a validated BT, State Machine, State Tree, or Utility AI asset against a JSON object of boolean condition flags.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "asset_path": { "type": "string" },
                    "context": { "type": "object", "additionalProperties": { "type": "boolean" } }
                },
                "required": ["asset_path"]
            }
        }),
    ]
    .into_iter()
    .chain(crate::animation_tools::animation_tool_schemas())
    .collect()
}

fn tool_ai_evaluate_decision(args: &Value) -> anyhow::Result<Value> {
    let path = args
        .get("asset_path")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow::anyhow!("'asset_path' is required"))?;
    let asset =
        engine_gameplay::ai_framework::DecisionAsset::load(path).map_err(anyhow::Error::msg)?;
    let context = args.get("context").and_then(Value::as_object);
    let mut runtime = engine_gameplay::ai_framework::DecisionRuntime::default();
    let choice = runtime
        .evaluate(
            &asset,
            |condition| {
                context
                    .and_then(|values| values.get(condition))
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            },
            |curve| {
                curve
                    .iter()
                    .map(|(_, score)| *score)
                    .fold(0.0_f32, f32::max)
            },
        )
        .map_err(anyhow::Error::msg)?;
    Ok(json!({
        "asset": asset.name,
        "valid": true,
        "choice": choice.map(|choice| json!({
            "action_id": choice.action_id,
            "priority": choice.priority,
            "score": choice.score,
            "next_state": choice.next_state
        }))
    }))
}

#[cfg(test)]
mod ai_decision_tests {
    use super::*;

    #[test]
    fn ai_tool_validates_and_evaluates_serialized_asset_with_context() {
        let asset = engine_gameplay::ai_framework::DecisionAsset::example_assets()
            .remove("BT_Guard_Default")
            .unwrap();
        let path =
            std::env::temp_dir().join(format!("mcp-ai-decision-{}.json", uuid::Uuid::new_v4()));
        std::fs::write(&path, serde_json::to_vec(&asset).unwrap()).unwrap();
        let result = tool_ai_evaluate_decision(&json!({
            "asset_path": path,
            "context": { "low_health": false, "has_line_of_sight": true }
        }))
        .unwrap();
        assert_eq!(result["valid"], true);
        assert_eq!(result["choice"]["action_id"], "engage");
        std::fs::remove_file(path).unwrap();
    }
}
