# MANDATO 46 — WS05: Extreme Hybrid Reflection Quality

## 1. Gerarchia Riflessi Unificata (Zero Energy Doubling)
1. **Hierarchical Exponential Hi-Z SSR** (roughness-adaptive, hit-distance validation, temporal reprojection, disocclusion rejection).
2. **Hardware Ray Query Reflections** in modalità RTX Hybrid (`rtx_production.rs`), coprendo riflessi fuori schermo su vetri, metalli, pavimenti lucidi e carrozzerie.
3. **Local Reflection Probes & Parallax-Corrected Cubemaps / Environment IBL** come fallback energeticamente coerente (sottrazione/sostituzione esatta della componente IBL dove SSR/RT hanno confidenza alta).

## 2. Validazione
- Verificata visivamente su `01_modern_living_room`, `03_fsb_operator_studio` (riflessi sul pavimento dello studio) e `20_optical_glass_caustics_lab` (riflessi Fresnel nitidi sulle sfere dielettriche e riflessi diffusi sul pavimento in pietra).
