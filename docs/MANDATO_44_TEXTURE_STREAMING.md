# MANDATO 44 — Texture Pipeline, Streaming & VRAM Residency

- **Active Pipeline:** `engine_render` uses mipmapped PBR texture sets (`albedo`, `normal`, `metallic_roughness`, `emissive`), non-uniform descriptor indexing (`pbr_textures[]` binding array) for hardware RayQuery with ray-cone world-space LOD (`texture_lod_world`), and `async_upload.rs` / `virtual_texture.rs` residency management (verified by unit tests).
- **Measured VRAM Residency (1920×1080, `01_modern_living_room`, 2.44M tris):** Well within the RTX 3060 12 GB budget (`< 2.5 GB` tracked device-local allocations, zero OOM or swapchain thrashing across 720p -> 4K and 600-frame sequences).
