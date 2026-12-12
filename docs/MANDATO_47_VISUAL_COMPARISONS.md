# Differenze fra catture RGB a 8 bit

Un fotogramma dopo la finestra di misura. La differenza misura la variazione, senza riferimento fisico o giudizio di qualita.

| Coppia | Scena | MAD | Pixel con almeno un canale oltre 8 (%) |
|---|---|---:|---:|
| baseline / raster47 | 01_modern_living_room | 1.77010 | 10.1775 |
| baseline / raster47 | 03_fsb_operator_studio | 0.00000 | 0.0000 |
| baseline / raster47 | 02_cozy_stone_house | 0.00086 | 0.0023 |
| baseline / raster47 | 17_omnidirectional_point_shadows | 0.29322 | 1.0842 |
| baseline / raster47 | 20_optical_glass_caustics_lab | 0.02280 | 0.0197 |
| stress46 / raster47 | 19_clustered_1024_lights_stress | 13.14172 | 44.6215 |
| full47 / rt47 | 20_optical_glass_caustics_lab | 0.00331 | 0.0224 |
| control / ddgi | 20_optical_glass_caustics_lab | 0.18749 | 0.1554 |
| fixed / vsm | 13_active_shadows_pcss | 0.20510 | 0.4209 |
| fixed / vsm | 17_omnidirectional_point_shadows | 0.19213 | 0.2704 |
| legacy / abbe56 | 20_optical_glass_caustics_lab | 0.02888 | 0.1888 |
| rtx_before / rtx_compact | 01_modern_living_room | 0.00000 | 0.0000 |
| rtx_before / rtx_compact | 20_optical_glass_caustics_lab | 0.00000 | 0.0000 |
| compact_ctrl / progressive | 20_optical_glass_caustics_lab | 0.27708 | 0.1336 |
| hybrid_control / hybrid | 20_optical_glass_caustics_lab | 0.35557 | 0.1585 |
| final_full / final_rt | 01_modern_living_room | 0.00000 | 0.0000 |
| final_full / final_rt | 20_optical_glass_caustics_lab | 0.00331 | 0.0224 |
| baseline / final_raster | 01_modern_living_room | 1.62473 | 5.4249 |
| baseline / final_raster | 03_fsb_operator_studio | 0.35406 | 0.9886 |
| baseline / final_raster | 02_cozy_stone_house | 0.31641 | 0.4514 |
| baseline / final_raster | 17_omnidirectional_point_shadows | 1.03685 | 2.4354 |
| baseline / final_raster | 20_optical_glass_caustics_lab | 0.14684 | 0.4011 |
| stress46 / final_raster | 19_clustered_1024_lights_stress | 13.86679 | 44.6945 |
