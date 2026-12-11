# DragonLighting — Architettura verificata

## Renderer live

| Percorso | Input materiali e luce | Composizione e output |
|---|---|---|
| Raster | Forward PBR, normal map via base derivata dalle UV, atlante ombre e irradiance a cubo. HDRI convoluta quando caricata. | Il pass materiale applica esposizione, tone mapping e transfer; il resolve Raster tratta il colore già mappato. TAA e viste motion sono reali; non è un compositore HDR lineare generale. |
| RTX di produzione | Ray query su BLAS/TLAS, materiale canonico, ombre/trasmittanza, raggi diffusi e riflessi secondari secondo budget. | HDR, filtro temporale statico, resolve HDR/SDR e copia BGRA al viewport. La history deformata è disabilitata. Il compositor dimostrativo che leggeva sei copie del colore Raster non partecipa. |
| Path tracer CPU | BVH e scena canonica nell'integratore esistente. | Accumulo per SPP e tono di riferimento. I materiali e i raggi implementati non sono equivalenti a quelli di tutti gli altri backend. |

## SSR: guida e confidenza, senza compositing beauty

La modalità SSR usa il normale pass materiale per produrre la guida nel suo attachment di colore e riusa il depth della stessa vista. Non produce simultaneamente la beauty nella stessa modalità. Ray march a passi fissi, rifiuto delle coordinate fuori viewport, raffinamento binario, controllo spessore e fade ai bordi. Il target contiene hit UV, fade roughness e confidenza. I parametri del compute vengono aggiornati con un comando GPU sincronizzato rispetto alle letture dei frame precedenti.

La guida valida risolve l'errore precedente in cui beauty/alpha erano letti come normale/roughness. Non è ancora uno SSR gerarchico Hi-Z né un contributo di radiance. Per ricollegare l'SSR al beauty serve produrre guida e colore HDR nello stesso frame, distinguere speculare ambientale e riflessione screen-space e sostituire solo il contributo speculare in lineare prima del tone mapping. Nessun alias della beauty è un fallback valido per queste risorse.
