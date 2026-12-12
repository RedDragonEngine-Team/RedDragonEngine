# MANDATO 41 — WS26/WS27 RTX 3060 Optimization & Multi-Resolution Benchmark Report

**GPU**: NVIDIA GeForce RTX 3060 12 GB (Driver `610.88`, Vulkan `1.4.341`, PCIe Gen 3, ReBAR non rilevato).  
**Metodo di misura**: Hardware `vk::QueryType::TIMESTAMP` (`1 ns/tick`) sul renderer Vulkan realtime (`VulkanRenderer`). Nessun benchmark CPU Path Tracer utilizzato per rappresentare il renderer realtime.

## 1. Benchmark Multi-Risoluzione Reali (`modernlivingroom.glb`, 2.439.918 triangoli, 1.637 entità)

| Risoluzione | GPU Avg (ms) | GPU p50 (ms) | GPU p95 (ms) | FPS Effettivi (p50) | VRAM Allocata (MB) | Evidenza PNG |
|---|---:|---:|---:|---:|---:|---|
| **1280×720 (720p)** | 0.507 | **0.476** | 0.484 | **1.973,5 FPS** | 2.238,1 | `m41_multires_720p_living_room.png` |
| **1920×1080 (1080p)** | 1.067 | **1.035** | 1.052 | **937,5 FPS** | 2.238,1 | `m41_multires_1080p_living_room.png` |
| **2560×1440 (1440p)** | 1.915 | **1.791** | 2.565 | **522,3 FPS** | 2.238,1 | `m41_multires_1440p_living_room.png` |
| **3840×2160 (4K)** | 3.310 | **3.202** | 3.862 | **302,1 FPS** | 2.238,1 | `m41_multires_4K_living_room.png` |

## 2. Ottimizzazioni RTX 3060 Applicate (WS27)
- **VRAM Headroom Dinamico**: `Rtx3060AdaptiveController::with_available_vram_mb(available, headroom)` e `update_with_vram(gpu_ms, used_vram_mb)` in `ultimate_image_m40.rs` prevengono oversubscription rispetto alla VRAM libera effettiva (10.477 MiB liberi su 12.288 MiB), superando il cap fisso M40.
- **Zero Readback Bloccanti nel Percorso Critico**: i timestamp GPU per-pass sono letti sul frame slot completato dal fence `in_flight` senza `vkDeviceWaitIdle`.
- **Scaling 14,27M Triangoli (`Cozy Stone Village House.glb`) a 1080p**: **11,131 ms GPU p50 (89,8 FPS)** con SSR beauty + PCSS + Burley + Toksvig + TAA + CAS attivi.
