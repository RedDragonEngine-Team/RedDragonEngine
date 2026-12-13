# M51 · Registro difetti

## P1 · Slot numerici sfalsati

Riproduzione su M50 con il catalogo di Salvo. Confrontare i sei elementi di Content/Data/abilities.json con i quattro slot e premere 1 e 4. Il primo puntava a Heavy Punch e il quarto a Scream. Iron Vein rimaneva fuori. La sessione saltava soltanto la prima voce.

La proprietà dedicated_heavy_attack del protagonista riserva due attacchi di base. In crates/engine_gameplay/src/m50_unified_session.rs la selezione ora usa lo stesso indice iniziale per i comandi UI, i tasti, le icone, i cooldown e il banner. Attesi Guitar Strike su 1 e Iron Vein su 4. Compatibilità della configurazione verificata nel test della sessione. Resta da verificare ogni colpo su un bersaglio.

## P1 · Input durante finestre modali

Aprire l’inventario e attaccare nello stesso frame. Lo snapshot di DragonInput precedeva l’apertura del menu e il lock non controllava il blocco. La sessione ricontrolla UI e dialoghi al momento di agire. Il runtime ora pulisce i tasti alla perdita di focus e conserva le pressioni brevi tra due redraw. Da provare anche durante cambio di finestra e dialogo.

## P1 · Ritratto e icone allungati

Aprire il progetto in PIE in un viewport quasi quadrato. In pie.png il ritratto è stretto e gli slot sono rettangolari. DragonUiEguiBackend usava due fattori di scala. Il canvas logico ora si estende sull’asse libero e usa la stessa scala per pittura e puntatore. Il test fitted_canvas copre otto formati. Da controllare manualmente i margini delle schermate modali.

## P2 · Targhette sovrapposte

Osservare la fila di nemici nella piazza in baseline-full.png. La proiezione non riservava spazio tra le etichette. Il backend riserva prima la posizione del bersaglio agganciato, poi cerca fino a quattro righe per le altre. Le etichette senza spazio vengono nascoste. Test overlapping_nameplates superato. Restano da controllare le intersezioni con la minimappa.

## P2 · Contatto col suolo e scena (RISOLTO in `d1bea84` / `6023342`)

In `baseline-full.png` e `m51-hud.png` il pavimento dell'isola pedonale di Piazza Noce (`urban_finish_piazza_island`, quota `Y = 0.185 m` in `noce_square.rs`) copriva le caviglie del protagonista e degli NPC spawnati a `Y = 0.0`. Aggiunto `snap_position_to_ground` via raycast statico in `crates/engine_runtime/src/main.rs` e snap NPC/interattivi in `crates/engine_gameplay/src/m50_unified_session.rs` (con gestione separata cubo centrato vs mesh 3D con origine a terra). Sostituito inoltre il cubo segnaposto di `Scooter_Elaborato_ViaLanciaDiBrolo` con `mesh_city_scooter` + `mat_scooter_cyan`. Verificato visivamente in `shots/01_salvo_front.png`, `shots/02_salvo_rear.png` e `shots/10_piazza_day.png`. Restano aperti: transizione pickup->socket di `Protagonist_ElectricGuitar` e sostituzione dei cubi secondari (mixer/manifesto).

## P2 · Asfalto diurno a specchio azzurro (RISOLTO in `6023342`)

In `m51-hud.png` le strade attorno a Piazza Noce riflettevano il cielo come uno specchio azzurro a causa di `roughness = 0.48`, `wetness = 0.28`, `specular_factor = 1.0` in `palermo_anime_asphalt.mat.json`, `palermo_anime_road_basalt.mat.json` e `palermo_anime_road_patched.mat.json`. Ricalibrati a `roughness = 0.88`, `wetness = 0.02`, `specular_factor = 0.45`. Verificato in `shots/01_salvo_front.png` e `shots/10_piazza_day.png`: asfalto opaco anime con strisce pedonali leggibili.

## P2 · Navigazione scelte dialogo da tastiera (RISOLTO in `199cf5f`)

Aggiunte le azioni `ChoiceUp`, `ChoiceDown`, `ChoiceConfirm` e `Choice1..4` in `viewport_overlay.rs` (PIE), `engine_runtime/src/main.rs` (Standalone) e `m50_unified_session.rs`, con blocco di riattivazione interazioni/attacchi nel frame di chiusura del dialogo. Verificato in `dario-choices.png` e `dario-answer.png`.
