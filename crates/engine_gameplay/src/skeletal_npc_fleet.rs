//! Mandato 52 (`WS06`–`WS12`, `WS14`, `WS56`) — Canonical Shared Skeletal NPC Fleet Runtime.
//!
//! Eliminates invisible `"capsule"` placeholders by loading data-driven GLB character archetypes
//! once per unique model path, registering namespaced materials (preventing cross-model
//! `Material_0` / `BPY_PBRSource` collisions), retargeting shared Mixamo animations universally,
//! normalizing world height per archetype, snapping roots to ground, and driving distance-LOD
//! GPU compute skinning for both `engine_runtime` (Standalone) and `engine_editor` (Editor/PIE).

use crate::character_registry::CharacterRegistryAsset;
use crate::dragon_npc::{CanonicalNpcBehavior, DragonNpcRuntime, NpcRole, NpcRuntimeInstance};
use engine_animation::{AnimationClip, BoneTransform, Skeleton};
use engine_core::material::MaterialShadingModel;
use engine_core::mesh::MeshData;
use engine_core::world::{Entity, EntityId};
use engine_core::EngineContext;
use glam::{Mat4, Quat, Vec3};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub struct NpcPartTemplate {
    pub base_mesh: Arc<MeshData>,
    pub material_name: String,
}

#[derive(Clone)]
pub struct NpcModelTemplate {
    pub slug: String,
    pub model_path: PathBuf,
    pub skeleton: Skeleton,
    pub parts: Vec<NpcPartTemplate>,
    pub clips: HashMap<String, AnimationClip>,
    pub raw_height_m: f32,
    pub ground_min_y: f32,
    pub bind_foot_clearance_m: f32,
    pub natural_walk_speed: f32,
    pub natural_run_speed: f32,
}

pub struct NpcStrikeContact {
    pub hit_point: Vec3,
    pub hit_zone: crate::unified_combat::LocalizedHitZone,
    pub hit_direction: engine_animation::combat_reactions::HitDirection,
}

pub struct ActiveSkeletalNpcRig {
    pub npc_id: u64,
    pub template_key: String,
    pub root_entity: EntityId,
    pub rig_scale: f32,
    pub parts: Vec<(String, Arc<MeshData>)>,
    pub current_state: String,
    pub anim_time: f32,
    pub prev_state: Option<String>,
    pub prev_time: f32,
    pub blend_elapsed: f32,
    pub blend_duration: f32,
    pub attack_variant: u32,
    pub was_attacking: bool,
    pub dead_elapsed: f32,
    pub smoothed_pelvis_y: f32,
    pub last_reaction_seq: u64,
    pub lod_counter: u32,
    pub skin_mats: Vec<Mat4>,
    pub pose_buf: Vec<BoneTransform>,
    pub prev_pose_buf: Vec<BoneTransform>,
}

#[derive(Default)]
pub struct SkeletalNpcFleet {
    pub templates: HashMap<String, NpcModelTemplate>,
    pub rigs: BTreeMap<u64, ActiveSkeletalNpcRig>,
}

impl SkeletalNpcFleet {
    pub fn resolve_model_path(
        project_dir: &Path,
        model_asset: &str,
        registry: &CharacterRegistryAsset,
        persistent_id: &str,
    ) -> Option<PathBuf> {
        // Explicit CharacterRegistry entry overrides legacy placeholder paths (e.g. `Remy.glb`)
        if let Some(reg) = registry.get(persistent_id) {
            if !reg.available {
                return None;
            }
            if let Some(ref reg_model) = reg.model_asset {
                for p in candidate_asset_paths(project_dir, reg_model) {
                    if p.is_file() {
                        return Some(p);
                    }
                }
            }
        }
        for p in candidate_asset_paths(project_dir, model_asset) {
            if p.is_file() {
                return Some(p);
            }
        }
        None
    }

    pub fn ensure_template_loaded(
        &mut self,
        project_dir: &Path,
        model_path: &Path,
        ctx: &EngineContext,
    ) -> Option<String> {
        self.ensure_template_with_skin_profile(project_dir, model_path, ctx, 0)
    }

    pub fn ensure_template_with_skin_profile(
        &mut self,
        project_dir: &Path,
        model_path: &Path,
        ctx: &EngineContext,
        smoothing_passes: u8,
    ) -> Option<String> {
        let passes = smoothing_passes.min(6);
        let mut key = model_path.to_string_lossy().replace('\\', "/");
        if passes > 0 {
            key.push_str(&format!("#smooth={passes}"));
        }
        if self.templates.contains_key(&key) {
            return Some(key);
        }
        let bundle = engine_assets::import_gltf(model_path).ok()?;
        let skeleton = bundle.skeletons.into_iter().next()?;
        if bundle.meshes.is_empty() {
            return None;
        }

        let slug: String = model_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("npc")
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();

        let rig_validation =
            engine_animation::retarget::validate_humanoid_rig_import(&skeleton, &bundle.meshes);
        if !rig_validation.is_valid() {
            ctx.logger.warn(
                "RigValidation",
                format!(
                    "Character '{}' failed strict humanoid checks: missing_core={:?}, non_finite={}, bad_joints={}",
                    slug,
                    rig_validation.missing_core_bones,
                    rig_validation.non_finite_bind_bones,
                    rig_validation.out_of_range_joint_vertices
                ),
            );
        }

        // Register namespaced materials per GLB slug so identical internal names like
        // `Material_0` or `BPY_PBRSource` never overwrite another character's textures!
        // Smart Material Classification (`WS63`–`WS64`): preserves intentional AlphaMask (hair cards,
        // eyelashes) and glass/lens/visor/veil surfaces while fixing accidental AlphaBlend (`Translucent`)
        // on opaque character bodies/clothing and logging every applied correction.
        let mut mat_map = HashMap::new();
        {
            let mut mats = ctx.materials.write();
            for m in &bundle.materials {
                let ml = m.name.to_ascii_lowercase();
                let is_intentional_transparent = ml.contains("glass")
                    || ml.contains("lens")
                    || ml.contains("visor")
                    || ml.contains("transparent")
                    || ml.contains("veil")
                    || ml.contains("hair")
                    || ml.contains("lash");
                let needs_opaque_fix = !is_intentional_transparent
                    && (m.blend_mode == engine_core::material::MaterialBlendMode::Translucent
                        || m.base_color[3] < 0.99);
                if needs_opaque_fix {
                    ctx.logger.info(
                        "MaterialAudit",
                        format!(
                            "Character '{}' material '{}': converted accidental {:?} (alpha={:.2}) -> Opaque",
                            slug, m.name, m.blend_mode, m.base_color[3]
                        ),
                    );
                }

                let ns_orig = format!("gltf_orig_{}_{}", slug, m.name);
                if mats.get(&ns_orig).is_none() {
                    let mut orig_copy = m.clone();
                    orig_copy.name = ns_orig;
                    orig_copy.shading_model = MaterialShadingModel::DefaultLit;
                    if needs_opaque_fix {
                        orig_copy.blend_mode = engine_core::material::MaterialBlendMode::Opaque;
                        orig_copy.base_color[3] = 1.0;
                    }
                    mats.insert(orig_copy);
                }

                let ns_name = format!("npc_mat_{}_{}", slug, m.name);
                if mats.get(&ns_name).is_none() {
                    let mut anime_mat = m.clone();
                    anime_mat.name = ns_name.clone();
                    anime_mat.shading_model = MaterialShadingModel::StylizedAnime;
                    if needs_opaque_fix {
                        anime_mat.blend_mode = engine_core::material::MaterialBlendMode::Opaque;
                        anime_mat.base_color[3] = 1.0;
                    }
                    mats.insert(anime_mat);
                }
                mat_map.insert(m.name.clone(), ns_name);
            }
        }

        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        let mut parts = Vec::with_capacity(bundle.meshes.len());
        for mut md in bundle.meshes {
            engine_animation::player_skin::separate_hands_from_legs(&mut md, &skeleton);
            engine_animation::player_skin::relax_long_garment_cross_leg_weights(&mut md, &skeleton);
            engine_animation::player_skin::smooth_weights(&mut md, passes);
            let ab = md.aabb();
            min_y = min_y.min(ab.min.y);
            max_y = max_y.max(ab.max.y);
            let mat_name = mat_map
                .get(&md.material_name)
                .cloned()
                .unwrap_or_else(|| format!("npc_mat_{}_{}", slug, md.material_name));
            parts.push(NpcPartTemplate {
                base_mesh: Arc::new(md),
                material_name: mat_name,
            });
        }
        let raw_height_m = (max_y - min_y).max(0.25);

        let mut clips = HashMap::new();
        for mut c in bundle.animations {
            let nl = c.name.to_ascii_lowercase();
            let canonical = if nl.contains("walk") {
                "Walk"
            } else if nl.contains("runfast") || nl.contains("sprint") {
                "Sprint"
            } else if nl.contains("run") {
                "Run"
            } else if nl.contains("idle") {
                "Idle"
            } else if nl.contains("groove") {
                "You_Groove"
            } else {
                c.name.as_str()
            }
            .to_string();
            c.name = canonical.clone();
            c.looping = matches!(
                canonical.as_str(),
                "Idle" | "Walk" | "Run" | "Sprint" | "You_Groove"
            );
            clips.entry(canonical).or_insert(c);
        }

        // Supplement shared Mixamo FBX clips via Universal Retargeting (`WS14`)
        let content_dir = project_dir.join("Content");
        let fallback_pairs: &[(&str, &str, bool)] = &[
            ("Idle", "EngineMixamo/Idle.fbx", true),
            ("IdleRelaxed", "EngineMixamo/Idle2.fbx", true),
            ("CombatIdle", "EngineMixamo/Boxing.fbx", true),
            ("Walk", "EngineMixamo/Standard Walk.fbx", true),
            ("Run", "Salvo/run_sprint.fbx", true),
            ("PunchJabLeft", "EngineMixamo/Lead Jab.fbx", false),
            ("PunchHookRight", "EngineMixamo/Hook Punch.fbx", false),
            ("HeavyAttack", "EngineMixamo/Illegal Elbow Punch.fbx", false),
            ("KickFront", "Salvo/front_kick.fbx", false),
            ("HitBody", "Salvo/hit_react_body.fbx", false),
            ("HitHeadLight", "EngineMixamo/Light Hit To Head.fbx", false),
            ("HitHeavy", "EngineMixamo/Head Hit.fbx", false),
            ("HitHeadHeavy", "EngineMixamo/Head Hit.fbx", false),
            ("HitStaggerBack", "Salvo/stagger_backward.fbx", false),
            ("HitStunned", "EngineMixamo/Stunned.fbx", true),
            ("KnockdownFall", "Salvo/knockdown_fall.fbx", false),
            ("GetUpFloor", "Salvo/get_up_from_floor.fbx", false),
            ("BlockCenter", "EngineMixamo/Center Block.fbx", true),
            ("Death", "EngineMixamo/Dying.fbx", false),
            ("Dodge", "Salvo/dodge_back.fbx", false),
            ("DialogueGesture", "Salvo/talk_animate_hands.fbx", true),
            ("GuitarPlaying", "EngineMixamo/Guitar Playing.fbx", true),
            ("PlayingDrums", "EngineMixamo/Playing Drums.fbx", true),
            ("PunchElbow", "EngineMixamo/Illegal Elbow Punch.fbx", false),
            ("PunchUppercut", "Salvo/uppercut_right.fbx", false),
            ("DrunkIdle", "EngineMixamo/Idle2.fbx", true),
            ("DrunkWalk", "EngineMixamo/Sad Walk.fbx", true),
            ("DrunkRun", "Salvo/run_sprint.fbx", true),
            ("DrunkTurn", "EngineMixamo/Right Turn.fbx", false),
            ("MutantPunch", "MixamoM56/Mutant Punch.fbx", false),
            ("RightHook", "MixamoM56/Right Hook.fbx", false),
            ("SideKick", "MixamoM56/Side Kick.fbx", false),
            ("SideStep", "MixamoM56/Side Step.fbx", false),
        ];
        for &(tag, rel, looping) in fallback_pairs {
            if clips.contains_key(tag) {
                continue;
            }
            let resolved = engine_assets::player_clips::resolve_clip_source(&content_dir, Path::new(rel))
                .ok()
                .filter(|p| p.is_file())
                .or_else(|| {
                    let direct = project_dir.join("assets/animations/mixamo").join(
                        rel.strip_prefix("EngineMixamo/").unwrap_or(rel),
                    );
                    direct.is_file().then_some(direct)
                })
                .or_else(|| {
                    let repo_fbx = PathBuf::from("assets/animations/mixamo")
                        .join(rel.strip_prefix("EngineMixamo/").unwrap_or(rel));
                    repo_fbx.is_file().then_some(repo_fbx)
                });
            if let Some(fbx_path) = resolved {
                if let Ok((_, mut clip, rep)) = engine_assets::fbx_binary_anim::import_binary_fbx_animation(
                    &fbx_path,
                    Some(tag),
                    Some(&skeleton),
                ) {
                    if rep.retargeted_tracks > 0 && clip.duration > 0.01 {
                        clip.name = tag.to_string();
                        clip.looping = looping;
                        clips.insert(tag.to_string(), clip);
                    }
                }
            }
        }
        // A random action or walking cycle is not a stationary pose.
        if !clips.contains_key("Idle") {
            let Some(mut idle) = clips.get("IdleRelaxed").cloned() else {
                ctx.logger.error("SkeletalNpcFleet", format!("{slug}: no usable Idle or IdleRelaxed clip"));
                return None;
            };
            ctx.logger.warn("SkeletalNpcFleet", format!("{slug}: Idle unavailable, using IdleRelaxed"));
            idle.name = "Idle".into();
            idle.looping = true;
            clips.insert("Idle".into(), idle);
        }
        if !clips.contains_key("Run") {
            if let Some(mut walk_copy) = clips.get("Walk").cloned() {
                walk_copy.name = "Run".into();
                walk_copy.looping = true;
                clips.insert("Run".into(), walk_copy);
            }
        }

        for (tag, clip) in &mut clips {
            engine_animation::wrist::prepare_locomotion(&skeleton, tag, clip);
        }
        ctx.logger.info(
            "SkeletalNpcFleet",
            format!(
                "Cached template '{}' ({} bones, {} meshes, {} clips, rawH={:.2}m, smooth={passes})",
                slug,
                skeleton.bones.len(),
                parts.len(),
                clips.len(),
                raw_height_m
            ),
        );
        let natural_walk_speed = clips
            .get("Walk")
            .and_then(|c| {
                engine_animation::root_motion::compute_clip_natural_stride_speed(
                    &skeleton,
                    c,
                    1.0,
                )
            })
            .unwrap_or(1.50);
        let natural_run_speed = clips
            .get("Run")
            .and_then(|c| {
                engine_animation::root_motion::compute_clip_natural_stride_speed(
                    &skeleton,
                    c,
                    1.0,
                )
            })
            .unwrap_or(4.30);

        let bind_poses: Vec<BoneTransform> =
            skeleton.bones.iter().map(|b| b.local_bind_pose).collect();
        let bind_globals = skeleton.compute_global_bone_matrices(&bind_poses);
        let mut min_bind_foot_y = f32::INFINITY;
        for (bi, bone) in skeleton.bones.iter().enumerate() {
            let nl = bone.name.to_ascii_lowercase();
            if nl.contains("foot") || nl.contains("toe") || nl.contains("ankle") {
                let fy = bind_globals[bi].w_axis.y;
                if fy.is_finite() {
                    min_bind_foot_y = min_bind_foot_y.min(fy);
                }
            }
        }
        let bind_foot_clearance_m = if min_bind_foot_y.is_finite() {
            (min_bind_foot_y - min_y).clamp(0.0, 0.14)
        } else {
            0.04
        };

        self.templates.insert(
            key.clone(),
            NpcModelTemplate {
                slug,
                model_path: model_path.to_path_buf(),
                skeleton,
                parts,
                clips,
                raw_height_m,
                ground_min_y: min_y,
                bind_foot_clearance_m,
                natural_walk_speed,
                natural_run_speed,
            },
        );
        Some(key)
    }

    pub fn spawn_skeletal_npc(
        &mut self,
        inst: &NpcRuntimeInstance,
        template_key: &str,
        target_height_m: f32,
        ground_y: f32,
        ctx: &EngineContext,
    ) -> Option<EntityId> {
        let tpl = self.templates.get(template_key)?.clone();
        let rig_scale = (target_height_m / tpl.raw_height_m.max(0.25)).clamp(0.35, 2.25);

        let safe_name = format!(
            "NPC_{}_{}",
            inst.runtime_id,
            inst.def
                .display_name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                .collect::<String>()
        );
        let root_pos = Vec3::new(
            inst.position.x,
            ground_y - tpl.ground_min_y * rig_scale,
            inst.position.z,
        );
        let root_rot = Quat::from_rotation_y(inst.yaw_deg.to_radians());

        let mut world = ctx.world.write();
        let root_id = if let Some(existing_id) = world.find_by_name(&safe_name).map(|e| e.id) {
            if let Some(re) = world.get_mut(existing_id) {
                re.mesh = None;
                re.material = None;
                re.transform.position = root_pos;
                re.transform.rotation = root_rot;
                re.transform.scale = Vec3::splat(rig_scale);
                re.active = inst.alive;
            }
            existing_id
        } else {
            let mut e = Entity::new(safe_name);
            e.class_name = "SkeletalCharacterActor".into();
            e.persistent = false;
            e.tags.insert("M50DynamicActor".into());
            e.tags.insert(
                match inst.def.role {
                    NpcRole::Hostile | NpcRole::Boss => "Enemy",
                    NpcRole::Merchant => "Merchant",
                    _ => "FriendlyNPC",
                }
                .into(),
            );
            e.transform.position = root_pos;
            e.transform.rotation = root_rot;
            e.transform.scale = Vec3::splat(rig_scale);
            world.spawn(e)
        };

        let mut parts = Vec::with_capacity(tpl.parts.len());
        {
            let mut reg = ctx.asset_registry.write();
            for (p_idx, p_tpl) in tpl.parts.iter().enumerate() {
                let mesh_key = format!("SkeletalNpc_{}_Part_{}", inst.runtime_id, p_idx);
                let part_md = (*p_tpl.base_mesh).clone();
                reg.register_mutable_mesh(mesh_key.clone(), part_md);
                if world.find_by_name(&mesh_key).is_none() {
                    let mut child =
                        Entity::new(mesh_key.clone()).with_mesh(mesh_key.clone(), p_tpl.material_name.clone());
                    child.class_name = "SkeletalCharacterPart".into();
                    child.persistent = false;
                    child.parent = Some(root_id);
                    child.tags.insert("CharacterVisual".into());
                    child.tags.insert("NoCollision".into());
                    child.tags.insert("SkeletalCharacterPart".into());
                    world.spawn(child);
                }
                parts.push((mesh_key, p_tpl.base_mesh.clone()));
            }
        }
        drop(world);

        let bind_pose: Vec<BoneTransform> = tpl
            .skeleton
            .bones
            .iter()
            .map(|b| b.local_bind_pose)
            .collect();
        // Mandato 59-bis WS021 / WS037: Immediately sample deterministic Idle pose at spawn so NO NPC
        // is ever rendered in T-pose on frame 0, on the Main Menu, or on distant LOD strides!
        let init_state = if inst.runtime_id % 2 == 1 && tpl.clips.contains_key("IdleRelaxed") {
            "IdleRelaxed".to_string()
        } else if tpl.clips.contains_key("Idle") {
            "Idle".to_string()
        } else {
            tpl.clips.keys().next().cloned().unwrap_or_default()
        };
        let init_anim_time = idle_phase(inst.runtime_id, &init_state, &tpl.clips);
        let mut init_pose = bind_pose.clone();
        if let Some(clip) = tpl.clips.get(&init_state).or_else(|| tpl.clips.values().next()) {
            let t = if clip.looping && clip.duration > 0.0 {
                init_anim_time % clip.duration
            } else {
                0.0
            };
            clip.sample_pose_into(t, &tpl.skeleton, &mut init_pose);
            engine_animation::root_motion::lock_root_bone_in_place(
                &tpl.skeleton,
                &mut init_pose,
                true,
                false,
            );
            engine_animation::player_skin::preserve_limb_lengths(&tpl.skeleton, &mut init_pose);
            engine_animation::procedural_ik::apply_twist_and_anatomical_constraints(
                &tpl.skeleton,
                &mut init_pose,
            );
        }
        let skin_mats = tpl.skeleton.compute_skin_matrices(&init_pose);

        self.rigs.insert(
            inst.runtime_id,
            ActiveSkeletalNpcRig {
                npc_id: inst.runtime_id,
                template_key: template_key.to_string(),
                root_entity: root_id,
                rig_scale,
                parts,
                current_state: init_state,
                anim_time: init_anim_time,
                prev_state: None,
                prev_time: 0.0,
                blend_elapsed: 0.0,
                blend_duration: 0.16,
                attack_variant: 0,
                was_attacking: false,
                dead_elapsed: 0.0,
                smoothed_pelvis_y: 0.0,
                last_reaction_seq: 0,
                lod_counter: 0,
                skin_mats,
                pose_buf: init_pose.clone(),
                prev_pose_buf: init_pose,
            },
        );
        Some(root_id)
    }

    pub fn step_and_sync(
        &mut self,
        npcs: &DragonNpcRuntime,
        ctx: &EngineContext,
        camera_pos: Vec3,
        dt: f32,
    ) {
        let mut world = ctx.world.write();
        let mut stale_rids = Vec::new();
        for (rid, rig) in &mut self.rigs {
            let Some(inst) = npcs.active_npcs.get(rid) else {
                // Mandato 60 Addendum P0-04: Deactivate & evict streamed-out NPC rigs so unloaded
                // actors never leave frozen ghost meshes and recycled runtime IDs re-initialize cleanly!
                if let Some(re) = world.get_mut(rig.root_entity) {
                    re.active = false;
                }
                stale_rids.push(*rid);
                continue;
            };
            let Some(tpl) = self.templates.get(&rig.template_key) else {
                continue;
            };

            if let Some(re) = world.get_mut(rig.root_entity) {
                re.transform.position = Vec3::new(
                    inst.position.x,
                    inst.position.y - tpl.ground_min_y * rig.rig_scale,
                    inst.position.z,
                );
                re.transform.rotation = Quat::from_rotation_y(inst.yaw_deg.to_radians());
                re.transform.scale = Vec3::splat(rig.rig_scale);
                re.active = inst.alive || rig.dead_elapsed < 6.0;
            }

            if !inst.alive {
                rig.dead_elapsed += dt;
            } else {
                rig.dead_elapsed = 0.0;
            }

            let is_attacking = inst.alive && inst.behavior == CanonicalNpcBehavior::Attack;
            if is_attacking && !rig.was_attacking {
                rig.attack_variant = rig.attack_variant.wrapping_add(1);
            }
            rig.was_attacking = is_attacking;

            let desired_state = select_npc_clip_state(inst, rig.attack_variant, &tpl.clips);
            let new_hit_triggered = inst.reaction_seq != rig.last_reaction_seq;
            if new_hit_triggered {
                rig.last_reaction_seq = inst.reaction_seq;
            }
            if (desired_state != rig.current_state || new_hit_triggered) && tpl.clips.contains_key(desired_state) {
                rig.prev_state = Some(rig.current_state.clone());
                rig.prev_time = rig.anim_time;
                rig.current_state = desired_state.to_string();
                rig.anim_time = if new_hit_triggered {
                    0.0
                } else {
                    idle_phase(inst.runtime_id, desired_state, &tpl.clips)
                };
                rig.blend_elapsed = 0.0;
                rig.blend_duration = if new_hit_triggered || is_attacking || !inst.alive { 0.08 } else { 0.18 };
            }

            rig.lod_counter = rig.lod_counter.wrapping_add(1);
            let dist = inst.position.distance(camera_pos);
            let in_reaction = inst.hit_reaction.phase != engine_animation::combat_reactions::ReactionPhase::None;
            let stride = if dist < 18.0 || is_attacking || !inst.alive || in_reaction {
                1
            } else if dist < 38.0 {
                2
            } else if dist < 75.0 {
                5
            } else {
                12
            };

            // Advance clip timer every frame proportionally to locomotion speed vs measured stride speed (fixes NPC foot sliding WS17/WS56)
            let speed_rate = match desired_state {
                "Walk" => (inst.velocity.length() / (tpl.natural_walk_speed * rig.rig_scale).max(0.65)).clamp(0.60, 1.50),
                "Run" | "Sprint" => (inst.velocity.length() / (tpl.natural_run_speed * rig.rig_scale).max(1.80)).clamp(0.65, 1.55),
                _ => 1.0,
            };
            rig.anim_time += dt * speed_rate;
            if rig.prev_state.is_some() {
                rig.blend_elapsed += dt;
                if rig.blend_elapsed >= rig.blend_duration {
                    rig.prev_state = None;
                }
            }

            if rig.lod_counter % stride != 0 {
                continue;
            }
            let Some(clip) = tpl.clips.get(&rig.current_state).or_else(|| tpl.clips.values().next()) else {
                continue;
            };
            if is_attacking {
                let phase =
                    (1.0 - inst.behavior_timer_s / crate::dragon_npc::NPC_STRIKE_DURATION).clamp(0.0, 1.0);
                let (start, end) = match rig.current_state.as_str() {
                    "KickFront" => (0.67, 1.76),
                    "PunchJabLeft" => (0.12, 0.91),
                    "PunchHookRight" => (0.04, 0.88),
                    "HeavyAttack" => (0.12, 1.05_f32.min(clip.duration)),
                    _ => (0.0, clip.duration),
                };
                rig.anim_time = (start + (end - start) * phase).min(clip.duration);
            } else if matches!(
                inst.hit_reaction.phase,
                engine_animation::combat_reactions::ReactionPhase::GetUpSupine
                    | engine_animation::combat_reactions::ReactionPhase::GetUpProne
            ) {
                let get_up_t = (inst.hit_reaction.elapsed_s
                    / inst.hit_reaction.duration_s.max(0.1))
                .clamp(0.0, 1.0);
                rig.anim_time = get_up_t * clip.duration.max(0.0);
            }
            let sample_t = if clip.looping && clip.duration > 0.0 {
                rig.anim_time % clip.duration
            } else {
                rig.anim_time.min(clip.duration.max(0.0))
            };
            clip.sample_pose_cyclic_into(sample_t, &tpl.skeleton, &mut rig.pose_buf, 0.08);

            if let Some(ref prev_st) = rig.prev_state {
                if let Some(pclip) = tpl.clips.get(prev_st) {
                    let alpha = (rig.blend_elapsed / rig.blend_duration.max(0.01)).clamp(0.0, 1.0);
                    let pt = if pclip.looping && pclip.duration > 0.0 {
                        (rig.prev_time + rig.blend_elapsed) % pclip.duration
                    } else {
                        (rig.prev_time + rig.blend_elapsed).min(pclip.duration.max(0.0))
                    };
                    pclip.sample_pose_cyclic_into(pt, &tpl.skeleton, &mut rig.prev_pose_buf, 0.08);
                    for (dst, src) in rig.pose_buf.iter_mut().zip(rig.prev_pose_buf.iter()) {
                        *dst = src.lerp(*dst, alpha);
                    }
                }
            }

            engine_animation::root_motion::lock_root_bone_in_place(
                &tpl.skeleton,
                &mut rig.pose_buf,
                true,
                false,
            );
            // Mandato 53 Fase 1.1: Preserve exact anatomical limb lengths on ALL NPCs (eliminates
            // thigh/shin/arm stretching & compression during Mixamo/FBX crossfades!).
            engine_animation::player_skin::preserve_limb_lengths(&tpl.skeleton, &mut rig.pose_buf);

            // Apply directional/zonal physical animation spring recoil in character space onto Spine/Spine1/Head
            if inst.hit_reaction.spring_pitch_rad.abs() + inst.hit_reaction.spring_roll_rad.abs() > 0.004 {
                let mut recoil_bones = [(0usize, 0.0f32); 3];
                let mut rc = 0usize;
                for (bname, w) in [("Spine", 0.55_f32), ("Spine1", 0.45), ("Head", 0.35)] {
                    if let Some(bi) = tpl.skeleton.find_socket_bone(bname).filter(|&i| i < rig.pose_buf.len()) {
                        recoil_bones[rc] = (bi, w);
                        rc += 1;
                    }
                }
                inst.hit_reaction.apply_actor_space_recoil(
                    &tpl.skeleton,
                    &mut rig.pose_buf,
                    &recoil_bones[..rc],
                );
            }

            // Smooth ground-plant alive standing NPCs (skip while flat on ground or dead; smoothly blend back during GetUp).
            let hard_down = matches!(
                inst.hit_reaction.phase,
                engine_animation::combat_reactions::ReactionPhase::KnockdownFall
                    | engine_animation::combat_reactions::ReactionPhase::GroundedDown
                    | engine_animation::combat_reactions::ReactionPhase::Defeated
            );
            let getup_blend = if matches!(
                inst.hit_reaction.phase,
                engine_animation::combat_reactions::ReactionPhase::GetUpSupine
                    | engine_animation::combat_reactions::ReactionPhase::GetUpProne
            ) {
                (inst.hit_reaction.elapsed_s / inst.hit_reaction.duration_s.max(0.1)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if inst.alive && !hard_down {
                let globals = tpl.skeleton.compute_global_bone_matrices(&rig.pose_buf);
                let mut min_foot_y = f32::INFINITY;
                for (bi, bone) in tpl.skeleton.bones.iter().enumerate() {
                    let nl = bone.name.to_ascii_lowercase();
                    if nl.contains("foot") || nl.contains("toe") || nl.contains("ankle") {
                        let fy = globals[bi].w_axis.y;
                        if fy.is_finite() {
                            min_foot_y = min_foot_y.min(fy);
                        }
                    }
                }
                if min_foot_y.is_finite() {
                    let target_foot_y = tpl.ground_min_y + tpl.bind_foot_clearance_m;
                    let target_delta_y =
                        ((target_foot_y - min_foot_y) * getup_blend).clamp(-0.22, 0.22);
                    let interp = (dt * 16.0).clamp(0.0, 1.0);
                    rig.smoothed_pelvis_y += (target_delta_y - rig.smoothed_pelvis_y) * interp;
                    if rig.smoothed_pelvis_y.abs() > 0.004 {
                        if let Some(pelvis_idx) = engine_animation::root_motion::find_pelvis_or_root_bone(&tpl.skeleton) {
                            engine_animation::procedural_ik::apply_world_translation_offset_to_bone(
                                &tpl.skeleton,
                                &mut rig.pose_buf,
                                glam::Mat4::IDENTITY,
                                pelvis_idx,
                                Vec3::Y * rig.smoothed_pelvis_y,
                            );
                        }
                    }
                }
            } else {
                rig.smoothed_pelvis_y += (0.0 - rig.smoothed_pelvis_y) * (dt * 12.0).clamp(0.0, 1.0);
            }
            engine_animation::procedural_ik::apply_twist_and_anatomical_constraints(
                &tpl.skeleton,
                &mut rig.pose_buf,
            );
            rig.skin_mats = tpl.skeleton.compute_skin_matrices(&rig.pose_buf);
        }
        drop(world);
        for rid in stale_rids {
            self.rigs.remove(&rid);
        }
    }

    pub fn strike_contact_info(
        &self,
        id: u64,
        inst: &NpcRuntimeInstance,
        player: Vec3,
        player_yaw: f32,
    ) -> Option<NpcStrikeContact> {
        let rig = self.rigs.get(&id)?;
        let tpl = self.templates.get(&rig.template_key)?;
        let joints: &[&str] = match rig.current_state.as_str() {
            "KickFront" => &["rightfoot", "leftfoot"],
            "HeavyAttack" => &["rightforearm", "leftforearm", "righthand"],
            "PunchHookRight" => &["righthand"],
            "PunchJabLeft" => &["lefthand"],
            _ => return None,
        };
        let globals = tpl.skeleton.compute_global_bone_matrices(&rig.pose_buf);
        let rotation = Quat::from_rotation_y(inst.yaw_deg.to_radians());
        for (i, b) in tpl.skeleton.bones.iter().enumerate() {
            if !joints.iter().any(|j| b.name.to_ascii_lowercase().ends_with(j)) {
                continue;
            }
            let local = globals[i].w_axis.truncate() - Vec3::Y * tpl.ground_min_y;
            let limb_world = inst.position + rotation * (local * rig.rig_scale);
            let rel = limb_world - player;
            if (rel - Vec3::Y * rel.y.clamp(0.34, 1.56)).length() <= 0.56 {
                let hit_zone = if rel.y >= 1.32 {
                    crate::unified_combat::LocalizedHitZone::Head
                } else if rel.y >= 0.72 {
                    crate::unified_combat::LocalizedHitZone::Torso
                } else {
                    crate::unified_combat::LocalizedHitZone::Legs
                };
                let hit_direction = engine_animation::combat_reactions::compute_local_hit_direction(
                    player,
                    player_yaw,
                    limb_world,
                );
                return Some(NpcStrikeContact {
                    hit_point: limb_world,
                    hit_zone,
                    hit_direction,
                });
            }
        }
        None
    }

    pub fn strike_touches(&self, id: u64, inst: &NpcRuntimeInstance, player: Vec3) -> bool {
        self.strike_contact_info(id, inst, player, 0.0).is_some()
    }

    pub fn skin_queue_items(&self) -> impl Iterator<Item = (&str, &Arc<MeshData>, &[Mat4])> {
        self.rigs.values().flat_map(|rig| {
            let mats = rig.skin_mats.as_slice();
            rig.parts
                .iter()
                .map(move |(key, md)| (key.as_str(), md, mats))
        })
    }
}

// Entering Idle after Follow or a spawn blend must not synchronize the whole crowd.
fn idle_phase(id: u64, state: &str, clips: &HashMap<String, AnimationClip>) -> f32 {
    if matches!(state, "Idle" | "IdleRelaxed" | "CombatIdle") {
        if let Some(clip) = clips.get(state).filter(|c| c.looping && c.duration > 0.0) {
            let phase = id.wrapping_mul(0x9e3779b97f4a7c15) >> 40;
            return phase as f32 / 16777216.0 * clip.duration;
        }
    }
    0.0
}

fn select_npc_clip_state<'a>(
    inst: &NpcRuntimeInstance,
    attack_variant: u32,
    clips: &HashMap<String, AnimationClip>,
) -> &'a str {
    let has = |k: &str| clips.contains_key(k);
    match inst.behavior {
        CanonicalNpcBehavior::Dead => {
            if has("Death") { "Death" } else { "Idle" }
        }
        CanonicalNpcBehavior::Knockdown => {
            use engine_animation::combat_reactions::ReactionPhase;
            match inst.hit_reaction.phase {
                ReactionPhase::GetUpSupine | ReactionPhase::GetUpProne => {
                    if has("GetUpFloor") { "GetUpFloor" } else if has("HitBody") { "HitBody" } else { "Idle" }
                }
                _ => {
                    if has("KnockdownFall") { "KnockdownFall" } else if has("Death") { "Death" } else { "Idle" }
                }
            }
        }
        CanonicalNpcBehavior::HitReaction | CanonicalNpcBehavior::Stagger => {
            use crate::unified_combat::LocalizedHitZone;
            if inst.behavior == CanonicalNpcBehavior::Stagger {
                if inst.last_hit_zone == LocalizedHitZone::Head && has("HitHeadHeavy") {
                    "HitHeadHeavy"
                } else if has("HitStaggerBack") {
                    "HitStaggerBack"
                } else if has("HitHeavy") {
                    "HitHeavy"
                } else if has("HitBody") {
                    "HitBody"
                } else {
                    "Idle"
                }
            } else if inst.last_hit_zone == LocalizedHitZone::Head && has("HitHeadLight") {
                "HitHeadLight"
            } else if has("HitBody") {
                "HitBody"
            } else if has("HitHeadLight") {
                "HitHeadLight"
            } else {
                "Idle"
            }
        }
        CanonicalNpcBehavior::Attack => {
            let choices = match (inst.def.role, attack_variant % 3) {
                (NpcRole::Boss, 2) => ["HeavyAttack", "PunchHookRight", "KickFront"],
                (NpcRole::Boss, 1) => ["PunchHookRight", "HeavyAttack", "PunchJabLeft"],
                (_, 2) => ["KickFront", "PunchHookRight", "PunchJabLeft"],
                (_, 1) => ["PunchHookRight", "PunchJabLeft", "HeavyAttack"],
                _ => ["PunchJabLeft", "PunchHookRight", "KickFront"],
            };
            for c in choices {
                if has(c) {
                    return c;
                }
            }
            "Idle"
        }
        CanonicalNpcBehavior::Dodge => {
            if has("Dodge") { "Dodge" } else { "Idle" }
        }
        CanonicalNpcBehavior::Chase | CanonicalNpcBehavior::Flee | CanonicalNpcBehavior::Retreat => {
            if has("Run") {
                "Run"
            } else if has("Walk") {
                "Walk"
            } else {
                "Idle"
            }
        }
        CanonicalNpcBehavior::Patrol
        | CanonicalNpcBehavior::Wander
        | CanonicalNpcBehavior::Follow
        | CanonicalNpcBehavior::Investigate
        | CanonicalNpcBehavior::ReturnHome => {
            if inst.velocity.length() > 3.2 && has("Run") {
                "Run"
            } else if inst.velocity.length() > 0.15 && has("Walk") {
                "Walk"
            } else if has("Idle") {
                "Idle"
            } else {
                "Walk"
            }
        }
        CanonicalNpcBehavior::Talk => {
            if has("DialogueGesture") { "DialogueGesture" } else { "Idle" }
        }
        CanonicalNpcBehavior::Alert | CanonicalNpcBehavior::Guard | CanonicalNpcBehavior::Defend => {
            if matches!(inst.def.role, NpcRole::Hostile | NpcRole::Boss) && has("CombatIdle") {
                "CombatIdle"
            } else {
                "Idle"
            }
        }
        _ => {
            if inst.def.role == NpcRole::Ambient
                && (inst.runtime_id % 5 == 0)
                && has("You_Groove")
            {
                "You_Groove"
            } else if matches!(inst.def.role, NpcRole::Hostile | NpcRole::Boss)
                && inst.threat_score > 0.1
                && has("CombatIdle")
            {
                "CombatIdle"
            } else if has("Idle") {
                "Idle"
            } else {
                "IdleRelaxed"
            }
        }
    }
}

fn candidate_asset_paths(project_dir: &Path, asset_rel: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let p = Path::new(asset_rel);
    if p.is_absolute() {
        out.push(p.to_path_buf());
        return out;
    }
    out.push(project_dir.join(asset_rel));
    out.push(project_dir.join("Content").join(asset_rel));
    out.push(project_dir.join("Content/Characters").join(asset_rel));
    out.push(project_dir.join("assets").join(asset_rel));
    out.push(project_dir.join("assets/characters/remy").join(asset_rel));
    out.push(PathBuf::from(asset_rel));
    out.push(PathBuf::from("assets/characters/remy").join(asset_rel));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dragon_npc::{NpcDefinition, NpcRole, NpcSpawnConfig};
    use engine_animation::{Bone, Keyframe};

    #[test]
    fn m60_p0_streaming_unload_reload_never_produces_tpose_or_frozen_ghost() {
        let ctx = EngineContext::new();
        let mut fleet = SkeletalNpcFleet::default();
        // Build a synthetic 2-bone template where Idle rotates arm away from T-pose bind pose!
        let skel = Skeleton {
            name: "test_skel".into(),
            root_transform: Mat4::IDENTITY,
            bones: vec![
                Bone {
                    name: "Hips".into(),
                    parent: None,
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
                Bone {
                    name: "RightArm".into(),
                    parent: Some(0),
                    local_bind_pose: BoneTransform::default(),
                    inverse_bind_matrix: Mat4::IDENTITY,
                },
            ],
        };
        let idle_rot = Quat::from_rotation_z(-1.15);
        let mut tracks = HashMap::new();
        tracks.insert(
            1usize,
            vec![
                Keyframe {
                    time: 0.0,
                    transform: BoneTransform {
                        translation: Vec3::ZERO,
                        rotation: idle_rot,
                        scale: Vec3::ONE,
                    },
                },
                Keyframe {
                    time: 2.0,
                    transform: BoneTransform {
                        translation: Vec3::ZERO,
                        rotation: idle_rot,
                        scale: Vec3::ONE,
                    },
                },
            ],
        );
        let mut clips = HashMap::new();
        clips.insert(
            "Idle".to_string(),
            AnimationClip {
                name: "Idle".into(),
                duration: 2.0,
                looping: true,
                tracks,
                notifies: Vec::new(),
            },
        );
        fleet.templates.insert(
            "test_tpl".into(),
            NpcModelTemplate {
                slug: "test_tpl".into(),
                model_path: PathBuf::from("test_tpl.glb"),
                skeleton: skel,
                parts: vec![NpcPartTemplate {
                    base_mesh: Arc::new(MeshData::cube(1.0)),
                    material_name: "default".into(),
                }],
                clips,
                raw_height_m: 1.8,
                ground_min_y: 0.0,
                bind_foot_clearance_m: 0.04,
                natural_walk_speed: 1.5,
                natural_run_speed: 4.2,
            },
        );

        let mut npcs = DragonNpcRuntime::new();
        npcs.register_definition(NpcDefinition {
            persistent_id: "npc.stream_guard".into(),
            display_name: "StreamGuard".into(),
            faction_id: "Ally".into(),
            role: NpcRole::Companion,
            spawn: NpcSpawnConfig {
                spawn_position: [0.0, 0.0, 0.0],
                stream_distance_m: 25.0,
                persistent: true,
                ..Default::default()
            },
            ..Default::default()
        });
        let rid1 = npcs.spawn_from_definition("npc.stream_guard", None, None).unwrap();
        let inst1 = npcs.active_npcs[&rid1].clone();
        let root_eid = fleet
            .spawn_skeletal_npc(&inst1, "test_tpl", 1.8, 0.0, &ctx)
            .expect("spawn skeletal npc");

        let clips = &fleet.templates["test_tpl"].clips;
        assert_ne!(idle_phase(rid1, "Idle", clips), idle_phase(rid1 + 1, "Idle", clips));
        assert_eq!(idle_phase(rid1, "PunchJabLeft", clips), 0.0);
        // Frame 0 (before step_and_sync): RightArm matrix MUST already be Idle-posed, NOT Mat4::IDENTITY T-pose!
        assert_ne!(
            fleet.rigs[&rid1].skin_mats[1],
            Mat4::IDENTITY,
            "Spawned NPC must NEVER start in T-pose bind matrix"
        );

        // Stream out (viewer moves 100m away) -> step_and_sync must deactivate world entity & evict stale rig
        let (unloaded, _) = npcs.update_streaming(Vec3::new(100.0, 0.0, 100.0));
        assert_eq!(unloaded, 1);
        fleet.step_and_sync(&npcs, &ctx, Vec3::new(100.0, 0.0, 100.0), 0.016);
        assert!(!fleet.rigs.contains_key(&rid1));
        assert!(!ctx.world.read().get(root_eid).unwrap().active);

        // Stream back in (viewer returns) -> re-spawned rig gets non-T-pose Idle pose immediately!
        let (_, reloaded) = npcs.update_streaming(Vec3::ZERO);
        assert_eq!(reloaded, 1);
        let (&rid2, inst2) = npcs.active_npcs.iter().next().unwrap();
        let _ = fleet
            .spawn_skeletal_npc(inst2, "test_tpl", 1.8, 0.0, &ctx)
            .expect("respawn after stream-in");
        assert_ne!(
            fleet.rigs[&rid2].skin_mats[1],
            Mat4::IDENTITY,
            "Reloaded streamed NPC must NEVER revert to T-pose"
        );
    }
}
