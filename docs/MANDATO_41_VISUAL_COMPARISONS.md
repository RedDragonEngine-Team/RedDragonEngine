# MANDATO 41 — WS29 Scientific Visual Comparisons (1920x1080 Real Vulkan Renderer)

Tutte le catture sono state acquisite dal renderer Vulkan realtime di produzione su **NVIDIA GeForce RTX 3060 12 GB** a **1920×1080** (`D:\rde-m41-evidence\screenshots\`, 46 file PNG complessivi inclusi heatmap e 4K).

## 1. Confronto SSR Beauty ON vs OFF (1920×1080, Camera/Luci/Esposizione Identiche)

| Scena | Pixel Modificati (%) | PSNR (dB) | SSIM | GPU OFF (ms) | GPU ON (ms) | Delta GPU (ms) | Evidenza |
|---|---:|---:|---:|---:|---:|---:|---|
| `05_reflective_glass_showroom` | **52.78%** | 17.57 | 0.7970 | 3.015 | 4.238 | +1.223 | `m41_ssr_off_*.png`, `m41_ssr_on_*.png`, `m41_ssr_delta_*.png` |
| `06_night_wet_neon_urban` | **50.90%** | 20.81 | 0.8709 | 3.790 | 4.478 | +0.688 | `m41_ssr_off_*.png`, `m41_ssr_on_*.png`, `m41_ssr_delta_*.png` |

> Dimostrazione inequivocabile: l'attivazione di SSR beauty compositing in `VulkanRenderer::render_frame` modifica oltre il **50% dei pixel** delle superfici riflettenti e bagnate con un costo reale misurato di `0.69–1.22 ms` a 1080p.

## 2. Confronto M40 Baseline (`c599ab2`) vs M41 Production (`1920×1080`, Asset Reali GLB)

| Scena (Asset Reale GLB) | Triangoli | Pixel Modificati (%) | PSNR (dB) | SSIM | MAE (0–255) | Delta Heatmap |
|---|---:|---:|---:|---:|---:|---|
| `01_modern_living_room` (`modernlivingroom.glb`) | 2.439.918 | 0.00% | 76.27 | 1.0000 | 0.00 | `m40_vs_m41_delta_01_modern_living_room.png` |
| `02_cozy_stone_house` (`Cozy Stone Village House.glb`) | 14.270.408 | **8.20%** | 39.94 | 0.9979 | 0.71 | `m40_vs_m41_delta_02_cozy_stone_house.png` |
| `03_fsb_operator_studio` (`fsb_operator.glb`) | 114.266 | **4.48%** | 44.68 | 0.9987 | 0.65 | `m40_vs_m41_delta_03_fsb_operator_studio.png` |
| `04_hardsurface_weapons_props` (`sword_08`, `mac10`, industrial) | 2.015.842 | **8.47%** | 43.23 | 0.9981 | 0.71 | `m40_vs_m41_delta_04_hardsurface_weapons_props.png` |
| `05_reflective_glass_showroom` | 2.000.160 | **10.95%** | 36.01 | 0.9934 | 1.21 | `m40_vs_m41_delta_05_reflective_glass_showroom.png` |
| `06_night_wet_neon_urban` | 3.004.756 | **7.92%** | 37.35 | 0.9947 | 0.88 | `m40_vs_m41_delta_06_night_wet_neon_urban.png` |
| `07_anime_cinematic_stylized` (`fsb_operator.glb` Toon) | 114.266 | **47.05%** | 37.26 | 0.9947 | 1.98 | `m40_vs_m41_delta_07_anime_cinematic_stylized.png` |
