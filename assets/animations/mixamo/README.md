# Animazioni condivise

La libreria dell'engine si trova in questa cartella. Dragon Character Studio (F8) elenca i file FBX presenti. Ogni progetto può usare il percorso virtuale riportato in relative_ref dentro Content/Data/player_clips.json.

- library_catalog.json descrive i 39 file di base già presenti.
- local_clips.json contiene 62 riferimenti opzionali, la versione FBX, i ruoli usati dal gioco e le impronte SHA-256. Un elenco di ruoli vuoto indica una risorsa senza assegnazione nel manifesto del protagonista.
- I due file M55 con contenuto unico e hash diverso dall'originale atteso restano esclusi.

## Importazione locale

Dalla radice dell'engine, con Python 3.11 o successivo, indicare una o più cartelle contenenti copie autorizzate. Per esempio, con il progetto già ripristinato

    python tools/import_shared_animations.py projects/MetallariVsTruzzi/Content/Animations

Per verificare le copie senza scrivere file

    python tools/import_shared_animations.py

Il controllo usa il contenuto anche quando il nome di origine è cambiato. I file esistenti non vengono sovrascritti. Le voci mancanti o alterate sono elencate e il comando termina con codice 1. I progetti che usano soltanto le clip di base non richiedono queste risorse opzionali.

Esempio di voce per un nuovo progetto

    {"KickSide": "EngineMixamo/Local_MixamoM56_Side Kick.fbx"}

Il progetto originale conserva i propri riferimenti per compatibilità con i pacchetti esistenti. Verificare sempre la posa e la durata sul rig di destinazione.

## Distribuzione

Le copie Local_*.fbx sono escluse da Git. Il catalogo non concede diritti di distribuzione. Verificare le condizioni di ogni sorgente prima di distribuire un pacchetto. Per Mixamo consultare la [FAQ Adobe](https://community.adobe.com/questions-696/mixamo-faq-licensing-royalties-ownership-eula-and-tos-589400?lang=en).
