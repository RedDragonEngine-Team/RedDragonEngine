# Mandato 38 — DragonLighting

Checkpoint parziale su `main`, da `8625d00`. Ryzen 9 9900X, RTX 5060 Ti con driver 621.47 e 16.311 MiB, 63,56 GiB RAM. Vulkan Core/Sync disponibili. Il Mandato 37 è parziale e il suo soak si è fermato a 24 minuti. Inventariati 69 file in `Asset` e `Asset 2` (2.348.858.815 byte); `Asset/DragonGeometry` non era presente. Le evidenze e le copie dei pacchetti sono esterne a Git.

## Cosa è verificato

- **`VERIFIED_LIVE`**, luce puntiforme di calibrazione: posa world in Raster, guadagno diretto applicato una volta in RTX. Il test conserva materiali, camera ed esposizione. La variante a 1× è invariata in RTX.
- **`VERIFIED_LIVE`**, ombra direzionale RTX: `cast_shadows` spegne la ricerca di visibilità della sorgente senza spegnere le ombre delle altre luci.
- **`PARTIAL`**, GI Raster: il cubo di irradiance usa contributi lineari e AABB world della geometria opaca; le probe seguono la zona camera, e la selezione per budget è ordinata per prossimità. È ancora una sola irradiance interpolata alla posizione target e applicata nel pass forward; non è un volume DDGI campionato per pixel. L'AABB non rappresenta finestre o concavità in generale.
- **`PARTIAL`**, riflessi e HDR: il resolve beauty non elabora più gli alias del colore scena. La nuova vista Raster **SSR confidence** usa la guida ottaedrica di normale e roughness emessa dal materiale reale e il depth della stessa vista. La guida sostituisce il colore soltanto nella diagnostica. Mancano ancora HDR lineare e speculare ambientale separato per applicare SSR al beauty.
- **`VERIFIED_LIVE`** per l'apertura standalone della variante artistica dell'interno, non per una qualifica estetica completa. Variante distinta dal confronto a illuminazione invariata.
- **`VERIFIED_LIVE`**, invalidazione history RTX statica per variazioni di luce. Radiance isolata nella [prova temporale](DRAGON_LIGHTING_TEMPORAL_REPORT.md); non riattiva la history deformata.

Le cause, le osservazioni visive e i valori di calibrazione sono in [DRAGON_LIGHTING_VISUAL_ROOT_CAUSE.md](DRAGON_LIGHTING_VISUAL_ROOT_CAUSE.md).

Il [rapporto qualità](DRAGON_LIGHTING_QUALITY_REPORT.md) documenta la convergenza del path tracer esistente da 64 a 1.024 SPP e la divergenza osservata fra Raster, RTX e reference. Qualifica limitata alla fixture di calibrazione.

## SSR diagnostico — prova live

Nel viewport Vulkan a 640×480 lo spostamento dell'oggetto riflesso porta il centroide degli hit da **319,5 a 443,9 px**. Il caso liscio ha **12.560 pixel** con confidenza sopra 16/255; con roughness 0,9 ne ha **zero**. Tornando al beauty dietro la stessa camera e con la GI esclusa nella fixture, il delta RGB massimo è 1 codice su 255 (14 pixel diversi). Core/Sync `0/0/0`; GPU-assisted `0/6/0` con warning di layer conservati. Test: 749 workspace, 26 renderer opt-in, 13 DragonVault da CWD esterna, tutti passati.

Artefatti: `reflections/ssr-verified/`, `reflections/ssr-gpu-assisted/`, `ssr-verified.log`, `ssr-gpu-assisted.log` sotto la radice di evidenze 38. La [guida editor](DRAGON_LIGHTING_EDITOR_GUIDE.md) spiega i controlli collegati e i prototipi non attivi.
