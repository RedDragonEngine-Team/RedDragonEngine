# MANDATO 35 — Remaining Technical Gaps & Roadmap M36–M38 (`WS50`)

## 1. Scopo del Documento
Documentare con massima trasparenza ingegneristica i limiti residui al termine del **Mandato 35**, distinguendo le scelte di perimetro pianificate per i **Mandati 36, 37 e 38** dai gap tecnici residui e dai blocchi legati agli asset disponibili.

---

## 2. Gap Pianificati nei Mandati Successivi (M36 – M38)

### 2.1 Perimetro Mandato 36 — Geometria Virtualizzata, Visibility Buffer & Texture Streaming
1. **Compressione GPU BC7/BC5/BC6H/KTX2 e Virtual Texturing Streaming**:
   - Nel Mandato 35 le `161` texture PBR di `Cozy Stone Village House.glb` vengono tutte risolte in RTX grazie all'estensione a `1024` slot (`0` overflow), ma risiedono in VRAM come `RGBA8` non compresse (`1.818,9 MiB` su `3.222,5 MiB` totali). Il cooking compresso BC7/KTX2 e lo streaming tile-based ridurranno drasticamente anche la componente texture della VRAM nel **Mandato 36**.
2. **GPU-Driven Culling / Indirect Visibility Buffer per Scene >10M Triangoli Unici**:
   - Mentre le BLAS condivise hanno ridotto del `99,36%` la memoria BLAS delle scene istanziate (`10,36 MiB` per 14,3M triangoli istanziati; `3,46 MiB` per 5,28M triangoli), caricare contemporaneamente tutte le 12 nuove scansioni fotogrammetriche raw da `1.000.000` di triangoli unici + texture 8K ciascuna (`12M` triangoli *unici*) richiede il geometry page streaming e il Visibility Buffer del **Mandato 36**.
3. **Upload Asincrono Multi-Queue con Timeline Semaphores**:
   - L'hardware RTX 3060 espone queue dedicate `Transfer` e `Compute` + `VK_KHR_timeline_semaphore` + `VK_KHR_synchronization2`; l'integrazione dello streaming non bloccante background-to-GPU appartiene al **Mandato 36**.

### 2.2 Perimetro Mandato 37 — GI Dinamica Avanzata, Ombre Virtuali, ReSTIR, DDGI & Denoising
1. **Rumore Residuo / Costo RTX negli Interni Complessi (`modernlivingroom.glb`)**:
   - Negli esterni e negli studi (`Cozy Stone Village House.glb` 14,3M tri @ **`60,15 FPS`** 1080p RTX; `Character Studio` @ **`70–91 FPS`**; `Product Studio` @ **`86,8 FPS`**; `Massive 5.28M` @ **`52,6 FPS`**), Hardware RTX su RTX 3060 supera già ampiamente i 45–60 FPS nativi 1080p.
   - Nell'interno chiuso `modernlivingroom.glb` (`5` luci puntuali interne + luce solare indiretta dalle finestre + pareti chiuse ad alto numero di rimbalzi e divergenza raggi secondari), il costo 1080p nativo RTX Balanced sulla RTX 3060 rimane ~`65 ms` (`~15,3 FPS`), poiché senza una cache radiometrica spaziale persistente (**DDGI**) e senza resampling spazio-temporale multi-luce (**ReSTIR DI/GI**) ogni pixel deve campionare direttamente le luci interne e i rimbalzi secondari. Questo è esattamente l'obiettivo primario del **Mandato 37**.
2. **Rifrazione Raster Approssimata vs Doppia Interfaccia RTX**:
   - In Hardware RTX e nel Path Tracer il vetro dielettrico calcola la rifrazione di Snell ingresso/uscita sull'effettiva geometria retrostante; in Raster la trasmissione campiona l'IBL prefiltrata deviata da Snell + Beer-Lambert (manca ancora una copy screen-space del backbuffer opaco con mip chain per rifrangere oggetti opachi locali in puro Raster).
3. **Caustiche Refractive**:
   - Sono implementate le **ombre trasparenti colorate** con attenuazione di Beer-Lambert (`trace_shadow_transmittance`), ma non la focalizzazione fotonica di caustiche refractive (`NOT_IMPLEMENTED`).

### 2.3 Perimetro Mandato 38 — Cinematografia, Capelli, Anime, Natura, Acqua & Consolidamento
1. **Skeletal Skinning Dinamico Per-Frame in BLAS Refit**:
   - Attualmente le mesh skinnate vengono importate nella rest/bind pose statica condivisa nella cache BLAS; il refit `BuildAccelerationStructureModeKHR::UPDATE` per vertici deformati ogni frame da animazioni scheletriche in tempo reale e i sistemi specializzati di hair cards, tessuti avanzati, vento vegetazione, atmosfera volumetrica e acqua oceanica appartengono al **Mandato 38**.

---

## 3. Limitazioni Legate agli Asset Locali Disponibili (`WS01`, `WS02`, `WS19`)
- **Automotive High-Poly CAD**: non è presente un'automobile realistica ad alto numero di poligoni in `D:\materiale-per-engine` (presenti solo `ToyCar.glb` e `CesiumMilkTruck.glb`); validati i materiali multistrato `CarPaint` + vetro + cromo nello studio di Product Visualization senza dichiarare fotorealismo automobilistico completo.
- **Anime Character Riggato & Vegetazione Arborea High-Poly**: assenti in `D:\materiale-per-engine` (presenti ottimi scan di suolo/rocce/ceppi ma non alberi completi con chioma alpha-masked né personaggi anime dedicati).
- **Formati DCC Non Nativi (`FBX`, `USD`, `.blend`, `Draco`, `Meshopt`)**: non implementati nativamente (`0` file di questo tipo nell'inventario utente, che è `100%` `.glb` non compresso + `.exr`/`.png`/`.jpg`).
