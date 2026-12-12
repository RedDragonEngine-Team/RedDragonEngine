# Illuminazione, visibilità e riflessi

## Rimbalzo diffuso

Nel resolve fullscreen, local_bounce ricostruisce punti in spazio mondo dalla profondità, legge le normali MRT e raccoglie 8 o 16 campioni distribuiti a spirale. Scarta cielo, bordi esterni, distanze superiori a due unità e orientamenti incompatibili. Un controllo al punto medio respinge alcuni contributi occlusi. Il contributo sottrae la speculare ambientale dalla sorgente e usa la riflettanza diffusa del ricevente. Il bit 128 e la qualità abilitano la lettura. Il calcolo è eseguito dopo la storia.

Si tratta di un'approssimazione locale. Il controllo al centro perde occlusori sottili. L'energia dipende dalla copertura in pixel e può sovrapporsi all'illuminazione indiretta di base. Mancano integrazione emisferica calibrata, cache persistente fuori schermo, classificazione per distanza e accumulo dedicato.

## Speculare e ombre

La traccia SSR usa normale e rugosità della superficie, profondità e ricerca con raffinamento. Il resolve calcola base + confidenza × (risposta speculare × radianza colpita − IBL speculare). Con confidenza nulla resta la base. Il test visivo deve includere le disocclusioni. La sostituzione di IBL del fotogramma corrente può discordare con la storia già filtrata. La traccia ha passi finiti, senza garanzia di spessore o visibilità fuori schermo.

La ricerca di otto campioni bloccanti modifica la penombra solare nel percorso ombre. Il soggiorno matched riporta shadow_pass=false. Quella misura non dimostra l'efficacia o il costo del filtro. Il lookdev usa anche sorgenti rettangolari WindowFill e KeyLight dove presenti. Mancano confronti fotometrici con area reale e una prova separata dei blocker.

## Costi e limiti di attribuzione

| 1080p | GPU p50 ms | wall frame/s |
|---|---:|---:|
| matched | 7,34 | 79,05 |
| noSSR | 7,27 | 78,81 |
| noGI | 7,23 | 82,59 |

noGI disattiva solo il nuovo rimbalzo. Le differenze di 0,07 e 0,11 ms fra mediane sono sensibili al rumore. Il gruppo Hi-Z, SSR e resolve pesa in media 1,454 ms in matched. Separare le query e alternare più repliche prima di attribuire costi individuali. Il test rt rileva 5.754.011 raggi nella firma. Il tempo dei submit dedicati resta da strumentare.
