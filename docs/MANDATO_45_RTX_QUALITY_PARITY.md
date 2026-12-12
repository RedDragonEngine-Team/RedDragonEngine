# MANDATO 45 — RTX Quality Parity & Performance Verification (WS12)

- **Performance Maintained:** 5× alternating median on `01_modern_living_room` (1080p, 2.44M tris) is **`11.729 ms` (`85.3 FPS`)**, pure RayQuery pass **`11.492 ms`**, matching M44 (`11.703 ms`) with Khronos VVL **`[0, 0, 0]`**.
- **Quality Parity:** Verified full PBR materials, ClearCoat, 2-interface Snell glass + Beer-Lambert volume absorption, RT soft shadows, RT GI + fused Contact AO, HDRI/IBL window transmission, and checkerboard-aware SVGF denoising. Note: Raster-only screen-space decals/billboard VFX remain on the Raster path when `HybridRtxRealtime` replaces 100% of the viewport (documented honestly in `MANDATO_45_REMAINING_LIMITATIONS.md`).
