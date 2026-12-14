//! Character Rig Loader, GPU Texture Uploader & BP_ThirdPersonCharacter Lifecycle.

use crate::EditorApp;
use engine_animation::{create_demo_mannequin_rig, AnimStateMachine, AnimationClip, Skeleton};
use engine_core::world::{Entity, EntityId, Transform};
use engine_core::EngineContext;
use engine_render::vulkan_renderer::VulkanRenderer;
use engine_scripting::{BlueprintGraph, BlueprintNodeKind};
use glam::{Quat, Vec3};
use serde_json::json;

pub(crate) type LoadedCharacterRig = (
    Vec<(String, engine_core::mesh::MeshData, String)>,
    f32,
    Skeleton,
    std::collections::HashMap<String, AnimationClip>,
    AnimStateMachine,
);

impl EditorApp {
    /// Applies anime-oriented PBR surface tuning to character materials so Mixamo/glTF exports
    /// never suffer from glossy plastic sheen on skin, hair, or clothing.
    pub(crate) fn tune_character_anime_material(mat: &mut engine_core::material::Material) {
        let lower = mat.name.to_lowercase();
        if lower.contains("eye") && !lower.contains("eyelash") {
            mat.metallic = 0.0;
            mat.roughness = 0.14;
        } else if lower.contains("body") || lower.contains("skin") || lower.contains("face") {
            mat.shading_model = engine_core::material::MaterialShadingModel::Subsurface;
            mat.metallic = 0.0;
            mat.roughness = 0.72;
        } else if lower.contains("hair") {
            mat.metallic = 0.02;
            mat.roughness = 0.56;
        } else if lower.contains("top")
            || lower.contains("bottom")
            || lower.contains("cloth")
            || lower.contains("shirt")
            || lower.contains("pants")
            || lower.contains("jacket")
        {
            mat.metallic = 0.0;
            mat.roughness = 0.84;
        } else if lower.contains("shoe") || lower.contains("boot") {
            mat.metallic = 0.04;
            mat.roughness = 0.68;
        }
    }

    /// Loads the project's data-driven protagonist model from `Content/Data/protagonist.json`
    /// (`character_model`, `character_scale`, `character_material`), falling back to Remy (`Remy.glb`)
    /// or the procedural mannequin rig.
    pub(crate) fn load_remy_or_fallback_rig_for_project(
        ctx: &EngineContext,
        project_root: Option<&std::path::Path>,
    ) -> LoadedCharacterRig {
        let mut smoothing = 0;
        let mut separate_hands = false;
        let mut custom_glb: Option<std::path::PathBuf> = None;
        let mut custom_scale: Option<f32> = None;
        let mut custom_mat: Option<String> = None;
        let mut custom_shading: Option<String> = None;
        if let Some(root) = project_root {
            if let Ok(raw) = std::fs::read_to_string(root.join("Content/Data/protagonist.json")) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                    if let Some(rel) = val.get("character_model").and_then(|v| v.as_str()) {
                        let cand = root.join(rel);
                        if cand.exists() {
                            custom_glb = Some(cand);
                            separate_hands = val.get("separate_hands_from_legs")
                                .and_then(|v| v.as_bool()).unwrap_or(false);
                            smoothing = val.get("skin_smoothing_passes")
                                .and_then(|v| v.as_u64())
                                .and_then(|n| u8::try_from(n).ok())
                                .unwrap_or_default();
                        }
                    }
                    custom_scale = val
                        .get("character_scale")
                        .and_then(|v| v.as_f64())
                        .map(|v| v as f32);
                    custom_mat = val
                        .get("character_material")
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    custom_shading = val
                        .get("character_shading_model")
                        .and_then(|v| v.as_str())
                        .map(String::from);
                }
            }
        }
        let override_glb = std::env::var("RDE_PROTAGONIST_MODEL_OVERRIDE")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(|p| {
                let pb = std::path::PathBuf::from(&p);
                if pb.is_absolute() {
                    pb
                } else if let Some(root) = project_root {
                    root.join(pb)
                } else {
                    pb
                }
            })
            .filter(|p| p.exists());
        let remy_path = override_glb
            .or(custom_glb)
            .unwrap_or_else(|| Self::resolve_remy_dir().join("Remy.glb"));
        if remy_path.exists() {
            if let Ok(bundle) = engine_assets::import_gltf(&remy_path) {
                if !bundle.meshes.is_empty() && !bundle.skeletons.is_empty() {
                    {
                        let mut mats = ctx.materials.write();
                        for m in &bundle.materials {
                            // Preserve untouched Original glTF PBR copy for `WS26` Original Material Mode!
                            let mut orig_copy = m.clone();
                            orig_copy.name = format!("gltf_orig_{}", m.name);
                            orig_copy.shading_model =
                                engine_core::material::MaterialShadingModel::DefaultLit;
                            mats.insert(orig_copy);

                            if mats.get(&m.name).is_none() || custom_mat.is_none() {
                                let mut tuned = m.clone();
                                if let Some(ref sm_str) = custom_shading {
                                    tuned.shading_model = match sm_str.as_str() {
                                        "pbr" | "DefaultLit" | "StandardPbr" => {
                                            engine_core::material::MaterialShadingModel::DefaultLit
                                        }
                                        "anime" | "StylizedAnime" => {
                                            engine_core::material::MaterialShadingModel::StylizedAnime
                                        }
                                        "Subsurface" => {
                                            engine_core::material::MaterialShadingModel::Subsurface
                                        }
                                        _ => tuned.shading_model,
                                    };
                                } else {
                                    Self::tune_character_anime_material(&mut tuned);
                                }
                                mats.insert(tuned);
                            }
                        }
                    }
                    let mut min_y = f32::INFINITY;
                    let mut max_y = f32::NEG_INFINITY;
                    let mut parts = Vec::new();
                    for mut mesh in bundle.meshes {
                        engine_animation::skinning::repair_humanoid_torso_shoulder_weights(
                            &mut mesh,
                            &bundle.skeletons[0],
                        );
                        if separate_hands {
                            engine_animation::player_skin::separate_hands_from_legs(
                                &mut mesh, &bundle.skeletons[0],
                            );
                        }
                        engine_animation::player_skin::relax_long_garment_cross_leg_weights(
                            &mut mesh,
                            &bundle.skeletons[0],
                        );
                        engine_animation::player_skin::smooth_weights_preserving_fingers(
                            &mut mesh,
                            &bundle.skeletons[0],
                            smoothing.min(2),
                        );
                        let aabb = mesh.aabb();
                        min_y = min_y.min(aabb.min.y);
                        max_y = max_y.max(aabb.max.y);
                        let key = format!("Remy_{}", mesh.name);
                        let mat_name = custom_mat
                            .clone()
                            .unwrap_or_else(|| mesh.material_name.clone());
                        ctx.insert_mutable_mesh(key.clone(), mesh.clone());
                        parts.push((key, mesh, mat_name));
                    }
                    let raw_h = (max_y - min_y).max(0.01);
                    let scale = custom_scale.unwrap_or_else(|| 1.80 / raw_h);

                    let skel = bundle.skeletons[0].clone();
                    let mut clips = std::collections::HashMap::new();
                    for mut clip in bundle.animations {
                        if clip.name.to_lowercase().contains("walk") {
                            clip.notifies.push(engine_animation::AnimNotify {
                                time: clip.duration * 0.25,
                                hook_name: "anim.footstep".into(),
                                payload: json!({"foot": "L"}),
                            });
                            clip.notifies.push(engine_animation::AnimNotify {
                                time: clip.duration * 0.75,
                                hook_name: "anim.footstep".into(),
                                payload: json!({"foot": "R"}),
                            });
                        }
                        clips.insert(clip.name.clone(), clip);
                    }

                    // Load companion Mixamo animation-only GLB clips (Idle fallback, FastRun, PistolIdle, Shooting)
                    let remy_dir = Self::resolve_remy_dir();
                    if !clips.keys().any(|k| k.to_lowercase().contains("idle")) {
                        for idle_src in ["Idle.glb", "Remy.glb"] {
                            let ipath = remy_dir.join(idle_src);
                            if ipath.exists() {
                                if let Ok(extra) =
                                    engine_assets::import_gltf_animations_for_skeleton(&ipath, &skel)
                                {
                                    if let Some(mut clip) = extra
                                        .into_iter()
                                        .find(|c| c.name.to_lowercase().contains("idle"))
                                    {
                                        clip.name = "Idle".into();
                                        clip.looping = true;
                                        clips.insert("Idle".into(), clip);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    for (fname, canonical, looping) in [
                        ("FastRun.glb", "FastRun", true),
                        ("PistolIdle.glb", "PistolIdle", true),
                        ("Shooting.glb", "Shooting", false),
                    ] {
                        if clips.contains_key(canonical) {
                            continue;
                        }
                        let cpath = remy_dir.join(fname);
                        if cpath.exists() {
                            if let Ok(extra) =
                                engine_assets::import_gltf_animations_for_skeleton(&cpath, &skel)
                            {
                                if let Some(mut clip) = extra.into_iter().next() {
                                    clip.name = canonical.into();
                                    clip.looping = looping;
                                    if canonical == "FastRun" {
                                        clip.notifies.push(engine_animation::AnimNotify {
                                            time: clip.duration * 0.22,
                                            hook_name: "anim.footstep".into(),
                                            payload: json!({"foot": "L", "sprint": true}),
                                        });
                                        clip.notifies.push(engine_animation::AnimNotify {
                                            time: clip.duration * 0.72,
                                            hook_name: "anim.footstep".into(),
                                            payload: json!({"foot": "R", "sprint": true}),
                                        });
                                    }
                                    clips.insert(canonical.into(), clip);
                                }
                            }
                        }
                    }
                    // Load project-declared player_clips.json FBX animations (EngineMixamo, Mixamo, MixamoM56, Salvo)
                    // with a per-file cache so shared FBX sources are parsed and retargeted only once.
                    if let Some(root) = project_root {
                        let content = root.join("Content");
                        if let Ok(entries) = engine_assets::player_clips::declared(&content) {
                            let mut fbx_cache: std::collections::HashMap<
                                std::path::PathBuf,
                                engine_animation::AnimationClip,
                            > = std::collections::HashMap::new();
                            let mut loaded_count = 0usize;
                            for (tag, rel) in entries {
                                let Ok(path) =
                                    engine_assets::player_clips::resolve_clip_source(&content, &rel)
                                else {
                                    continue;
                                };
                                let maybe_clip = if let Some(cached) = fbx_cache.get(&path) {
                                    Some(cached.clone())
                                } else {
                                    match engine_assets::fbx_binary_anim::import_binary_fbx_animation(
                                        &path,
                                        Some(&tag),
                                        Some(&skel),
                                    ) {
                                        Ok((_, clip, report))
                                            if report.retargeted_tracks > 0
                                                && clip.duration > 0.0
                                                && !clip.tracks.is_empty() =>
                                        {
                                            fbx_cache.insert(path, clip.clone());
                                            Some(clip)
                                        }
                                        _ => None,
                                    }
                                };
                                if let Some(mut clip) = maybe_clip {
                                    let tl = tag.to_ascii_lowercase();
                                    clip.looping = tl.starts_with("idle")
                                        || tl.starts_with("walk")
                                        || tl.starts_with("run")
                                        || tl == "sprint"
                                        || tl == "combatidle"
                                        || tl.starts_with("crouchidle")
                                        || tl.starts_with("crouchwalk")
                                        || tl.starts_with("block")
                                        || tl.starts_with("guitarplaying")
                                        || tl == "playingdrums"
                                        || tl == "dialoguegesture"
                                        || tl == "sitting"
                                        || tl == "climbing"
                                        || tl == "rightshimmy"
                                        || tl == "hitstunned";
                                    clip.name = tag.clone();
                                    if tl == "walk" || tl == "run" || tl == "sprint" {
                                        let is_sprint = tl != "walk";
                                        clip.notifies.push(engine_animation::AnimNotify {
                                            time: clip.duration * 0.25,
                                            hook_name: "anim.footstep".into(),
                                            payload: json!({"foot": "L", "sprint": is_sprint}),
                                        });
                                        clip.notifies.push(engine_animation::AnimNotify {
                                            time: clip.duration * 0.75,
                                            hook_name: "anim.footstep".into(),
                                            payload: json!({"foot": "R", "sprint": is_sprint}),
                                        });
                                    }
                                    // MARCO-A02-RECOVERY: Preserve fast, seamless FastRun.glb (~4.87 m/s) for Run/Sprint
                                    // if the declared Run/Sprint FBX is actually a slow jog (< 3.0 m/s); keep the jog as "Jog".
                                    let preserve_fast_run = matches!(tag.as_str(), "Run" | "Sprint")
                                        && clips.contains_key("FastRun")
                                        && engine_animation::root_motion::compute_clip_natural_stride_speed(&skel, &clip, 1.0)
                                            .is_some_and(|nat| nat < 3.0);
                                    if preserve_fast_run {
                                        let mut jog = clip;
                                        jog.name = "Jog".into();
                                        clips.entry("Jog".into()).or_insert(jog);
                                        if let Some(mut fast) = clips.get("FastRun").cloned() {
                                            fast.name = tag.clone();
                                            fast.looping = true;
                                            clips.insert(tag, fast);
                                        }
                                    } else {
                                        clips.insert(tag, clip);
                                    }
                                    loaded_count += 1;
                                }
                            }
                            ctx.logger.info(
                                "Animation",
                                format!(
                                    "Editor loaded {loaded_count} player_clips.json clips ({} unique FBX) onto protagonist rig",
                                    fbx_cache.len()
                                ),
                            );
                        }
                    }

                    // Populate alias clip names expected by PIE combat & jump/landing state machine
                    for (alias, src) in [
                        ("LandLight", "LandSoft"),
                        ("LandHeavy", "HardLanding"),
                        ("Fall", "FallingToLanding"),
                        ("JumpStart", "Jump"),
                        ("JumpApex", "JumpDown"),
                        ("UppercutRight", "PunchUppercut"),
                        ("GuitarSlashRight", "GuitarHeavySlash"),
                        ("GuitarOverheadSlam", "GuitarVerticalSmash"),
                    ] {
                        if !clips.contains_key(alias) {
                            if let Some(c) = clips.get(src).cloned() {
                                clips.insert(alias.into(), c);
                            }
                        }
                    }

                    let diag_summary = engine_animation::rig_standard::prepare_rig_clips_with_optional_channels(
                        &skel,
                        &mut clips,
                    );
                    ctx.logger.info("Animation", format!("Editor {diag_summary}"));
                    let idle_name = if clips.contains_key("Idle") {
                        "Idle".to_string()
                    } else {
                        clips
                            .keys()
                            .find(|k| k.to_lowercase().contains("idle"))
                            .cloned()
                            .unwrap_or_else(|| "Idle".into())
                    };
                    let walk_name = if clips.contains_key("Walk") {
                        "Walk".to_string()
                    } else {
                        clips
                            .keys()
                            .find(|k| k.to_lowercase().contains("walk"))
                            .cloned()
                            .unwrap_or_else(|| idle_name.clone())
                    };
                    let run_name = if clips.contains_key("Run") {
                        "Run".to_string()
                    } else if clips.contains_key("FastRun") {
                        "FastRun".to_string()
                    } else if clips.contains_key("Sprint") {
                        "Sprint".to_string()
                    } else {
                        walk_name.clone()
                    };

                    let mut sm = AnimStateMachine::new("Idle");
                    for cname in clips.keys() {
                        sm.state_clips.insert(cname.clone(), cname.clone());
                    }
                    sm.state_clips.insert("Idle".into(), idle_name);
                    sm.state_clips.insert("Walk".into(), walk_name);
                    sm.state_clips.insert("Run".into(), run_name);
                    sm.transitions.push(engine_animation::AnimTransition {
                        from_state: "Idle".into(),
                        to_state: "Walk".into(),
                        condition_param: "Speed".into(),
                        threshold: 0.25,
                        greater_than: true,
                        blend_duration: 0.18,
                    });
                    sm.transitions.push(engine_animation::AnimTransition {
                        from_state: "Walk".into(),
                        to_state: "Idle".into(),
                        condition_param: "Speed".into(),
                        threshold: 0.18,
                        greater_than: false,
                        blend_duration: 0.20,
                    });
                    sm.transitions.push(engine_animation::AnimTransition {
                        from_state: "Walk".into(),
                        to_state: "Run".into(),
                        condition_param: "Speed".into(),
                        threshold: 5.8,
                        greater_than: true,
                        blend_duration: 0.16,
                    });
                    sm.transitions.push(engine_animation::AnimTransition {
                        from_state: "Run".into(),
                        to_state: "Walk".into(),
                        condition_param: "Speed".into(),
                        threshold: 5.2,
                        greater_than: false,
                        blend_duration: 0.18,
                    });
                    sm.transitions.push(engine_animation::AnimTransition {
                        from_state: "Run".into(),
                        to_state: "Idle".into(),
                        condition_param: "Speed".into(),
                        threshold: 0.20,
                        greater_than: false,
                        blend_duration: 0.22,
                    });
                    return (parts, scale, skel, clips, sm);
                }
            }
        }
        Self::load_remy_or_fallback_rig(ctx)
    }

    /// Loads Remy (`assets/characters/remy/Remy.glb`) with his Mixamo skeleton, materials, and `Idle`/`Walking`
    /// animations; falls back gracefully to the procedural mannequin rig if `Remy.glb` is not present.
    pub(crate) fn load_remy_or_fallback_rig(ctx: &EngineContext) -> LoadedCharacterRig {
        let remy_path = Self::resolve_remy_dir().join("Remy.glb");
        if remy_path.exists() {
            if let Ok(bundle) = engine_assets::import_gltf(&remy_path) {
                if !bundle.meshes.is_empty() && !bundle.skeletons.is_empty() {
                    {
                        let mut mats = ctx.materials.write();
                        for m in &bundle.materials {
                            let mut tuned = m.clone();
                            Self::tune_character_anime_material(&mut tuned);
                            mats.insert(tuned);
                        }
                    }
                    let mut min_y = f32::INFINITY;
                    let mut max_y = f32::NEG_INFINITY;
                    let mut parts = Vec::new();
                    for mesh in bundle.meshes {
                        let aabb = mesh.aabb();
                        min_y = min_y.min(aabb.min.y);
                        max_y = max_y.max(aabb.max.y);
                        let key = format!("Remy_{}", mesh.name);
                        let mat_name = mesh.material_name.clone();
                        ctx.insert_mutable_mesh(key.clone(), mesh.clone());
                        parts.push((key, mesh, mat_name));
                    }
                    let raw_h = (max_y - min_y).max(0.01);
                    let scale = 1.80 / raw_h;

                    let skel = bundle.skeletons[0].clone();
                    let mut clips = std::collections::HashMap::new();
                    for mut clip in bundle.animations {
                        if clip.name.to_lowercase().contains("walk") {
                            clip.notifies.push(engine_animation::AnimNotify {
                                time: clip.duration * 0.25,
                                hook_name: "anim.footstep".into(),
                                payload: json!({"foot": "L"}),
                            });
                            clip.notifies.push(engine_animation::AnimNotify {
                                time: clip.duration * 0.75,
                                hook_name: "anim.footstep".into(),
                                payload: json!({"foot": "R"}),
                            });
                        }
                        clips.insert(clip.name.clone(), clip);
                    }

                    // Load companion Mixamo animation-only GLB clips (FastRun, PistolIdle, Shooting)
                    let remy_dir = Self::resolve_remy_dir();
                    for (fname, canonical, looping) in [
                        ("FastRun.glb", "FastRun", true),
                        ("PistolIdle.glb", "PistolIdle", true),
                        ("Shooting.glb", "Shooting", false),
                    ] {
                        let cpath = remy_dir.join(fname);
                        if cpath.exists() {
                            if let Ok(extra) =
                                engine_assets::import_gltf_animations_for_skeleton(&cpath, &skel)
                            {
                                if let Some(mut clip) = extra.into_iter().next() {
                                    clip.name = canonical.into();
                                    clip.looping = looping;
                                    if canonical == "FastRun" {
                                        clip.notifies.push(engine_animation::AnimNotify {
                                            time: clip.duration * 0.22,
                                            hook_name: "anim.footstep".into(),
                                            payload: json!({"foot": "L", "sprint": true}),
                                        });
                                        clip.notifies.push(engine_animation::AnimNotify {
                                            time: clip.duration * 0.72,
                                            hook_name: "anim.footstep".into(),
                                            payload: json!({"foot": "R", "sprint": true}),
                                        });
                                    }
                                    clips.insert(canonical.into(), clip);
                                }
                            }
                        }
                    }

                    crate::app::survival_horror_anims::install_locomotion_jump_and_fall_clips(
                        &skel, &mut clips,
                    );

                    let diag_summary = engine_animation::rig_standard::prepare_rig_clips_with_optional_channels(
                        &skel,
                        &mut clips,
                    );
                    ctx.logger.info("Animation", format!("Editor {diag_summary}"));
                    let idle_name = clips
                        .keys()
                        .find(|k| k.to_lowercase() == "idle")
                        .cloned()
                        .or_else(|| {
                            clips
                                .keys()
                                .find(|k| k.to_lowercase().contains("idle"))
                                .cloned()
                        })
                        .or_else(|| clips.keys().next().cloned())
                        .unwrap_or_else(|| "Idle".into());
                    let walk_name = clips
                        .keys()
                        .find(|k| k.to_lowercase().contains("walk"))
                        .cloned()
                        .unwrap_or_else(|| idle_name.clone());
                    let run_name = if clips.contains_key("FastRun") {
                        "FastRun".to_string()
                    } else {
                        walk_name.clone()
                    };

                    let mut sm = AnimStateMachine::new("Idle");
                    sm.state_clips.insert("Idle".into(), idle_name);
                    sm.state_clips.insert("Walk".into(), walk_name);
                    sm.state_clips.insert("Run".into(), run_name);
                    for (state_key, clip_key) in [
                        ("JumpStart", "JumpStart"),
                        ("Jump", "Jump"),
                        ("JumpApex", "JumpApex"),
                        ("Fall", "Fall"),
                        ("LandLight", "LandLight"),
                        ("LandHeavy", "LandHeavy"),
                        ("Death", "DeathBackward"),
                        ("Knockdown", "Knockdown"),
                        ("GetUpSupine", "GetUpSupine"),
                        ("GetUpProne", "GetUpProne"),
                        ("GuitarCarryIdle", "GuitarCarryIdle"),
                        ("Shooting", "Shooting"),
                    ] {
                        if clips.contains_key(clip_key) {
                            sm.state_clips.insert(state_key.into(), clip_key.into());
                        }
                    }
                    sm.transitions.push(engine_animation::AnimTransition {
                        from_state: "Idle".into(),
                        to_state: "Walk".into(),
                        condition_param: "Speed".into(),
                        threshold: 0.25,
                        greater_than: true,
                        blend_duration: 0.18,
                    });
                    sm.transitions.push(engine_animation::AnimTransition {
                        from_state: "Walk".into(),
                        to_state: "Idle".into(),
                        condition_param: "Speed".into(),
                        threshold: 0.18,
                        greater_than: false,
                        blend_duration: 0.20,
                    });
                    sm.transitions.push(engine_animation::AnimTransition {
                        from_state: "Walk".into(),
                        to_state: "Run".into(),
                        condition_param: "Speed".into(),
                        threshold: 5.8,
                        greater_than: true,
                        blend_duration: 0.16,
                    });
                    sm.transitions.push(engine_animation::AnimTransition {
                        from_state: "Run".into(),
                        to_state: "Walk".into(),
                        condition_param: "Speed".into(),
                        threshold: 5.2,
                        greater_than: false,
                        blend_duration: 0.18,
                    });
                    sm.transitions.push(engine_animation::AnimTransition {
                        from_state: "Run".into(),
                        to_state: "Idle".into(),
                        condition_param: "Speed".into(),
                        threshold: 0.20,
                        greater_than: false,
                        blend_duration: 0.22,
                    });
                    ctx.logger.info(
                        "Character",
                        format!(
                            "Loaded Remy character ({} parts, {} bones, {} anim clips, scale={:.4})",
                            parts.len(),
                            skel.bones.len(),
                            clips.len(),
                            scale
                        ),
                    );
                    return (parts, scale, skel, clips, sm);
                }
            }
        }

        let (base, skel, clips, sm) = create_demo_mannequin_rig();
        ctx.insert_mutable_mesh("SK_Mannequin", base.clone());
        (
            vec![("SK_Mannequin".into(), base, "plastic".into())],
            1.0,
            skel,
            clips,
            sm,
        )
    }

    /// Spawns the root `Remy_Player` Character entity (instance of `BP_ThirdPersonCharacter`)
    /// and attaches all of Remy's skinned sub-meshes as children.
    pub(crate) fn spawn_player_character_into_world(
        ctx: &EngineContext,
        parts: &[(String, engine_core::mesh::MeshData, String)],
        rig_scale: f32,
        pos: Vec3,
    ) -> EntityId {
        let mut w = ctx.world.write();
        let root_id = w.spawn(
            Entity::new("Remy_Player")
                .with_class("BP_ThirdPersonCharacter")
                .with_transform(Transform {
                    position: pos,
                    rotation: Quat::IDENTITY,
                    scale: Vec3::splat(rig_scale),
                })
                .with_tag("Player")
                .with_tag("CharacterRoot"),
        );
        for (mesh_key, _, mat_name) in parts {
            let mut child = Entity::new(mesh_key.clone())
                .with_class("StaticMeshActor")
                .with_mesh(mesh_key.clone(), mat_name.clone())
                .with_tag("RemyPart")
                .with_tag("CharacterVisual");
            child.parent = Some(root_id);
            w.spawn(child);
        }
        root_id
    }

    /// Builds the complete UE5-style `BP_ThirdPersonCharacter` Blueprint with all movement/camera/combat
    /// variables, EventGraph programming, Comment Boxes, Functions, Macro, and Event Dispatcher.
    pub(crate) fn make_third_person_character_blueprint() -> BlueprintGraph {
        use engine_scripting::{BlueprintVariable, PinType};
        let mut bp = BlueprintGraph::new("BP_ThirdPersonCharacter");

        let mut add_var =
            |name: &str, vt: PinType, val: serde_json::Value, cat: &str, tip: &str| {
                let mut v = BlueprintVariable::new(name, vt);
                v.default_value = val;
                v.category = cat.into();
                v.tooltip = tip.into();
                v.instance_editable = true;
                bp.add_variable(v);
            };
        add_var(
            "WalkSpeed",
            PinType::Float,
            json!(4.8),
            "Movement",
            "Base walking speed (m/s) — synced live to PlayerController",
        );
        add_var(
            "SprintMultiplier",
            PinType::Float,
            json!(1.70),
            "Movement",
            "Speed multiplier while holding Shift",
        );
        add_var(
            "JumpVelocity",
            PinType::Float,
            json!(7.2),
            "Movement",
            "Initial vertical jump velocity (m/s)",
        );
        add_var(
            "Gravity",
            PinType::Float,
            json!(-24.5),
            "Movement",
            "Gravity acceleration (m/s^2)",
        );
        add_var(
            "CameraDistance",
            PinType::Float,
            json!(4.8),
            "Camera",
            "Third-person spring arm boom length (m)",
        );
        add_var(
            "Health",
            PinType::Float,
            json!(100.0),
            "Combat",
            "Current character health points",
        );
        add_var(
            "MaxHealth",
            PinType::Float,
            json!(100.0),
            "Combat",
            "Maximum character health points",
        );
        add_var(
            "Stamina",
            PinType::Float,
            json!(100.0),
            "Combat",
            "Current sprint stamina",
        );
        add_var(
            "bCanDoubleJump",
            PinType::Bool,
            json!(false),
            "Movement",
            "Allow mid-air double jump",
        );

        // 1. Initialization (BeginPlay)
        bp.add_comment(
            "Initialization (BeginPlay)",
            [20.0, 20.0],
            [720.0, 175.0],
            [45, 92, 152],
        );
        let n_begin = bp.add_node(
            "Event BeginPlay",
            [45.0, 75.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let n_log = bp.add_node(
            "Print Log",
            [260.0, 75.0],
            BlueprintNodeKind::PrintLog {
                message: "BP_ThirdPersonCharacter active (WASD + Mouse | Shift+F1 Edit)".into(),
            },
        );
        let n_hud = bp.add_node(
            "Set HUD Text",
            [495.0, 75.0],
            BlueprintNodeKind::SetHudText {
                widget_name: "WBP_MainHUD".into(),
                text: "HP: 100 | WASD Move | Shift Sprint | Space Jump | E Interact".into(),
            },
        );
        bp.connect(n_begin, "exec_out", n_log, "exec_in");
        bp.connect(n_log, "exec_out", n_hud, "exec_in");

        // 2. Input Actions (Jump / Interact / Heal)
        bp.add_comment(
            "Input Actions (Space: Jump | E: Interact | F: Heal)",
            [20.0, 225.0],
            [760.0, 325.0],
            [42, 128, 82],
        );
        let n_jump = bp.add_node(
            "Input: Space (Jump)",
            [45.0, 275.0],
            BlueprintNodeKind::EventInputKey {
                key: "Space".into(),
            },
        );
        let n_jump_sfx = bp.add_node(
            "Play Footstep SFX",
            [285.0, 275.0],
            BlueprintNodeKind::PlaySoundSurface {
                surface: "concrete".into(),
            },
        );
        let n_jump_anim = bp.add_node(
            "Play Anim: Jump",
            [525.0, 275.0],
            BlueprintNodeKind::PlayAnimation {
                entity_name: "Remy_Player".into(),
                state_name: "Jump".into(),
            },
        );
        bp.connect(n_jump, "exec_out", n_jump_sfx, "exec_in");
        bp.connect(n_jump_sfx, "exec_out", n_jump_anim, "exec_in");

        let n_interact = bp.add_node(
            "Input: E (Interact / Raycast)",
            [45.0, 375.0],
            BlueprintNodeKind::EventInputKey { key: "E".into() },
        );
        let n_trace = bp.add_node(
            "Line Trace By Channel",
            [285.0, 375.0],
            BlueprintNodeKind::LineTraceByChannel {
                origin_entity: "Remy_Player".into(),
                distance: 35.0,
                out_hit_actor_var: "LastHitActor".into(),
                out_hit_distance_var: "LastHitDistance".into(),
                log_hit: true,
                trace_channel: "Visibility".into(),
                trace_complex: false,
                ignore_self: true,
                ignore_actors: String::new(),
                draw_debug: "None".into(),
                debug_duration: 1.5,
            },
        );
        let n_call_interact = bp.add_node(
            "Call InteractAction",
            [545.0, 375.0],
            BlueprintNodeKind::CallFunction {
                function_name: "InteractAction".into(),
            },
        );
        bp.connect(n_interact, "exec_out", n_trace, "exec_in");
        bp.connect(n_trace, "hit", n_call_interact, "exec_in");

        let n_heal_key = bp.add_node(
            "Input: F (Heal)",
            [45.0, 465.0],
            BlueprintNodeKind::EventInputKey { key: "F".into() },
        );
        let n_call_heal = bp.add_node(
            "Call HealPlayer",
            [285.0, 465.0],
            BlueprintNodeKind::CallFunction {
                function_name: "HealPlayer".into(),
            },
        );
        bp.connect(n_heal_key, "exec_out", n_call_heal, "exec_in");

        // 3. Combat & Damage (TakeDamage)
        bp.add_comment(
            "Combat & Damage (TakeDamage)",
            [20.0, 580.0],
            [920.0, 185.0],
            [150, 56, 56],
        );
        let n_dmg = bp.add_node(
            "Custom Event: TakeDamage",
            [45.0, 635.0],
            BlueprintNodeKind::EventCustom {
                event_name: "TakeDamage".into(),
            },
        );
        let n_sub_hp = bp.add_node(
            "Health -= 15",
            [285.0, 635.0],
            BlueprintNodeKind::IncrementVar {
                name: "Health".into(),
                delta: -15.0,
            },
        );
        let n_shake = bp.add_node(
            "Camera Shake",
            [485.0, 635.0],
            BlueprintNodeKind::CameraShake { intensity: 0.25 },
        );
        let n_disp = bp.add_node(
            "Call OnPlayerDamaged",
            [685.0, 635.0],
            BlueprintNodeKind::CallDispatcher {
                dispatcher_name: "OnPlayerDamaged".into(),
            },
        );
        bp.connect(n_dmg, "exec_out", n_sub_hp, "exec_in");
        bp.connect(n_sub_hp, "exec_out", n_shake, "exec_in");
        bp.connect(n_shake, "exec_out", n_disp, "exec_in");

        // Reusable Functions, Macro & Event Dispatcher (properly wired Fn Entry -> Body -> Return Node!)
        bp.add_function("InteractAction");
        if let Some(f) = bp.functions.iter_mut().find(|f| f.name == "InteractAction") {
            f.category = "Gameplay".into();
            let entry_id = f
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::FunctionEntry { .. }))
                .map(|n| n.id);
            let ret_id = f
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::FunctionReturn))
                .map(|n| n.id);
            if let Some(eid) = entry_id {
                if let Some(n) = f.graph.nodes.get_mut(&eid) {
                    n.position = [40.0, 120.0];
                }
            }
            if let Some(rid) = ret_id {
                if let Some(n) = f.graph.nodes.get_mut(&rid) {
                    n.position = [780.0, 120.0];
                }
            }
            if let (Some(eid), Some(rid)) = (entry_id, ret_id) {
                f.graph
                    .links
                    .retain(|l| !(l.from_node == eid && l.to_node == rid));
            }
            let log_n = f.graph.add_node(
                "Print Log",
                [280.0, 120.0],
                BlueprintNodeKind::PrintLog {
                    message: "InteractAction triggered!".into(),
                },
            );
            let hook_n = f.graph.add_node(
                "Fire Hook: player_interact",
                [530.0, 120.0],
                BlueprintNodeKind::FireHook {
                    hook_name: "player_interact".into(),
                    payload: json!({ "actor": "Player" }),
                },
            );
            if let Some(eid) = entry_id {
                f.graph.connect(eid, "exec_out", log_n, "exec_in");
            }
            f.graph.connect(log_n, "exec_out", hook_n, "exec_in");
            if let Some(rid) = ret_id {
                f.graph.connect(hook_n, "exec_out", rid, "exec_in");
            }
        }
        bp.add_function("HealPlayer");
        if let Some(f) = bp.functions.iter_mut().find(|f| f.name == "HealPlayer") {
            f.category = "Combat".into();
            let entry_id = f
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::FunctionEntry { .. }))
                .map(|n| n.id);
            let ret_id = f
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::FunctionReturn))
                .map(|n| n.id);
            if let Some(eid) = entry_id {
                if let Some(n) = f.graph.nodes.get_mut(&eid) {
                    n.position = [40.0, 120.0];
                }
            }
            if let Some(rid) = ret_id {
                if let Some(n) = f.graph.nodes.get_mut(&rid) {
                    n.position = [780.0, 120.0];
                }
            }
            if let (Some(eid), Some(rid)) = (entry_id, ret_id) {
                f.graph
                    .links
                    .retain(|l| !(l.from_node == eid && l.to_node == rid));
            }
            let inc_n = f.graph.add_node(
                "Health += 20",
                [280.0, 120.0],
                BlueprintNodeKind::IncrementVar {
                    name: "Health".into(),
                    delta: 20.0,
                },
            );
            let sfx_n = f.graph.add_node(
                "Play Heal SFX",
                [530.0, 120.0],
                BlueprintNodeKind::PlaySoundSurface {
                    surface: "glass".into(),
                },
            );
            if let Some(eid) = entry_id {
                f.graph.connect(eid, "exec_out", inc_n, "exec_in");
            }
            f.graph.connect(inc_n, "exec_out", sfx_n, "exec_in");
            if let Some(rid) = ret_id {
                f.graph.connect(sfx_n, "exec_out", rid, "exec_in");
            }
        }
        bp.add_macro("CheckAlive");
        if let Some(m) = bp.macros.iter_mut().find(|m| m.name == "CheckAlive") {
            m.description =
                "Verifica se Health > 0; se <= 0 segnala sconfitta del giocatore.".into();
            let entry_id = m
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::MacroEntry { .. }))
                .map(|n| n.id);
            let exit_id = m
                .graph
                .nodes
                .values()
                .find(|n| matches!(n.kind, BlueprintNodeKind::MacroOutput))
                .map(|n| n.id);
            if let Some(eid) = entry_id {
                if let Some(n) = m.graph.nodes.get_mut(&eid) {
                    n.position = [40.0, 120.0];
                }
            }
            if let Some(xid) = exit_id {
                if let Some(n) = m.graph.nodes.get_mut(&xid) {
                    n.position = [840.0, 120.0];
                }
            }
            if let (Some(eid), Some(xid)) = (entry_id, exit_id) {
                m.graph
                    .links
                    .retain(|l| !(l.from_node == eid && l.to_node == xid));
            }
            let get_hp = m.graph.add_node(
                "Get Health",
                [80.0, 240.0],
                BlueprintNodeKind::GetVariable {
                    name: "Health".into(),
                },
            );
            let zero = m
                .graph
                .add_node("0.0", [80.0, 340.0], BlueprintNodeKind::ConstFloat(0.0));
            let cmp = m.graph.add_node(
                "Health > 0",
                [300.0, 260.0],
                BlueprintNodeKind::CompareGreater,
            );
            let branch = m.graph.add_node(
                "Branch (Is Alive?)",
                [360.0, 120.0],
                BlueprintNodeKind::Branch,
            );
            let dead_log = m.graph.add_node(
                "Print Defeated",
                [590.0, 220.0],
                BlueprintNodeKind::PrintLog {
                    message: "Player Health <= 0 (Defeated)!".into(),
                },
            );
            m.graph.connect(get_hp, "value", cmp, "a");
            m.graph.connect(zero, "value", cmp, "b");
            m.graph.connect(cmp, "result", branch, "condition");
            if let Some(eid) = entry_id {
                m.graph.connect(eid, "exec_out", branch, "exec_in");
            }
            if let Some(xid) = exit_id {
                m.graph.connect(branch, "true", xid, "exec_in");
                m.graph.connect(branch, "false", dead_log, "exec_in");
                m.graph.connect(dead_log, "exec_out", xid, "exec_in");
            }
        }
        bp.add_dispatcher("OnPlayerDamaged");
        bp.compile();
        bp
    }

    /// Installs `BP_ThirdPersonCharacter` into the Blueprint Library and registers it as a
    /// reflected `Character` subclass in `ctx.classes` so it is editable anywhere in the Editor.
    pub(crate) fn install_third_person_character_blueprint(&mut self) {
        let bp = Self::make_third_person_character_blueprint();
        self.blueprints.write().insert(bp);
        self.active_blueprint_name = "BP_ThirdPersonCharacter".into();

        let mut cls = engine_core::actor_class::ClassDef::new(
            "BP_ThirdPersonCharacter",
            Some("Character"),
            engine_core::actor_class::ClassCategory::Custom,
            "Editable Third-Person Character Blueprint with exposed Movement, Camera, Input & Combat logic.",
        );
        cls.icon = "BP".into();
        cls.color = [45, 130, 225];
        cls.blueprint_name = Some("BP_ThirdPersonCharacter".into());
        cls.folder = "Blueprints".into();
        cls.default_components = vec![
            "CapsuleComponent".into(),
            "SkeletalMeshComponent (Remy)".into(),
            "SpringArmComponent".into(),
            "CameraComponent".into(),
            "CharacterMovementComponent".into(),
        ];
        cls.properties = vec![
            engine_core::actor_class::PropertyDef::new(
                "WalkSpeed",
                "Movement",
                json!(4.8),
                "Base walking speed (m/s)",
            ),
            engine_core::actor_class::PropertyDef::new(
                "SprintMultiplier",
                "Movement",
                json!(1.70),
                "Sprint speed multiplier",
            ),
            engine_core::actor_class::PropertyDef::new(
                "JumpVelocity",
                "Movement",
                json!(7.2),
                "Jump velocity (m/s)",
            ),
            engine_core::actor_class::PropertyDef::new(
                "Gravity",
                "Movement",
                json!(-24.5),
                "Gravity acceleration (m/s^2)",
            ),
            engine_core::actor_class::PropertyDef::new(
                "CameraDistance",
                "Camera",
                json!(4.8),
                "Third-person camera boom distance",
            ),
            engine_core::actor_class::PropertyDef::new(
                "Health",
                "Combat",
                json!(100.0),
                "Character health",
            ),
        ];
        self.ctx
            .classes
            .write()
            .classes
            .insert("BP_ThirdPersonCharacter".into(), cls);
    }

    /// Installs `BP_FirstPersonCharacter` (eye-level camera, capsule & movement; no third-person mesh).
    pub(crate) fn install_first_person_character_blueprint(&mut self) {
        let mut bp = Self::make_third_person_character_blueprint();
        bp.name = "BP_FirstPersonCharacter".into();
        // Configure true First-Person defaults (eye-level camera, WalkSpeed 5.0, no third-person boom)
        bp.variables.insert("WalkSpeed".into(), json!(5.0));
        bp.variables.insert("CameraDistance".into(), json!(0.0));
        for v in &mut bp.var_defs {
            if v.name == "WalkSpeed" {
                v.default_value = json!(5.0);
            } else if v.name == "CameraDistance" {
                v.default_value = json!(0.0);
            }
        }
        bp.components
            .retain(|c| c.name != "SpringArm" && c.name != "ThirdPersonMesh");
        bp.compile();
        self.blueprints.write().insert(bp);
        self.active_blueprint_name = "BP_FirstPersonCharacter".into();

        let mut cls = engine_core::actor_class::ClassDef::new(
            "BP_FirstPersonCharacter",
            Some("Character"),
            engine_core::actor_class::ClassCategory::Custom,
            "Editable First-Person Character Blueprint with eye-level Camera, WASD movement & mouse-look.",
        );
        cls.icon = "FP".into();
        cls.color = [56, 178, 215];
        cls.blueprint_name = Some("BP_FirstPersonCharacter".into());
        cls.folder = "Blueprints".into();
        cls.default_components = vec![
            "CapsuleComponent".into(),
            "FirstPersonCameraComponent".into(),
            "CharacterMovementComponent".into(),
        ];
        cls.properties = vec![
            engine_core::actor_class::PropertyDef::new(
                "WalkSpeed",
                "Movement",
                json!(5.0),
                "Base walking speed (m/s)",
            ),
            engine_core::actor_class::PropertyDef::new(
                "SprintMultiplier",
                "Movement",
                json!(1.70),
                "Sprint speed multiplier",
            ),
            engine_core::actor_class::PropertyDef::new(
                "JumpVelocity",
                "Movement",
                json!(7.2),
                "Jump velocity (m/s)",
            ),
            engine_core::actor_class::PropertyDef::new(
                "Gravity",
                "Movement",
                json!(-24.5),
                "Gravity acceleration (m/s^2)",
            ),
            engine_core::actor_class::PropertyDef::new(
                "Health",
                "Combat",
                json!(100.0),
                "Character health",
            ),
        ];
        self.ctx
            .classes
            .write()
            .classes
            .insert("BP_FirstPersonCharacter".into(), cls);
    }

    /// Live-syncs exposed Blueprint variables from `BP_ThirdPersonCharacter` into `self.player_ctrl`
    /// so editing `WalkSpeed`, `SprintMultiplier`, `JumpVelocity`, `Gravity`, or `CameraDistance`
    /// in the Blueprint Editor takes effect immediately (even live during PIE via Shift+F1!).
    pub(crate) fn sync_character_blueprint_to_controller(&mut self) {
        let bps = self.blueprints.read();
        let Some(bp) = bps
            .graphs
            .get("BP_HorrorSurvivor")
            .or_else(|| bps.graphs.get("BP_FirstPersonCharacter"))
            .or_else(|| bps.graphs.get("BP_ThirdPersonCharacter"))
            .or_else(|| bps.graphs.get("BP_StarterCharacter"))
        else {
            return;
        };
        let get_f32 = |name: &str| -> Option<f32> {
            bp.var_defs
                .iter()
                .find(|v| v.name == name)
                .and_then(|v| v.default_value.as_f64())
                .map(|v| v as f32)
        };
        let get_bool = |name: &str| -> Option<bool> {
            bp.var_defs
                .iter()
                .find(|v| v.name == name)
                .and_then(|v| v.default_value.as_bool())
        };
        // Compute a signature of exposed Blueprint variables so we ONLY overwrite `player_ctrl`
        // when the Blueprint graph's defaults actually changed (preserving mouse-wheel zoom & live
        // Character Movement Profile edits during PIE!).
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        bp.name.hash(&mut hasher);
        for k in [
            "WalkSpeed",
            "SprintMultiplier",
            "JumpVelocity",
            "Gravity",
            "TankTurnSpeedDeg",
            "CameraDistance",
            "FixedCameraMode",
        ] {
            if let Some(v) = bp.var_defs.iter().find(|v| v.name == k) {
                v.default_value.to_string().hash(&mut hasher);
            }
        }
        let sig = hasher.finish();
        if self.character_debug.last_synced_bp_sig == sig {
            return;
        }
        self.character_debug.last_synced_bp_sig = sig;

        if let Some(v) = get_f32("WalkSpeed") {
            self.player_ctrl.walk_speed = v.clamp(0.5, 30.0);
            self.character_debug.profile.run_speed_m_s = self.player_ctrl.walk_speed;
            self.character_debug.profile.walk_speed_m_s =
                (self.player_ctrl.walk_speed * 0.65).max(0.4);
        }
        if let Some(v) = get_f32("SprintMultiplier") {
            self.player_ctrl.sprint_multiplier = v.clamp(1.0, 5.0);
        }
        self.character_debug.profile.sprint_speed_m_s = (self.player_ctrl.walk_speed
            * self.player_ctrl.sprint_multiplier)
            .max(self.character_debug.profile.run_speed_m_s);
        if let Some(v) = get_f32("JumpVelocity") {
            self.player_ctrl.jump_speed = v.clamp(1.0, 25.0);
            self.character_debug.profile.jump_velocity_m_s = self.player_ctrl.jump_speed;
        }
        if let Some(v) = get_f32("Gravity") {
            self.player_ctrl.gravity = v.clamp(-60.0, -1.0);
            self.character_debug.profile.gravity_up_m_s2 = self.player_ctrl.gravity.abs();
        }
        if let Some(deg) = get_f32("TankTurnSpeedDeg") {
            self.player_ctrl.tank_turn_speed = deg.clamp(30.0, 360.0).to_radians();
        }
        if let Some(v) = get_f32("CameraDistance") {
            self.player_ctrl.cam_distance = v.clamp(2.0, 12.0);
        }
        if let Some(b) = get_bool("FixedCameraMode") {
            self.re_fixed_camera_mode = b;
        }
    }

    /// Loads Remy's PNG Diffuse + Normal PBR maps in parallel via `load_material_pbr_maps_batch`
    /// and records their paths on Remy's materials so project save/reload preserves them automatically.
    pub(crate) fn load_remy_gpu_textures(ctx: &EngineContext, renderer: &mut VulkanRenderer) {
        let dir = Self::resolve_remy_dir();
        if !dir.exists() {
            return;
        }
        let mut batch: Vec<engine_render::vulkan_renderer::MaterialPbrBatchItem> = Vec::new();
        {
            let mut mats = ctx.materials.write();
            let mat_names: Vec<String> = mats.list().into_iter().map(|m| m.name.clone()).collect();
            for mname in mat_names {
                let lower = mname.to_lowercase();
                let prefix = match lower.as_str() {
                    "bodymat" | "remy_body_mat" => Some("Remy_Body"),
                    "topmat" | "remy_top_mat" => Some("Remy_Top"),
                    "bottommat" | "remy_bottom_mat" => Some("Remy_Bottom"),
                    "shoesmat" | "remy_shoes_mat" => Some("Remy_Shoes"),
                    "hairmat" | "remy_hair_mat" => Some("Remy_Hair"),
                    _ => None,
                };
                if let Some(pref) = prefix {
                    let diff = dir.join(format!("{}_Diffuse.png", pref));
                    let norm = dir.join(format!("{}_Normal.png", pref));
                    let alb_opt = diff.exists().then_some(diff);
                    let norm_opt = norm.exists().then_some(norm);
                    if let Some(mat) = mats.get_mut(&mname) {
                        Self::tune_character_anime_material(mat);
                        if let Some(ref p) = alb_opt {
                            mat.albedo_texture = Some(p.to_string_lossy().to_string());
                        }
                        if let Some(ref p) = norm_opt {
                            mat.normal_texture = Some(p.to_string_lossy().to_string());
                        }
                    }
                    if alb_opt.is_some() || norm_opt.is_some() {
                        batch.push((
                            mname.clone(),
                            alb_opt,
                            norm_opt,
                            None,
                            None,
                            mats.get(&mname)
                                .map_or(0, engine_render::vulkan_renderer::alpha_coverage_cutoff),
                            mats.get(&mname).is_some_and(|mat| mat.linear_color_factors),
                            mats.get(&mname)
                                .map_or([None; 4], |mat| mat.texture_samplers),
                        ));
                    }
                }
            }
        }
        if !batch.is_empty() {
            let _ = renderer.load_material_pbr_maps_batch(&batch);
        }
    }

    /// Registers the Survival Horror kit's procedural tactical pistol and gunmetal PBR material,
    /// and spawns the `Remy_Pistol` entity attached to `Remy_Player`'s RightHand socket.
    pub(crate) fn ensure_player_pistol_attached(&self) {
        #[cfg(feature = "plugin_survival_horror")]
        {
            if !self.ctx.contains_mesh("Remy_Pistol") {
                self.ctx.insert_mesh(
                    "Remy_Pistol",
                    plugin_survival_horror::weapons::procedural_tactical_pistol_mesh(),
                );
            }
            if !self.ctx.contains_mesh("Remy_DefenseDagger") {
                self.ctx.insert_mesh(
                    "Remy_DefenseDagger",
                    plugin_survival_horror::weapons::procedural_defense_dagger_mesh(),
                );
            }
        }
        {
            let mut mats = self.ctx.materials.write();
            if mats.get("pistol_metal").is_none() {
                let mut m = engine_core::material::Material::preset(
                    "pistol_metal",
                    engine_core::material::PhysicalSurfaceType::Metal,
                );
                m.base_color = [0.85, 0.87, 0.90, 1.0];
                m.metallic = 0.82;
                m.roughness = 0.28;
                mats.insert(m);
            }
            if mats.get("dagger_steel").is_none() {
                let mut m = engine_core::material::Material::preset(
                    "dagger_steel",
                    engine_core::material::PhysicalSurfaceType::Metal,
                );
                m.base_color = [0.92, 0.94, 0.98, 1.0];
                m.metallic = 0.92;
                m.roughness = 0.18;
                mats.insert(m);
            }
        }
        let mut w = self.ctx.world.write();
        let (player_pos, player_rot, player_active) = w
            .find_by_name("Remy_Player")
            .map(|e| (e.transform.position, e.transform.rotation, e.active))
            .unwrap_or((self.player_ctrl.position, self.player_ctrl.rotation(), true));
        if w.find_by_name("Remy_Pistol").is_none() {
            let mut pistol = Entity::new("Remy_Pistol")
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: player_pos + Vec3::new(0.22, 1.05, 0.15),
                    rotation: player_rot,
                    scale: Vec3::ONE,
                })
                .with_mesh("Remy_Pistol", "pistol_metal")
                .with_tag("RemyPart")
                .with_tag("NoCollision")
                .with_tag("Weapon");
            pistol.active = player_active && self.horror_pistol_equipped;
            w.spawn(pistol);
        }
        if w.find_by_name("Remy_DefenseDagger").is_none() {
            let mut dagger = Entity::new("Remy_DefenseDagger")
                .with_class("StaticMeshActor")
                .with_transform(Transform {
                    position: player_pos + Vec3::new(0.22, 1.15, 0.20),
                    rotation: player_rot,
                    scale: Vec3::ONE,
                })
                .with_mesh("Remy_DefenseDagger", "dagger_steel")
                .with_tag("RemyPart")
                .with_tag("NoCollision")
                .with_tag("Weapon");
            dagger.active = false;
            w.spawn(dagger);
        }
    }

    /// Enables Survival Horror Resident Evil Remake tactical animation suite:
    /// - `Idle` -> `RE_Idle` (relaxed low-ready pistol guard)
    /// - `Walk` -> `RE_Walk` (grounded walk with low-ready pistol)
    /// - `WalkBack` -> `RE_WalkBack` (cautious tank backward step)
    /// - `TurnLeft` / `TurnRight` -> grounded in-place foot-stepping turns
    /// - `Aim` -> `PistolIdle` (two-handed combat aim + Up/Down pitch)
    /// - `Shooting` -> `Shooting`
    /// - Attaches the 3D `Remy_Pistol` model to Remy's right hand bone socket.
    pub(crate) fn configure_survival_horror_anim_mode(&mut self) {
        self.horror_weapon_enabled = true;
        self.horror_pistol_equipped = false;
        self.horror_ammo = 12;
        self.shoot_anim_timer = 0.0;
        self.defensive_stab_timer = 0.0;
        self.defensive_stab_target = None;
        self.defensive_stab_impact_done = false;
        self.horror_aim_pitch = 0.0;
        self.quick_turn_remaining = 0.0;
        // Clear generic Speed auto-transitions so Survival Horror PIE controls RE_Idle/RE_Walk/RE_WalkBack/RE_Turn/Aim cleanly with zero state fighting!
        self.mannequin_sm.transitions.clear();
        crate::app::survival_horror_anims::install_survival_horror_remake_clips(
            &self.mannequin_skel,
            &mut self.mannequin_clips,
        );
        if self.mannequin_clips.contains_key("RE_Idle") {
            self.mannequin_sm
                .state_clips
                .insert("Idle".into(), "RE_Idle".into());
        }
        if self.mannequin_clips.contains_key("RE_Walk") {
            self.mannequin_sm
                .state_clips
                .insert("Walk".into(), "RE_Walk".into());
        }
        if self.mannequin_clips.contains_key("RE_WalkBack") {
            self.mannequin_sm
                .state_clips
                .insert("WalkBack".into(), "RE_WalkBack".into());
        }
        if self.mannequin_clips.contains_key("RE_TurnLeft") {
            self.mannequin_sm
                .state_clips
                .insert("TurnLeft".into(), "RE_TurnLeft".into());
        }
        if self.mannequin_clips.contains_key("RE_TurnRight") {
            self.mannequin_sm
                .state_clips
                .insert("TurnRight".into(), "RE_TurnRight".into());
        }
        if self.mannequin_clips.contains_key("PistolIdle") {
            self.mannequin_sm
                .state_clips
                .insert("Aim".into(), "PistolIdle".into());
        }
        if self.mannequin_clips.contains_key("Shooting") {
            self.mannequin_sm
                .state_clips
                .insert("Shooting".into(), "Shooting".into());
        }
        if self.mannequin_clips.contains_key("RE_DefensiveStab") {
            self.mannequin_sm
                .state_clips
                .insert("DefensiveStab".into(), "RE_DefensiveStab".into());
        }
        self.mannequin_sm.current_state = "Idle".into();
        self.mannequin_sm.current_time = 0.0;
        self.ensure_player_pistol_attached();
    }
}
