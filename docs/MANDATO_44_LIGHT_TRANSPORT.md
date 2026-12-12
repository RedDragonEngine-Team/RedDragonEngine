# MANDATO 44 — Advanced Multi-Bounce Light Transport & 32-Light Scalability (WS02 & WS03)

## WS02 — 3-Bounce Convergent Inter-Probe Radiosity
- Replaced the 1-step `O(8×8)` exchange with a **2-iteration convergent Neumann series** (`L_{k+1} = L_1 + (rho/pi) * T(L_k)`) over up to **32 probes** with strict physical energy conservation (`albedo` clamped `<= 0.82`) and **zero arbitrary white-point compensation hack**.
- Verified on `10_cornell_offscreen_gi` (`7.119 ms` Raster / `8.561 ms` RTX Hybrid), `11_two_rooms_door_closed` (`8.244 ms` / `8.587 ms`), `12_two_rooms_door_open` (`6.718 ms` / `7.794 ms`), and `18_multistory_scalable_gi` (`6.178 ms`).

## WS03 — Scalable 32-Light Direct & Area Lighting
- Expanded `SceneUniforms` local/area light arrays (`point_pos_rad`, `point_col_int`, `point_dir_type`, `point_spot_rect`) from **8 -> 32** active GPU lights fed by the 4,096-light importance culler (`light_culler.cull_and_prioritize(..., 32)`), supporting **Point, Spot, Rect, Disk, Sphere, and Tube** area lights with squared-distance early-out in `SCENE_WGSL`.
- Verified on `16_many_lights_32_clustered` (28 simultaneous colored lights across all 6 light types): **10.790 ms (`92.7 FPS`)** Raster Full, **5.085 ms (`196.7 FPS`)** Live XeSS UQ 104. Visual inspection confirms distinct Rect/Tube/Disk/Sphere/Spot/Point specular highlights on wet asphalt and hero spheres.
