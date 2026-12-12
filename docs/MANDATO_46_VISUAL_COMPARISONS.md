# MANDATO 46 — WS20: Visual Comparisons & Verified Captures

Tutte le immagini sono state ispezionate visivamente (`read_file`) senza artefatti di corruzione, NaN o geometria mancante:

1. **`D:\rde-m46-evidence\benchmarks\m46_rtx_optical\m46_prod_20_optical_glass_caustics_lab.png`**
   - 5 sfere ottiche in RTX Hybrid (`14.868 ms` / `67.3 FPS`): caustiche colorate Fresnel ben visibili sul pavimento (smeraldo, cristallo, ambra, cobalto, diffusa su frosted) + rifrazione invertita nitida delle 5 colonne retrostanti.
2. **`D:\rde-m46-evidence\benchmarks\m46_raster_key\m46_prod_20_optical_glass_caustics_lab.png`**
   - Confronto Raster Full (`5.332 ms` / `187.6 FPS`): Fresnel dielettrico pulito, dispersione screen-space e ombre di contatto morbide.
3. **`D:\rde-m46-evidence\benchmarks\m46_raster_key\m46_prod_01_modern_living_room.png`**
   - Appartamento reale 2.44M triangoli (`9.385 ms` / `106.6 FPS`): **cuscino del divano verde 100% integro** (conferma fix Hi-Z), tende trasparenti con fast-path GI pulito, tavoli in legno e camino.
4. **`D:\rde-m46-evidence\benchmarks\m46_raster_key\m46_prod_03_fsb_operator_studio.png`**
   - Personaggio reale `fsb_operator.glb` (`4.909 ms` / `203.7 FPS`): materiali mimetici, arma, riflessi pavimento e HDRI calibrati.
