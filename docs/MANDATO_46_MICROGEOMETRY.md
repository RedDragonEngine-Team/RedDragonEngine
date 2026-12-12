# MANDATO 46 — WS10: Microgeometry, POM & Surface Detail

## 1. Stato Consolidato
- Parallax Occlusion Mapping (POM) con self-shadowing, detail normal mapping multi-scala, triplanar mapping e anti-tiling stocastico presenti e collegati nei materiali PBR (`shaders.rs`, `visual_fidelity_m39.rs`).
- Nessuna regressione introdotta dal Depth Prepass adattivo o dal Hi-Z guard M46.
- Verificato su murature in pietra (`02_cozy_stone_house`, 14.27M triangoli a `10.135 ms`), legno e tessuti (`01_modern_living_room`) e pavimento calcareo (`20_optical_glass_caustics_lab`).
