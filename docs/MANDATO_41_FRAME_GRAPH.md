# MANDATO 41 — Real Production Vulkan Frame Graph (`VulkanRenderer::render_frame`)

## Sequenza Reale dei Pass GPU e Hardware Timestamp Slots (`vk::QueryType::TIMESTAMP`, 1 ns/tick)

```mermaid
flowchart TD
    TS0["[TS 0] Frame Start"] --> SKIN["[TS 8..9] Compute Skinning (GPU Skinning)"]
    SKIN --> TS3["[TS 3] Pre-Shadow Setup End"]
    TS3 --> SHADOW["Shadow Atlas Pass (Cascaded / Spot / Point + PCSS Contact Hardening)"]
    SHADOW --> TS4["[TS 4] Shadow Atlas End"]
    TS4 --> SKY["HDRI / Physical Sky Backdrop Pass"]
    SKY --> TS5["[TS 5] Sky Backdrop End"]
    TS5 --> OPAQUE["Opaque 3D PBR Pass (GGX, Burley, Toksvig AA, GTAO Multi-Bounce, ClearCoat, Aniso, Sheen, SSS, Anime Cel, Rayleigh+Mie, Filmic Roll-Off, AgX/ACES/Neutral)"]
    OPAQUE --> TS6["[TS 6] Opaque Lighting End"]
    TS6 --> TRANS["Translucent (Glass Chromatic Dispersion) + GPU Particles"]
    TRANS --> TS7["[TS 7] Translucent & Particles End"]
    TS7 --> HIZ["Live Compute: Hi-Z Max-Depth Pyramid + GPU Occlusion Cull"]
    HIZ --> SSR["Live Compute: Screen-Space Reflections (Beauty Radiance + Fresnel + Edge/Roughness Fade -> ssr_out RGBA16F)"]
    SSR --> RESOLVE["Temporal Resolve Pass (raster_resolve.wgsl: Depth Dilation + YCoCg Variance Clipping + Karis + CAS + Energy-Conserving SSR Beauty Composite)"]
    RESOLVE --> TS1["[TS 1] Live Compute & Resolve End"]
    TS1 --> UI["Shared Vulkan UI Overlay Pass (egui / DragonGraphics Studio)"]
    UI --> TS2["[TS 2] Frame End -> Present / Screenshot Capture"]
```

## Risorse GPU Produttore -> Consumatore

| Risorsa | Formato | Produttore | Consumatore |
|---|---|---|---|
| `shadow_atlas` | `D32_SFLOAT` | Shadow Atlas Pass | `shaders.rs` (`sample_shadow_pcf` + `pcss_penumbra_radius`) |
| `scene_color` | `R8G8B8A8_UNORM` / `B8G8R8A8_UNORM` | Opaque + Translucent Pass | `live_passes.rs` (SSR radiance) & `raster_resolve.wgsl` (`scene`) |
| `scene_depth` | `D32_SFLOAT` | Opaque Pass | `live_passes.rs` (Hi-Z + SSR depth ray march) & `raster_resolve.wgsl` (`depth`) |
| `hiz_pyramid` | `R32_SFLOAT` | `live_hiz_downsample` | `live_hiz_cull` (GPU occlusion culling) |
| `ssr_out` | `RGBA16F` | `ssr_trace_main` (`SSR_HIERARCHICAL_WGSL`) | `raster_resolve.wgsl` (`ssr_tex`, `@binding(4)` — beauty composite + diagnostic mode 5) |
| `object_motion` | `RGBA16F` | `raster_motion.wgsl` | `raster_resolve.wgsl` (`object_motion`, `@binding(3)`) |
| `history_prev` / `history_next` | `RGBA16F` | `raster_resolve.wgsl` (ping-pong) | `raster_resolve.wgsl` (`history`, `@binding(2)`) |
| `swapchain_color` | Swapchain format | `raster_resolve.wgsl` + UI Overlay | `vkQueuePresentKHR` / `screenshot.rs` readback |
