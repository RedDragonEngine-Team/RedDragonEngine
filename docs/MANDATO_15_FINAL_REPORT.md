# MANDATO 15 — NEXT-GENERATION VFX ENGINE, GPU PARTICLES, ANIME COMBAT FX & VISUAL AUTHORING — FINAL REPORT

- **Branch**: `modifiche-marco`
- **Base Commit**: `347776e` (Mandato 14B)
- **Hardware**: Windows 11, Intel Core i5-1145G7 (4C/8T), 15.73 GB RAM, Intel(R) Iris(R) Xe Graphics (Vulkan 1.3), Rust `1.100.1` (`--release`).
- **Artifacts**:
  - Real Vulkan GPU & CPU VFX Benchmark JSON: [mandato15_vfx_bench.json](benchmarks/mandato15_vfx_bench.json)
  - Real Vulkan 3D Showcase Render PNG: [mandato15_vfx_showcase.png](screenshots/mandato15_vfx_showcase.png)

---

## 1. Architecture Summary (Before vs After)

| Area | Before (Mandato 14B) | After (Mandato 15) |
|---|---|---|
| **GPU Particle Simulation (§4)** | WGSL -> SPIR-V shader compilation only; simulation ran solely on CPU `SoaParticleBuffer` with full per-frame CPU->GPU vertex/particle packing. | Real Vulkan 1.3 **`GpuVfxComputePass`** (`crates/engine_render/src/vulkan/gpu_vfx_pass.rs`): persistent GPU `GpuVfxParticle` SSBO (64 B/particle), GPU-side dead-particle respawn, gravity, drag, vortex, procedural turbulence, floor bounce, HDR color-over-life, atomic `VkDrawIndirectCommand` counting, and real `vkCmdDispatch` with **only `112 bytes/frame` CPU upload** (zero per-frame particle upload!). |
| **CPU Parallel Threshold (§33)** | `PARALLEL_THRESHOLD = 8_192`, `CHUNK = 8_192` caused an unbalanced 2-chunk rayon wake-up cliff at 10,000 particles. | Tuned empirically to `PARALLEL_THRESHOLD = 32_768`, `CHUNK = 16_384` in `soa_sim.rs`: 10,000 particles now runs in **`0.0461 ms`** (`216.7 M/s`, exact 1:1 linear throughput with 1,000 particles!). |
| **VFX Graph Compiler Matrix (§5)** | Unsupported GPU nodes silently fell back without explicit diagnostics. | Added `VfxNodeKind::backend_support() -> VfxNodeBackendSupport` (`cpu`, `gpu`, `hybrid`, `reason`) in `graph.rs`. |
| **Universal Typed Parameters, Curves & Shapes (§6–§8)** | Limited `NiagaraUserParams` string maps. | Added `VfxParamBlock` with compile-time resolved `ParamSlotId(u16)` (zero per-particle string lookup, NaN rejection, min/max clamping), `VfxCurve` (Linear/Step/Smooth/Hermite, Clamp/Loop/PingPong, LUT64), `VfxHdrGradient` (true HDR intensity > 1.0), and 16 deterministic `EmissionShape` generators (`Torus`, `Helix`, `Spiral`, `Capsule`, `Cone`, `Arc`, `Ring`, `SkeletalSocket`, etc.). |
| **Anime Energy, 3D Geometry & Shaders (§9–§18)** | Billboard-focused emitters. | Added 13-layer `EnergyLayerFlags`, reusable procedural 3D `MeshData` generators (`generate_crescent_slash_mesh`, `generate_energy_beam_mesh`, `generate_shockwave_ring_mesh`, `generate_vortex_tornado_mesh`), and `STYLIZED_ANIME_VFX_WGSL` (cel-banded Fresnel + animated UV noise dissolve + HDR emissive, compiled & validated to Vulkan 1.3 SPIR-V). |
| **8 Original Showcases A–H, Combat & Audio-Reactive (§28–§31)** | Generic preset catalog only. | Implemented all **8 original Showcases** (`GoldenAscension`, `AzureVortexSphere`, `AstralBeam`, `CrimsonCrescent`, `VioletThunder`, `MeteorImpact`, `PhantomStep`, `CelestialBarrier`), `CombatVfxEventKind` (16 events) + `CombatVfxContext`, and lock-free `AudioReactiveSnapshot` driving `ParamSlotId`s outside the RT audio callback. |

---

## 2. Real Hardware Benchmarks: CPU SoA vs Vulkan 1.3 Persistent GPU Compute (`--release`)

Measured on **Intel(R) Iris(R) Xe Graphics** (hidden `.with_visible(false)` Vulkan 1.3 context, real `vkCmdDispatch` + hardware Vulkan GPU timestamp queries):

| Particles | CPU SoA Step (`soa_sim.rs`) | CPU Pack GPU (`pack_gpu_ms`) | CPU Total (Sim + Pack) | **Real Vulkan GPU Compute (`vkCmdDispatch`)** | GPU Throughput | Persistent VRAM | GPU Per-Frame CPU Upload |
|---:|---:|---:|---:|---:|---:|---:|---:|
| **1,000** | `0.0046 ms` | `0.0132 ms` | `0.0178 ms` | **`0.0187 ms`** (16 wg) | `53.6 M/s` | `0.06 MB` | **`112 B`** |
| **10,000** | **`0.0461 ms`** (`216.7 M/s`) | `0.0979 ms` | `0.1440 ms` | **`0.0544 ms`** (157 wg) | **`183.9 M/s`** | `0.61 MB` | **`112 B`** |
| **100,000** | `0.5553 ms` | `1.0226 ms` | `1.5779 ms` | **`0.5808 ms`** (1,563 wg) | **`172.2 M/s`** | `6.10 MB` | **`112 B`** (vs `3.05 MB`) |
| **500,000** | `3.9865 ms` | `6.8990 ms` | `10.8855 ms` | **`4.1397 ms`** (7,813 wg) | **`120.8 M/s`** | `30.52 MB` | **`112 B`** (vs `15.26 MB`) |
| **1,000,000** | `8.4498 ms` | `13.0598 ms` | `21.5096 ms` | **`8.6245 ms`** (15,625 wg) | **`115.9 M/s`** | `61.04 MB` | **`112 B`** (vs `30.52 MB`) |

### Additional VFX Subsystem Timings (`mandato15_vfx_bench.json`)
- **SPIR-V Shader Cache**: `1.731 ms` uncached → **`0.0053 ms`** cached (`326×` speedup).
- **Branched Lightning (50 bolts, 2,517 segments)**: **`0.102 ms`**.
- **Ribbon Trail (256 pts, 510 tris)**: **`0.0156 ms`**.
- **10k Multi-Strategy Collisions (SDF + AABB + Heightfield)**: **`0.244 ms`**.
- **Editor Timeline Scrub (2,048 particles O(1) cache)**: **`0.262 µs`**.

---

## 3. Real Visual Validation & Honest Limitations (§39, §43)

- **Real Vulkan Screenshot**: All 8 procedural 3D Showcase geometries were rendered through the live `VulkanRenderer` and captured to [mandato15_vfx_showcase.png](screenshots/mandato15_vfx_showcase.png).
- **Honest Limitations / Open Items**:
  - **Vulkan Validation Layers**: LunarG Vulkan SDK is not installed on this laptop (`VK_LAYER_KHRONOS_validation` cannot be executed locally).
  - **GPU Indirect Particle Draw Pass**: `GpuVfxComputePass` populates `GpuVfxIndirectCmd` atomically on GPU and executes full persistent GPU simulation; binding `indirect_cmd_ssbo` directly into a dedicated instanced billboard/mesh graphics pass in `render_frame.rs` (alongside the existing dual-batch CPU path) is the next integration step.
  - **OpenVDB / NanoVDB**: Volumetric grid data structures (`SparseVolumeGrid`) exist, while full binary `.vdb` tree decoding remains an optional future importer.
