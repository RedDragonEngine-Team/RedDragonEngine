# MANDATO 51 — Anime Rendering Report

## Pipeline Vulkan canonica
RedDragonEngine mantiene un unico renderer Vulkan canonico (`crates/engine_render`) in cui coesistono materiali PBR e materiali stilizzati Anime con illuminazione, ombre e color grading unificati.

## Interventi eseguiti in M51
- **Preservazione dei materiali authorati nel runtime (`0ac0fb3`)**: il caricamento del GLB del protagonista non sovrascrive più i materiali authorati del progetto (`palermo_anime_eroe_*`), preservando shading model, parametri dielettrici e calibrazione cromatica.
- **Calibrazione del protagonista (`61844ff`)**: ridotto il riflesso speculare anomalo sui capelli (`palermo_anime_eroe_capelli`), bilanciati i toni della pelle (`palermo_anime_eroe_pelle`) e dell'abbigliamento (`palermo_anime_eroe_maglia`, `palermo_anime_eroe_pantaloni`) per evitare l'effetto plastica sotto luce diretta (`before-materials-face.png` -> `hero51-face.png`, `03_salvo_face.png`).
- **11 Preset artistici Anime (`199cf5f`)**: `Anime Daylight`, `Anime Overcast`, `Anime Golden Hour`, `Anime Sunset`, `Anime Night`, `Anime Urban Neon`, `Anime Rain`, `Anime Concert`, `Anime Combat`, `Anime Dialogue`, `Anime Cinematic` integrati in `DirectionalLightingPreset` e applicabili sia dall'editor sia in standalone.
- **Coerenza cromatica notte/neon**: nei preset `Anime Urban Neon` (`13_piazza_neon.png`) e `Anime Concert` (`preset_concert.png`), le luci viola/magenta si combinano con i lampioni caldi dorati di Piazza Noce mantenendo leggibilità di monumento, facciate e silhouette.

## Limiti residui
- Non è ancora presente un pass dedicato di face SDF shadow map o hair anisotropic Kajiya-Kay personalizzato su `Remy.glb`; il personaggio usa il rig Mixamo attuale invece di una mesh anime custom con ciocche scolpite.
