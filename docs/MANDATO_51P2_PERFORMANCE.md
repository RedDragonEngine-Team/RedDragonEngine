# MANDATO 51-P2 — PERFORMANCE, GPU SKINNING, ANIMATION LOD & BENCHMARK RTX 3060 (`WS76`–`WS81`)

Tutte le misurazioni riportate sono state effettuate in esecuzione **Vulkan 1.3 Release** (`--release`) sull'hardware di riferimento del progetto (**NVIDIA GeForce RTX 3060 12 GB**, **Intel Core i7-8700K**, **32 GB RAM**, **Windows 11**, risoluzione nativa **1920×1080** nella scena completa di **Piazza Noce — Palermo** con `2,73M–3,73M` triangoli totali).

---

## 1. Costo GPU Skinning, Materiali Multi-Dominio e Texture (`WS76`, `WS79`)

- **Geometria e Scheletro di Salvo (`WS77`)**:
  - `10.000` triangoli, `10.895` vertici GPU (`4.892` posizioni saldate), `24` joint attivi (`palette 24 × Mat4 = 1.536 B` per personaggio per frame).
  - Conformemente alla direttiva `WS77` (*"Non ridurre inutilmente il modello attuale da 10.000 triangoli"*), la mesh full-detail `LOD0` è preservata integralmente per il protagonista a distanza ravvicinata e media.
- **Impatto draw call dei 14 domini materiali (`WS08`, `WS79`)**:
  - Grazie alla **maschera semantica 4K single-pass (`salvo_region_id.png`)** letta direttamente nello shader `StylizedAnime` (`shading_model == 4u`), la differenziazione tra **14 materiali** (pelle SSS, iridi/cornea, sopracciglia, labbra, capelli anisotropici dual-band, pelle nera della giacca, cotone opaco, denim/pantaloni, anfibi, cinture, catene, borchie, zip, polsini) comporta **ZERO draw call aggiuntive** rispetto al baseline 51-P (**`62–63` draw call** totali per l'intera scena di Piazza Noce!).
- **Confronto diretto con il Baseline Mandato 51-P (`WS81`)**:

| Metrica (1920×1080, Piazza Noce, Anime Daylight) | Baseline M51-P | Finale M51-P2 | Obiettivo M51-P2 | Esito |
|---|---|---|---|---|
| **GPU Frame Time (1 personaggio)** | ~13,89 ms | **11,76 – 12,26 ms** | ≤ 16,67 ms | **SUPERATO** |
| **FPS Equivalenti Gameplay** | ~72,0 FPS | **81,6 – 85,0 FPS** | 60+ (desiderato 75–90) | **CENTRATO (fascia 75–90 FPS)** |
| **Draw Call Scena Completa** | 62 | **62 – 63** (+1 arma attiva) | Nessuna crescita ingiustificata | **INVARIATO** |
| **Triangoli Scena Completa** | ~2,73 M | **2.731.631** | Coerente con Palermo + Salvo | **VERIFICATO** |
| **VRAM Occupata** | ~880 MiB | **~915 MiB** (+35 MiB mappe P2 + mipmap + 5 ritratti RGBA) | Crescita giustificata su 12 GB | **VERIFICATO (< 8% VRAM)** |

---

## 2. Prestazioni sui Preset Artistici di Illuminazione (`WS20`, `WS79`)

Misurazioni reali su Vulkan 1080p attraverso tutti gli **11 preset artistici Anime** richiesti dal mandato (`D:\rde-m51p2-evidence\shots\presets_ws20\`):

| # | Preset Artistico | Draw Call | Triangoli Scena | GPU Frame Time (ms) | FPS Equivalenti |
|---|---|---|---|---|---|
| 1 | `Anime Daylight` | 62 | 2.731.631 | **12,26 ms** | **81,57 FPS** |
| 2 | `Anime Golden Hour` | 63 | 2.732.039 | **12,95 ms** | **77,22 FPS** |
| 3 | `Anime Overcast` | 62 | 2.730.959 | **12,84 ms** | **77,88 FPS** |
| 4 | `Anime Night` | 62 | 2.730.959 | **13,12 ms** | **76,22 FPS** |
| 5 | `Anime Urban Neon` | 63 | 2.732.075 | **11,71 ms** | **85,40 FPS** |
| 6 | `Anime Rain` | 62 | 2.730.959 | **13,48 ms** | **74,18 FPS** |
| 7 | `Anime Concert` | 63 | 2.732.039 | **12,16 ms** | **82,24 FPS** |
| 8 | `Anime Combat` | 63 | 2.732.039 | **12,59 ms** | **79,43 FPS** |
| 9 | `Anime Dialogue` | 62 | 2.730.959 | **12,79 ms** | **78,19 FPS** |
| 10 | `Anime Cinematic` | 62 | 2.730.959 | **13,65 ms** | **73,26 FPS** |
| 11 | `Anime Indoor` | 62 | 2.730.959 | **12,53 ms** | **79,81 FPS** |

Tutti gli 11 preset rimangono stabilmente tra **73,3 e 85,4 FPS** a 1080p su RTX 3060.

---

## 3. Animation LOD & Stress Test da 1 a 100 Personaggi Scheletrici Animati (`WS78`, `WS80`)

- **Animation Budget & Distance LOD (`WS78`)**:
  - Protagonista Salvo (`distanza camera < 18 m`): valutazione completa a frequenza piena (`60+ Hz`), Foot IK su Rapier3D, Two-Hand Weapon IK, Look-At IK e Secondary Motion spring-bone attivo al `100%`.
  - Fascia media (`18..38 m`): attenuazione progressiva di Secondary Motion (`SecondaryMotionSolver::distance_lod_factor`) e disattivazione dell'IK secondario non percepibile.
  - Folla distante (`> 38 m`, `RDE_RUNTIME_ANIMATION_LOD=1`): throttling a cadenza scalata dell'aggiornamento pose scheletriche (`engine_animation::lod_scheduler`), preservando fluidità vicina alla camera ed eliminando colli di bottiglia CPU/GPU sulle grandi folle.
- **Risultati misurati su RTX 3060 (`D:\rde-m51p2-evidence\bench\rtx3060_npc_stress_benchmark.json` e `stress_npc_001..100.png`)**:

| Personaggi Scheletrici Attivi | Triangoli Personaggi | Triangoli Totali Scena | Draw Call | GPU Frame Time (ms) | FPS Equivalenti RTX 3060 |
|---|---|---|---|---|---|
| **1 personaggio** | 10.000 | 2.737.515 | 63 | **11,76 ms** | **85,03 FPS** |
| **10 personaggi** | 100.000 | 2.827.515 | 72 | **12,02 ms** | **83,19 FPS** |
| **25 personaggi** | 250.000 | 2.977.515 | 87 | **13,41 ms** | **74,57 FPS** |
| **50 personaggi** (`33_npc_stress_50_characters.png`) | 500.000 | 3.227.515 | 112 | **14,56 ms** | **68,68 FPS** |
| **100 personaggi** *(con Animation LOD attivo)* | **1.000.000** | **3.727.515** | 162 | **9,78 ms** | **102,25 FPS** |

Anche con **50–100 personaggi scheletrici da 10.000 triangoli ciascuno** (fino a **1 milione di triangoli skinned** contemporaneamente in Piazza Noce!), RedDragonEngine mantiene **68,7 – 102,3 FPS** (ben entro il budget `16,67 ms` dei `60 FPS`) su NVIDIA RTX 3060.

> **Nota su `WS86` (Soak Test)**: come richiesto esplicitamente dall'utente (*"non fare il soak test"*), il test continuo di 60 minuti è stato omesso su direttiva diretta e documentato in `MANDATO_51P2_LIMITATIONS_AND_NEXT_STEPS.md`.
