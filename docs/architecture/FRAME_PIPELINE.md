# RedDragonEngine — Frame Pipeline & Scheduling

End-to-end execution flow of a single frame across Unified Runtime (`GameSession`) and Vulkan 1.3 Multi-FIF Renderer.

```mermaid
flowchart LR
    IN["1. InputRouter & Window Events"] --> SIM["2. Fixed Timestep Simulation (GameSession: Physics, AI, Combat, Vehicles)"]
    SIM --> BP["3. Blueprint VM (Safe Mutex PureMemoTable, per-event clear)"]
    BP --> ANIM["4. Skeletal Animation & Pose Cache"]
    ANIM --> ECS["5. ECS RenderChangeJournal (Dirty Transforms & Hierarchy)"]
    ECS --> CACHE["6. Persistent RenderSceneCache (O(dirty) Incremental Update)"]
    CACHE --> UI["7. Retained UiLayoutCache & UiPaintCompiler (O(dirty_widgets), Tight Vertex Slice)"]
    UI --> VK["8. Vulkan 1.3 Multi-FIF (Compute Cull -> Multi-Draw Indirect -> Shadow -> Geometry -> UI Pipeline)"]
    VK --> PRES["9. Swapchain Present (FIFO / MAILBOX / IMMEDIATE, Uncapped FPS)"]
    PRES --> PROF["10. Profiler & GPU Timestamp Query Readback"]
```

## Key Zero-Waste Properties
- **Static Scenes**: `RenderChangeJournal` emits 0 events -> `RenderSceneCache` performs `~0.0006 ms` CPU work and `0` SSBO uploads.
- **Static UI**: `UiLayoutCache` & `UiPaintCompiler` return cached draws in `~0.01 µs` (`0` layout rebuilds, `0` tessellation, `0` vertex uploads).
- **Audio Real-Time Isolation**: `LiveAudioMixer` runs on the OS audio callback thread using non-blocking `try_lock()` and zero heap allocation, completely decoupled from the main/render frame cadence.
