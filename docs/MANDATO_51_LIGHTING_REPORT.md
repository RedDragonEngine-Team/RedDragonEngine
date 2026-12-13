# MANDATO 51 — Lighting & Color Grading Report

## Audit pipeline grafica attiva in MetallariVsTruzzi
Verificati realmente attivi nel renderer Vulkan standalone su RTX 3060:
- HDR rendering, tone mapping e color grading (`ColorGradingPreset`: `Anime`, `WarmSunset`, `ColdNight`, `Urban`, `Cinematic`, `FilmNeutral`).
- Directional sun/moon light con ombre dinamiche e luci locali dei lampioni di Piazza Noce (`Lampione_PiazzaNoce_1..6`).
- Bloom controllato, fog atmosferica e GI ambientale (`gi_intensity`).
- 68–72 draw call, 2,75M triangoli, 11,8–13,9 ms GPU a 1080p.

## 11 Preset Artistici Anime (`crates/engine_render/src/lighting_presets.rs`)
Aggiunti e testati tutti gli 11 preset richiesti dal Mandato 51 (WS22), indipendenti dai profili prestazionali e caricabili sia dall'editor sia in standalone (`Content/Data/lighting_preset.json` / `RDE_LIGHTING_PRESET`):

| Preset | Evidenza Vulkan | Caratteristiche chiave |
| --- | --- | --- |
| `Anime Daylight` | `shots/10_piazza_day.png` | Luce solare calda siciliana (`2.08`), cielo blu vivido, grading `Anime` |
| `Anime Overcast` | `shots/preset_overcast.png` | Luce diffusa morbida (`1.26`), GI alta (`0.99`), grading `FilmNeutral` |
| `Anime Golden Hour` | `shots/preset_golden_hour.png` | Sole basso dorato (`2.35`), bloom caldo (`0.21`), `WarmSunset` |
| `Anime Sunset` | `shots/11_piazza_sunset.png` | Ombre lunghe arancioni, cielo viola-indaco, `WarmSunset` |
| `Anime Night` | `shots/12_piazza_night.png` | Notte blu profonda (`0.46`), lampioni ambra leggibili, `ColdNight` |
| `Anime Urban Neon` | `shots/13_piazza_neon.png` | Luce viola urbana (`0.64`), bloom `0.41`, forte contrasto monumento/notte |
| `Anime Rain` | `shots/14_piazza_rain.png` | Atmosfera fredda umida, fog `0.006`, `ColdNight` |
| `Anime Concert` | `shots/preset_concert.png` | Palette palco magenta/viola (`0.98`), bloom `0.48`, grading `Anime` |
| `Anime Combat` | `shots/preset_combat.png` | Contrasto marcato per leggibilità attacchi, esposizione `0.97` |
| `Anime Dialogue` | `shots/preset_dialogue.png` | Luce morbida frontale per primi piani, GI `0.97`, `FilmNeutral` |
| `Anime Cinematic` | `shots/preset_cinematic.png` | Blue hour cinematografica con rim caldo, grading `Cinematic` |

Test automatici: `lighting_presets::tests::test_all_directional_lighting_presets_produce_valid_settings` (22 preset totali verificati, 0 fallimenti).
