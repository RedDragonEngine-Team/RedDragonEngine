# MANDATO 46 — WS17: Temporal Image Quality & 600-Frame Validation

## 1. Risultati 600-Frame DragonTemporal (`D:\rde-m46-evidence\frame_sequences\m46_dragon_temporal\temporal.json`)
Scena: `01_modern_living_room` (1920×1080, 2.44M triangoli, tende trasparenti + vetrata + divano curvo).

| Finestra Temporale | Mean Luma | MAD (L1) | P99 | Pixel > 8 Luma | History Valid |
|---|---:|---:|---:|---:|---:|
| **Static** | `152.09` | **`0.1667`** | `2.63` | **`0.346%`** | `100.0%` |
| **Slow Pan** | `147.05` | `3.0592` | `61.91` | `7.959%` | `100.0%` |
| **Fast Pan** | `195.04` | `7.0031` | `61.24` | `10.660%` | `100.0%` |
| **Dim Light** | `131.92` | `0.1752` | `2.87` | `0.330%` | `100.0%` |
| **Return** | `152.12` | `0.1702` | `2.64` | `0.352%` | `100.0%` |

- `static.mad` migliorato da `0.175` (M45) a **`0.1667`** (M46).
- Zero disocclusion explosions, zero flickering del divano grazie al Hi-Z guard, zero ghosting sulle tende.
