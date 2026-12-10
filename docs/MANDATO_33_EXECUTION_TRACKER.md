# MANDATO 33 — Persistent Execution Tracker (`WS01`–`WS30`)

**Baseline:** Commit `af0cc44` (`main`, conclusion of Mandato 32)  
**Workstation:** AMD Ryzen 9 9900X · 64 GB RAM · NVIDIA GeForce RTX 5060 Ti 16 GB · Vulkan `1.4.357` · Rust  
**User Asset Source (Read-Only):** `C:\Users\Michele\Desktop\Asset 3D` (11 files: 10 GLBs + 1 ZIP, ~1.0 GB total, classified `USER_LOCAL / LICENSE_UNKNOWN`, excluded from distributable packs & Git)  
**Constraints:** `MetallariVsTruzzi` excluded · **NO `git push`** · Read-only on user originals · Zero UAC bypass · Never kill external processes (`strata.exe` reported transparently as `CONTAMINATED`).

---

## Phased Execution Plan (Mandatory Order A → H)

| Phase | Scope | Workstreams | Current State |
|---|---|---|---|
| **Fase A** | Audit Mandato 32 & Recursive Scan/Inventory of `C:\Users\Michele\Desktop\Asset 3D` | `WS01`, `WS02` | **IN PROGRESS** |
| **Fase B** | Async `AssetImportManager`, glTF 2.0 Extension Audit, Cooking Pipeline & DragonVault Real Browser | `WS03`, `WS04`, `WS05`, `WS06`, `WS25` | **PENDING** |
| **Fase C** | 5 High-Fidelity Vertical Slices using real user GLBs (Urban, Apartment, Automotive, Nature/Cottage/BeechTree, Character/Cyborg/Ancient/Man) | `WS21` (5 slices) | **PENDING** |
| **Fase D** | Native `.hdr` Equirectangular IBL + Cubemap/BRDF LUT, Material SSBO, Geometry Virtualization, Live VT Feedback & GPU DDGI/ReSTIR | `WS07`, `WS08`, `WS09`, `WS10`, `WS11`, `WS12` | **PENDING** |
| **Fase E** | RTX Deep Optimization (BLAS reuse/compaction, half-res GI/refl option, A/B), Advanced Denoiser, Dynamic TSR Motion Vectors & Shared Scene Path Tracer | `WS13`, `WS14`, `WS15`, `WS16` | **PENDING** |
| **Fase F** | Character/Anime Outlines in Swapchain, Real Vegetation/Nature, DragonFX Live Integration & Editor Live Debug Views + A/B Viewport | `WS17`, `WS18`, `WS19`, `WS20` | **PENDING** |
| **Fase G** | Large-Scale Real-World Benchmarks (100K–10M+), RTX 5060 Ti Contamination Telemetry, Process+GPU Memory Audit, Vulkan Validation & Timed Soak | `WS22`, `WS23`, `WS24`, `WS26`, `WS27` | **PENDING** |
| **Fase H** | 4 Independent Reviews, CLI Commands & Docs, Workspace Release Tests & All 18 Mandatory Mandato 33 Reports | `WS28`, `WS29`, `WS30` | **PENDING** |
