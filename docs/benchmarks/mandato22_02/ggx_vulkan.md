# GGX distribution: numerical Vulkan check

Device: NVIDIA GeForce RTX 3060 (12 GiB nominal), driver 610.88, Vulkan 1.4.341 on Windows. `VK_LAYER_KHRONOS_validation` was not available.

```powershell
cargo test -p engine_render --release --locked --lib shared_d_ggx_on_vulkan -- --ignored --nocapture
```

The test dispatches the shared production WGSL on Vulkan and reads back `f32` samples. The CPU reference evaluates the analytic peak in `f64` and integrates the readback distribution over the projected hemisphere with 4,096 samples per roughness.

| Perceptual roughness | GPU peak | Analytic peak |
|---:|---:|---:|
| 0 | 77624.726562 | 77624.724569 |
| 0.02 | 77624.726562 | 77624.724569 |
| 0.045 | 77624.726562 | 77624.712230 |
| 0.05 | 50929.570312 | 50929.578754 |
| 0.08 | 7771.237793 | 7771.238150 |
| 0.25 | 81.487328 | 81.487331 |
| 0.5 | 5.092958 | 5.092958 |
| 1 | 0.318310 | 0.318310 |

Maximum relative peak error: `1.846e-7`. Projected integrals (expected 1): `1.00083211`, `0.99999968`, `0.99999993` at roughness `0`, `0.25`, `1`. The old shared formula at `r=0.08`, `N·H=1` gives `0.4096` by algebraic evaluation of its denominator clamp; it is not a GPU measurement of the old build.

This is a distribution test, not a full BRDF energy, performance or screenshot comparison. Allocation, frame timing, RAM and VRAM were not benchmarked by this test.
