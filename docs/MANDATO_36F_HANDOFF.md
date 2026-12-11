# Mandato 36-F — Handoff

Branch locale `mandato-36f`, base verificata `d553eb8` di `mandato-36e`. Nessun push. Asset originali e MetallariVsTruzzi esclusi. Evidenze persistenti: `D:/Storage/RedDragonEngine-Evidence/mandato36f/`; riferimento precedente in `mandato36e/`.

## Fasi A–B — Primo checkpoint

- Le normali skinnate in CPU e GPU usano l'inversa trasposta della parte lineare della posa LBS. La verifica live legge lo shading RTX con deformazione scheletrica, due morph, scala non uniforme e una matrice con determinante negativo. Le tangenti per vertice e le delta tangent glTF restano aperte.
- Nel viewport, una posa CPU o una posa attiva con RTX dinamico disattivato passa esplicitamente a Raster. Il motivo è visibile nel debugger personaggi, nel log e nella cattura standalone. Il test live passa da RTX a CPU/Raster e torna a GPU/RTX; l'esperimento resta opt-in e non usa history RTX deformata.
- Riferimenti: `captures/rtx-normal-fallback/dynamic-rtx-validation.json`, `captures/motion/motion-validation.json` e i corrispondenti log Vulkan.
