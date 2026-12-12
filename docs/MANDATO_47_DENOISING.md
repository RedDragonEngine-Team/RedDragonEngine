# SVGF · WS26

cs_temporal_svgf conserva l’identità della superficie, verifica normale e distanza dal precedente punto di vista e filtra i vicini con pesi geometrici. La modifica riproietta fino a quattro texel per i pixel mobili. I campioni incompatibili sono esclusi prima della normalizzazione. Con supporto inferiore a 0,25 la storia viene scartata. Il clipping lungo la direzione cromatica limita i cambi di tinta.

La prima variante estesa a tutti i pixel ha aumentato il MAD statico. Il ramo finale conserva il filtro precedente a moto sotto soglia. La temporalità di geometrie deformate e la separazione dei segnali diffuse, specular e shadow restano da certificare.
