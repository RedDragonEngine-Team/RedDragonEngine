# DragonLighting — Ricostruzione temporale

## RTX statico — `VERIFIED_LIVE`

Il reproiettore RTX statico può ritrovare correttamente una superficie ma conservarne l'illuminazione obsoleta. L'identità della superficie non basta. Ora la history viene azzerata quando cambiano i payload di luce effettivamente inviati alla GPU, sole/cielo, impostazioni HDRI o budget di campionamento. I frame successivi con gli stessi input continuano ad accumulare. Non si riutilizza l'esposizione per identificare la radiance: il tone mapping è a valle del filtro.

Test live, stessa camera e materiale, 6 frame a 640×480. La regione 8×8 in HDR lineare passa da **0,38938 → 0 → 0,38938** quando una luce viene spenta e riaccesa. L'indice history osservato è `0,1,2,0,1,0`: reset sulle transizioni e accumulo nelle finestre stabili. Core/Sync `0/0/0`. JSON e sei PNG in `temporal/static-light-history/`.

```powershell
$e = 'D:/Storage/RedDragonEngine-Evidence/mandato38'
$env:RED_DRAGON_M36_OUTPUT_ROOT = "$e/temporal"
$env:RDE_RTX_DYNAMIC_GEOMETRY = '0'
.\target\release\dragon_graphics_ultimate.exe --mandato38-rtx-light-history static-light-history-repro
```

## Limiti

- Il reset è globale: una luce in movimento può ridurre l'accumulo e aumentare il rumore. Non misura rejection per pixel né sostituisce confidence, variance o cache di radiance.
- La history RTX deformata rimane disattivata. Non sono state introdotte identità stabili e riproiezione baricentrica per motion animato.
- Il probe della serie 36 ha rieseguito tutti i 20 casi Raster e il percorso RTX dinamico; resta aperta la qualifica temporale di vetro, alpha texture, SSR, luci animate e denoiser separati.
