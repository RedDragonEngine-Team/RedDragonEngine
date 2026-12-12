# Visibilità delle sonde RTX · WS07

Richiede RTX attivo, GI Ultra, illuminazione ambiente e campionamento alternato. RDE_HALF_GI=1 permette di richiederlo esplicitamente. cs_probe_update interroga il TLAS della scena su una griglia 8×4×8 con passo 2 m. Ogni sonda usa sei lobi coseno, quattro campioni per lobo. Il dispatch completo utilizza 24 gruppi da 64 invocation. Una barriera compute rende disponibili radiance e momenti prima di cs_prod_rt.

probe_fill sceglie la cella più vicina e pesa le tre direzioni della normale. La varianza della distanza e l’orientamento attenuano il contributo. Sui pixel GI non tracciati il segnale sostituisce parte del cielo. La campagna ddgi ha aggiunto esattamente 6.144 raggi rispetto a control nella prima versione. La successiva versione progressive integra due rimbalzi e riuso.

Non sono presenti ricollocamento automatico, interpolazione trilineare con otto sonde, classificazione completa, clipmap multiple o volumi autore. Il rischio principale è una discontinuità tra celle.
