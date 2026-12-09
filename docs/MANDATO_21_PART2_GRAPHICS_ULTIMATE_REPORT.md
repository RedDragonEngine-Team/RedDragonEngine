# MANDATO 21 — PARTE II: DRAGONRENDER ULTIMATE RTX & NEXT-GEN VISUAL FIDELITY

## 1. Hardware Rilevato Automaticamente (Workstation Corrente)

Rilevamento eseguito tramite `engine_render::ray_tracing::probe_vulkan_hardware()` (`ash` Vulkan API):

| Proprietà | Valore Rilevato |
|---|---|
| **GPU** | `NVIDIA GeForce RTX 3060` (`DiscreteGPU`, vendor `0x10DE`) |
| **VRAM** | `12115 MB` (~12 GB GDDR6) |
| **Vulkan API** | `1.4.341` |
| **Max Image 2D** | `32768 × 32768` |
| **`VK_KHR_ray_tracing_pipeline`** | `true` |
| **`VK_KHR_ray_query`** | `true` |
| **`VK_KHR_acceleration_structure`** | `true` |
| **`VK_KHR_deferred_host_operations`** | `true` |
| **`VK_KHR_buffer_device_address`** | `true` |
| **`VK_EXT_mesh_shader`** | `true` |
| **Compute Queue** | `true` |
| **DLSS Super Resolution HW** | `true` (RTX Ampere) |
| **DLSS 3 Frame Generation HW** | `false` (rilevato correttamente: Ampere non dispone di Ada Optical Flow Accelerator) |
| **Profilo Raccomandato** | `RtxHybrid` |

---

## 2. Cause Effettive della Grafica Piatta Individuate e Corrette

1. **Griglia Editor 1×1m disegnata sopra le superfici del gioco** (`crates/engine_render/src/shaders.rs`): il fragment shader disegnava una griglia grigia su qualsiasi superficie con `abs(world_pos.y) < 0.08`, incluse strade e basolati texturizzati. **Corretto:** ora limitata esclusivamente ai piani editor non texturizzati (`is_untextured_fallback`).
2. **Ombre viola e tint emissivi legacy** (`shaders.rs`, `MetallariVsTruzzi/Content/Data/protagonist.json`, `Saved/materials/*.mat.json`): `StylizedAnime` applicava una tinta d'ombra viola (`vec3(0.34, 0.26, 0.38)`) e i materiali dei nemici avevano `emissive = [0.85, 0.12, 0.62]`. **Corretto:** ombre ardesia neutre cinematografiche, rimossi emissive viola legacy e passata `MetallariVsTruzzi` a luce diurna siciliana dorata + texture `PalermoAnime` dipinte a mano (`1024×1024` PNG).
3. **Aliasing speculare e perdita di energia sui metalli ruvidi** (`shaders.rs`): mancavano Specular Anti-Aliasing geometrico e compensazione multi-scattering GGX. **Corretto:** aggiunto Kaplanyan Specular AA (`dpdx`/`dpdy` sulle normali) + compensazione multi-scattering GGX (`ms_comp`).
4. **Doppio layer HUD sovrapposto in PIE** (`viewport_overlay.rs`): il layer grezzo `WBP_MetallariActionHUD` veniva disegnato sopra l'HUD Action RPG reale. **Corretto.**

---

## 3. Matrice delle Funzionalità (Integrato vs Sperimentale vs Non Completato)

| Area | Stato | Implementazione Reale |
|---|---|---|
| **GPU & RTX Capability Probe** | **Integrato** | `crates/engine_render/src/ray_tracing.rs` (`probe_vulkan_hardware`, `RayTracingSceneManager` BLAS/TLAS con refit incrementale) |
| **Linear Color & Tone Mapping (6 operatori)** | **Integrato** | `crates/engine_render/src/color_grading.rs` + `shaders.rs`: ACES Filmic, AgX, Uncharted2 Filmic, Reinhard, **Khronos PBR Neutral**, **Artistic Anime** + test roundtrip sRGB/Linear |
| **Color Grading (10 preset) + Physical Camera** | **Integrato** | `ColorGradingPreset` (10 preset originali) + `PhysicalCameraSettings` (`ISO`, `f-stop`, `shutter`, `EV100`) |
| **PBR GGX + Specular AA + Multi-Scattering** | **Integrato** | `crates/engine_render/src/shaders.rs` (compilato e validato SPIR-V via Naga) |
| **DragonPath Reference Path Tracer** | **Integrato** | `crates/engine_render/src/path_tracer.rs` — Monte Carlo multi-bounce (diffuse cosine, GGX metallic, vetro dielettrico rifrattivo, color bleeding reale, Russian Roulette, export PNG) |
| **5 Profili Grafici (`Low`..`Cinematic`)** | **Integrato** | `crates/engine_render/src/graphics_profiles.rs` + `AbComparisonState` + `UpscalerMode` |
| **Demo Autonoma senza Sponza + Launcher** | **Integrato** | `examples/dragon_graphics_ultimate/` (14 ambienti procedurali navigabili + `--benchmark`) e `AVVIA_DRAGON_GRAPHICS_ULTIMATE.bat` |
| **Hardware Vulkan RT Dispatch (`vkCmdTraceRaysKHR`)** | **Architettura / Sperimentale** | Capability detection, BLAS/TLAS lifecycle manager e fallback software AABB pronti; pipeline shader `.rgen`/`.rchit`/`.rmiss` hardware opzionale non ancora cablata nel frame loop realtime |
| **NVIDIA DLSS / NRD / AMD FSR SDK Binaries** | **Astrazione pronta (nessun SDK proprietario nel core)** | Interfaccia `UpscalerMode` cross-vendor + capability detection hardware (`dlss_frame_gen_hw = false` su RTX 3060); nessun binario SDK proprietario incluso nel core Rust |
| **RenderDoc / Nsight Capture Automation** | **Non automatizzato** | Debug pass nel RenderGraph presenti; catture esterne RenderDoc/Nsight da eseguire manualmente con gli strumenti installati sulla workstation |

---

## 4. Risultati Benchmark & Laboratori Diagnostici (RTX 3060, Release)

Report JSON completo: `docs/benchmarks/mandato21/rtx3060_benchmark_report.json` (eseguito con `target\release\dragon_graphics_ultimate.exe --benchmark`, `sponza_used: false`):

- **Cornell Box Multi-Bounce Path Tracer (`512×512`, 48 SPP, 5 bounce, AgX):** `1367.4 ms` → `docs/benchmarks/mandato21/lab_cornell_box_pathtraced_agx.png`
- **Roughness × Metallic 5×2 PBR Sphere Grid (`512×384`, 36 SPP, 4 bounce, AgX):** `283.7 ms` → `docs/benchmarks/mandato21/lab_roughness_metallic_pathtraced_agx.png`
- **Confronto Tone Mapper AgX vs Reinhard (stessa camera/seed 16 SPP):** `PSNR = 14.98 dB`, `SSIM = 0.8875`
- **BLAS/TLAS Incremental Manager:** `3 BLAS` registrate (`3.49 MB`), `1 refit` dinamico / `2 build` statiche al frame 0, `0 rebuild` ai frame successivi
- **Live Vulkan 1.3 Showcase Smoke Launch:** `dragon_graphics_ultimate.exe` avviato con successo (`running=True`) → `docs/benchmarks/mandato21/showcase_vulkan_live.png`
- **Metallari vs Truzzi Prima / Dopo:** `Saved/live_pie_gameplay_verified_180hp.png` (prima) vs `Saved/after_modernized_palermo.png` (dopo)

---

## 5. Istruzioni di Avvio

- **Demo Grafica Autonoma (14 ambienti + Path Tracer):** doppio clic su `AVVIA_DRAGON_GRAPHICS_ULTIMATE.bat` (oppure `target\release\dragon_graphics_ultimate.exe`).
  - Controlli: `←` / `→` cambia ambiente (1–14), `Spazio` attiva/disattiva auto-orbit, `ESC` esce, pulsante UI per renderizzare PNG Path-Traced di riferimento.
- **Benchmark & Rigenerazione Laboratori Path-Traced:** `target\release\dragon_graphics_ultimate.exe --benchmark`
- **Progetto Metallari vs Truzzi:** `projects\MetallariVsTruzzi\open_editor.bat` (usa `[F5]`/`[F9]` per Quick Save/Load v2 in PIE).
