# MANDATO 43 — WS19 & WS21: Visual Comparisons, Multi-Resolution & Delta Analysis

**Worktree:** `D:\RedDragonEngine-M42` (`feature/mandato-43-advanced-light-transport`)  
**Directory Catture & Confronti Affiancati:** `D:\rde-m43-evidence\comparisons\`, `D:\rde-m43-evidence\full_m43\screenshots\`, `D:\rde-m43-evidence\gi_on\screenshots\`

---

## 1. Elenco Completo delle Scene Certificate a `1920×1080` (e Multi-Risoluzione fino a `4K`)

Tutte le catture sono prodotte dal `VulkanRenderer` reale sulla **NVIDIA GeForce RTX 3060 12 GB** in build `--release`:

| Scena | Risoluzione | Triangoli | File Cattura Principale (`D:\rde-m43-evidence\...`) |
|---|---|---:|---|
| **`01_modern_living_room`** *(Camera interna `CineCameraActor0`)* | `1280×720`, `1920×1080`, `2560×1440`, **`3840×2160` (4K)** | `2.439.918` | `full_m43/screenshots/m43_prod_01_modern_living_room.png` (+ `.exr`, `.post.exr`, `res_1440p/`, `res_4k/`) |
| **`01_modern_living_room` (RTX Hybrid)** | `1920×1080` | `2.439.918` | `hdr_rtx/screenshots/m43_prod_01_modern_living_room.png` (+ `.exr`) |
| **`01_modern_living_room` (Live XeSS UQ 104 & Q 103)** | `1280×720 -> 1080p`, `1130×636 -> 1080p` | `2.439.918` | `benchmarks/rep1_xess_uq104/screenshots/...png`, `rep1_xess_q103/screenshots/...png` |
| **`02_cozy_stone_house`** *(Esterno architettonico 14.2M tris)* | `1920×1080` | `14.270.408` | `full_m43/screenshots/m43_prod_02_cozy_stone_house.png` |
| **`03_fsb_operator_studio`** *(Figura intera + Portrait volto)* | `1920×1080` | `114.266` | `full_m43/screenshots/m43_prod_03_fsb_operator_studio.png`, `portraits/screenshots/...png` |
| **`05_reflective_glass_showroom`** | `1920×1080` | `2.000.160` | `full_m43/screenshots/m43_prod_05_reflective_glass_showroom.png` |
| **`06_night_wet_neon_urban`** | `1920×1080` | `3.004.756` | `full_m43/screenshots/m43_prod_06_night_wet_neon_urban.png` |
| **`07_anime_cinematic_stylized`** *(Figura intera + Portrait)* | `1920×1080` | `114.266` | `full_m43/screenshots/m43_prod_07_anime_cinematic_stylized.png`, `portraits/screenshots/...png` |
| **`08_radiance_chart`** *(Raster + RTX + PT 64..512 SPP)* | `1920×1080` / `320×180` | `72` | `hdr_raster/screenshots/m43_prod_08_radiance_chart.exr` & `.post.exr` |
| **`09_white_furnace`** *(Raster + PT 64..512 SPP vs Cycles)* | `1920×1080` / `320×180` | `216` | `hdr_raster/screenshots/m43_prod_09_white_furnace.exr` & `pt_8_spp512.exr` |
| **`10_cornell_offscreen_gi`** *(Sorgente dietro la camera)* | `1920×1080` | `1.080` | `gi_on/screenshots/m43_prod_10_cornell_offscreen_gi.png` vs `gi_off/...` |
| **`11_two_rooms_door_closed`** *(Verifica zero light leak)* | `1920×1080` | `1.920` | `gi_on/screenshots/m43_prod_11_two_rooms_door_closed.png` |
| **`12_two_rooms_door_open`** *(Trasporto GI attraverso porta)* | `1920×1080` | `1.920` | `gi_on/screenshots/m43_prod_12_two_rooms_door_open.png` |
| **`13_active_shadows_pcss`** *(Ombre attive + sbarre 4.5cm)* | `1920×1080` | `114.266` | `full_m43/screenshots/m43_prod_13_active_shadows_pcss.png`, `debug_shadow/...` |
| **`14_layered_glass_optics`** *(3 lastre vetro sovrapposte)* | `1920×1080` | `1.980` | `full_m43/screenshots/m43_prod_14_layered_glass_optics.png` |
| **`15_colored_grazing_materials`** *(Oro, Rame, ClearCoat 76°)* | `1920×1080` | `21.024` | `full_m43/screenshots/m43_prod_15_colored_grazing_materials.png` + `pt_14_spp512.exr` |

---

## 2. Sintesi delle Coppie Comparative Affiancate e Mappe di Differenza (`×4`)

Generate programmaticamente in `D:\rde-m43-evidence\comparisons\`:

| Confronto Affiancato (`comparisons/*.png`) | Luma Media `A -> B` | MAD Luma (`0–255`) | Pixel `|ΔY| > 4` | PSNR (`dB`) | Interpretazione Visiva |
|---|---:|---:|---:|---:|---|
| **`m42_vs_m43_living_room.png`** *(M42 `finalLook` vs M43 `full_m43`)* | `159.85 -> 146.61` | `17.55` | `29.96%` | `15.86 dB` | Eliminata la velatura grigia della finestra (`+93%` gradiente finestra), ombre di contatto GTSO più profonde sotto divano e tavolino, pieghe tenda `+58.8%` contrasto. |
| **`cornell_gi_off_vs_on.png`** *(Cornell Off-Screen GI OFF vs ON)* | `129.52 -> 155.05` | `25.57` | `84.39%` | `16.91 dB` | Trasporto diffuso reale da sorgenti situate dietro il frustum camera + color bleeding rosso/verde sui blocchi bianchi. |
| **`two_rooms_closed_vs_open.png`** *(Porta Chiusa vs Porta Aperta)* | `36.75 -> 57.24` | `21.18` | `31.05%` | `13.97 dB` | A porta chiusa l'occlusore Kay-Kajiya AABB blocca la luce indiretta della Stanza A; all'apertura il rimbalzo corallo illumina Stanza B (`+55.8%`). |
| **`living_room_gi_off_vs_on.png`** *(Soggiorno GI OFF vs ON)* | `135.59 -> 146.61` | `14.67` | `68.10%` | `18.89 dB` | Riempimento morbido delle zone in ombra e rimbalzo cromatico del parquet/tappeto senza appiattire le cavità. |
| **`ssr_off_vs_on_05_reflective_glass_showroom.png`** | `102.24 -> 102.95` | `1.77` | `7.07%` | `27.52 dB` | Riflessi inter-oggetto con sostituzione energetica dell'IBL e filtro ray-cone dipendente da rugosità. |
| **`taa_vs_xess_uq104.png`** *(Nativo 1080p vs XeSS 720p→1080p)* | `146.70 -> 131.13` | `18.10` | `70.25%` | `18.21 dB` | Ricostruzione neurale Intel XeSS DP4a completa da `1280×720` con `+31.5%` FPS GPU e ottima stabilità temporale (`MAD = 0.439`). |

### Crop Nativi `480×320` sul Soggiorno (`crop_m42_vs_m43_*.png`)
- **`crop_m42_vs_m43_window.png`**: sparisce la patina lattiginosa grigia su `window_surface_57`; i riflessi Fresnel e lo sfondo HDRI raddoppiano il gradiente (`0.492 -> 0.950`).
- **`crop_m42_vs_m43_curtain.png`**: le pieghe verticali recuperano micro-contrasto tridimensionale (`std` `40.26 -> 63.93`) e non sfarfallano più a camera ferma (`MAD` globale `0.306`).
- **`crop_m42_vs_m43_fabric.png`** & **`crop_m42_vs_m43_wood.png`**: maggiore definizione della micro-trama tessile (`grad` `1.821 -> 2.027`) e riflesso clear-coat pulito sul legno.
