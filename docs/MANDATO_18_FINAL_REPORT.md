# MANDATO 18 — FINAL REPORT: AUDIT SCIENTIFICO GPU 32B/FLUID, 32 HERO VFX, MICHELE REGRESSION GUARDRAILS & TRACEABILITY MATRIX

**Commit base**: `f00657d` (`main`, post-merge `modifiche-michele`)  
**Hardware di misura**: Windows 11 · Intel Core i5-1145G7 (4C/8T) · 15.73 GB RAM · Intel(R) Iris(R) Xe Graphics (Vulkan 1.3) · Rust `1.100.1`

---

## 1. Scoperta Critica dell'Audit Scientifico (§4 & §11) — Bug Reali Risolti!
L'audit indipendente con **GPU readback esatto** introdotto nel Mandato 18 (`GpuVfxCompactPass::readback_visible_count` e `DragonFluidGpuPass::readback_scientific_validation`) ha scoperto e risolto **due bug reali di memoria Vulkan non inizializzata**:
1. **Bug VRAM in `GpuVfxCompactPass` (Mandato 17 Parte II)**: senza zero-init dello SSBO da 32B, ~74.4% degli slot a 500k (`128,271/500,000`) e 1M (`255,909/1,000,000`) contenevano garbage VRAM e venivano scartati, rendendo artificialmente basso il dato precedente (`14.126 ms` @ 1M).
   - **Fix**: zero-inizializzazione deterministica dello SSBO in `GpuVfxCompactPass::new`.
   - **Verifica dopo il fix**: **100.0% particelle visibili e renderizzate** su tutti i tier (`1,000/1,000`, `10,000/10,000`, `100,000/100,000`, `500,000/500,000`, `1,000,000/1,000,000`).
2. **Bug VRAM in `DragonFluidGpuPass` (256×256)**: senza zero-init dei buffer ping-pong `field_a/b` e `aux_a/b`, la densità iniziale conteneva garbage (`max_density = 228.21`).
   - **Fix**: zero-inizializzazione deterministica di tutte le griglie in `DragonFluidGpuPass::new`.
   - **Verifica dopo il fix**: `nan_or_inf_count = 0`, `max_density = 0.850` (identica tra `128×128` e `256×256`), `obstacle_cells_zeroed = 516/516` (`128×128`) e `2,059/2,059` (`256×256`, **100%**).

---

## 2. Benchmark Reali & Auditati al 100% di Visibilità (`--release`, `docs/benchmarks/mandato18_gpu_audit_bench.json`)

### 2.1 Vulkan 1.3 GPU: Fixed 64B vs Fixed Opt 32B (100% Visibili!) vs Adaptive (Intel Iris Xe, 1280×720, finestra nascosta)
| Particelle | Visibili 32B | Vertici 32B | Fixed 64B Totale | **Fixed Opt 32B Compute / Draw / Totale** | **32B P50 / P95 / P99** | Adaptive Totale | VRAM Reale 64B → 32B |
|---:|---:|---:|---:|---:|---:|---:|---:|
| **1,000** | 1,000 (100%) | 12,000 | 0.151 ms | 0.020 / 0.119 / **0.139 ms** | 0.137 / 0.157 / 0.161 ms | 0.153 ms | 0.065 → **0.035 MB** |
| **10,000** | 10,000 (100%) | 120,000 | 0.903 ms | 0.038 / 0.724 / **0.762 ms** | 0.761 / 0.777 / 0.779 ms | 0.888 ms | 0.649 → **0.344 MB** |
| **100,000** | 100,000 (100%) | 1,200,000 | 4.445 ms | 0.201 / 3.417 / **3.618 ms** | 3.644 / 3.929 / 3.994 ms | **1.602 ms** | 6.485 → **3.433 MB** |
| **500,000** | 500,000 (100%) | 6,000,000 | 23.019 ms | 1.888 / 17.195 / **19.084 ms** | 19.17 / 20.55 / 21.62 ms | **10.643 ms** | 32.425 → **17.166 MB** |
| **1,000,000** | 1,000,000 (100%) | 12,000,000 | 44.852 ms | 4.412 / 32.939 / **37.351 ms** | 37.47 / 38.49 / 39.95 ms | **21.370 ms** | 64.850 → **34.333 MB** |

- **Analisi onesta dei limiti hardware (§45)**: a 100% di visibilità reale su Intel Iris Xe integrata, il compute 32B è **1.92×–2.55× più veloce** del 64B (`4.41 ms` vs `8.46 ms` a 1M) e dimezza realmente la VRAM (`-47.1%`), mentre la rasterizzazione full-res (`32.94 ms` a 1M) è fisicamente limitata dal fill-rate di memoria condivisa della iGPU. Gli obiettivi aspirazionali `≤ 2 ms` @ 100k e `≤ 10 ms` @ 1M full-res non sono raggiungibili su questa iGPU senza half-resolution pass o GPU discreta.

### 2.2 `DragonFluidGpuPass` Validazione Scientifica (§11)
| Griglia | Tempo GPU Reale | VRAM Reale | NaN / Inf | Max Density | Ostacolo SDF Azzerato |
|---|---:|---:|---:|---:|---:|
| **128×128** | **0.079 ms** | 1.00 MB | **0** | 0.850 | **516 / 516 (100%)** |
| **256×256** | **0.313 ms** | 4.00 MB | **0** | 0.850 | **2,059 / 2,059 (100%)** |

---

## 3. Preservazione Lavoro di Michele (§3) & Catalogo 286 Asset (§19–§20, §38)
- **Regression Test Michele**: aggiunto `character_locomotion::tests::michele_regression_tank_forward_sprint_and_profile_immutability` in `crates/engine_gameplay/src/character_locomotion.rs` (verifica Tank forward sprint attivo, backpedal sprint bloccato, e immutabilità delle velocità base sotto knockback transitorio).
- **32 Hero VFX** (`content/official/hero_vfx/*.vfx.json`): 8 Anime Energy, 8 Combat, 8 Elemental, 8 Cosmic & Magic, ciascuno con timeline a 8 fasi (`Anticipation..Residue`), layer multipli (Geometry + Ribbons + Debris/Sparks), luci/distorsione/camera impulse e profili `Low..Ultra`. Catalogo ufficiale standalone totale: **286 asset** (`32 Hero VFX + 160 VFX + 30 Skill + 40 Materiali + 24 Moduli`).
- **DragonVault 3.0 Fuzz & Soak (§34, §49)**: esteso a **1.000 payload corrotti/troncati** + **50 cicli** di atomic save/load soak (`dragonvault3_binary_roundtrip_fuzz_and_soak`).
- **Showcase 3.0 CLI**: `engine-cli showcase --list` / `--env <id>` (`crates/engine_cli/src/showcase_cmd.rs`, output in `docs/benchmarks/mandato18_showcase_catalog.json`) enumera dinamicamente tutti i 286 asset, 32 Hero VFX, 14 ambienti e campiona il router a 14 superfici.

---

## 4. Matrice di Tracciabilità Onesta (Mandati 16–18, §2, §58)
| Area / Requisito | Stato Effettivo | Evidenza / Note |
|---|---|---|
| Preservazione modifiche Michele (`f00657d`) | **Completato e verificato** | `michele_regression_tank_forward_sprint_and_profile_immutability` + 140/140 test `engine_gameplay` |
| Audit 32B GPU & Fix VRAM + P50/P95/P99 | **Completato e verificato** | Bug VRAM risolto; 100% visibili verificati via GPU readback (`mandato18_gpu_audit_bench.json`) |
| `DragonFluidGpuPass` + Validazione Scientifica | **Completato e verificato** | 0 NaN/Inf, 100% ostacoli SDF azzerati, `0.079 ms` @ 128² / `0.313 ms` @ 256² |
| DragonVault 3.0 `RDEVB003` + 1000 Fuzz + Soak | **Completato e verificato** | Warm-load `29.13 ms` @ 100k, 1.000 payload fuzz + 50-cicli soak passati |
| 32 Hero VFX + 254 Asset Ufficiali (286 totali) | **Completato e verificato** | File standalone su disco + zero cicli dipendenza + `engine-cli showcase --list` |
| Editor DragonVault Panel & Niagara Editor | **Completato e verificato** | Finestra apribile in `engine_editor`, 0 warning `--no-default-features` |
| Half-Res Fill-Rate Pass & Volumetric Raymarch Live | **Parzialmente implementato** | Architettura/shader presenti; compositing half-res live da integrare in pass successivo |
| GPU Thumbnail Baking PNG batch per tutti i 286 asset | **Parzialmente implementato** | Screenshot Vulkan reale `mandato15_vfx_showcase.png` funzionante; batch baker 286 PNG aperto |
| `VK_LAYER_KHRONOS_validation` (§53) | **Bloccato dall'ambiente** | LunarG SDK non installato localmente; hook `RDE_VK_VALIDATION=1` pronto per CI/workstation |
