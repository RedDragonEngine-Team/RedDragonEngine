# MANDATO 46 — WS16/WS21: External SDKs & Reconstruction Integration

| SDK / Tecnologia | Stato M46 | Evidenza / Motivazione |
|---|---|---|
| **Intel XeSS-SR v2.0.2** | **`PRODUCTION_READY`** | Live Vulkan 1080p (`720p→1080p`), **`8.416 ms` (`118.8 FPS`)**, pass XeSS `1.532 ms`, VVL **`[0, 0, 0]`** |
| **DragonTemporal (Native TAA/Reproj)** | **`PRODUCTION_READY`** | 600-frame `static.mad = 0.1667`, `p99 = 2.63`, `above8 = 0.346%` |
| **NVIDIA NRD (Denoiser)** | **`BLOCKED`** | Audit workstation: `cmake` presente, ma **MSVC `cl.exe` assente** e sorgenti SDK C++ NVIDIA NRD/NRI non presenti in locale (non richiede NGX AppID; sbloccabile installando Build Tools C++ + checkout NRD) |
| **NVIDIA DLSS-SR / DLSS-RR (Streamline)** | **`BLOCKED`** | Richiede NVIDIA NGX AppID registrato e SDK binario Streamline firmato |
| **AMD FSR 3 / Intel XeSS-FG** | **`MISSING`** | Non integrati in M46; XeSS-SR v2.0.2 copre già upscaling neurale su RTX 3060 |
