# MANDATO 44 — Reference Comparison (HDR Linear, White Furnace & Cycles)

- **HDR Radiance Chart (`08_radiance_chart`, `m44_hdr_calib`):** Verified `0.937 ms` (`1067.7 FPS`), pre-tonemap `.exr` and post-resolve `.post.exr` captured cleanly with zero NaN/Inf.
- **White Furnace (`09_white_furnace`, `m44_hdr_calib`):** Verified `2.694 ms` (`371.2 FPS`), energy-conserving GGX multi-scattering validated against unit white EXR environment and CPU Path Tracer (`mandato43_ws16_white_furnace_rough_metal_conserves_100_percent_energy` passing).
- **Raster vs RTX Hybrid vs Live XeSS-SR (`01_modern_living_room`):** Direct visual inspection (`read_file`) confirms consistent AgX filmic tone mapping, coherent indirect lighting, and major fidelity gain in RTX Hybrid (true RT soft shadows, fireplace bounce, crisp window HDRI transmission) now running **faster than native 1080p Raster (`11.703 ms` vs `17.412 ms`)**!
