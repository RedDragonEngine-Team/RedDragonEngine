# AO e contatto · WS17

Il precedente resolve moltiplicava l’intera componente non ambientale per GTAO e ombra di contatto. Ora il fragment shader scrive quote di luminanza diretta e indiretta negli alpha di specular e diffuse. Il resolve applica la perdita di contatto alla prima e GTAO colorata alla seconda. Gli emettitori sopra soglia sono esclusi da queste due perdite.

Le quote UNORM sono approssimazioni scalari. Luce diretta e indiretta di colori diversi possono richiedere una separazione RGB. La campagna ao verifica esecuzione e validazione delle scene 13, 17, 19 e 21. La misura di errore rispetto al path tracer resta aperta.
