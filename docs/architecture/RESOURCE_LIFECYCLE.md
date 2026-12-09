# RedDragonEngine — Resource Lifecycle

The `AssetRegistry` owns CPU mesh definitions through generational handles and shared `Arc<MeshData>` values. The renderer owns Vulkan buffers, images and descriptor sets. The physics scene owns Rapier bodies and colliders. CPU mesh accounting counts definitions resident in the registry. A snapshot held by another consumer can extend the lifetime of its allocation.

```mermaid
flowchart LR
    Import["Import / load scene"] --> Registry["Mesh registry: alias → mesh handle"]
    Registry --> World["World entity references mesh alias"]
    Registry --> GPU["Renderer owns native mesh buffers"]
    World --> Physics["Physics scene owns Rapier colliders"]
    Registry --> Inspector["Memory inspector via EngineContext and MCP"]
    GPU --> Retire["Deferred free after observed graphics submission completion"]
```

Shared definition editing through `with_mesh_mut` updates all aliases to that definition. An entity-specific edit assigns a derived alias only to that entity. Registration and removal maintain the forward and reverse alias relationship and advance the registry mesh version when a definition or binding changes. The renderer observes that version and reconciles stale GPU entries.

`EditorApp::reset_project_state` uses `EngineContext::clear_scene_and_release_assets` for the project reset. World entity references give a useful scene-level root set. Full dependency-aware retention requires roots from other consumers, including editor previews, prefabs, audio, scripts and pending jobs.

The 14B `ResourceLifecycleState` enum describes more stages than are driven by load operations. In particular `begin_in_flight_load` and its finish/fail/cancel counterparts have no production loader callers. They do not provide result sharing, cancellation tokens, generation checks or worker cleanup for imports already running on other paths. Texture and collider identifiers in core similarly do not imply centralized residency. Backend ownership remains authoritative.

Vulkan retirements use completed graphics submissions. An acquire retry can advance diagnostic frame counters without submitting or finishing any GPU work. A fence associated with a successful submission proves completion of earlier uses on the same queue.
