# GI dinamica · WS06 e WS09

Il raster aggiorna nove sonde a sei assi in gi.rs e campiona il cubo intorno al target della camera. High raffina le intersezioni per mesh rigide indicizzate fino a 256 triangoli, Ultra fino a 4.096. Le altre mantengono le approssimazioni AABB. La trasformazione inversa conserva la distanza parametrica dei raggi. I test coprono un raggio che attraversa la parte vuota del bounding box.

Le sorgenti di rimbalzo nel frame Vulkan e il contributo local_bounce del resolve sono percorsi distinti. La copertura delle mesh animate e la separazione quantitativa dell’energia fra questi contributi richiedono altre prove. Per il percorso hardware vedere DDGI e RADIANCE_CACHE.
