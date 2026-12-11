//! AI-Native MCP Tools & Hooks for the UE5 Animation & Skeletal Mesh Suite (`animation_tools.rs`).
//! Enables Antigravity, Claude Code, Codex, LM Studio, Ollama, and CLI agents to:
//! - Discover & create `SkeletalMeshAsset` (`.skmesh.json`)
//! - Create `AnimationBlueprint` (`.abp.json`) bound to a required target Skeletal Mesh
//! - Create `AnimMontage` (`.montage.json`) either empty or from an existing Animation Sequence
//! - Assign/append animations to an existing `AnimMontage`
//! - Create 1D/2D `BlendSpace` (`.blendspace.json`)
//! - Fire WordPress-style Engine Hooks (`animation.*`) on every creation/mutation.

use crate::McpServer;
use engine_core::project::ProjectManifest;
use serde_json::{json, Value};
use std::path::PathBuf;

fn resolve_content_dir(args: &Value) -> PathBuf {
    let proj_name = args
        .get("project")
        .and_then(|v| v.as_str())
        .filter(|s| !s.trim().is_empty());
    let projects = ProjectManifest::list_existing_projects();
    let proj = if let Some(pn) = proj_name {
        projects.into_iter().find(|p| p.name == pn)
    } else {
        projects.into_iter().next()
    };
    let dir = proj.map(|p| p.content_dir()).unwrap_or_else(|| {
        PathBuf::from("projects")
            .join("EngineProject")
            .join("Content")
    });
    let _ = std::fs::create_dir_all(&dir);
    dir
}

impl McpServer {
    pub(crate) fn try_call_animation_tool(
        &self,
        agent_id: &str,
        name: &str,
        args: &Value,
    ) -> Option<anyhow::Result<Value>> {
        match name {
            "engine.list_skeletal_meshes" => Some(self.tool_list_skeletal_meshes(args)),
            "engine.create_skeletal_mesh" => Some(self.tool_create_skeletal_mesh(agent_id, args)),
            "engine.create_anim_blueprint" => Some(self.tool_create_anim_blueprint(agent_id, args)),
            "engine.create_anim_montage" => Some(self.tool_create_anim_montage(agent_id, args)),
            "engine.assign_montage_animation" => {
                Some(self.tool_assign_montage_animation(agent_id, args))
            }
            "engine.create_blend_space" => Some(self.tool_create_blend_space(agent_id, args)),
            "engine.list_animation_assets" => Some(self.tool_list_animation_assets(args)),
            "engine.prerendered_list_zones" => Some(self.tool_prerendered_list_zones(args)),
            "engine.prerendered_create_zone" => {
                Some(self.tool_prerendered_create_zone(agent_id, args))
            }
            "engine.game_instance_get" => Some(self.tool_game_instance_get(args)),
            "engine.game_instance_set" => Some(self.tool_game_instance_set(agent_id, args)),
            "engine.open_level" => Some(self.tool_open_level(agent_id, args)),
            "engine.level_streaming_list" => Some(self.tool_level_streaming_list()),
            "engine.level_streaming_command" => {
                Some(self.tool_level_streaming_command(agent_id, args))
            }
            _ => None,
        }
    }

    fn tool_list_skeletal_meshes(&self, args: &Value) -> anyhow::Result<Value> {
        let content_dir = resolve_content_dir(args);
        let mut meshes = vec![
            json!({ "name": "SK_Mannequin_UE5", "source": "built-in", "bones": 23, "animations": ["AS_MM_Idle", "AS_MM_Walk_Fwd", "AS_MM_Run_Fwd", "AS_Pistol_Fire", "AS_Pistol_Reload", "AS_LegBite_Right"] }),
            json!({ "name": "SK_Survivor_Victorian", "source": "built-in", "bones": 23, "animations": ["AS_Surv_Idle_Tense", "AS_Surv_Walk_Flashlight", "AS_Surv_Run_Panic", "AS_Surv_Injured_Limp", "AS_Surv_ReloadRevolver"] }),
            json!({ "name": "SK_Stalker_Monster", "source": "built-in", "bones": 23, "animations": ["AS_Stalker_Idle_Twitch", "AS_Stalker_Shamble", "AS_Stalker_SprintHunt", "AS_Stalker_ClawSwipe", "AS_Stalker_LegBite"] }),
            json!({ "name": "SK_Guard_Tactical", "source": "built-in", "bones": 23, "animations": ["AS_Rifle_Idle", "AS_Rifle_Walk", "AS_Rifle_Sprint", "AS_Rifle_FireBurst", "AS_Rifle_Reload"] }),
        ];
        let mut stack = vec![content_dir];
        while let Some(d) = stack.pop() {
            if let Ok(entries) = std::fs::read_dir(&d) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        stack.push(p);
                        continue;
                    }
                    let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if fname.ends_with(".skmesh.json")
                        || fname.to_lowercase().ends_with(".glb")
                        || fname.to_lowercase().ends_with(".fbx")
                    {
                        meshes.push(json!({
                            "name": fname.trim_end_matches(".skmesh.json"),
                            "source": p.to_string_lossy(),
                        }));
                    }
                }
            }
        }
        Ok(json!({ "count": meshes.len(), "skeletal_meshes": meshes }))
    }

    fn tool_create_skeletal_mesh(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let name = args
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("SK_NewCharacter");
        let folder = args
            .get("folder")
            .and_then(|v| v.as_str())
            .unwrap_or("Characters");
        let template = args
            .get("template")
            .and_then(|v| v.as_str())
            .unwrap_or("ue5_mannequin");
        let dir = resolve_content_dir(args).join(folder);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.skmesh.json", name));
        let accent = match template {
            "victorian_survivor" => [192, 168, 140],
            "horror_stalker" => [198, 92, 92],
            "tactical_guard" => [120, 178, 224],
            _ => [215, 222, 232],
        };
        let payload = json!({
            "name": name,
            "skeleton_name": format!("{}_Skeleton", name),
            "source_mesh_path": args.get("source_mesh_path").and_then(|v| v.as_str()),
            "lod_count": 4,
            "triangles": 41052,
            "vertices": 23309,
            "accent_rgb": accent,
            "bones": [
                { "name": "root", "parent": null, "rest_pos": [0.0, 0.0, 0.0] },
                { "name": "pelvis", "parent": 0, "rest_pos": [0.0, 0.94, 0.0] },
                { "name": "spine_01", "parent": 1, "rest_pos": [0.0, 1.08, 0.0] },
                { "name": "spine_02", "parent": 2, "rest_pos": [0.0, 1.24, 0.0] },
                { "name": "head", "parent": 3, "rest_pos": [0.0, 1.66, 0.02] }
            ],
            "sockets": [
                { "name": "hand_r_weapon", "bone_name": "spine_02", "offset": [0.25, 0.0, 0.12], "rotation_deg": [0.0, 0.0, 0.0] }
            ],
            "animations": [
                { "name": format!("AS_{}_Idle", name), "duration_s": 2.0, "fps": 30.0, "looping": true, "category": "Locomotion" },
                { "name": format!("AS_{}_Walk", name), "duration_s": 1.0, "fps": 30.0, "looping": true, "category": "Locomotion" },
                { "name": format!("AS_{}_Run", name), "duration_s": 0.72, "fps": 30.0, "looping": true, "category": "Locomotion" }
            ]
        });
        std::fs::write(&path, serde_json::to_string_pretty(&payload)?)?;
        let hook_payload =
            json!({ "name": name, "template": template, "path": path.to_string_lossy() });
        self.ctx
            .hooks
            .do_action("animation.skeletal_mesh_created", agent_id, &hook_payload);
        self.coordinator.record_activity(
            agent_id,
            "engine.create_skeletal_mesh",
            format!("Created Skeletal Mesh '{}'", name),
            &self.ctx,
        );
        Ok(
            json!({ "ok": true, "name": name, "path": path.to_string_lossy(), "hook_fired": "animation.skeletal_mesh_created" }),
        )
    }

    fn tool_create_anim_blueprint(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let name = args
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("ABP_Character");
        let target_sk = args
            .get("target_skeletal_mesh")
            .and_then(|v| v.as_str())
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "'target_skeletal_mesh' is required when creating an Animation Blueprint"
                )
            })?;
        let parent_class = args
            .get("parent_class")
            .and_then(|v| v.as_str())
            .unwrap_or("AnimInstance");
        let folder = args
            .get("folder")
            .and_then(|v| v.as_str())
            .unwrap_or("Animations");
        let dir = resolve_content_dir(args).join(folder);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.abp.json", name));
        let payload = json!({
            "name": name,
            "target_skeletal_mesh": target_sk,
            "parent_class": parent_class,
            "active_layer": "ALI_Unarmed",
            "upper_body_root_bone": "spine_01",
            "orientation_warping": true,
            "stride_warping": true,
            "slope_warping": true,
            "breathing": 0.25,
            "lean_scale": 1.0,
            "aim_offset_alpha": 0.0
        });
        std::fs::write(&path, serde_json::to_string_pretty(&payload)?)?;
        let hook_payload = json!({ "name": name, "target_skeletal_mesh": target_sk, "parent_class": parent_class, "path": path.to_string_lossy() });
        self.ctx
            .hooks
            .do_action("animation.blueprint_created", agent_id, &hook_payload);
        self.coordinator.record_activity(
            agent_id,
            "engine.create_anim_blueprint",
            format!("Created ABP '{}' for '{}'", name, target_sk),
            &self.ctx,
        );
        Ok(
            json!({ "ok": true, "name": name, "target_skeletal_mesh": target_sk, "path": path.to_string_lossy(), "hook_fired": "animation.blueprint_created" }),
        )
    }

    fn tool_create_anim_montage(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let name = args
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("AM_Montage");
        let target_sk = args
            .get("target_skeletal_mesh")
            .and_then(|v| v.as_str())
            .unwrap_or("SK_Mannequin_UE5");
        let slot_name = args
            .get("slot_name")
            .and_then(|v| v.as_str())
            .unwrap_or("DefaultSlot");
        let source_anim = args
            .get("source_animation")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty());
        let duration_s = args
            .get("duration_s")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0) as f32;
        let folder = args
            .get("folder")
            .and_then(|v| v.as_str())
            .unwrap_or("Animations");
        let dir = resolve_content_dir(args).join(folder);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.montage.json", name));

        let sections = if let Some(clip) = source_anim {
            json!([{
                "name": "Default",
                "clip_name": clip,
                "start_s": 0.0,
                "duration_s": duration_s.max(0.2),
                "next_section": "None"
            }])
        } else {
            json!([])
        };
        let payload = json!({
            "name": name,
            "target_skeletal_mesh": target_sk,
            "slot_name": slot_name,
            "duration_s": duration_s.max(0.5),
            "blend_in_s": args.get("blend_in_s").and_then(|v| v.as_f64()).unwrap_or(0.08),
            "blend_in_option": "Hermite Cubic InOut",
            "blend_out_s": args.get("blend_out_s").and_then(|v| v.as_f64()).unwrap_or(0.12),
            "blend_out_trigger_time": -1.0,
            "enable_auto_blend_out": true,
            "play_rate": 1.0,
            "looping": false,
            "sections": sections,
            "notifies": []
        });
        std::fs::write(&path, serde_json::to_string_pretty(&payload)?)?;
        let hook_payload = json!({ "name": name, "target_skeletal_mesh": target_sk, "empty": source_anim.is_none(), "source_animation": source_anim });
        self.ctx
            .hooks
            .do_action("animation.montage_created", agent_id, &hook_payload);
        self.coordinator.record_activity(
            agent_id,
            "engine.create_anim_montage",
            format!("Created Anim Montage '{}'", name),
            &self.ctx,
        );
        Ok(
            json!({ "ok": true, "name": name, "empty": source_anim.is_none(), "path": path.to_string_lossy(), "hook_fired": "animation.montage_created" }),
        )
    }

    fn tool_assign_montage_animation(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let montage_name = args
            .get("montage_name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("'montage_name' is required"))?;
        let clip_name = args
            .get("clip_name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("'clip_name' is required"))?;
        let duration_s = args
            .get("duration_s")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0) as f32;
        let folder = args
            .get("folder")
            .and_then(|v| v.as_str())
            .unwrap_or("Animations");
        let path = resolve_content_dir(args)
            .join(folder)
            .join(format!("{}.montage.json", montage_name));
        let txt = std::fs::read_to_string(&path)?;
        let mut doc: Value = serde_json::from_str(&txt)?;
        let secs = doc
            .get_mut("sections")
            .and_then(|v| v.as_array_mut())
            .ok_or_else(|| anyhow::anyhow!("Invalid montage JSON"))?;
        let start_s = secs
            .iter()
            .map(|s| {
                s.get("start_s").and_then(|v| v.as_f64()).unwrap_or(0.0)
                    + s.get("duration_s").and_then(|v| v.as_f64()).unwrap_or(0.0)
            })
            .fold(0.0_f64, f64::max);
        let sec_name = if secs.is_empty() {
            "Default".to_string()
        } else {
            format!("Section_{}", secs.len() + 1)
        };
        secs.push(json!({
            "name": sec_name,
            "clip_name": clip_name,
            "start_s": start_s,
            "duration_s": duration_s.max(0.2),
            "next_section": "None"
        }));
        doc["duration_s"] = json!((start_s + duration_s as f64).max(0.5));
        std::fs::write(&path, serde_json::to_string_pretty(&doc)?)?;
        self.ctx.hooks.do_action(
            "animation.montage_updated",
            agent_id,
            &json!({ "montage": montage_name, "clip": clip_name }),
        );
        self.coordinator.record_activity(
            agent_id,
            "engine.assign_montage_animation",
            format!("Assigned '{}' to '{}'", clip_name, montage_name),
            &self.ctx,
        );
        Ok(
            json!({ "ok": true, "montage": montage_name, "assigned_clip": clip_name, "path": path.to_string_lossy() }),
        )
    }

    fn tool_create_blend_space(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let name = args
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("BS_Locomotion");
        let target_sk = args
            .get("target_skeletal_mesh")
            .and_then(|v| v.as_str())
            .unwrap_or("SK_Mannequin_UE5");
        let folder = args
            .get("folder")
            .and_then(|v| v.as_str())
            .unwrap_or("Animations");
        let dir = resolve_content_dir(args).join(folder);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.blendspace.json", name));
        let payload = json!({
            "name": name,
            "target_skeletal_mesh": target_sk,
            "is_2d": args.get("is_2d").and_then(|v| v.as_bool()).unwrap_or(true),
            "axis_x_name": "Direction (deg)", "axis_x_min": -180.0, "axis_x_max": 180.0,
            "axis_y_name": "Speed (cm/s)", "axis_y_min": 0.0, "axis_y_max": 600.0,
            "samples": [
                { "clip_name": "AS_MM_Idle", "x": 0.0, "y": 0.0, "play_rate": 1.0 },
                { "clip_name": "AS_MM_Walk_Fwd", "x": 0.0, "y": 180.0, "play_rate": 1.0 },
                { "clip_name": "AS_MM_Run_Fwd", "x": 0.0, "y": 520.0, "play_rate": 1.0 }
            ]
        });
        std::fs::write(&path, serde_json::to_string_pretty(&payload)?)?;
        self.ctx.hooks.do_action(
            "animation.blend_space_created",
            agent_id,
            &json!({ "name": name, "target_skeletal_mesh": target_sk }),
        );
        self.coordinator.record_activity(
            agent_id,
            "engine.create_blend_space",
            format!("Created Blend Space '{}'", name),
            &self.ctx,
        );
        Ok(
            json!({ "ok": true, "name": name, "target_skeletal_mesh": target_sk, "path": path.to_string_lossy() }),
        )
    }

    fn tool_list_animation_assets(&self, args: &Value) -> anyhow::Result<Value> {
        let content_dir = resolve_content_dir(args);
        let mut skms = Vec::new();
        let mut abps = Vec::new();
        let mut montages = Vec::new();
        let mut blend_spaces = Vec::new();
        let mut stack = vec![content_dir];
        while let Some(d) = stack.pop() {
            if let Ok(entries) = std::fs::read_dir(&d) {
                for e in entries.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        stack.push(p);
                        continue;
                    }
                    let fname = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
                    if fname.ends_with(".skmesh.json") {
                        skms.push(p.to_string_lossy().to_string());
                    } else if fname.ends_with(".abp.json") {
                        abps.push(p.to_string_lossy().to_string());
                    } else if fname.ends_with(".montage.json") {
                        montages.push(p.to_string_lossy().to_string());
                    } else if fname.ends_with(".blendspace.json") {
                        blend_spaces.push(p.to_string_lossy().to_string());
                    }
                }
            }
        }
        Ok(json!({
            "skeletal_meshes": skms,
            "anim_blueprints": abps,
            "anim_montages": montages,
            "blend_spaces": blend_spaces
        }))
    }

    fn tool_prerendered_list_zones(&self, args: &Value) -> anyhow::Result<Value> {
        let dir = resolve_content_dir(args)
            .parent()
            .map(|p| p.join("Saved"))
            .unwrap_or_else(|| PathBuf::from("Saved"));
        let path = dir.join("prerendered_zones.json");
        if let Ok(txt) = std::fs::read_to_string(&path) {
            if let Ok(doc) = serde_json::from_str::<Value>(&txt) {
                return Ok(json!({ "source": path.to_string_lossy(), "config": doc }));
            }
        }
        Ok(
            json!({ "source": "default_preset", "zones_count": 3, "note": "No saved prerendered_zones.json yet; Victorian Library 3-camera preset active." }),
        )
    }

    fn tool_prerendered_create_zone(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let id = args
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("cam_ai_01");
        let title = args
            .get("display_title")
            .and_then(|v| v.as_str())
            .unwrap_or("AI Fixed Camera Zone");
        let plate = args
            .get("background_plate_path")
            .and_then(|v| v.as_str())
            .unwrap_or("assets/prerendered/victorian_library/cam01_entry.png");
        let fov = args
            .get("fov_degrees")
            .and_then(|v| v.as_f64())
            .unwrap_or(44.0);
        let dir = resolve_content_dir(args)
            .parent()
            .map(|p| p.join("Saved"))
            .unwrap_or_else(|| PathBuf::from("Saved"));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("prerendered_zones.json");
        let mut doc: Value = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_else(|| json!({ "enabled": true, "hysteresis_margin_m": 0.25, "preload_adjacent_plates": true, "zones": [] }));
        let zone = json!({
            "id": id,
            "room_name": args.get("room_name").and_then(|v| v.as_str()).unwrap_or("Room"),
            "display_title": title,
            "priority": args.get("priority").and_then(|v| v.as_i64()).unwrap_or(10),
            "trigger_min": args.get("trigger_min").cloned().unwrap_or_else(|| json!([-5.0, -1.0, -5.0])),
            "trigger_max": args.get("trigger_max").cloned().unwrap_or_else(|| json!([5.0, 5.0, 5.0])),
            "camera_pos": args.get("camera_pos").cloned().unwrap_or_else(|| json!([4.0, 3.0, 5.5])),
            "camera_target": args.get("camera_target").cloned().unwrap_or_else(|| json!([0.0, 1.15, 0.0])),
            "fov_degrees": fov,
            "background_plate_path": plate,
            "depth_mask_path": args.get("depth_mask_path").and_then(|v| v.as_str()),
            "shadow_catcher_opacity": args.get("shadow_catcher_opacity").and_then(|v| v.as_f64()).unwrap_or(0.80),
            "ambient_tint": [1.0, 0.94, 0.86],
            "transition": "InstantCut",
            "pan_mode": "StaticFixed",
            "foreground_layers": [],
            "dynamic_lights": []
        });
        if let Some(arr) = doc.get_mut("zones").and_then(|v| v.as_array_mut()) {
            arr.push(zone.clone());
        }
        std::fs::write(&path, serde_json::to_string_pretty(&doc)?)?;
        self.ctx
            .hooks
            .do_action("prerendered.zone_created", agent_id, &zone);
        self.coordinator.record_activity(
            agent_id,
            "engine.prerendered_create_zone",
            format!("Created PreRendered Zone '{}'", id),
            &self.ctx,
        );
        Ok(
            json!({ "ok": true, "zone_id": id, "path": path.to_string_lossy(), "hook_fired": "prerendered.zone_created" }),
        )
    }

    fn tool_game_instance_get(&self, args: &Value) -> anyhow::Result<Value> {
        let gi = self.ctx.game_instance.read();
        if let Some(key) = args.get("key").and_then(|v| v.as_str()) {
            Ok(
                json!({ "key": key, "value": gi.get_var(key), "class_name": gi.class_name, "travel_count": gi.travel_count }),
            )
        } else {
            Ok(serde_json::to_value(&*gi)?)
        }
    }

    fn tool_game_instance_set(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let key = args
            .get("key")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("'key' is required"))?;
        let val = args.get("value").cloned().unwrap_or(json!(null));
        self.ctx.game_instance.write().set_var(key, val.clone());
        self.ctx.hooks.do_action(
            "game_instance.var_changed",
            agent_id,
            &json!({ "key": key, "value": val }),
        );
        self.coordinator.record_activity(
            agent_id,
            "engine.game_instance_set",
            format!("Set GI '{}' = {}", key, val),
            &self.ctx,
        );
        Ok(json!({ "ok": true, "key": key, "value": val }))
    }

    fn tool_open_level(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let level = args
            .get("level")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("'level' is required"))?;
        let tag = args
            .get("player_start_tag")
            .and_then(|v| v.as_str())
            .unwrap_or("Default");
        let fade_s = args.get("fade_s").and_then(|v| v.as_f64()).unwrap_or(0.45) as f32;
        self.ctx
            .level_streaming
            .write()
            .request_open_level(level, tag, fade_s);
        self.coordinator.record_activity(
            agent_id,
            "engine.open_level",
            format!("Queued OpenLevel -> '{}'", level),
            &self.ctx,
        );
        Ok(json!({ "ok": true, "queued_level": level, "player_start_tag": tag, "fade_s": fade_s }))
    }

    fn tool_level_streaming_list(&self) -> anyhow::Result<Value> {
        let ls = self.ctx.level_streaming.read();
        Ok(serde_json::to_value(&*ls)?)
    }

    fn tool_level_streaming_command(&self, agent_id: &str, args: &Value) -> anyhow::Result<Value> {
        let sub = args
            .get("sub_level")
            .and_then(|v| v.as_str())
            .ok_or_else(|| anyhow::anyhow!("'sub_level' is required"))?;
        let action = args
            .get("action")
            .and_then(|v| v.as_str())
            .unwrap_or("load");
        let mut ls = self.ctx.level_streaming.write();
        match action {
            "unload" => ls.request_unload_stream(sub),
            _ => ls.request_load_stream(
                sub,
                args.get("make_visible")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
            ),
        }
        self.coordinator.record_activity(
            agent_id,
            "engine.level_streaming_command",
            format!("Stream {} '{}'", action, sub),
            &self.ctx,
        );
        Ok(json!({ "ok": true, "sub_level": sub, "action": action }))
    }
}

/// JSON Schema descriptors appended to the MCP tool manifest.
pub fn animation_tool_schemas() -> Vec<Value> {
    vec![
        json!({
            "name": "engine.list_skeletal_meshes",
            "description": "List all built-in and project Skeletal Meshes (.skmesh.json, .glb, .fbx) with their available animations.",
            "inputSchema": { "type": "object", "properties": { "project": { "type": "string" } } }
        }),
        json!({
            "name": "engine.create_skeletal_mesh",
            "description": "Create a new Skeletal Mesh asset (.skmesh.json) from a rig template (ue5_mannequin, victorian_survivor, horror_stalker, tactical_guard).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "folder": { "type": "string" },
                    "template": { "type": "string" },
                    "source_mesh_path": { "type": "string" },
                    "project": { "type": "string" }
                },
                "required": ["name"]
            }
        }),
        json!({
            "name": "engine.create_anim_blueprint",
            "description": "Create a UE5 Animation Blueprint (.abp.json) bound to a required target_skeletal_mesh and parent_class.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "target_skeletal_mesh": { "type": "string" },
                    "parent_class": { "type": "string" },
                    "folder": { "type": "string" },
                    "project": { "type": "string" }
                },
                "required": ["name", "target_skeletal_mesh"]
            }
        }),
        json!({
            "name": "engine.create_anim_montage",
            "description": "Create an Anim Montage (.montage.json), either empty (omit source_animation) or initialized from an existing animation sequence.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "target_skeletal_mesh": { "type": "string" },
                    "source_animation": { "type": "string" },
                    "slot_name": { "type": "string" },
                    "duration_s": { "type": "number" },
                    "blend_in_s": { "type": "number" },
                    "blend_out_s": { "type": "number" },
                    "folder": { "type": "string" },
                    "project": { "type": "string" }
                },
                "required": ["name"]
            }
        }),
        json!({
            "name": "engine.assign_montage_animation",
            "description": "Assign or append an Animation Sequence clip to an existing Anim Montage (.montage.json).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "montage_name": { "type": "string" },
                    "clip_name": { "type": "string" },
                    "duration_s": { "type": "number" },
                    "folder": { "type": "string" },
                    "project": { "type": "string" }
                },
                "required": ["montage_name", "clip_name"]
            }
        }),
        json!({
            "name": "engine.create_blend_space",
            "description": "Create a 1D or 2D Blend Space (.blendspace.json) bound to a target_skeletal_mesh.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "target_skeletal_mesh": { "type": "string" },
                    "is_2d": { "type": "boolean" },
                    "folder": { "type": "string" },
                    "project": { "type": "string" }
                },
                "required": ["name"]
            }
        }),
        json!({
            "name": "engine.list_animation_assets",
            "description": "List all Skeletal Meshes, Animation Blueprints, Anim Montages, and Blend Spaces in the active project.",
            "inputSchema": { "type": "object", "properties": { "project": { "type": "string" } } }
        }),
        json!({
            "name": "engine.prerendered_list_zones",
            "description": "List all configured Pre-Rendered Background fixed camera zones and settings for the active project.",
            "inputSchema": { "type": "object", "properties": { "project": { "type": "string" } } }
        }),
        json!({
            "name": "engine.prerendered_create_zone",
            "description": "Create a new Pre-Rendered Background fixed camera zone (trigger AABB, camera pose, 2D plate, depth mask, shadow opacity) and fire prerendered.zone_created hook.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "display_title": { "type": "string" },
                    "room_name": { "type": "string" },
                    "priority": { "type": "integer" },
                    "trigger_min": { "type": "array", "items": { "type": "number" } },
                    "trigger_max": { "type": "array", "items": { "type": "number" } },
                    "camera_pos": { "type": "array", "items": { "type": "number" } },
                    "camera_target": { "type": "array", "items": { "type": "number" } },
                    "fov_degrees": { "type": "number" },
                    "background_plate_path": { "type": "string" },
                    "depth_mask_path": { "type": "string" },
                    "shadow_catcher_opacity": { "type": "number" },
                    "project": { "type": "string" }
                },
                "required": ["id"]
            }
        }),
        json!({
            "name": "engine.game_instance_get",
            "description": "Read a persistent global variable (or the entire Global GameInstance singleton state) across all scenes.",
            "inputSchema": { "type": "object", "properties": { "key": { "type": "string" } } }
        }),
        json!({
            "name": "engine.game_instance_set",
            "description": "Write a persistent global variable into the Global GameInstance singleton (survives all OpenLevel transitions).",
            "inputSchema": {
                "type": "object",
                "properties": { "key": { "type": "string" }, "value": {} },
                "required": ["key", "value"]
            }
        }),
        json!({
            "name": "engine.open_level",
            "description": "Queue a UE5 OpenLevel map travel to another .scene.json while preserving the Global GameInstance.",
            "inputSchema": {
                "type": "object",
                "properties": { "level": { "type": "string" }, "player_start_tag": { "type": "string" }, "fade_s": { "type": "number" } },
                "required": ["level"]
            }
        }),
        json!({
            "name": "engine.level_streaming_list",
            "description": "List all configured Streaming Sub-Levels (World Partition) and their current states.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "engine.level_streaming_command",
            "description": "Load or unload a Streaming Sub-Level dynamically at runtime.",
            "inputSchema": {
                "type": "object",
                "properties": { "sub_level": { "type": "string" }, "action": { "type": "string" }, "make_visible": { "type": "boolean" } },
                "required": ["sub_level"]
            }
        }),
    ]
}
