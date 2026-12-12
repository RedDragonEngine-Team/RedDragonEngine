# M48 · Dragon Graphics Studio

Il commit c114475 riguarda solo engine_editor. L’eseguibile di misura non importa il pannello. La build debug engine-editor è stata compilata nella cache D:/rde-m42-target/debug. Il binario della campagna GPU è quello release di engine_cli.

## Percorso di applicazione

La finestra aperta in app/windows.rs legge il renderer con pull_from_renderer, disegna il menu Trasporto luce e applica sync_with_renderer. Il nuovo modulo studio_transport.rs trasferisce i valori in RenderSettings e invoca set_restir_di_config sul motore RTX disponibile. Al cambio di parametro chiede reset_rtx_temporal_history. Il backend deve essere già inizializzato per ricevere la configurazione ReSTIR. L’attivazione del profilo non forza la scelta di un backend RTX.

| Controllo | Consumatore | Vincolo |
|---|---|---|
| Clipmap, volumi, ricollocazione, classificazione, bias e isteresi | DragonGiSettings e header GPU | Fino a cinque volumi aggiunti dal pannello. Centro iniziale sulla camera. |
| Cache, scheduler, sonde e raggi | DragonGI | Ogni sonda usa 32 raggi. Il budget adattivo può programmare meno sonde. |
| ReSTIR DI e proxy | PersistentRtxEngine | Off conserva solo il gruppo esatto. Reference ha un limite sulle luci. |
| Denoising temporale e ombre di contatto | render_frame e rtx_production | La geometria skinned può inibire la storia. |
| ISO, diaframma, otturatore e compensazione | effective_exposure | Il renderer limita l’esposizione fisica. Il controllo manuale torna attivo disabilitando la camera fisica. |
| SSR, atlante paginato e viste dei canali | Controlli già presenti nello Studio | Disponibilità del segnale da verificare per backend. |

I preset Low, Medium, High, Ultra e Reference impostano rispettivamente tetti di 32, 64, 96, 192 e 512 sonde per frame. Sono profili di trasporto, non preset completi di tutto l’editor. I pulsanti Salva profilo e Carica profilo usano %LOCALAPPDATA%/RedDragonEngine/studio-transport-v1.json. Il salvataggio è esplicito, con un solo slot. Non viene alterato alcun asset sorgente. Il test studio_transport_roundtrip_and_renderer_settings verifica serializzazione, budget, volume, esposizione, denoising e rifiuto di un tempo otturatore nullo. Non copre un ciclo interattivo di apertura, rendering e riavvio. XeSS RTX e NRD restano scollegati.

