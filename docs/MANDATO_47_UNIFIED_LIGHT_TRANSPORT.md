# Trasporto in HDR lineare · WS03

Nel ramo raster shaders.rs produce colore, ambiente e risposta speculare. Il resolve in vulkan/raster_resolve.wgsl sostituisce la quota ambiente in proporzione alla confidenza SSR, integra il contributo clustered e passa il risultato alla ricostruzione temporale. Le frazioni di luminanza nei due canali alpha UNORM separano il peso approssimato di luce diretta e ambiente senza aumentare le dimensioni del G-buffer.

Per RTX, rtx_production.rs usa materiali, istanze e luci tramite SSBO. L’illuminazione indiretta delle sonde prende il posto del riempimento del cielo sui pixel alternati. Il secondo rimbalzo della sonda esclude il riempimento analitico del cielo. Restano da confrontare BRDF, Fresnel e unità con il path tracer, specialmente per metalli stratificati e vetri.
