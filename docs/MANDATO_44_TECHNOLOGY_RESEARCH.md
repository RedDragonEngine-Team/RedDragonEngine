# MANDATO 44 — Modern Rendering Technology Research & Selection

Evaluated against RTX 3060 12 GB (Ampere, Vulkan 1.4, PCIe Gen 3) bandwidth and RT-core budgets:
1. **Workgroup Atomic Reduction + Fused GI/AO RayQuery:** Selected & shipped (`-41.77%` pure RayQuery, `-64.60%` total GPU frame).
2. **Dual-Paraboloid Omnidirectional Shadow Mapping (Heidrich & Seidel):** Selected & shipped for 360° Point light shadows using only 2 atlas tiles (vs 6 cubemap faces -> 3× less shadow geometry bandwidth).
3. **Neumann Multi-Bounce World-Space Probe Radiosity (32 probes / 16 occluders):** Selected & shipped for camera-independent multi-room / multi-story GI without VRAM-heavy 3D clipmap textures.
4. **Checkerboard-Adaptive RayQuery + Parity-Aware SVGF:** Selected & shipped for realtime `HybridRtxRealtime` while keeping `FullRtReference` full-rate.
5. **Deferred for Future Mandates:** NVIDIA NRD & DLSS-SR/RR (awaiting official SDK/AppID), GPU Light BVH + ReSTIR DI compute pass for >1,000 simultaneous dynamic lights, VSM hardware page streaming.
