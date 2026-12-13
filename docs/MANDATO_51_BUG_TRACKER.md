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

## P2 · Contatto col suolo e scena

In baseline-full.png il pavimento copre le caviglie del protagonista. In journal.png, acquisito più tardi senza diario visibile, i piedi sono visibili. In pie.png il difetto riguarda anche un NPC. Verificare assestamento fisico, animazione e quota di spawn prima di applicare offset. Restano visibili cubi e una chitarra separata. Cause aperte.
