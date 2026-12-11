# Mandato 38 — DragonLighting

Checkpoint parziale su `main`, da `8625d00`. Ryzen 9 9900X, RTX 5060 Ti con driver 621.47 e 16.311 MiB, 63,56 GiB RAM. Vulkan Core/Sync disponibili. Il Mandato 37 è parziale e il suo soak si è fermato a 24 minuti. Inventariati 69 file in `Asset` e `Asset 2` (2.348.858.815 byte); `Asset/DragonGeometry` non era presente. Le evidenze e le copie dei pacchetti sono esterne a Git.

## Cosa è verificato

- **`VERIFIED_LIVE`**, luce puntiforme di calibrazione: posa world in Raster, guadagno diretto applicato una volta in RTX. Il test conserva materiali, camera ed esposizione. La variante a 1× è invariata in RTX.
- **`VERIFIED_LIVE`**, ombra direzionale RTX: `cast_shadows` spegne la ricerca di visibilità della sorgente senza spegnere le ombre delle altre luci.
- **`PARTIAL`**, GI Raster: il cubo di irradiance usa contributi lineari e AABB world della geometria opaca; le probe seguono la zona camera, e la selezione per budget è ordinata per prossimità. È ancora una sola irradiance interpolata alla posizione target e applicata nel pass forward; non è un volume DDGI campionato per pixel. L'AABB non rappresenta finestre o concavità in generale.
- **`PARTIAL`**, riflessi e HDR: il resolve live non elabora più tre input alias del beauty. Conserva IBL forward e il pass hardware RTX esistente. Il buffer `normal_rough` autorevole per SSR, layer di luce HDR e layer VFX separato sono ancora assenti. Le allocazioni del modulo live non sono ancora scollegate.
- **`VERIFIED_LIVE`** per l'apertura standalone della variante artistica dell'interno, non per una qualifica estetica completa. Variante distinta dal confronto a illuminazione invariata.
- **`VERIFIED_LIVE`**, invalidazione history RTX statica per variazioni di luce. Radiance isolata nella [prova temporale](DRAGON_LIGHTING_TEMPORAL_REPORT.md); non riattiva la history deformata.

Le cause, le osservazioni visive e i valori di calibrazione sono in [DRAGON_LIGHTING_VISUAL_ROOT_CAUSE.md](DRAGON_LIGHTING_VISUAL_ROOT_CAUSE.md).

Il [rapporto qualità](DRAGON_LIGHTING_QUALITY_REPORT.md) documenta la convergenza del path tracer esistente da 64 a 1.024 SPP e la divergenza osservata fra Raster, RTX e reference. Qualifica limitata alla fixture di calibrazione.
