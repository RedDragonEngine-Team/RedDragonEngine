# RedDragonEngine — Frame Pipeline & Scheduling

```mermaid
flowchart LR
    HOST["Standalone / Editor Play in Editor"] --> INPUT["Input and host-specific orchestration"]
    INPUT --> SIM["GameSession: fixed physics and scheduled simulation"]
    SIM --> WORLD["World, RenderChangeJournal and WorldAccel"]
    WORLD --> RS["RenderSceneCache and Vulkan scene passes"]
    HOST --> EGUI["egui layout, text and texture deltas"]
    EGUI --> ADAPTER["Flatten egui meshes into reusable CPU scratch storage"]
    BENCH["Retained UI benchmark"] --> PAINT["UiLayoutCache → UiPaintCompiler"]
    PAINT --> UI["Shared Vulkan UI pass"]
    ADAPTER --> UI
    RS --> UI
    UI --> PRESENT["Submit and present"]
    PRESENT --> PROF["Per-frame profiler and GPU timestamps"]
```

In `347776e`, the retained UI CPU cache skipped layout and tessellation for unchanged input. Only `engine-cli bench-ui` called `build_tight_ui_primitives`. `VulkanRenderer::render_frame` still flattened egui meshes and wrote both buffers every frame. The reported 2.07 MB came from paint geometry size, while the Vulkan vertex layout then used 32 bytes per vertex. With 79,620 vertices and 119,430 indices, the renderer's full write was 3,025,560 bytes before any batch-local duplication.

The shared Vulkan UI pass now uses 20-byte vertices. Retained input presents a geometry revision directly. Once every active frame slot contains that revision, unchanged geometry skips buffer comparisons and writes. The egui adapter still processes incoming primitives, reuses CPU scratch storage and compares buffer contents with the shadow of each frame slot. A comparison can produce no write, a dirty span, or a full write on growth. A slot fence is required before either buffer can be written or replaced. Scissor, texture binding and draw ranges are evaluated for the current submission.

The profiler counts actual mapped UI writes, bytes avoided, copies and allocations. Hidden swapchain benchmark timings are specific to the machine and distinguish host-visible writes from transfer-queue traffic.

Static world extraction can reuse the render-scene snapshot while the world, material and mesh revisions remain stable. Camera motion, shadows, light state, VFX and swapchain operations have their own costs. Refer to the benchmark and profiler for the workload being measured.

The audio control thread owns construction, switch and teardown of the CPAL stream. CPAL manages the callback thread. The mixer uses a nonblocking state lock and outputs silence on contention. Deferred voice retirement moves PCM and tags out of the callback without growing the queue.
