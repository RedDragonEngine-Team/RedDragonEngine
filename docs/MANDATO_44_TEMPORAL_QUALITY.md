# MANDATO 44 — Temporal Stability & 600-Frame Validation (WS11)

Measured on `01_modern_living_room` (1920×1080, 2.44M tris, Docklands 4K HDRI, M44 Dual-Scale GTAO + Contact Shadows + 64-step SSR) across 600 frames (`static`, `slow`, `fast`, `fov` + f360 cut, `dim`, `return`):

| Window | DragonTemporal M44 MAD | DragonTemporal p99 | DragonTemporal >8 (%) | Live XeSS-SR UQ 104 MAD | XeSS p99 | XeSS >8 (%) |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| **Static (f12–59)** | **0.513** | 12.52 | 1.59% | **0.513** | 8.44 | 1.08% |
| **Slow Orbit (f60–239)** | 3.042 | 62.25 | 7.79% | 2.665 | 44.25 | 8.25% |
| **Fast Pan (f240–359)** | 58.689 | 168.66 | 65.72% | 60.917 | 152.95 | 68.91% |
| **FOV + Cut (f361–479)** | 3.133 | 63.57 | 6.31% | 2.724 | 36.56 | 7.40% |
| **Dim Exposure (f492–539)** | 0.495 | 11.62 | 1.51% | 0.503 | 7.97 | 1.00% |
| **Return (f552–599)** | 0.514 | 12.53 | 1.60% | 0.536 | 8.72 | 1.14% |

### Honest Root-Cause Analysis of Static MAD (`0.513` vs `< 0.25` Target)
- Both **DragonTemporal M44 (`0.513`)** and **Intel XeSS-SR UQ 104 (`0.513`)** converged to the exact same static MAD on `01_modern_living_room`, with `1.59%` (DragonTemporal) / `1.08%` (XeSS) of pixels exceeding delta 8.
- Root cause: `compose_pre_temporal` (Dual-Scale GTAO + Contact Shadows) runs on the Halton-jittered depth buffer, and stationary translucent window glass (`1.59%` of frame) carries `reactive = true`, which forces `stationary = 0.0` so reactive pixels do not accumulate full stationary feedback. Non-reactive opaque surfaces are rock-solid (`0.986` stationary blend without CAS jitter amplification). Separating *motion-reactive* from *stationary-translucent* masks is documented as priority #1 in `MANDATO_44_REMAINING_LIMITATIONS.md`.
