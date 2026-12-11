#![recursion_limit = "256"]
//! AI-Native Layer: Model Context Protocol (MCP) Server + Streamable HTTP / OpenAI Tool-Calling Bridge
//! + Multi-Agent Realtime Coordinator.
//!
//! Allows Antigravity, Claude Code, Codex, LM Studio, Ollama, Unsloth, and custom scripts to connect
//! simultaneously via MCP (stdio or HTTP), OpenAI tool calling, or raw TCP JSON-RPC and build/edit
//! scenes, lights, materials, Blueprints, hooks, and render modes in real time.

pub mod agent_tools;
pub mod animation_tools;
pub mod coordinator;
pub mod http_bridge;
pub mod integrations;

pub mod manifest;
mod manifest_resources;
pub use coordinator::{AgentActivity, AgentInfo, MultiAgentCoordinator};
mod transport;
mod ui_tools;

use engine_core::hooks::core_hooks;
use engine_core::material::{Material, PhysicalSurfaceType};
use engine_core::world::{Entity, LightComponent, LightKind, Transform};
use engine_core::EngineContext;
use engine_scripting::{
    BlueprintGraph, BlueprintLibrary, BlueprintNodeKind, BlueprintVariable, PinType,
};
use engine_world::blockout::blockout_stairs;
use engine_world::geo_lidar::{import_geojson_city, sample_palermo_geojson, GeoOrigin};
use glam::{Quat, Vec3};
use parking_lot::RwLock;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::net::TcpListener;
use std::sync::Arc;

/// MCP JSON-RPC 2.0 Tool Dispatcher.
pub struct McpServer {
    pub ctx: EngineContext,
    pub coordinator: Arc<MultiAgentCoordinator>,
    pub blueprints: Arc<RwLock<BlueprintLibrary>>,
}

impl McpServer {
    pub fn new(ctx: EngineContext, coordinator: Arc<MultiAgentCoordinator>) -> Self {
        Self {
            ctx,
            coordinator,
            blueprints: BlueprintLibrary::new(),
        }
    }

    pub fn with_blueprints(
        ctx: EngineContext,
        coordinator: Arc<MultiAgentCoordinator>,
        blueprints: Arc<RwLock<BlueprintLibrary>>,
    ) -> Self {
        Self {
            ctx,
            coordinator,
            blueprints,
        }
    }

    /// Process a single JSON-RPC 2.0 MCP request and return the JSON-RPC response.
    pub fn handle_jsonrpc(&self, req: &Value) -> Value {
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or(json!({}));

        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                    "prompts": { "listChanged": false }
                },
                "serverInfo": { "name": "rust-vulkan-engine-mcp", "version": "0.2.0" }
            })),
            "notifications/initialized" | "initialized" => Ok(json!({})),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": self.tools_manifest() })),
            "tools/call" => {
                let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let args = params.get("arguments").cloned().unwrap_or(json!({}));
                self.call_tool(name, &args).map(|val| {
                    json!({
                        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&val).unwrap_or_default() }]
                    })
                })
            }
            "resources/list" => Ok(json!({ "resources": self.resources_manifest() })),
            "resources/read" => {
                let uri = params.get("uri").and_then(|u| u.as_str()).unwrap_or("");
                self.read_resource(uri)
            }
            "prompts/list" => Ok(json!({ "prompts": self.prompts_manifest() })),
            "prompts/get" => {
                let pname = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let pargs = params.get("arguments").cloned().unwrap_or(json!({}));
                let text = match pname {
                    "build_level_scene" => format!(
                        "First call engine.get_scene_snapshot to inspect the level. Then build a '{}' scene using engine.create_material, engine.spawn_entity, and engine.spawn_light.",
                        pargs.get("theme").and_then(|v| v.as_str()).unwrap_or("sci-fi courtyard")
                    ),
                    "tune_third_person_character" => format!(
                        "Inspect BP_ThirdPersonCharacter via engine.bp_get_variables, then tune WalkSpeed, SprintMultiplier, JumpVelocity, Gravity, and CameraDistance via engine.bp_set_variable for a '{}' feel.",
                        pargs.get("feel").and_then(|v| v.as_str()).unwrap_or("responsive action")
                    ),
                    "setup_dramatic_lighting" => format!(
                        "Configure GI via engine.set_gi_settings and spawn Directional/Point/Spot/Rect lights with shadows via engine.spawn_light to create a '{}' lighting mood.",
                        pargs.get("mood").and_then(|v| v.as_str()).unwrap_or("cinematic sunset")
                    ),
                    "create_victorian_horror_room" => format!(
                        "Inspect diagnostics via engine.engine_diagnostics, then use engine.batch_execute to build a '{}' Victorian gothic room with dark wood walls, flickering candlelight, fog, and interactive horror props.",
                        pargs.get("room").and_then(|v| v.as_str()).unwrap_or("haunted library")
                    ),
                    "audit_and_optimize_scene" => "Call engine.engine_diagnostics and engine.query_entities to audit entity count, active lights, materials, and suggest concrete optimizations.".into(),
                    _ => return json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32602, "message": format!("Unknown prompt '{}'", pname) } }),
                };
                Ok(json!({
                    "messages": [{ "role": "user", "content": { "type": "text", "text": text } }]
                }))
            }
            _ => Err(anyhow::anyhow!("Unknown JSON-RPC method '{}'", method)),
        };

        match result {
            Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
            Err(err) => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32000, "message": err.to_string() }
            }),
        }
    }

    pub fn call_tool(&self, raw_name: &str, args: &Value) -> anyhow::Result<Value> {
        let agent_id = args
            .get("agent_id")
            .and_then(|v| v.as_str())
            .unwrap_or("mcp_agent");
        // Normalize OpenAI/LM Studio underscore names (`engine_spawn_light`) -> canonical (`engine.spawn_light`)
        let normalized_owned = if let Some(stripped) = raw_name.strip_prefix("engine_") {
            format!("engine.{}", stripped)
        } else if let Some(stripped) = raw_name.strip_prefix("ui_") {
            format!("ui.{}", stripped)
        } else {
            raw_name.to_string()
        };
        let name = normalized_owned.as_str();

        self.ctx.hooks.do_action(
            core_hooks::AI_TOOL_BEFORE,
            agent_id,
            &json!({ "tool": name, "arguments": args }),
        );

        let res = self.call_tool_inner(name, agent_id, args);

        self.ctx.hooks.do_action(
            core_hooks::AI_TOOL_AFTER,
            agent_id,
            &json!({ "tool": name, "ok": res.is_ok() }),
        );
        res
    }

    fn call_tool_inner(&self, name: &str, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        match name {
            "engine.register_agent" => {
                let role = args
                    .get("role")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Builder");
                self.coordinator.register_agent(agent_id, role);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Joined as {}", role),
                    &self.ctx,
                );
                Ok(json!({ "status": "registered", "agent_id": agent_id, "role": role }))
            }
            "engine.spawn_entity" => {
                let ename = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("AI_Entity");
                let mesh = args.get("mesh").and_then(|v| v.as_str()).unwrap_or("cube");
                let mat = args
                    .get("material")
                    .and_then(|v| v.as_str())
                    .unwrap_or("metal");
                let pos = parse_vec3(args.get("position"), Vec3::new(0.0, 1.0, 0.0));
                let scale = parse_vec3(args.get("scale"), Vec3::ONE);

                if mesh == "stairs" && !self.ctx.contains_mesh("stairs") {
                    self.ctx
                        .insert_mesh("stairs", blockout_stairs(2.5, 2.0, 4.0, 8));
                }

                let ent = Entity::new(ename)
                    .with_transform(Transform {
                        position: pos,
                        rotation: glam::Quat::IDENTITY,
                        scale,
                    })
                    .with_mesh(mesh, mat)
                    .with_tag("ai_created");
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                let id = self.ctx.world.write().spawn(ent);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!(
                        "Spawned '{}' (mesh={}, mat={}) at {:?}",
                        ename,
                        mesh,
                        mat,
                        pos.to_array()
                    ),
                    &self.ctx,
                );
                Ok(json!({ "entity_id": id.to_string(), "name": ename }))
            }
            "engine.list_entities" => {
                let world = self.ctx.world.read();
                let list: Vec<Value> = world
                    .entities
                    .values()
                    .map(|e| {
                        json!({
                            "id": e.id.to_string(),
                            "name": e.name,
                            "mesh": e.mesh,
                            "material": e.material,
                            "position": e.transform.position.to_array(),
                            "scale": e.transform.scale.to_array(),
                            "active": e.active
                        })
                    })
                    .collect();
                Ok(json!({ "level": world.level_name, "count": list.len(), "entities": list }))
            }
            "engine.set_viewport_mode" => {
                let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("Lit");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(json!({ "action": "set_viewport_mode", "mode": mode }));
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Switched viewport to {}", mode),
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "mode": mode }))
            }
            "engine.set_video_effects" => {
                let values = args
                    .as_object()
                    .ok_or_else(|| anyhow::anyhow!("Expected a video effects object"))?;
                let mut effects = serde_json::Map::new();
                for (field, value) in values {
                    if field == "agent_id" {
                        continue;
                    }
                    anyhow::ensure!(
                        matches!(
                            field.as_str(),
                            "vertex_snap_grid" | "color_levels" | "crt_scanlines"
                        ),
                        "Unknown video effect {field}"
                    );
                    let value = value
                        .as_f64()
                        .filter(|value| *value >= 0.0 && *value <= f64::from(f32::MAX))
                        .ok_or_else(|| anyhow::anyhow!("{field} must be finite and nonnegative"))?;
                    effects.insert(field.clone(), json!(value));
                }
                anyhow::ensure!(!effects.is_empty(), "Specify at least one video effect");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(json!({ "action": "set_video_effects", "effects": effects }));
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Queued video effects update",
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "effects": effects }))
            }
            "engine.import_geojson" => {
                let raw = args
                    .get("geojson")
                    .and_then(|v| v.as_str())
                    .map(String::from)
                    .unwrap_or_else(sample_palermo_geojson);
                let bevel = args
                    .get("bevel_corners")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.3) as f32;
                let spawned = import_geojson_city(&raw, GeoOrigin::palermo(), bevel, &self.ctx)?;
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Imported {} GeoJSON city objects", spawned.len()),
                    &self.ctx,
                );
                Ok(json!({ "spawned": spawned }))
            }
            "engine.create_material" => {
                let mname = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ai_mat");
                let st_str = args
                    .get("surface_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("metal");
                let st = match st_str.to_lowercase().as_str() {
                    "metal" => PhysicalSurfaceType::Metal,
                    "iron" => PhysicalSurfaceType::Iron,
                    "wood" => PhysicalSurfaceType::Wood,
                    "plastic" => PhysicalSurfaceType::Plastic,
                    "paper" => PhysicalSurfaceType::Paper,
                    "dirt" => PhysicalSurfaceType::Dirt,
                    "fluid" => PhysicalSurfaceType::Fluid,
                    "rock" => PhysicalSurfaceType::Rock,
                    "glass" => PhysicalSurfaceType::Glass,
                    _ => PhysicalSurfaceType::Custom,
                };
                let mut mat = Material::preset(mname, st);
                if let Some(arr) = args.get("base_color").and_then(|v| v.as_array()) {
                    if arr.len() >= 3 {
                        mat.base_color = [
                            arr[0].as_f64().unwrap_or(1.0) as f32,
                            arr[1].as_f64().unwrap_or(1.0) as f32,
                            arr[2].as_f64().unwrap_or(1.0) as f32,
                            arr.get(3).and_then(|x| x.as_f64()).unwrap_or(1.0) as f32,
                        ];
                    }
                }
                if let Some(m) = args.get("metallic").and_then(|v| v.as_f64()) {
                    mat.metallic = m as f32;
                }
                if let Some(r) = args.get("roughness").and_then(|v| v.as_f64()) {
                    mat.roughness = r as f32;
                }
                self.ctx.materials.write().insert(mat);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Created material '{}' ({})", mname, st_str),
                    &self.ctx,
                );
                Ok(json!({ "material": mname, "surface_type": st_str }))
            }
            "engine.fire_hook" => {
                let hook = args.get("hook_name").and_then(|v| v.as_str()).unwrap_or("");
                let payload = args.get("payload").cloned().unwrap_or(Value::Null);
                self.ctx.hooks.do_action(hook, agent_id, &payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Fired hook '{}'", hook),
                    &self.ctx,
                );
                Ok(json!({ "fired": hook }))
            }
            "engine.modify_entity" => {
                let ename = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                let mut w = self.ctx.world.write();
                let target_id = w
                    .find_by_name(ename)
                    .map(|e| e.id)
                    .ok_or_else(|| anyhow::anyhow!("Entity '{}' not found", ename))?;
                if let Some(ent) = w.get_mut(target_id) {
                    if args.get("position").is_some() {
                        ent.transform.position =
                            parse_vec3(args.get("position"), ent.transform.position);
                    }
                    if args.get("scale").is_some() {
                        ent.transform.scale = parse_vec3(args.get("scale"), ent.transform.scale);
                    }
                    if let Some(m) = args.get("material").and_then(|v| v.as_str()) {
                        ent.material = Some(m.to_string());
                    }
                    if let Some(a) = args.get("active").and_then(|v| v.as_bool()) {
                        ent.active = a;
                    }
                }
                drop(w);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Modified entity '{}'", ename),
                    &self.ctx,
                );
                Ok(json!({ "modified": ename }))
            }
            "engine.delete_entity" => {
                let ename = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                let mut w = self.ctx.world.write();
                let target_id = w
                    .find_by_name(ename)
                    .map(|e| e.id)
                    .ok_or_else(|| anyhow::anyhow!("Entity '{}' not found", ename))?;
                w.despawn(target_id);
                drop(w);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Deleted entity '{}'", ename),
                    &self.ctx,
                );
                Ok(json!({ "deleted": ename }))
            }
            "engine.save_scene" => {
                let path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("scenes/main.scene.json");
                self.ctx
                    .world
                    .read()
                    .save_to_file(std::path::Path::new(path))?;
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Saved scene to '{}'", path),
                    &self.ctx,
                );
                Ok(json!({ "saved": path }))
            }
            "engine.load_scene" => {
                let path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("scenes/main.scene.json");
                let loaded = engine_core::world::World::load_from_file(std::path::Path::new(path))?;
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                *self.ctx.world.write() = loaded;
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Loaded scene from '{}'", path),
                    &self.ctx,
                );
                Ok(json!({ "loaded": path }))
            }
            "engine.undo" => {
                let ok = self.ctx.undo.write().undo(&mut self.ctx.world.write());
                Ok(json!({ "undone": ok }))
            }
            "engine.add_point_light" => {
                let pos = parse_vec3(args.get("position"), Vec3::new(0.0, 4.0, 2.0));
                let col = parse_vec3(args.get("color"), Vec3::new(1.0, 0.85, 0.65));
                let intensity = args
                    .get("intensity")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(4.0) as f32;
                let radius = args.get("radius").and_then(|v| v.as_f64()).unwrap_or(18.0) as f32;
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(json!({
                        "action": "add_point_light",
                        "position": pos.to_array(),
                        "color": col.to_array(),
                        "intensity": intensity,
                        "radius": radius
                    }));
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Added PointLight at {:?} (r={})", pos.to_array(), radius),
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "position": pos.to_array() }))
            }
            "engine.list_hooks" => Ok(json!({
                "standard_hooks": core_hooks::all_standard_hooks(),
                "actions": self.ctx.hooks.list_actions(),
                "filters": self.ctx.hooks.list_filters(),
                "recent": self.ctx.hooks.recent_hooks_detailed(25)
            })),
            "engine.capture_screenshot" => {
                let path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or("screenshots/ai_view.png");
                anyhow::ensure!(!path.is_empty(), "Screenshot path is empty");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(json!({
                        "action": "capture_screenshot",
                        "path": path
                    }));
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Queued Vulkan screenshot -> {path}"),
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "path": path }))
            }
            "engine.add_blueprint_node" => {
                let mut payload = args.clone();
                payload["action"] = json!("add_blueprint_node");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Added Blueprint node via MCP",
                    &self.ctx,
                );
                Ok(json!({ "queued": true }))
            }
            "engine.create_quest" => {
                let mut payload = args.clone();
                payload["action"] = json!("create_quest");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Created Quest via MCP",
                    &self.ctx,
                );
                Ok(json!({ "queued": true }))
            }
            "engine.add_ui_widget" => {
                let mut payload = args.clone();
                payload["action"] = json!("add_ui_widget");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Added UMG UI Widget via MCP",
                    &self.ctx,
                );
                Ok(json!({ "queued": true }))
            }
            "engine.set_prerendered_mode" => {
                let enabled = args
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(json!({
                        "action": "set_prerendered_mode",
                        "enabled": enabled
                    }));
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Depth-masked pre-rendered backgrounds enabled: {enabled}"),
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "enabled": enabled }))
            }
            "engine.spawn_prefab" => {
                let pname = args
                    .get("prefab_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("PF_HorrorCrate");
                let pos = parse_vec3(args.get("position"), Vec3::new(0.0, 1.0, 2.0));
                let prefab = self
                    .ctx
                    .prefabs
                    .read()
                    .prefabs
                    .get(pname)
                    .cloned()
                    .ok_or_else(|| anyhow::anyhow!("Prefab '{}' not found", pname))?;
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                let ids = prefab.spawn_into(&mut self.ctx.world.write(), pos);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!(
                        "Spawned Prefab '{}' ({} entities) at {:?}",
                        pname,
                        ids.len(),
                        pos.to_array()
                    ),
                    &self.ctx,
                );
                Ok(json!({ "prefab": pname, "spawned_count": ids.len() }))
            }
            "engine.bp_list" => {
                let lib = self.blueprints.read();
                let list: Vec<Value> = lib
                    .graphs
                    .iter()
                    .map(|(name, g)| {
                        json!({
                            "name": name,
                            "nodes": g.nodes.len(),
                            "links": g.links.len(),
                            "variables": g.variables.keys().collect::<Vec<_>>(),
                            "enabled": lib.enabled.get(name).copied().unwrap_or(true)
                        })
                    })
                    .collect();
                Ok(json!({ "blueprints": list }))
            }
            "engine.bp_create" => {
                let bname = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_AI_Script");
                self.blueprints.write().insert(BlueprintGraph::new(bname));
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Created Blueprint '{}'", bname),
                    &self.ctx,
                );
                Ok(json!({ "created": bname }))
            }
            "engine.bp_add_node" => {
                let bname = args
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_MinimalDefault");
                let title = args
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("AI Node");
                let kind_s = args
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or("PrintLog");
                let target = args.get("target").and_then(|v| v.as_str()).unwrap_or("AI");
                let val = args.get("value").and_then(|v| v.as_f64()).unwrap_or(1.0);
                let x = args.get("x").and_then(|v| v.as_f64()).unwrap_or(120.0) as f32;
                let y = args.get("y").and_then(|v| v.as_f64()).unwrap_or(80.0) as f32;

                let kind = match kind_s {
                    "EventBeginPlay" => BlueprintNodeKind::EventBeginPlay,
                    "EventTick" => BlueprintNodeKind::EventTick,
                    "EventOnHook" => BlueprintNodeKind::EventOnHook {
                        hook_name: target.into(),
                    },
                    "EventCustom" => BlueprintNodeKind::EventCustom {
                        event_name: target.into(),
                    },
                    "Branch" => BlueprintNodeKind::Branch,
                    "Sequence" => BlueprintNodeKind::Sequence { count: 2 },
                    "FlipFlop" => BlueprintNodeKind::FlipFlop,
                    "DoOnce" => BlueprintNodeKind::DoOnce,
                    "Delay" => BlueprintNodeKind::Delay {
                        seconds: val as f32,
                    },
                    "CallCustomEvent" => BlueprintNodeKind::CallCustomEvent {
                        event_name: target.into(),
                    },
                    "ConstFloat" => BlueprintNodeKind::ConstFloat(val),
                    "ConstBool" => BlueprintNodeKind::ConstBool(val != 0.0),
                    "SpawnEntity" => BlueprintNodeKind::SpawnEntity {
                        name: target.into(),
                        mesh: "cube".into(),
                        material: "metal".into(),
                        position: [0.0, 2.0, 1.0],
                    },
                    "SpawnPrefab" => BlueprintNodeKind::SpawnPrefab {
                        prefab_name: target.into(),
                        position: [0.0, 1.0, 2.0],
                    },
                    "RotateEntityYaw" => BlueprintNodeKind::RotateEntityYaw {
                        entity_name: target.into(),
                        degrees_per_sec: val as f32,
                    },
                    "SetEntityMaterial" => BlueprintNodeKind::SetEntityMaterial {
                        entity_name: target.into(),
                        material: "metal".into(),
                    },
                    "PlaySoundSurface" => BlueprintNodeKind::PlaySoundSurface {
                        surface: target.into(),
                    },
                    "CameraShake" => BlueprintNodeKind::CameraShake {
                        intensity: val as f32,
                    },
                    "FireHook" => BlueprintNodeKind::FireHook {
                        hook_name: target.into(),
                        payload: json!({}),
                    },
                    "NotifyQuestEvent" => BlueprintNodeKind::NotifyQuestEvent {
                        event_key: target.into(),
                        amount: val.max(1.0) as u32,
                    },
                    _ => BlueprintNodeKind::PrintLog {
                        message: target.into(),
                    },
                };

                let mut lib = self.blueprints.write();
                let graph = lib
                    .graphs
                    .entry(bname.to_string())
                    .or_insert_with(|| BlueprintGraph::new(bname));
                let nid = graph.add_node(title, [x, y], kind);
                drop(lib);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Added {} '{}' to {}", kind_s, title, bname),
                    &self.ctx,
                );
                Ok(json!({ "blueprint": bname, "node_id": nid.to_string() }))
            }
            "engine.bp_connect" => {
                let bname = args
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_MinimalDefault");
                let from_id = uuid::Uuid::parse_str(
                    args.get("from_node").and_then(|v| v.as_str()).unwrap_or(""),
                )?;
                let to_id = uuid::Uuid::parse_str(
                    args.get("to_node").and_then(|v| v.as_str()).unwrap_or(""),
                )?;
                let from_pin = args
                    .get("from_pin")
                    .and_then(|v| v.as_str())
                    .unwrap_or("exec_out");
                let to_pin = args
                    .get("to_pin")
                    .and_then(|v| v.as_str())
                    .unwrap_or("exec_in");
                let mut lib = self.blueprints.write();
                let g = lib
                    .graphs
                    .get_mut(bname)
                    .ok_or_else(|| anyhow::anyhow!("Blueprint '{}' not found", bname))?;
                g.connect(from_id, from_pin, to_id, to_pin);
                Ok(json!({ "connected": true }))
            }
            "engine.bp_trigger" => {
                let bname = args
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_MinimalDefault");
                let ename = args
                    .get("event_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BeginPlay");
                let mut lib = self.blueprints.write();
                let g = lib
                    .graphs
                    .get_mut(bname)
                    .ok_or_else(|| anyhow::anyhow!("Blueprint '{}' not found", bname))?;
                g.execute_event(ename, 0.016, &self.ctx);
                drop(lib);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Triggered '{}' on {}", ename, bname),
                    &self.ctx,
                );
                Ok(json!({ "triggered": ename, "blueprint": bname }))
            }
            "engine.bp_export_json" => {
                let bname = args
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_MinimalDefault");
                let lib = self.blueprints.read();
                let g = lib
                    .graphs
                    .get(bname)
                    .ok_or_else(|| anyhow::anyhow!("Blueprint '{}' not found", bname))?;
                Ok(serde_json::to_value(g)?)
            }
            "engine.bp_import_json" => {
                let raw = args
                    .get("graph_json")
                    .and_then(|v| v.as_str())
                    .unwrap_or("{}");
                let graph: BlueprintGraph = serde_json::from_str(raw)?;
                let gname = graph.name.clone();
                self.blueprints.write().insert(graph);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Imported Blueprint '{}'", gname),
                    &self.ctx,
                );
                Ok(json!({ "imported": gname }))
            }
            "engine.get_profiler" => {
                if let Some(action) = args.get("flight_recorder").and_then(|v| v.as_str()) {
                    let max_frames = args
                        .get("max_frames")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(1200) as usize;
                    match action {
                        "enable" => self
                            .ctx
                            .profiler
                            .configure_flight_recorder(true, max_frames),
                        "disable" => self
                            .ctx
                            .profiler
                            .configure_flight_recorder(false, max_frames),
                        "clear" => self.ctx.profiler.clear_flight_recorder(),
                        "export" => {
                            let frames = self.ctx.profiler.flight_recorder_frames();
                            return Ok(json!({
                                "report": self.ctx.profiler.export_structured_report(),
                                "flight_recorder_frames": frames,
                            }));
                        }
                        _ => {}
                    }
                }
                let latest = self.ctx.profiler.latest();
                let report = self.ctx.profiler.export_structured_report();
                Ok(json!({
                    "latest_frame": latest,
                    "report": report,
                }))
            }
            "engine.spawn_light" => {
                let lname = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("AI_PointLight");
                let kind_s = args.get("kind").and_then(|v| v.as_str()).unwrap_or("Point");
                let pos = parse_vec3(args.get("position"), Vec3::new(0.0, 3.5, 2.0));
                let rot_deg = parse_vec3(args.get("rotation_deg"), Vec3::new(0.0, -40.0, 0.0));
                let col = parse_vec3(args.get("color"), Vec3::new(1.0, 0.88, 0.72)).to_array();
                let intensity = args
                    .get("intensity")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(3.5) as f32;
                let radius = args.get("radius").and_then(|v| v.as_f64()).unwrap_or(14.0) as f32;
                let inner_cone = args
                    .get("inner_cone")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(20.0) as f32;
                let outer_cone = args
                    .get("outer_cone")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(38.0) as f32;
                let cast_shadows = args
                    .get("cast_shadows")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);

                let (mut lc, class_name) = match kind_s.to_lowercase().as_str() {
                    "directional" | "sun" => (LightComponent::directional(), "DirectionalLight"),
                    "spot" | "spotlight" => (
                        LightComponent::spot(col, intensity, radius, inner_cone, outer_cone),
                        "SpotLight",
                    ),
                    "rect" | "rectlight" | "area" => (
                        LightComponent::rect(col, intensity, radius, 2.4, 1.4),
                        "RectLight",
                    ),
                    "sky" | "skylight" => (LightComponent::sky_light(col, intensity), "SkyLight"),
                    _ => (LightComponent::point(col, intensity, radius), "PointLight"),
                };
                lc.color = col;
                lc.intensity = intensity;
                lc.radius = radius;
                lc.cast_shadows = cast_shadows;
                if matches!(lc.kind, LightKind::Spot) {
                    lc.inner_cone_deg = inner_cone;
                    lc.outer_cone_deg = outer_cone;
                }
                let rot = Quat::from_euler(
                    glam::EulerRot::YXZ,
                    rot_deg.x.to_radians(),
                    rot_deg.y.to_radians(),
                    rot_deg.z.to_radians(),
                );
                let ent = Entity::new(lname)
                    .with_class(class_name)
                    .with_transform(Transform {
                        position: pos,
                        rotation: rot,
                        scale: Vec3::ONE,
                    })
                    .with_light(lc)
                    .with_tag("Light")
                    .with_tag("ai_created");
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                let id = self.ctx.world.write().spawn(ent);
                self.ctx.hooks.do_action(
                    core_hooks::LIGHT_SPAWNED,
                    agent_id,
                    &json!({ "name": lname, "kind": class_name }),
                );
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!(
                        "Spawned {} '{}' at {:?} (I={:.1}, shadows={})",
                        class_name,
                        lname,
                        pos.to_array(),
                        intensity,
                        cast_shadows
                    ),
                    &self.ctx,
                );
                Ok(json!({ "entity_id": id.to_string(), "name": lname, "class": class_name }))
            }
            "engine.set_gi_settings" => {
                let mut payload = args.clone();
                payload["action"] = json!("set_gi_settings");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.ctx
                    .hooks
                    .do_action(core_hooks::RENDER_GI_CHANGED, agent_id, args);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Updated Dynamic GI settings",
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "settings": args }))
            }
            "engine.bp_get_variables" => {
                let bname = args
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_ThirdPersonCharacter");
                let lib = self.blueprints.read();
                let g = lib
                    .graphs
                    .get(bname)
                    .ok_or_else(|| anyhow::anyhow!("Blueprint '{}' not found", bname))?;
                let vars: Vec<Value> = g
                    .var_defs
                    .iter()
                    .map(|v| {
                        json!({
                            "name": v.name,
                            "type": format!("{:?}", v.var_type),
                            "default_value": v.default_value,
                            "runtime_value": g.variables.get(&v.name).cloned().unwrap_or(v.default_value.clone()),
                            "category": v.category,
                            "tooltip": v.tooltip
                        })
                    })
                    .collect();
                Ok(json!({ "blueprint": bname, "variables": vars }))
            }
            "engine.bp_set_variable" => {
                let bname = args
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_ThirdPersonCharacter");
                let vname = args.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let val = args.get("value").cloned().unwrap_or(Value::Null);
                let mut lib = self.blueprints.write();
                let g = lib
                    .graphs
                    .get_mut(bname)
                    .ok_or_else(|| anyhow::anyhow!("Blueprint '{}' not found", bname))?;
                if let Some(vd) = g.var_defs.iter_mut().find(|v| v.name == vname) {
                    vd.default_value = val.clone();
                } else {
                    let mut nv = BlueprintVariable::new(vname, PinType::Float);
                    nv.default_value = val.clone();
                    g.var_defs.push(nv);
                }
                g.variables.insert(vname.to_string(), val.clone());
                drop(lib);
                self.ctx.hooks.do_action(
                    core_hooks::BLUEPRINT_VARIABLE_CHANGED,
                    agent_id,
                    &json!({ "blueprint": bname, "variable": vname, "value": val }),
                );
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Set {}.{} = {}", bname, vname, val),
                    &self.ctx,
                );
                Ok(json!({ "blueprint": bname, "name": vname, "value": val }))
            }
            "engine.bp_add_variable" => {
                let bname = args
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_ThirdPersonCharacter");
                let vname = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("NewVar");
                let vt_s = args
                    .get("var_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Float");
                let vt = match vt_s.to_lowercase().as_str() {
                    "bool" => PinType::Bool,
                    "int" | "integer" => PinType::Int,
                    "string" => PinType::String,
                    "vec3" | "vector" => PinType::Vec3,
                    _ => PinType::Float,
                };
                let mut v = BlueprintVariable::new(vname, vt);
                if let Some(dv) = args.get("default_value") {
                    v.default_value = dv.clone();
                }
                if let Some(cat) = args.get("category").and_then(|c| c.as_str()) {
                    v.category = cat.to_string();
                }
                let mut lib = self.blueprints.write();
                let g = lib
                    .graphs
                    .get_mut(bname)
                    .ok_or_else(|| anyhow::anyhow!("Blueprint '{}' not found", bname))?;
                g.add_variable(v);
                drop(lib);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Added var {}.{} ({})", bname, vname, vt_s),
                    &self.ctx,
                );
                Ok(json!({ "blueprint": bname, "added": vname, "type": vt_s }))
            }
            "engine.bp_compile" => {
                let bname = args
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_ThirdPersonCharacter");
                let mut lib = self.blueprints.write();
                let g = lib
                    .graphs
                    .get_mut(bname)
                    .ok_or_else(|| anyhow::anyhow!("Blueprint '{}' not found", bname))?;
                let report = g.compile();
                drop(lib);
                self.ctx.hooks.do_action(
                    core_hooks::BLUEPRINT_COMPILED,
                    agent_id,
                    &json!({ "blueprint": bname }),
                );
                Ok(
                    json!({ "blueprint": bname, "status": format!("{:?}", report.status), "messages": report.messages }),
                )
            }
            "engine.bp_add_comment" => {
                let bname = args
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_ThirdPersonCharacter");
                let title = args
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Comment");
                let p = args.get("position").and_then(|v| v.as_array());
                let s = args.get("size").and_then(|v| v.as_array());
                let c = args.get("color").and_then(|v| v.as_array());
                let pos = [
                    p.and_then(|a| a.first())
                        .and_then(|v| v.as_f64())
                        .unwrap_or(20.0) as f32,
                    p.and_then(|a| a.get(1))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(20.0) as f32,
                ];
                let size = [
                    s.and_then(|a| a.first())
                        .and_then(|v| v.as_f64())
                        .unwrap_or(420.0) as f32,
                    s.and_then(|a| a.get(1))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(200.0) as f32,
                ];
                let color = [
                    c.and_then(|a| a.first())
                        .and_then(|v| v.as_u64())
                        .unwrap_or(52) as u8,
                    c.and_then(|a| a.get(1))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(108) as u8,
                    c.and_then(|a| a.get(2))
                        .and_then(|v| v.as_u64())
                        .unwrap_or(178) as u8,
                ];
                let mut lib = self.blueprints.write();
                let g = lib
                    .graphs
                    .get_mut(bname)
                    .ok_or_else(|| anyhow::anyhow!("Blueprint '{}' not found", bname))?;
                g.add_comment(title, pos, size, color);
                Ok(json!({ "blueprint": bname, "comment": title }))
            }
            "engine.bp_add_function" => {
                let bname = args
                    .get("blueprint")
                    .and_then(|v| v.as_str())
                    .unwrap_or("BP_ThirdPersonCharacter");
                let fname = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("NewFunction");
                let mut lib = self.blueprints.write();
                let g = lib
                    .graphs
                    .get_mut(bname)
                    .ok_or_else(|| anyhow::anyhow!("Blueprint '{}' not found", bname))?;
                g.add_function(fname);
                Ok(json!({ "blueprint": bname, "function": fname }))
            }
            "engine.list_classes" => {
                let reg = self.ctx.classes.read();
                let list: Vec<Value> = reg
                    .classes
                    .values()
                    .map(|c| {
                        json!({
                            "name": c.name,
                            "parent": c.parent,
                            "placeable": c.placeable,
                            "blueprint": c.blueprint_name,
                            "description": c.description
                        })
                    })
                    .collect();
                Ok(json!({ "count": list.len(), "classes": list }))
            }
            "engine.spawn_class" => {
                let cname = args
                    .get("class_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("StaticMeshActor");
                let ename = args.get("name").and_then(|v| v.as_str()).unwrap_or(cname);
                let pos = parse_vec3(args.get("position"), Vec3::new(0.0, 1.0, 0.0));
                let ent = self
                    .ctx
                    .classes
                    .read()
                    .instantiate_entity(cname, ename, pos)?;
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                let id = self.ctx.world.write().spawn(ent);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Spawned class {} as '{}'", cname, ename),
                    &self.ctx,
                );
                Ok(json!({ "entity_id": id.to_string(), "name": ename, "class": cname }))
            }
            "engine.list_materials" => {
                let mats: Vec<Value> = self
                    .ctx
                    .materials
                    .read()
                    .list()
                    .into_iter()
                    .map(|m| {
                        json!({
                            "name": m.name,
                            "surface": format!("{:?}", m.physical.surface_type),
                            "base_color": m.base_color,
                            "metallic": m.metallic,
                            "roughness": m.roughness
                        })
                    })
                    .collect();
                Ok(json!({ "count": mats.len(), "materials": mats }))
            }
            "engine.list_prefabs" => {
                let pfs: Vec<Value> = self
                    .ctx
                    .prefabs
                    .read()
                    .list()
                    .into_iter()
                    .map(|p| json!({ "name": p.name, "category": p.category }))
                    .collect();
                Ok(json!({ "count": pfs.len(), "prefabs": pfs }))
            }
            "engine.set_camera" => {
                let mut payload = args.clone();
                payload["action"] = json!("set_camera");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator
                    .record_activity(agent_id, name, "Moved editor camera", &self.ctx);
                Ok(json!({ "queued": true }))
            }
            "engine.pie_control" => {
                let mut payload = args.clone();
                payload["action"] = json!("pie_control");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Updated PIE playback state",
                    &self.ctx,
                );
                Ok(json!({ "queued": true }))
            }
            "engine.apply_filter" => {
                let hook = args.get("hook_name").and_then(|v| v.as_str()).unwrap_or("");
                let val = args.get("value").cloned().unwrap_or(Value::Null);
                let out = self.ctx.hooks.apply_filters(hook, agent_id, val);
                Ok(json!({ "hook": hook, "result": out }))
            }
            "engine.get_scene_snapshot" => {
                let w = self.ctx.world.read();
                let mut lights = Vec::new();
                let mut actors = Vec::new();
                for e in w.entities.values() {
                    if e.tags
                        .iter()
                        .any(|t| t == "CharacterVisual" || t == "ImportedPart")
                        || (e.parent.is_some() && e.tags.contains("NoSave"))
                    {
                        continue;
                    }
                    if let Some(l) = &e.light {
                        lights.push(json!({
                            "name": e.name,
                            "kind": format!("{:?}", l.kind),
                            "position": e.transform.position.to_array(),
                            "intensity": l.intensity,
                            "cast_shadows": l.cast_shadows
                        }));
                    } else {
                        actors.push(json!({
                            "name": e.name,
                            "class": e.class_name,
                            "mesh": e.mesh,
                            "material": e.material,
                            "position": e.transform.position.to_array()
                        }));
                    }
                }
                let bps: Vec<String> = self.blueprints.read().graphs.keys().cloned().collect();
                let mats: Vec<String> = self
                    .ctx
                    .materials
                    .read()
                    .list()
                    .into_iter()
                    .map(|m| m.name.clone())
                    .collect();
                Ok(json!({
                    "level": w.level_name,
                    "entity_count": actors.len() + lights.len(),
                    "actors": actors,
                    "lights": lights,
                    "blueprints": bps,
                    "materials_count": mats.len(),
                    "latest_frame": self.ctx.profiler.latest()
                }))
            }
            "engine.audio_list_patches" => Ok(json!({
                "default_patches": [
                    "MS_Impact_Rock", "MS_Impact_Metal", "MS_Impact_Wood", "MS_Impact_Glass",
                    "MS_Footstep_Concrete", "MS_Footstep_Wood", "MS_Footstep_Metal", "MS_Footstep_Grass", "MS_Footstep_Water",
                    "MS_Glass_Shatter", "MS_Door_Creak", "MS_Tire_Skid",
                    "MS_Wind_Gust", "MS_Rain_Loop", "MS_Thunder_Clap", "MS_Ocean_Waves", "MS_Fire_Crackle", "MS_Ambience_Urban",
                    "MS_Combat_Punch", "MS_Combat_Kick", "MS_Energy_Blast", "MS_Shockwave", "MS_Projectile_Whiz",
                    "MS_SciFi_Laser", "MS_Ambient_Cathedral_Pad", "MS_Explosion_Cinematic",
                    "MS_Horror_Drone", "MS_Gothic_Bell", "MS_Plucked_String", "MS_Analog_Sub_Bass",
                    "MS_UI_Click", "MS_UI_Notify"
                ],
                "buses": ["Master", "SFX", "Music", "Ambient", "UI", "Voice", "Foley", "Vehicle"],
                "snapshots": ["Default", "Combat", "Stealth", "Underwater", "Cathedral", "PauseMenu"],
                "music_states": ["Explore", "Tension", "Combat", "Boss"]
            })),
            "engine.audio_play_patch" => {
                let mut payload = args.clone();
                payload["action"] = json!("audio_play_patch");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                let p = args
                    .get("patch")
                    .and_then(|v| v.as_str())
                    .unwrap_or("MS_SciFi_Laser");
                self.ctx
                    .audio_commands
                    .push(engine_core::audio_types::AudioCommand::PlayEvent {
                        event_id: p.to_string(),
                        position: None,
                        velocity: Vec3::ZERO,
                        gain: args.get("gain").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        pitch: args.get("pitch").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32,
                        tag: None,
                    });
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Played MetaSound '{}'", p),
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "patch": p }))
            }
            "engine.audio_set_bus" => {
                let mut payload = args.clone();
                payload["action"] = json!("audio_set_bus");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Updated Submix Audio Bus",
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "bus": args.get("bus") }))
            }
            "engine.audio_set_snapshot" => {
                let mut payload = args.clone();
                payload["action"] = json!("audio_set_snapshot");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                let pr = args
                    .get("preset")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Default");
                self.ctx
                    .audio_commands
                    .push(engine_core::audio_types::AudioCommand::SetSnapshot {
                        name: pr.to_string(),
                        blend_time_s: 0.4,
                    });
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Switched Audio Snapshot -> {}", pr),
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "preset": pr }))
            }
            "engine.audio_set_music_state" => {
                let mut payload = args.clone();
                payload["action"] = json!("audio_set_music_state");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                let st = args
                    .get("state")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Explore");
                self.ctx.audio_commands.push(
                    engine_core::audio_types::AudioCommand::SetMusicState {
                        state: st.to_string(),
                    },
                );
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Updated Interactive Music Director",
                    &self.ctx,
                );
                Ok(json!({ "queued": true }))
            }
            "engine.set_post_process" => {
                let mut payload = args.clone();
                payload["action"] = json!("set_post_process");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Updated Post-Processing (FXAA/Bloom/SSAO)",
                    &self.ctx,
                );
                Ok(json!({ "queued": true }))
            }
            "engine.set_material_textures" => {
                let mname = args
                    .get("material")
                    .and_then(|v| v.as_str())
                    .unwrap_or("default");
                let mat_opt = self.ctx.materials.read().get(mname).cloned();
                if let Some(mut m) = mat_opt {
                    if let Some(p) = args.get("albedo_texture").and_then(|v| v.as_str()) {
                        m.albedo_texture = Some(p.into());
                    }
                    if let Some(p) = args.get("normal_texture").and_then(|v| v.as_str()) {
                        m.normal_texture = Some(p.into());
                    }
                    if let Some(p) = args
                        .get("metallic_roughness_texture")
                        .and_then(|v| v.as_str())
                    {
                        m.metallic_roughness_texture = Some(p.into());
                    }
                    if let Some(p) = args.get("emissive_texture").and_then(|v| v.as_str()) {
                        m.emissive_texture = Some(p.into());
                    }
                    self.ctx.materials.write().insert(m);
                }
                let mut payload = args.clone();
                payload["action"] = json!("set_material_textures");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Updated PBR texture maps on '{}'", mname),
                    &self.ctx,
                );
                Ok(json!({ "updated": mname }))
            }
            "engine.physics_explode" => {
                let mut payload = args.clone();
                payload["action"] = json!("physics_explode");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Detonated physics explosion",
                    &self.ctx,
                );
                Ok(json!({ "queued": true }))
            }
            "engine.terrain_sculpt" => {
                let mut payload = args.clone();
                payload["action"] = json!("terrain_sculpt");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Sculpted Landscape terrain",
                    &self.ctx,
                );
                Ok(json!({ "queued": true }))
            }
            "engine.anim_set_state" => {
                let st = args.get("state").and_then(|v| v.as_str()).unwrap_or("Idle");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(json!({
                        "action": "bp_play_animation",
                        "state": st
                    }));
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Set anim state -> {}", st),
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "state": st }))
            }
            "engine.sequencer_play" => {
                let mut payload = args.clone();
                payload["action"] = json!("sequencer_play");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                Ok(json!({ "queued": true }))
            }
            "engine.project_save" => {
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(json!({ "action": "project_save" }));
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    "Requested live project save",
                    &self.ctx,
                );
                Ok(json!({ "queued": true }))
            }
            "engine.spawn_lab_scene" => {
                let lab_name = args.get("lab").and_then(|v| v.as_str()).unwrap_or("level");
                let scale = args.get("scale").and_then(|v| v.as_u64()).unwrap_or(512) as usize;
                let kind = engine_world::lab_scenes::LabSceneKind::from_name(lab_name)
                    .unwrap_or(engine_world::lab_scenes::LabSceneKind::LevelDesignLaboratory);
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                let summary = engine_world::lab_scenes::build_lab_scene(&self.ctx, kind, scale);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Built lab '{}'", summary.scene),
                    &self.ctx,
                );
                Ok(serde_json::to_value(summary)?)
            }
            "engine.spawn_spline_road" => {
                let rname = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Spline_Road");
                let width = args.get("width").and_then(|v| v.as_f64()).unwrap_or(5.0) as f32;
                let mut sp = engine_world::spline::Spline::new(
                    rname,
                    engine_world::spline::SplineKind::CatmullRom,
                    false,
                );
                if let Some(pts) = args.get("points").and_then(|v| v.as_array()) {
                    for p in pts {
                        sp.add_point(parse_vec3(Some(p), Vec3::ZERO), width, 0.0);
                    }
                }
                if sp.points.len() < 2 {
                    sp.add_point(Vec3::new(-12.0, 0.05, 0.0), width, 0.0);
                    sp.add_point(Vec3::new(0.0, 0.05, 4.0), width, 0.0);
                    sp.add_point(Vec3::new(12.0, 0.05, 0.0), width, 0.0);
                }
                let mesh = sp.extrude_ribbon_mesh(28, 0.05);
                let mesh_key = format!("spline_{}", rname);
                self.ctx.insert_mesh(mesh_key.clone(), mesh);
                let id = self.ctx.world.write().spawn(
                    Entity::new(rname)
                        .with_class("SplineMesh")
                        .with_mesh(mesh_key, "rock"),
                );
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Spawned spline road '{}'", rname),
                    &self.ctx,
                );
                Ok(json!({ "entity_id": id.to_string(), "arc_length_m": sp.arc_length(32) }))
            }
            "engine.run_pcg_scatter" => {
                let tag = args
                    .get("asset_tag")
                    .and_then(|v| v.as_str())
                    .unwrap_or("tree_pine");
                let count = args
                    .get("count")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20)
                    .min(200) as usize;
                let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(42);
                let spacing = args
                    .get("min_spacing")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(3.0) as f32;
                let rule = engine_world::pcg::PcgScatterRule {
                    asset_tag: tag.into(),
                    seed,
                    target_count: count,
                    min_spacing_m: spacing,
                    ..Default::default()
                };
                let pts = engine_world::pcg::execute_pcg_scatter(&rule, None, &[]);
                let mut w = self.ctx.world.write();
                for (i, pt) in pts.iter().enumerate() {
                    w.spawn(
                        Entity::new(format!("PCG_{}_{}", tag, i))
                            .with_class("Foliage")
                            .with_mesh("cube", "wood")
                            .with_transform(Transform {
                                position: pt.position + Vec3::new(0.0, 1.2 * pt.scale, 0.0),
                                rotation: Quat::from_rotation_y(pt.yaw_rad),
                                scale: Vec3::new(0.5 * pt.scale, 2.4 * pt.scale, 0.5 * pt.scale),
                            }),
                    );
                }
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("PCG scattered {} '{}'", pts.len(), tag),
                    &self.ctx,
                );
                Ok(json!({ "scattered": pts.len(), "asset_tag": tag, "seed": seed }))
            }
            "engine.create_material_instance" => {
                let inst_name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("MI_Custom");
                let parent_name = args
                    .get("parent")
                    .and_then(|v| v.as_str())
                    .unwrap_or("metal");
                let wetness = args.get("wetness").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let damage = args.get("damage").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let parent = self
                    .ctx
                    .materials
                    .read()
                    .get(parent_name)
                    .cloned()
                    .unwrap_or_else(|| Material::preset(parent_name, PhysicalSurfaceType::Metal));
                let mut inst = engine_core::material_library::MaterialInstance::new(
                    inst_name,
                    parent_name,
                    engine_core::material_library::MaterialCategory::Metal,
                );
                if let Some(r) = args.get("roughness").and_then(|v| v.as_f64()) {
                    inst.roughness_override = Some(r as f32);
                }
                if let Some(m) = args.get("metallic").and_then(|v| v.as_f64()) {
                    inst.metallic_override = Some(m as f32);
                }
                let resolved = inst.resolve(&parent, wetness, damage);
                self.ctx.materials.write().insert(resolved.clone());
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Created MaterialInstance '{}'", inst_name),
                    &self.ctx,
                );
                Ok(
                    json!({ "material": resolved.name, "roughness": resolved.roughness, "metallic": resolved.metallic }),
                )
            }
            "engine.spawn_visual_lab" => {
                let lab_name = args
                    .get("lab")
                    .and_then(|v| v.as_str())
                    .unwrap_or("lighting");
                let kind = engine_world::visual_labs::VisualLabKind::from_name(lab_name)
                    .unwrap_or(engine_world::visual_labs::VisualLabKind::LightingLaboratory);
                self.ctx.undo.write().push_snapshot(&self.ctx.world.read());
                let sum = engine_world::visual_labs::build_visual_lab(&self.ctx, kind);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Loaded visual lab '{}'", sum.scene),
                    &self.ctx,
                );
                Ok(serde_json::to_value(sum)?)
            }
            "engine.set_tone_mapper" => {
                let tm = args
                    .get("tone_mapper")
                    .and_then(|v| v.as_str())
                    .unwrap_or("aces");
                let mut payload = args.clone();
                payload["action"] = json!("set_tone_mapper");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Set tone mapper -> {}", tm),
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "tone_mapper": tm }))
            }
            "engine.set_quality_profile" => {
                let tier = args.get("tier").and_then(|v| v.as_str()).unwrap_or("high");
                let mut payload = args.clone();
                payload["action"] = json!("set_quality_profile");
                self.coordinator
                    .pending_editor_actions
                    .write()
                    .push_back(payload);
                self.coordinator.record_activity(
                    agent_id,
                    name,
                    format!("Set quality tier -> {}", tier),
                    &self.ctx,
                );
                Ok(json!({ "queued": true, "tier": tier }))
            }
            "engine.discover_capabilities" => {
                let catalog = engine_core::frameworks::builtin_plugin_catalog();
                let frameworks: Vec<String> = engine_core::frameworks::GameFrameworkKind::ALL
                    .iter()
                    .map(|f| format!("{:?}", f))
                    .collect();
                let templates: Vec<String> = engine_core::frameworks::ProjectTemplateKind::ALL
                    .iter()
                    .map(|t| format!("{:?}", t))
                    .collect();
                Ok(json!({
                    "engine": "RedDragonEngine",
                    "version": "0.1.0",
                    "plugin_catalog_count": catalog.len(),
                    "plugins": catalog.iter().map(|p| json!({
                        "id": p.id, "name": p.name, "category": format!("{:?}", p.category)
                    })).collect::<Vec<_>>(),
                    "frameworks": frameworks,
                    "templates": templates,
                    "mcp_tools_count": self.tools_manifest().as_array().map(|a| a.len()).unwrap_or(0)
                }))
            }
            "engine.search_assets" => {
                use engine_core::asset_governance::AssetQuery;
                let q = AssetQuery {
                    text_contains: args.get("text").and_then(|v| v.as_str()).map(String::from),
                    asset_type: args
                        .get("asset_type")
                        .and_then(|v| v.as_str())
                        .map(String::from),
                    required_tags: args
                        .get("tags")
                        .and_then(|v| v.as_array())
                        .map(|a| {
                            a.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default(),
                    max_memory_bytes: args.get("max_memory_bytes").and_then(|v| v.as_u64()),
                    commercial_only: args
                        .get("commercial_only")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    package_id: args
                        .get("package_id")
                        .and_then(|v| v.as_str())
                        .map(String::from),
                    limit: args.get("limit").and_then(|v| v.as_u64()).unwrap_or(50) as usize,
                };
                let catalog = self.ctx.asset_catalog.read();
                let matches = catalog.query(&q);
                let items: Vec<Value> = matches
                    .into_iter()
                    .map(|r| {
                        json!({
                            "guid": r.guid.to_hex(),
                            "logical_path": r.logical_path,
                            "asset_type": r.asset_type.as_str(),
                            "memory_bytes": r.estimated_memory_bytes,
                            "tags": r.tags,
                            "license_spdx": r.license.spdx_id,
                            "commercial_allowed": r.license.commercial_allowed,
                            "package_id": r.package_id
                        })
                    })
                    .collect();
                Ok(json!({ "count": items.len(), "assets": items }))
            }
            "engine.validate_asset_licenses" => {
                use engine_core::asset_governance::LicensePolicy;
                let policy_str = args
                    .get("policy")
                    .and_then(|v| v.as_str())
                    .unwrap_or("CommercialStrict");
                let policy = match policy_str.to_lowercase().as_str() {
                    "opensourcerelease" | "open_source" => LicensePolicy::OpenSourceRelease,
                    "prototypepermissive" | "prototype" => LicensePolicy::PrototypePermissive,
                    _ => LicensePolicy::CommercialStrict,
                };
                let report = self.ctx.asset_catalog.read().audit_licenses(policy);
                Ok(json!({
                    "policy": format!("{:?}", report.policy),
                    "release_ready": report.is_release_ready(),
                    "total_assets": report.total_assets,
                    "compliant_assets": report.compliant_assets,
                    "violations": report.violations,
                    "attribution_notice": report.render_attribution_notice()
                }))
            }
            "engine.analyze_mesh_asset" => {
                let mesh_name = args
                    .get("mesh_name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'mesh_name'"))?;
                let mesh = self.ctx.get_mesh_shared(mesh_name).ok_or_else(|| {
                    anyhow::anyhow!("Mesh '{}' not found in EngineContext", mesh_name)
                })?;
                let report = engine_assets::interchange::analyze_mesh(&mesh);
                Ok(serde_json::to_value(report)?)
            }
            "engine.blueprint_validate_graph" => {
                use engine_scripting::blueprint_ext::{
                    validate_graph_with_plugins, BlueprintNodeRegistry,
                };
                use std::collections::HashSet;
                let bp_name = args
                    .get("blueprint_name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'blueprint_name'"))?;
                let enabled: HashSet<String> = args
                    .get("enabled_plugins")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                let bps = self.blueprints.read();
                let graph = bps
                    .graphs
                    .get(bp_name)
                    .ok_or_else(|| anyhow::anyhow!("Blueprint '{}' not found", bp_name))?;
                let reg = BlueprintNodeRegistry::new();
                let report = validate_graph_with_plugins(graph, &reg, &enabled);
                Ok(serde_json::to_value(report)?)
            }
            "engine.gameplay_simulate_ability" => {
                use engine_gameplay::combat::{DamageContext, DamagePipeline};
                use engine_gameplay::foundation::{GameplayTagContainer, GameplayTagRegistry};
                use engine_gameplay::gas::{
                    AbilityCost, AbilityDefinition, AbilitySystemComponent, AttributeDef,
                    AttributeSet, EffectContainer,
                };
                let ab_name = args
                    .get("ability_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("SimulatedAbility");
                let cost = args
                    .get("cost_amount")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(20.0) as f32;
                let actor_res = args
                    .get("actor_resource")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(100.0) as f32;
                let base_dmg = args
                    .get("base_damage")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(30.0) as f32;
                let target_hp = args
                    .get("target_health")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(100.0) as f32;
                let target_armor = args
                    .get("target_armor")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(25.0) as f32;

                let reg = GameplayTagRegistry::new();
                let mut actor_tags = GameplayTagContainer::default();
                let mut target_tags = GameplayTagContainer::default();
                let mut actor_attrs = AttributeSet::default();
                actor_attrs.define(AttributeDef {
                    id: "Resource".into(),
                    base_value: actor_res,
                    min_value: 0.0,
                    max_value: 1000.0,
                    regen_per_sec: 0.0,
                });
                let mut target_attrs = AttributeSet::default();
                target_attrs.define(AttributeDef {
                    id: "Health".into(),
                    base_value: target_hp,
                    min_value: 0.0,
                    max_value: 10000.0,
                    regen_per_sec: 0.0,
                });
                target_attrs.define(AttributeDef {
                    id: "Armor".into(),
                    base_value: target_armor,
                    min_value: 0.0,
                    max_value: 1000.0,
                    regen_per_sec: 0.0,
                });
                let mut actor_eff = EffectContainer::default();
                let mut target_eff = EffectContainer::default();
                let mut asc = AbilitySystemComponent::default();
                asc.grant_ability(AbilityDefinition {
                    id: ab_name.into(),
                    name: ab_name.into(),
                    cooldown_sec: 1.0,
                    global_cooldown_sec: 0.0,
                    max_charges: 1,
                    costs: vec![AbilityCost {
                        attribute_id: "Resource".into(),
                        amount: cost,
                    }],
                    required_tags: vec![],
                    blocking_tags: vec![],
                    activation_tags: vec![],
                    effects_on_self: vec![],
                    effects_on_target: vec![],
                });
                let act = asc.try_activate(
                    ab_name,
                    &reg,
                    &mut actor_tags,
                    &mut actor_attrs,
                    &mut actor_eff,
                    Some((&mut target_tags, &mut target_attrs, &mut target_eff)),
                );
                let dmg_res = if act.succeeded {
                    Some(DamagePipeline::default().evaluate_and_apply(
                        &DamageContext::simple(1, 2, base_dmg, "Physical"),
                        &reg,
                        &target_tags,
                        &mut target_attrs,
                    ))
                } else {
                    None
                };
                Ok(json!({
                    "activation": act,
                    "actor_resource_remaining": actor_attrs.get("Resource"),
                    "damage_result": dmg_res,
                    "target_health_remaining": target_attrs.get("Health")
                }))
            }
            "engine.gameplay_author_weapon_or_item" => {
                use engine_gameplay::advanced_combat::MeleeWeaponAsset;
                use engine_gameplay::items_inventory::{
                    ItemCapabilityFlags, ItemDefinition, ProjectItemCatalog, SocketAttachmentSpec,
                };
                let data_dir = std::path::PathBuf::from(
                    args.get("data_dir")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Content/Data"),
                );
                let items_path = data_dir.join("items.json");
                let mut catalog = if items_path.exists() {
                    ProjectItemCatalog::load_from_file(&items_path).unwrap_or_default()
                } else {
                    ProjectItemCatalog {
                        schema_version: 1,
                        equipment_slots: ProjectItemCatalog::default_slots(),
                        items: Vec::new(),
                        world_placements: Vec::new(),
                    }
                };
                let item_id = args
                    .get("item_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("wpn.new_item");
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("New Item");
                let category = args
                    .get("category")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Weapon");
                let weight_kg = args
                    .get("weight_kg")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(2.0) as f32;
                let base_damage = args
                    .get("base_damage")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(28.0) as f32;
                let socket_bone = args
                    .get("socket_bone")
                    .and_then(|v| v.as_str())
                    .unwrap_or("RightHand");
                let equip_slot = args
                    .get("equip_slot")
                    .and_then(|v| v.as_str())
                    .map(String::from)
                    .or_else(|| {
                        (category.eq_ignore_ascii_case("Weapon")).then(|| "MainHand".to_string())
                    });

                let mut def = ItemDefinition::simple(item_id, name, weight_kg, 1);
                def.category = category.to_string();
                def.equip_slot = equip_slot.clone();
                def.capabilities = ItemCapabilityFlags {
                    usable: category.eq_ignore_ascii_case("Consumable"),
                    equippable: equip_slot.is_some(),
                    carriable: true,
                    interactable: true,
                    destructible: category.eq_ignore_ascii_case("Weapon"),
                };
                if category.eq_ignore_ascii_case("Weapon") {
                    let mut wpn = MeleeWeaponAsset::preset_wooden_club_or_bat();
                    wpn.id = item_id.to_string();
                    wpn.display_name = name.to_string();
                    wpn.base_damage = base_damage;
                    wpn.socket_bone_hint = socket_bone.to_string();
                    def.melee_weapon_profile = Some(wpn);
                    def.socket_attachment = Some(SocketAttachmentSpec {
                        drawn_socket_bone: socket_bone.to_string(),
                        ..Default::default()
                    });
                }
                catalog.items.retain(|i| i.id != item_id);
                catalog.items.push(def);
                catalog
                    .save_to_file(&items_path)
                    .map_err(|e| anyhow::anyhow!(e))?;
                Ok(json!({
                    "status": "saved",
                    "path": items_path,
                    "item_id": item_id,
                    "total_items": catalog.items.len()
                }))
            }
            "engine.gameplay_author_universal_ability" => {
                use engine_gameplay::action_combat::HitReaction;
                use engine_gameplay::gas::AbilityCost;
                use engine_gameplay::universal_gas::{
                    AbilityActivationMode, AbilityCuePayload, AbilityDeliveryPayload,
                    AbilityPhaseDef, AbilityTargetingMode, AbilityTimelineCue, AoeShape,
                    UniversalAbilityAsset,
                };
                let data_dir = std::path::PathBuf::from(
                    args.get("data_dir")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Content/Data"),
                );
                let ab_path = data_dir.join("abilities_universal.json");
                let mut list: Vec<UniversalAbilityAsset> = if ab_path.exists() {
                    std::fs::read_to_string(&ab_path)
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let ab_id = args
                    .get("ability_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ability.custom");
                let display_name = args
                    .get("display_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Custom Ability");
                let base_damage = args
                    .get("base_damage")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(45.0) as f32;
                let cooldown_sec = args
                    .get("cooldown_sec")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(3.0) as f32;
                let cost_attr = args
                    .get("cost_attribute")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Energy");
                let cost_amt = args
                    .get("cost_amount")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(20.0) as f32;
                let radius = args
                    .get("aoe_radius_m")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(4.5) as f32;

                let asset = UniversalAbilityAsset {
                    id: ab_id.to_string(),
                    display_name: display_name.to_string(),
                    category: "Energy".into(),
                    activation_mode: AbilityActivationMode::Manual,
                    targeting: AbilityTargetingMode::DirectionalForward,
                    priority: 15,
                    interruptible: true,
                    cooldown_sec,
                    global_cooldown_sec: 0.1,
                    max_charges: 1,
                    costs: vec![AbilityCost {
                        attribute_id: cost_attr.to_string(),
                        amount: cost_amt,
                    }],
                    activation_conditions: Default::default(),
                    granted_tags_while_active: vec!["State.Ability.Active".into()],
                    cancel_abilities_with_tags: vec![],
                    block_abilities_with_tags: vec![],
                    ability_tags: vec!["Ability.Energy.Shockwave".into()],
                    phases: vec![
                        AbilityPhaseDef {
                            phase_name: "Startup".into(),
                            duration_s: 0.14,
                            payload_active: false,
                            can_cancel_into_dodge: true,
                            can_chain_combo: false,
                            super_armor: false,
                        },
                        AbilityPhaseDef {
                            phase_name: "Active".into(),
                            duration_s: 0.22,
                            payload_active: true,
                            can_cancel_into_dodge: false,
                            can_chain_combo: true,
                            super_armor: true,
                        },
                        AbilityPhaseDef {
                            phase_name: "Recovery".into(),
                            duration_s: 0.20,
                            payload_active: false,
                            can_cancel_into_dodge: true,
                            can_chain_combo: true,
                            super_armor: false,
                        },
                    ],
                    delivery: AbilityDeliveryPayload::AreaOfEffect {
                        shape: AoeShape::Sphere { radius_m: radius },
                        forward_offset_m: 1.0,
                        max_targets: 8,
                        falloff_exponent: 0.0,
                        base_damage,
                        damage_type: "Energy".into(),
                        knockback_impulse: 9.5,
                        launch_up_impulse: 2.0,
                        reaction: HitReaction::Knockback,
                        hitstop_s: 0.06,
                    },
                    timeline_cues: vec![AbilityTimelineCue {
                        time_s: 0.14,
                        event: AbilityCuePayload::TriggerPayload {
                            magnitude_multiplier: 1.0,
                        },
                    }],
                    effects_on_self: vec![],
                    effects_on_target: vec![],
                    chained_ability_ids: vec![],
                };
                list.retain(|a| a.id != ab_id);
                list.push(asset);
                std::fs::create_dir_all(&data_dir)?;
                std::fs::write(&ab_path, serde_json::to_string_pretty(&list)?)?;
                Ok(json!({
                    "status": "saved",
                    "path": ab_path,
                    "ability_id": ab_id,
                    "total_abilities": list.len()
                }))
            }
            "engine.gameplay_validate_and_find_references" => {
                use engine_gameplay::action_combat::AttackData;
                use engine_gameplay::factions_progression::FactionRegistry;
                use engine_gameplay::gas::AttributeSchemaAsset;
                use engine_gameplay::items_inventory::ProjectItemCatalog;
                use engine_gameplay::universal_gas::UniversalAbilityAsset;
                use engine_gameplay::validator_refs::{
                    find_gameplay_references, validate_gameplay_bundle, GameplayBundleView,
                };
                let data_dir = std::path::PathBuf::from(
                    args.get("data_dir")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Content/Data"),
                );
                let attrs: Option<AttributeSchemaAsset> =
                    std::fs::read_to_string(data_dir.join("attributes.json"))
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok());
                let items = ProjectItemCatalog::load_from_file(&data_dir.join("items.json")).ok();
                let factions =
                    FactionRegistry::load_from_file(&data_dir.join("factions.json")).ok();
                let mut abilities: Vec<UniversalAbilityAsset> =
                    std::fs::read_to_string(data_dir.join("abilities_universal.json"))
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_default();
                if let Ok(raw_legacy) = std::fs::read_to_string(data_dir.join("abilities.json")) {
                    if let Ok(legacy_list) = serde_json::from_str::<Vec<AttackData>>(&raw_legacy) {
                        for atk in &legacy_list {
                            if !abilities.iter().any(|a| a.id == atk.attack_id) {
                                abilities.push(UniversalAbilityAsset::from_legacy_attack_data(atk));
                            }
                        }
                    }
                }
                let view = GameplayBundleView {
                    attributes: attrs.as_ref(),
                    abilities: &abilities,
                    combo_graphs: &[],
                    items: items.as_ref(),
                    factions: factions.as_ref(),
                    skill_tree: None,
                    missions: None,
                };
                let issues = validate_gameplay_bundle(&view);
                let refs = args
                    .get("reference_query")
                    .and_then(|v| v.as_str())
                    .map(|q| find_gameplay_references(q, &view))
                    .unwrap_or_default();
                Ok(json!({
                    "issue_count": issues.len(),
                    "issues": issues,
                    "reference_matches": refs
                }))
            }
            "engine.input_list_devices_and_contexts" => {
                let router = self.ctx.input_router.read();
                let devices: Vec<_> = router.devices.values().cloned().collect();
                let players: Vec<Value> = router
                    .players
                    .values()
                    .map(|p| {
                        json!({
                            "player_id": p.player_id,
                            "active_device_kind": p.active_device_kind,
                            "contexts": p.active_contexts.iter().map(|c| c.id.clone()).collect::<Vec<_>>()
                        })
                    })
                    .collect();
                Ok(json!({
                    "total_events_processed": router.total_events_processed,
                    "devices": devices,
                    "players": players
                }))
            }
            "engine.input_inject_synthetic" => {
                use engine_core::input::{PhysicalInput, RawInputEvent};
                let device_id = args.get("device_id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let key = args
                    .get("key")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'key'"))?;
                let value = args.get("value").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                let mut router = self.ctx.input_router.write();
                let ts = (router.sim_time_sec * 1_000_000.0) as u64;
                router.push_raw_event(RawInputEvent {
                    device_id,
                    input: PhysicalInput::Key(key.to_string()),
                    value,
                    timestamp_us: ts,
                    is_synthetic: true,
                });
                router.tick(0.016);
                Ok(json!({
                    "ok": true,
                    "total_events_processed": router.total_events_processed
                }))
            }
            "engine.input_rebind_action" => {
                use engine_core::input::{PhysicalInput, RebindConflictPolicy};
                let player_id = args.get("player_id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let context_id = args
                    .get("context_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'context_id'"))?;
                let action_id = args
                    .get("action_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'action_id'"))?;
                let new_key = args
                    .get("new_key")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'new_key'"))?;
                let policy = match args
                    .get("policy")
                    .and_then(|v| v.as_str())
                    .unwrap_or("SwapBindings")
                {
                    "RejectDuplicate" => RebindConflictPolicy::RejectDuplicate,
                    "AllowDuplicate" => RebindConflictPolicy::AllowDuplicate,
                    "ReplaceExisting" => RebindConflictPolicy::ReplaceExisting,
                    _ => RebindConflictPolicy::SwapBindings,
                };
                self.ctx
                    .input_router
                    .write()
                    .rebind_action(
                        player_id,
                        context_id,
                        action_id,
                        PhysicalInput::Key(new_key.into()),
                        policy,
                    )
                    .map_err(|e| anyhow::anyhow!(e))?;
                Ok(json!({ "ok": true, "rebound": action_id, "new_key": new_key }))
            }
            "engine.create_procedural_building" => {
                use engine_world::procedural_graph::{ProceduralBuildingSpec, RoofType};
                use engine_world::world_generators::generate_building;
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ProceduralBuilding");
                let footprint: Vec<[f32; 2]> = args
                    .get("footprint")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|p| {
                                let a = p.as_array()?;
                                Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
                            })
                            .collect()
                    })
                    .filter(|v: &Vec<[f32; 2]>| v.len() >= 3)
                    .unwrap_or_else(|| vec![[0.0, 0.0], [12.0, 0.0], [12.0, 10.0], [0.0, 10.0]]);
                let roof_type = match args
                    .get("roof_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("gable")
                {
                    "flat" => RoofType::Flat,
                    "hip" => RoofType::Hip,
                    "pyramid" => RoofType::Pyramid,
                    _ => RoofType::Gable,
                };
                let spec = ProceduralBuildingSpec {
                    schema_version: 1,
                    name: name.into(),
                    seed: args.get("seed").and_then(|v| v.as_u64()).unwrap_or(1),
                    footprint,
                    floors: args.get("floors").and_then(|v| v.as_u64()).unwrap_or(4) as u32,
                    floor_height: args
                        .get("floor_height")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(3.2) as f32,
                    wall_material: args
                        .get("wall_material")
                        .and_then(|v| v.as_str())
                        .unwrap_or("rock")
                        .into(),
                    roof_type,
                    roof_height: 2.2,
                    balconies_enabled: args
                        .get("balconies_enabled")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(true),
                    balcony_depth: 1.1,
                    generate_interiors: args
                        .get("generate_interiors")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false),
                    generate_collision: true,
                    lod_levels: 3,
                };
                let gen = generate_building(&spec)?;
                let mesh_name = gen.mesh.name.clone();
                let mat_name = gen.mesh.material_name.clone();
                let tris = gen.mesh.triangle_count();
                self.ctx
                    .register_mesh_shared(mesh_name.clone(), gen.mesh, false);
                let mut ent = Entity::new(name);
                ent.mesh = Some(mesh_name);
                ent.material = Some(mat_name);
                let id = self.ctx.world.write().spawn(ent);
                Ok(
                    json!({ "entity_id": id.to_string(), "triangles": tris, "semantics": gen.semantics }),
                )
            }
            "engine.create_procedural_vehicle" => {
                use engine_world::procedural_graph::ProceduralVehicleSpec;
                use engine_world::world_generators::generate_vehicle;
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ProceduralVehicle");
                let pos = parse_vec3(args.get("position"), Vec3::ZERO);
                let spec = ProceduralVehicleSpec {
                    schema_version: 1,
                    name: name.into(),
                    length_m: args.get("length_m").and_then(|v| v.as_f64()).unwrap_or(4.4) as f32,
                    width_m: args.get("width_m").and_then(|v| v.as_f64()).unwrap_or(1.85) as f32,
                    height_m: args
                        .get("height_m")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(1.38) as f32,
                    wheel_radius_m: 0.34,
                    wheel_width_m: 0.24,
                    body_material: args
                        .get("body_material")
                        .and_then(|v| v.as_str())
                        .unwrap_or("metal")
                        .into(),
                    mass_kg: 1400.0,
                    door_count: 4,
                };
                let veh = generate_vehicle(&spec);
                let mesh_name = veh.body_mesh.name.clone();
                let mat_name = veh.body_mesh.material_name.clone();
                self.ctx
                    .register_mesh_shared(mesh_name.clone(), veh.body_mesh, false);
                let mut ent = Entity::new(name);
                ent.mesh = Some(mesh_name);
                ent.material = Some(mat_name);
                ent.transform = Transform::from_xyz(pos.x, pos.y, pos.z);
                let id = self.ctx.world.write().spawn(ent);
                Ok(json!({
                    "entity_id": id.to_string(),
                    "wheels": veh.wheel_meshes.len(),
                    "doors": veh.door_pivots.len(),
                    "sockets": veh.sockets
                }))
            }
            "engine.create_parametric_object" => {
                use engine_world::procedural_graph::{ParametricObjectKind, ProceduralObjectSpec};
                use engine_world::world_generators::generate_parametric_object;
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ParametricObject");
                let pos = parse_vec3(args.get("position"), Vec3::ZERO);
                let kind = match args
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or("chair")
                    .to_lowercase()
                    .as_str()
                {
                    "table" => ParametricObjectKind::Table,
                    "streetlamp" => ParametricObjectKind::StreetLamp,
                    "bench" => ParametricObjectKind::Bench,
                    _ => ParametricObjectKind::Chair,
                };
                let spec = ProceduralObjectSpec {
                    schema_version: 1,
                    name: name.into(),
                    kind,
                    width_m: args.get("width_m").and_then(|v| v.as_f64()).unwrap_or(0.55) as f32,
                    height_m: args
                        .get("height_m")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.95) as f32,
                    depth_m: args.get("depth_m").and_then(|v| v.as_f64()).unwrap_or(0.52) as f32,
                    material: args
                        .get("material")
                        .and_then(|v| v.as_str())
                        .unwrap_or("wood")
                        .into(),
                    generate_collision: true,
                    lod_levels: 3,
                };
                let mesh = generate_parametric_object(&spec);
                let tris = mesh.triangle_count();
                let mesh_name = mesh.name.clone();
                let mat_name = mesh.material_name.clone();
                self.ctx
                    .register_mesh_shared(mesh_name.clone(), mesh, false);
                let mut ent = Entity::new(name);
                ent.mesh = Some(mesh_name);
                ent.material = Some(mat_name);
                ent.transform = Transform::from_xyz(pos.x, pos.y, pos.z);
                let id = self.ctx.world.write().spawn(ent);
                Ok(json!({ "entity_id": id.to_string(), "triangles": tris }))
            }
            "engine.geo_convert_wgs84_to_enu" => {
                use engine_world::geospatial_lidar::{
                    wgs84_to_engine_local, wgs84_to_utm, Wgs84Coord,
                };
                let lat = args
                    .get("lat")
                    .and_then(|v| v.as_f64())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'lat'"))?;
                let lon = args
                    .get("lon")
                    .and_then(|v| v.as_f64())
                    .ok_or_else(|| anyhow::anyhow!("Missing 'lon'"))?;
                let alt = args.get("alt").and_then(|v| v.as_f64()).unwrap_or(14.0);
                let pt = Wgs84Coord {
                    lat_deg: lat,
                    lon_deg: lon,
                    alt_m: alt,
                };
                let origin = Wgs84Coord::palermo_teatro_massimo();
                let local = wgs84_to_engine_local(pt, origin);
                let utm = wgs84_to_utm(pt);
                Ok(json!({
                    "local_enu_meters": local.to_array(),
                    "utm": utm
                }))
            }
            "engine.env_configure_sky_and_weather" => {
                use engine_world::environment::{WeatherPreset, WeatherState};
                use engine_world::time_climate::{
                    CalendarConfig, WorldClock, WorldEnvironmentDirector,
                };
                let lat = args
                    .get("latitude_deg")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(38.1157) as f32;
                let month = args.get("month").and_then(|v| v.as_u64()).unwrap_or(8) as u32;
                let day = args.get("day").and_then(|v| v.as_u64()).unwrap_or(15) as u32;
                let hour = args.get("hour").and_then(|v| v.as_f64()).unwrap_or(18.5);
                let snowline = args
                    .get("snowline_altitude_m")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1500.0) as f32;
                let preset = match args
                    .get("weather")
                    .and_then(|v| v.as_str())
                    .unwrap_or("clear")
                    .to_lowercase()
                    .as_str()
                {
                    "overcast" => WeatherPreset::Overcast,
                    "rain" => WeatherPreset::HeavyRain,
                    "thunderstorm" => WeatherPreset::Thunderstorm,
                    "snow" => WeatherPreset::Snow,
                    "fog" => WeatherPreset::Fog,
                    "sandstorm" => WeatherPreset::Sandstorm,
                    _ => WeatherPreset::Clear,
                };
                let mut dir = WorldEnvironmentDirector::palermo_mediterranean();
                dir.latitude_deg = lat;
                dir.snowline_altitude_m = snowline;
                dir.clock = WorldClock::new(
                    CalendarConfig::earth_gregorian(1200.0),
                    2026,
                    month,
                    day,
                    hour,
                );
                dir.base_weather = WeatherState::from_preset(preset);
                let solar = dir.current_solar_position();
                let sample_ground = dir.sample_weather_at(Vec3::ZERO);
                Ok(json!({
                    "season": dir.clock.current_season_name(),
                    "solar": solar,
                    "weather_at_origin": sample_ground,
                    "snowline_altitude_m": snowline
                }))
            }
            "engine.landscape_spawn_demo" => {
                use engine_world::landscape_demos::{
                    spawn_landscape_demo_into_world, LandscapeDemoKind,
                };
                let kind = match args
                    .get("demo")
                    .and_then(|v| v.as_str())
                    .unwrap_or("mediterranean")
                    .to_lowercase()
                    .as_str()
                {
                    "terrain_lab" => LandscapeDemoKind::Demo1TerrainLab,
                    "mountain_valley" => LandscapeDemoKind::Demo3MountainValley,
                    "desert" => LandscapeDemoKind::Demo4Desert,
                    "tropical_island" => LandscapeDemoKind::Demo5TropicalIsland,
                    "water_physics" => LandscapeDemoKind::Demo6WaterPhysicsLab,
                    "large_world" => LandscapeDemoKind::Demo7LargeWorldStreaming,
                    "dynamic_terrain" => LandscapeDemoKind::Demo8DynamicTerrain,
                    "procedural_ai" => LandscapeDemoKind::Demo9ProceduralAiWorld,
                    _ => LandscapeDemoKind::Demo2Mediterranean,
                };
                let msg = spawn_landscape_demo_into_world(kind, &self.ctx);
                Ok(json!({ "status": "ok", "message": msg }))
            }
            "engine.landscape_create_world" => {
                use engine_world::landscape_demos::{
                    build_landscape_demo, spawn_landscape_demo_into_world, LandscapeDemoKind,
                };
                let dry_run = args
                    .get("dry_run")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let spawn_in_editor = args
                    .get("spawn_in_editor")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let kind = match args
                    .get("preset")
                    .and_then(|v| v.as_str())
                    .unwrap_or("mediterranean")
                    .to_lowercase()
                    .as_str()
                {
                    "terrain_lab" => LandscapeDemoKind::Demo1TerrainLab,
                    "mountain_valley" => LandscapeDemoKind::Demo3MountainValley,
                    "desert" => LandscapeDemoKind::Demo4Desert,
                    "tropical_island" => LandscapeDemoKind::Demo5TropicalIsland,
                    _ => LandscapeDemoKind::Demo2Mediterranean,
                };
                let demo = build_landscape_demo(kind);
                let spawned_msg = if !dry_run && spawn_in_editor {
                    Some(spawn_landscape_demo_into_world(kind, &self.ctx))
                } else {
                    None
                };
                Ok(json!({
                    "dry_run": dry_run,
                    "preset": kind.display_name(),
                    "tiles": demo.landscape.tiles.len(),
                    "layers": demo.landscape.layers.len(),
                    "water_bodies": demo.water.bodies.len(),
                    "packed_vegetation_instances": demo.vegetation.total_instances(),
                    "spawned": spawned_msg
                }))
            }
            "engine.water_query_and_buoyancy" => {
                use engine_world::water::WaterEngine;
                let pos = parse_vec3(args.get("position"), Vec3::new(0.0, -1.0, 0.0));
                let sea_level = args
                    .get("sea_level_m")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0) as f32;
                let time_s = args.get("time_s").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let vol = args
                    .get("object_volume_m3")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0) as f32;
                let mut water = WaterEngine::new();
                water.add_ocean("QueryOcean", sea_level);
                let query = water.query_water_at(pos, time_s);
                let underwater = water.compute_underwater_state(pos, time_s);
                let buoyancy = water.compute_buoyancy_force(pos, Vec3::ZERO, 1.5, vol, 1.0, time_s);
                Ok(json!({
                    "query": query,
                    "underwater": underwater,
                    "buoyancy": buoyancy
                }))
            }
            "engine.command_execute" => {
                use engine_core::command::EngineCommand;
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("spawn_entity");
                let dry_run = args
                    .get("dry_run")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                match action {
                    "undo" => {
                        let ok = self.ctx.command_processor.write().undo(&self.ctx);
                        Ok(json!({ "action": "undo", "applied": ok }))
                    }
                    "redo" => {
                        let ok = self.ctx.command_processor.write().redo(&self.ctx);
                        Ok(json!({ "action": "redo", "applied": ok }))
                    }
                    _ => {
                        let name = args
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("CmdEntity")
                            .to_string();
                        let mesh = args.get("mesh").and_then(|v| v.as_str()).map(String::from);
                        let material = args
                            .get("material")
                            .and_then(|v| v.as_str())
                            .map(String::from);
                        let pos = parse_vec3(args.get("position"), Vec3::ZERO);
                        let cmd = EngineCommand::SpawnEntity {
                            name,
                            class_name: Some("CommandActor".into()),
                            transform: Transform::from_xyz(pos.x, pos.y, pos.z),
                            mesh,
                            material,
                        };
                        let receipt = self
                            .ctx
                            .command_processor
                            .write()
                            .execute(&self.ctx, cmd, dry_run)
                            .map_err(|e| anyhow::anyhow!(e))?;
                        Ok(json!({ "receipt": receipt }))
                    }
                }
            }
            "engine.geometry_create_primitive" => {
                use engine_core::command::EngineCommand;
                use engine_world::geometry_kernel::{
                    primitive_arch, primitive_dome, primitive_ellipsoid, primitive_helix,
                };
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("KernelPrim")
                    .to_string();
                let kind = args
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .unwrap_or("dome")
                    .to_lowercase();
                let r = args.get("radius").and_then(|v| v.as_f64()).unwrap_or(2.0) as f32;
                let mat = args
                    .get("material")
                    .and_then(|v| v.as_str())
                    .unwrap_or("concrete")
                    .to_string();
                let pos = parse_vec3(args.get("position"), Vec3::ZERO);
                let mesh = match kind.as_str() {
                    "ellipsoid" => {
                        primitive_ellipsoid(&name, Vec3::new(r, r * 0.7, r * 1.2), 12, 16)
                    }
                    "arch" => primitive_arch(&name, r * 2.0, r * 0.25, r * 0.5, 12),
                    "helix" => primitive_helix(&name, r, r * 0.6, 3.0, r * 0.12, 48),
                    _ => primitive_dome(&name, r, 10, 16),
                };
                let tris = mesh.triangle_count();
                let mesh_name = format!("prim_{}_{}", kind, name);
                self.ctx
                    .register_mesh_shared(mesh_name.clone(), mesh, false);
                let cmd = EngineCommand::SpawnEntity {
                    name,
                    class_name: Some("GeometryActor".into()),
                    transform: Transform::from_xyz(pos.x, pos.y, pos.z),
                    mesh: Some(mesh_name),
                    material: Some(mat),
                };
                let receipt = self
                    .ctx
                    .command_processor
                    .write()
                    .execute(&self.ctx, cmd, false)
                    .map_err(|e| anyhow::anyhow!(e))?;
                Ok(json!({ "triangles": tris, "receipt": receipt }))
            }
            "engine.interaction_create_door_preset" => {
                use engine_core::command::EngineCommand;
                use engine_gameplay::interaction_plugins::OpeningMechanism;
                let name = args
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("InteractiveDoor")
                    .to_string();
                let material = args
                    .get("material")
                    .and_then(|v| v.as_str())
                    .unwrap_or("wood")
                    .to_string();
                let max_angle = args
                    .get("max_angle_deg")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(110.0) as f32;
                let req_key = args
                    .get("required_key")
                    .and_then(|v| v.as_str())
                    .map(String::from);
                let pos = parse_vec3(args.get("position"), Vec3::ZERO);

                let mut door = OpeningMechanism::wooden_door(1, name.clone(), max_angle, req_key);
                door.material_tag = material.clone();
                let interactable = door.to_interactable(pos);
                let cmd = EngineCommand::SpawnEntity {
                    name,
                    class_name: Some("InteractiveDoorActor".into()),
                    transform: Transform::from_xyz(pos.x, pos.y, pos.z),
                    mesh: Some("cube".into()),
                    material: Some(material),
                };
                let receipt = self
                    .ctx
                    .command_processor
                    .write()
                    .execute(&self.ctx, cmd, false)
                    .map_err(|e| anyhow::anyhow!(e))?;
                Ok(json!({
                    "door": door,
                    "interactable": interactable,
                    "receipt": receipt
                }))
            }
            "engine.vfx_generate_from_prompt" => {
                use engine_render::niagara::generate_vfx_from_prompt;
                let prompt = args
                    .get("prompt")
                    .and_then(|v| v.as_str())
                    .unwrap_or("fuoco realistico con scintille");
                let spawn_now = args.get("spawn").and_then(|v| v.as_bool()).unwrap_or(true);
                let pos = parse_vec3(args.get("position"), Vec3::new(0.0, 1.0, 0.0));
                let bundle = generate_vfx_from_prompt(prompt);
                let sys_json = serde_json::to_value(&bundle.system).unwrap_or(Value::Null);
                self.ctx.hooks.do_action(
                    "vfx.register_generated",
                    agent_id,
                    &json!({
                        "system": sys_json,
                        "spawn": spawn_now,
                        "position": pos.to_array(),
                    }),
                );
                Ok(json!({
                    "system_name": bundle.system.name,
                    "archetype": bundle.detected_archetype,
                    "category": bundle.category.label(),
                    "emitters": bundle.system.emitters.len(),
                    "summary": bundle.summary,
                    "envelope": bundle.envelope,
                }))
            }
            "engine.vfx_optimize_budget" => {
                use engine_render::niagara::{
                    build_complete_vfx_preset_catalog, generate_vfx_from_prompt,
                    optimize_vfx_gpu_cost,
                };
                let target_id = args
                    .get("system_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("NS_Fire_Campfire");
                let reduction = args
                    .get("reduction_01")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.35) as f32;
                let (_cat, systems) = build_complete_vfx_preset_catalog();
                let mut sys = systems
                    .into_iter()
                    .find(|s| s.name == target_id)
                    .unwrap_or_else(|| generate_vfx_from_prompt(target_id).system);
                let report = optimize_vfx_gpu_cost(&mut sys, reduction);
                self.ctx.hooks.do_action(
                    "vfx.register_generated",
                    agent_id,
                    &json!({ "system": sys, "spawn": false, "position": [0.0, 0.0, 0.0] }),
                );
                Ok(json!({ "report": report, "optimized_system": sys }))
            }
            "engine.vfx_list_presets" => {
                use engine_render::niagara::build_complete_vfx_preset_catalog;
                let category_filter = args
                    .get("category")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_lowercase();
                let (catalog, _) = build_complete_vfx_preset_catalog();
                let items: Vec<Value> = catalog
                    .values()
                    .filter(|d| {
                        category_filter.is_empty()
                            || d.category.label().to_lowercase().contains(&category_filter)
                            || format!("{:?}", d.category)
                                .to_lowercase()
                                .contains(&category_filter)
                    })
                    .map(|d| {
                        json!({
                            "id": d.id,
                            "display_name": d.display_name,
                            "category": d.category.label(),
                            "style": format!("{:?}", d.style),
                            "cost": format!("{:?}", d.cost),
                            "priority": format!("{:?}", d.priority),
                        })
                    })
                    .collect();
                Ok(json!({ "total": items.len(), "presets": items }))
            }
            "engine.vfx_spawn" => {
                let system_name = args
                    .get("system_name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("NS_Fire_Campfire");
                let pos = parse_vec3(args.get("position"), Vec3::new(0.0, 1.0, 0.0));
                let scale = args.get("scale").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
                let tag = args.get("tag").and_then(|v| v.as_str()).unwrap_or("McpVfx");
                self.ctx.hooks.do_action(
                    "niagara.spawn_at_location",
                    agent_id,
                    &json!({
                        "system_name": system_name,
                        "location": pos.to_array(),
                        "scale": scale,
                        "tag": tag,
                    }),
                );
                Ok(
                    json!({ "spawned": system_name, "position": pos.to_array(), "scale": scale, "tag": tag }),
                )
            }
            "engine.vfx_open_lab" => {
                let lab = args
                    .get("lab")
                    .and_then(|v| v.as_str())
                    .unwrap_or("vfx_laboratory");
                self.ctx
                    .hooks
                    .do_action("vfx.open_lab", agent_id, &json!({ "lab": lab }));
                Ok(json!({ "opened_vfx_lab": lab }))
            }
            "engine.reflection_schema" => {
                let fmt = args
                    .get("format")
                    .and_then(|v| v.as_str())
                    .unwrap_or("json");
                let reg = self.ctx.reflection.read();
                if fmt.eq_ignore_ascii_case("markdown") {
                    Ok(json!({ "markdown": reg.generate_markdown_docs(&self.ctx) }))
                } else {
                    Ok(reg.export_unified_schema_json(&self.ctx))
                }
            }
            "engine.invoke_reflected_action" => {
                let action_id = args.get("action_id").and_then(|v| v.as_str()).unwrap_or("");
                let params = args.get("params").cloned().unwrap_or_else(|| json!({}));
                let res = self
                    .ctx
                    .reflection
                    .read()
                    .invoke_action(&self.ctx, action_id, &params)
                    .map_err(|e| anyhow::anyhow!(e))?;
                Ok(res)
            }
            other => {
                if let Some(res) = self.try_call_agent_tool(agent_id, other, args) {
                    res
                } else if let Some(res) = self.try_call_animation_tool(agent_id, other, args) {
                    res
                } else if let Some(res) = self.try_call_ui_tool(agent_id, other, args) {
                    res
                } else {
                    anyhow::bail!("Unknown MCP tool '{}'", other)
                }
            }
        }
    }
}

fn parse_vec3(v: Option<&Value>, default: Vec3) -> Vec3 {
    let Some(arr) = v.and_then(|x| x.as_array()) else {
        return default;
    };
    if arr.len() < 3 {
        return default;
    }
    Vec3::new(
        arr[0].as_f64().unwrap_or(default.x as f64) as f32,
        arr[1].as_f64().unwrap_or(default.y as f64) as f32,
        arr[2].as_f64().unwrap_or(default.z as f64) as f32,
    )
}

#[cfg(test)]
mod reflection_and_dedup_tests {
    use super::*;

    #[test]
    fn video_effect_updates_are_validated_and_only_queue_supplied_values() {
        let server = McpServer::new(EngineContext::new(), Arc::new(MultiAgentCoordinator::new()));
        for invalid in [
            json!({}),
            json!({"color_levels": -1}),
            json!({"crt_scanlines": "1"}),
            json!({"vertex_snap_grid": 1.0e40}),
        ] {
            assert!(server
                .call_tool("engine.set_video_effects", &invalid)
                .is_err());
        }
        assert!(server.coordinator.drain_editor_actions().is_empty());

        let effects = json!({"vertex_snap_grid": 60.0, "crt_scanlines": 0.0});
        let reply = server
            .call_tool("engine.set_video_effects", &effects)
            .unwrap();
        assert_eq!(reply, json!({"queued": true, "effects": effects}));
        assert_eq!(
            server.coordinator.drain_editor_actions(),
            [json!({"action": "set_video_effects", "effects": effects})]
        );
    }

    #[test]
    fn mcp_tools_manifest_has_zero_duplicates_and_exposes_unified_reflection() {
        let ctx = EngineContext::new();
        let srv = McpServer::new(ctx.clone(), Arc::new(MultiAgentCoordinator::new()));
        let manifest = srv.tools_manifest();
        let arr = manifest
            .as_array()
            .expect("tools_manifest must be an array");
        let mut seen = std::collections::HashSet::new();
        for tool in arr {
            let name = tool["name"].as_str().expect("tool must have a string name");
            assert!(
                seen.insert(name.to_string()),
                "Duplicate MCP tool schema detected: '{}'",
                name
            );
        }
        assert!(seen.contains("engine.reflection_schema"));
        assert!(seen.contains("engine.invoke_reflected_action"));

        let schema = srv
            .call_tool("engine.reflection_schema", &json!({}))
            .unwrap();
        assert!(schema["class_count"].as_u64().unwrap_or(0) >= 10);

        let spawned = srv
            .call_tool(
                "engine.invoke_reflected_action",
                &json!({
                    "action_id": "world.spawn_entity",
                    "params": { "name": "McpReflectedActor", "mesh": "cube", "material": "metal", "position": [2.0, 1.0, 0.0] }
                }),
            )
            .unwrap();
        assert_eq!(spawned["command_name"], "SpawnEntity");
        assert!(ctx.world.read().find_by_name("McpReflectedActor").is_some());
    }
}
