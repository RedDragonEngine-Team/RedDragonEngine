# MANDATO 51-P — Character Integration Report

## Integrazione data-driven (zero hardcoding nell'engine)
- **`projects/MetallariVsTruzzi/Content/Data/protagonist.json`**: aggiunti i campi generici `character_model` (`Content/Characters/Salvo/Salvo_Ironclad.glb`), `character_scale` (`1.0`) e `character_material` (`palermo_anime_salvo_ironclad`).
- **Runtime Standalone (`crates/engine_runtime/src/main.rs`)**: carica il modello specificato in `protagonist.json` tramite l'importer canonico `import_gltf`, aggiorna la scala del root `Remy_Player` a `1.0` (1,80 m reali) e rimonta automaticamente le entità figlie `Remy_Part_0..N` sul nuovo mesh. Se `character_model` è assente, mantiene `Remy.glb` come fallback.
- **Dragon Editor & PIE (`crates/engine_editor/src/app/character_rig.rs`, `project_io.rs`)**: introdotta `load_remy_or_fallback_rig_for_project` che legge la stessa configurazione data-driven da `protagonist.json`, mantenendo piena parità tra Editor, PIE e Standalone.
- **Preservazione identità gameplay & salvataggi**: l'entità root gameplay, le statistiche, l'inventario, le abilità, i dialoghi, le missioni, il controller e il sistema di salvataggio restano al 100% compatibili. `Remy.glb` è conservato intatto come fallback/test asset.
- **Nuovo ritratto HUD (`Content/UI/Icons/portrait_metallaro.jpg`)**: generato direttamente dal renderer Vulkan di RedDragonEngine (`Anime Dialogue`, 512×512) dal volto del nuovo protagonista; il precedente ritratto è preservato come `portrait_metallaro_legacy.jpg`.
