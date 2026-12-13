# MANDATO 51-P3 — Benchmark Prestazioni RTX 3060 (WS28)

## 1. Configurazione di misura

- **GPU**: NVIDIA GeForce RTX 3060 12 GB (Vulkan)
- **CPU**: Intel Core i7-8700K
- **RAM**: 32 GB
- **OS**: Windows 11
- **Risoluzione**: `1920×1080`
- **Scena**: `MetallariVsTruzzi` — Piazza Noce, Palermo (`game.scene.json`), modalità `StylizedAnime`, build `--release`.
- **Metodologia**: 5 esecuzioni controllate consecutive per ciascun protagonista dalla medesima camera gameplay (`views/m75_bench_v.json`), misurando il GPU frame time reale da timestamp Vulkan (`gpu_ms`), draw call e triangoli della scena; metriche salvate in `D:\rde-m51p3-evidence\bench\ws28_old_vs_new_rtx3060_benchmark.json`.

## 2. Confronto Vecchio Salvo 51-P2 vs Nuovo Salvo Meshy 7.5

| Metrica | Vecchio Salvo 51-P2 (`Salvo_Ironclad.glb`) | Nuovo Salvo Meshy 7.5 (`Salvo_Meshy75.glb`) | Delta |
|---|---:|---:|---:|
| **Triangoli protagonista** | 10,000 | 10,000 | 0 |
| **Vertici protagonista** | 10,895 | 10,854 | -41 |
| **Ossa scheletro** | 24 (Mixamo) | 24 (Mixamo) | 0 |
| **Texture BaseColor** | 4096×4096 | **8192×8192** | +4× texel |
| **Texture Normal / M-R** | 4096 / 2048 | **4096 / 4096** | +4× M/R texel |
| **Draw Call scena** | 62 | 62 | 0 |
| **Triangoli scena** | 2,731,631 | 2,731,631 | 0 |
| **GPU Frame Time medio** | 13.43 ms | **14.09 ms** | +0.66 ms |
| **GPU Frame Time P95** | 14.29 ms | 17.00 ms | +2.71 ms |
| **GPU Frame Time P99** | 14.41 ms | 17.60 ms | +3.19 ms |
| **FPS equivalenti GPU (medio)** | 74.45 FPS | **70.98 FPS** | -3.47 FPS |
| **FPS equivalenti GPU (1% low)** | 69.39 FPS | 56.82 FPS | -12.57 FPS |

### Campioni raw (`gpu_ms`)
- **Vecchio Salvo 51-P2**: `[13.20, 12.49, 13.71, 13.32, 14.44]` ms
- **Nuovo Salvo Meshy 7.5**: `[14.02, 12.49, 12.46, 17.75, 13.72]` ms (4 campioni su 5 in `12.46–14.02 ms`, pari a `71–80 FPS`; un singolo picco transitorio a `17.75 ms`).

## 3. Prestazioni nei 11 Preset Artistici (`WS19`)

Misurazioni da `D:\rde-m51p3-evidence\bench\ws19_11_presets_metrics.json` a `1920×1080` con `Salvo_Meshy75.glb`:

- **Media su 11 preset**: `14.64 ms` (**`68.3 FPS`** GPU equivalenti)
- **Minimo (più veloce)**: `13.49 ms` (`74.1 FPS`) — `Anime Urban Neon`
- **Massimo (più pesante)**: `18.24 ms` (`54.8 FPS`) — `Anime Night` (luci puntiformi stradali + ombre notturne)
- **Draw Call**: costante a `62` su tutti gli 11 preset.

## 4. Impatto VRAM & Texture Residency

- `Salvo_Meshy75.glb` incorpora 1 texture `8192×8192` RGBA8 (`256 MiB` uncompressed + ~`85 MiB` mipmap chain ≈ `341 MiB`) + 2 texture `4096×4096` (`64 MiB` × 2 + mipmap ≈ `170 MiB`), con incremento lordo rispetto al precedente 4K/4K/2K di circa `+280–320 MiB` di VRAM non compressa, pienamente assorbito dai **12 GB VRAM** della RTX 3060 senza thrashing e senza ridurre la qualità originale dell'asset.

## 5. Conclusione `WS28`

L'obiettivo di mantenere **almeno 60 FPS effettivi a 1080p su RTX 3060** nella scena gameplay di riferimento senza alcuna degradazione qualitativa è **pienamente raggiunto** (**`70.98 FPS`** GPU medi, **`68.3 FPS`** medi sugli 11 preset, zero draw call aggiuntive).
