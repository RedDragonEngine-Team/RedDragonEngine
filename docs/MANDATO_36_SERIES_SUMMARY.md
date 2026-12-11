# RedDragonEngine — Serie 36

La serie ha portato il kernel sperimentale 36-B al renderer live Raster e a RTX dinamico opt-in. La qualifica rimane **parziale**: per la chiusura servono ancora tangenti skinnate consumate dallo shading, motion/denoising RTX validati, strumenti di authoring facciale e una vertical slice con scala e stabilità riproducibili.

| Mandato | Risultato verificato | Confronto Raster TAA, Remy GPU a 250, 1080p |
|---|---|---:|
| [36-B](MANDATO_36B_M36_CONTINUITY_REPORT.md) | Import/retarget e verifica numerica iniziale del kernel Vulkan isolato. | Non comparabile: nessun draw live GPU. |
| [36-C](MANDATO_36C_TECHNICAL_REPORT.md) | GPU skinning live, confronto CPU/GPU e Character Studio. | 59,94 FPS; 1.678,37 MiB logici compute. |
| [36-D](MANDATO_36D_TECHNICAL_REPORT.md) | Palette compatta, history motion Raster, packing e Auto skinning. | 73,97 FPS; 1.116.126.000 byte logici. |
| [36-E](MANDATO_36E_TECHNICAL_REPORT.md) | Stream di posa comune Raster/RTX, build/refit e morph pos/normal, due slot fisici. | 73,20 FPS; 779.961.000 byte logici. A 500: 36,56 FPS. |
| [36-F](MANDATO_36F_TECHNICAL_REPORT.md) | Normali affini, track morph glTF, fallback esplicito, prova RTX offscreen e valutazioni crowd con LOD/coorti. | Repliche della base 36-E: 74,17 FPS a 250 e 36,94 a 500. Confronti 36-F e condizioni nel rapporto. |

I workload sono confrontabili per scena di laboratorio e profilo; i numeri appartengono a campagne separate. La replica alternata 36-F è il confronto meno confuso fra i binari 36-D e 36-E. Nessun risultato del laboratorio rappresenta gli FPS di una vertical slice completa.

## Issue residue

1. **Stream tangenti:** rappresentare `TANGENT.xyz / .w` e delta tangent senza gonfiare i buffer statici; applicare inverse-transpose alle normali e verificare TBN con normal map in Raster e RTX.
2. **Morph authoring:** mantenere i pesi default per nodo e collegare layer, preset facciali, timeline ed editing al controller esistente.
3. **RTX temporale:** associare i campioni a entità e primitive stabili; riproiettare dai baricentrici e dalle posizioni precedenti; verificare disocclusioni, ombre, GI e riflessi con history prima di abilitarla.
4. **RTX lifecycle:** verificare cambio topologia/LOD/profilo, bounds deformati, secondari su scene più complesse e rebuild adattivo; qualificare anche altri dispositivi.
5. **LOD/pose:** interpolare il campionamento visivo senza ritardare simulazione ed eventi; condividere solo rig, bind, mesh e stati compatibili; budget ed eviction.
6. **Pool e stabilità:** suballocazione, risorse condivise/lazy e lifetime a fence; misurare allocazione e residency distinte; soak RTX con cambi di scena, spawn/despawn e fault injection.
7. **Sandbox/editor:** qualifica interattiva in editor e standalone con asset, effetti, numero NPC, salvataggio/reopen e telemetria. Conservare i test di laboratorio come misura separata.
