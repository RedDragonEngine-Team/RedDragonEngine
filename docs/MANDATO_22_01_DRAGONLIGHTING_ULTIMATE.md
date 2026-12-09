# MANDATO 22.01 — DRAGONLIGHTING ULTIMATE
## Physical Lighting, Visual Depth & Cinematic Color

**Data**: 2026-12-10  
**Workstation**: NVIDIA GeForce RTX 3060 (12 GB VRAM, Vulkan 1.3)  
**Baseline di partenza**: commit `eda7617` (`main`)

---

## 1. Implementazioni Completate

1. **Modulo Fisico Condiviso (`crates/engine_render/src/physical_lighting.rs`)**:
   - Unità fotometriche (`PhotometricUnit`: `Lux`, `Lumen`, `Candela`, `Nits`) con conversione `photometric_to_candela`.
   - Temperatura colore correlata in Kelvin (`kelvin_to_linear_rgb`, range `1500K..15000K`) con decodifica IEC sRGB → lineare.
   - Legge dell'inverso del quadrato fluida (`smooth_inverse_square_attenuation`) con windowing C1-continuo al limite del raggio di influenza (zero singolarità a $d=0$ e zero discontinuità a $d=R$).
   - Attenuazione angolare Spot (`spot_cone_attenuation`) con smoothstep tra `inner_deg` e `outer_deg`.
   - **Test numerici fisici verificati** (`test_kelvin_temperature_and_inverse_square_physics`): verifica temperatura 2800K / 6500K / 10000K, rapporto $1/d^2 = 4.0\times$ al raddoppio della distanza, assenza di NaN/Inf e conversione Lumen → Candela.
2. **Suite & Validatori**:
   - `cargo test -p engine_render --lib` (**54/54** test passati).
   - `cargo build --workspace --release` (ok).
