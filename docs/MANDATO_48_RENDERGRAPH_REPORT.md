# M48 Â· Pass e risorse dichiarati

La tabella legge frame_signature dai results.json. I conteggi descrivono le voci registrate dalla firma, non le singole transizioni Vulkan.

| Prova | Pass | Scritture | Letture | Prodotti senza consumo |
|---|---|---|---|---|
| pi_raster_0 | ClusteredLighting, MainLitRasterPass, HiZDepthPyramidPass, HiZOcclusionCullPass, SsrTrace, SsrEnvironmentReplacement, DragonTemporal2ResolvePass, HdrDisplayTransform, EguiOverlayPresentPass | 6 | 6 | [] |
| pi_rtx_0 | MainLitRasterPass, RayQueryProbeUpdate, ProductionRayQuery, RtxViewportComposite, EguiOverlayPresentPass | 4 | 4 | [] |
| pi_living_di_0 | MainLitRasterPass, RayQueryProbeUpdate, ProductionRayQuery, RtxViewportComposite, EguiOverlayPresentPass | 4 | 4 | [] |
| pi_uniform_8192 | MainLitRasterPass, RayQueryProbeUpdate, ProductionRayQuery, RtxViewportComposite, EguiOverlayPresentPass | 4 | 4 | [] |
| pi_concentrated_16384 | MainLitRasterPass, RayQueryProbeUpdate, ProductionRayQuery, RtxViewportComposite, EguiOverlayPresentPass | 4 | 4 | [] |

Il confronto fra pi_rtx_0 e pi_living_di_0 mostra il limite della firma. Per stabilire se ReSTIR ha lavorato servono anche pixels_shaded e tail_lights_uploaded. Una lista vuota di risorse inutilizzate non dimostra lâ€™assenza di allocazioni superflue.

Fonte locale in D:/rde-m48-evidence. Build renderer 9dee405, RTX 3060.

