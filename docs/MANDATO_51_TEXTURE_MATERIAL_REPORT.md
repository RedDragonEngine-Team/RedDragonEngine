# MANDATO 51 — Texture & Material Report

## Audit dei materiali della scena di Palermo
L'audit su `projects/MetallariVsTruzzi/Saved/materials/` (172 materiali esportati in `game.materials.json`, censiti in `D:\rde-m51-evidence\materials.csv` e `catalogo.html`) ha rilevato:
1. **Asfalto e basolato stradale eccessivamente riflettenti di giorno**: `palermo_anime_asphalt.mat.json`, `palermo_anime_road_basalt.mat.json` e `palermo_anime_road_patched.mat.json` avevano `roughness = 0.48`, `wetness = 0.28` e `specular_factor = 1.0`, generando un riflesso azzurro a specchio su tutta la carreggiata diurna (`m51-hud.png`).
2. **Sovrascrittura dei materiali del personaggio in standalone**: il caricamento di `Remy.glb` sovrascriveva i materiali authorati `palermo_anime_eroe_*`.
3. **Glare eccessivo sui capelli di Salvo**: speculare troppo alto sul materiale capelli.

## Correzioni applicate
- **Materiali stradali Palermo (`6023342`)**: aggiornati `palermo_anime_asphalt`, `palermo_anime_road_basalt` e `palermo_anime_road_patched` a `roughness = 0.88`, `wetness = 0.02`, `specular_factor = 0.45`. Risultato verificato in `01_salvo_front.png` e `10_piazza_day.png`: asfalto opaco anime con strisce pedonali e grana ben leggibili.
- **Materiali del protagonista (`61844ff`)**: calibrati pelle, capelli e abbigliamento in `Saved/materials/palermo_anime_eroe_*.mat.json`.
- **Materiale scooter (`6023342`)**: applicato `mat_scooter_cyan` a `Scooter_Elaborato_ViaLanciaDiBrolo`.
- **Integrità riferimenti pacchetto (`0ac0fb3`)**: aggiunta validazione dei riferimenti materiali/texture nel pacchetto standalone.

## Verifica texture PBR
Le texture `Content/Textures/PalermoAnimePBR/asphalt_basecolor.png` (1254×1254, media RGB `[108.4, 112.5, 113.6]`) e `asphalt_mr.png` (R=255, G=234, B=0) risultano coerenti con la pipeline glTF Metallic-Roughness.
