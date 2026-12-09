//! `engine_core`: The zero-dependency-coupled kernel of the engine.

pub mod actor_class;
pub mod asset_governance;
pub mod asset_registry;
pub mod audio_types;
pub mod camera;
pub mod capabilities;
pub mod command;
pub mod ecs;
pub mod events;
pub mod frameworks;
pub mod game_instance;
pub mod hooks;
pub mod impact_pipeline;
pub mod input;
pub mod level_streaming;
pub mod logging;
pub mod material;
pub mod material_library;
pub mod mesh;
pub mod perf_budget;
pub mod persistence;
pub mod persistence_id;
pub mod plugin;
pub mod plugin_sdk;
pub mod prefab;
pub mod profiler;
pub mod project;
pub mod recipe;
pub mod reflection;
pub mod save_system;
pub mod settings;
pub mod streaming;
pub mod surface_material;
#[cfg(test)]
mod tests_architecture;
pub mod world;
pub mod world_time;

use actor_class::ClassRegistry;
use asset_governance::{AssetCatalog, AssetGuid, AssetRecord, AssetTypeId, LicenseInfo};
use asset_registry::AssetRegistry;
use events::EventBus;
use hooks::HookRegistry;
use logging::Logger;
use material::MaterialLibrary;
use mesh::MeshData;
use parking_lot::RwLock;
use persistence::PersistenceManager;
use prefab::PrefabLibrary;
use profiler::Profiler;
use std::sync::Arc;
use world::{UndoHistory, World};

/// Shared, thread-safe handle to every core kernel service.
/// Passed to plugins, scripting, renderer, AI MCP bridge, and editor.
#[derive(Clone)]
pub struct EngineContext {
    pub hooks: Arc<HookRegistry>,
    pub events: Arc<EventBus>,
    pub logger: Arc<Logger>,
    pub profiler: Arc<Profiler>,
    pub world: Arc<RwLock<World>>,
    pub undo: Arc<RwLock<UndoHistory>>,
    pub materials: Arc<RwLock<MaterialLibrary>>,
    pub prefabs: Arc<RwLock<PrefabLibrary>>,
    pub classes: Arc<RwLock<ClassRegistry>>,
    pub asset_registry: Arc<RwLock<AssetRegistry>>,
    pub asset_catalog: Arc<RwLock<AssetCatalog>>,
    pub input_router: Arc<RwLock<input::InputRouter>>,
    pub persistence: Arc<RwLock<PersistenceManager>>,
    pub changes: Arc<RwLock<command::SceneChangeTracker>>,
    pub command_processor: Arc<RwLock<command::CommandProcessor>>,
    pub game_instance: Arc<RwLock<game_instance::GlobalGameInstance>>,
    pub level_streaming: Arc<RwLock<level_streaming::LevelStreamingManager>>,
    pub memory_budget: Arc<RwLock<perf_budget::MemoryBudgetTracker>>,
    pub reflection: Arc<RwLock<reflection::ReflectionRegistry>>,
    pub editor_extensions: Arc<RwLock<plugin_sdk::EditorExtensionRegistry>>,
    pub audio_commands: Arc<audio_types::AudioCommandQueue>,
    pub world_time: Arc<RwLock<world_time::WorldTimeState>>,
    pub world_scheduler: Arc<RwLock<world_time::WorldSimulationScheduler>>,
}

impl EngineContext {
    pub fn new() -> Self {
        let mut asset_registry = AssetRegistry::default();
        let cube = MeshData::cube(1.0);
        let plane = MeshData::plane(20.0, 20.0, 4);
        let sphere = MeshData::sphere(0.5, 16, 24);
        let mut asset_catalog = AssetCatalog::default();
        for (prim_name, prim_mesh) in [("cube", &cube), ("plane", &plane), ("sphere", &sphere)] {
            let hash = asset_registry::ContentHash::for_mesh(prim_mesh);
            asset_catalog.register(AssetRecord {
                guid: AssetGuid::deterministic("engine", &format!("/Engine/Primitives/{}", prim_name)),
                logical_path: format!("/Engine/Primitives/{}", prim_name),
                source_path: None,
                asset_type: AssetTypeId::StaticMesh,
                content_hash_hex: hash.short_hex(),
                version: 1,
                estimated_memory_bytes: AssetRegistry::estimate_mesh_bytes(prim_mesh) as u64,
                tags: vec!["primitive".into(), "engine".into(), prim_name.into()],
                dependencies: Vec::new(),
                license: LicenseInfo::cc0("RedDragonEngine", "internal://engine/primitives"),
                package_id: Some("engine.core".into()),
            });
        }
        asset_registry.register_mesh("cube", cube, true);
        asset_registry.register_mesh("plane", plane, true);
        asset_registry.register_mesh("sphere", sphere, true);

        Self {
            hooks: HookRegistry::new(),
            events: EventBus::new(512),
            logger: Logger::new(2048),
            profiler: Profiler::new(240),
            world: Arc::new(RwLock::new(World::default())),
            undo: Arc::new(RwLock::new(UndoHistory::new(64))),
            materials: Arc::new(RwLock::new(MaterialLibrary::with_defaults())),
            prefabs: Arc::new(RwLock::new(PrefabLibrary::with_defaults())),
            classes: Arc::new(RwLock::new(ClassRegistry::with_builtin_classes())),
            asset_registry: Arc::new(RwLock::new(asset_registry)),
            asset_catalog: Arc::new(RwLock::new(asset_catalog)),
            input_router: Arc::new(RwLock::new(input::InputRouter::new())),
            persistence: Arc::new(RwLock::new(PersistenceManager::new("default_slot"))),
            changes: Arc::new(RwLock::new(command::SceneChangeTracker::default())),
            command_processor: Arc::new(RwLock::new(command::CommandProcessor::default())),
            game_instance: Arc::new(RwLock::new(game_instance::GlobalGameInstance::default())),
            level_streaming: Arc::new(RwLock::new(level_streaming::LevelStreamingManager::default())),
            memory_budget: Arc::new(RwLock::new(perf_budget::MemoryBudgetTracker::default())),
            reflection: Arc::new(RwLock::new(reflection::ReflectionRegistry::default())),
            editor_extensions: Arc::new(RwLock::new(plugin_sdk::EditorExtensionRegistry::default())),
            audio_commands: Arc::new(audio_types::AudioCommandQueue::default()),
            world_time: Arc::new(RwLock::new(world_time::WorldTimeState::default())),
            world_scheduler: Arc::new(RwLock::new(world_time::WorldSimulationScheduler::default())),
        }
    }

    /// Registers a mesh atomically in BOTH `asset_registry` (with content-hash deduplication &
    /// generational `MeshHandle`) and the legacy name-indexed `meshes` table.
    /// Registers a mesh solely in the authoritative `AssetRegistry` + `AssetCatalog` with ZERO
    /// RAM duplication into the legacy `ctx.meshes` map (Mandato 11 P10).
    pub fn register_mesh_authoritative(
        &self,
        name: impl Into<String>,
        mesh: MeshData,
        pinned: bool,
    ) -> asset_registry::MeshHandle {
        let name_str = name.into();
        let hash = asset_registry::ContentHash::for_mesh(&mesh);
        let mem = AssetRegistry::estimate_mesh_bytes(&mesh) as u64;
        let handle = self
            .asset_registry
            .write()
            .register_mesh(name_str.clone(), mesh, pinned);
        self.asset_catalog.write().register(AssetRecord {
            guid: AssetGuid::deterministic("game", &format!("/Game/Meshes/{}", name_str)),
            logical_path: format!("/Game/Meshes/{}", name_str),
            source_path: None,
            asset_type: AssetTypeId::StaticMesh,
            content_hash_hex: hash.short_hex(),
            version: 1,
            estimated_memory_bytes: mem,
            tags: vec!["mesh".into(), name_str],
            dependencies: Vec::new(),
            license: LicenseInfo::proprietary_internal("Project"),
            package_id: None,
        });
        handle
    }

    /// Inserts a shared, content-deduplicated mesh into the single authoritative `AssetRegistry`.
    pub fn insert_mesh(&self, name: impl Into<String>, mesh: MeshData) -> asset_registry::MeshHandle {
        self.asset_registry.write().register_mesh(name, mesh, false)
    }

    /// Inserts a dedicated mutable/dynamic mesh (e.g. skinned character, sculpted terrain) into `AssetRegistry`.
    pub fn insert_mutable_mesh(&self, name: impl Into<String>, mesh: MeshData) -> asset_registry::MeshHandle {
        self.asset_registry.write().register_mutable_mesh(name, mesh)
    }

    /// Resolves a mesh by name from the single authoritative `AssetRegistry` (zero-copy `Arc`).
    pub fn get_mesh_shared(&self, name: &str) -> Option<Arc<MeshData>> {
        self.asset_registry.read().peek_mesh_by_name(name)
    }

    pub fn contains_mesh(&self, name: &str) -> bool {
        self.asset_registry.read().contains_mesh(name)
    }

    pub fn remove_mesh(&self, name: &str) -> bool {
        self.asset_registry.write().remove_mesh_by_name(name)
    }

    pub fn with_mesh_mut(&self, name: &str, f: impl FnOnce(&mut MeshData)) -> bool {
        self.asset_registry.write().with_mesh_mut(name, f)
    }

    pub fn list_mesh_names(&self) -> Vec<String> {
        self.asset_registry.read().mesh_names()
    }

    pub fn named_mesh_count(&self) -> usize {
        self.asset_registry.read().named_mesh_count()
    }

    /// Production scene-transition cleanup: clears all entities, invalidates ECS/render caches,
    /// and releases all unpinned scene assets from `AssetRegistry` (Mandato 14B §2 & §4).
    /// Returns `(evicted_mesh_count, reclaimed_bytes)`.
    pub fn clear_scene_and_release_assets(&self) -> (usize, usize) {
        {
            let mut w = self.world.write();
            w.entities.clear();
            w.invalidate_caches();
        }
        self.asset_registry.write().release_unpinned_scene_assets()
    }

    /// Reclaims unpinned meshes that are NOT referenced by any live entity in `self.world`,
    /// preserving shared assets still in use across scene transitions.
    pub fn reclaim_unreferenced_scene_assets(&self) -> (usize, usize) {
        let active: std::collections::HashSet<String> = {
            let w = self.world.read();
            w.entities
                .values()
                .filter_map(|e| e.mesh.clone())
                .collect()
        };
        self.asset_registry.write().release_unreferenced_scene_assets(&active)
    }

    /// Captures a live `MemoryInspectorSnapshot` from the authoritative `AssetRegistry`.
    pub fn memory_inspector_snapshot(&self, top_n: usize) -> asset_registry::MemoryInspectorSnapshot {
        self.asset_registry.read().memory_inspector_snapshot(top_n)
    }

    /// Registers a mesh in the single authoritative `AssetRegistry` + `AssetCatalog` (ZERO RAM duplication).
    pub fn register_mesh_shared(
        &self,
        name: impl Into<String>,
        mesh: MeshData,
        pinned: bool,
    ) -> asset_registry::MeshHandle {
        self.register_mesh_authoritative(name, mesh, pinned)
    }
}

impl Default for EngineContext {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_mesh_registration_syncs_and_deduplicates() {
        let ctx = EngineContext::new();
        let initial_unique = ctx.asset_registry.read().stats().mesh_count;
        let h1 = ctx.register_mesh_shared("gate_cube_a", MeshData::cube(2.0), false);
        let h2 = ctx.register_mesh_shared("gate_cube_b", MeshData::cube(2.0), false);
        assert_eq!(h1, h2, "Identical geometry must deduplicate to the same MeshHandle");
        assert_eq!(ctx.asset_registry.read().stats().mesh_count, initial_unique + 1);
        assert!(ctx.contains_mesh("gate_cube_a"));
        assert!(ctx.contains_mesh("gate_cube_b"));
    }

    #[test]
    fn authoritative_asset_store_deduplicates_without_legacy_ram_copy_and_preserves_aliases() {
        let ctx = EngineContext::new();
        let h1 = ctx.register_mesh_authoritative("auth_cube_a", MeshData::cube(3.0), false);
        let h2 = ctx.register_mesh_authoritative("auth_cube_b", MeshData::cube(3.0), false);
        assert_eq!(h1, h2);
        assert!(ctx.get_mesh_shared("auth_cube_a").is_some());
        assert!(ctx.get_mesh_shared("auth_cube_b").is_some());

        // Copy-on-write mutation on alias A must NOT mutate alias B
        assert!(ctx.with_mesh_mut("auth_cube_a", |m| m.material_name = "mutated".into()));
        assert_eq!(ctx.get_mesh_shared("auth_cube_a").unwrap().material_name, "mutated");
        assert_ne!(ctx.get_mesh_shared("auth_cube_b").unwrap().material_name, "mutated");

        // Re-registering alias A with new geometry must NOT break alias B
        let h3 = ctx.register_mesh_authoritative("auth_cube_a", MeshData::cube(5.0), false);
        assert_ne!(h3, h2);
        assert!(ctx.get_mesh_shared("auth_cube_b").is_some());
        assert!(ctx.get_mesh_shared("auth_cube_a").is_some());
    }
}
