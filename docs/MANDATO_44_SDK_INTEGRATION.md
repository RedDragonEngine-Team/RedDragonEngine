# MANDATO 44 — External Graphics SDK Integration Audit

| SDK / Runtime | Hardware Support (RTX 3060) | SDK Present | Renderer Integration | Verified Live | Classification |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **Vulkan 1.4.341 + VK_KHR_ray_query** | YES | YES (`ash`) | Full Production | YES (VVL `[0,0,0]`) | `PRODUCTION_READY` |
| **Intel XeSS-SR v2.0.2 (`libxess.dll`)** | YES (DP4a) | YES (`D:\rde-m42-evidence\xess`) | Persistent Per-Frame | YES (UQ 104 & Q 103, VVL `[0,0,0]`) | `PRODUCTION_READY` |
| **Khronos Vulkan Validation Layers** | YES | YES (`D:\rde-m42-evidence\vvl`) | Runtime Diagnostic | YES (`[0,0,0]`) | `PRODUCTION_READY` |
| **NVIDIA NRD** | YES | NO | Interface Ready | NO | `BLOCKED` |
| **NVIDIA DLSS-SR / DLSS-RR (NGX/SL)** | YES | NO (no SDK/AppID) | Interface Ready | NO | `BLOCKED` |
| **NVIDIA DLSS Frame Generation** | **NO** (Ampere) | NO | N/A | NO | `HARDWARE_UNSUPPORTED` |
| **AMD FSR 3.1** | YES | NO | Native DragonTemporal / XeSS active | NO | `MISSING` |
