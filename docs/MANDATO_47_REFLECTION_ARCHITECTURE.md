# Riflessi · WS18–21

reflections.rs filtra i campioni SSR in funzione di profondità, roughness e impronta del cono. Il resolve usa la differenza tra riflesso e fallback ambiente con confidenza limitata a [0,1]. Il contributo già presente viene quindi sostituito progressivamente. Nell’RTX Ultra una direzione riflessa larga può leggere le sonde locali quando manca un raggio speculare. Gli impatti tracciati restano prioritari.

Le campagne hybrid e hybrid_control confrontano la modalità Ultra con High. La differenza include la GI diffusa. Non isola il solo riflesso. Restano da verificare riflessi planari, recupero fuori schermo sulle superfici a specchio e continuità in movimento.
