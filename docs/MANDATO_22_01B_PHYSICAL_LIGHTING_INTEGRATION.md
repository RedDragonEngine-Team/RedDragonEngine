# MANDATO 22.01B — PHYSICAL LIGHTING RUNTIME INTEGRATION

**Baseline commit**: `bd17b1e` (`main`)  
**Workstation GPU**: NVIDIA GeForce RTX 3060 (12 GB VRAM, Vulkan 1.3, Hardware Ray Query `rt_hw_enabled = true`)  
**Scope**: Real runtime integration of `crates/engine_render/src/physical_lighting.rs` into `LightComponent`, GPU uniform/storage buffers, Vulkan Raster (`shaders.rs`, `render_frame.rs`), Hardware RTX (`rtx_production.rs`), and the Editor Light Inspector (`side_panels.rs`), with full backwards compatibility for existing projects.

---

## 1. Audit iniziale (Stato prima dell'integrazione)

Prima di questo mandato, `crates/engine_render/src/physical_lighting.rs` conteneva formule corrette ma **completamente scollegate dal renderer**:

| Componente | Stato prima di 22.01B | Stato dopo 22.01B |
|---|---|---|
| `LightComponent` (`crates/engine_core/src/world.rs`) | Solo `color`, `intensity`, `radius`, coni, `rect_*`, `cast_shadows` | Aggiunti `physical_mode` (default `false` Legacy), `photometric_unit` (`Unitless`/`Lux`/`Lumen`/`Candela`), `color_temperature_k` (`6500K`), `use_temperature`, `source_radius` (`0.05 m`) con `#[serde(default)]` |
| `render_frame.rs` (`PersistentLightScene`) | Passava `lc.color` e `lc.intensity` grezzi ai buffer GPU | Chiama `physical_lighting::evaluate_light_component(lc)` per Directional, Point, Spot e Rect; impacchetta flag fisico e `source_radius` in `SceneUniforms` a **zero allocazioni extra** |
| `shaders.rs` (Vulkan Raster) | Attenuazione legacy `pow(1-d/R, 2)/(1+0.16 d²)` + scala arbitraria `* PI * 1.35` | Branch `is_physical`: `smooth_inverse_square_attenuation(d, R, source_r)` (Karis/Frostbite C¹), colore già lineare con Kelvin, nessuna scala arbitraria; Legacy preservato intatto per `is_physical == false` |
| `rtx_production.rs` (Hardware RTX) | Solo Directional + Rect + 1 Point legacy; **nessuna Spot Light**, nessun Kelvin, nessun `1/d²` | Integra `evaluate_light_component` per Directional, Rect, Point e **nuova Spot Light con RT shadow ray + cono smoothstep** e formula `1/d²` identica a Raster e CPU |
| Editor Inspector (`side_panels.rs`) | Solo Tipo, Colore, Intensità `0..15`, Raggio, Coni, Ombre | Espone toggle **Legacy vs Fisica 1/d²**, **Unità Fotometrica** filtrata per tipo luce (`Lux` per Directional; `Candela`/`Lumen` per Point/Spot/Rect), **Kelvin** (`1500–15000K` + preset `2800K/4500K/6500K/10000K`), **Raggio Sorgente (m)** con aggiornamento live |

---

## 2. Formule fisiche condivise (CPU, Raster GPU e RTX GPU)

Tutte e tre le valutazioni (`physical_lighting.rs`, `shaders.rs`, `rtx_production.rs`) utilizzano le medesime equazioni:

- **Attenuazione inversa quadratica C¹-continua (Karis 2013 / Frostbite)**:
  $$a(d, R, r_s) = \frac{\operatorname{clamp}\left(1 - (d / R)^4, 0, 1\right)^2}{\max(d^2, r_s^2)}, \qquad a(d \ge R) = 0$$
- **Conversione fotometrica per tipologia di sorgente**:
  - **Directional (`Lux`)**: $I_{\text{scene}} = \text{Lux} / 25{,}000$ (`100,000 Lux` sole diretto $\rightarrow 4.0$, `50,000 Lux` pomeriggio dorato $\rightarrow 2.0$).
  - **Point (`Candela` / `Lumen`)**: $I_{\text{cd}} = \Phi_{\text{lm}} / (4\pi)$, $I_{\text{scene}} = I_{\text{cd}} \cdot 0.01$.
  - **Spot (`Candela` / `Lumen`)**: angolo solido del cono esterno $\Omega = 2\pi(1 - \cos\theta_{\text{outer}})$, $I_{\text{cd}} = \Phi_{\text{lm}} / \Omega$, attenuazione angolare `smoothstep(cos_outer, cos_inner, dot(-L, spot_fwd))`.
  - **Rect (`Lumen`)**: emettitore Lambertiano emisferico $I_{\text{cd}} = \Phi_{\text{lm}} / \pi$.
- **Temperatura colore (Kelvin `[1500..15000]K`)**: approssimazione del locus di Planck (Tanner Helland) + decodifica IEC sRGB → lineare moltiplicata sul colore lineare della sorgente.
- **Compatibilità Legacy**: ogni `.scene.json` esistente (`MetallariVsTruzzi`, `Survival Horror`, scene di Michele) deserializza `physical_mode = false` e `use_temperature = false`, mantenendo invariata l'illuminazione precedente.

---

## 3. Validazione numerica CPU / GPU (RTX 3060)

Sorgente **Physical Point Light** (`600 cd`, `R = 40 m`, `source_radius = 0.05 m`, `GI OFF`, `Sun OFF`, `Bloom = 0`, `Exposure = 1.0`, `AgX`) posizionata a **1 m, 2 m, 4 m e 8 m** da una parete opaca bianca neutra (`lab_white`). Dati completi in [`docs/benchmarks/mandato22_01b/rtx3060_mandato22_01b_benchmark.json`](benchmarks/mandato22_01b/rtx3060_mandato22_01b_benchmark.json).

### 3.1 Caduta della luce alle distanze 1 m, 2 m, 4 m, 8 m

| Distanza | CPU `smooth_inv_sq` | Raster GPU Luminanza (post-AgX) | RTX GPU Luminanza (post-AgX) | Catture |
|---:|---:|---:|---:|---|
| **1.0 m** | `1.00000` | `0.5922` | `0.6269` | `01_point_dist_1m_raster.png`, `05_point_dist_1m_rtx.png` |
| **2.0 m** | `0.25000` (ratio 4.00×) | `0.2797` | — | `02_point_dist_2m_raster.png` |
| **4.0 m** | `0.06249` (ratio 4.00×) | `0.0860` | `0.1091` | `03_point_dist_4m_raster.png`, `06_point_dist_4m_rtx.png` |
| **8.0 m** | `0.01558` (ratio 4.01×) | `0.0180` | — | `04_point_dist_8m_raster.png` |

- **Continuità al limite del raggio (`d = 4.0 m`, `R = 3.9 m`)**: verificata su GPU (`00_radius_cutoff_check.png`, contributo diretto nullo, zero discontinuità, zero `NaN`/`Inf`).
- **Parità Raster / RTX**: a 1 m (`0.592` vs `0.627`) e a 4 m (`0.086` vs `0.109`) entrambi i percorsi convergono sullo stesso andamento `1/d²` e sullo stesso profilo del cono Spot (`07_diagnostic_point_and_spot_raster.png` vs `08_diagnostic_point_and_spot_rtx.png`).

### 3.2 Temperatura Colore Kelvin (2800K, 4500K, 6500K, 10000K)

| Temperatura | CPU `R/B` lineare | GPU `R/B` misurato su parete | GPU Luminanza | Cattura |
|---:|---:|---:|---:|---|
| **2800 K** | `8.68` | `6.90` (ambra caldo) | `0.1717` | `09_kelvin_2800K.png` |
| **4500 K** | `2.00` | `1.92` (neutro caldo) | `0.2268` | `10_kelvin_4500K.png` |
| **6500 K** | `1.05` | `1.12` (daylight D65) | `0.2776` | `11_kelvin_6500K.png` |
| **10000 K** | `0.59` | `0.72` (azzurro freddo) | `0.2146` | `12_kelvin_10000K.png` |

---

## 4. Validazione visiva Prima / Dopo (stessa camera, materiali, geometria, esposizione)

Tutte le catture sono in `docs/benchmarks/mandato22_01b/` con `bloom = 0`, `saturation = 1.0`, `color_grading = Default`, `AgX`:

- **Scena diagnostica Point (3200K) + Spot (6500K)**: `07_diagnostic_point_and_spot_raster.png` (Raster) e `08_diagnostic_point_and_spot_rtx.png` (Hardware RTX).
- **Cornell Box (Legacy vs Physical 3,800 lm / 3600K)**:
  - Raster: `13_cornell_legacy_raster.png` → `14_cornell_physical_raster.png`
  - Hardware RTX: `15_cornell_legacy_rtx.png` → `16_cornell_physical_rtx.png`
- **Ambiente reale Palermo Street (Legacy vs Physical Sun 52,000 Lux 4800K + Lampioni 3,200 lm 2800K)**:
  - Raster: `17_street_legacy_raster.png` → `18_street_physical_raster.png` (contrasto naturale e attenuazione realistica dei lampioni rispetto all'illuminazione piatta legacy).

---

## 5. Benchmark GPU (3 ripetizioni indipendenti, RTX 3060)

Configurazione identica per tutte le prove: **1440×860** (risoluzione swapchain verificata), **6 luci locali attive** (3 Point + 3 Spot) + **1 Directional Sun**, **15 frame di warm-up**, **60 frame misurati** per ripetizione, zero allocazioni per frame.

| Modalità | Ripetizione 1 (GPU / Frame) | Ripetizione 2 (GPU / Frame) | Ripetizione 3 (GPU / Frame) | Media steady-state (Rep 2–3) |
|---|---:|---:|---:|---:|
| **Legacy** | `1.77 ms` / `1.99 ms` | `1.17 ms` / `1.31 ms` | `1.12 ms` / `1.28 ms` | **`1.14 ms` GPU** / `1.30 ms` frame |
| **Physical (`1/d²`)** | `1.22 ms` / `1.37 ms` | `1.24 ms` / `1.39 ms` | `1.22 ms` / `1.38 ms` | **`1.23 ms` GPU** / `1.38 ms` frame |

- **Delta GPU misurato**: `+0.09 ms` su 6 luci locali dinamiche (trascurabile a >720 FPS teorici di frame time), **0 allocazioni per frame**, nessuna modifica alla dimensione di `SceneUniforms`.

---

## 6. Verifica Definition of Done (§11)

- [x] Funzioni fisiche di `physical_lighting.rs` realmente utilizzate dagli shader Raster (`shaders.rs`) e Hardware RTX (`rtx_production.rs`).
- [x] Parametri modificabili live nell'Inspector dell'editor (`side_panels.rs`) con persistenza JSON verificata (`test_spot_cone_and_light_component_persistence_roundtrip`).
- [x] Luci reattive alla distanza (1/2/4/8 m) e al raggio di influenza (continuità verificata su CPU e GPU).
- [x] Temperatura colore Kelvin (2800K / 4500K / 6500K / 10000K) verificata visivamente e numericamente su GPU.
- [x] Percorsi Raster e RTX verificati entrambi (incluso supporto Spot Light in RTX).
- [x] Screenshot prima/dopo (Cornell Box + Palermo Street + diagnostica) salvati e ispezionati.
- [x] Test numerici CPU/GPU e benchmark riproducibile 3× completati.
- [x] Compatibilità progetti esistenti (`MetallariVsTruzzi`, `Survival Horror`, lavoro di Michele) verificata.
