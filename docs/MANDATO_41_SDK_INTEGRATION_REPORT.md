# MANDATO 41 — WS14 External Reconstruction & Denoising SDK Integration Report

**Hardware verificato**: NVIDIA GeForce RTX 3060 12 GB (Ampere GA106), Windows 11, Driver NVIDIA `610.88`, Vulkan `1.4.341`.

## 1. Verifica Reale su Workstation

Ricerca eseguita su `C:\Windows\System32\DriverStore`, `C:\ProgramData\NVIDIA\NGX`, `C:\Program Files`, e `D:\`:
- **Driver runtime NGX rilevato**: `C:\Windows\System32\DriverStore\FileRepository\nv_dispig.inf_amd64_cc526ccc3287f5cd\nvngx.dll` (`488.816` byte) e `nvngx_dlssg.dll` (`9.299.632` byte).
- **Development SDKs (headers `.h`, import `.lib`, binary redistributables)**: **NON PRESENTI** sulla workstation (nessun pacchetto NVIDIA NGX/DLSS SDK, NVIDIA Streamline SDK, NVIDIA NRD, NVIDIA RTXDI, NVIDIA RTXGI, AMD FidelityFX FSR 3, Intel XeSS).

## 2. Stato Onesto per Tecnologia

| SDK / Tecnologia | Stato M41 | Motivazione Tecnica / Licenza | Fallback Nativo Produzione Attivo |
|---|---|---|---|
| **NVIDIA DLSS Super Resolution (NGX/Vulkan)** | `BLOCKED` | Runtime driver `nvngx.dll` presente su RTX 3060, ma mancano SDK C/C++ (`nvsdk_ngx_vk.h`, `nvsdk_ngx_s.lib`), AppID registrato NVIDIA Developer e distribuzione binaria `nvngx_dlss.dll`. | **DragonTemporal 2.0** (`raster_resolve.wgsl`: YCoCg variance clipping + Karis weighting + closest-depth dilation + CAS sharpening) |
| **NVIDIA DLSS Ray Reconstruction** | `BLOCKED` | Dipende da Streamline/NGX SDK non presente e richiede GBuffer demodulato albedo/specular separato per input RR. | Denoiser nativo SVGF + hit-distance specular radius (`ultimate_image_m40.rs`) |
| **NVIDIA DLSS Frame Generation** | `HARDWARE_UNSUPPORTED` | Architettura Ampere (RTX 3060) priva di Ada Optical Flow Accelerator (richiede RTX 40+ per DLSS 3 FG). | Non dichiarato disponibile (0 frame sintetici conteggiati nei benchmark) |
| **NVIDIA NRD (REBLUR / RELAX / SIGMA)** | `MISSING` | Libreria C++ NRD non presente/linkata nel workspace Cargo. | Denoiser nativo Vulkan compute + hit-distance guidance |
| **NVIDIA RTXDI / RTXGI** | `MISSING` | SDK C++ non presenti nel workspace. | `ClusteredLightGrid` + `ReSTIR-Lite` + `DDGI` Chebyshev + `SHRC` nativi |
| **AMD FidelityFX FSR 3 (Vulkan)** | `MISSING` | SDK C/C++ FidelityFX non linkato; parte algoritmica **CAS (Contrast Adaptive Sharpening)** implementata nativamente in WGSL in `raster_resolve.wgsl`. | DragonTemporal 2.0 + native WGSL CAS |
| **Intel XeSS (Vulkan)** | `MISSING` | SDK XeSS non presente/linkato su host. | DragonTemporal 2.0 |

## 3. Regola di Onestà Rispettata
- Nessun wrapper fittizio che restituisce `SUCCESS`.
- DragonTemporal 2.0 non è stato rinominato in DLSS.
- Tutti i benchmark M41 misurano esclusivamente frame reali renderizzati dalla RTX 3060.
