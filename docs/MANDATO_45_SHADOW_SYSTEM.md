# MANDATO 45 — Scalable Shadows & Dual-Paraboloid Omnidirectional Verification (WS05)

- **True 360° Dual-Paraboloid Omnidirectional Point Light Shadows** (`17_omnidirectional_point_shadows`): Verified live in M45 with Hardware Early-Z & VVL `[0, 0, 0]`.
- **Active Dynamic PCSS Shadows** (`13_active_shadows_pcss`, `shadow_pass = true` every frame): **`3.397 ms` (`294.4 FPS`)** (improved from `3.888 ms` in M44!).
- **Virtual Shadow Maps:** Page translation and compute validation verified via `mandato30_vsm_atlas_translate_on_vulkan` (31/31 Vulkan GPU tests); full hardware VSM page feedback streaming remains tracked as future work.
