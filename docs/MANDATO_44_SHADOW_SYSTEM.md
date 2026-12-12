# MANDATO 44 — True Omnidirectional Point Light Shadows & Shadow Quality (WS04 & WS05)

## WS04 — True 360° Dual-Paraboloid Omnidirectional Point Light Shadows
- **Root Fix:** Removed `camera.target` aiming for Point light shadows in `render_frame.rs`. When `max_local_shadows >= 2`, the primary shadow-casting Point/Sphere/Tube light is allocated **Tile 1 (`+Z` front hemisphere, `alpha_params.w = +R`)** and **Tile 2 (`-Z` back hemisphere, `alpha_params.w = -R`)** using `Mat4::from_translation(-light_pos)` and sphere-distance caster culling, leaving Tile 3 available for a secondary Spot/Rect caster.
- **Shader Implementation:** `SHADOW_WGSL::project_shadow_vertex` projects vertices onto the paraboloid hemisphere `xy = d.xy / (d.z * hemi + 1.0)`, `z = dist / max_r`; `SCENE_WGSL::sample_point_omnidirectional_shadow` selects the hemisphere by `d.z >= 0.0` and applies distance- & slope-adaptive normal bias + 8-tap IGN Vogel PCF.
- **360° Orbit Proof (`17_omnidirectional_point_shadows`):** Captured at `0°, 90°, 180°, 270°` (`m44_prod_17_omnidirectional_point_shadows_deg000..270.png`). Visual inspection confirms radial shadows cast past all 8 pillars and 8 spheres across the full 360° circle, remaining 100% locked in world space as the camera orbits.
- **Performance:** `4.711 ms` (`212.3 FPS`) Raster Full; `6.529 ms` (`153.2 FPS`) RTX Hybrid; Khronos VVL `[0, 0, 0]`.

## WS05 — Active PCSS & Shadow Atlas
- `13_active_shadows_pcss` (dynamic animated pendulum forcing `shadow_pass = true` every frame): **3.888 ms (`257.2 FPS`)** Raster Full (down from `4.611 ms` in M43 Plus, `-15.7%`).
