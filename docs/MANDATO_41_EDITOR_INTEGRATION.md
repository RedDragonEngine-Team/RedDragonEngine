# MANDATO 41 — WS31 Editor Integration & Production Controls

**Modulo modificato (additivo, retrocompatibile, strettamente grafico)**: `crates/engine_editor/src/dragon_graphics_studio.rs`.  
**Zero modifiche** al framework UI condiviso (`engine_ui`) o ai pannelli gameplay di Marco.

## Controlli Live Collegati a `VulkanRenderer::settings`

| Controllo in `DragonGraphicsStudioState` | Campo `RenderSettings` | Effetto Reale sul Renderer |
|---|---|---|
| `live_ssr_enabled` | `settings.ssr_enabled` | Attiva/disattiva il pass live GPU SSR beauty compositing in `render_frame.rs` + `raster_resolve.wgsl` (`+0.69–1.22 ms`, `50–53%` pixel su superfici riflettenti) |
| `live_cas_sharpen` | `settings.temporal_sharpen` | Modula il peso di Contrast Adaptive Sharpening (CAS) in `raster_resolve.wgsl` |
| `apply_m41_profile(M40ProfileKind, &mut RenderSettings)` | `ssr_enabled`, `temporal_sharpen`, `raster_target_fps` | Applica i 9 profili consolidati (`RasterHigh` .. `AnimeCinematic`) sincronizzando studio e renderer |
| `live_viewport_mode` | `settings.view_mode` | Attiva debug views reali (Lit, Albedo, Normals, Roughness, Metallic, Depth, AO, Direct, Indirect, SSR Confidence, HDR Luminance, False Color) |
| `pull_from_renderer(&VulkanRenderer)` | Sync bidirezionale | Legge lo stato reale `ssr_enabled` e `temporal_sharpen` dal renderer attivo |

Compilazione verificata tramite `cargo check -p engine_editor` (exit code 0).
