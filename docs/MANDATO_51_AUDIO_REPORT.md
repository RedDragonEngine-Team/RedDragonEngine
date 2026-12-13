# M51 · DragonAudio

Il runtime M50 eseguiva preset_ui_click sia per la UI sia per i passi, con pitch 0,42 o 0,52. La verifica del codice in crates/engine_runtime/src/combat.rs spiega il suono elettronico. Nella stessa build i due campioni di pietra erano già presenti su disco.

## Misure

Il file audio.csv nelle evidenze riporta durata, frequenza, canali, picco, RMS e numero di campioni a fondo scala per i WAV del progetto. Entrambi i passi sono mono a 44,1 kHz e durano 80 ms. Hanno RMS 0,139 e nessun campione a fondo scala. Onda Growl e Urlo dei Dannati hanno RMS 0,398 e 0,373. Il guadagno proposto è inferiore a quello dei colpi leggeri, RMS 0,131. Queste misure non sostituiscono un ascolto.

## Mappatura standalone

Content/Data/action_sounds.json contiene nove associazioni a percorsi relativi alla cartella Audio. I passi alternano due campioni, con accelerazione del 7% durante la corsa. La condizione di emissione misura anche la distanza orizzontale percorsa dopo la collisione. Il fallback sintetico usa il preset dei passi su cemento. Il salto e l’atterraggio seguono la transizione di stato del controller. I cinque eventi di combattimento usano gli identificatori audio delle azioni accettate dalla sessione.

Restano da verificare sincronizzazione con il piede, occlusione, superfici diverse, mix in cuffia e casse, audio dei menu, musica, voci simultanee e parità PIE. Un attacco attivato può mancare il bersaglio. Gli eventi di avvio e di impatto richiedono controlli distinti.
