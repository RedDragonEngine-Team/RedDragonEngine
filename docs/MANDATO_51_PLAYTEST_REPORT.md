# MANDATO 51 — Playtest Report

## Sessioni di verifica eseguite
1. **Standalone Release (`D:\rde-m51-evidence\STANDALONE\MetallariVsTruzzi\MetallariVsTruzzi.exe`)**:
   - Avvio diretto in Piazza Noce con caricamento completo di 69 mesh cooked, 172 materiali, 12 patch MetaSound, 7 clip giocatore, 1.000 tile città, 8 NPC, 2 quest, 5 dialoghi e 2.200 strade GIS.
   - Verificati visivamente e via video (`baseline-full.mp4`, `m51-actions.mp4`, `clips51.mp4`): movimento, salto, animazione fendente (`Standing_Melee_Attack_Horizontal.fbx`), diario missioni (`journal-after.png`), inventario (`inventory-after.png`), mappa mondo GIS (`m51-map.png`), dialogo con Dario "Hammer" Rizzo con selezione scelte da tastiera (`dario-prompt.png` -> `dario-talk.png` -> `dario-choices.png` -> `dario-answer.png` -> `dario-advance.png`), e tutti gli 11 preset di illuminazione Anime (`shots/*.png`).
2. **Play-In-Editor (PIE)**:
   - Verificato il fix di scala uniforme DragonUI in viewport stretto (`pie.png` -> `m51-pie.png`) e parità di mappatura input dialogo (`viewport_overlay.rs` allineato a `engine_runtime/src/main.rs`).
3. **Playtest automatizzato end-to-end (`m50_unified_session` + `m50_certification_suite`)**:
   - Confermati 29/29 scenari di gameplay completo (avvio, dialogo NPC, accettazione missione, interazione porta con chiave, pickup, equipaggiamento, negozio, combattimento, aggancio/cambio bersaglio, completamento missione con ricompensa idempotente, salvataggio atomico, ricaricamento e persistenza stato mondo).

## Verifiche manuali consigliate all'utente
- Sessione interattiva completa con audio in cuffia/casse per valutare il bilanciamento dei volumi SFX/musica (`action_sounds.json`) e il feel manuale del combattimento multiplo con mouse/tastiera o gamepad.
