# RedDragonEngine — Guida Utente VFX Editor & Creazione Nuovi Preset

Questa guida documenta l'utilizzo operativo dell'**Advanced VFX Engine** in **Modalità Semplice** e **Modalità Avanzata**, l'integrazione con **Blueprint**, l'**AI VFX Authoring** (MCP / CLI / Editor) e la procedura completa per creare, salvare e condividere nuovi preset VFX senza toccare il codice sorgente del motore.

---

## 1. Accesso al VFX Editor e alle 5 Laboratory Scenes

1. Avvia l'editor (`target/release/engine-editor.exe` oppure `target/release/engine-editor.exe --project MetallariVsTruzzi`).
2. Apri la scheda documento **Niagara / VFX Editor** dalla barra superiore o cliccando un `NiagaraActor` nell'Outliner.
3. Nella barra degli strumenti in alto del VFX Editor trovi:
   - **`✨ Modalità Semplice`** / **`🕸 Modalità Avanzata`**: commutazione istantanea sullo stesso `NiagaraSystemAsset`.
   - **`💾 Save VFX`** / **`🔄 Hot-Reload`**: salvataggio e ricaricamento a caldo su disco in formato versionato `.vfx.json` (`VfxVersionedEnvelope<NiagaraSystemAsset>`, schema `v2`).
   - **`↩` / `↪`**: stack **Undo / Redo** dedicato alle modifiche VFX.
   - **`▶ Spawn in 3D`**: posiziona immediatamente l'effetto selezionato nella scena 3D davanti alla camera.
   - **`🧪 5 Laboratory Scenes ▾`**: apre con 1 click una delle 5 scene dimostrative interattive:
     1. **VFX Laboratory** — galleria completa delle 8 categorie su piedistalli illuminati.
     2. **Fire Laboratory** — candela, torcia, falò, braciere, fuoco blu al plasma, fuoco magico e lanciafiamme con risposta a vento e pioggia.
     3. **Anime Combat Laboratory** — aure, trasformazione elettrica, cerchio magico SDF, raggio energetico, fendente dimensionale e composizione multifase sincronizzata.
     4. **Physics VFX Laboratory** — collisioni multi-strategia e reazioni guidate dalle proprietà fisiche dei materiali (`Metal`, `Wood`, `Rock`, `Glass`, `Water`).
     5. **VFX Stress Test** — arena di scalabilità da **1.000** fino a **1.000.000** di particelle SoA parallele.

---

## 2. Modalità Semplice (Creazione Rapida Senza Nodi)

Pensata per game designer e artisti che vogliono risultati immediati:
- **Libreria di 115+ Preset in 8 Categorie** (colonna sinistra): filtra per categoria (*Fuoco & Combustione*, *Acqua & Liquidi*, *Elettricità*, *Fumo & Atmosfera*, *Impatti & Distruzione*, *Energia & Anime*, *Effetti Ambientali*, *Gameplay & Status*) o cerca per parola chiave; premi **`▶ 3D`** per spawnare subito nella scena.
- **12 Controlli Semantici Intuitivi** (colonna destra):
  1. `Dimensione` (`0.2x .. 4.0x`)
  2. `Intensità Emissiva` (`0.1 .. 5.0`)
  3. `Colore` (picker RGBA HDR)
  4. `Temperatura (K)` (`800K .. 11000K`, spettro fisico di Planck per tizzoni, fiamme e plasma blu)
  5. `Quantità Fumo`
  6. `Scintille & Tizzoni`
  7. `Turbolenza Curl`
  8. `Vento Locale X`
  9. `Durata (s)`
  10. `Qualità Scalability` (`Minimal`, `Low`, `Medium`, `High`, `Ultra`)
  11. `Luce Dinamica PBR/GI`
  12. `Propagazione Fuoco`
- **Confronto Varianti A / B**: clicca **`📌 Salva Variante A`** prima di sperimentare nuovi valori e usa **`⇄ Scambia A ↔ B`** per confrontare istantaneamente le due versioni nella preview e nel mondo 3D.
- **Ambiente & Accessibilità**: regola **Vento globale**, **Pioggia** (che attenua le fiamme aumentando il vapore/fumo), **Filtro Fotosensibilità Flash** e scala **Camera Shake**.

---

## 3. Modalità Avanzata (9-Stage Visual Effect Graph & Profiler)

Attivando **`🕸 Modalità Avanzata`** accedi al controllo granulare completo:
- **Preview 3D Multi-Ambiente**: commuta tra `Studio`, `Day`, `Night` e `Storm`, con controlli di velocità (`0.1x .. 2.5x`), `Play/Pause`, `Restart` e avanzamento singolo frame **`⏭ +1f`**.
- **9-Stage Visual Effect Graph**:
  1. `System Init`
  2. `Emitter Init`
  3. `Particle Spawn`
  4. `Particle Update`
  5. `Simulation`
  6. `Collision`
  7. `Event Processing`
  8. `Rendering`
  9. `Particle Destruction`
  Usa **`+ Aggiungi Nodo`** per inserire forme di emissione (`Sphere`, `Torus`, `Cone`, `Box`), rumore procedurale `Curl Noise`, galleggiamento termico (`ThermalBuoyancy`), vortici, collisioni SDF, sub-emitter, luci dinamiche e distorsione. Premi **`⚡ Compile SPIR-V`** per eseguire Constant Folding, Dead-Node Elimination e compilazione WGSL -> **Vulkan 1.3 SPIR-V** tramite `VfxCompilerCache`.
- **Profiler VFX Integrato & Optimization Advisor** (scheda **`📊 Profiler & Advisor`**):
  - Monitora in tempo reale particelle attive, emitter, `CPU Sim ms`, `GPU Render ms`, `RAM SoA`, `VRAM GPU`, draw call (`2` batch Depth-Read-Only: Alpha + Additive), overdraw stimato, luci dinamiche e hit/miss della cache shader.
  - Seleziona una delle **8 Viste Diagnostiche** (`Particle Density`, `Overdraw Heatmap`, `Collision Contacts`, `Velocity Vectors`, `Fixed AABB Bounds`, `LOD Tier Colors`, `GPU Timing & VRAM`).
  - Consulta i suggerimenti automatici dell'**Optimization Advisor** (es. consolidamento luci secondarie, riduzione `max_cull_distance`, compensazione area ottica).

---

## 4. AI VFX Authoring (Linguaggio Naturale & Ottimizzazione GPU)

- **Dentro l'Editor**: scrivi una descrizione in italiano o inglese nella barra **AI VFX Authoring** (es. *"fuoco blu alto 3 metri con scintille e vento"*, *"aura energetica dorata con scariche elettriche"*, *"esplosione anime con onda d'urto, fumo e detriti"*) e premi **`✨ Genera VFX da Prompt`**. Il sistema genera un `NiagaraSystemAsset` multi-emitter + un `VfxGraph` a 9 stadi completamente ispezionabili e modificabili.
- **Ottimizzazione Automatica Budget**: premi **`⚡ Ottimizza Costo GPU (-35%)`** per ridurre il numero di particelle compensando il raggio ottico con legge $\sqrt{1 / k}$ e consolidando le luci dinamiche ridondanti.
- **Via MCP / Agenti AI**:
  - `engine.vfx_generate_from_prompt` (`{ "prompt": "...", "spawn": true, "position": [0, 1, 0] }`)
  - `engine.vfx_optimize_budget` (`{ "system_name": "NS_Fire_Campfire", "reduction_01": 0.35 }`)
  - `engine.vfx_list_presets` (`{ "category": "Anime" }`)
  - `engine.vfx_spawn` (`{ "system_name": "COMP_CinematicEnergyBlast", "position": [0, 1.2, 0] }`)
  - `engine.vfx_open_lab` (`{ "lab": "fire_laboratory" }`)

---

## 5. Controllo VFX da Blueprint (24 Nodi)

Nel **Blueprint Editor** (menu contestuale tasto destro, categorie `VFX | *`) sono disponibili tutti i 24 nodi runtime:
- **Spawn & Composizione**: `Spawn VFX`, `Spawn VFX Attached (Socket)`, `Spawn VFX At Location`, `Spawn Multi-Phase VFX Composition`.
- **Playback & Stato**: `Play VFX`, `Pause VFX`, `Stop VFX`, `Destroy VFX`, `Trigger VFX Burst`, `Enable VFX Emitter`, `Disable VFX Emitter`, `Get VFX Status`.
- **Parametri a Caldo (senza ricreare l'effetto)**: `Set VFX Parameter`, `Set VFX Color`, `Set VFX Intensity`, `Set VFX Direction`, `Set VFX Scale`, `Set VFX Quality (LOD)`.
- **Fisica & Socket**: `Attach VFX To Socket`, `Set VFX Vector Field / Turbulence`, `Set VFX Collision Mode`.
- **Eventi Callback**: `Event On VFX Finished`, `Event On VFX Collision` (con pin `Hit Location`), `Event On VFX Custom Event`.

---

## 6. Guida Passo-Passo alla Creazione di Nuovi Preset e Binding di Gioco

### A. Creare e salvare un nuovo Preset VFX (`.vfx.json`)
1. Apri il **VFX Editor**, scegli un archetipo vicino dalla libreria (oppure premi **`+ New`** / usa un prompt AI).
2. Regola i parametri in **Modalità Semplice** e affina emitter/moduli (`topology`: `BillboardSprite`, `RealisticFire`, `VelocityStreak`, `RibbonTrail`, `ElectricBeam`, `MeshOctahedron`, `SdfRing`, `SdfMagicCircle`, `SurfaceDecal`, `SpeedLineWedge`; `blend_mode`: `Alpha` o `Additive`) in **Modalità Avanzata**.
3. Verifica nel **Profiler** che `Overdraw` e `Luci Dinamiche` rientrino nel budget della categoria.
4. Premi **`💾 Save VFX`**: l'effetto viene salvato in `projects/<NomeProgetto>/Content/Particles/<NomeEffetto>.vfx.json` con `schema_version: 2` e metadati `provenance`.
5. Modificando il file `.vfx.json` esternamente, premi **`🔄 Hot-Reload`** per aggiornarlo istantaneamente in scena senza riavviare l'editor.

### B. Collegare i Preset VFX a un Gioco senza Hardcoding (`vfx_bindings.json`)
Ogni progetto configura i propri effetti di combattimento, movimento, abilità e veicoli nel file data-driven `projects/<NomeProgetto>/Content/Data/vfx_bindings.json`:

```json
{
  "light_hit_vfx": "NS_Hit_Punch",
  "heavy_hit_vfx": "NS_Hit_Kick",
  "weapon_hit_vfx": "NS_Hit_Weapon",
  "critical_hit_vfx": "NS_Hit_Shockwave",
  "weapon_trail_color": [1.0, 0.16, 0.58, 0.96],
  "unarmed_trail_color": [0.18, 0.88, 1.0, 0.92],
  "dodge_vfx": "NS_Anime_Teleport",
  "parry_vfx": "NS_Debris_MetalSparks",
  "block_vfx": "NS_Anime_EnergyShield",
  "landing_vfx": "NS_Hit_LandingDust",
  "enemy_stun_vfx": "NS_Game_Stun",
  "enemy_death_vfx": "NS_Anime_Dissolve",
  "skill_slot_vfx": [
    "NS_Anime_EnergyWave",
    "NS_Anime_ElectricAura",
    "NS_Anime_DimensionSlash",
    "COMP_CinematicEnergyBlast"
  ],
  "vehicle_exhaust_vfx": "NS_Env_ExhaustSmoke",
  "vehicle_drift_vfx": "NS_Env_TireSmoke"
}
```
Qualsiasi ID che inizia con `COMP_` avvia automaticamente una **Composizione Multifase Sincronizzata** (`VfxEffectComposition`) comprensiva di sotto-effetti temporizzati, audio, luci dinamiche, camera shake e hitstop.
