//! `engine_core`: The zero-dependency-coupled kernel of the engine.

pub mod actor_class;
pub mod asset_governance;
pub mod asset_registry;
pub mod audio_types;
pub mod camera;
pub mod capabilities;
pub mod command;
pub mod dragon_geometry;
pub mod dragon_input;
pub mod ecs;
pub mod enhanced_input;
pub mod events;
pub mod frameworks;
pub mod game_instance;
pub mod gameplay_infra;
pub mod hooks;
pub mod impact_pipeline;
pub mod input;
pub mod level_streaming;
pub mod lifecycle;
pub mod logging;
pub mod material;
pub mod material_library;
pub mod material_packs;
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
pub mod storage;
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
    pub enhanced_input: Arc<RwLock<enhanced_input::EnhancedInputSubsystem>>,
    pub dragon_input: Arc<RwLock<dragon_input::DragonInput>>,
    pub tick_controller: Arc<RwLock<lifecycle::EngineTickController>>,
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
        let mut cylinder = MeshData::cube(1.0);
        cylinder.name = "Cylinder".into();
        let mut cone = MeshData::cube(1.0);
        cone.name = "Cone".into();
        let mut asset_catalog = AssetCatalog::default();
        for (prim_name, prim_mesh) in [
            ("cube", &cube),
            ("plane", &plane),
            ("sphere", &sphere),
            ("cylinder", &cylinder),
            ("cone", &cone),
        ] {
            let hash = asset_registry::ContentHash::for_mesh(prim_mesh);
            asset_catalog.register(AssetRecord {
                guid: AssetGuid::deterministic(
                    "engine",
                    &format!("/Engine/Primitives/{}", prim_name),
                ),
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
        asset_registry.register_mesh("cylinder", cylinder, true);
        asset_registry.register_mesh("cone", cone, true);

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
            enhanced_input: Arc::new(RwLock::new(
                enhanced_input::EnhancedInputSubsystem::with_ue5_defaults(),
            )),
            dragon_input: Arc::new(RwLock::new(dragon_input::DragonInput::new())),
            tick_controller: Arc::new(RwLock::new(lifecycle::EngineTickController::default())),
            persistence: Arc::new(RwLock::new(PersistenceManager::new("default_slot"))),
            changes: Arc::new(RwLock::new(command::SceneChangeTracker::default())),
            command_processor: Arc::new(RwLock::new(command::CommandProcessor::default())),
            game_instance: Arc::new(RwLock::new(game_instance::GlobalGameInstance::default())),
            level_streaming: Arc::new(RwLock::new(
                level_streaming::LevelStreamingManager::default(),
            )),
            memory_budget: Arc::new(RwLock::new(perf_budget::MemoryBudgetTracker::default())),
            reflection: Arc::new(RwLock::new(reflection::ReflectionRegistry::default())),
            editor_extensions: Arc::new(
                RwLock::new(plugin_sdk::EditorExtensionRegistry::default()),
            ),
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
        let handle = self.asset_registry.write().register_mesh_with_hash(
            name_str.clone(),
            mesh,
            pinned,
            hash,
        );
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
    pub fn insert_mesh(
        &self,
        name: impl Into<String>,
        mesh: MeshData,
    ) -> asset_registry::MeshHandle {
        self.asset_registry.write().register_mesh(name, mesh, false)
    }

    /// Inserts a dedicated mutable/dynamic mesh (e.g. skinned character, sculpted terrain) into `AssetRegistry`.
    pub fn insert_mutable_mesh(
        &self,
        name: impl Into<String>,
        mesh: MeshData,
    ) -> asset_registry::MeshHandle {
        self.asset_registry
            .write()
            .register_mutable_mesh(name, mesh)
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

    /// Edits a geometry override owned by the selected entity. Other instances keep their mesh.
    /// The returned name can be serialized in the scene and resolved through the registry.
    pub fn with_entity_mesh_mut(
        &self,
        id: world::EntityId,
        f: impl FnOnce(&mut MeshData),
    ) -> Option<String> {
        let mut world = self.world.write();
        let source = world.get(id)?.mesh.as_deref()?;
        let prefix = format!("{}{}_", asset_registry::ENTITY_MESH_VARIANT_PREFIX, id);
        let mut meshes = self.asset_registry.write();
        let entry = meshes.get_mesh_entry(meshes.lookup_mesh_handle(source)?)?;
        let mut mesh = (*entry.data).clone();
        f(&mut mesh);
        mesh.recalculate_bounds();
        let hash = asset_registry::ContentHash::for_mesh(&mesh);
        if hash == entry.content_hash {
            return Some(source.to_owned());
        }
        let name = format!("{}{}", prefix, blake3::Hash::from_bytes(hash.0).to_hex());
        mesh.name.clone_from(&name);
        if !meshes.contains_mesh(&name) {
            meshes.insert_mesh_entry(name.clone(), mesh, hash, false);
        }
        let entity = world
            .get_mut(id)
            .expect("entity kept under the world write lock");
        entity.mesh = Some(name.clone());
        prefab::Prefab::mark_instance_override(entity, "mesh");
        Some(name)
    }

    /// Synchronizes `EnhancedInputSubsystem` (rebindings, modifiers, chords, device detection)
    /// into the canonical `DragonInput` authority (`WS01`, `WS02`).
    pub fn sync_dragon_input(&self, default_buffer_secs: f32) {
        let enh = self.enhanced_input.read();
        self.dragon_input
            .write()
            .sync_from_enhanced_input(&enh, default_buffer_secs);
    }

    /// Publishes an event atomically across BOTH `EventBus` (typed/topic subscriptions + recursion guard)
    /// and `HookRegistry` (Blueprint `EventOnHook` / plugins) without duplicate feedback loops (`WS57`).
    pub fn emit_canonical_event(
        &self,
        topic: impl Into<String>,
        sender: impl Into<String>,
        payload: &serde_json::Value,
    ) {
        let t = topic.into();
        let s = sender.into();
        self.events.publish(t.clone(), s.clone(), payload.clone());
        self.hooks.do_action(&t, &s, payload);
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
        let mut world = self.world.write();
        world.clear_entities();
        self.asset_registry.write().release_unpinned_scene_assets()
    }

    /// Reclaims unpinned meshes that are NOT referenced by any live entity in `self.world`,
    /// preserving shared assets still in use across scene transitions.
    pub fn reclaim_unreferenced_scene_assets(&self) -> (usize, usize) {
        let active: std::collections::HashSet<String> = {
            let w = self.world.read();
            w.entities.values().filter_map(|e| e.mesh.clone()).collect()
        };
        self.asset_registry
            .write()
            .release_unreferenced_scene_assets(&active)
    }

    /// Captures a live `MemoryInspectorSnapshot` from the authoritative `AssetRegistry`.
    pub fn memory_inspector_snapshot(
        &self,
        top_n: usize,
    ) -> asset_registry::MemoryInspectorSnapshot {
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
        assert_eq!(
            h1, h2,
            "Identical geometry must deduplicate to the same MeshHandle"
        );
        assert_eq!(
            ctx.asset_registry.read().stats().mesh_count,
            initial_unique + 1
        );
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
        assert_eq!(
            ctx.get_mesh_shared("auth_cube_a").unwrap().material_name,
            "mutated"
        );
        assert_ne!(
            ctx.get_mesh_shared("auth_cube_b").unwrap().material_name,
            "mutated"
        );

        // Re-registering alias A with new geometry must NOT break alias B
        let h3 = ctx.register_mesh_authoritative("auth_cube_a", MeshData::cube(5.0), false);
        assert_ne!(h3, h2);
        assert!(ctx.get_mesh_shared("auth_cube_b").is_some());
        assert!(ctx.get_mesh_shared("auth_cube_a").is_some());
    }

    #[test]
    fn editing_one_of_a_hundred_instances_preserves_shared_payload_and_round_trips() {
        let ctx = EngineContext::new();
        let original = ctx.get_mesh_shared("cube").unwrap();
        let ids: Vec<_> = (0..100)
            .map(|index| {
                ctx.world.write().spawn(
                    world::Entity::new(format!("actor_{index}")).with_mesh("cube", "default"),
                )
            })
            .collect();
        let variant = ctx
            .with_entity_mesh_mut(ids[50], |mesh| {
                mesh.vertices[0].position[0] = 100.0;
            })
            .unwrap();
        for (index, id) in ids.into_iter().enumerate() {
            let entity_mesh = ctx.world.read().get(id).unwrap().mesh.clone().unwrap();
            let data = ctx.get_mesh_shared(&entity_mesh).unwrap();
            if index == 50 {
                assert_eq!(entity_mesh, variant);
                assert_eq!(data.aabb().max.x, 100.0);
            } else {
                assert!(Arc::ptr_eq(&original, &data));
            }
        }

        let world_json = serde_json::to_string(&*ctx.world.read()).unwrap();
        let variants_json = {
            let registry = ctx.asset_registry.read();
            let variants: std::collections::BTreeMap<_, _> =
                registry.entity_mesh_variants().collect();
            serde_json::to_string(&variants).unwrap()
        };
        let restored = EngineContext::new();
        *restored.world.write() = serde_json::from_str(&world_json).unwrap();
        let variants: std::collections::BTreeMap<String, MeshData> =
            serde_json::from_str(&variants_json).unwrap();
        for (name, mesh) in variants {
            restored
                .asset_registry
                .write()
                .restore_entity_mesh_variant(name, mesh);
        }
        assert_eq!(
            restored.get_mesh_shared(&variant).unwrap().aabb().max.x,
            100.0
        );
        assert_eq!(
            restored
                .world
                .read()
                .entities
                .values()
                .filter(|entity| entity.mesh.as_deref() == Some(&variant))
                .count(),
            1
        );
    }

    #[test]
    fn clearing_scene_invalidates_old_entity_handles_and_typed_rows() {
        let ctx = EngineContext::new();
        let (old_id, old_handle) = ctx
            .world
            .write()
            .spawn_with_handle(world::Entity::new("old"));
        ctx.world.write().typed_components.insert(old_id, 7_u32);
        ctx.clear_scene_and_release_assets();
        let mut world = ctx.world.write();
        let (_, new_handle) = world.spawn_with_handle(world::Entity::new("new"));
        assert_eq!(old_handle.index, new_handle.index);
        assert_ne!(old_handle.generation, new_handle.generation);
        assert!(world.get_by_handle(old_handle).is_none());
        assert!(world.typed_components.get::<u32>(old_id).is_none());
    }
}
