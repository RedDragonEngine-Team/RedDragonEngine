# MANDATO 43 — WS01: Unified HDR Rendering Across All Backends & Compact 5-MRT GBuffer

**Worktree:** `D:\RedDragonEngine-M42` (`feature/mandato-43-advanced-light-transport`)  
**Hardware:** NVIDIA GeForce RTX 3060 12 GB (Vulkan 1.4.341, Driver 610.88)  
**Evidenze EXR:** `D:\rde-m43-evidence\hdr_raster`, `D:\rde-m43-evidence\hdr_rtx`, `D:\rde-m43-evidence\full_m43`

---

## 1. Architettura Scene-Linear HDR End-to-End e Punti di Misura EXR

Nel Mandato 42 la linearità radiometrica `[0.18, 1, 4, 16, 64, 256]` era verificata unicamente nel buffer raster *pre-resolve* (`request_raster_exr`), lasciando aperta la verifica dopo composizione GI/SSR, ricostruzione temporale e nel backend RTX Hybrid.

Nel Mandato 43 abbiamo introdotto un secondo punto di misura EXR lineare (`VulkanRenderer::request_resolved_hdr_exr` / `Capture::ResolvedHdr` in `crates/engine_render/src/vulkan/screenshot.rs`) che legge la texture `resolved_hdr_image()` (`R16G16B16A16_SFLOAT`) **dopo** composizione GI/SSR e **dopo** accumulo temporale TAA / XeSS-SR, immediatamente prima della sola trasformazione finale display (`AgX` + `linear_to_srgb` verso swapchain `UNORM`).

### Verifica Assenza di Doppio Tone Mapping / Doppia Gamma
- **Opaque & Translucent PBR (`shaders.rs`)**: le texture base color/emissive usano viste `_SRGB` con decodifica hardware automatica a lineare; l'illuminazione diretta, IBL, GI world-space, trasparenze e particelle operano in scene-linear FP16 senza alcun tone mapper intermedio (`tonemap_enabled == false` quando il pass escribe verso `raster_resolve`).
- **Sky / HDRI Backdrop (`SKY_WGSL`)**: deduplicato `SceneUniforms` tramite `include_str!("scene_uniforms.wgsl")` e verificata uscita HDR lineare non clampata nel target `RGBA16F`.
- **Pre-Temporal Composition & History (`raster_resolve.wgsl`)**: `compose_pre_temporal` combina scena lineare, SSR con sostituzione IBL ed extra bounce locale prima dell'accumulo in `history` (`RGBA16F`), mantenendo l'intera storia in radiometria lineare.
- **Display Output**: un'unica trasformazione `AgX` + `sRGB OETF` viene eseguita esclusivamente sul target `out.display` destinato alla swapchain SDR `B8G8R8A8_UNORM` (HDR10 PQ resta esposto come parametro opzionale non certificato su monitor SDR locale).

---

## 2. Verifica Numerica Chart Emissiva Lineare `[0.18, 1, 4, 16, 64, 256]`

Mediane RGB su finestre `7×7` centrate sulle 6 patch di `08_radiance_chart` (dati da `D:\rde-m43-evidence\batch1_analysis.json`):

| Backend / Punto di Cattura EXR | Patch 0 (`0.18`) | Patch 1 (`1.0`) | Patch 2 (`4.0`) | Patch 3 (`16.0`) | Patch 4 (`64.0`) | Patch 5 (`256.0`) | NaN / Inf |
|---|---:|---:|---:|---:|---:|---:|---:|
| **Blender 4.3 Cycles Reference** (`128 SPP`) | `0.18000` | `1.00000` | `4.00000` | `16.00000` | `64.00000` | `256.00000` | `0` |
| **Path Tracer Interno M43** (`64..512 SPP`) | `0.18000` | `1.00000` | `4.00000` | `16.00000` | `64.00000` | `256.00000` | `0` |
| **Vulkan Raster — Pre-Resolve EXR** (`.exr`) | `0.17993` | `1.00000` | `4.00000` | `16.00000` | `64.00000` | `256.00000` | `0` |
| **Vulkan Raster — Post-Resolve/TAA EXR** (`.post.exr`) | `0.17981` | `1.00000` | `4.00000` | `15.99219` | `64.00000` | `256.00000` | `0` |
| **Vulkan RTX Hybrid — Linear RayQuery EXR** | `0.18005` | `1.00000` | `4.00000` | `16.00000` | `64.00000` | `256.00000` | `0` |

Tutti i percorsi preservano l'intero intervallo dinamico fino a `256.0` entro la precisione quantitativa IEEE FP16 (`±0.05%`), senza clipping a `1.0` e con zero valori `NaN` o `Inf`.

---

## 3. Statistiche EXR su Scena Reale (`01_modern_living_room`, `CineCameraActor0`)

| Buffer EXR (`1920×1080`) | Tutti Finiti | Min RGB | Mediana (`p50`) | `p99` RGB | Max RGB | Pixel con RGB `> 1.0` |
|---|---|---:|---:|---:|---:|---:|
| **Raster Pre-Resolve** (`m43_prod_01_modern_living_room.exr`) | `true` (`0` NaN/Inf) | `0.00000` | `0.48364` | `3.78125` | `80.6875` | `42.605%` |
| **Raster Post-Resolve / Post-TAA** (`.post.exr`) | `true` (`0` NaN/Inf) | `0.00204` | `0.48877` | `3.78711` | `28.2812` | `42.531%` |
| **RTX Hybrid Linear** (`hdr_rtx/...exr`) | `true` (`0` NaN/Inf) | `0.00000` | `0.72266` | `3.87097` | `213.2834` | `52.738%` |

Nota fisica: nel buffer post-resolve `.post.exr`, il filtraggio temporale Karis + super-sampling Halton stabilizza i picchi speculari subpixel isolati (`80.69 -> 28.28`) lasciando invariati sia la mediana energetica della stanza (`0.4836 -> 0.4888`) sia il `99°` percentile (`3.781 -> 3.787`) e la frazione HDR `> 1.0` (`42.61% -> 42.53%`).

---

## 4. Ottimizzazione Costo e Banda dei 5 MRT GBuffer (`-25%` Banda e VRAM)

Nel Mandato 42 i 5 color attachment del pass di scena occupavano `32 byte/pixel` (`3 × RGBA16F + 2 × RGBA8`), con blending ROP ridondante sui target ausiliari `1..4` e sovrascrittura dei dati GBuffer opachi durante il rendering di vetri e particelle trasparenti.

### Interventi M43 (`vulkan_helpers/mod.rs` & `vulkan/raster_resolve.rs`)
1. **Compattazione Formati Hardware**:
   - `MRT0 (scene_hdr)`: `R16G16B16A16_SFLOAT` (`8 B/px`) — radianza HDR lineare.
   - `MRT1 (normal_rough)`: compattato da `RGBA16F` (`8 B/px`) a **`A2B10G10R10_UNORM_PACK32` (`4 B/px`, `-50%`)** — normali world-space a 10 bit per asse + roughness.
   - `MRT2 (environment_ibl)`: compattato da `RGBA16F` (`8 B/px`) a **`B10G11R11_UFLOAT_PACK32` (`4 B/px`, `-50%`)** — radianza speculare IBL HDR positiva senza canale alfa inutilizzato.
   - `MRT3 (specular_response)`: `R8G8B8A8_UNORM` (`4 B/px`).
   - `MRT4 (diffuse_albedo)`: `R8G8B8A8_UNORM` (`4 B/px`).
2. **Protezione GBuffer sulle Trasparenze (`gbuf_masked`)**:
   - Nelle pipeline `vfx_alpha` e `vfx_additive`, `color_write_mask` sugli attachment `1..4` è impostata a `empty()` (`0 bytes` scritti dai pass traslucidi sui target GBuffer!), preservando intatte normali, roughness e IBL delle superfici opache dietro ai vetri e azzerando il traffico ROP inutile.

| Metrica | Mandato 42 | Mandato 43 | Risparmio |
|---|---:|---:|---:|
| **Costo nominale 5 MRT per pixel** | `32 B/px` | **`24 B/px`** | **`-25.0%`** |
| **Impronta MRT @ 1920×1080** | `63.28 MiB` | **`47.46 MiB`** | **`-15.82 MiB`** |
| **Impronta MRT @ 2560×1440** | `112.50 MiB` | **`84.38 MiB`** | **`-28.12 MiB`** |
| **Impronta MRT @ 3840×2160 (4K)** | `253.13 MiB` | **`189.84 MiB`** | **`-63.28 MiB`** |
| **Precisione White Furnace post-resolve** | `1.000` | **`1.000` (`0.9995..1.0000`)** | **Zero perdita visiva** |
