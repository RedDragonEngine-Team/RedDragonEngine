//! UE5-Style Map Travel (`OpenLevel`) & Dynamic Level Streaming / World Partition (`engine_core::level_streaming`).
//! Features:
//! - Queued `OpenLevelRequest` (with `PlayerStartTag`, cinematic `FadeBlack` duration, and guaranteed `GlobalGameInstance` persistence)
//! - Multi-SubLevel Streaming (`DistanceBased` with hysteresis, `VolumeTrigger` AABB, `BlueprintManual`, `AlwaysLoaded`)
//! - Exact `EntityId` ownership tracking per sub-level so `unload_sublevel` cleanly removes ONLY streamed entities
//!   without touching the Persistent Level, Player, or `GlobalGameInstance`!
//! - Recursive `.scene.json` level discovery across all `Content/` subfolders.

use crate::world::{EntityId, World};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StreamingMethod {
    /// Streams in when player is within `load_radius_m` and unloads beyond `unload_radius_m` (anti-thrashing hysteresis).
    #[default]
    DistanceBased,
    /// Streams in while player is inside `trigger_min..=trigger_max`.
    VolumeTrigger,
    /// Controlled explicitly by Blueprint (`LoadStreamLevel` / `UnloadStreamLevel`) or AI MCP.
    BlueprintManual,
    /// Always loaded alongside the Persistent Level.
    AlwaysLoaded,
}

impl StreamingMethod {
    pub fn label(self) -> &'static str {
        match self {
            Self::DistanceBased => "Distance Based (World Partition)",
            Self::VolumeTrigger => "Streaming Volume (AABB)",
            Self::BlueprintManual => "Blueprint / Manual",
            Self::AlwaysLoaded => "Always Loaded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SubLevelState {
    #[default]
    Unloaded,
    LoadedHidden,
    LoadedVisible,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamingSubLevel {
    pub name: String,
    /// Relative path under `Content/` (e.g. `"SurvivalHorror/Maps/L_WestWing.scene.json"`) or absolute path.
    pub level_path: String,
    pub method: StreamingMethod,
    /// World offset applied to every entity streamed from this sub-level.
    pub world_offset: [f32; 3],
    /// Distance-based streaming center (defaults to `world_offset`).
    pub center: [f32; 3],
    pub load_radius_m: f32,
    pub unload_radius_m: f32,
    /// Volume trigger AABB (used when `method == VolumeTrigger`).
    pub trigger_min: [f32; 3],
    pub trigger_max: [f32; 3],
    #[serde(skip)]
    pub state: SubLevelState,
    #[serde(skip)]
    pub spawned_entities: Vec<EntityId>,
}

impl Default for StreamingSubLevel {
    fn default() -> Self {
        Self {
            name: "SL_SubLevel".into(),
            level_path: String::new(),
            method: StreamingMethod::DistanceBased,
            world_offset: [0.0, 0.0, 0.0],
            center: [0.0, 0.0, 0.0],
            load_radius_m: 28.0,
            unload_radius_m: 38.0,
            trigger_min: [-12.0, -4.0, -12.0],
            trigger_max: [12.0, 10.0, 12.0],
            state: SubLevelState::Unloaded,
            spawned_entities: Vec::new(),
        }
    }
}

impl StreamingSubLevel {
    pub fn resolve_path(&self, content_dir: &Path) -> PathBuf {
        let p = Path::new(&self.level_path);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            content_dir.join(p)
        }
    }

    pub fn should_be_loaded(&self, player_pos: Vec3) -> Option<bool> {
        match self.method {
            StreamingMethod::AlwaysLoaded => Some(true),
            StreamingMethod::BlueprintManual => None,
            StreamingMethod::VolumeTrigger => {
                let inside = player_pos.x >= self.trigger_min[0]
                    && player_pos.x <= self.trigger_max[0]
                    && player_pos.y >= self.trigger_min[1]
                    && player_pos.y <= self.trigger_max[1]
                    && player_pos.z >= self.trigger_min[2]
                    && player_pos.z <= self.trigger_max[2];
                Some(inside)
            }
            StreamingMethod::DistanceBased => {
                let c = Vec3::from_array(self.center);
                let dist = player_pos.distance(c);
                let unload_r = self.unload_radius_m.max(self.load_radius_m + 2.0);
                if self.state == SubLevelState::Unloaded {
                    if dist <= self.load_radius_m {
                        Some(true)
                    } else {
                        Some(false)
                    }
                } else if dist >= unload_r {
                    Some(false)
                } else {
                    Some(true)
                }
            }
        }
    }
}

/// Queued UE5 `OpenLevel` transition request (executed safely at frame boundary in PIE or Editor).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenLevelRequest {
    pub level_name_or_path: String,
    pub player_start_tag: String,
    pub fade_duration_s: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum StreamCommand {
    Load { name: String, make_visible: bool },
    Unload { name: String },
    SetVisibility { name: String, visible: bool },
}

/// Live fade overlay state for `OpenLevel` map transitions.
#[derive(Debug, Clone, Default)]
pub struct MapTransitionFade {
    pub active: bool,
    pub elapsed: f32,
    pub duration: f32,
    pub target_label: String,
}

impl MapTransitionFade {
    pub fn start(&mut self, duration: f32, label: impl Into<String>) {
        self.duration = duration.max(0.0);
        self.elapsed = 0.0;
        self.target_label = label.into();
        self.active = self.duration > 0.01;
    }

    /// Advances fade and returns overlay alpha `0.0..=1.0`.
    pub fn tick(&mut self, dt: f32) -> f32 {
        if !self.active || self.duration <= 0.01 {
            self.active = false;
            return 0.0;
        }
        self.elapsed += dt.max(0.0);
        if self.elapsed >= self.duration {
            self.active = false;
            return 0.0;
        }
        let u = (self.elapsed / self.duration).clamp(0.0, 1.0);
        (1.0 - u).clamp(0.0, 1.0)
    }
}

/// Core Level Streaming & Map Travel Manager attached to `EngineContext`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LevelStreamingManager {
    pub enabled: bool,
    pub sub_levels: Vec<StreamingSubLevel>,
    #[serde(skip)]
    pub pending_open_level: Option<OpenLevelRequest>,
    #[serde(skip)]
    pub pending_stream_cmds: Vec<StreamCommand>,
    #[serde(skip)]
    pub fade: MapTransitionFade,
    /// Persistent entity deltas preserved across sub-level unload/reload (`Mandato 09 §8`).
    #[serde(default)]
    pub region_deltas: std::collections::HashMap<
        crate::persistence_id::PersistentId,
        crate::save_system::EntityDeltaRecord,
    >,
    /// Persistent tombstones for destroyed/collected sub-level entities (`Mandato 09 §8`).
    #[serde(default)]
    pub tombstones: std::collections::HashSet<crate::persistence_id::PersistentId>,
}

impl LevelStreamingManager {
    pub fn request_open_level(
        &mut self,
        level_name_or_path: impl Into<String>,
        player_start_tag: impl Into<String>,
        fade_duration_s: f32,
    ) {
        self.pending_open_level = Some(OpenLevelRequest {
            level_name_or_path: level_name_or_path.into(),
            player_start_tag: player_start_tag.into(),
            fade_duration_s: fade_duration_s.max(0.0),
        });
    }

    pub fn request_load_stream(&mut self, name: impl Into<String>, make_visible: bool) {
        self.pending_stream_cmds.push(StreamCommand::Load {
            name: name.into(),
            make_visible,
        });
    }

    pub fn request_unload_stream(&mut self, name: impl Into<String>) {
        self.pending_stream_cmds
            .push(StreamCommand::Unload { name: name.into() });
    }

    /// Recursively discovers all `.scene.json` level maps inside `Content/`.
    pub fn discover_project_levels(content_dir: &Path) -> Vec<(String, PathBuf)> {
        let mut out = Vec::new();
        let mut stack = vec![content_dir.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Some(fname) = p.file_name().and_then(|s| s.to_str()) {
                    if fname.ends_with(".scene.json") {
                        let stem = fname.trim_end_matches(".scene.json").to_string();
                        out.push((stem, p));
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Resolves a level name (e.g. `"L_Floor2"`) or relative path into a concrete `.scene.json` file.
    pub fn resolve_level_file(content_dir: &Path, query: &str) -> Option<PathBuf> {
        let direct = Path::new(query);
        if direct.is_absolute() && direct.exists() {
            return Some(direct.to_path_buf());
        }
        let rel = content_dir.join(query);
        if rel.exists() {
            return Some(rel);
        }
        let with_ext = content_dir.join(format!("{}.scene.json", query));
        if with_ext.exists() {
            return Some(with_ext);
        }
        let q_low = query.trim_end_matches(".scene.json").to_lowercase();
        let all_levels = Self::discover_project_levels(content_dir);
        if let Some((_, path)) = all_levels
            .iter()
            .find(|(name, _)| name.to_lowercase() == q_low)
        {
            return Some(path.clone());
        }
        // Fallback: match by internal `world.level_name` or partial stem
        if let Some((_, path)) = all_levels
            .iter()
            .find(|(name, _)| name.to_lowercase().contains(&q_low))
        {
            return Some(path.clone());
        }
        // Also check `Saved/level.scene.json` (project default persistent map)
        if let Some(proj_root) = content_dir.parent() {
            let saved_lvl = proj_root.join("Saved").join("level.scene.json");
            if saved_lvl.exists() {
                if let Ok(w) = World::load_from_file(&saved_lvl) {
                    if w.level_name.to_lowercase() == q_low
                        || w.level_name.to_lowercase().contains(&q_low)
                    {
                        return Some(saved_lvl);
                    }
                }
            }
        }
        None
    }

    /// Loads a sub-level `.scene.json` into `world` at `world_offset`, tagging & tracking every spawned entity.
    pub fn load_sublevel(
        &mut self,
        idx: usize,
        content_dir: &Path,
        world: &mut World,
        make_visible: bool,
    ) -> Result<usize, String> {
        let sub = self
            .sub_levels
            .get_mut(idx)
            .ok_or_else(|| "Invalid sub-level index".to_string())?;
        if sub.state != SubLevelState::Unloaded {
            // Just update visibility
            let target_active = make_visible;
            for eid in &sub.spawned_entities {
                if let Some(e) = world.get_mut(*eid) {
                    e.active = target_active;
                }
            }
            sub.state = if make_visible {
                SubLevelState::LoadedVisible
            } else {
                SubLevelState::LoadedHidden
            };
            return Ok(sub.spawned_entities.len());
        }

        let path = sub.resolve_path(content_dir);
        let loaded_world = World::load_from_file(&path)
            .map_err(|e| format!("Failed loading sub-level '{}': {}", path.display(), e))?;
        let offset = Vec3::from_array(sub.world_offset);
        let tag = format!("SubLevel:{}", sub.name);
        let mut spawned = Vec::with_capacity(loaded_world.entities.len());

        for mut ent in loaded_world.entities.into_values() {
            // Skip duplicate PlayerStart markers from streamed sub-levels unless explicitly tagged
            if ent.class_name == "PlayerStart" {
                continue;
            }
            let pid = ent.persistent_id.unwrap_or_else(|| {
                crate::persistence_id::PersistentId::from_seed_key(&sub.name, &ent.name)
            });
            if self.tombstones.contains(&pid) {
                continue;
            }
            ent.persistent_id = Some(pid);
            ent.id = uuid::Uuid::new_v4();
            ent.transform.position += offset;
            if let Some(delta) = self.region_deltas.get(&pid) {
                ent.transform.position = glam::Vec3::from_array(delta.position);
                ent.transform.rotation = glam::Quat::from_array(delta.rotation);
                ent.transform.scale = glam::Vec3::from_array(delta.scale);
                for t in &delta.tags {
                    ent.tags.insert(t.clone());
                }
                for (k, v) in &delta.custom_state {
                    ent.components.insert(k.clone(), v.clone());
                }
            }
            ent.active = make_visible;
            ent.tags.insert(tag.clone());
            let new_id = world.spawn(ent);
            spawned.push(new_id);
        }

        let count = spawned.len();
        sub.spawned_entities = spawned;
        sub.state = if make_visible {
            SubLevelState::LoadedVisible
        } else {
            SubLevelState::LoadedHidden
        };
        Ok(count)
    }

    /// Cleanly removes ONLY the entities belonging to `sub_levels[idx]` from `world`,
    /// preserving any persistent entity deltas across unload/reload (`Mandato 09 §6, §8`).
    pub fn unload_sublevel(&mut self, idx: usize, world: &mut World) -> usize {
        let Some(sub) = self.sub_levels.get_mut(idx) else {
            return 0;
        };
        let region_key = sub.name.clone();
        let spawned_ids: Vec<EntityId> = sub.spawned_entities.drain(..).collect();
        sub.state = SubLevelState::Unloaded;
        let mut removed = 0usize;
        for eid in spawned_ids {
            if let Some(ent) = world.despawn(eid) {
                if ent.persistent
                    && ent.persistence_policy
                        == crate::persistence_id::PersistencePolicy::Persistent
                {
                    if let Some(pid) = ent.persistent_id {
                        let mut delta = crate::save_system::EntityDeltaRecord::from_transform(
                            pid,
                            &region_key,
                            ent.transform.position,
                            ent.transform.rotation,
                            ent.transform.scale,
                        );
                        delta.tags = ent.tags.iter().cloned().collect();
                        for (k, v) in ent.components {
                            delta.custom_state.insert(k, v);
                        }
                        self.region_deltas.insert(pid, delta);
                    }
                }
                removed += 1;
            }
        }
        removed
    }

    /// Evaluates distance/volume streaming + queued Blueprint commands. Returns `(loaded_names, unloaded_names)`.
    pub fn tick_streaming(
        &mut self,
        player_pos: Vec3,
        content_dir: &Path,
        world: &mut World,
    ) -> (Vec<String>, Vec<String>) {
        let mut loaded = Vec::new();
        let mut unloaded = Vec::new();

        // 1. Process explicit Blueprint / MCP stream commands
        let cmds: Vec<StreamCommand> = self.pending_stream_cmds.drain(..).collect();
        for cmd in cmds {
            match cmd {
                StreamCommand::Load { name, make_visible } => {
                    if let Some(i) = self.sub_levels.iter().position(|s| s.name == name) {
                        if self
                            .load_sublevel(i, content_dir, world, make_visible)
                            .is_ok()
                        {
                            loaded.push(name);
                        }
                    }
                }
                StreamCommand::Unload { name } => {
                    if let Some(i) = self.sub_levels.iter().position(|s| s.name == name) {
                        if self.sub_levels[i].state != SubLevelState::Unloaded {
                            self.unload_sublevel(i, world);
                            unloaded.push(name);
                        }
                    }
                }
                StreamCommand::SetVisibility { name, visible } => {
                    if let Some(i) = self.sub_levels.iter().position(|s| s.name == name) {
                        if self.sub_levels[i].state != SubLevelState::Unloaded {
                            let _ = self.load_sublevel(i, content_dir, world, visible);
                        }
                    }
                }
            }
        }

        if !self.enabled {
            return (loaded, unloaded);
        }

        // 2. Evaluate DistanceBased / VolumeTrigger / AlwaysLoaded sub-levels
        let count = self.sub_levels.len();
        for i in 0..count {
            let decision = self.sub_levels[i].should_be_loaded(player_pos);
            let cur_state = self.sub_levels[i].state;
            let name = self.sub_levels[i].name.clone();
            match decision {
                Some(true) if cur_state == SubLevelState::Unloaded => {
                    if self.load_sublevel(i, content_dir, world, true).is_ok() {
                        loaded.push(name);
                    }
                }
                Some(false) if cur_state != SubLevelState::Unloaded => {
                    self.unload_sublevel(i, world);
                    unloaded.push(name);
                }
                _ => {}
            }
        }

        (loaded, unloaded)
    }

    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn load_from_file(path: &Path) -> Option<Self> {
        let raw = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&raw).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{Entity, Transform};

    #[test]
    fn test_level_streaming_distance_load_and_unload() {
        let tmp_dir = std::env::temp_dir().join("rde_test_streaming");
        let _ = std::fs::create_dir_all(&tmp_dir);
        let sub_path = tmp_dir.join("SL_Courtyard.scene.json");

        let mut sub_world = World::new("SL_Courtyard");
        sub_world.spawn(
            Entity::new("Courtyard_Fountain").with_transform(Transform::from_xyz(2.0, 0.0, 0.0)),
        );
        sub_world.spawn(
            Entity::new("Courtyard_Gate").with_transform(Transform::from_xyz(4.0, 0.0, 0.0)),
        );
        sub_world.save_to_file(&sub_path).expect("save sub-level");

        let mut persistent = World::new("Persistent");
        let player_id = persistent.spawn(Entity::new("Persistent_Player"));

        let mut mgr = LevelStreamingManager {
            enabled: true,
            sub_levels: vec![StreamingSubLevel {
                name: "SL_Courtyard".into(),
                level_path: "SL_Courtyard.scene.json".into(),
                method: StreamingMethod::DistanceBased,
                world_offset: [20.0, 0.0, 0.0],
                center: [20.0, 0.0, 0.0],
                load_radius_m: 15.0,
                unload_radius_m: 25.0,
                ..Default::default()
            }],
            ..Default::default()
        };

        // Far away -> remains unloaded
        let (l0, u0) = mgr.tick_streaming(Vec3::ZERO, &tmp_dir, &mut persistent);
        assert!(l0.is_empty() && u0.is_empty());
        assert_eq!(persistent.entities.len(), 1);

        // Approach within load_radius_m (15m) -> streams in 2 entities at offset +20X!
        let (l1, _) = mgr.tick_streaming(Vec3::new(12.0, 0.0, 0.0), &tmp_dir, &mut persistent);
        assert_eq!(l1, vec!["SL_Courtyard"]);
        assert_eq!(persistent.entities.len(), 3);
        assert_eq!(mgr.sub_levels[0].state, SubLevelState::LoadedVisible);

        // Move to 18m from center (between load 15m and unload 25m) -> hysteresis keeps it loaded!
        let (_, u_hyst) = mgr.tick_streaming(Vec3::new(2.0, 0.0, 0.0), &tmp_dir, &mut persistent);
        assert!(u_hyst.is_empty());
        assert_eq!(persistent.entities.len(), 3);

        // Move beyond unload_radius_m (25m) -> unloads ONLY streamed entities, persistent player untouched!
        let (_, u2) = mgr.tick_streaming(Vec3::new(-10.0, 0.0, 0.0), &tmp_dir, &mut persistent);
        assert_eq!(u2, vec!["SL_Courtyard"]);
        assert_eq!(persistent.entities.len(), 1);
        assert!(persistent.get(player_id).is_some());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
