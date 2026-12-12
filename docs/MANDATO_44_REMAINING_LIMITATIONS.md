# MANDATO 44 — Remaining Limitations & Next Priorities

1. **Stationary Reactive Translucent Glass Static MAD (`0.513` vs `< 0.25` target):** In `01_modern_living_room`, `1.59%` of pixels (translucent window glass) carry `reactive = true`, preventing full stationary accumulation on both DragonTemporal (`0.513`) and Intel XeSS-SR (`0.513`). Separating *moving-reactive* from *stationary-translucent* masks will drop static MAD below `0.25`.
2. **Raster Full `01_modern_living_room` (`17.41 ms` median vs `15.99 ms` M43+):** Expanding `SceneUniforms` to 32 lights + 32 GI probes + 16 occluders added ~1.4 ms in the 2.44M-triangle overdraw-heavy fragment shader (`Resolve/SSR/GTAO/TAA` improved `-10.3%` to `1.90 ms`). Moving `eval_world_dynamic_gi` and local light shading to a **deferred / clustered compute pass** (or depth pre-pass to eliminate overdraw) will push native 1080p Raster Full under `10 ms` (`100+ FPS`).
3. **External Vendor SDKs (`BLOCKED` / `HARDWARE_UNSUPPORTED`):** NVIDIA NRD and DLSS-SR/RR require official NVIDIA developer SDK packages & AppID; DLSS FG requires RTX 40/50 hardware.
4. **30-Minute Sustained Soak Test:** `NOT_TESTED` in this session.
