# Piazza Noce in Metallari vs Truzzi

L'isola pedonale segue i due poligoni di lastricato del tile `-5_-2`. Quattro poligoni delimitano le aiuole. Le lastre quadrate misurano circa 68 cm per lato. L'asfalto riprende il perimetro del rilievo nel solo intorno della piazza. L'albero a chioma larga occupa il punto riportato nel tile, a 9,7 m a ovest e 7,2 m lungo l'asse Z locale rispetto all'origine della scena.

Il fronte nord appartiene all'edificio `w279177254`. Ha intonaco giallo oliva, balconi allineati e tapparelle marroni. La colonna votiva, modellata dalle foto, sorge su un basamento a gradini circondato da un anello di cubetti scuri. La sua posizione e le sue dimensioni sono stimate. Le cinque auto e Vespe decorative spostate ricadono nei poligoni d'asfalto. L'automobile rossa guidabile conserva il punto di partenza del gioco sull'isola.

Nella vista pedonale definitiva si distinguono le otto strisce dell'attraversamento a sud. La loro altezza segue la superficie più alta tra terreno e carreggiata. Al centro di ognuna è stata misurata una distanza verticale di almeno 2,26 cm dalla superficie sottostante. Sullo stesso binario delle quattro viste definitive, il tasto W ha spostato Remy di 0,70 m sul piano orizzontale. [Quote misurate delle otto strisce](noce-quote-attraversamento.json)

Le quattro inquadrature confrontano l'installazione precedente del gioco (`6a73aec`) con quella della nuova piazza (`4da0272`). Tre camere sono a quota pedonale, la quarta mostra la pianta. Le immagini editor includono i simboli delle luci. Nella vista rialzata l'area chiara appare ampia e la chioma rimane stilizzata. Le ombre degli edifici hanno bordi netti. Le foto di riferimento e la scena usano punti di vista e illuminazioni differenti. [Confronto prima e dopo](piazza-noce-prima-dopo.jpg) · [Quattro viste della piazza](piazza-noce-nel-gioco.jpg) · [Vista pedonale](noce-attraversamento-gioco.png) · [Riferimenti fotografici](piazza-noce-riferimento.md)

Le rilevazioni PIE impiegano lo stesso percorso di avvio e la stessa camera su Intel Iris Xe, finestra da 1520 × 920 sul monitor di VS Code. Ogni profilo ha un solo campione di circa cinque secondi. Il profilo Integrated GPU parte all'85% di risoluzione interna, punta a 30 FPS, usa GI e ombre Low, riduce AO e bloom e disattiva i riflessi. Il progetto principale mantiene il profilo originale.

| Profilo sulla prima ricostruzione dell'isola | Fotogrammi | Frame medio | FPS equivalenti | GPU media | P99 |
|---|---:|---:|---:|---:|---:|
| Native | 110 | 43,39 ms | 23,05 | 43,22 ms | 48,79 ms |
| Integrated GPU | 126 | 37,99 ms | 26,32 | 30,00 ms | 134,75 ms |

Integrated GPU ha un tempo medio inferiore e un P99 più alto in questa coppia. Remy si è spostato di 3,44 m sul piano orizzontale in Native. Nel primo test Integrated il campione iniziale e quello finale avevano le stesse coordinate orizzontali. Ripetendo il test con il tasto W mantenuto fino al primo spostamento misurabile, Remy ha percorso 0,67 m. [Misure, coordinate e hash dei PNG](piazza-noce-validazione.json) · [Confronto dei profili](piazza-noce-profili.jpg)

Tutti gli 87 materiali del pack compaiono su attori attivi, su mesh urbane con triangoli oppure in celle effettivamente usate dei quattro atlanti. Le 261 mappe installate corrispondono byte per byte ai PNG del pack. [Assegnazioni per materiale](material-bindings.json) · [Copertura delle superfici](surface-coverage.json)
