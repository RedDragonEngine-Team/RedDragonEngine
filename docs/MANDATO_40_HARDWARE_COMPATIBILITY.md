# MANDATO 40 — Hardware Compatibility & RTX 3060 12 GB Profile Guide

## Verified Workstation Hardware
- **GPU**: NVIDIA GeForce RTX 3060 12 GB (Ampere GA106, Vulkan 1.3, Hardware Ray Tracing + Ray Query supported)
- **CPU**: Intel Core i7-8700K (6C/12T)
- **RAM**: 31.96 GB DDR4
- **Bus / ReBAR**: PCIe Gen 3, Resizable BAR not detected
- **Safe VRAM Ceiling Configured**: `10,800 MB` (leaves ~1.4 GB headroom for Windows DWM & Vulkan driver allocations)

## Hardware Support Matrix on RTX 3060 12 GB

| Feature | RTX 3060 Support | Engine Status |
|---|---|---|
| Vulkan 1.3 Compute, Raster, Hi-Z, Meshlets, Compute Skinning | Supported | `PRODUCTION_READY` (31/31 GPU tests PASS) |
| Hardware Ray Tracing (BLAS/TLAS, Ray Query, SVGF) | Supported | `IMPLEMENTED_LIVE` |
| DragonTSR Temporal Reconstruction + CAS + Reactive Masks | Supported | `IMPLEMENTED_LIVE` |
| NVIDIA DLSS Super Resolution / Ray Reconstruction | Hardware Capable | `MISSING` (SDK not linked) |
| AMD FSR / Intel XeSS Native SDKs | Hardware Capable | `MISSING` (SDK not linked) |
| **NVIDIA DLSS Frame Generation (Optical Flow)** | **`HARDWARE_UNSUPPORTED`** | Explicitly disabled on Ampere RTX 3060 |
| Adaptive Dynamic Resolution (`Rtx3060AdaptiveController`) | Supported | `PRODUCTION_READY` (hysteresis `[0.67..1.0]`) |
