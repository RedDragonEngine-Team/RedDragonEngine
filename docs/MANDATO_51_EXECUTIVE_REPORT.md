# MANDATO 51 — Executive Report

**Progetto:** RedDragonEngine & MetallariVsTruzzi (Palermo — Piazza Noce)  
**Branch:** `feature/mandato-51-anime-production-polish` (engine + progetto gioco allineati)  
**Hardware di validazione:** Intel Core i7-8700K, NVIDIA GeForce RTX 3060 12 GB, 32 GB RAM, Windows 11, Vulkan  
**Directory evidenze:** `D:\rde-m51-evidence` (`INDICE_M51.html`)

## Sintesi dei risultati conseguiti

1. **Stabilità, Bug Fix e Gameplay (M51-A / M51-G):**
   - Risolti tutti i difetti P1 individuati in baseline: slot numerici abilità allineati (`dedicated_heavy_attack`), blocco azioni/attacchi durante menu modali e dialoghi, perdita di focus e ritenzione dei tocchi brevi nel runtime, navigazione scelte dialogo da tastiera (`ArrowUp/Down`, `Enter`, `1..4`) sia in PIE sia in Standalone.
   - Risolto il contatto col suolo in Piazza Noce (`urban_finish_piazza_island` a `Y = 0.185 m`): snap raycast statico in `engine_runtime` e `m50_unified_session` per giocatore, NPC e interattivi (`01_salvo_front.png`, `02_salvo_rear.png`).
   - Sostituito il cubo segnaposto di `Scooter_Elaborato_ViaLanciaDiBrolo` con il modello 3D `mesh_city_scooter` + `mat_scooter_cyan`.

2. **Direzione Artistica, Materiali Palermo e Illuminazione Anime (M51-B / M51-C):**
   - Implementati 11 preset di illuminazione Anime configurabili (`Anime Daylight`, `Anime Overcast`, `Anime Golden Hour`, `Anime Sunset`, `Anime Night`, `Anime Urban Neon`, `Anime Rain`, `Anime Concert`, `Anime Combat`, `Anime Dialogue`, `Anime Cinematic`) in `engine_render::lighting_presets` con caricamento runtime (`Content/Data/lighting_preset.json` o `RDE_LIGHTING_PRESET`).
   - Calibrati i materiali di Salvo (riduzione riflesso capelli, skin e abbigliamento palco) e ricalibrati i materiali stradali di Palermo (`palermo_anime_asphalt`, `palermo_anime_road_basalt`, `palermo_anime_road_patched`: `roughness=0.88`, `wetness=0.02`, `specular_factor=0.45`) eliminando l'effetto specchio azzurro sull'asfalto asciutto.

3. **DragonUI, HUD e UX (M51-D):**
   - Risolte le deformazioni di ritratto e icone in viewport non-16:9 tramite scala uniforme del canvas logico in `DragonUiEguiBackend` (verificato su 8 aspect ratio).
   - Separate le targhette nemiche sovrapposte con priorità al bersaglio agganciato; corretto il diario missioni (titolo e riepilogo visibili prima dell'accettazione) e il layout multi-riga dell'inventario.

4. **Animazioni, Combat, DragonFX e DragonAudio (M51-E / M51-F):**
   - Esportate e collegate le clip FBX del progetto (`Jumping.fbx`, `Standing_Melee_Attack_Horizontal.fbx`) tramite `Content/Data/player_clips.json`; introdotto `WeaponSocketConfig` data-driven (`Content/Data/weapon_socket.json`).
   - Mappati i suoni di movimento e combattimento ai campioni WAV reali (`Content/Data/action_sounds.json`) eliminando il click sintetico sui passi.

5. **Prestazioni e Regressioni (M51-H):**
   - **71,4–73,3 FPS medi** a 1080p su RTX 3060 su tutti i preset testati (`13,18–13,87 ms` GPU, 68 draw call, 2,75M triangoli, 915,95 MiB VRAM costanti).
   - **240+ test automatici superati (0 fallimenti)** su `m50_certification_suite` (29/29 scenari WS88 + benchmark WS86/WS87), `engine_gameplay` (162), `engine_ui` (43), `engine_animation` (27), `engine_audio`, `engine_runtime` (4) ed `engine_render` (2).

## Valutazione onesta rispetto alle reference

La vertical slice è sensibilmente più pulita, coerente e giocabile rispetto alla baseline M50, ma restano limiti strutturali documentati in `MANDATO_51_REMAINING_LIMITATIONS.md` e `MANDATO_51_VISUAL_COMPARISON.md` (modello Mixamo Remy rispetto al design anime custom con capelli lunghi e giacca di pelle borchiata delle reference, soak test da estendere a 60 minuti completi, e posizionamento finale della chitarra equipaggiata vs pickup in scena).
