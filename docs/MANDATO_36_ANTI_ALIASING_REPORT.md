# Mandato 36 — Raster Anti-Aliasing Baseline

Status: partial, captured on 2026-12-11. This report records a live Vulkan baseline; it is not production quality sign-off.

## Method

The `--mandato36-aa` route in `dragon_graphics_ultimate` renders one calibration scene through the live Vulkan swapchain using Native, FXAA, and TAA. The scene includes repeated thin fence bars, diagonal cables and slats, metal spheres, ground contact, and a moving sphere. It captures a 24-frame TAA sequence while orbiting the camera and moving the sphere. Captures use AgX, exposure 1, render scale 1, and temporal sharpening 0. TAA receives 12 warmup frames before its static capture.

Each run writes non-overwriting evidence under `docs/benchmarks/mandato36/AntiAliasing/<tag>/`: source captures, a three-mode contact sheet, identical-region nearest-neighbor crops at 2x/4x/8x, a shared 4x crop sheet, 24 motion frames, and a JSON report. The JSON includes renderer resolve counters for every temporal capture so motion-vector activity can be examined alongside the images.

## Initial live run

Run tag: `baseline-20261211`. GPU: NVIDIA GeForce RTX 3060. Extent: 1440x860. Vulkan validation layers were inactive. Native, FXAA, and TAA static captures each completed; the TAA capture reported history use.

| Comparison | PSNR | SSIM |
|---|---:|---:|
| Native vs FXAA | 38.902 dB | 0.997826 |
| Native vs TAA | 35.530 dB | 0.995048 |
| FXAA vs TAA | 37.541 dB | 0.996917 |

The 24-frame TAA sequence contained no blank or corrupt images. Mean inter-frame SSIM was 0.990154, minimum 0.988236, mean MAE 0.8654/255, and alternating flicker fraction 0.003865. The analyzer passed its configured checks. These inter-frame values include actual camera and object motion and are not motion-compensated flicker scores.

The verified rerun is `baseline-20261211d`. Its 24 per-capture resolve samples show `moving_draws = 1` on 23 frames and `0` on the initial frame before the sphere changed position; temporal history was used on all frames. This confirms that the moving sphere enters the renderer's motion-vector pass after its first transform update. The rerun metrics were mean inter-frame SSIM 0.990180, minimum 0.988261, mean MAE 0.8647/255, alternating flicker fraction 0.003866, and zero blank/corrupt images.

Evidence: [verified capture report](benchmarks/mandato36/AntiAliasing/baseline-20261211d/anti_aliasing_capture_report.json), [three-mode contact sheet](benchmarks/mandato36/AntiAliasing/baseline-20261211d/native_fxaa_taa_contact_sheet.png), and [shared 4x edge crop sheet](benchmarks/mandato36/AntiAliasing/baseline-20261211d/native_fxaa_taa_edge_crop_4x_contact_sheet.png).

## Scope and next work

This baseline confirms that the live raster path can produce comparable mode captures and a temporal diagnostic sequence on the available GPU. It does not establish image-quality superiority, eliminate ghosting across varied scenes, or validate the renderer with Vulkan validation layers. The verified capture includes resolve counters and identical crops for all modes. Further work should add representative production scenes and motion-compensated temporal analysis.

## Translucency reactive-mask follow-up

The TAA resolve now writes a reactive marker for visible translucent draw items into the object-motion buffer. Translucent pixels use camera reprojection and reduce history feedback to 12% of the normal value. The pass is forced to run while translucent geometry is present, including when switching into TAA with an already-valid history. The calibration scene now includes a translucent glass panel.

Run tag: `reactive-glass-20261211e`. On the same RTX 3060 at 1440x860, the capture report records one translucent item and one reactive draw in the TAA pass; all 24 motion captures report a reactive draw and the moving sphere produces an object-motion draw in 23/24. The 24-frame analyzer passed with mean inter-frame SSIM 0.990712, minimum 0.988523, mean MAE 0.8539/255, flicker fraction 0.003815, and zero blank/corrupt frames. These values use the glass-enhanced scene, so they cannot be compared as an isolated before/after quality test against the earlier scene.

Evidence: [reactive-mask capture report](benchmarks/mandato36/AntiAliasing/reactive-glass-20261211e/anti_aliasing_capture_report.json), [Native/FXAA/TAA contact sheet](benchmarks/mandato36/AntiAliasing/reactive-glass-20261211e/native_fxaa_taa_contact_sheet.png), and [shared 4x edge crops](benchmarks/mandato36/AntiAliasing/reactive-glass-20261211e/native_fxaa_taa_edge_crop_4x_contact_sheet.png).

Current limitation: the mask covers the projected geometry of a translucent draw item rather than sampling its per-pixel alpha texture. It is conservative for textured glass, hair cards, and particles. A material-aware alpha/reactive path and a dedicated reactive-mask debug view remain open.
