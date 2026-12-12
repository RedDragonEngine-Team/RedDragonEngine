# MANDATO 46 — WS00: M45 Final Baseline & Rendering Truth Audit

**Base cumulativa:** `cd0dcb7` (`feature/mandato-45-next-generation-rendering`)  
**Branch M46:** `feature/mandato-46-ultimate-optical-rendering` (code checkpoint `78d4f47`)  
**Hardware:** NVIDIA GeForce RTX 3060 12 GB, Intel Core i7-8700K, 32 GB DDR4, Windows 11, Vulkan `1.4.341`, Driver `610.88`  
**Asset root:** `D:\materiale-per-engine` (8,023 file verificati read-only)

## 1. Discrepanza WS00 risolta: 1.024 luci richieste vs 256 attive
Nell'audit M45 la scena `19_clustered_1024_lights_stress` richiedeva `1.024` luci logiche ma riportava `active_lights = 256`.
- **Root cause:** `crates/engine_render/src/area_lights.rs` inizializzava `AreaLightCullConfig::default().max_visible_lights = 256`, troncando la lista in `cull_and_prioritize()` prima del caricamento nello SSBO `ClusteredLightingPass`.
- **Fix M46 (`78d4f47`):** in `crates/engine_render/src/vulkan/render_frame.rs` impostato `self.light_culler.config.max_visible_lights = MAX_CLUSTERED_LIGHTS + 32` (`1056`).
- **Verifica misurata 1080p:**
  - `512` luci richieste -> **`503`** luci attive in frustum (`8.210 ms` / **`121.8 FPS`**).
  - `1.024` luci richieste -> **`994`** luci attive in frustum (`9.193 ms` / **`108.8 FPS`**, VVL `[0, 0, 0]`).

## 2. Parità qualitativa Compute Lighting vs Fragment PBR
- Audit di `TILED_CLUSTERED_LIGHTING_WGSL` (`clustered_lighting_pass.rs`): mancavano Burley diffuse roughness response e Turquin GGX multi-scattering rispetto al fragment PBR (`shaders.rs`).
- **Fix M46:** integrati **Burley Diffuse** (`F_D90`) e **Turquin GGX Multi-Scattering** direttamente nel compute pass tiled `16×16`.

## 3. Audit Depth Prepass + Hi-Z Culling
- Verificato il fix del cuscino curvo del divano in `01_modern_living_room`: le hero mesh con `world_radius > 1.25` sono ora protette da false occlusioni Hi-Z (`render_frame.rs`), eliminando il flickering intermittente osservato in M45.
- Alpha-masked geometry, vegetazione e mesh skinnate mantengono `early_z` sicuro senza artefatti di profondità.

## 4. Tabella comparativa Baseline M45 (`cd0dcb7`) vs M46 (`78d4f47`) — 1080p RTX 3060
| Scenario | M45 (`cd0dcb7`) | M46 (`78d4f47`) | Note |
|---|---:|---:|---|
| `01_modern_living_room` Raster Full (5-rep med) | `9.722 ms` (`102.9 FPS`) | **`9.768 ms` (`102.4 FPS`)** | Parità + Hi-Z sofa fix + sheer GI fast-path |
| `01_modern_living_room` XeSS Quality (`720p→1080p`) | `8.510 ms` (`117.5 FPS`) | **`8.416 ms` (`118.8 FPS`)** | XeSS pass `1.532 ms`, VVL `[0,0,0]` |
| `01_modern_living_room` RTX Hybrid | `11.730 ms` (`85.2 FPS`) | **`18.500 ms` (`54.1 FPS`)** | +3-ray Cauchy RGB + Fresnel Caustics |
| `02_cozy_stone_house` (14.27M tris) Raster | `10.019 ms` (`99.8 FPS`) | **`10.135 ms` (`98.7 FPS`)** | Stabile a ~100 FPS |
| `19_clustered_1024_lights_stress` | `256` active (capped) | **`994` active (`9.193 ms` / `108.8 FPS`)** | True 1,024-light GPU dispatch |
| `20_optical_glass_caustics_lab` RTX Optical | N/A | **`14.868 ms` (`67.3 FPS`)** | Nuova scena ottica M46 |
| DragonTemporal 600-frame `static.mad` | `0.175` | **`0.1667`** | Ulteriore miglioramento stabilità |
