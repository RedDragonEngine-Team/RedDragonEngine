# M48-D · Bilancio radiometrico

## Misura

La scena 29 è un piano finito di 28 m, con sorgente puntiforme legacy a 2 m. Non è la prova fotometrica di una candela nel vuoto. Nel ramo legacy la legge condivisa usa (1 − d/r)² / (1 + 0,16d²) e la conversione storica π × 1,35. La prova misura parità tra backend. La legge fisica con finestra e raggio finito richiede una verifica separata.

Il confronto usa il buffer RTX lineare a 256 × 144, ridotto con media 4 × 4, e il PT a 64 × 36, otto rimbalzi, semi 42 + SPP, cielo nero. Le immagini PNG sono anteprime. I dati .f32 hanno larghezza e altezza u32 little-endian e triple RGB float32. Le metriche regionali usano 3 × 3 regioni. SSIM e PSNR nel JSON del renderer sono calcolati dopo mappatura display. Il bias, il relativo medio e RMSE provengono dai float. Il riepilogo Python confronta anche la baseline con lo stesso PT aggiornato e lascia indefiniti i rapporti su nero.

Le viste RTX vengono acquisite in successione con 28 frame per vista. La somma dei canali può differire dalla vista Lit per il rumore, la storia e le iniezioni esclusive del composito. Il PT accorpa cielo visibile ed emissione e attribuisce alla diretta il primo hit emissivo dopo il campionamento BSDF. Non esiste una corrispondenza uno a uno per tutte le AOV. Le prove non certificano la separazione RGB di trasmissione, SSS o volume.

## Riscontri

* Burley normalizzato in RTX attenuava il diffuso rispetto alla chiusura Lambert reciproca del PT. Per roughness 0,82 il fattore di Burley a incidenza normale è 1 + 0,82 × (1/1,51 − 1), circa 0,723. In cf77d25 l’illuminazione diretta RTX e quella calcolata per le sonde usano le riflettanze direzionali GGX e la media emisferica. Rimangono differenze per i metalli misti, il clearcoat e il ramo ReSTIR.
* Con direzioni uniformi sulla sfera, la media pesata dei campioni validi su un asse è Σ(L cos θ)/Σ(cos θ). L’irradianza di un emisfero uniforme è πL. Il fattore π/2 produceva metà di quel valore sia in CPU sia in Vulkan. Gli assi vengono poi interpolati con i quadrati delle componenti della normale unitaria, la cui somma è uno. Nessun recupero del fattore mancante avveniva in decodifica. Il test lower_hemisphere_constant_radiance_integrates_to_pi_l verifica il lobo −Y con tre valori di radianza diversi e tolleranza assoluta 1e-5.
* Il raggio diffuso campionato con densità cos θ/π risolve già la visibilità. Moltiplicare nuovamente per AO dipendente dalla distanza oscurava anche una parete vicina illuminata. a7a935e mantiene l’occlusione del materiale e separa il fattore del cielo dal risultato tracciato. La ricostruzione checkerboard e le sonde conservano percorsi propri.
* Il cambio di normalizzazione ha rivelato memoria della sorgente spenta nel feedback. Il primo test a quattro frame ha misurato 4,6211 rispetto a 16,0633, oltre la soglia dell’8%. La correzione invalida la confidenza nella regione della sorgente rimossa prima di riutilizzare i rimbalzi. Il confronto delle liste di luci usa indici hash mantenendo l’ordine originale delle regioni.

## Limiti del riferimento

Il PT campiona le sei facce dei box in proporzione all’area e le sfere con densità uniforme 1/(4πr²). Per il passaggio ad angolo solido usa distanza² / |n geometrica · direzione|. Le superfici emissive sono trattate come bifacciali. Una sorgente interposta può occludere quella scelta. Le catture di confronto escludono il clamp a 64 e la NEE non taglia ogni componente a 16. Queste modifiche rendono importante verificare le code di rumore. Rimangono il campionamento speculare approssimato, la tolleranza agli estremi dei raggi ombra, la soglia emissiva e il supporto incompleto di texture e maschere. I test White Furnace esistenti non provano una nuova tolleranza inferiore. Nessuna validazione indipendente con un secondo renderer.
