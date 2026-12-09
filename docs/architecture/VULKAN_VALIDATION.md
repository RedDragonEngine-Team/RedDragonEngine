# Vulkan validation and resource ownership

## Reproduce the checks

Build the CLI in release mode on Windows. The smoke workload uses a hidden 1280 × 720 window and a real surface, swapchain, graphics queue and GPU. It exercises traditional and indirect drawing, one to three frames in flight, present-mode recreation, dynamic transforms, staged mesh transfers and PNG screenshot readback.

```powershell
cargo build --locked --release -p engine_cli
vulkaninfo --summary
powershell -NoProfile -ExecutionPolicy Bypass -File tools/validate-vulkan.ps1
```

Install the LunarG SDK or point `VK_ADD_LAYER_PATH` at the directory containing the Khronos manifest and its matching DLL. A Windows x64 archive is available from the Khronos Validation Layers releases. Record the manifest version and the SHA-256 digest of the archive to identify the build. [LunarG Windows SDK](https://vulkan.lunarg.com/sdk/home/) · [Khronos releases](https://github.com/KhronosGroup/Vulkan-ValidationLayers/releases)

The runner probes the loader and checks `validation_layers_active` in the engine's JSON for each mode. It uses separate runs for Core, Synchronization, GPU-assisted and Best Practices. It captures stdout, stderr and the workload JSON under `target/vulkan-validation`. Use `-FullBenchmark` for the larger timing workload. Review GPU-assisted support messages and Best Practices warnings in the logs even when the process exits successfully. [Khronos layer settings](https://github.com/KhronosGroup/Vulkan-ValidationLayers/blob/main/docs/updating_from_VK_EXT_validation_features.md)

## Preconditions by resource operation

| Area | Preconditions and evidence |
|---|---|
| Instance, device, swapchain | Surface and device must belong to the instance. The graphics queue family must support presentation. A recreated framebuffer must be compatible with the render pass and pipelines. A format change currently requests a renderer rebuild. |
| Frame-slot buffers and command reuse | Wait for the slot submission before overwriting uniforms, particles, skin data, UI geometry or command buffers. Reset the submit fence after recording. Record an image-to-fence association only after submit succeeds. A failure after acquire can strand a binary semaphore or image and requires a renderer rebuild. |
| Swapchain presentation and shutdown | Acquire semaphore is bound to the frame slot and consumed by its submit. Present completion semaphores are indexed by acquired swapchain image. Swapchain resources are destroyed after device idle, in framebuffer/view/image order. Queue idle and a rendering fence have distinct meanings for presentation ownership. |
| Main depth attachment | The shared depth image needs external dependencies for earlier depth writes and late fragment tests. The dependency spans submissions on the same graphics queue. |
| Mesh lifetime and skinning | CPU definitions remain owned by the registry. GPU buffers retire against a completed graphics submission. CPU animation stages the pose and vertices. Renderer host writes happen after the destination frame slot's fence signals. |
| Staging and visibility | Ranges in mapped staging storage remain live until their copy work completes. Transfer writes need visibility to vertex and index input on the consumer queue. Host upload buffers require coherent memory or an explicit flush. |
| Textures and descriptors | Views, images, samplers and descriptor allocations must remain live through the last graphics use. UI texture retirements use completed submissions. Changing a descriptor referenced by pending work requires synchronization or a replacement set. |
| Shadow and sampled attachments | Layout transitions must cover depth-test writes preceding shader reads and previous-frame sampling preceding new writes. Core validation alone cannot prove these hazards absent. |
| Screenshot readback | A request records the copy from the current acquired image after rendering. The command transitions the image back to the presentation layout and makes the staging writes visible to the host before submission completes. PNG encoding reads the coherent staging buffer after its frame fence signals. The smoke decodes the PNG and checks its dimensions and pixel variation. The swapchain currently requests transfer-source usage, which the surface and driver must support. |
| Other paths | PBR hot reload, pipeline recreation on surface format changes, streamed texture eviction, native editor and PIE entry points need dedicated exercised validation. The smoke does not cover every unsafe call or application state. |

[Vulkan fence signal scope](https://docs.vulkan.org/spec/latest/chapters/synchronization.html#synchronization-fences) · [Vulkan WSI ownership](https://docs.vulkan.org/spec/latest/chapters/VK_KHR_surface/wsi.html)
