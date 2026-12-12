# MANDATO 43 — WS05 & WS10: Physically Based Hybrid Reflections, GTSO & Optical Glass

**Worktree:** `D:\RedDragonEngine-M42` (`feature/mandato-43-advanced-light-transport`)  
**Evidenze:** `D:\rde-m43-evidence\full_m43`, `D:\rde-m43-evidence\no_ssr`, `D:\rde-m43-evidence\debug_ssr`, `D:\rde-m43-evidence\comparisons`

---

## 1. Evoluzione della Pipeline Ibrida dei Riflessi (WS05)

Nel Mandato 42 il compositing SSR (`base + confidence * (spec_response * hit_radiance - ibl_spec)`) veniva applicato **dopo** l'accumulo temporale TAA e senza allargamento del cono al crescere della rugosità:
- La sottrazione della componente `ibl_spec` del frame corrente rispetto a una storia già filtrata introduceva discrepanza temporale (flickering sui bordi lucidi).
- Le superfici semi-ruvide (`roughness 0.15..0.55`) mostravano riflessi artificialmente nitidi.

### Interventi M43 (`reflections.rs`, `shaders.rs`, `raster_resolve.wgsl`)
1. **Sostituzione Energeticamente Conservativa Pre-Temporale (`compose_pre_temporal`)**:
   - La sostituzione `base + ssr.a * (spec_resp * ssr.rgb - env_ibl)` avviene ora **prima** dell'accumulo nella storia `RGBA16F`, garantendo coerenza temporale esatta tra scena diretta, IBL sottratta e radianza riflessa accumulata.
   - Con `confidence = 0` (oggetto fuori schermo o raggio occluso), il peso scende con continuità all'IBL HDRI / probe ambientale senza salti né duplicazione dell'energia riflessa.
2. **Ray-Cone Glossy Reconstruction Dipendente da Roughness e Hit Distance**:
   - In `reflections.rs` la fase di ricostruzione finale del pass SSR calcola il raggio del cono speculare `cone_px = round(clamp(hit_t * roughness * 3.2, 0.0, 6.0))` e applica un filtro a croce a 5 campioni pesato per rugosità, sfumando fisicamente i riflessi lontani sui materiali ruvidi e mantenendoli nitidi a contatto (`hit_t -> 0`, *contact sharpening*).
3. **Ground Truth Specular Occlusion (Jiménez GTSO)**:
   - Integrata in `shaders.rs`: `gtso = clamp((NdotV + ao)^exp2(-16*roughness - 1) - 1 + ao, 0, 1)` attenua i riflessi speculari IBL nelle cavità e a contatto con il pavimento, eliminando i riflessi fluttuanti sotto mobili e personaggi.

### Confronto Quantitativo SSR OFF vs SSR ON (`1920×1080`, `--release`)

| Scena (`1920×1080`) | Luma Media OFF -> ON | Delta MAD Luma | Pixel Alterati (`> 4`) | PSNR (`dB`) | Gradiente Orizzontale (`OFF -> ON`) |
|---|---:|---:|---:|---:|---:|
| **`01_modern_living_room`** *(pavimento, tavolino clear-coat, metalli)* | `146.445 -> 146.605` | `0.7868` | `2.82%` | `34.95 dB` | `3.091 -> 3.080` *(conservazione energetica esatta: differenza luma media `< 0.11%`!)* |
| **`05_reflective_glass_showroom`** *(sfera cromata, sfera vetro, pavimento a specchio)* | `102.239 -> 102.949` | `1.7672` | `7.07%` | `27.52 dB` | `1.455 -> 1.614` (**`+10.9%` nitidezza riflessi**) |
| **`06_night_wet_neon_urban`** *(asfalto bagnato clear-coat + insegne neon HDR)* | `94.223 -> 96.438` | `2.3953` | `2.56%` | `23.67 dB` | `4.624 -> 4.897` (**`+5.9%` dettaglio speculare**) |

---

## 2. Correzione Dominante Grigia e Leggibilità dei Vetri (WS10)

### Causa Radice Identificata su `window_surface_57` (M42)
1. Il materiale `M_Window_Surface_57` usava `MaterialShadingModel::DefaultLit` con `blend_mode = Translucent`, `opacity = 0.14`, `pbr_ext.transmission = 0.92`: poiché `is_transmissive` era attivo solo per `ThinTranslucent`, lo shader valutava il **100% della GI diffusa opaca della stanza** sulla lastra di vetro (creando la velatura grigia uniforme).
2. In hardware `SRC_ALPHA, ONE_MINUS_SRC_ALPHA`, il termine speculare di Fresnel veniva moltiplicato per `alpha = 0.14`, perdendo l'**86% dell'energia dei riflessi sul vetro**!
3. I draw traslucidi sovrascrivevano gli attachment MRT `1..4`, corrompendo normali e IBL degli oggetti visibili attraverso la finestra.

### Correzione Fisica M43 (`shaders.rs` & `vulkan_helpers/mod.rs`)
- Rilevamento automatico dei dielettrici trasparenti (`is_glass_like = alpha < 0.72 && metallic < 0.15`): abbattimento del termine diffuso parassita proporzionalmente a `alpha` e pre-compensazione energetica del lobo speculare di Fresnel (`(ibl_spec + spec_sun + emissive) / max(eff_glass_a, 0.08)`), più `color_write_mask = empty()` sugli MRT `1..4` per tutte le pipeline traslucide.
- Validata inoltre la scena multi-strato `14_layered_glass_optics` con **3 lastre di vetro sovrapposte** (smerigliata `roughness = 0.32`, ambrata `IOR = 1.52`, architettonica trasparente `roughness = 0.03`) + sfera ottica davanti a mire ad alto contrasto.

### Misura Oggettiva sul Crop Finestra `window_surface_57` (`x=1210..1690, y=225..545`)

| Metrica Crop Finestra (`480×320`) | Mandato 42 (`finalLook`) | Mandato 43 (`full_m43`) | Miglioramento |
|---|---:|---:|---:|
| **Luma `[p10, p50, p90]`** | `[106.76, 115.63, 123.49]` *(escursione `16.7`)* | **`[110.29, 134.17, 145.89]`** *(escursione **`35.6`**)* | **`+112.8%` dinamica tonale** |
| **Deviazione Standard Contrasto** | `21.118` | **`24.205`** | **`+14.6%`** |
| **Gradiente Orizzontale (Leggibilità esterna + riflessi)** | `0.4921` | **`0.9497`** | **`+93.0%` nitidezza** |
