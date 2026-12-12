# M48-E · Segnali e stabilità temporale

Il percorso Vulkan PersistentRtxEngine conserva la storia SVGF per entità, normale e distanza dal punto di vista precedente. In movimento usa quattro campioni bilineari validati individualmente. Il filtro spaziale calcola momenti locali e amplia il supporto quando la storia è corta o la varianza è elevata. Il limite di storia è 48 frame. I test GPU di profondità, movimento e superficie sono in pi_gpu.log.

Il commit 82969be azzera il supporto delle normali opposte prima della potenza pari del filtro, anche nel secondo anello. Un cambio di FOV superiore a 5° fra due frame consecutivi invalida la storia temporale e il riuso ReSTIR. È una soglia di progetto, da calibrare. La sequenza standard include un ritorno brusco dal FOV ridotto e una variazione graduale. Per le mesh skinned il renderer continua a sospendere il riuso. Non è stato implementato il campo di moto dei vertici deformati.

La cattura in tools/m48/signals.py confronta due buffer dello stesso frame. L’immagine prima del filtro può essere rumorosa e la storia contiene altri campioni. Un delta su un solo frame richiede conferma su medie temporali. Il MAD della sequenza display è sensibile al movimento e all’esposizione, quindi non isola il ghosting. Il controllo senza sonde disattiva anche la cache. Il selettore Ultra riguarda la qualità GI e non dimostra l’attivazione di una pipeline RTX Ultra distinta.

## NVIDIA NRD

Il [contratto ufficiale di NRD](https://github.com/NVIDIA-RTX/NRD) richiede vettori di moto coerenti con la riproiezione dal frame corrente al precedente, privi di jitter dopo la conversione, normali in spazio mondo, roughness lineare e Z lineare in spazio vista. Per il percorso diffuso e speculare vanno forniti anche i segnali nel formato previsto dal denoiser scelto. La ricerca locale con rg nei percorsi accessibili su D e nel profilo Marco non ha trovato NRD.h, NRD.lib o NRD.dll. Non è una prova di indisponibilità del sorgente pubblico. Rimangono da predisporre build Vulkan, binding e validazione degli ingressi, compreso il moto skinned. Nessun dispatch NRD dichiarato.

## Intel XeSS

Il percorso raster in xess_probe.rs espone xessVKExecute. La presenza della DLL e un test di velocità del percorso raster non provano il collegamento al buffer HDR di PersistentRtxEngine. Restano da verificare extent dei raggi, jitter, profondità e motion vector, transizioni di risorsa e ricostruzione finale. Nessun guadagno RTX attribuito a XeSS.


---

# M48 Â· Laboratorio ottico in movimento

600 frame RGBA a 320 Ã— 180. La metrica misura il valore assoluto medio della differenza RGB tra frame consecutivi, in livelli su 255. Per ciascun tratto si esclude il salto iniziale.

| Primo frame | Condizione | P50 | P95 | Massimo |
|---|---|---|---|---|
| 0 | Statica | 0.031 | 0.033 | 0.035 |
| 60 | Traslazione | 0.110 | 0.115 | 0.122 |
| 240 | Oscillazione e comando solare | 0.921 | 1.247 | 1.302 |
| 360 | Cambio FOV | 0.557 | 0.590 | 0.793 |
| 480 | Esposizione dimezzata | 0.051 | 0.204 | 0.590 |
| 540 | Ripristino | 0.031 | 0.034 | 0.039 |

Lâ€™intervallo statico finale torna vicino a quello iniziale. Il MAD non distingue una scia dal movimento reale e non misura il salto al cambio di camera. Restano da validare porte e personaggi animati. Dati in pi_signal_motion/frame_sequences.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.

