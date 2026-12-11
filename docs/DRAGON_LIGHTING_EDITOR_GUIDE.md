# DragonLighting — Guida editor

## Illuminazione indiretta live

Aprire **Dragon Graphics Studio → Lighting & GI**. Il toggle dell'illuminazione diffusa indiretta aggiorna `RenderSettings::gi_enabled`, usato dal forward Raster e dalla GI RTX. L'intensità di fallback vale quando la scena non la sostituisce con uno Skylight o con il contributo HDRI appropriato. La scheda non mostra più contatori di probe DDGI, né toggle ReSTIR/VSM scollegati dal renderer.

## Confidenza SSR

Scegliere **SSR confidence (Raster diagnostic)** nel menu delle viste, oppure usare il pulsante in **Lighting & GI**.

- Il viewport passa temporaneamente al Raster diagnostico, senza TAA. Il normale shader materiale scrive una guida con normale world effettiva (RG ottaedrica) e roughness GGX effettiva (B). La normale passa dallo stesso normal mapping del beauty.
- Il compute proietta e raffina l'intersezione in screen space contro il depth buffer della stessa vista. I pixel chiari sono hit con confidenza; neri sono miss o superfici escluse. Le trasparenze e le particelle non sono qualificate.
- Tornando a **Lit**, il workgroup SSR diagnostico non viene registrato e il beauty mantiene l'IBL normale. I valori diagnostici non sono colore riflesso e non sono miscelati al beauty.

La diagnostica è verificata nel normale viewport Vulkan tramite il probe del laboratorio. La compilazione editor e il percorso di `RenderSettings` non sostituiscono una prova interattiva completa in PIE.

```powershell
$e = 'D:/Storage/RedDragonEngine-Evidence/mandato38'
$env:RED_DRAGON_M36_OUTPUT_ROOT = "$e/reflections"
.\target\release\dragon_graphics_ultimate.exe --mandato38-ssr-confidence ssr-repro
```
