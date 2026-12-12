# Lavoro residuo

1. Ripetere le campagne di stabilità dopo le ultime modifiche a VSM, cluster, ottica e SVGF. Separare i test di carico da quelli di prestazioni. Le campagne debug concorrenti al soak servono a verificare funzionalità.
2. Misurare errore e costo di visibilità a più volumi, sonde ricollocate e pagine solari sotto pressione. I 128 slot aggiuntivi per tile perdono contributi in scene dense. La scansione dei caster VSM può diventare costosa su scene grandi.
3. Collegare reservoir temporali, feedback pagine GPU e scheduling del grafo. Verificare che il workaround SPIR-V resti limitato alle sole array Workgroup del compute tiled dopo eventuali cambiamenti di Naga.
4. Verificare i percorsi esterni singolarmente. Non attribuire a NRD, DLSS o FSR i risultati del denoiser nativo. Completare confronti con il path tracer, prove del materiale in editor e tabelle di esposizione HDR.
5. Le serie storiche M46 usano un eseguibile preesistente. Le differenze di clock, compilazione, ordine dei carichi e validazione impediscono di attribuire ogni variazione temporale a una singola modifica. Per dettaglio WS00–54 vedere FINAL_TECHNOLOGY_MATRIX.
