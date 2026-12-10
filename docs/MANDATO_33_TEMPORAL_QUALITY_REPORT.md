# MANDATO 33 — Temporal Quality & DragonTSR Report (`WS15`)

**Implementation**: [rtx_production.rs](file:///d:/Storage/Project/Engine/crates/engine_render/src/vulkan/rtx_production.rs) (`PROD_TSR_RECONSTRUCT_WGSL`)  
**Evidence PNGs**:
- [forest_1676k_tsr_1440p_quality.png](file:///d:/Storage/Project/Engine/docs/benchmarks/mandato33/rtx_opt/forest_1676k_tsr_1440p_quality.png)
- [forest_1676k_tsr_4k_perf.png](file:///d:/Storage/Project/Engine/docs/benchmarks/mandato33/rtx_opt/forest_1676k_tsr_4k_perf.png)

## 1. DragonTSR Real-Asset Scaling on 1.67M Triangles (`04_forest_cottage_nature`)

| Output Resolution | TSR Preset | Internal Scale | Total Reconstructed GPU Time | Effective Reconstructed FPS | Status |
| :--- | :--- | ---: | ---: | ---: | :--- |
| **`2560 × 1440` (1440p)** | Quality (`67%`) | `0.667` | **`12.48 ms`** | **`80.1 FPS`** | `VISUALLY VERIFIED` (`CONTAMINATED`) |
| **`3840 × 2160` (4K)** | Performance (`50%`) | `0.500` | **`16.92 ms`** | **`59.1 FPS`** | `VISUALLY VERIFIED` (`CONTAMINATED`) |

## 2. Temporal Stability & Residual Limits

- Persistent high-resolution history accumulation + YCoCg neighborhood clamping + RCAS adaptive sharpening cleanly reconstructed the 71K-tri Beech Tree alpha-tested foliage and wooden cottage siding at 1440p (`80.1 FPS`) and 4K (`59.1 FPS`) even while `strata.exe` occupied the host GPU.
- **Residual Limitation**: Per-vertex skinned-mesh motion vectors for animated characters remain `PARTIAL` (camera & static/rigid motion vectors are active).
