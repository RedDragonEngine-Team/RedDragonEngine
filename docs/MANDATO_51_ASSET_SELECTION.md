# MANDATO 51 — Asset Selection Report

## Criteri di selezione
Gli asset di `D:\materiale-per-engine` (15.211 file, 42,69 GB inventariati in `D:\rde-m51-evidence\inventory.csv` e `models-complete.csv`) sono stati valutati senza importazione indiscriminata e senza alterare i file sorgente originali.

## Asset selezionati e integrati nel progetto

| Categoria | Asset selezionati | Destinazione nel progetto | Stato |
| --- | --- | --- | --- |
| **Animazioni combattimento/salto** | `Jumping.fbx`, `Standing_Melee_Attack_Horizontal.fbx` | `Content/Animations/Mixamo/` + `Content/Data/player_clips.json` | Integrati e retargettati su 52 tracce |
| **Audio UI & Ambiente Palermo** | Tonefirst Classic UI-Free & Fab City Ambience Pack (`Suoni fab`) | `Content/Audio/UI/`, `Content/Audio/Ambience/` | Integrati e documentati in `ATTRIBUTION.txt` |
| **Audio combattimento & passi** | `sfx_footstep_stone_1/2.wav`, `sfx_jump_takeoff.wav`, `sfx_land_ground.wav`, `sfx_colpo_rapido.wav`, `sfx_pugno_pesante.wav`, `sfx_fendente_chitarra.wav`, `sfx_onda_growl.wav`, `sfx_urlo_dannati.wav` | `Content/Audio/` + `Content/Data/action_sounds.json` | Integrati e mappati nel runtime |
| **Modelli 3D urbani & prop** | `mesh_city_scooter` + `mat_scooter_cyan`, `mesh_v_guitar` + `mat_guitar_explorer`, `heavy_metal_guitar.glb`, `PalermoAnimePBR/*` | `Saved/materials/`, `Content/Models/`, `Content/Data/interactables.json` | Integrati in scena |
| **Cartografia reale Palermo** | OSM Quartiere Noce + LiDAR + 1.000 tile pacchettizzate | `Content/Data/palermo_tiles/`, `Saved/gis_fused_*.json` | Preservati integralmente |

## Asset esclusi o rimandati
- **338 file macOS `._*.wav`**: esclusi automaticamente dalla selezione sonora.
- **72 archivi ZIP non estratti**: lasciati intatti nell'archivio sorgente per evitare duplicazioni e problemi di licenza non verificata.
- **Personaggi generici FBX**: non sostituiti automaticamente al rig esistente di Salvo (`Remy.glb`) per preservare l'identità, lo scheletro a 68 ossa e la compatibilità delle clip esistenti.
