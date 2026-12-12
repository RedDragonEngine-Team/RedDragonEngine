# Griglia di luci · WS05 e WS50

area_lights.rs ordina per importanza dopo il culling CPU. Il limite CPU è 8.192. Le prime 32 luci passano per UBO. Il compute usa tile 16×16, estremi di profondità e una maschera condivisa da 256 parole. Il rango dei bit determina le prime 128 luci aggiuntive per tile. Un contatore GPU da 4 byte per tile sostituisce la vecchia lista da 512 byte in memoria globale. La lettura sincrona avviene solo su richiesta dopo il benchmark.

| Richieste | Attive | Tile oltre budget | Picco candidati |
|---:|---:|---:|---:|
|128|128|0|55|
|256|252|0|123|
|512|503|355|245|
|1024|994|700|481|
|2048|2000|1497|989|
|4096|3980|3931|2011|
|8192|7987|5349|4006|

Campagne clusterN, 30 frame in debug con validazione. Nella strada city8192, 7.900 luci attive hanno prodotto 849.502 riferimenti candidati e 586.747 selezionati. Un riferimento può essere scartato dal test finale di distanza o normale. Mancano contatori univoci per contributi non nulli, budget adattivo e gerarchia urbana. I primi tentativi lightsN avevano un errore ArrayStride. Le ripetizioni clusterN dopo la correzione hanno contatori [0,0,0].
