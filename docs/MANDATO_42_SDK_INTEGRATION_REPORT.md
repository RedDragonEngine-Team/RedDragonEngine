# Stato SDK e strumenti esterni

## Intel XeSS su Vulkan

Il modulo xess_probe.rs carica esplicitamente la DLL indicata da --xess-runtime su Windows x64 con RDE_XESS_PROBE=1. L'SDK [Intel XeSS v3.0.2](https://github.com/intel/xess/tree/v3.0.2) è stato provato dal checkout de0fb9c1c510661c571164e1418ceca8101dab69, conservato fra le evidenze. Consultare la [licenza Intel](https://github.com/intel/xess/blob/main/LICENSE.txt) prima di distribuire componenti. Nessun runtime incluso nel repository.

Il primo tentativo richiedeva 1130 × 636, incompatibile con il buffer disponibile. La cattura nativa è rimasta disponibile. La modalità 104 Ultra Quality usa 1280 × 720 verso 1920 × 1080. In xessRoom.log le chiamate GetVersion, CreateContext, GetInputResolution, Init, Execute e DestroyContext hanno restituito zero. Il file .xess.exr contiene un'uscita distinta. Il PNG rimane nativo.

La prova legge la scena HDR, utilizza velocità azzerate, reset e un singolo dispatch. Non copre jitter coerente, movimento, persistenza del contesto, gestione dinamica delle dimensioni o sostituzione del resolve nella viewport. Il costo del dispatch isolato non è strumentato. Stato sperimentale.

## Ricognizione degli altri SDK

Tag e link registrati in sdk.json. Nessuna integrazione provata per le righe seguenti. La disponibilità del sorgente o del runtime non equivale a verifica dei termini di redistribuzione.

| Fonte | Prova ancora necessaria |
|---|---|
| [NVIDIA DLSS v310.9.16](https://github.com/NVIDIA/DLSS/tree/v310.9.16) | Creazione feature, segnali temporali, confronto con fallback e verifica [licenza](https://github.com/NVIDIA/DLSS/blob/main/LICENSE.txt) |
| [NRD v4.18.0](https://github.com/NVIDIA-RTX/NRD/tree/v4.18.0) | Separazione radiance, hit distance, normale e profondità, reset e costi |
| [RTXDI v3.2.0](https://github.com/NVIDIA-RTX/RTXDI/tree/v3.2.0) | Reservoir, verifica riuso e bias su luci dinamiche |
| [RTXGI-DDGI v1.3.7](https://github.com/NVIDIAGameWorks/RTXGI-DDGI/tree/v1.3.7) | Prove di aggiornamento probe e visibilità fuori schermo |
| [FidelityFX SDK v2.4.0](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/tree/v2.4.0) | Verifica backend Vulkan, API, input e costo della ricostruzione |

Per la validazione è stato usato un pacchetto portatile dei [Khronos Vulkan Validation Layers](https://github.com/KhronosGroup/Vulkan-ValidationLayers/releases). La ricerca locale iniziale non ha individuato RenderDoc o Nsight Graphics. Nessuna cattura con questi strumenti è inclusa.
