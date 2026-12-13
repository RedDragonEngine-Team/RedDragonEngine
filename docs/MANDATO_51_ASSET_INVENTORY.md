# M51 · Inventario strutturale

La lettura ricorsiva di D:\materiale-per-engine ha censito 15.211 file per 42.694.865.332 byte. I risultati restano in D:\rde-m51-evidence e gli originali restano nell’archivio.

| Evidenza | Contenuto |
| --- | --- |
| inventory.csv | Percorso relativo, formato, byte, dimensioni delle immagini supportate, durata, frequenza e canali audio quando leggibili |
| models-complete.csv | 9.423 FBX e 19 GLB. Conteggio di geometrie, materiali, texture e animazioni. Per GLB anche skin e triangoli delle primitive |
| models.csv | Prima scansione, sostituita da models-complete.csv dopo il supporto FBX ASCII |

I 3.131 percorsi WAV includono 338 file ausiliari macOS con prefisso ._. Escluderli dalla selezione sonora. Dei modelli, 8.669 contengono almeno uno stack di animazione FBX o un’animazione GLB. Il conteggio di deformatori FBX non indica il numero di ossa. Restano da verificare retargeting, licenze, contenuto dei 72 ZIP e qualità artistica. Nessun file dell’archivio è stato incorporato sulla sola base del nome.

## Riproduzione

Usare Python 3 con Pillow e soundfile, indicando file di destinazione nuovi.

    python tools/m51/inventory.py D:\materiale-per-engine D:\rde-m51-evidence\inventory-new.csv
    python tools/m51/model_inventory.py D:\materiale-per-engine D:\rde-m51-evidence\inventory-new.csv D:\rde-m51-evidence\models-new.csv
