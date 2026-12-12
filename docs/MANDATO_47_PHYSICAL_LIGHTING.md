# Fotometria · WS04

physical_lighting.rs contiene conversioni Kelvin e attenuazione. I test unitari includono flusso spot e conservazione della luminanza. Il ramo RTX eval_direct campiona forme rettangolari, disco, sfera e tubo. La scena 19 alterna point, spot, rect e disk. Il ramo overflow di clustered_lighting_pass.rs approssima la forma con la direzione e la portata.

Il numero di Abbe è un parametro del materiale. Non cambia la fotometria della sorgente. Restano da certificare IES, barn doors, collegamenti luce-oggetto e corrispondenza delle penombre per tipo di sorgente.
