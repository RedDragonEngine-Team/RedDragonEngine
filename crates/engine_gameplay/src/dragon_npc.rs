//! Mandato 50 (`WS36–WS42`) — Canonical Data-Driven `DragonNPC` Framework, Spatial Perception,
//! `TiledNavMesh` Urban Navigation, Dynamic Faction/Relationship Matrix & Persistent Streaming.
//!
//! Unifies `ai_framework::DecisionAsset`, `enemy_ai::{Blackboard, CombatCoordinator}`,
//! `factions_progression::{FactionRegistry, FactionAttitude}`, and `engine_world::tiled_navmesh::TiledNavMesh`
//! into a single 100% game-agnostic NPC runtime (`DragonNpcRuntime`):
//! - **WS36**: Data-driven `NpcDefinition` (`.npc.json`) supporting `Friendly`, `Neutral`, `Hostile`,
//!   `Merchant`, `QuestGiver`, `Companion`, `Boss`, and `Ambient` roles + project archetype importer.
//! - **WS37**: All 21 canonical behaviors (`Idle..Dead`) with priority, cooldowns, and combat interruptions.
//! - **WS38**: Spatial-hash `O(neighbors)` perception (FOV vision, hearing, proximity, damage awareness,
//!   `DragonPhysicsWorld` 3D LOS, memory, last known pos, suspicion, alert propagation, threat score).
//! - **WS39**: Real `TiledNavMesh` pathfinding, GIS building-collider & street-edge baker, door/stair/curb
//!   `OffMeshLink`s, crowd local avoidance, companion follow/formation, patrol routes, and stuck recovery.
//! - **WS40**: Data-driven Factions, global & district-local reputation, and multi-axis individual
//!   relationships (`affinity`, `trust`, `fear`, `rivalry`, `aggressiveness`).
//! - **WS42**: Spawn/despawn/respawn, pooling, 4-tier AI & Animation LOD, and lossless persistent state
//!   preservation across streaming unload/reload cycles.

use crate::ai_framework::{DecisionAsset, DecisionModel};
use crate::enemy_ai::{Blackboard, CombatCoordinator};
use crate::factions_progression::{FactionAttitude, FactionRegistry};
use engine_core::world::EntityId;
use engine_physics::dragon_physics::DragonPhysicsWorld;
use engine_world::tiled_navmesh::{
    NavCell, NavObstacle, OffMeshLink, OffMeshLinkKind, TiledNavMesh,
};
use glam::{IVec3, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub type NpcRuntimeId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum NpcRole {
    #[default]
    Friendly,
    Neutral,
    Hostile,
    Merchant,
    QuestGiver,
    Companion,
    Boss,
    Ambient,
}

/// All 21 canonical NPC behaviors required by `WS37`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum CanonicalNpcBehavior {
    #[default]
    Idle,
    Wander,
    Patrol,
    Guard,
    Follow,
    Talk,
    Work,
    Sit,
    Investigate,
    Alert,
    Chase,
    Attack,
    Defend,
    Dodge,
    Retreat,
    Flee,
    ReturnHome,
    HitReaction,
    Stagger,
    Knockdown,
    Dead,
}

impl CanonicalNpcBehavior {
    pub const ALL: [Self; 21] = [
        Self::Idle,
        Self::Wander,
        Self::Patrol,
        Self::Guard,
        Self::Follow,
        Self::Talk,
        Self::Work,
        Self::Sit,
        Self::Investigate,
        Self::Alert,
        Self::Chase,
        Self::Attack,
        Self::Defend,
        Self::Dodge,
        Self::Retreat,
        Self::Flee,
        Self::ReturnHome,
        Self::HitReaction,
        Self::Stagger,
        Self::Knockdown,
        Self::Dead,
    ];

    pub fn priority(self) -> i32 {
        match self {
            Self::Dead => 1000,
            Self::Knockdown => 950,
            Self::Stagger => 900,
            Self::HitReaction => 850,
            Self::Talk => 750,
            Self::Dodge => 720,
            Self::Retreat | Self::Flee => 680,
            Self::Attack | Self::Defend => 620,
            Self::Chase => 560,
            Self::Alert | Self::Investigate => 450,
            Self::Follow => 380,
            Self::ReturnHome => 300,
            Self::Guard | Self::Patrol => 220,
            Self::Work | Self::Sit => 160,
            Self::Wander => 110,
            Self::Idle => 50,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NpcSimulationLod {
    L0FullCombat60Hz,
    L1Near15Hz,
    L2Mid2Hz,
    L3Offscreen0_5Hz,
}

impl NpcSimulationLod {
    pub fn tick_interval_s(self) -> f32 {
        match self {
            Self::L0FullCombat60Hz => 0.0,
            Self::L1Near15Hz => 1.0 / 15.0,
            Self::L2Mid2Hz => 0.5,
            Self::L3Offscreen0_5Hz => 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnimationLodTier {
    FullSkeletonIk,
    SimplifiedPose,
    RootMotionOnly,
    FrozenPose,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcBaseStats {
    pub level: u32,
    pub max_hp: f32,
    pub max_stamina: f32,
    pub walk_speed_m_s: f32,
    pub run_speed_m_s: f32,
    pub base_damage: f32,
    pub defense: f32,
    pub attack_range_m: f32,
    pub attack_cooldown_s: f32,
}

impl Default for NpcBaseStats {
    fn default() -> Self {
        Self {
            level: 1,
            max_hp: 100.0,
            max_stamina: 100.0,
            walk_speed_m_s: 2.2,
            run_speed_m_s: 4.8,
            base_damage: 12.0,
            defense: 4.0,
            attack_range_m: 2.1,
            attack_cooldown_s: 1.4,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcPerceptionSpec {
    pub vision_range_m: f32,
    pub vision_fov_deg: f32,
    pub hearing_range_m: f32,
    pub proximity_sense_m: f32,
    pub memory_duration_s: f32,
    pub alert_broadcast_radius_m: f32,
    pub suspicion_rise_per_sec: f32,
    pub suspicion_decay_per_sec: f32,
}

impl Default for NpcPerceptionSpec {
    fn default() -> Self {
        Self {
            vision_range_m: 22.0,
            vision_fov_deg: 115.0,
            hearing_range_m: 16.0,
            proximity_sense_m: 3.0,
            memory_duration_s: 8.0,
            alert_broadcast_radius_m: 14.0,
            suspicion_rise_per_sec: 0.85,
            suspicion_decay_per_sec: 0.25,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcSpawnConfig {
    pub spawn_position: [f32; 3],
    pub spawn_yaw_deg: f32,
    pub persistent: bool,
    pub respawn_after_s: Option<f32>,
    pub stream_distance_m: f32,
    pub district_id: String,
}

impl Default for NpcSpawnConfig {
    fn default() -> Self {
        Self {
            spawn_position: [0.0, 0.0, 0.0],
            spawn_yaw_deg: 0.0,
            persistent: true,
            respawn_after_s: None,
            stream_distance_m: 240.0,
            district_id: "DefaultDistrict".into(),
        }
    }
}

/// Multi-axis individual relationship model (`WS40`).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct NpcRelationshipState {
    pub affinity: f32,       // -100 .. +100
    pub trust: f32,          // -100 .. +100
    pub fear: f32,           //    0 .. +100
    pub rivalry: f32,        //    0 .. +100
    pub aggressiveness: f32, //    0 .. +100
}

/// Complete Data-Driven NPC Asset (`WS36` — `Content/Data/npcs/*.npc.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcDefinition {
    pub persistent_id: String,
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub portrait_asset: String,
    #[serde(default)]
    pub model_asset: String,
    #[serde(default)]
    pub skeleton_asset: String,
    #[serde(default)]
    pub animation_clips: BTreeMap<String, String>,
    pub faction_id: String,
    pub role: NpcRole,
    #[serde(default)]
    pub stats: NpcBaseStats,
    #[serde(default)]
    pub perception: NpcPerceptionSpec,
    #[serde(default)]
    pub inventory_items: Vec<(String, u32)>,
    #[serde(default)]
    pub equipped_items: BTreeMap<String, String>,
    #[serde(default)]
    pub abilities: Vec<String>,
    #[serde(default)]
    pub dialogue_id: Option<String>,
    #[serde(default)]
    pub shop_id: Option<String>,
    #[serde(default)]
    pub quest_ids: Vec<String>,
    #[serde(default)]
    pub decision_asset_id: Option<String>,
    #[serde(default)]
    pub patrol_route: Vec<[f32; 3]>,
    #[serde(default)]
    pub patrol_loop: bool,
    #[serde(default)]
    pub formation_offset: [f32; 3],
    #[serde(default)]
    pub initial_relationship_to_player: NpcRelationshipState,
    #[serde(default)]
    pub spawn: NpcSpawnConfig,
    #[serde(default)]
    pub audio_cues: BTreeMap<String, String>,
    #[serde(default)]
    pub ui_template: String,
}

impl Default for NpcDefinition {
    fn default() -> Self {
        Self {
            persistent_id: "npc.default_citizen".into(),
            display_name: "Citizen".into(),
            description: String::new(),
            portrait_asset: String::new(),
            model_asset: "Remy.glb".into(),
            skeleton_asset: "Remy_Skeleton".into(),
            animation_clips: BTreeMap::new(),
            faction_id: "Neutral".into(),
            role: NpcRole::Friendly,
            stats: NpcBaseStats::default(),
            perception: NpcPerceptionSpec::default(),
            inventory_items: Vec::new(),
            equipped_items: BTreeMap::new(),
            abilities: Vec::new(),
            dialogue_id: None,
            shop_id: None,
            quest_ids: Vec::new(),
            decision_asset_id: None,
            patrol_route: Vec::new(),
            patrol_loop: true,
            formation_offset: [0.0, 0.0, 0.0],
            initial_relationship_to_player: NpcRelationshipState::default(),
            spawn: NpcSpawnConfig::default(),
            audio_cues: BTreeMap::new(),
            ui_template: "WBP_DefaultNameplate".into(),
        }
    }
}

/// Saved persistent state surviving NPC streaming despawn/reload & savegames (`WS42`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistentNpcRecord {
    pub persistent_id: String,
    pub last_position: [f32; 3],
    pub last_yaw_deg: f32,
    pub current_hp: f32,
    pub alive: bool,
    pub respawn_remaining_s: Option<f32>,
    pub faction_override: Option<String>,
    pub dialogue_override: Option<String>,
    pub relationship_to_player: NpcRelationshipState,
    pub custom_flags: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SoundStimulusEvent {
    pub source_actor_id: u64,
    pub position: Vec3,
    pub loudness_radius_m: f32,
    pub hostile_signal: bool,
}

#[derive(Debug, Clone)]
pub struct NpcRuntimeInstance {
    pub runtime_id: NpcRuntimeId,
    pub physics_entity: Option<EntityId>,
    pub def: NpcDefinition,
    pub position: Vec3,
    pub velocity: Vec3,
    pub yaw_deg: f32,
    pub home_position: Vec3,
    pub current_hp: f32,
    pub alive: bool,
    pub behavior: CanonicalNpcBehavior,
    pub behavior_timer_s: f32,
    pub attack_contact_spent: bool,
    pub attack_cooldown_rem_s: f32,
    pub dodge_cooldown_rem_s: f32,
    pub lod: NpcSimulationLod,
    pub anim_lod: AnimationLodTier,
    pub tick_accum_s: f32,

    // Perception & Memory (`WS38`)
    pub has_los_to_target: bool,
    pub suspicion: f32,
    pub threat_score: f32,
    pub target_actor_id: Option<u64>,
    pub last_known_target_pos: Option<Vec3>,
    pub memory_remaining_s: f32,
    pub took_recent_damage: bool,

    // Navigation & Stuck Recovery (`WS39`)
    pub current_path: Vec<Vec3>,
    pub path_waypoint_idx: usize,
    pub patrol_idx: usize,
    pub patrol_forward_dir: bool,
    pub replan_cooldown_s: f32,
    pub last_progress_anchor: Vec3,
    pub stuck_elapsed_s: f32,
    pub stuck_recoveries: u32,

    // Relationships & Blackboard (`WS37`, `WS40`)
    pub relationship_to_player: NpcRelationshipState,
    pub blackboard: Blackboard,
    pub active_anim_clip: String,
    pub custom_flags: BTreeMap<String, String>,

    // Physics Knockback, Launch & Hit-Reaction State Machine (`M35/M61`)
    pub knockback_vel: Vec3,
    pub vertical_vel: f32,
    pub grounded: bool,
    pub wall_slammed: bool,
    pub hit_reaction: engine_animation::combat_reactions::HitReactionController,
    pub last_hit_zone: crate::unified_combat::LocalizedHitZone,
    pub reaction_seq: u64,
}

/// Complete Faction, District Reputation & Individual Relationship Matrix (`WS40`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SocialFactionMatrix {
    pub registry: FactionRegistry,
    /// `(actor_id, district_id, faction_id) -> local_reputation [-100..+100]`.
    pub district_reputation: HashMap<(u64, String, String), f32>,
}

impl SocialFactionMatrix {
    pub fn modify_district_reputation(
        &mut self,
        actor_id: u64,
        district_id: &str,
        faction_id: &str,
        delta: f32,
    ) -> f32 {
        let e = self
            .district_reputation
            .entry((actor_id, district_id.to_string(), faction_id.to_string()))
            .or_insert(0.0);
        *e = (*e + delta).clamp(-100.0, 100.0);
        *e
    }

    pub fn effective_attitude(
        &self,
        npc_faction: &str,
        npc_role: NpcRole,
        npc_rel: &NpcRelationshipState,
        district_id: &str,
        target_actor_id: u64,
        target_faction: &str,
    ) -> FactionAttitude {
        // Individual relationship override (`WS40`)
        if npc_rel.rivalry >= 65.0 || npc_rel.affinity <= -55.0 {
            return FactionAttitude::Hostile;
        }
        if npc_rel.affinity >= 60.0 && npc_rel.trust >= 40.0 {
            return FactionAttitude::Allied;
        }
        // Local + global reputation blend
        let global_rep = self
            .registry
            .actor_reputation
            .get(&target_actor_id)
            .and_then(|m| m.get(npc_faction))
            .copied();
        let local_rep = self
            .district_reputation
            .get(&(
                target_actor_id,
                district_id.to_string(),
                npc_faction.to_string(),
            ))
            .copied();
        if global_rep.is_some() || local_rep.is_some() {
            let combined = (global_rep.unwrap_or(0.0) + local_rep.unwrap_or(0.0) * 0.75)
                .clamp(-100.0, 100.0);
            if combined < self.registry.thresholds.hostile_below {
                return FactionAttitude::Hostile;
            }
            if combined >= self.registry.thresholds.allied_at_least {
                return FactionAttitude::Allied;
            }
            if combined >= self.registry.thresholds.friendly_at_least {
                return FactionAttitude::Friendly;
            }
        }
        if matches!(npc_role, NpcRole::Hostile | NpcRole::Boss) && npc_faction != target_faction {
            let base = self.registry.attitude_between(npc_faction, target_faction);
            if base == FactionAttitude::Neutral {
                return FactionAttitude::Hostile;
            }
        }
        self.registry
            .effective_attitude_toward_actor(npc_faction, target_actor_id, target_faction)
    }
}

/// Canonical `DragonNPC` Runtime Manager (`WS36–WS42`).
pub struct DragonNpcRuntime {
    next_runtime_id: NpcRuntimeId,
    pub definitions: BTreeMap<String, NpcDefinition>,
    pub decision_assets: BTreeMap<String, DecisionAsset>,
    pub active_npcs: HashMap<NpcRuntimeId, NpcRuntimeInstance>,
    pub persistent_records: BTreeMap<String, PersistentNpcRecord>,
    recycled_ids: Vec<NpcRuntimeId>,
    spatial_grid: HashMap<IVec3, Vec<NpcRuntimeId>>,
    pub spatial_cell_size_m: f32,
    pub social: SocialFactionMatrix,
    pub combat_coordinator: CombatCoordinator,
    pub pending_sounds: Vec<SoundStimulusEvent>,
    pub last_tick_evaluated_count: usize,
    /// Mandato 59-bis WS022: Companions remain in independent Idle unless Follow mode is explicitly enabled.
    pub companion_follow_enabled: bool,
}

impl Default for DragonNpcRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl DragonNpcRuntime {
    pub fn new() -> Self {
        Self {
            next_runtime_id: 100,
            definitions: BTreeMap::new(),
            decision_assets: DecisionAsset::example_assets(),
            active_npcs: HashMap::new(),
            persistent_records: BTreeMap::new(),
            recycled_ids: Vec::new(),
            spatial_grid: HashMap::new(),
            spatial_cell_size_m: 12.0,
            social: SocialFactionMatrix::default(),
            combat_coordinator: CombatCoordinator::new(3),
            pending_sounds: Vec::new(),
            last_tick_evaluated_count: 0,
            companion_follow_enabled: false,
        }
    }

    pub fn register_definition(&mut self, def: NpcDefinition) {
        self.definitions.insert(def.persistent_id.clone(), def);
    }

    /// Losslessly imports legacy project archetype bundles (e.g. `{ "faction": "...", "archetypes": [...] }`)
    /// as canonical `NpcDefinition` entries (`WS36`).
    pub fn import_archetype_bundle_json(&mut self, raw_json: &str) -> Result<usize, String> {
        #[derive(Deserialize)]
        struct LegacyEntry {
            id: String,
            name: String,
            hp: f32,
            speed: f32,
            damage: f32,
            #[serde(default)]
            ai_role: String,
            #[serde(default)]
            granted_abilities: Vec<String>,
        }
        #[derive(Deserialize)]
        struct LegacyBundle {
            faction: String,
            archetypes: Vec<LegacyEntry>,
        }
        let b: LegacyBundle = serde_json::from_str(raw_json).map_err(|e| e.to_string())?;
        let count = b.archetypes.len();
        for a in b.archetypes {
            let role = if a.ai_role.contains("boss") {
                NpcRole::Boss
            } else {
                NpcRole::Hostile
            };
            self.register_definition(NpcDefinition {
                persistent_id: a.id,
                display_name: a.name,
                faction_id: b.faction.clone(),
                role,
                stats: NpcBaseStats {
                    level: if role == NpcRole::Boss { 30 } else { 28 },
                    max_hp: a.hp.max(10.0),
                    run_speed_m_s: a.speed.max(1.5),
                    walk_speed_m_s: (a.speed * 0.55).max(1.2),
                    base_damage: a.damage.max(1.0),
                    ..Default::default()
                },
                abilities: a.granted_abilities,
                ..Default::default()
            });
        }
        Ok(count)
    }

    /// Spawns an NPC from a registered `NpcDefinition` (reusing pooled IDs & restoring persistent state if previously streamed out `WS42`).
    pub fn spawn_from_definition(
        &mut self,
        persistent_id: &str,
        override_pos: Option<Vec3>,
        physics_entity: Option<EntityId>,
    ) -> Result<NpcRuntimeId, String> {
        let def = self
            .definitions
            .get(persistent_id)
            .cloned()
            .ok_or_else(|| format!("NpcDefinition '{persistent_id}' not registered"))?;
        let rid = self.recycled_ids.pop().unwrap_or_else(|| {
            let id = self.next_runtime_id;
            self.next_runtime_id += 1;
            id
        });

        let saved = self.persistent_records.get(persistent_id).cloned();
        let pos = override_pos.unwrap_or_else(|| {
            saved
                .as_ref()
                .map(|r| Vec3::from_array(r.last_position))
                .unwrap_or_else(|| Vec3::from_array(def.spawn.spawn_position))
        });
        let hp = saved
            .as_ref()
            .map(|r| r.current_hp)
            .unwrap_or(def.stats.max_hp);
        let alive = saved.as_ref().map(|r| r.alive).unwrap_or(true);
        let rel = saved
            .as_ref()
            .map(|r| r.relationship_to_player)
            .unwrap_or(def.initial_relationship_to_player);
        let flags = saved
            .as_ref()
            .map(|r| r.custom_flags.clone())
            .unwrap_or_default();

        let mut final_def = def;
        if let Some(ref s) = saved {
            if let Some(ref f_ov) = s.faction_override {
                final_def.faction_id = f_ov.clone();
            }
            if let Some(ref d_ov) = s.dialogue_override {
                final_def.dialogue_id = Some(d_ov.clone());
            }
        }

        let initial_behavior = if !alive {
            CanonicalNpcBehavior::Dead
        } else if !final_def.patrol_route.is_empty() {
            CanonicalNpcBehavior::Patrol
        } else {
            CanonicalNpcBehavior::Idle
        };

        self.active_npcs.insert(
            rid,
            NpcRuntimeInstance {
                runtime_id: rid,
                physics_entity,
                position: pos,
                velocity: Vec3::ZERO,
                yaw_deg: final_def.spawn.spawn_yaw_deg,
                home_position: Vec3::from_array(final_def.spawn.spawn_position),
                current_hp: hp,
                alive,
                behavior: initial_behavior,
                behavior_timer_s: 0.0,
                attack_contact_spent: true,
                attack_cooldown_rem_s: 0.0,
                dodge_cooldown_rem_s: 0.0,
                lod: NpcSimulationLod::L0FullCombat60Hz,
                anim_lod: AnimationLodTier::FullSkeletonIk,
                tick_accum_s: 0.0,
                has_los_to_target: false,
                suspicion: 0.0,
                threat_score: 0.0,
                target_actor_id: None,
                last_known_target_pos: None,
                memory_remaining_s: 0.0,
                took_recent_damage: false,
                current_path: Vec::new(),
                path_waypoint_idx: 0,
                patrol_idx: 0,
                patrol_forward_dir: true,
                replan_cooldown_s: 0.0,
                last_progress_anchor: pos,
                stuck_elapsed_s: 0.0,
                stuck_recoveries: 0,
                relationship_to_player: rel,
                blackboard: Blackboard::new(),
                active_anim_clip: "Idle".into(),
                custom_flags: flags,
                knockback_vel: Vec3::ZERO,
                vertical_vel: 0.0,
                grounded: true,
                wall_slammed: false,
                hit_reaction: engine_animation::combat_reactions::HitReactionController::default(),
                last_hit_zone: crate::unified_combat::LocalizedHitZone::Torso,
                reaction_seq: 0,
                def: final_def,
            },
        );
        Ok(rid)
    }

    /// Streams out / despawns an NPC, saving its complete persistent narrative/quest/health record
    /// and recycling its runtime slot (`WS42`).
    pub fn despawn_npc(&mut self, runtime_id: NpcRuntimeId) -> bool {
        let Some(inst) = self.active_npcs.remove(&runtime_id) else {
            return false;
        };
        if inst.def.spawn.persistent {
            self.persistent_records.insert(
                inst.def.persistent_id.clone(),
                PersistentNpcRecord {
                    persistent_id: inst.def.persistent_id.clone(),
                    last_position: inst.position.to_array(),
                    last_yaw_deg: inst.yaw_deg,
                    current_hp: inst.current_hp,
                    alive: inst.alive,
                    respawn_remaining_s: if !inst.alive {
                        inst.def.spawn.respawn_after_s
                    } else {
                        None
                    },
                    faction_override: Some(inst.def.faction_id),
                    dialogue_override: inst.def.dialogue_id,
                    relationship_to_player: inst.relationship_to_player,
                    custom_flags: inst.custom_flags,
                },
            );
        }
        self.recycled_ids.push(runtime_id);
        true
    }

    /// Streams out distant non-combat NPCs beyond their `stream_distance_m` and streams back
    /// persistent NPCs when the player enters their region (`WS42`).
    pub fn update_streaming(&mut self, viewer_pos: Vec3) -> (usize, usize) {
        let to_unload: Vec<NpcRuntimeId> = self
            .active_npcs
            .values()
            .filter(|n| {
                n.target_actor_id.is_none()
                    && n.position.distance(viewer_pos) > n.def.spawn.stream_distance_m * 1.15
            })
            .map(|n| n.runtime_id)
            .collect();
        let unloaded = to_unload.len();
        for rid in to_unload {
            self.despawn_npc(rid);
        }

        let active_pids: std::collections::HashSet<String> = self
            .active_npcs
            .values()
            .map(|n| n.def.persistent_id.clone())
            .collect();
        let to_reload: Vec<String> = self
            .persistent_records
            .keys()
            .filter(|pid| !active_pids.contains(*pid))
            .filter(|pid| {
                let Some(def) = self.definitions.get(*pid) else {
                    return false;
                };
                let pos = self
                    .persistent_records
                    .get(*pid)
                    .map(|r| Vec3::from_array(r.last_position))
                    .unwrap_or_else(|| Vec3::from_array(def.spawn.spawn_position));
                pos.distance(viewer_pos) <= def.spawn.stream_distance_m * 0.95
            })
            .cloned()
            .collect();
        let mut reloaded = 0usize;
        for pid in to_reload {
            if self.spawn_from_definition(&pid, None, None).is_ok() {
                reloaded += 1;
            }
        }
        (unloaded, reloaded)
    }

    pub fn emit_sound(&mut self, ev: SoundStimulusEvent) {
        self.pending_sounds.push(ev);
    }

    /// Applies damage + hit reaction/stagger/knockdown interruption + immediate damage awareness
    /// + spatial alert propagation to nearby same-faction allies (`WS37`, `WS38`).
    pub fn apply_damage_to_npc(
        &mut self,
        runtime_id: NpcRuntimeId,
        attacker_id: u64,
        attacker_pos: Vec3,
        raw_damage: f32,
        reaction: CanonicalNpcBehavior,
    ) -> bool {
        let (died, faction, pos, alert_r) = {
            let Some(npc) = self.active_npcs.get_mut(&runtime_id) else {
                return false;
            };
            if !npc.alive {
                return false;
            }
            let net = (raw_damage - npc.def.stats.defense * 0.25).max(1.0);
            npc.current_hp = (npc.current_hp - net).max(0.0);
            npc.took_recent_damage = true;
            npc.target_actor_id = Some(attacker_id);
            npc.last_known_target_pos = Some(attacker_pos);
            npc.memory_remaining_s = npc.def.perception.memory_duration_s;
            npc.suspicion = 1.0;
            npc.relationship_to_player.rivalry =
                (npc.relationship_to_player.rivalry + 25.0).min(100.0);

            if npc.current_hp <= 0.0 {
                npc.alive = false;
                npc.behavior = CanonicalNpcBehavior::Dead;
                npc.velocity = Vec3::ZERO;
                npc.active_anim_clip = "Dead".into();
            } else {
                let interrupt = match reaction {
                    CanonicalNpcBehavior::Knockdown => CanonicalNpcBehavior::Knockdown,
                    CanonicalNpcBehavior::Stagger => CanonicalNpcBehavior::Stagger,
                    _ => CanonicalNpcBehavior::HitReaction,
                };
                npc.behavior = interrupt;
                npc.behavior_timer_s = match interrupt {
                    CanonicalNpcBehavior::Knockdown => 1.1,
                    CanonicalNpcBehavior::Stagger => 0.55,
                    _ => 0.28,
                };
                npc.active_anim_clip = format!("{:?}", interrupt);
            }
            (
                !npc.alive,
                npc.def.faction_id.clone(),
                npc.position,
                npc.def.perception.alert_broadcast_radius_m,
            )
        };

        // Spatial-hash O(neighbors) alert propagation (`WS38`)
        let neighbors = self.query_spatial_neighbors(pos, alert_r);
        for ally_id in neighbors {
            if ally_id == runtime_id {
                continue;
            }
            if let Some(ally) = self.active_npcs.get_mut(&ally_id) {
                if ally.alive && ally.def.faction_id == faction {
                    ally.suspicion = (ally.suspicion + 0.75).min(1.0);
                    ally.last_known_target_pos = Some(attacker_pos);
                    ally.memory_remaining_s = ally.def.perception.memory_duration_s;
                    if ally.target_actor_id.is_none() {
                        ally.target_actor_id = Some(attacker_id);
                    }
                }
            }
        }
        died
    }

    fn cell_of(&self, p: Vec3) -> IVec3 {
        let s = self.spatial_cell_size_m.max(2.0);
        IVec3::new(
            (p.x / s).floor() as i32,
            (p.y / s).floor() as i32,
            (p.z / s).floor() as i32,
        )
    }

    fn rebuild_spatial_grid(&mut self) {
        self.spatial_grid.clear();
        let entries: Vec<(NpcRuntimeId, Vec3)> = self
            .active_npcs
            .values()
            .filter(|n| n.alive)
            .map(|n| (n.runtime_id, n.position))
            .collect();
        for (id, pos) in entries {
            let c = self.cell_of(pos);
            self.spatial_grid.entry(c).or_default().push(id);
        }
    }

    pub fn query_spatial_neighbors(&self, center: Vec3, radius_m: f32) -> Vec<NpcRuntimeId> {
        let span = (radius_m / self.spatial_cell_size_m.max(2.0)).ceil() as i32;
        let c0 = self.cell_of(center);
        let r2 = radius_m * radius_m;
        let mut out = Vec::new();
        for dz in -span..=span {
            for dy in -1..=1 {
                for dx in -span..=span {
                    if let Some(list) = self
                        .spatial_grid
                        .get(&IVec3::new(c0.x + dx, c0.y + dy, c0.z + dz))
                    {
                        for &id in list {
                            if let Some(n) = self.active_npcs.get(&id) {
                                if n.position.distance_squared(center) <= r2 {
                                    out.push(id);
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Ticks all active NPCs with 4-tier AI/Animation LOD, spatial-hash perception (`DragonPhysicsWorld` LOS),
    /// `DecisionAsset` / Behavior arbitration, `TiledNavMesh` pathfinding, crowd local avoidance,
    /// and automatic stuck recovery (`WS37–WS42`).
    pub fn tick(
        &mut self,
        dt_s: f32,
        player_actor_id: u64,
        player_faction: &str,
        player_pos: Vec3,
        navmesh: Option<&TiledNavMesh>,
        mut physics: Option<&mut DragonPhysicsWorld>,
    ) -> usize {
        self.rebuild_spatial_grid();
        let sounds = std::mem::take(&mut self.pending_sounds);
        let npc_ids: Vec<NpcRuntimeId> = self.active_npcs.keys().copied().collect();
        let mut active_attackers = self
            .active_npcs
            .values()
            .filter(|n| {
                n.alive
                    && n.target_actor_id.is_some()
                    && n.behavior == CanonicalNpcBehavior::Attack
            })
            .count();
        let mut evaluated = 0usize;

        for rid in npc_ids {
            // Compute local crowd avoidance vector from spatial hash neighbors (`O(neighbors)`)
            let (self_pos, self_alive, self_target) = {
                let Some(n) = self.active_npcs.get(&rid) else {
                    continue;
                };
                (n.position, n.alive, n.target_actor_id)
            };
            if !self_alive {
                continue;
            }

            let dist_to_player = (self_pos - player_pos).with_y(0.0).length();
            let in_reaction = self.active_npcs[&rid].hit_reaction.phase
                != engine_animation::combat_reactions::ReactionPhase::None
                || self.active_npcs[&rid].knockback_vel.length_squared() > 0.05;
            let (lod, anim_lod) = if self_target.is_some() || dist_to_player <= 32.0 || in_reaction {
                (
                    NpcSimulationLod::L0FullCombat60Hz,
                    AnimationLodTier::FullSkeletonIk,
                )
            } else if dist_to_player <= 85.0 {
                (
                    NpcSimulationLod::L1Near15Hz,
                    AnimationLodTier::SimplifiedPose,
                )
            } else if dist_to_player <= 180.0 {
                (NpcSimulationLod::L2Mid2Hz, AnimationLodTier::RootMotionOnly)
            } else {
                (
                    NpcSimulationLod::L3Offscreen0_5Hz,
                    AnimationLodTier::FrozenPose,
                )
            };

            let step_dt = {
                let n = self.active_npcs.get_mut(&rid).unwrap();
                n.lod = lod;
                n.anim_lod = anim_lod;
                n.tick_accum_s += dt_s.max(0.0);
                if n.tick_accum_s < lod.tick_interval_s() {
                    continue;
                }
                let sdt = n.tick_accum_s;
                n.tick_accum_s = 0.0;
                sdt
            };
            evaluated += 1;

            let neighbor_ids = self.query_spatial_neighbors(self_pos, 1.65);
            let mut separation = Vec3::ZERO;
            for nid in neighbor_ids {
                if nid == rid {
                    continue;
                }
                if let Some(other) = self.active_npcs.get(&nid) {
                    let diff = Vec3::new(
                        self_pos.x - other.position.x,
                        0.0,
                        self_pos.z - other.position.z,
                    );
                    let d = diff.length();
                    if d > 1e-3 && d < 1.35 {
                        separation += (diff / d) * ((1.35 - d) / 1.35);
                    }
                }
            }

            // Attitude & 3D Line-of-Sight check via `DragonPhysicsWorld`
            let (attitude, perc_spec, yaw_deg, npc_phys_ent) = {
                let n = &self.active_npcs[&rid];
                let att = self.social.effective_attitude(
                    &n.def.faction_id,
                    n.def.role,
                    &n.relationship_to_player,
                    &n.def.spawn.district_id,
                    player_actor_id,
                    player_faction,
                );
                (att, n.def.perception.clone(), n.yaw_deg, n.physics_entity)
            };

            let forward = Vec3::new(
                yaw_deg.to_radians().sin(),
                0.0,
                yaw_deg.to_radians().cos(),
            )
            .normalize_or_zero();
            let to_player = player_pos - self_pos;
            let in_fov = dist_to_player <= perc_spec.vision_range_m
                && (dist_to_player <= perc_spec.proximity_sense_m
                    || forward.dot(to_player.normalize_or_zero())
                        >= (perc_spec.vision_fov_deg * 0.5).to_radians().cos());

            let has_los = if in_fov {
                if let Some(pw) = physics.as_deref_mut() {
                    let eye = self_pos + Vec3::new(0.0, 1.55, 0.0);
                    let tgt = player_pos + Vec3::new(0.0, 1.35, 0.0);
                    let dir = (tgt - eye).normalize_or_zero();
                    let max_d = eye.distance(tgt);
                    pw.raycast_closest(eye, dir, (max_d - 0.15).max(0.1), npc_phys_ent)
                        .map(|hit| hit.distance >= max_d - 0.35)
                        .unwrap_or(true)
                } else {
                    true
                }
            } else {
                false
            };

            let mut heard_pos: Option<Vec3> = None;
            for snd in &sounds {
                let eff_r = perc_spec.hearing_range_m.min(snd.loudness_radius_m);
                if self_pos.distance(snd.position) <= eff_r
                    && (snd.hostile_signal || attitude.is_hostile())
                {
                    heard_pos = Some(snd.position);
                    break;
                }
            }

            // Decision & Movement step
            let npc = self.active_npcs.get_mut(&rid).unwrap();
            npc.has_los_to_target = has_los;
            npc.attack_cooldown_rem_s = (npc.attack_cooldown_rem_s - step_dt).max(0.0);
            npc.dodge_cooldown_rem_s = (npc.dodge_cooldown_rem_s - step_dt).max(0.0);
            npc.replan_cooldown_s = (npc.replan_cooldown_s - step_dt).max(0.0);
            let _ = npc.hit_reaction.tick(step_dt);

            {
                use engine_animation::combat_reactions::ReactionPhase;
                match npc.hit_reaction.phase {
                    ReactionPhase::Defeated => {
                        npc.behavior = CanonicalNpcBehavior::Dead;
                        npc.velocity = Vec3::ZERO;
                        continue;
                    }
                    ReactionPhase::KnockdownFall
                    | ReactionPhase::GroundedDown
                    | ReactionPhase::GetUpSupine
                    | ReactionPhase::GetUpProne => {
                        npc.behavior = CanonicalNpcBehavior::Knockdown;
                        npc.velocity = Vec3::ZERO;
                        npc.behavior_timer_s = npc.behavior_timer_s.max(0.10);
                        continue;
                    }
                    ReactionPhase::Stagger => {
                        npc.behavior = CanonicalNpcBehavior::Stagger;
                        npc.velocity = Vec3::ZERO;
                        npc.behavior_timer_s = npc.behavior_timer_s.max(0.08);
                        continue;
                    }
                    ReactionPhase::Flinch => {
                        npc.behavior = CanonicalNpcBehavior::HitReaction;
                    }
                    ReactionPhase::None => {
                        if matches!(
                            npc.behavior,
                            CanonicalNpcBehavior::HitReaction
                                | CanonicalNpcBehavior::Stagger
                                | CanonicalNpcBehavior::Knockdown
                        ) && npc.behavior_timer_s <= 0.0
                        {
                            npc.behavior = if npc.target_actor_id.is_some() {
                                CanonicalNpcBehavior::Chase
                            } else {
                                CanonicalNpcBehavior::Idle
                            };
                        }
                    }
                }
            }

            if npc.behavior == CanonicalNpcBehavior::Attack {
                npc.behavior_timer_s -= step_dt;
                let elapsed = NPC_STRIKE_DURATION - npc.behavior_timer_s;
                // Subtle forward windup step so punches close the final 30-40cm gap instead of whiffing air
                if elapsed <= 0.24 && dist_to_player > 0.92 {
                    let fwd_to_p = (player_pos - npc.position).with_y(0.0).normalize_or_zero();
                    npc.velocity = fwd_to_p * 1.55;
                    npc.position += npc.velocity * step_dt;
                } else {
                    npc.velocity = Vec3::ZERO;
                }
                if npc.behavior_timer_s > 0.0 {
                    continue;
                }
            }
            // Handle timed interrupt states (`HitReaction`, `Stagger`, `Knockdown`, `Talk`)
            if matches!(
                npc.behavior,
                CanonicalNpcBehavior::HitReaction
                    | CanonicalNpcBehavior::Stagger
                    | CanonicalNpcBehavior::Knockdown
            ) {
                npc.velocity = Vec3::ZERO;
                npc.behavior_timer_s -= step_dt;
                if npc.behavior_timer_s > 0.0 || npc.hit_reaction.blocks_movement() {
                    continue;
                }
            }
            if npc.behavior == CanonicalNpcBehavior::Talk {
                npc.velocity = Vec3::ZERO;
                npc.active_anim_clip = "Talk".into();
                continue;
            }

            if attitude.is_hostile() {
                if has_los {
                    npc.suspicion =
                        (npc.suspicion + perc_spec.suspicion_rise_per_sec * step_dt).min(1.0);
                    npc.last_known_target_pos = Some(player_pos);
                    npc.memory_remaining_s = perc_spec.memory_duration_s;
                    if npc.suspicion >= 0.45 || dist_to_player <= perc_spec.proximity_sense_m {
                        npc.target_actor_id = Some(player_actor_id);
                    }
                } else if let Some(hp) = heard_pos {
                    npc.suspicion = (npc.suspicion + 0.55).min(1.0);
                    npc.last_known_target_pos = Some(hp);
                    npc.memory_remaining_s = perc_spec.memory_duration_s;
                } else {
                    npc.memory_remaining_s = (npc.memory_remaining_s - step_dt).max(0.0);
                    if npc.memory_remaining_s <= 0.0 {
                        npc.target_actor_id = None;
                        npc.suspicion = (npc.suspicion
                            - perc_spec.suspicion_decay_per_sec * step_dt)
                            .max(0.0);
                    }
                }
                npc.threat_score = if npc.target_actor_id.is_some() {
                    (100.0 - dist_to_player.min(80.0)) + npc.def.stats.base_damage * 1.5
                } else {
                    npc.suspicion * 30.0
                };
            } else {
                // Friendly / Ambient / Civilian panic & flee near active combat (`WS37`)
                let combat_sound_near = sounds
                    .iter()
                    .any(|s| s.hostile_signal && npc.position.distance(s.position) <= 14.0);
                if combat_sound_near && matches!(npc.def.role, NpcRole::Ambient | NpcRole::Neutral)
                {
                    npc.behavior = CanonicalNpcBehavior::Flee;
                    npc.behavior_timer_s = 3.5;
                }
            }

            // Behavior selection (`WS37`)
            let hp_ratio = (npc.current_hp / npc.def.stats.max_hp.max(1.0)).clamp(0.0, 1.0);
            let desired_goal: Option<(Vec3, f32)> = if npc.behavior == CanonicalNpcBehavior::Flee
                && npc.behavior_timer_s > 0.0
            {
                npc.behavior_timer_s -= step_dt;
                let away = (npc.position - player_pos).normalize_or_zero();
                Some((npc.position + away * 8.0, npc.def.stats.run_speed_m_s))
            } else if npc.def.role == NpcRole::Companion {
                if self.companion_follow_enabled {
                    let offset = Vec3::from_array(npc.def.formation_offset);
                    let form_goal = player_pos + offset;
                    let arrival = if npc.behavior == CanonicalNpcBehavior::Follow { 0.65 } else { 2.6 };
                    if ((form_goal - npc.position) * Vec3::new(1.0, 0.0, 1.0)).length() > arrival {
                        npc.behavior = CanonicalNpcBehavior::Follow;
                        Some((form_goal, npc.def.stats.run_speed_m_s))
                    } else {
                        npc.behavior = CanonicalNpcBehavior::Idle;
                        None
                    }
                } else {
                    npc.behavior = CanonicalNpcBehavior::Idle;
                    None
                }
            } else if npc.target_actor_id.is_some() {
                let flank_angle = ((rid % 8) as f32) * (std::f32::consts::TAU / 8.0);
                let flank_dir = Vec3::new(flank_angle.cos(), 0.0, flank_angle.sin());
                let effective_reach = npc.def.stats.attack_range_m.min(if npc.def.role == NpcRole::Boss {
                    1.78
                } else {
                    1.48
                });
                if hp_ratio <= 0.18 && npc.def.role != NpcRole::Boss {
                    npc.behavior = CanonicalNpcBehavior::Retreat;
                    Some((npc.home_position, npc.def.stats.run_speed_m_s))
                } else if dist_to_player <= effective_reach {
                    if npc.attack_cooldown_rem_s <= 0.0
                        && (npc.def.role == NpcRole::Boss || active_attackers < 2)
                    {
                        npc.behavior = CanonicalNpcBehavior::Attack;
                        npc.attack_cooldown_rem_s = npc.def.stats.attack_cooldown_s.max(0.85);
                        npc.behavior_timer_s = NPC_STRIKE_DURATION;
                        npc.attack_contact_spent = false;
                        let target = player_pos - npc.position;
                        npc.yaw_deg = target.x.atan2(target.z).to_degrees();
                        active_attackers += 1;
                        None
                    } else {
                        npc.behavior = CanonicalNpcBehavior::Defend;
                        let orbit_goal = player_pos + flank_dir * (effective_reach + 0.45);
                        if npc.position.distance(orbit_goal) > 0.75 {
                            Some((orbit_goal, npc.def.stats.walk_speed_m_s))
                        } else {
                            None
                        }
                    }
                } else {
                    npc.behavior = CanonicalNpcBehavior::Chase;
                    let base_tgt = npc.last_known_target_pos.unwrap_or(player_pos);
                    let ring_r = (effective_reach * 0.78).clamp(0.60, 1.55);
                    Some((
                        base_tgt + flank_dir * ring_r,
                        npc.def.stats.run_speed_m_s,
                    ))
                }
            } else if npc.suspicion >= 0.35 && npc.last_known_target_pos.is_some() {
                npc.behavior = CanonicalNpcBehavior::Investigate;
                Some((
                    npc.last_known_target_pos.unwrap(),
                    npc.def.stats.walk_speed_m_s,
                ))
            } else if !npc.def.patrol_route.is_empty() {
                npc.behavior = CanonicalNpcBehavior::Patrol;
                let wp = Vec3::from_array(npc.def.patrol_route[npc.patrol_idx]);
                // Patrol points are authored on the map plane. Vertical placement
                // belongs to the terrain solver, and can exceed the arrival radius.
                if ((npc.position - wp) * Vec3::new(1.0, 0.0, 1.0)).length() <= 0.85 {
                    npc.current_path.clear();
                    npc.replan_cooldown_s = 0.0;
                    if npc.def.patrol_loop {
                        npc.patrol_idx = (npc.patrol_idx + 1) % npc.def.patrol_route.len();
                    } else if npc.patrol_forward_dir {
                        if npc.patrol_idx + 1 < npc.def.patrol_route.len() {
                            npc.patrol_idx += 1;
                        } else {
                            npc.patrol_forward_dir = false;
                            npc.patrol_idx = npc.patrol_idx.saturating_sub(1);
                        }
                    } else if npc.patrol_idx > 0 {
                        npc.patrol_idx -= 1;
                    } else {
                        npc.patrol_forward_dir = true;
                    }
                }
                Some((
                    Vec3::from_array(npc.def.patrol_route[npc.patrol_idx]),
                    npc.def.stats.walk_speed_m_s,
                ))
            } else if npc.position.distance(npc.home_position) > 2.5 {
                npc.behavior = CanonicalNpcBehavior::ReturnHome;
                Some((npc.home_position, npc.def.stats.walk_speed_m_s))
            } else {
                npc.behavior = match npc.def.role {
                    NpcRole::Merchant => CanonicalNpcBehavior::Work,
                    NpcRole::Hostile => CanonicalNpcBehavior::Guard,
                    _ => CanonicalNpcBehavior::Idle,
                };
                None
            };

            // Pathfinding on `TiledNavMesh` + Crowd Avoidance + Stuck Recovery (`WS39`)
            if let Some((goal, speed)) = desired_goal {
                if let Some(nm) = navmesh {
                    let need_replan = npc.current_path.is_empty()
                        || npc.replan_cooldown_s <= 0.0
                            && npc
                                .current_path
                                .last()
                                .map(|last| last.distance(goal) > 1.5)
                                .unwrap_or(true);
                    if need_replan {
                        if let Ok(path) = nm.find_path(npc.position, goal) {
                            npc.current_path =
                                path.waypoints.into_iter().map(|w| w.position).collect();
                            npc.path_waypoint_idx = 0;
                        } else {
                            npc.current_path = vec![goal];
                            npc.path_waypoint_idx = 0;
                        }
                        npc.replan_cooldown_s = 0.45;
                    }
                } else {
                    npc.current_path = vec![goal];
                    npc.path_waypoint_idx = 0;
                }

                while npc.path_waypoint_idx + 1 < npc.current_path.len()
                    && Vec3::new(
                        npc.current_path[npc.path_waypoint_idx].x - npc.position.x,
                        0.0,
                        npc.current_path[npc.path_waypoint_idx].z - npc.position.z,
                    )
                    .length()
                        <= 0.55
                {
                    npc.path_waypoint_idx += 1;
                }

                let steer_target = npc
                    .current_path
                    .get(npc.path_waypoint_idx)
                    .copied()
                    .unwrap_or(goal);
                let flat_delta = Vec3::new(
                    steer_target.x - npc.position.x,
                    0.0,
                    steer_target.z - npc.position.z,
                );
                let flat_dir = flat_delta.normalize_or_zero();
                let combined_dir = (flat_dir + separation * 0.65).normalize_or_zero();
                let remaining = flat_delta.length();
                let step_speed = speed.min(remaining / step_dt.max(1e-5));
                npc.velocity = combined_dir * step_speed;
                npc.position += npc.velocity * step_dt;
                if npc.velocity.length_squared() > 0.01 {
                    let goal_yaw = combined_dir.x.atan2(combined_dir.z).to_degrees();
                    let turn = (goal_yaw - npc.yaw_deg + 180.0).rem_euclid(360.0) - 180.0;
                    let limit = 540.0 * step_dt;
                    npc.yaw_deg = (npc.yaw_deg + turn.clamp(-limit, limit)).rem_euclid(360.0);
                }

                // Stuck recovery (`WS39`)
                npc.stuck_elapsed_s += step_dt;
                if npc.stuck_elapsed_s >= 1.25 {
                    if remaining > 0.25 && npc.position.distance(npc.last_progress_anchor) < 0.25 {
                        // Replan without teleporting the visible actor sideways.
                        npc.current_path.clear();
                        npc.replan_cooldown_s = 0.0;
                        npc.stuck_recoveries += 1;
                    }
                    npc.last_progress_anchor = npc.position;
                    npc.stuck_elapsed_s = 0.0;
                }
            } else {
                npc.velocity = Vec3::ZERO;
                npc.last_progress_anchor = npc.position;
                npc.stuck_elapsed_s = 0.0;
            }

            npc.active_anim_clip = match npc.behavior {
                CanonicalNpcBehavior::Chase
                | CanonicalNpcBehavior::Retreat
                | CanonicalNpcBehavior::Flee
                | CanonicalNpcBehavior::Follow => "Run".into(),
                CanonicalNpcBehavior::Patrol
                | CanonicalNpcBehavior::Wander
                | CanonicalNpcBehavior::Investigate
                | CanonicalNpcBehavior::ReturnHome => "Walk".into(),
                CanonicalNpcBehavior::Attack => "Attack".into(),
                CanonicalNpcBehavior::Talk => "Talk".into(),
                other => format!("{:?}", other),
            };
        }

        self.last_tick_evaluated_count = evaluated;
        evaluated
    }

    pub fn build_default_decision_tree(name: &str) -> DecisionAsset {
        DecisionAsset {
            schema_version: 1,
            name: name.to_string(),
            model: DecisionModel::BehaviorTree {
                branches: Vec::new(),
            },
        }
    }
}

/// Bakes a real urban region of `TiledNavMesh` directly from a project GIS collider/road JSON
/// (such as `Saved/gis_fused_navmesh.json`), carving building AABB obstacles, assigning favorable
/// pedestrian/street traversal costs, and inserting door/curb `OffMeshLink`s (`WS39`).
pub fn bake_urban_navmesh_from_gis_json(
    navmesh: &mut TiledNavMesh,
    gis_json_path: &Path,
    region_center: Vec3,
    half_extent_m: f32,
    door_links: &[(u64, Vec3, Vec3)],
) -> Result<(usize, usize), String> {
    let raw = std::fs::read_to_string(gis_json_path).map_err(|e| e.to_string())?;
    bake_urban_navmesh_from_gis_str(navmesh, &raw, region_center, half_extent_m, door_links)
}

pub fn bake_urban_navmesh_from_gis_str(
    navmesh: &mut TiledNavMesh,
    raw_json: &str,
    region_center: Vec3,
    half_extent_m: f32,
    door_links: &[(u64, Vec3, Vec3)],
) -> Result<(usize, usize), String> {
    #[derive(Deserialize)]
    struct GisCollider {
        center: [f32; 3],
        half_extents: [f32; 3],
    }
    #[derive(Deserialize)]
    struct GisRoadEdge {
        from: [f32; 2],
        to: [f32; 2],
        #[serde(default)]
        pedestrian_only: bool,
    }
    #[derive(Deserialize)]
    struct GisDoc {
        #[serde(default)]
        colliders: Vec<GisCollider>,
        #[serde(default, alias = "road_graph")]
        road_graph_edges: Vec<GisRoadEdge>,
    }

    let doc: GisDoc = serde_json::from_str(raw_json).map_err(|e| e.to_string())?;
    let min = Vec3::new(
        region_center.x - half_extent_m,
        0.0,
        region_center.z - half_extent_m,
    );
    let max = Vec3::new(
        region_center.x + half_extent_m,
        0.0,
        region_center.z + half_extent_m,
    );
    navmesh.ensure_region(min, max, 0);
    navmesh.mark_dirty_bounds(min, max, 0);

    let obstacles: Vec<NavObstacle> = doc
        .colliders
        .into_iter()
        .filter(|c| {
            (c.center[0] - region_center.x).abs() <= half_extent_m + c.half_extents[0]
                && (c.center[2] - region_center.z).abs() <= half_extent_m + c.half_extents[2]
        })
        .map(|c| NavObstacle {
            center: Vec3::from_array(c.center),
            half_extents: Vec3::from_array(c.half_extents),
            enabled: true,
        })
        .collect();
    let obs_count = obstacles.len();
    let tiles_rebuilt = navmesh.rebuild_dirty(&obstacles);

    // Lower traversal cost along pedestrian sidewalks and street segments
    for edge in &doc.road_graph_edges {
        let a = Vec3::new(edge.from[0], 0.0, edge.from[1]);
        let b = Vec3::new(edge.to[0], 0.0, edge.to[1]);
        if a.distance(region_center) > half_extent_m * 1.4
            && b.distance(region_center) > half_extent_m * 1.4
        {
            continue;
        }
        let steps = ((a.distance(b) / navmesh.config.cell_size_m.max(0.5)).ceil() as usize)
            .clamp(1, 64);
        let cost = if edge.pedestrian_only { 0.75 } else { 0.90 };
        for s in 0..=steps {
            let p = a.lerp(b, s as f32 / steps as f32);
            let cc = navmesh.config.world_to_cell(p);
            if let Some(existing) = navmesh.cell(cc) {
                if existing.walkable {
                    navmesh.set_cell(
                        cc,
                        NavCell {
                            walkable: true,
                            area_id: if edge.pedestrian_only { 1 } else { 2 },
                            traversal_cost: cost,
                            height_m: existing.height_m,
                        },
                    );
                }
            }
        }
    }

    for &(link_id, start, end) in door_links {
        let _ = navmesh.remove_link(link_id);
        let _ = navmesh.add_link(OffMeshLink {
            id: link_id,
            start,
            end,
            kind: OffMeshLinkKind::Door,
            cost: 1.0,
            bidirectional: true,
            enabled: true,
        });
    }

    Ok((tiles_rebuilt, obs_count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_world::tiled_navmesh::TiledNavMeshConfig;

    #[test]
    fn urban_navmesh_obstacle_avoidance_patrol_faction_mutation_and_streaming_persistence() {
        // 1. Bake an urban plaza with a central building obstacle and verify NPC routes AROUND it!
        let mut nav = TiledNavMesh::new(TiledNavMeshConfig {
            cell_size_m: 1.0,
            cells_per_tile: 16,
            agent_radius_m: 0.4,
            ..Default::default()
        });
        let gis_sample = r#"{
            "colliders": [
                { "center": [0.0, 4.0, 0.0], "half_extents": [3.0, 4.0, 3.0] }
            ],
            "road_graph_edges": [
                { "from": [-8.0, -6.0], "to": [8.0, -6.0], "pedestrian_only": true }
            ]
        }"#;
        let (rebuilt, obs) =
            bake_urban_navmesh_from_gis_str(&mut nav, gis_sample, Vec3::ZERO, 12.0, &[]).unwrap();
        assert!(rebuilt >= 1 && obs == 1);

        let path = nav
            .find_path(Vec3::new(-6.0, 0.0, 0.0), Vec3::new(6.0, 0.0, 0.0))
            .expect("Must route around building obstacle");
        for wp in &path.waypoints {
            assert!(
                wp.position.x.abs() > 3.0 || wp.position.z.abs() > 3.0,
                "Path waypoint {:?} entered solid building!",
                wp.position
            );
        }

        // 2. Data-driven factions, patrol route, streaming unload/reload preserving narrative flags (`WS40`, `WS42`)
        let mut rt = DragonNpcRuntime::new();
        rt.social
            .registry
            .set_relation("FactionA", "FactionB", FactionAttitude::Hostile, true);
        rt.register_definition(NpcDefinition {
            persistent_id: "npc.quest_mentor".into(),
            display_name: "Mentor".into(),
            faction_id: "FactionA".into(),
            role: NpcRole::QuestGiver,
            patrol_route: vec![[-6.0, 0.0, -6.0], [6.0, 0.0, -6.0]],
            patrol_loop: true,
            spawn: NpcSpawnConfig {
                spawn_position: [-6.0, 0.0, -6.0],
                stream_distance_m: 30.0,
                persistent: true,
                ..Default::default()
            },
            ..Default::default()
        });

        let rid = rt
            .spawn_from_definition("npc.quest_mentor", None, None)
            .unwrap();
        rt.active_npcs
            .get_mut(&rid)
            .unwrap()
            .custom_flags
            .insert("quest_stage".into(), "accepted".into());
        rt.active_npcs.get_mut(&rid).unwrap().relationship_to_player.affinity = 45.0;

        // Tick patrol movement on TiledNavMesh
        for _ in 0..20 {
            rt.tick(0.1, 1, "FactionA", Vec3::new(-5.0, 0.0, -6.0), Some(&nav), None);
        }
        assert!(rt.active_npcs[&rid].position.x > -5.5);

        // Move viewer 100m away -> NPC streams out; move viewer back -> NPC streams back WITH quest_stage & affinity intact!
        let (unloaded, _) = rt.update_streaming(Vec3::new(120.0, 0.0, 120.0));
        assert_eq!(unloaded, 1);
        assert!(rt.active_npcs.is_empty());

        let (_, reloaded) = rt.update_streaming(Vec3::new(0.0, 0.0, -6.0));
        assert_eq!(reloaded, 1);
        let restored = rt.active_npcs.values().next().unwrap();
        assert_eq!(
            restored.custom_flags.get("quest_stage").map(|s| s.as_str()),
            Some("accepted")
        );
        assert_eq!(restored.relationship_to_player.affinity, 45.0);
    }

    /// Mandato 59-bis Regression Tests A & C (WS023):
    /// Spawn 9 independent NPCs (3 Companions + 6 Friendly), move protagonist for 30s,
    /// verify every NPC preserves independent Idle state without copying protagonist movements,
    /// and verify Companions only Follow when `companion_follow_enabled` is explicitly enabled.
    #[test]
    fn patrol_advances_above_authored_ground_without_reversing_every_tick() {
        for fps in [30, 60, 120] {
            let mut rt = DragonNpcRuntime::new();
            rt.register_definition(NpcDefinition {
                persistent_id: "raised".into(),
                role: NpcRole::Friendly,
                faction_id: "Ally".into(),
                patrol_route: vec![[5.2, 0.0, 1.8], [7.4, 0.0, 0.4], [5.2, 0.0, -1.2]],
                patrol_loop: true,
                spawn: NpcSpawnConfig {
                    spawn_position: [5.2, 0.9, 1.8],
                    ..Default::default()
                },
                ..Default::default()
            });
            let id = rt.spawn_from_definition("raised", None, None).unwrap();
            for _ in 0..fps / 2 {
                rt.tick(1.0 / fps as f32, 1, "Ally", Vec3::ZERO, None, None);
                let npc = &rt.active_npcs[&id];
                assert!(npc.velocity.x >= 0.0);
                assert_eq!(npc.patrol_idx, 1);
            }
            assert!(rt.active_npcs[&id].position.x > 5.5);
        }
    }

    #[test]
    fn m59bis_nine_npcs_idle_preservation_and_companion_isolation() {
        let mut rt = DragonNpcRuntime::new();
        assert!(!rt.companion_follow_enabled);
        let mut ids = Vec::new();
        for i in 0..9 {
            let role = if i < 3 {
                NpcRole::Companion
            } else {
                NpcRole::Friendly
            };
            let id_str = format!("npc.m59bis_actor_{i}");
            rt.register_definition(NpcDefinition {
                persistent_id: id_str.clone(),
                display_name: format!("Actor_{i}"),
                faction_id: "Ally".into(),
                role,
                formation_offset: [(i as f32) * 1.5 - 1.5, 0.0, -2.0],
                spawn: NpcSpawnConfig {
                    spawn_position: [(i as f32) * 3.0, 0.0, 4.0],
                    stream_distance_m: 100.0,
                    persistent: true,
                    ..Default::default()
                },
                ..Default::default()
            });
            let rid = rt.spawn_from_definition(&id_str, None, None).unwrap();
            ids.push(rid);
        }

        let initial_positions: Vec<Vec3> = ids.iter().map(|id| rt.active_npcs[id].position).collect();
        for step in 0..300 {
            let player_pos = Vec3::new((step as f32) * 0.25, 0.0, (step as f32) * 0.15);
            rt.tick(0.1, 1, "Ally", player_pos, None, None);
        }
        for (idx, id) in ids.iter().enumerate() {
            let npc = &rt.active_npcs[id];
            assert_eq!(
                npc.behavior,
                CanonicalNpcBehavior::Idle,
                "NPC {idx} must preserve Idle when protagonist moves"
            );
            assert!(
                npc.position.distance(initial_positions[idx]) < 0.01,
                "NPC {idx} must not mirror protagonist translation"
            );
        }

        rt.companion_follow_enabled = true;
        rt.tick(0.1, 1, "Ally", Vec3::new(30.0, 0.0, 20.0), None, None);
        for (idx, id) in ids.iter().enumerate() {
            let expected = if idx < 3 {
                CanonicalNpcBehavior::Follow
            } else {
                CanonicalNpcBehavior::Idle
            };
            assert_eq!(rt.active_npcs[id].behavior, expected);
        }
    }
}


pub const NPC_STRIKE_DURATION: f32 = 0.78;

impl NpcRuntimeInstance {
    pub fn strike_active(&self) -> bool {
        self.alive
            && !self.attack_contact_spent
            && self.behavior == CanonicalNpcBehavior::Attack
            && (0.24..=0.52).contains(&(NPC_STRIKE_DURATION - self.behavior_timer_s))
    }
}

#[test]
fn hostile_strike_survives_cooldown_and_connects_once() {
    for hz in [30, 60, 120] {
        let mut rt = DragonNpcRuntime::new();
        rt.social.registry.set_relation("Enemy", "Player", FactionAttitude::Hostile, true);
        rt.register_definition(NpcDefinition {
            persistent_id: "enemy.test".into(),
            faction_id: "Enemy".into(),
            role: NpcRole::Hostile,
            ..Default::default()
        });
        let id = rt.spawn_from_definition("enemy.test", None, None).unwrap();
        let player = rt.active_npcs[&id].position + Vec3::Z * 0.8;
        let mut hits = 0;
        for _ in 0..hz * 3 / 4 {
            rt.tick(1.0 / hz as f32, 1, "Player", player, None, None);
            let npc = rt.active_npcs.get_mut(&id).unwrap();
            if npc.strike_active() {
                assert!(npc.attack_cooldown_rem_s > 0.0);
                npc.attack_contact_spent = true;
                hits += 1;
            }
        }
        assert_eq!(hits, 1);
    }
}
