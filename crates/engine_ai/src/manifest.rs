//! Complete MCP Tool Schemas (51+ Tools), OpenAI Function-Calling Export, Resources & Prompts.

use crate::McpServer;
use serde_json::{json, Value};

impl McpServer {
    /// Return the standard MCP `tools/list` schema so any AI client discovers every engine capability.
    pub fn tools_manifest(&self) -> Value {
        json!([
            {
                "name": "engine.register_agent",
                "description": "Register an AI agent in the multi-agent realtime session.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "agent_id": { "type": "string" },
                        "role": { "type": "string" }
                    },
                    "required": ["agent_id", "role"]
                }
            },
            {
                "name": "engine.spawn_entity",
                "description": "Spawn a 3D entity in the live Vulkan viewport.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "agent_id": { "type": "string" },
                        "name": { "type": "string" },
                        "mesh": { "type": "string", "description": "cube | sphere | plane | stairs | custom" },
                        "material": { "type": "string", "description": "metal | wood | plastic | iron | paper | dirt | fluid | rock | glass" },
                        "position": { "type": "array", "items": { "type": "number" } },
                        "scale": { "type": "array", "items": { "type": "number" } }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "engine.list_entities",
                "description": "List all entities in the current world with transforms and materials.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.set_viewport_mode",
                "description": "Switch the live Vulkan viewport mode (Lit, Unlit, Wireframe, LightingOnly, Normals, Depth).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "mode": { "type": "string" } },
                    "required": ["mode"]
                }
            },
            {
                "name": "engine.set_visual_preset",
                "description": "Switch the unified visual style preset between 'ps1' and 'ps5'.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "preset": { "type": "string" } },
                    "required": ["preset"]
                }
            },
            {
                "name": "engine.import_geojson",
                "description": "Generate 3D city buildings and street signs from GeoJSON (defaults to Palermo sample if omitted).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "agent_id": { "type": "string" },
                        "geojson": { "type": "string" },
                        "bevel_corners": { "type": "number" }
                    }
                }
            },
            {
                "name": "engine.create_material",
                "description": "Create a PBR + Physical/Functional material (metal, wood, plastic, iron, paper, dirt, fluid, rock).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "surface_type": { "type": "string" },
                        "base_color": { "type": "array", "items": { "type": "number" } },
                        "metallic": { "type": "number" },
                        "roughness": { "type": "number" }
                    },
                    "required": ["name", "surface_type"]
                }
            },
            {
                "name": "engine.fire_hook",
                "description": "Trigger a WordPress-style engine hook action across all plugins and scripts.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "hook_name": { "type": "string" },
                        "payload": { "type": "object" }
                    },
                    "required": ["hook_name"]
                }
            },
            {
                "name": "engine.modify_entity",
                "description": "Modify an existing entity's position, scale, material, or active flag.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "agent_id": { "type": "string" },
                        "name": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } },
                        "scale": { "type": "array", "items": { "type": "number" } },
                        "material": { "type": "string" },
                        "active": { "type": "boolean" }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "engine.delete_entity",
                "description": "Delete an entity by name from the live world.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "name": { "type": "string" } },
                    "required": ["name"]
                }
            },
            {
                "name": "engine.save_scene",
                "description": "Save the current world to a .scene.json file.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            },
            {
                "name": "engine.load_scene",
                "description": "Load a .scene.json file into the live world.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            },
            {
                "name": "engine.undo",
                "description": "Undo the last world modification.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.add_point_light",
                "description": "Add a dynamic GI point light to the live Vulkan scene.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "position": { "type": "array", "items": { "type": "number" } },
                        "color": { "type": "array", "items": { "type": "number" } },
                        "intensity": { "type": "number" },
                        "radius": { "type": "number" }
                    }
                }
            },
            {
                "name": "engine.list_hooks",
                "description": "List all registered WordPress-style action & filter hooks in the engine.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.capture_screenshot",
                "description": "Capture the live Vulkan 3D viewport framebuffer to a PNG file so the AI can visually inspect its work.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } }
                }
            },
            {
                "name": "engine.add_blueprint_node",
                "description": "Add a visual scripting Blueprint node (PrintLog, RotateEntityYaw, FireHook) to the live graph.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "kind": { "type": "string", "description": "PrintLog | RotateEntityYaw | FireHook" },
                        "target": { "type": "string" },
                        "value": { "type": "number" }
                    },
                    "required": ["title", "kind"]
                }
            },
            {
                "name": "engine.create_quest",
                "description": "Create a dynamic mission/quest with an objective in the live game.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "string" },
                        "title": { "type": "string" },
                        "summary": { "type": "string" },
                        "objective": { "type": "string" },
                        "trigger_event": { "type": "string" }
                    },
                    "required": ["id", "title", "objective"]
                }
            },
            {
                "name": "engine.add_ui_widget",
                "description": "Add a modular UMG HUD widget (ProgressBar, Text, Circle, Slot) to the live UI tree.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "kind": { "type": "string", "description": "Text | ProgressBar | Circle | Slot" },
                        "text": { "type": "string" },
                        "x": { "type": "number" },
                        "y": { "type": "number" }
                    },
                    "required": ["name", "kind"]
                }
            },
            {
                "name": "engine.set_prerendered_mode",
                "description": "Toggle Resident Evil GameCube-style Pre-Rendered Background + Z-Depth Mask GPU rendering.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "enabled": { "type": "boolean" } },
                    "required": ["enabled"]
                }
            },
            {
                "name": "engine.spawn_prefab",
                "description": "Spawn a reusable Prefab from the PrefabLibrary (e.g. PF_StreetLamp_Palermo, PF_HorrorCrate, PF_MetalBarrel).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "prefab_name": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } }
                    },
                    "required": ["prefab_name"]
                }
            },
            {
                "name": "engine.bp_list",
                "description": "List all Blueprint graphs, node counts, variables, and enabled states.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.bp_create",
                "description": "Create a new empty Blueprint graph in the live engine.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "name": { "type": "string" } },
                    "required": ["name"]
                }
            },
            {
                "name": "engine.bp_add_node",
                "description": "Add a Blueprint node to a named graph and return its UUID node_id.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "blueprint": { "type": "string" },
                        "title": { "type": "string" },
                        "kind": { "type": "string", "description": "EventBeginPlay|EventTick|EventOnHook|EventCustom|Branch|Sequence|FlipFlop|DoOnce|Delay|CallCustomEvent|PrintLog|SpawnEntity|SpawnPrefab|RotateEntityYaw|SetEntityMaterial|PlaySoundSurface|CameraShake|FireHook|NotifyQuestEvent" },
                        "target": { "type": "string" },
                        "value": { "type": "number" },
                        "x": { "type": "number" },
                        "y": { "type": "number" }
                    },
                    "required": ["blueprint", "title", "kind"]
                }
            },
            {
                "name": "engine.bp_connect",
                "description": "Connect an output pin of one Blueprint node to an input pin of another.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "blueprint": { "type": "string" },
                        "from_node": { "type": "string" },
                        "from_pin": { "type": "string" },
                        "to_node": { "type": "string" },
                        "to_pin": { "type": "string" }
                    },
                    "required": ["blueprint", "from_node", "from_pin", "to_node", "to_pin"]
                }
            },
            {
                "name": "engine.bp_trigger",
                "description": "Trigger BeginPlay, a Custom Event, or a Hook on a Blueprint immediately.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "blueprint": { "type": "string" },
                        "event_name": { "type": "string" }
                    },
                    "required": ["blueprint", "event_name"]
                }
            },
            {
                "name": "engine.bp_export_json",
                "description": "Export a full Blueprint graph as JSON.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "blueprint": { "type": "string" } },
                    "required": ["blueprint"]
                }
            },
            {
                "name": "engine.bp_import_json",
                "description": "Import a full Blueprint graph from JSON into the live engine.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "graph_json": { "type": "string" } },
                    "required": ["graph_json"]
                }
            },
            {
                "name": "engine.get_profiler",
                "description": "Inspect live CPU/GPU frame timings, draw calls, triangles, and detected bottlenecks.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.spawn_light",
                "description": "Spawn a real UE5 Light Actor (Directional, Point, Spot, Rect, SkyLight) with dynamic shadows visible in the Outliner and Vulkan viewport.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "kind": { "type": "string", "description": "Directional | Point | Spot | Rect | SkyLight" },
                        "position": { "type": "array", "items": { "type": "number" } },
                        "rotation_deg": { "type": "array", "items": { "type": "number" }, "description": "[yaw, pitch, roll] in degrees" },
                        "color": { "type": "array", "items": { "type": "number" } },
                        "intensity": { "type": "number" },
                        "radius": { "type": "number" },
                        "inner_cone": { "type": "number" },
                        "outer_cone": { "type": "number" },
                        "cast_shadows": { "type": "boolean" }
                    },
                    "required": ["name", "kind"]
                }
            },
            {
                "name": "engine.set_gi_settings",
                "description": "Configure Dynamic 6-Axis Global Illumination & Post-Processing (quality: Low|Medium|High|Ultra, sun_yaw, sun_pitch, bounce_intensity, exposure, ao_strength).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "quality": { "type": "string", "description": "Low | Medium | High | Ultra" },
                        "sun_yaw": { "type": "number" },
                        "sun_pitch": { "type": "number" },
                        "bounce_intensity": { "type": "number" },
                        "exposure": { "type": "number" },
                        "ao_strength": { "type": "number" }
                    }
                }
            },
            {
                "name": "engine.bp_get_variables",
                "description": "Inspect all exposed typed variables and current values of a Blueprint (e.g. BP_ThirdPersonCharacter).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "blueprint": { "type": "string" } },
                    "required": ["blueprint"]
                }
            },
            {
                "name": "engine.bp_set_variable",
                "description": "Modify a Blueprint variable live (e.g. WalkSpeed, SprintMultiplier, JumpVelocity, Gravity, CameraDistance, Health on BP_ThirdPersonCharacter).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "blueprint": { "type": "string" },
                        "name": { "type": "string" },
                        "value": {}
                    },
                    "required": ["blueprint", "name", "value"]
                }
            },
            {
                "name": "engine.bp_add_variable",
                "description": "Add a new typed variable (Bool, Int, Float, String, Vec3) to a Blueprint.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "blueprint": { "type": "string" },
                        "name": { "type": "string" },
                        "var_type": { "type": "string", "description": "Bool | Int | Float | String | Vec3" },
                        "default_value": {},
                        "category": { "type": "string" }
                    },
                    "required": ["blueprint", "name", "var_type"]
                }
            },
            {
                "name": "engine.bp_compile",
                "description": "Compile and validate a Blueprint graph and return its CompileReport.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "blueprint": { "type": "string" } },
                    "required": ["blueprint"]
                }
            },
            {
                "name": "engine.bp_add_comment",
                "description": "Add a colored UE5 Comment Box to a Blueprint graph.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "blueprint": { "type": "string" },
                        "title": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } },
                        "size": { "type": "array", "items": { "type": "number" } },
                        "color": { "type": "array", "items": { "type": "number" } }
                    },
                    "required": ["blueprint", "title"]
                }
            },
            {
                "name": "engine.bp_add_function",
                "description": "Add a reusable Blueprint Function sub-graph to a Blueprint.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "blueprint": { "type": "string" },
                        "name": { "type": "string" }
                    },
                    "required": ["blueprint", "name"]
                }
            },
            {
                "name": "engine.list_classes",
                "description": "List all reflected Actor/Component/Blueprint classes in the ClassRegistry.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.spawn_class",
                "description": "Instantiate any registered Actor or Blueprint class (e.g. BP_ThirdPersonCharacter, StaticMeshActor) in the level.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "class_name": { "type": "string" },
                        "name": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } }
                    },
                    "required": ["class_name", "name"]
                }
            },
            {
                "name": "engine.list_materials",
                "description": "List all PBR materials in the MaterialLibrary.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.list_prefabs",
                "description": "List all reusable Prefabs in the PrefabLibrary.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.set_camera",
                "description": "Move the live Vulkan editor camera to a specific position, target, and FOV.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "position": { "type": "array", "items": { "type": "number" } },
                        "target": { "type": "array", "items": { "type": "number" } },
                        "fov": { "type": "number" }
                    }
                }
            },
            {
                "name": "engine.pie_control",
                "description": "Start or stop Play-In-Editor (PIE) or simulation playback.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "playing": { "type": "boolean" },
                        "pie_active": { "type": "boolean" }
                    }
                }
            },
            {
                "name": "engine.apply_filter",
                "description": "Run a WordPress-style filter hook on a JSON value and return the transformed value.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "hook_name": { "type": "string" },
                        "value": {}
                    },
                    "required": ["hook_name", "value"]
                }
            },
            {
                "name": "engine.get_scene_snapshot",
                "description": "Return a compact full snapshot of the live level (entities, lights, blueprints, materials, hooks, profiler) ideal for LLM context.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.audio_list_patches",
                "description": "List all MetaSound Audio Middleware procedural patches, submix buses, and Mix Snapshots.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.audio_play_patch",
                "description": "Play a MetaSound patch live on WASAPI (e.g. MS_SciFi_Laser, MS_Explosion_Cinematic, MS_Ambient_Cathedral_Pad, MS_Impact_Metal) with optional 3D position & pitch.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "patch": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } },
                        "pitch": { "type": "number" },
                        "gain": { "type": "number" }
                    },
                    "required": ["patch"]
                }
            },
            {
                "name": "engine.audio_set_bus",
                "description": "Control a Submix Audio Bus (Master, SFX, Music, Ambient, UI, Voice): gain, mute, solo, and 3-Band EQ (low_db, mid_db, high_db).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "bus": { "type": "string", "description": "Master | SFX | Music | Ambient | UI | Voice" },
                        "gain": { "type": "number" },
                        "muted": { "type": "boolean" },
                        "solo": { "type": "boolean" },
                        "low_db": { "type": "number" },
                        "mid_db": { "type": "number" },
                        "high_db": { "type": "number" }
                    },
                    "required": ["bus"]
                }
            },
            {
                "name": "engine.audio_set_snapshot",
                "description": "Switch the active UE5 SoundMix / Audio Snapshot (Default, Combat, Stealth, Underwater, Cathedral, PauseMenu) with smooth live WASAPI interpolation.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "preset": { "type": "string", "description": "Default | Combat | Stealth | Underwater | Cathedral | PauseMenu" } },
                    "required": ["preset"]
                }
            },
            {
                "name": "engine.audio_set_music_state",
                "description": "Control the Interactive Music Director (BPM Quartz Clock + bar-quantized vertical stem state: Explore | Tension | Combat | Boss).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "state": { "type": "string", "description": "Explore | Tension | Combat | Boss" },
                        "bpm": { "type": "number" }
                    }
                }
            },
            {
                "name": "engine.set_post_process",
                "description": "Configure live Post-Processing settings (fxaa_enabled, bloom_threshold, bloom_intensity, ssao_strength, exposure, saturation, vignette).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "fxaa_enabled": { "type": "boolean" },
                        "bloom_threshold": { "type": "number" },
                        "bloom_intensity": { "type": "number" },
                        "ssao_strength": { "type": "number" },
                        "exposure": { "type": "number" },
                        "saturation": { "type": "number" },
                        "vignette": { "type": "number" }
                    }
                }
            },
            {
                "name": "engine.set_material_textures",
                "description": "Assign PBR texture maps (albedo_texture, normal_texture, metallic_roughness_texture, emissive_texture) to a material and upload to Vulkan GPU.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "material": { "type": "string" },
                        "albedo_texture": { "type": "string" },
                        "normal_texture": { "type": "string" },
                        "metallic_roughness_texture": { "type": "string" },
                        "emissive_texture": { "type": "string" }
                    },
                    "required": ["material"]
                }
            },
            {
                "name": "engine.physics_explode",
                "description": "Trigger a radial physics explosion impulse + MetaSound explosion SFX at a 3D world position.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "position": { "type": "array", "items": { "type": "number" } },
                        "radius": { "type": "number" },
                        "force": { "type": "number" }
                    }
                }
            },
            {
                "name": "engine.terrain_sculpt",
                "description": "Sculpt the live Landscape terrain heightmap at (x, z) using Raise, Lower, Flatten, or Smooth brush.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "brush": { "type": "string", "description": "Raise | Lower | Flatten | Smooth" },
                        "x": { "type": "number" },
                        "z": { "type": "number" },
                        "radius": { "type": "number" },
                        "strength": { "type": "number" }
                    },
                    "required": ["brush", "x", "z"]
                }
            },
            {
                "name": "engine.anim_set_state",
                "description": "Switch the active skeletal animation state on Remy / Mannequin (Idle, Walk, Run, Jump).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "state": { "type": "string" } },
                    "required": ["state"]
                }
            },
            {
                "name": "engine.sequencer_play",
                "description": "Start or pause the cinematic Cutscene Sequencer timeline.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "playing": { "type": "boolean" } },
                    "required": ["playing"]
                }
            },
            {
                "name": "engine.project_save",
                "description": "Save the entire live project (scene, blueprints, materials, UI widgets, MetaSound patches, manifest) to disk.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "ui.inspect_tree",
                "description": "Export a UMG Widget Blueprint (.ui.json) hierarchy, semantic tags, anchors, rects, and styles as machine-readable JSON.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            },
            {
                "name": "ui.apply_theme",
                "description": "Deterministically apply a PDA_UITheme preset (ue5_dark | survival_horror | high_contrast) to a .ui.json widget tree and run Pre/Post validation hooks.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "theme": { "type": "string", "description": "ue5_dark | survival_horror | high_contrast" }
                    },
                    "required": ["path"]
                }
            },
            {
                "name": "ui.validate_layout",
                "description": "Run UiLayoutLinter across 16:9, 21:9, 16:10, and 4:3 aspect ratios to detect clipping, zero-size widgets, missing semantic tags, and overlapping controls.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "path": { "type": "string" } },
                    "required": ["path"]
                }
            },
            {
                "name": "ui.refactor_widget",
                "description": "Atomically update a widget by semantic_tag or name (set semantic_tag, opacity, visible, rect [x,y,w,h]) and validate.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "path": { "type": "string" },
                        "target": { "type": "string" },
                        "semantic_tag": { "type": "string" },
                        "opacity": { "type": "number" },
                        "visible": { "type": "boolean" },
                        "rect": { "type": "array", "items": { "type": "number" } }
                    },
                    "required": ["path", "target"]
                }
            },
            {
                "name": "ui.control_view",
                "description": "Idempotent runtime UI view lifecycle control (OpenView | CloseView | SetViewState | PlayTransition) by semantic_tag.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "semantic_tag": { "type": "string" },
                        "command": { "type": "string", "description": "OpenView | CloseView | SetViewState | PlayTransition" }
                    },
                    "required": ["semantic_tag", "command"]
                }
            },
            {
                "name": "engine.spawn_lab_scene",
                "description": "Build one of the 5 demonstration/validation laboratory scenes (physics | character | material | level | large).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "lab": { "type": "string", "description": "physics | character | material | level | large" },
                        "scale": { "type": "integer", "description": "Entity count for LargeWorldBenchmark (64..5000)" }
                    },
                    "required": ["lab"]
                }
            },
            {
                "name": "engine.spawn_spline_road",
                "description": "Generate and spawn a Catmull-Rom 3D spline road mesh from control points.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "width": { "type": "number" },
                        "points": { "type": "array", "items": { "type": "array", "items": { "type": "number" } } }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "engine.run_pcg_scatter",
                "description": "Run deterministic Poisson-disk PCG foliage/prop scattering.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "asset_tag": { "type": "string" },
                        "count": { "type": "integer" },
                        "seed": { "type": "integer" },
                        "min_spacing": { "type": "number" }
                    }
                }
            },
            {
                "name": "engine.create_material_instance",
                "description": "Create a MaterialInstance inheriting from a parent material with PBR and weather/damage overrides.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "parent": { "type": "string" },
                        "roughness": { "type": "number" },
                        "metallic": { "type": "number" },
                        "wetness": { "type": "number" },
                        "damage": { "type": "number" }
                    },
                    "required": ["name", "parent"]
                }
            },
            {
                "name": "engine.spawn_visual_lab",
                "description": "Build one of the 7 Visual Quality Laboratory scenes (lighting | shadow | reflection | material | color | temporal | open_world).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "lab": { "type": "string" } },
                    "required": ["lab"]
                }
            },
            {
                "name": "engine.set_tone_mapper",
                "description": "Switch the live HDR tone mapper (aces | agx | filmic | reinhard).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "tone_mapper": { "type": "string" } },
                    "required": ["tone_mapper"]
                }
            },
            {
                "name": "engine.set_quality_profile",
                "description": "Apply an independent Graphics Quality Scalability Tier (very_low | low | medium | high | ultra | cinematic).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "tier": { "type": "string" } },
                    "required": ["tier"]
                }
            },
            {
                "name": "engine.discover_capabilities",
                "description": "Dynamically inspect all available engine modules, plugin catalog, game frameworks, project templates, and MCP tools.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.search_assets",
                "description": "Semantically search the Asset Catalog by text, asset_type, tags, memory budget, and commercial license compliance.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "text": { "type": "string" },
                        "asset_type": { "type": "string" },
                        "tags": { "type": "array", "items": { "type": "string" } },
                        "max_memory_bytes": { "type": "integer" },
                        "commercial_only": { "type": "boolean" },
                        "limit": { "type": "integer" }
                    }
                }
            },
            {
                "name": "engine.validate_asset_licenses",
                "description": "Run a project-wide License & Provenance compliance audit (CommercialStrict | OpenSourceRelease | PrototypePermissive) and generate Attribution Notices.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "policy": { "type": "string", "description": "CommercialStrict | OpenSourceRelease | PrototypePermissive" }
                    }
                }
            },
            {
                "name": "engine.analyze_mesh_asset",
                "description": "Run the Smart Asset Analyzer on a registered mesh to inspect bounds, triangle/vertex counts, NaN/OOB/degenerate issues, and recommended LODs.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "mesh_name": { "type": "string" }
                    },
                    "required": ["mesh_name"]
                }
            },
            {
                "name": "engine.blueprint_validate_graph",
                "description": "Validate a Blueprint graph for dangling links, self-loops, and disabled plugin node dependencies.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "blueprint_name": { "type": "string" },
                        "enabled_plugins": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["blueprint_name"]
                }
            },
            {
                "name": "engine.gameplay_simulate_ability",
                "description": "Simulate a GAS Ability + DamagePipeline execution in an isolated sandbox without mutating live scene assets.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "ability_name": { "type": "string" },
                        "cost_amount": { "type": "number" },
                        "actor_resource": { "type": "number" },
                        "base_damage": { "type": "number" },
                        "target_health": { "type": "number" },
                        "target_armor": { "type": "number" }
                    }
                }
            },
            {
                "name": "engine.input_list_devices_and_contexts",
                "description": "Inspect all registered input devices, players, active mapping contexts, and processed event telemetry.",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "engine.input_inject_synthetic",
                "description": "Inject a synthetic input event into the InputRouter for automated UI/gameplay testing and tick evaluation.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "device_id": { "type": "integer" },
                        "key": { "type": "string" },
                        "value": { "type": "number" }
                    },
                    "required": ["key", "value"]
                }
            },
            {
                "name": "engine.input_rebind_action",
                "description": "Rebind an Input Action inside an active Mapping Context with conflict resolution (RejectDuplicate | SwapBindings | ReplaceExisting | AllowDuplicate).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "player_id": { "type": "integer" },
                        "context_id": { "type": "string" },
                        "action_id": { "type": "string" },
                        "new_key": { "type": "string" },
                        "policy": { "type": "string" }
                    },
                    "required": ["context_id", "action_id", "new_key"]
                }
            },
            {
                "name": "engine.create_procedural_building",
                "description": "Generate a multi-floor procedural building (walls, balconies, roof, optional interiors, collision & semantics) from JSON parameters and spawn it directly in the Editor World.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "footprint": { "type": "array", "items": { "type": "array", "items": { "type": "number" } } },
                        "floors": { "type": "integer" },
                        "floor_height": { "type": "number" },
                        "wall_material": { "type": "string" },
                        "roof_type": { "type": "string", "description": "flat | gable | hip | pyramid" },
                        "balconies_enabled": { "type": "boolean" },
                        "generate_interiors": { "type": "boolean" }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "engine.create_procedural_vehicle",
                "description": "Generate an articulated procedural vehicle (chassis, cabin, 4 wheels with pivots, door pivots, headlight/seat sockets) and spawn it directly in the Editor World.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "length_m": { "type": "number" },
                        "width_m": { "type": "number" },
                        "height_m": { "type": "number" },
                        "body_material": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "engine.create_parametric_object",
                "description": "Generate a parametric 3D object (chair | table | streetlamp | bench) from dimensions and spawn it directly in the Editor World.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "kind": { "type": "string", "description": "chair | table | streetlamp | bench" },
                        "width_m": { "type": "number" },
                        "height_m": { "type": "number" },
                        "depth_m": { "type": "number" },
                        "material": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } }
                    },
                    "required": ["name", "kind"]
                }
            },
            {
                "name": "engine.geo_convert_wgs84_to_enu",
                "description": "Convert WGS84 geographic coordinates (lat, lon, alt) to local RedDragonEngine ENU meters and UTM zone relative to a reference origin (defaults to Palermo Teatro Massimo).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "lat": { "type": "number" },
                        "lon": { "type": "number" },
                        "alt": { "type": "number" }
                    },
                    "required": ["lat", "lon"]
                }
            },
            {
                "name": "engine.env_configure_sky_and_weather",
                "description": "Configure World Environment date/time, latitude (astronomical sun elevation), weather preset, snowline altitude, and moving storm fronts.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "latitude_deg": { "type": "number" },
                        "month": { "type": "integer" },
                        "day": { "type": "integer" },
                        "hour": { "type": "number" },
                        "weather": { "type": "string", "description": "clear | overcast | rain | thunderstorm | snow | fog | sandstorm" },
                        "snowline_altitude_m": { "type": "number" }
                    }
                }
            },
            {
                "name": "engine.landscape_spawn_demo",
                "description": "Spawn one of the 9 built-in Landscape, Biome, Vegetation & Water Demo worlds directly into the Editor viewport (no Play required).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "demo": { "type": "string", "description": "terrain_lab | mediterranean | mountain_valley | desert | tropical_island | water_physics | large_world | dynamic_terrain | procedural_ai" }
                    },
                    "required": ["demo"]
                }
            },
            {
                "name": "engine.landscape_create_world",
                "description": "Declaratively build a Landscape + Biome + Water + Packed Vegetation world (with optional dry_run validation) and return structured statistics.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "preset": { "type": "string", "description": "mediterranean | mountain_valley | desert | tropical_island | terrain_lab" },
                        "dry_run": { "type": "boolean" },
                        "spawn_in_editor": { "type": "boolean" }
                    },
                    "required": ["preset"]
                }
            },
            {
                "name": "engine.water_query_and_buoyancy",
                "description": "Query analytical water surface height, normal, underwater state, and hydrostatic buoyancy force at a 3D world position.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "position": { "type": "array", "items": { "type": "number" } },
                        "sea_level_m": { "type": "number" },
                        "time_s": { "type": "number" },
                        "object_volume_m3": { "type": "number" }
                    },
                    "required": ["position"]
                }
            },
            {
                "name": "engine.command_execute",
                "description": "Execute a validated Universal Engine Command (spawn_entity | undo | redo) with optional dry_run preview, compact UndoDelta, and Smart DirtyFlags propagation.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "action": { "type": "string", "description": "spawn_entity | undo | redo" },
                        "name": { "type": "string" },
                        "mesh": { "type": "string" },
                        "material": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } },
                        "dry_run": { "type": "boolean" }
                    },
                    "required": ["action"]
                }
            },
            {
                "name": "engine.geometry_create_primitive",
                "description": "Generate an extended parametric primitive (ellipsoid | dome | arch | helix) via the Unified Geometry Kernel, register it with ContentHash deduplication, and spawn it in the Editor.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "kind": { "type": "string", "description": "ellipsoid | dome | arch | helix" },
                        "radius": { "type": "number" },
                        "material": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } }
                    },
                    "required": ["name", "kind"]
                }
            },
            {
                "name": "engine.interaction_create_door_preset",
                "description": "Create and spawn a configured interactive Door (material, max opening angle, optional lock/key, audio, hand IK animation) via the Universal Command System.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "material": { "type": "string" },
                        "max_angle_deg": { "type": "number" },
                        "required_key": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "engine.vfx_generate_from_prompt",
                "description": "AI-assisted VFX generator: creates a validated multi-emitter NiagaraSystemAsset + 9-stage VfxGraph from a natural-language description (e.g. 'fuoco blu alto 2 metri con scintille e vento', 'aura energetica dorata con scariche elettriche') and optionally spawns it in the scene.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "prompt": { "type": "string" },
                        "spawn": { "type": "boolean" },
                        "position": { "type": "array", "items": { "type": "number" } }
                    },
                    "required": ["prompt"]
                }
            },
            {
                "name": "engine.vfx_optimize_budget",
                "description": "Automatically optimizes a VFX preset or generated system for lower GPU/CPU cost while preserving optical coverage via sqrt area compensation and light consolidation.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "system_name": { "type": "string" },
                        "reduction_01": { "type": "number" }
                    },
                    "required": ["system_name"]
                }
            },
            {
                "name": "engine.vfx_list_presets",
                "description": "List all 115+ production VFX presets across the 8 categories (Fire, Water, Electricity, Smoke, Impacts, Anime Energy, Environmental, Gameplay Feedback).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "category": { "type": "string" }
                    }
                }
            },
            {
                "name": "engine.vfx_spawn",
                "description": "Spawn any VFX preset or composition at a 3D world location.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "system_name": { "type": "string" },
                        "position": { "type": "array", "items": { "type": "number" } },
                        "scale": { "type": "number" },
                        "tag": { "type": "string" }
                    },
                    "required": ["system_name"]
                }
            },
            {
                "name": "engine.vfx_open_lab",
                "description": "Open one of the 5 interactive VFX Laboratory scenes (vfx_laboratory | fire_laboratory | anime_combat_laboratory | physics_vfx_laboratory | vfx_stress_test).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "lab": { "type": "string" }
                    },
                    "required": ["lab"]
                }
            }
        ])
    }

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
            { "uri": "engine://world/profiler", "name": "Live Profiler", "description": "Latest CPU/GPU frame metrics", "mimeType": "application/json" }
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
            }
        ])
    }

}
