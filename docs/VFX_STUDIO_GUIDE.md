# Universal VFX Studio & Dynamic GPU Graph Guide

## 1. Declarative Authoring & Variants
Effects are defined as standalone `.vfx.json` assets referencing reusable modules (`rde.official.vfx_module.*`) and shared materials (`rde.official.vfx_material.*`).
- Create lightweight variants via `base_asset_id` + parameter overrides without duplicating textures, shaders, or meshes.
- Edit any file under `content/official/vfx/` without recompiling Rust.

## 2. Dynamic `VfxGraph` → WGSL → Vulkan 1.3 SPIR-V Compute Pipeline
`VfxGraph::compile_to_gpu_vfx_pass_spirv()` compiles any validated multi-node graph directly into a `GpuVfxComputePass`-compatible `cs_vfx_simulate` Vulkan 1.3 SPIR-V compute shader:
1. Runs constant folding, topological validation, and dead-node elimination.
2. Checks `VfxNodeKind::backend_support().gpu` on every live node and emits explicit diagnostics for CPU/Hybrid-only nodes (zero silent ignores).
3. Injects graph forces (`Gravity`, `Drag`, `WindForce`, `Vortex`, `Orbit`, `Attractor`, `ProceduralNoise`) and collisions (`PlaneBounce`, `SdfSphereCollision`) into the GPU compute kernel alongside atomic `alive_indices` compaction and overdraw-aware adaptive particle size attenuation.
4. `GpuVfxComputePass::swap_compute_graph(device, &graph)` caches compiled `vk::Pipeline`s by `content_hash` for zero-stall switching.
