//! Modular UE5-Style `BP_ZombieEnemy` Blueprint Class & Multi-Instance Rig Manager (`zombie_enemy.rs`).
//! - `OnceLock` parsed GLB/animation cache so spawning multiple `BP_ZombieEnemy` units is instant (< 1 ms!)
//! - Per-instance skinned mesh keys (`Zombie_<idx>_<part>`) so every unit animates & dies independently
//! - Real PBR Albedo + Normal maps (`Ch10_body`, `Ch10_body1`) with full-bright base_color
//! - Reflected `BP_ZombieEnemy` class + editable Blueprint Graph (`MaxHealth`, `WalkSpeed`, `AggroRange`, `LineTraceByChannel`)

use crate::EditorApp;
use engine_animation::horror_locomotion::{
    FlatGround, HorrorLocomotionController, LocomotionInput, LocomotionProfile,
};
use engine_animation::{
    apply_cpu_skinning, AnimStateMachine, AnimTransition, AnimationClip, Skeleton,
};
use engine_core::material::Material;
use engine_core::mesh::MeshData;
use engine_core::world::{Entity, EntityId, Transform};
use engine_core::EngineContext;
use engine_gameplay::advanced_combat::{CombatController, ComboGraphAsset, ComboInputKind};
use engine_gameplay::ai_framework::{DecisionAsset, DecisionRuntime};
use engine_gameplay::enemy_ai::{
    CombatCoordinator, EnemyAIConfig, EnemyAIController, PerceptionStimulus, StimulusKind,
};
use engine_render::vulkan_renderer::VulkanRenderer;
use engine_scripting::{BlueprintGraph, BlueprintNodeKind, BlueprintVariable, PinType};
use glam::{Quat, Vec3};
use serde_json::json;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

#[derive(Clone)]
struct CachedZombieAssets {
    meshes: Vec<MeshData>,
    materials: Vec<Material>,
    skel: Skeleton,
    clips: HashMap<String, AnimationClip>,
    rig_scale: f32,
}

static ZOMBIE_CACHE: OnceLock<Option<CachedZombieAssets>> = OnceLock::new();
static HUMANOID_ENEMY_CACHE: OnceLock<Option<CachedZombieAssets>> = OnceLock::new();

fn load_humanoid_enemy_assets_cached() -> Option<CachedZombieAssets> {
    HUMANOID_ENEMY_CACHE
        .get_or_init(|| {
            let candidates = [
                PathBuf::from("assets/characters/remy"),
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/remy"),
            ];
            let dir = candidates.into_iter().find(|d| d.join("Remy.glb").exists())?;
            let bundle = engine_assets::import_gltf(&dir.join("Remy.glb")).ok()?;
            if bundle.meshes.is_empty() || bundle.skeletons.is_empty() {
                return None;
            }
            let mut materials = Vec::new();
            for mut m in bundle.materials {
                m.shading_model = engine_core::material::MaterialShadingModel::StylizedAnime;
                m.metallic = 0.0;
                m.roughness = m.roughness.clamp(0.55, 0.88);
                materials.push(m);
            }
            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for mesh in &bundle.meshes {
                let aabb = mesh.aabb();
                min_y = min_y.min(aabb.min.y);
                max_y = max_y.max(aabb.max.y);
            }
            let rig_scale = 1.80 / (max_y - min_y).max(0.01);
            let skel = bundle.skeletons[0].clone();
            let mut clips = HashMap::new();
            for mut c in bundle.animations {
                let low = c.name.to_ascii_lowercase();
                if low.contains("idle") {
                    c.name = "ZombieIdle".into();
                    c.looping = true;
                    clips.insert("ZombieIdle".into(), c);
                } else if low.contains("walk") || low.contains("run") {
                    c.name = "ZombieWalk".into();
                    c.looping = true;
                    clips.insert("ZombieWalk".into(), c);
                } else {
                    clips.insert(c.name.clone(), c);
                }
            }
            let run_p = dir.join("FastRun.glb");
            if run_p.exists() {
                if let Ok(extra) = engine_assets::import_gltf_animations_for_skeleton(&run_p, &skel) {
                    if let Some(mut c) = extra.into_iter().next() {
                        c.name = "ZombieWalk".into();
                        c.looping = true;
                        clips.insert("ZombieWalk".into(), c);
                    }
                }
            }
            Some(CachedZombieAssets {
                meshes: bundle.meshes,
                materials,
                skel,
                clips,
                rig_scale,
            })
        })
        .clone()
}

fn load_zombie_assets_cached(dir: &Path) -> Option<CachedZombieAssets> {
    ZOMBIE_CACHE
        .get_or_init(|| {
            let glb_path = dir.join("Zombie.glb");
            if !glb_path.exists() {
                return None;
            }
            let bundle = engine_assets::import_gltf(&glb_path).ok()?;
            if bundle.meshes.is_empty() || bundle.skeletons.is_empty() {
                return None;
            }

            let mut materials = Vec::new();
            for mut m in bundle.materials {
                let safe_mat: String = m
                    .name
                    .chars()
                    .map(|c| {
                        if c.is_alphanumeric() || c == '_' || c == '-' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                let alb = dir.join(format!("Zombie_{}_Albedo.png", safe_mat));
                let norm = dir.join(format!("Zombie_{}_Normal.png", safe_mat));
                if alb.exists() {
                    m.albedo_texture = Some(alb.to_string_lossy().to_string());
                    // Ensure base_color doesn't darken or tint the real Zombie diffuse texture!
                    m.base_color = [1.0, 1.0, 1.0, 1.0];
                }
                if norm.exists() {
                    m.normal_texture = Some(norm.to_string_lossy().to_string());
                }
                materials.push(m);
            }

            let mut min_y = f32::INFINITY;
            let mut max_y = f32::NEG_INFINITY;
            for mesh in &bundle.meshes {
                let aabb = mesh.aabb();
                min_y = min_y.min(aabb.min.y);
                max_y = max_y.max(aabb.max.y);
            }
            let raw_h = (max_y - min_y).max(0.01);
            let rig_scale = 1.82 / raw_h;

            let skel = bundle.skeletons[0].clone();
            let mut clips = HashMap::new();
            for (fname, canonical, looping) in [
                ("ZombieIdle.glb", "ZombieIdle", true),
                ("ZombieWalk.glb", "ZombieWalk", true),
                ("ZombieAttack.glb", "ZombieAttack", false),
                ("ZombieDeath.glb", "ZombieDeath", false),
            ] {
                let cp = dir.join(fname);
                if cp.exists() {
                    if let Ok(extra) =
                        engine_assets::import_gltf_animations_for_skeleton(&cp, &skel)
                    {
                        if let Some(mut clip) = extra.into_iter().next() {
                            clip.name = canonical.into();
                            clip.looping = looping;
                            clips.insert(canonical.into(), clip);
                        }
                    }
                }
            }
            for c in bundle.animations {
                clips.entry(c.name.clone()).or_insert(c);
            }

            Some(CachedZombieAssets {
                meshes: bundle.meshes,
                materials,
                skel,
                clips,
                rig_scale,
            })
        })
        .clone()
}

pub(crate) struct ZombieEnemyRig {
    pub entity_id: EntityId,
    pub display_name: String,
    pub parts: Vec<(String, MeshData, String)>,
    pub skel: Skeleton,
    pub clips: HashMap<String, AnimationClip>,
    pub sm: AnimStateMachine,
    pub hp: f32,
    pub max_hp: f32,
    pub attack_damage: f32,
    pub alive: bool,
    pub attack_anim_timer: f32,
    pub death_anim_timer: f32,
    pub ai: EnemyAIController,
    /// Optional project-authored decision model evaluated after shared perception/BT facts update.
    pub decision_asset: Option<DecisionAsset>,
    pub decision_runtime: DecisionRuntime,
    pub last_decision_action: Option<String>,
    pub combat_ctrl: CombatController,
    pub loco: HorrorLocomotionController,
    pub hit_reaction: engine_animation::combat_reactions::HitReactionController,
    pub pending_stimuli: Vec<PerceptionStimulus>,
    pub universal_combatant: engine_gameplay::unified_combat::UniversalCombatant,
    pub granted_ability_ids: Vec<String>,
    pub ability_cast_cooldown_s: f32,
    pub anim_lod_cache: engine_animation::lod_scheduler::CharacterAnimLodCache,
    pub core_bone_mask: Vec<bool>,
    pub last_distance_m: f32,
    pub ragdoll: engine_physics::ragdoll::ArticulatedRagdoll,
}

fn sample_decision_curve(points: &[(f32, f32)], input: f32) -> f32 {
    let Some(first) = points.first().copied() else {
        return 0.0;
    };
    let x = if input.is_finite() { input } else { first.0 };
    if x <= first.0 {
        return first.1;
    }
    for pair in points.windows(2) {
        let (x0, y0) = pair[0];
        let (x1, y1) = pair[1];
        if x <= x1 {
            let t = if (x1 - x0).abs() <= f32::EPSILON {
                0.0
            } else {
                (x - x0) / (x1 - x0)
            };
            return y0 + (y1 - y0) * t;
        }
    }
    points.last().map(|point| point.1).unwrap_or(0.0)
}

impl ZombieEnemyRig {
    pub(crate) fn resolve_zombie_dir() -> PathBuf {
        let rel = Path::new("assets/characters/zombie");
        if rel.join("Zombie.glb").exists() {
            return rel.to_path_buf();
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(root) = exe
                .parent()
                .and_then(|p| p.parent())
                .and_then(|p| p.parent())
            {
                let candidate = root.join("assets/characters/zombie");
                if candidate.join("Zombie.glb").exists() {
                    return candidate;
                }
            }
        }
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/characters/zombie")
    }

    /// Spawns (or re-hydrates) an independent `BP_ZombieEnemy` instance with per-instance skinned meshes
    /// and real PBR Albedo + Normal textures.
    pub(crate) fn load_and_spawn(
        ctx: &EngineContext,
        renderer: Option<&mut VulkanRenderer>,
        instance_idx: usize,
        spawn_pos: Vec3,
        existing_root: Option<EntityId>,
    ) -> Option<Self> {
        let use_humanoid = existing_root
            .and_then(|eid| {
                ctx.world.read().get(eid).map(|e| {
                    !e.name.to_ascii_lowercase().contains("zombie")
                        && e.class_name != "BP_ZombieEnemy"
                })
            })
            .unwrap_or(false);
        let cached = if use_humanoid {
            load_humanoid_enemy_assets_cached().or_else(|| {
                let dir = Self::resolve_zombie_dir();
                load_zombie_assets_cached(&dir)
            })?
        } else {
            let dir = Self::resolve_zombie_dir();
            load_zombie_assets_cached(&dir)?
        };

        // Register materials & batch-upload Albedo + Normal maps onto Vulkan VRAM
        let mut pbr_batch: Vec<engine_render::vulkan_renderer::MaterialPbrBatchItem> = Vec::new();
        {
            let mut mats = ctx.materials.write();
            for m in &cached.materials {
                let alb = m.albedo_texture.as_ref().map(PathBuf::from);
                let norm = m.normal_texture.as_ref().map(PathBuf::from);
                if alb.is_some() || norm.is_some() {
                    pbr_batch.push((
                        m.name.clone(),
                        alb,
                        norm,
                        None,
                        None,
                        engine_render::vulkan_renderer::alpha_coverage_cutoff(m),
                        m.linear_color_factors,
                        m.texture_samplers,
                    ));
                }
                mats.insert(m.clone());
            }
        }
        if let Some(r) = renderer {
            if !pbr_batch.is_empty() {
                let _ = r.load_material_pbr_maps_batch(&pbr_batch);
            }
        }

        let display_name = format!("BP_ZombieEnemy_{:02}", instance_idx);
        let mut parts = Vec::new();
        for mesh in cached.meshes {
            let key = format!("Zombie_{}_{}", instance_idx, mesh.name);
            let mat_name = mesh.material_name.clone();
            ctx.insert_mutable_mesh(key.clone(), mesh.clone());
            parts.push((key, mesh, mat_name));
        }

        let idle_clip = if cached.clips.contains_key("ZombieIdle") {
            "ZombieIdle".to_string()
        } else {
            cached
                .clips
                .keys()
                .next()
                .cloned()
                .unwrap_or_else(|| "ZombieIdle".into())
        };
        let walk_clip = if cached.clips.contains_key("ZombieWalk") {
            "ZombieWalk".to_string()
        } else {
            idle_clip.clone()
        };

        let mut sm = AnimStateMachine::new("Idle");
        sm.state_clips.insert("Idle".into(), idle_clip);
        sm.state_clips.insert("Walk".into(), walk_clip);
        if cached.clips.contains_key("ZombieAttack") {
            sm.state_clips
                .insert("Attack".into(), "ZombieAttack".into());
        }
        if cached.clips.contains_key("ZombieDeath") {
            sm.state_clips.insert("Death".into(), "ZombieDeath".into());
        }
        sm.transitions.push(AnimTransition {
            from_state: "Idle".into(),
            to_state: "Walk".into(),
            condition_param: "Speed".into(),
            threshold: 0.15,
            greater_than: true,
            blend_duration: 0.25,
        });
        sm.transitions.push(AnimTransition {
            from_state: "Walk".into(),
            to_state: "Idle".into(),
            condition_param: "Speed".into(),
            threshold: 0.10,
            greater_than: false,
            blend_duration: 0.25,
        });

        let root_id = if let Some(eid) = existing_root {
            // Re-bind child mesh keys to this instance's skinned meshes, or spawn them if
            // this entity was created from a lightweight data-driven project spec.
            let mut w = ctx.world.write();
            if let Some(root) = w.get_mut(eid) {
                root.tags.insert("CharacterRoot".into());
            }
            let children: Vec<EntityId> = w
                .entities
                .values()
                .filter(|e| e.parent == Some(eid) && e.tags.iter().any(|t| t == "ZombiePart"))
                .map(|e| e.id)
                .collect();
            if children.len() != parts.len() {
                for cid in children {
                    w.entities.remove(&cid);
                }
                if let Some(root) = w.get_mut(eid) {
                    root.mesh = None;
                    root.material = None;
                    root.tags.insert("CharacterRoot".into());
                    root.transform.scale = Vec3::splat(cached.rig_scale);
                }
                for (mesh_key, _, mat_name) in &parts {
                    let mut child = Entity::new(mesh_key.clone())
                        .with_class("StaticMeshActor")
                        .with_mesh(mesh_key.clone(), mat_name.clone())
                        .with_tag("Enemy")
                        .with_tag("ZombiePart")
                        .with_tag("CharacterVisual");
                    child.parent = Some(eid);
                    w.spawn(child);
                }
            } else {
                if let Some(root) = w.get_mut(eid) {
                    root.transform.scale = Vec3::splat(cached.rig_scale);
                }
                for (cid, (mkey, _, mname)) in children.into_iter().zip(parts.iter()) {
                    if let Some(ch) = w.get_mut(cid) {
                        ch.mesh = Some(mkey.clone());
                        ch.material = Some(mname.clone());
                        ch.tags.insert("CharacterVisual".into());
                    }
                }
            }
            eid
        } else {
            let mut w = ctx.world.write();
            let rid = w.spawn(
                Entity::new(display_name.clone())
                    .with_class("BP_ZombieEnemy")
                    .with_transform(Transform {
                        position: spawn_pos,
                        rotation: Quat::IDENTITY,
                        scale: Vec3::splat(cached.rig_scale),
                    })
                    .with_tag("Enemy")
                    .with_tag("CharacterRoot")
                    .with_tag("Zombie"),
            );
            for (mesh_key, _, mat_name) in &parts {
                let mut child = Entity::new(mesh_key.clone())
                    .with_class("StaticMeshActor")
                    .with_mesh(mesh_key.clone(), mat_name.clone())
                    .with_tag("Enemy")
                    .with_tag("ZombiePart")
                    .with_tag("CharacterVisual");
                child.parent = Some(rid);
                w.spawn(child);
            }
            rid
        };

        let mut npc_tag_reg =
            engine_gameplay::foundation::GameplayTagRegistry::preset_common_gameplay_tags();
        let universal_combatant = engine_gameplay::unified_combat::UniversalCombatant::new(
            root_id.as_u128() as u64,
            display_name.clone(),
            "EnemyFaction",
            2,
            &mut npc_tag_reg,
        );
        let anim_lod_cache = engine_animation::lod_scheduler::CharacterAnimLodCache::new(
            &cached.skel,
            instance_idx as u32,
        );
        let core_bone_mask =
            engine_animation::lod_scheduler::build_core_bone_lod_mask(&cached.skel);
        let ragdoll = engine_physics::ragdoll::ArticulatedRagdoll::new_humanoid(spawn_pos, 1.82);
        let mut rig = Self {
            entity_id: root_id,
            display_name,
            parts,
            skel: cached.skel,
            clips: cached.clips,
            sm,
            hp: 100.0,
            max_hp: 100.0,
            attack_damage: 15.0,
            alive: true,
            attack_anim_timer: 0.0,
            death_anim_timer: 0.0,
            ai: EnemyAIController::new(EnemyAIConfig::melee_zombie()),
            decision_asset: None,
            decision_runtime: DecisionRuntime::default(),
            last_decision_action: None,
            combat_ctrl: CombatController::new(root_id.as_u128() as u64),
            loco: HorrorLocomotionController::new(
                LocomotionProfile::zombie_shambler(),
                spawn_pos,
                0.0,
            ),
            hit_reaction: engine_animation::combat_reactions::HitReactionController::default(),
            pending_stimuli: Vec::new(),
            universal_combatant,
            granted_ability_ids: Vec::new(),
            ability_cast_cooldown_s: 1.5,
            anim_lod_cache,
            core_bone_mask,
            last_distance_m: 0.0,
            ragdoll,
        };
        {
            let mut w = ctx.world.write();
            if let Some(ent) = w.get_mut(root_id) {
                if existing_root.is_some() && ent.components.contains_key("EnemyMaxHealth") {
                    rig.load_props_from_entity(ent);
                } else {
                    rig.sync_props_to_entity(ent);
                }
            }
        }
        rig.apply_pose_to_meshes(ctx, None, 0.0);
        Some(rig)
    }

    /// Requests a melee node from this NPC's shared combat controller using the caller's graph.
    /// The caller remains responsible for advancing the controller and resolving active hitboxes.
    pub(crate) fn request_melee_attack(
        &mut self,
        input: ComboInputKind,
        graph: &ComboGraphAsset,
    ) -> Option<String> {
        request_npc_melee_attack(&mut self.combat_ctrl, self.alive, input, graph)
    }

    /// Writes this unique Enemy instance's custom HP, Damage & AI Config onto its `Entity.components`
    /// so every enemy in the scene saves & reloads its own independent settings!
    pub(crate) fn sync_props_to_entity(&self, ent: &mut Entity) {
        ent.components
            .insert("EnemyMaxHealth".into(), json!(self.max_hp));
        ent.components
            .insert("EnemyAttackDamage".into(), json!(self.attack_damage));
        ent.components
            .insert("EnemyChaseSpeed".into(), json!(self.ai.config.chase_speed));
        ent.components
            .insert("EnemyWalkSpeed".into(), json!(self.ai.config.walk_speed));
        ent.components.insert(
            "EnemySightRadius".into(),
            json!(self.ai.config.sight_radius),
        );
        ent.components.insert(
            "EnemySightFovDeg".into(),
            json!(self.ai.config.sight_fov_deg),
        );
        ent.components.insert(
            "EnemyHearingRadius".into(),
            json!(self.ai.config.hearing_radius),
        );
        ent.components.insert(
            "EnemyAttackRange".into(),
            json!(self.ai.config.preferred_attack_range),
        );
        ent.components.insert(
            "EnemyAttackCooldown".into(),
            json!(self.ai.config.attack_cooldown),
        );
        ent.components.insert(
            "EnemyRetreatHpRatio".into(),
            json!(self.ai.config.retreat_hp_ratio),
        );
    }

    /// Hydrates this unique Enemy instance's custom HP, Damage & AI Config from `Entity.components`.
    pub(crate) fn load_props_from_entity(&mut self, ent: &Entity) {
        let get_f = |k: &str| {
            ent.components
                .get(k)
                .and_then(|v| v.as_f64())
                .map(|v| v as f32)
        };
        if let Some(v) = get_f("EnemyMaxHealth") {
            self.max_hp = v.clamp(10.0, 2000.0);
            self.hp = self.max_hp;
        }
        if let Some(v) = get_f("EnemyAttackDamage") {
            self.attack_damage = v.clamp(1.0, 200.0);
        }
        if let Some(v) = get_f("EnemyChaseSpeed") {
            self.ai.config.chase_speed = v.clamp(0.3, 12.0);
        }
        if let Some(v) = get_f("EnemyWalkSpeed") {
            self.ai.config.walk_speed = v.clamp(0.2, 8.0);
        }
        if let Some(v) = get_f("EnemySightRadius") {
            self.ai.config.sight_radius = v.clamp(2.0, 50.0);
            self.ai.config.lose_sight_radius = (self.ai.config.sight_radius + 3.5).min(60.0);
        }
        if let Some(v) = get_f("EnemySightFovDeg") {
            self.ai.config.sight_fov_deg = v.clamp(30.0, 360.0);
        }
        if let Some(v) = get_f("EnemyHearingRadius") {
            self.ai.config.hearing_radius = v.clamp(2.0, 50.0);
        }
        if let Some(v) = get_f("EnemyAttackRange") {
            self.ai.config.preferred_attack_range = v.clamp(0.8, 25.0);
        }
        if let Some(v) = get_f("EnemyAttackCooldown") {
            self.ai.config.attack_cooldown = v.clamp(0.25, 10.0);
        }
        if let Some(v) = get_f("EnemyRetreatHpRatio") {
            self.ai.config.retreat_hp_ratio = v.clamp(0.0, 0.9);
        }
    }

    fn apply_pose_to_meshes(
        &mut self,
        ctx: &EngineContext,
        mut renderer: Option<&mut VulkanRenderer>,
        dt: f32,
    ) {
        let kb_disp = self.hit_reaction.tick(dt);
        if kb_disp.length_squared() > 1e-6 {
            let mut w = ctx.world.write();
            if let Some(e) = w.get_mut(self.entity_id) {
                e.transform.position += kb_disp;
                self.loco.position = e.transform.position;
            }
        }

        // Step localized partial/full ragdoll impulses when active (§7)
        if self.ragdoll.state != engine_physics::ragdoll::RagdollState::Inactive && dt > 0.0 {
            let root = self.loco.position;
            let mut targets = [root; engine_physics::ragdoll::RagdollNodeId::COUNT];
            for (i, slot) in targets.iter_mut().enumerate() {
                *slot = root + Vec3::new(0.0, 0.10 + (i as f32) * 0.10, 0.0);
            }
            let _ = self
                .ragdoll
                .step(&targets, root.y, None, Some(self.entity_id), dt);
        }

        // 4-Tier Animation LOD & Update Rate Optimization (URO — §10):
        // Force immediate 60Hz evaluation on spawn/reset (`dt == 0.0`), active attacks, hit reactions, or death transitions.
        let force_lod0 = dt <= 0.0
            || !self.alive
            || self.attack_anim_timer > 0.0
            || self.hit_reaction.phase != engine_animation::combat_reactions::ReactionPhase::None
            || self.ragdoll.state != engine_physics::ragdoll::RagdollState::Inactive;
        let lod_cfg = engine_animation::lod_scheduler::AnimLodConfig::default();
        let eval_dt = if force_lod0 {
            self.anim_lod_cache.tier = engine_animation::lod_scheduler::AnimLodTier::Lod0Full60Hz;
            self.anim_lod_cache.evaluated_this_frame = true;
            dt
        } else {
            match self
                .anim_lod_cache
                .begin_frame(&lod_cfg, self.last_distance_m, true, false, dt)
            {
                Some(eff_dt) => eff_dt,
                None => return,
            }
        };

        let mut poses = self.sm.update(eval_dt, &self.clips, &self.skel, Some(ctx));
        // M49 Rig Safety: preserve bind-pose local translation & scale on all non-root bones
        // so retargeted FBX/GLB unit mismatches (cm vs m) never stretch fingers or limbs into spikes!
        for (bi, b) in self.skel.bones.iter().enumerate() {
            if bi > 0 && !b.name.to_ascii_lowercase().contains("hips") {
                poses[bi].translation = b.local_bind_pose.translation;
                poses[bi].scale = b.local_bind_pose.scale;
            }
        }
        if self.anim_lod_cache.tier == engine_animation::lod_scheduler::AnimLodTier::Lod2Reduced15Hz
        {
            for (bi, b) in self.skel.bones.iter().enumerate() {
                if !self.core_bone_mask.get(bi).copied().unwrap_or(true) {
                    poses[bi] = b.local_bind_pose;
                }
            }
        }
        let recoil_q = self.hit_reaction.spine_recoil_quat();
        if recoil_q.angle_between(Quat::IDENTITY) > 0.002 || self.ragdoll.global_blend > 0.02 {
            let rag_pitch = (self.ragdoll.global_blend * 0.28).clamp(0.0, 0.45);
            let extra_rag_q = Quat::from_rotation_x(rag_pitch);
            for (bi, b) in self.skel.bones.iter().enumerate() {
                let n = b.name.to_lowercase();
                if n.contains("spine") || n.contains("neck") || n.contains("head") {
                    if let Some(p) = poses.get_mut(bi) {
                        p.rotation = (p.rotation * recoil_q * extra_rag_q).normalize();
                    }
                }
            }
        }
        self.anim_lod_cache.cached_skin_matrices = self.skel.compute_skin_matrices(&poses);
        self.anim_lod_cache.curr_pose = poses;
        let skin_mats = &self.anim_lod_cache.cached_skin_matrices;
        if let Some(r) = renderer.as_mut() {
            for (mesh_key, base_mesh, _) in &self.parts {
                r.queue_skin_pose(mesh_key, base_mesh, skin_mats);
            }
        } else {
            let mut reg = ctx.asset_registry.write();
            for (mesh_key, base_mesh, _) in &self.parts {
                let skinned = apply_cpu_skinning(base_mesh, skin_mats);
                reg.register_mutable_mesh(mesh_key.clone(), skinned);
            }
        }
    }

    /// Updates Zombie via modular UE5 `EnemyAIController` (Perception Sight/Hearing/Damage ->
    /// Blackboard -> Behavior Tree + Attack Tokens + EQS Flanking), wall collision sliding,
    /// and live skeletal animation. Returns `true` if the Zombie executed a melee attack hit this frame.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update(
        &mut self,
        ctx: &EngineContext,
        renderer: Option<&mut VulkanRenderer>,
        player_id: Option<EntityId>,
        player_pos: Vec3,
        ally_positions: &[Vec3],
        obstacles: &[engine_gameplay::collision::ObstacleBox],
        coordinator: &mut CombatCoordinator,
        dt: f32,
    ) -> bool {
        if !self.alive {
            if self.death_anim_timer > 0.0 {
                self.death_anim_timer = (self.death_anim_timer - dt).max(0.0);
                self.apply_pose_to_meshes(ctx, renderer, dt);
                if self.death_anim_timer <= 0.0 {
                    // Ensure fallen body stays resting flat on the ground and never snaps back upright (§2.3)
                    let mut w = ctx.world.write();
                    if let Some(e) = w.get_mut(self.entity_id) {
                        if !self.sm.state_clips.contains_key("Death") {
                            e.transform.rotation =
                                Quat::from_rotation_y(
                                    self.loco.turn_solver.root_yaw_deg.to_radians(),
                                ) * Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
                            e.transform.position.y = 0.16;
                        }
                    }
                }
            }
            return false;
        }
        let (self_pos, self_fwd, is_active) = {
            let w = ctx.world.read();
            match w.get(self.entity_id) {
                // Mixamo Zombie rig faces +Z locally (`rotation * Vec3::Z`)
                Some(e) => (
                    e.transform.position,
                    (e.transform.rotation * Vec3::Z).normalize_or_zero(),
                    e.active,
                ),
                None => return false,
            }
        };
        if !is_active {
            return false;
        }
        self.last_distance_m = self_pos.distance(player_pos);
        let stimuli = std::mem::take(&mut self.pending_stimuli);
        let mut cmd = self.ai.tick(
            dt,
            self.entity_id,
            self_pos,
            self_fwd,
            (self.hp / self.max_hp.max(1.0)).clamp(0.0, 1.0),
            player_id,
            Some(player_pos),
            ally_positions,
            &stimuli,
            coordinator,
        );

        // Project-authored DecisionAssets share the live controller's perception
        // facts, then adapt only actions with a concrete executor in this runtime.
        if let Some(asset) = self.decision_asset.as_ref() {
            let blackboard = &self.ai.blackboard;
            let low_health = self.hp / self.max_hp.max(1.0) <= 0.25;
            let has_line_of_sight = blackboard
                .get_bool(engine_gameplay::enemy_ai::blackboard::bb_keys::HAS_LINE_OF_SIGHT);
            let last_known = blackboard
                .get_vec3(engine_gameplay::enemy_ai::blackboard::bb_keys::LAST_KNOWN_LOCATION);
            let threat_known = last_known.is_some();
            let heard_noise = !has_line_of_sight
                && blackboard
                    .get_float(engine_gameplay::enemy_ai::blackboard::bb_keys::THREAT_SCORE)
                    > 0.0;
            let mut player_delta = player_pos - self_pos;
            player_delta.y = 0.0;
            let distance_to_player = player_delta.length();
            let in_range = distance_to_player <= self.ai.config.preferred_attack_range + 0.35;
            let utility_input = if low_health {
                1.0 - (self.hp / self.max_hp.max(1.0)).clamp(0.0, 1.0)
            } else if has_line_of_sight {
                (1.0 - distance_to_player / self.ai.config.sight_radius.max(1.0)).clamp(0.0, 1.0)
            } else if threat_known {
                0.5
            } else {
                0.0
            };
            let selected = self
                .decision_runtime
                .evaluate(
                    asset,
                    |name| match name {
                        "low_health" => low_health,
                        "threat_known" => threat_known,
                        "has_line_of_sight" => has_line_of_sight,
                        "heard_noise" => heard_noise,
                        "in_range" => in_range,
                        _ => false,
                    },
                    |curve| sample_decision_curve(curve, utility_input),
                )
                .ok()
                .flatten()
                .map(|choice| choice.action_id);
            self.last_decision_action = selected.clone();
            if let Some(action) = selected.as_deref() {
                match action {
                    "close_distance" => {
                        cmd.move_target = Some(player_pos);
                        cmd.move_speed = self.ai.config.chase_speed;
                    }
                    "investigate_last_known_location"
                    | "investigate_noise"
                    | "move_to_last_known_location"
                    | "flank_last_known_location"
                    | "rally_at_noise" => {
                        if let Some(location) = last_known {
                            cmd.move_target = Some(location);
                            cmd.move_speed = self.ai.config.walk_speed;
                        }
                    }
                    "reposition"
                    | "disengage_and_circle"
                    | "fallback_and_rally"
                    | "rally_and_reposition" => {
                        let mut away = self_pos - player_pos;
                        away.y = 0.0;
                        if away.length_squared() <= 1e-4 {
                            away = Vec3::X;
                        }
                        cmd.move_target = Some(self_pos + away.normalize_or_zero() * 4.0);
                        cmd.move_speed = self.ai.config.chase_speed;
                    }
                    "use_granted_ability"
                    | "hit_and_run_ability"
                    | "counter_with_granted_ability" => {
                        self.ability_cast_cooldown_s = 0.0;
                    }
                    // Squad broadcasts/patrol anchors need a shared squad service or
                    // authored route, which is not yet owned by this runtime.
                    _ => {}
                }
            }
        }

        let hp_ratio = (self.hp / self.max_hp.max(1.0)).clamp(0.0, 1.0);
        // Shared Heavy Survival Horror Locomotion: wounded zombies automatically shift to severe injured limp!
        self.loco.profile = if hp_ratio < 0.45 {
            let mut p = LocomotionProfile::zombie_injured_limp();
            p.walk_speed = self.ai.config.walk_speed * 0.68;
            p.run_speed = self.ai.config.chase_speed * 0.72;
            p
        } else {
            let mut p = LocomotionProfile::zombie_shambler();
            p.walk_speed = self.ai.config.walk_speed;
            p.run_speed = self.ai.config.chase_speed;
            p
        };

        let mut anim_speed = 0.0_f32;
        {
            let mut w = ctx.world.write();
            if let Some(e) = w.get_mut(self.entity_id) {
                self.loco.position = e.transform.position;
                let mut loco_in = LocomotionInput {
                    move_input: Vec3::ZERO,
                    desired_facing_yaw_deg: self.loco.turn_solver.root_yaw_deg,
                    wants_run: cmd.move_speed > self.ai.config.walk_speed + 0.25,
                };
                if let Some(goal) = cmd.move_target {
                    let mut to_goal = goal - e.transform.position;
                    to_goal.y = 0.0;
                    let dist = to_goal.length();
                    if dist > 0.15 && cmd.move_speed > 0.01 {
                        let dir = to_goal / dist;
                        loco_in.move_input = dir;
                        loco_in.desired_facing_yaw_deg = dir.x.atan2(dir.z).to_degrees();
                    }
                } else if let Some(face) = cmd.face_target {
                    let mut to_f = face - e.transform.position;
                    to_f.y = 0.0;
                    if to_f.length_squared() > 0.01 {
                        let dir = to_f.normalize();
                        loco_in.desired_facing_yaw_deg = dir.x.atan2(dir.z).to_degrees();
                    }
                }
                let _ = self.loco.tick(loco_in, &FlatGround::default(), dt);
                let col = engine_gameplay::collision::CharacterCollider::default()
                    .resolve(self.loco.position, obstacles);
                self.loco.position = col.position;
                e.transform.position = col.position;
                e.transform.rotation = self.loco.root_rotation();
                anim_speed = self.loco.velocity.length() * self.loco.warping.stride_scale.max(0.4);
            }
        }
        self.sm.set_param("Speed", anim_speed);

        if self.attack_anim_timer > 0.0 {
            self.attack_anim_timer = (self.attack_anim_timer - dt).max(0.0);
            if self.attack_anim_timer <= 0.0 && self.sm.current_state == "Attack" {
                self.sm.blend_from_state = Some("Attack".into());
                self.sm.blend_elapsed = 0.0;
                self.sm.blend_duration = 0.18;
                self.sm.current_state = if anim_speed > 0.15 {
                    "Walk".into()
                } else {
                    "Idle".into()
                };
                self.sm.current_time = 0.0;
            }
        }

        // Physical melee range sanity check: Zombie can ONLY hit Remy if actually within arm's reach!
        let real_dist = {
            let mut d = player_pos - self_pos;
            d.y = 0.0;
            d.length()
        };
        let attack_hit =
            cmd.trigger_attack && real_dist <= self.ai.config.preferred_attack_range + 0.35;
        if attack_hit && self.sm.state_clips.contains_key("Attack") {
            let atk_dur = self
                .clips
                .get("ZombieAttack")
                .map(|c| c.duration.clamp(0.45, 2.5))
                .unwrap_or(1.1);
            self.sm.blend_from_state = Some(self.sm.current_state.clone());
            self.sm.blend_elapsed = 0.0;
            self.sm.blend_duration = 0.10;
            self.sm.current_state = "Attack".into();
            self.sm.current_time = 0.0;
            self.attack_anim_timer = atk_dur;
        }

        self.apply_pose_to_meshes(ctx, renderer, dt);
        attack_hit
    }

    pub(crate) fn push_stimulus(&mut self, stim: PerceptionStimulus) {
        if self.alive {
            self.pending_stimuli.push(stim);
        }
    }

    /// Resets this Zombie back to its pristine Editor state (full HP, alive, fresh AI/Blackboard,
    /// standing `Idle` animation pose) when exiting Play-In-Editor (PIE).
    pub(crate) fn reset_for_editor(
        &mut self,
        ctx: &EngineContext,
        renderer: Option<&mut VulkanRenderer>,
    ) {
        self.hp = self.max_hp;
        self.alive = true;
        if let Some(e) = ctx.world.write().get_mut(self.entity_id) {
            e.tags.remove("Dead");
        }
        self.attack_anim_timer = 0.0;
        self.death_anim_timer = 0.0;
        self.combat_ctrl = CombatController::new(self.entity_id.as_u128() as u64);
        self.universal_combatant
            .attributes
            .set_base("MaxHealth", self.max_hp);
        self.universal_combatant
            .attributes
            .set_base("Health", self.max_hp);
        self.universal_combatant
            .attributes
            .set_base("Energy", 100.0);
        self.universal_combatant
            .attributes
            .set_base("Stamina", 100.0);
        self.universal_combatant.melee = CombatController::new(self.entity_id.as_u128() as u64);
        self.ability_cast_cooldown_s = 1.5;
        self.hit_reaction = engine_animation::combat_reactions::HitReactionController::default();
        self.ragdoll =
            engine_physics::ragdoll::ArticulatedRagdoll::new_humanoid(self.loco.position, 1.82);
        self.last_distance_m = 0.0;
        self.pending_stimuli.clear();
        self.ai = EnemyAIController::new(self.ai.config.clone());
        self.sm.current_state = "Idle".into();
        self.sm.current_time = 0.0;
        self.sm.blend_from_state = None;
        self.sm.blend_elapsed = 0.0;
        self.sm.set_param("Speed", 0.0);
        self.apply_pose_to_meshes(ctx, renderer, 0.0);
    }

    /// Lightweight idle animation preview in Editor mode (outside PIE) without moving or running AI.
    pub(crate) fn tick_editor_idle(
        &mut self,
        ctx: &EngineContext,
        renderer: Option<&mut VulkanRenderer>,
        camera: Vec3,
        dt: f32,
    ) {
        if self.alive {
            {
                let world = ctx.world.read();
                if !world
                    .get(self.entity_id)
                    .is_some_and(|entity| entity.active)
                {
                    return;
                }
                let position = world
                    .world_matrix(self.entity_id)
                    .transform_point3(Vec3::ZERO);
                self.last_distance_m = position.distance(camera);
            }
            self.sm.set_param("Speed", 0.0);
            self.apply_pose_to_meshes(ctx, renderer, dt);
        }
    }

    /// Applies pistol damage & knockback + feeds `StimulusKind::Damage` into AI Perception;
    /// releases Combat Token cleanly on death (`on_death` -> `Receive Abort AI`).
    pub(crate) fn take_damage(
        &mut self,
        ctx: &EngineContext,
        dmg: f32,
        hit_dir: Vec3,
        attacker_pos: Vec3,
        coordinator: &mut CombatCoordinator,
    ) -> (f32, bool) {
        if !self.alive {
            return (0.0, false);
        }
        self.pending_stimuli.push(PerceptionStimulus {
            kind: StimulusKind::Damage { amount: dmg },
            location: attacker_pos,
        });
        self.hp = (self.hp - dmg).max(0.0);
        self.universal_combatant
            .attributes
            .set_base("Health", self.hp);
        let died = self.hp <= 0.0;
        let _ = self.hit_reaction.apply_hit(
            self.loco.position,
            self.loco.turn_solver.root_yaw_deg.to_radians(),
            &engine_animation::combat_reactions::HitInfo {
                origin_world: attacker_pos,
                damage: dmg,
                posture_damage: dmg * 1.4,
                knockback_force: (dmg * 0.16).clamp(2.5, 10.5),
                is_critical: dmg >= 40.0,
                is_lethal: died,
            },
        );
        let mut w = ctx.world.write();
        if let Some(e) = w.get_mut(self.entity_id) {
            if dmg >= 22.0 {
                // Heavy hit interrupts active enemy attack windup (§2.4)
                self.attack_anim_timer = 0.0;
                self.combat_ctrl.interrupt_attack();
            }
            let mut kb = hit_dir;
            kb.y = 0.0;
            let kb_norm = if kb.length_squared() > 0.01 {
                kb.normalize()
            } else {
                Vec3::Z
            };
            if kb.length_squared() > 0.01 {
                let push_dist = (dmg * 0.012).clamp(0.22, 0.85);
                e.transform.position += kb_norm * push_dist;
                self.loco.position = e.transform.position;
            }
            if died {
                self.ragdoll.activate_full_ragdoll(
                    engine_physics::ragdoll::RagdollNodeId::Spine,
                    kb_norm * (dmg * 1.8).clamp(35.0, 140.0),
                    false,
                    1.0 / 60.0,
                );
            } else {
                self.ragdoll.activate_partial_limb_impact(
                    engine_physics::ragdoll::RagdollNodeId::Spine,
                    kb_norm * (dmg * 1.2).clamp(18.0, 85.0),
                    0.58,
                    1.0 / 60.0,
                );
            }
            if died {
                self.alive = false;
                self.attack_anim_timer = 0.0;
                self.combat_ctrl.trigger_death();
                e.tags.insert("Dead".into());
                self.ai.on_death(self.entity_id, coordinator);
                if self.sm.state_clips.contains_key("Death") {
                    let death_clip_key = self
                        .sm
                        .state_clips
                        .get("Death")
                        .cloned()
                        .unwrap_or_else(|| "ZombieDeath".into());
                    if let Some(c) = self.clips.get_mut(&death_clip_key) {
                        c.looping = false;
                    }
                    let death_dur = self
                        .clips
                        .get(&death_clip_key)
                        .map(|c| c.duration.clamp(0.6, 4.0))
                        .unwrap_or(2.2);
                    self.sm.blend_from_state = Some(self.sm.current_state.clone());
                    self.sm.blend_elapsed = 0.0;
                    self.sm.blend_duration = 0.12;
                    self.sm.current_state = "Death".into();
                    self.sm.current_time = 0.0;
                    self.death_anim_timer = death_dur;
                } else {
                    e.transform.rotation *= Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
                    e.transform.position.y = 0.18;
                }
            }
        }
        (self.hp, died)
    }
}

fn request_npc_melee_attack(
    controller: &mut CombatController,
    alive: bool,
    input: ComboInputKind,
    graph: &ComboGraphAsset,
) -> Option<String> {
    if !alive {
        return None;
    }
    controller.request_attack(input, graph)
}

#[cfg(test)]
mod combat_controller_tests {
    use super::*;

    #[test]
    fn npc_melee_attack_uses_shared_controller_and_respects_liveness() {
        let graph = ComboGraphAsset::preset_unarmed_brawler();
        let mut controller = CombatController::new(42);
        let stamina_before = controller.stamina;

        let node =
            request_npc_melee_attack(&mut controller, true, ComboInputKind::LightAttack, &graph);

        assert_eq!(node.as_deref(), Some("unarmed_jab"));
        assert_eq!(controller.active_node_id.as_deref(), Some("unarmed_jab"));
        assert!(controller.stamina < stamina_before);

        let active_node = controller.active_node_id.clone();
        assert_eq!(
            request_npc_melee_attack(&mut controller, false, ComboInputKind::HeavyAttack, &graph,),
            None,
        );
        assert_eq!(controller.active_node_id, active_node);
    }
}

impl EditorApp {
    /// Builds the reusable UE5-style `BP_ZombieEnemy` Blueprint Graph (editable in Blueprint Editor).
    pub(crate) fn make_zombie_enemy_blueprint() -> BlueprintGraph {
        let mut bp = BlueprintGraph::new("BP_ZombieEnemy");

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
            "MaxHealth",
            PinType::Float,
            json!(100.0),
            "Combat",
            "Zombie max HP before elimination",
        );
        add_var(
            "WalkSpeed",
            PinType::Float,
            json!(1.15),
            "AI Movement",
            "Chase walk speed (m/s)",
        );
        add_var(
            "AggroRange",
            PinType::Float,
            json!(11.0),
            "AI Perception",
            "Distance at which Zombie detects player",
        );
        add_var(
            "LastSeenActor",
            PinType::String,
            json!("None"),
            "AI Perception",
            "Result of LineTraceByChannel",
        );

        bp.add_comment(
            "Zombie Initialization & AI Sight Raycast",
            [20.0, 20.0],
            [780.0, 220.0],
            [164, 58, 66],
        );
        let n_begin = bp.add_node(
            "Event BeginPlay",
            [45.0, 75.0],
            BlueprintNodeKind::EventBeginPlay,
        );
        let n_log = bp.add_node(
            "Print Zombie Ready",
            [260.0, 75.0],
            BlueprintNodeKind::PrintLog {
                message: "[BP_ZombieEnemy] AI Initialized (Idle/Walk)".into(),
            },
        );
        let n_trace = bp.add_node(
            "Line Trace Sight",
            [505.0, 75.0],
            BlueprintNodeKind::LineTraceByChannel {
                origin_entity: "BP_ZombieEnemy_01".into(),
                distance: 11.0,
                out_hit_actor_var: "LastSeenActor".into(),
                out_hit_distance_var: "AggroRange".into(),
                log_hit: true,
                trace_channel: "Visibility".into(),
                trace_complex: false,
                ignore_self: true,
                ignore_actors: String::new(),
                draw_debug: "None".into(),
                debug_duration: 1.5,
            },
        );
        bp.connect(n_begin, "exec_out", n_log, "exec_in");
        bp.connect(n_log, "exec_out", n_trace, "exec_in");
        bp
    }

    /// Registers `BP_ZombieEnemy` as both a reflected UE5 Class (subclass of `Character`) and a Blueprint Graph.
    pub(crate) fn install_zombie_enemy_blueprint(&mut self) {
        {
            let mut reg = self.ctx.classes.write();
            if reg.get("BP_ZombieEnemy").is_none() {
                let mut cls = engine_core::actor_class::ClassDef::new(
                    "BP_ZombieEnemy",
                    Some("Character"),
                    engine_core::actor_class::ClassCategory::Custom,
                    "Reusable Survival Horror Zombie Enemy (Skeletal Mesh, ZombieIdle/ZombieWalk AI, HP & Raycast hit)",
                );
                cls.icon = "ZB".into();
                cls.color = [184, 58, 66];
                cls.blueprint_name = Some("BP_ZombieEnemy".into());
                cls.folder = "Blueprints".into();
                cls.default_components = vec![
                    "CapsuleComponent".into(),
                    "SkeletalMeshComponent (Zombie)".into(),
                    "AIController (Chase)".into(),
                ];
                reg.register(cls);
            }
        }
        {
            let mut bps = self.blueprints.write();
            if !bps.graphs.contains_key("BP_ZombieEnemy") {
                let bp = Self::make_zombie_enemy_blueprint();
                bps.graphs.insert("BP_ZombieEnemy".into(), bp);
                bps.enabled.insert("BP_ZombieEnemy".into(), true);
            }
        }
    }

    /// Spawns a new independent `BP_ZombieEnemy` instance at `pos` (reusable across the entire level!).
    pub(crate) fn spawn_zombie_enemy_at(&mut self, pos: Vec3) -> Option<EntityId> {
        self.install_zombie_enemy_blueprint();
        let next_idx = self.zombie_enemies.len() + 1;
        let rig =
            ZombieEnemyRig::load_and_spawn(&self.ctx, self.renderer.as_mut(), next_idx, pos, None)?;
        let eid = rig.entity_id;
        self.zombie_enemies.push(rig);
        self.show_toast(format!(
            "Spawned BP_ZombieEnemy_{:02} at ({:.1}, {:.1}, {:.1})",
            next_idx, pos.x, pos.y, pos.z
        ));
        Some(eid)
    }
}
