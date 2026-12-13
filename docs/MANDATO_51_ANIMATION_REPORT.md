# M51 · Animazione del protagonista

## Prima

La build con GIS e i dati M50 carica sette parti, 68 ossa e cinque clip. Il runtime leggeva il GLB e tre file aggiuntivi prefissati. Il pacchettizzatore escludeva tutti gli FBX. Nel video m51-actions.mp4 lo slot 1 mostra il banner Fendente Power-Chord senza eseguire il fendente.

## Modifica e verifica

Il progetto sceglie Jumping.fbx e Standing_Melee_Attack_Horizontal.fbx tramite Content/Data/player_clips.json. I percorsi sono relativi a Content/Animations. Il pacchettizzatore mantiene il filtro per le sorgenti non richieste. Il runtime richiama l’importatore FBX già presente con lo scheletro del giocatore come destinazione. Le clip di attacco seguono la frazione di tempo trascorsa nella finestra di attacco.

In clips51.err il runtime registra 52 tracce per Jump e 52 per anim.combat.guitar_sweep. Le durate sorgente sono 2,37 e 2,40 secondi. Il video clips51.mp4 e il campionamento poses.jpg mostrano l’inclinazione del busto e il movimento delle braccia. Lo slot 4 condivide il tag dello slot 1 nel catalogo originale. Richiede una clip dedicata. Il salto va verificato nuovamente dopo la gestione dei tocchi brevi.

## Limiti

La copia di prova è stata aggiornata con le due clip già tracciate nel repository del gioco. Il percorso di esportazione integrale dall’editor richiede una prova separata. Il fendente non risolve l’aggancio alla chitarra, la presa a due mani o il contatto con il terreno. Le altre clip non sono state assegnate automaticamente a partire dal nome.
