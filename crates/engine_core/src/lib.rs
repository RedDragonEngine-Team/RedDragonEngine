//! `engine_core`: The zero-dependency-coupled kernel of the engine.

pub mod actor_class;
pub mod asset_governance;
pub mod asset_registry;
pub mod audio_types;
pub mod camera;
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
use std::collections::HashMap;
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
    pub meshes: Arc<RwLock<HashMap<String, MeshData>>>,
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
    pub audio_commands: Arc<audio_types::AudioCommandQueue>,
    pub world_time: Arc<RwLock<world_time::WorldTimeState>>,
    pub world_scheduler: Arc<RwLock<world_time::WorldSimulationScheduler>>,
}

impl EngineContext {
    pub fn new() -> Self {
        let mut meshes = HashMap::new();
        let mut asset_registry = AssetRegistry::default();
        let cube = MeshData::cube(1.0);
        let plane = MeshData::plane(20.0, 20.0, 4);
        let sphere = MeshData::sphere(0.5, 16, 24);
        asset_registry.register_mesh("cube", cube.clone(), true);
        asset_registry.register_mesh("plane", plane.clone(), true);
        asset_registry.register_mesh("sphere", sphere.clone(), true);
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
        meshes.insert("cube".into(), cube);
        meshes.insert("plane".into(), plane);
        meshes.insert("sphere".into(), sphere);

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
            meshes: Arc::new(RwLock::new(meshes)),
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

    /// Resolves a mesh by name from the authoritative `AssetRegistry` first (zero-copy `Arc`),
    /// falling back to the legacy `ctx.meshes` map for unmigrated callers (Mandato 11 P10).
    pub fn get_mesh_shared(&self, name: &str) -> Option<Arc<MeshData>> {
        if let Some(arc) = self.asset_registry.read().peek_mesh_by_name(name) {
            return Some(arc);
        }
        self.meshes.read().get(name).cloned().map(Arc::new)
    }

    pub fn register_mesh_shared(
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
            .register_mesh(name_str.clone(), mesh.clone(), pinned);
        self.asset_catalog.write().register(AssetRecord {
            guid: AssetGuid::deterministic("game", &format!("/Game/Meshes/{}", name_str)),
            logical_path: format!("/Game/Meshes/{}", name_str),
            source_path: None,
            asset_type: AssetTypeId::StaticMesh,
            content_hash_hex: hash.short_hex(),
            version: 1,
            estimated_memory_bytes: mem,
            tags: vec!["mesh".into(), name_str.clone()],
            dependencies: Vec::new(),
            license: LicenseInfo::proprietary_internal("Project"),
            package_id: None,
        });
        self.meshes.write().insert(name_str, mesh);
        handle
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
        assert!(ctx.meshes.read().contains_key("gate_cube_a"));
        assert!(ctx.meshes.read().contains_key("gate_cube_b"));
    }

    #[test]
    fn authoritative_asset_store_deduplicates_without_legacy_ram_copy_and_preserves_aliases() {
        let ctx = EngineContext::new();
        let initial_legacy_len = ctx.meshes.read().len();
        let h1 = ctx.register_mesh_authoritative("auth_cube_a", MeshData::cube(3.0), false);
        let h2 = ctx.register_mesh_authoritative("auth_cube_b", MeshData::cube(3.0), false);
        assert_eq!(h1, h2);
        // Zero RAM duplication into legacy `ctx.meshes` map!
        assert_eq!(ctx.meshes.read().len(), initial_legacy_len);
        assert!(ctx.get_mesh_shared("auth_cube_a").is_some());
        assert!(ctx.get_mesh_shared("auth_cube_b").is_some());

        // Re-registering alias A with new geometry must NOT break alias B (Mandato 11 P10 alias bug fix)
        let h3 = ctx.register_mesh_authoritative("auth_cube_a", MeshData::cube(5.0), false);
        assert_ne!(h3, h2);
        assert!(ctx.get_mesh_shared("auth_cube_b").is_some());
        assert!(ctx.get_mesh_shared("auth_cube_a").is_some());
    }
}
