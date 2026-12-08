# Third-Party Assets & License Registry (`RedDragonEngine` & `MetallariVsTruzzi`)

> Registro auditabile delle fonti dati, modelli 3D, animazioni, texture ed effetti sonori con verifica di licenza e compatibilità commerciale.

| ID | Asset / Dataset | Autore / Fonte | Licenza | Uso Commerciale | Attribuzione Richiesta | Destinazione |
|---|---|---|---|---|---|---|
| `GIS-01` | `palermo_tiles` (1.000 tile urbani) | Emanuele Bonura — [palermo-drive](https://github.com/EBonura/palermo-drive) | **MIT License** | Sì | Sì (Copyright notice) | `projects/MetallariVsTruzzi/Content/Data/palermo_tiles/` |
| `GIS-02` | Geometrie stradali e POI Palermo | OpenStreetMap contributors (`osm_noce_live.json`) | **ODbL 1.0** | Sì | Sì (`© OpenStreetMap contributors`) | `projects/MetallariVsTruzzi/Content/Data/gis_sources/` |
| `GIS-03` | Elevazione terreno LiDAR PST-A Sicilia | Ministero dell'Ambiente (MASE) — Geoportale Nazionale | **CC BY 4.0** | Sì | Sì (MASE / Geoportale Nazionale) | `projects/MetallariVsTruzzi/Content/Data/palermo_tiles/` |
| `GIS-04` | Carta Tecnica Comunale / Unità Volumetriche (2013) | Comune di Palermo — Portale Open Data | **CC BY 4.0 IT** | Sì | Sì (Comune di Palermo) | `projects/MetallariVsTruzzi/Content/Data/palermo_tiles/` |
| `GIS-05` | Dati trasporto pubblico AMAT GTFS | AMAT Palermo / Open Data | **CC BY 4.0** | Sì | Sì (AMAT Palermo) | `projects/MetallariVsTruzzi/Content/Data/gis_sources/amat_gtfs.zip` |
| `SFX-01..09` | 9 SFX procedurali (`sfx_jump_takeoff.wav`, `sfx_land_ground.wav`, `sfx_footstep_stone_1/2.wav`, `sfx_dodge_whoosh.wav`, `sfx_parry_clang.wav`, `sfx_vehicle_enter.wav`, `sfx_vehicle_horn.wav`, `sfx_ui_level_up.wav`) | Generati proceduralmente in RedDragonEngine | **CC0 / Original** | Sì | No | `projects/MetallariVsTruzzi/Content/Audio/` |
| `TEX-PROC` | Texture facciate, asfalto, pietra, neon e materiali PBR procedurali | Generati proceduralmente in RedDragonEngine (`engine_cli` / `engine_assets`) | **Original Engine Asset** | Sì | No | `projects/MetallariVsTruzzi/Content/Textures/` |
| `MESH-PROC` | Geometrie 3D veicoli, interni, alberi mediterranei, arredo urbano e segnaletica | Generati proceduralmente in `engine_world` | **Original Engine Asset** | Sì | No | Runtime / `engine_world` |

> **Nota di conformità**: nessun asset con licenza Non-Commercial (NC), Editorial Use Only, o estratto da altri videogiochi è presente nel registro di produzione. Tutti gli obblighi di attribuzione sono riportati anche in `projects/MetallariVsTruzzi/Content/Data/ATTRIBUTION.txt`.
