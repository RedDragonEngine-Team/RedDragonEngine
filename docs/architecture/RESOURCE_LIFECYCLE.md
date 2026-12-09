# RedDragonEngine — Unified Resource Lifecycle

Single authoritative coordination via `engine_core::asset_registry::AssetRegistry` (generatively indexed via `slotmap`, content-deduplicated via 256-bit `blake3::ContentHash`).

```mermaid
stateDiagram-v2
    [*] --> Unloaded
    Unloaded --> Queued : request_asset
    Queued --> Loading : begin_in_flight_load (coalesced)
    Loading --> Decoding : disk / pack read
    Decoding --> Uploading : staging ring transfer
    Uploading --> Ready : finish_in_flight_load
    Loading --> Failed : I/O or parse error (fail_in_flight_load)
    Loading --> Cancelled : scene switch / cancel (cancel_in_flight_load)
    Failed --> Unloaded : retry / reset
    Cancelled --> Unloaded : cleanup
    Ready --> Evicting : LRU budget or scene release
    Evicting --> Unloaded : remove_mesh_by_handle (RAM reclaimed)
```

## Production Integration Points
- **Content Deduplication**: Identical geometry registered under different aliases shares a single `MeshHandle` & `Arc<MeshData>`. Copy-on-write (`with_mesh_mut`) detaches a private copy only if mutated.
- **In-Flight Load Coalescing**: `begin_in_flight_load` prevents duplicate concurrent loads; `fail_in_flight_load` and `cancel_in_flight_load` guarantee no asset can ever remain stuck in-flight.
- **Safe Scene Transitions**:
  - `EngineContext::clear_scene_and_release_assets()` (wired into `EditorApp::reset_project_state` and runtime transitions) clears entities, invalidates ECS caches, and releases all unpinned meshes.
  - `EngineContext::reclaim_unreferenced_scene_assets()` inspects live `World` entity mesh references and evicts **only** unpinned meshes no longer referenced by any active entity.
- **Live Telemetry**: `EngineContext::memory_inspector_snapshot(top_n)` & MCP tool `engine.memory_inspector` expose real resident RAM, peak RAM, deduplicated alias savings, and top costliest assets.
