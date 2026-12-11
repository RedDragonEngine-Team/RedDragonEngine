# DragonGeometry — Formato cooked

Le mesh tradizionali continuano a usare `.emesh` v1. Le primitive opt-in usano `.emesh` v2, con la stessa intestazione e tabella chunk. Il reader corrente comprende entrambe le versioni. Un reader v1 rifiuta esplicitamente un file v2.

- Il metadata contiene `dragon_geometry.leaf_triangles`. Le foglie ammesse dividono esattamente la capacità di una pagina intera. Il runtime ricostruisce i bounds; al momento la gerarchia non è serializzata come una tabella a parte.
- Il chunk legacy `Indices` è sostituito da chunk `DragonIndexPage` (tipo 10), in ordine, da massimo **4.096 triangoli**. Ogni payload non compresso contiene 32 byte BLAKE3 degli indici e le triple `u32`. LZ4 è applicato soltanto se riduce la dimensione. Vertici e attributi restano nei chunk normali.
- Il reader completo verifica il checksum globale e quello delle pagine, la lunghezza, la versione e i riferimenti a vertici esistenti. `read_dragon_index_page` scorre il solo indice dei chunk e legge il payload richiesto con `Read + Seek`; quel percorso verifica range, dimensione e checksum della pagina, senza autenticare l'intero file.
- Il package manifest associa il nome della risorsa al digest del file completo. Il DDC `.epak` e i fingerprint dei produttori legacy non cambiano. Non va condivisa una chiave di cooking fra impostazioni diverse; il packaging corrente usa gli hash dei contenuti emessi.

Le pagine oggi condividono un VB residente. Non contengono affinità di vertici, una tabella di dipendenze multi-pagina, proxy base o upload su richiesta. La presenza di pagine su disco non riduce automaticamente la VRAM.
