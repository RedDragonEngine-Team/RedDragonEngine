//! MCP OpenAI Function-Calling Export, Resources (engine://world/*) & Workflow Prompts.

use crate::McpServer;
use serde_json::{json, Value};

impl McpServer {
    /// Return OpenAI-compatible Function Calling `tools` array (underscore tool names `engine_*`)
    /// ready for LM Studio, Unsloth, Ollama, vLLM, and OpenAI Agents SDK.
    pub fn openai_tools_manifest(&self) -> Value {
        let tools = self.tools_manifest();
        let arr: Vec<Value> = tools
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|t| {
                let raw_name = t.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let safe_name = raw_name.replace('.', "_");
                json!({
                    "type": "function",
                    "function": {
                        "name": safe_name,
                        "description": t.get("description").cloned().unwrap_or(json!("")),
                        "parameters": t.get("inputSchema").cloned().unwrap_or(json!({ "type": "object", "properties": {} }))
                    }
                })
            })
            .collect();
        Value::Array(arr)
    }

    /// Return MCP `resources/list` manifest for Antigravity, Claude Code, Codex, and LM Studio.
    pub fn resources_manifest(&self) -> Value {
        json!([
            { "uri": "engine://world/scene", "name": "Live Scene Snapshot", "description": "Compact full world, lights, blueprints, materials, and profiler snapshot", "mimeType": "application/json" },
            { "uri": "engine://world/entities", "name": "World Entities", "description": "All entities in the active level", "mimeType": "application/json" },
            { "uri": "engine://world/lights", "name": "World Lights", "description": "All Light Actors (Directional, Point, Spot, Rect, SkyLight)", "mimeType": "application/json" },
            { "uri": "engine://world/blueprints", "name": "Blueprints", "description": "All Blueprint graphs and exposed variables", "mimeType": "application/json" },
            { "uri": "engine://world/materials", "name": "Materials", "description": "All PBR materials in the MaterialLibrary", "mimeType": "application/json" },
            { "uri": "engine://world/hooks", "name": "Engine Hooks", "description": "Standard core hooks, registered listeners, and recent hook activity", "mimeType": "application/json" },
            { "uri": "engine://world/profiler", "name": "Live Profiler", "description": "Latest CPU/GPU frame metrics", "mimeType": "application/json" },
            { "uri": "engine://world/diagnostics", "name": "Engine Diagnostics", "description": "Real-time counts of entities, lights, materials, meshes, blueprints, hooks, and agents", "mimeType": "application/json" },
            { "uri": "engine://world/folders", "name": "Content Folders", "description": "Recursive list of Content/ folders & subfolders for the active project", "mimeType": "application/json" },
            { "uri": "engine://animation/assets", "name": "Animation & Skeletal Mesh Assets", "description": "All Skeletal Meshes, Animation Blueprints, Anim Montages, and Blend Spaces", "mimeType": "application/json" }
        ])
    }

    /// Read an MCP resource by URI.
    pub fn read_resource(&self, uri: &str) -> anyhow::Result<Value> {
        let data = match uri {
            "engine://world/scene" => self.call_tool("engine.get_scene_snapshot", &json!({}))?,
            "engine://world/entities" => self.call_tool("engine.list_entities", &json!({}))?,
            "engine://world/lights" => {
                let w = self.ctx.world.read();
                let lights: Vec<Value> = w
                    .entities
                    .values()
                    .filter_map(|e| {
                        e.light.as_ref().map(|l| {
                            json!({
                                "name": e.name,
                                "kind": format!("{:?}", l.kind),
                                "position": e.transform.position.to_array(),
                                "color": l.color,
                                "intensity": l.intensity,
                                "radius": l.radius,
                                "cast_shadows": l.cast_shadows,
                                "active": e.active
                            })
                        })
                    })
                    .collect();
                json!({ "count": lights.len(), "lights": lights })
            }
            "engine://world/blueprints" => self.call_tool("engine.bp_list", &json!({}))?,
            "engine://world/materials" => self.call_tool("engine.list_materials", &json!({}))?,
            "engine://world/hooks" => self.call_tool("engine.list_hooks", &json!({}))?,
            "engine://world/profiler" => self.call_tool("engine.get_profiler", &json!({}))?,
            "engine://world/diagnostics" => {
                self.call_tool("engine.engine_diagnostics", &json!({}))?
            }
            "engine://world/folders" => {
                self.call_tool("engine.list_content_folders", &json!({}))?
            }
            "engine://animation/assets" => {
                self.call_tool("engine.list_animation_assets", &json!({}))?
            }
            _ => anyhow::bail!("Unknown MCP resource URI '{}'", uri),
        };
        Ok(json!({
            "contents": [{
                "uri": uri,
                "mimeType": "application/json",
                "text": serde_json::to_string_pretty(&data).unwrap_or_default()
            }]
        }))
    }

    /// Return MCP `prompts/list` workflow templates.
    pub fn prompts_manifest(&self) -> Value {
        json!([
            {
                "name": "build_level_scene",
                "description": "Design and populate a playable 3D level with actors, materials, and lighting.",
                "arguments": [{ "name": "theme", "description": "Visual theme (e.g. sci-fi hangar, medieval courtyard)", "required": true }]
            },
            {
                "name": "tune_third_person_character",
                "description": "Inspect and tune BP_ThirdPersonCharacter movement, jump, gravity, and camera boom live.",
                "arguments": [{ "name": "feel", "description": "Desired movement feel (e.g. fast arcade, heavy realistic)", "required": true }]
            },
            {
                "name": "setup_dramatic_lighting",
                "description": "Configure Dynamic 6-Axis GI and spawn Directional/Point/Spot/Rect lights with shadows.",
                "arguments": [{ "name": "mood", "description": "Lighting mood (e.g. sunset, noir, cyber neon)", "required": true }]
            },
            {
                "name": "create_victorian_horror_room",
                "description": "Batch-generate a Victorian Gothic horror room with dark materials, flickering lights, and interactive props.",
                "arguments": [{ "name": "room", "description": "Room theme (e.g. haunted library, crypt hallway)", "required": true }]
            },
            {
                "name": "audit_and_optimize_scene",
                "description": "Inspect live engine diagnostics, entity counts, lights, and materials to recommend optimizations.",
                "arguments": []
            },
            {
                "name": "setup_character_animation_suite",
                "description": "Create a character Skeletal Mesh, bind an Animation Blueprint, build a 2D Blend Space, and create combat Anim Montages.",
                "arguments": [{ "name": "character", "description": "Character name (e.g. Hero, VictorianSurvivor, Stalker)", "required": true }]
            }
        ])
    }
}
