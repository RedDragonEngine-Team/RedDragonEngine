# Next-Gen Rendering Engine, GPU-Driven Architecture, PBR & Advanced NPR (Mandato Operativo 07)

## 1. Audit & Architettura Prima / Dopo
- **Prima**:
  - `VkPipelineCache` (`vulkan_renderer.rs`) veniva caricato da `Saved/DDC/vk_pipeline_cache.bin` **dopo** la creazione di tutte le pipeline (`shadow`, `prerendered`, `scene`, `sky`, `ui`), lasciando `vk::PipelineCache::null()`.
  - `compile_wgsl_to_spirv` (`shaders.rs`) ricompilava via `naga` ogni WGSL da zero ad ogni avvio.
  - `RenderGraph` (`render_graph.rs`) era un pianificatore CPU statico privo di dead-pass culling per vista.
  - Mancavano `GpuDrivenSceneManager` / compute shader di culling (`GPU_CULL_COMPACT_WGSL`) / `HiZDepthPyramid`, `Meshlet` partitioning con backface cone culling, e `VirtualTextureCache` con LRU paging.
  - `shading_model == 4` (`StylizedAnime` in `SCENE_WGSL`) applicava riflesso speculare dielettrico uniforme causando un aspetto plastico su pelle e tessuti anime.
- **Dopo**:
  - **Fase B (PipelineCache & Shader Cache & RenderGraph)**:
    - `VkPipelineCache` caricato **prima** di tutte le pipeline Vulkan 1.3 (`shadow`, `prerendered`, `scene`, `sky`, `ui`).
    - Cache SPIR-V `blake3` in memoria + su disco (`Saved/DDC/shaders/*.spv`) in `shaders.rs`.
    - `RenderGraph::for_view_kind` (`EditorViewport`, `Gameplay`, `Preview`, `ShadowOnly`, `ReflectionPass`, `SceneCapture`, `Cinematic`, `Offscreen`) + `compile_and_cull` (dead-pass culling).
  - **Fase C (GPU-Driven, Hi-Z, Meshlets & Virtual Texturing)**:
    - `gpu_driven.rs`: `GPU_CULL_COMPACT_WGSL` (compute shader WGSL -> SPIR-V per frustum culling + atomic indirect draw compaction), `GpuDrivenSceneManager` (aggiornamenti incrementali `dirty_slots` + CPU fallback), `HiZDepthPyramid` (256x256 mip pyramid).
    - `meshlets.rs`: partizionamento `<=64` vertici / `<=124` triangoli (`build_meshlets`), `cluster_screen_error_px`, `cull_meshlets` (frustum + normal-cone backface culling).
    - `virtual_texture.rs`: `VirtualTextureCache` (tile 128x128, page table, LRU eviction sotto budget VRAM).
  - **Fase D/E/F (PBR + Anime NPR Ibrido)**:
    - `SCENE_WGSL` (`shading_model == 4`): cel-ramp morbido per pelle/tessuti senza glare plastico (`roughness > 0.45`), highlight anisotropo Kajiya-Kay su capelli/occhi (`roughness <= 0.45`), e ink-edge adattivo con compensazione della distanza, convivendo nella stessa passata HDR lineare con PBR e ClearCoat (`shading_model == 2`).
- **Tecnologie Valutate e Scartate (con Motivazione)**:
  - *Software Meshlet Rasterizer CPU/Compute*: scartato rispetto al path hardware `DrawIndexedIndirect` + Meshlet Cone Culling perché il costo compute su scene mid-poly supera il rasterizer hardware dedicato.
  - *Path Tracing Full-Frame Obbligatorio*: scartato in favore del path ibrido Raster HDR + 6-Axis Dynamic GI + Shadow Atlas Cache per rispettare i budget 60/120 FPS su GPU mainstream senza richiedere RT core.

## 2. Validazione & Benchmark
- `engine-cli bench-render --out docs/benchmarks/render_after.json`
- `engine-cli validate-render --out docs/benchmarks/render_validation_report.json`
- `engine-cli validate-projects`, `validate-gameplay`, `validate-locomotion`, `validate-ai-world`, `validate-audio`, `validate-pipeline`.
