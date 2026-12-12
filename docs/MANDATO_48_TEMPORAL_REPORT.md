# M48-E · Segnali e stabilità temporale

Il percorso Vulkan PersistentRtxEngine conserva la storia SVGF per entità, normale e distanza dal punto di vista precedente. In movimento usa quattro campioni bilineari validati individualmente. Il filtro spaziale calcola momenti locali e amplia il supporto quando la storia è corta o la varianza è elevata. Il limite di storia è 48 frame. I test GPU di profondità, movimento e superficie sono in pi_gpu.log.

Il commit 82969be azzera il supporto delle normali opposte prima della potenza pari del filtro, anche nel secondo anello. Un cambio di FOV superiore a 5° fra due frame consecutivi invalida la storia temporale e il riuso ReSTIR. È una soglia di progetto, da calibrare. La sequenza standard include un ritorno brusco dal FOV ridotto e una variazione graduale. Per le mesh skinned il renderer continua a sospendere il riuso. Non è stato implementato il campo di moto dei vertici deformati.

La cattura in tools/m48/signals.py confronta due buffer dello stesso frame. L’immagine prima del filtro può essere rumorosa e la storia contiene altri campioni. Un delta su un solo frame richiede conferma su medie temporali. Il MAD della sequenza display è sensibile al movimento e all’esposizione, quindi non isola il ghosting. Il controllo senza sonde disattiva anche la cache. Il selettore Ultra riguarda la qualità GI e non dimostra l’attivazione di una pipeline RTX Ultra distinta.

## NVIDIA NRD

Il [contratto ufficiale di NRD](https://github.com/NVIDIA-RTX/NRD) richiede vettori di moto coerenti con la riproiezione dal frame corrente al precedente, privi di jitter dopo la conversione, normali in spazio mondo, roughness lineare e Z lineare in spazio vista. Per il percorso diffuso e speculare vanno forniti anche i segnali nel formato previsto dal denoiser scelto. La ricerca locale con rg nei percorsi accessibili su D e nel profilo Marco non ha trovato NRD.h, NRD.lib o NRD.dll. Non è una prova di indisponibilità del sorgente pubblico. Rimangono da predisporre build Vulkan, binding e validazione degli ingressi, compreso il moto skinned. Nessun dispatch NRD dichiarato.

## Intel XeSS

Il percorso raster in xess_probe.rs espone xessVKExecute. La presenza della DLL e un test di velocità del percorso raster non provano il collegamento al buffer HDR di PersistentRtxEngine. Restano da verificare extent dei raggi, jitter, profondità e motion vector, transizioni di risorsa e ricostruzione finale. Nessun guadagno RTX attribuito a XeSS.
