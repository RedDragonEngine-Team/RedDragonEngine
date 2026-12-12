# Pagine direzionali · WS13

Il flag RDE_VSM o il controllo Sun VSM abilita pagine nel primo quadrante dell’atlante 2.048². Il percorso raster ordinario resta il default. La tabella CPU VirtualShadowMapPageTable assegna fino a 64 slot da 128² con bordo di un texel. Le matrici ritagliano il volume solare e le draw usano viewport e scissor di pagina. Gli slot più uno passano nella UBO SceneUniforms. Zero indica pagina vuota. sun_address traduce anche i tap di ricerca dei blocker PCSS.

vsm e fixed confrontano 24 frame per scena. Nella 13 sono state aggiornate 4 pagine su 36 nell’ultimo frame e nella 17 nessuna su 36. La differenza media RGB è rispettivamente 0,205 e 0,192 livelli. Richieste e invalidazione restano CPU, con scansione dei caster per pagina. L’allocatore non ha esercitato pressione da eviction, clipmap o feedback GPU. Le luci locali mantengono l’atlante tradizionale.
