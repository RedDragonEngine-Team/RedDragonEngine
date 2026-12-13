# MANDATO 51-P2 — RESTAURO ARTISTICO DEL VOLTO E RICOSTRUZIONE TEXTURE PBR (`WS06`–`WS11`)

## 1. Architettura della Pipeline 3D-Aware Non Distruttiva (`tools/m51p2/character_texture_pipeline.py`)

Poiché Meshy suddivide il volto di Salvo in più di 6 isole UV separate, qualsiasi ritocco pittorico 2D nello spazio UV produrrebbe discontinuità visibili lungo le cuciture. La pipeline generica `tools/m51p2/character_texture_pipeline.py` risolve strutturalmente il problema rasterizzando **coordinate 3D `(x, y, z)`, normali geometriche e pesi scheletrici (`Head/Neck/headfront`, `Hands`, `Feet`)** sulla griglia UV (`2048²` / `4096²`) ed eseguendo ogni operazione come campo continuo 3D + **dilatazione di 8 pixel nei gutter UV** per azzerare il *seam bleeding* a tutti i 13 livelli mipmap.

Le texture originali incorporate in `Salvo_Ironclad.glb` restano 100% intatte; i derivati runtime sono generati in `projects/MetallariVsTruzzi/Content/Textures/SalvoMeshy/`:
- `salvo_basecolor_p2.png` (`4096×4096`)
- `salvo_normal_p2.png` (`4096×4096`)
- `salvo_mr_p2.png` (`2048×2048` ORM: `R = Cavity & Crevice AO`, `G = Roughness a 14 classi`, `B = Metallic`)
- `salvo_region_id.png` (`2048×2048` mappa ID semantica a 14 regioni)

---

## 2. Restauro del Volto e Dettaglio Facciale Anime (`WS06`, `WS07`, `WS11`)

1. **Rimozione macchie generative AI e sovraesposizione ceramica**:
   - Eliminata la macchia triangolare grigia sulla guancia/mandibola e ricompressi con *soft-knee* i pixel bianchi bruciati su fronte e arcata sopraccigliare (inclusa la rimozione totale dell'alone bianco sopra le sopracciglia), riportandoli a una carnagione pesca-ambra calda coerente con la direzione artistica anime.
2. **Occhi, iride, ciglia e sopracciglia (`WS07`)**:
   - Confinamento 3D esatto alle orbite (`Y ∈ [1,653 .. 1,681 m]`, `|X| ∈ [0,015 .. 0,047 m]`, `Z > 0,068 m`), contrasto profondo della rima ciliare superiore, sclera avorio morbido, iride ambra-castano calda e *catchlight* anime centrato automaticamente sui centroidi pupillari sinistro e destro.
   - Arcata sopraccigliare castano scuro definita in 3D con sfumatura morbida sulla pelle circostante.
3. **Bocca, ponte nasale e ombre anatomiche morbide**:
   - Rilevamento automatico della linea labiale reale (`Y = 1,6184 m`), gradiente gaussiano morbido senza bordi rettangolari, accento d'ombra sul ponte nasale e occlusione calda sotto la frangia e sotto il mento.
4. **Levigatura selettiva Normal Map sul viso**:
   - Attenuazione del micro-rumore AI sulla sola regione `Skin`/`Lips` (blend con normale tangente pulita + rinormalizzazione unitaria), preservando intatte le venature della pelle della giacca e le ciocche dei capelli.

---

## 3. Segmentazione Semantica a 14 Regioni e Ricostruzione ORM (`WS08`, `WS09`)

Per evitare l'aumento delle draw call (`1` singola draw call mesh per l'intero protagonista!), la differenziazione dei materiali avviene per-pixel tramite segmentazione a **14 classi semantiche** verificata in `D:\rde-m51p2-evidence\textures\region_segmentation_14_classes.png`:

| ID | Regione Semantica | Pixel (2K) | Roughness (`G`) | Metallic (`B`) | Risposta Ottica nel Renderer Vulkan |
|---|---|---|---|---|---|
| 1 | `Skin` | `216.535` | `0,77` | `0,00` | Pelle anime opaca/calda con subsurface wrap, zero riflesso plastico |
| 2 | `Eyes` | `1.085` | `0,10` | `0,00` | Doppio highlight corneale nitido |
| 3 | `Eyebrows` | `529` | `0,73` | `0,00` | Castano scuro opaco |
| 4 | `Lips` | `424` | `0,58` | `0,00` | Morbida satinatura naturale |
| 5 | `Hair` | `464.675` | `0,52` | `0,00` | Doppio lobo anisotropico Kajiya-Kay castano-dorato |
| 6 | `Jacket` | `694.695` | `0,57` | `0,00` | Vera pelle nera morbida (rimossi i riflessi bianchi *baked* AI) |
| 7 | `TShirt` | `101.918` | `0,91` | `0,00` | Cotone nero profondo opaco con solo sheen radente |
| 8 | `Pants` | `717.080` | `0,82` | `0,00` | Denim/twill scuro opaco |
| 9 | `Boots` | `353.031` | `0,46` | `0,00` | Cuoio anfibi spazzolato |
| 10 | `Belt` | `97.843` | `0,50` | `0,14` | Cintura in cuoio/fibbia |
| 11 | `Chain` | `4.448` | `0,21` | `0,93` | Catena e pendente in argento lucido |
| 12 | `Studs` | `18.476` | `0,23` | `0,92` | Borchie cromate sui polsini e sul colletto |
| 13 | `Zippers` | `63.287` | `0,24` | `0,90` | Cerniere in acciaio ad alto contrasto |
| 14 | `Accessories` | `32.854` | `0,67` | `0,16` | Lacci anfibi e finiture secondarie |

---

## 4. Qualità Texture, Densità Texel, Mipmap e Compressione GPU (`WS10`)

Evidenze in `D:\rde-m51p2-evidence\textures\{ws10_channel_and_mipmap_inspection.png, textures_before_after_p2.png, region_segmentation_stats.json}`:
- **Copertura atlante UV**: `65,97%` (`uv_area_normalized = 0,6476` su `3,6698 m²` di superficie 3D).
- **Densità media texel (4K)**: **`1.720,7 px/m`** (`17,2 px/cm`), garantendo nitidezza anche nei primi piani dialogo.
- **Catena Mipmap**: `13` livelli per BaseColor/Normal 4K, `12` livelli per ORM 2K, privi di *seam bleeding* grazie alla dilatazione gutter di `8 px`.
- **Occupazione VRAM del set texture personaggio**: `192,0 MiB` in RGBA8 non compresso mipmappato vs **`48,0 MiB`** con compressione GPU `BC7 (sRGB BaseColor) + BC5 (Normal) + BC7 (ORM)` (`-75%` VRAM).
