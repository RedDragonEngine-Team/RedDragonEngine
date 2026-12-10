# Raster internal resolution

The project's Rendering settings default to Native AA at output resolution with dynamic resolution disabled. The Integrated GPU profile starts at 85% per axis and targets a 30 FPS GPU budget. Both the scale cap and target can be overridden. Shadows, GI, draw distance, LOD bias, texture mip bias, particles and reflections have separate controls.

The renderer shades the active rectangle of reusable offscreen color/depth attachments, then reconstructs the presentation viewport. UI renders at presentation resolution after the resolve. The output-size allocation trades peak memory for stable resizing without reallocations as the scale changes. Camera cuts and internal viewport changes invalidate temporal history.

Only a completed GPU timestamp can drive adaptation. On initial activation the controller waits eight samples. Above 115% of the budget it reduces resolution by five percentage points, then waits 30 samples. Below 72% it increases resolution by five percentage points, then waits 45 samples. The range is bounded by 50% and the user-selected cap. Fixed-scale comparisons use a zero FPS target.

Run the showcase in a window using:

```powershell
cargo run --release -p dragon_graphics_ultimate -- --mandato23 target/resolution 1280 720 128 resolution
```

Each case records GPU timestamps and internal-size transitions. The fixture checks that fixed resolution stays fixed, and compares the first 16 opaque HUD rows in each screenshot byte for byte. The stress case targets 240 FPS to exercise the controller. It does not represent expected frame delivery.

The [functional validation run](validation.json) used Intel Iris Xe, Vulkan core and synchronization validation, 1280 × 720 output, 32 warm-up frames and 64 measured frames per case. All six modes retained identical HUD pixels. Native rendered at 1280 × 720, the three fixed scaled modes at 960 × 540 and the 240 FPS case stepped down to 1088 × 612. No Vulkan validation messages were reported.

## Release measurements on Intel Iris Xe

Three consecutive runs of the Palermo Street showcase used the same executable, camera and case order, with validation disabled. Each case had 32 warm-up frames, 96 measured frames and a screenshot after timing. The table shows the median of the three run medians and the median of their individual p95 values. The [raw results](release.json) include per-run values and every resolution transition.

| Mode | Last internal resolution | Median GPU ms | p95 GPU ms |
|---|---:|---:|---:|
| Native, fixed 100% | 1280 × 720 | 10.20 | 14.51 |
| Spatial, fixed 75% | 960 × 540 | 7.33 | 9.79 |
| FXAA, fixed 75% | 960 × 540 | 5.96 | 6.35 |
| TAA, fixed 75% | 960 × 540 | 6.04 | 6.59 |
| Dynamic, 240 FPS stress | 960 × 540 | 6.93 | 7.88 |
| Integrated GPU, 30 FPS | 1088 × 612 | 8.42 | 9.96 |

Spatial reconstruction at 75% reduced median GPU time in each paired run. Run-to-run variance and fixed case ordering limit comparisons between AA algorithms. The integrated profile changes lighting and material sampling as well as resolution. All runs preserved the opaque HUD rows in the 1280 × 720 output.
