# MANDATO 45 — External Graphics SDK Status (WS13)

| SDK / Runtime | Hardware Support (RTX 3060) | SDK Present | Live Dispatch | Classification |
| :--- | :---: | :---: | :---: | :--- |
| **Vulkan 1.4.341 + VK_KHR_ray_query** | YES | YES (`ash`) | YES (VVL `[0,0,0]`) | `PRODUCTION_READY` |
| **Intel XeSS-SR v2.0.2 (`libxess.dll`)** | YES (DP4a) | YES | YES (**8.33 ms / 120 FPS**, VVL `[0,0,0]`) | `PRODUCTION_READY` |
| **Khronos Vulkan Validation Layers** | YES | YES | YES (`[0,0,0]`) | `PRODUCTION_READY` |
| **NVIDIA NRD (REBLUR/RELAX/SIGMA)** | YES | NO (C++ SDK/build not installed) | NO | `BLOCKED` |
| **NVIDIA DLSS-SR / DLSS-RR (NGX/SL)** | YES | NO (official SDK & AppID absent) | NO | `BLOCKED` |
| **NVIDIA DLSS Frame Generation** | **NO** (Ampere) | NO | NO | `HARDWARE_UNSUPPORTED` |
