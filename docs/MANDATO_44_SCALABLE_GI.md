# MANDATO 44 — Scalable Dynamic Global Illumination 2.0 (WS01)

- **Architecture:** Upgraded the camera-independent 3D World-Space Bounce Probe Volume (`scene_uniforms.wgsl`, `vulkan_renderer.rs`, `render_frame.rs`, `shaders.rs`) from `8` probes / `4` AABB occluders to **32 probes / 16 AABB occluders** (supporting vertical wall dividers, dynamic doors, and multi-story floor slabs).
- **Spatial Deduplication & Pre-Occlusion Importance Culling:** Prevents redundant probe clustering in dense single-room scenes (`2.5 m` separation when `entities > 256`, `1.25 m` in multi-room buildings) and skips `gi_segment_occluded` ray-AABB tests when unoccluded probe contribution is `<= 0.008` linear radiance.
- **Validation (`18_multistory_scalable_gi`, 2-story, 6 rooms, 4 colored walls + 6 dividers/floor slab):**
  - 1080p Raster Full: **6.178 ms (`161.9 FPS`)**, `p99 = 6.207 ms`.
  - 1080p Live XeSS UQ 104: **4.431 ms (`225.7 FPS`)**.
  - Verified visually via `read_file`: clean multi-bounce diffuse color bleeding isolated by floor slab and room partitions, zero sky leak.
