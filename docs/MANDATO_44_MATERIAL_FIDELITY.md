# MANDATO 44 — Material Fidelity, Multi-Scale AO & Grazing Optics (WS06 & WS12)

- **WS06 Depth-Adaptive Dual-Scale GTAO (`raster_resolve.wgsl`):** Upgraded fixed 14 cm / 68 cm radii to camera-distance-adaptive radii (`dist_scale = clamp(0.65 + cam_dist * 0.085, 0.72, 2.25)`) using 4 interleaved directions (8 taps, temporally super-sampled by DragonTemporal) + 6-step IGN contact shadows + Jimenez multi-bounce colored AO.
- **Material & Optical Verification:**
  - `14_layered_glass_optics`: **7.029 ms (`142.3 FPS`)** — Beer-Lambert absorption, dual-interface Snell refraction, Fresnel reflections.
  - `15_colored_grazing_materials`: **5.776 ms (`173.1 FPS`)** — Burley diffuse, GGX multi-scattering, clearcoat, grazing-angle Fresnel response.
  - `01_modern_living_room`: Verified via `read_file` in Raster, XeSS, and RTX Hybrid — natural leather/fabric/wood/marble differentiation, zero plastic sheen.
