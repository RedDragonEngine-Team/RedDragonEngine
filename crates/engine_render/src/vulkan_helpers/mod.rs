//! Low-Level Vulkan 1.3 Resource Builders (Swapchain, Pipelines, Buffers, Textures, Shadow Atlas & Demo Plates).

use crate::shaders::{compile_wgsl_to_spirv, EGUI_WGSL, SCENE_WGSL, SHADOW_WGSL, SKY_WGSL};
use crate::vulkan_renderer::{GpuBuffer, ObjectPush, ShadowPush, UiVertex, SHADOW_MAP_SIZE};
use anyhow::Result;
use ash::vk;
use engine_core::mesh::Vertex;

mod textures_extra;
pub(crate) use textures_extra::{
    create_prerendered_pipeline, create_rgba_texture, create_rgba_texture_with_format,
    generate_demo_prerendered_mansion_plates,
};

pub(crate) unsafe fn find_memory_type(
    instance: &ash::Instance,
    pd: vk::PhysicalDevice,
    type_filter: u32,
    props: vk::MemoryPropertyFlags,
) -> Result<u32> {
    let mem = instance.get_physical_device_memory_properties(pd);
    for i in 0..mem.memory_type_count {
        if (type_filter & (1 << i)) != 0
            && mem.memory_types[i as usize].property_flags.contains(props)
        {
            return Ok(i);
        }
    }
    anyhow::bail!("Failed to find suitable Vulkan memory type")
}

pub(crate) unsafe fn create_buffer(
    instance: &ash::Instance,
    pd: vk::PhysicalDevice,
    device: &ash::Device,
    size: vk::DeviceSize,
    usage: vk::BufferUsageFlags,
) -> Result<GpuBuffer> {
    create_buffer_with_memory(
        instance,
        pd,
        device,
        size,
        usage,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    )
}

pub(crate) unsafe fn create_buffer_with_memory(
    instance: &ash::Instance,
    pd: vk::PhysicalDevice,
    device: &ash::Device,
    size: vk::DeviceSize,
    usage: vk::BufferUsageFlags,
    memory_flags: vk::MemoryPropertyFlags,
) -> Result<GpuBuffer> {
    let size = size.max(16);
    let buffer = device.create_buffer(
        &vk::BufferCreateInfo::default()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE),
        None,
    )?;
    let req = device.get_buffer_memory_requirements(buffer);
    let mem_type = match find_memory_type(instance, pd, req.memory_type_bits, memory_flags) {
        Ok(index) => index,
        Err(error) => {
            device.destroy_buffer(buffer, None);
            return Err(error);
        }
    };
    let mut address_flags =
        vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
    let mut allocation = vk::MemoryAllocateInfo::default()
        .allocation_size(req.size)
        .memory_type_index(mem_type);
    if usage.contains(vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS) {
        allocation = allocation.push_next(&mut address_flags);
    }
    let memory = match device.allocate_memory(&allocation, None) {
        Ok(memory) => memory,
        Err(error) => {
            device.destroy_buffer(buffer, None);
            return Err(error.into());
        }
    };
    if let Err(error) = device.bind_buffer_memory(buffer, memory, 0) {
        device.destroy_buffer(buffer, None);
        device.free_memory(memory, None);
        return Err(error.into());
    }
    Ok(GpuBuffer {
        buffer,
        memory,
        size,
    })
}

pub(crate) unsafe fn upload_to_buffer(
    device: &ash::Device,
    buf: &GpuBuffer,
    data: &[u8],
) -> Result<()> {
    upload_to_buffer_offset(device, buf, 0, data)
}

pub(crate) unsafe fn upload_to_buffer_offset(
    device: &ash::Device,
    buf: &GpuBuffer,
    offset: vk::DeviceSize,
    data: &[u8],
) -> Result<()> {
    let ptr = device.map_memory(
        buf.memory,
        offset,
        data.len() as vk::DeviceSize,
        vk::MemoryMapFlags::empty(),
    )?;
    std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, data.len());
    device.unmap_memory(buf.memory);
    Ok(())
}

pub(crate) fn align_up_u64(size: u64, alignment: u64) -> u64 {
    if alignment <= 1 {
        size
    } else {
        (size + alignment - 1) & !(alignment - 1)
    }
}

pub(crate) unsafe fn destroy_buffer(device: &ash::Device, buf: GpuBuffer) {
    device.destroy_buffer(buf.buffer, None);
    device.free_memory(buf.memory, None);
}

pub(crate) type SwapchainBundle = (
    vk::SwapchainKHR,
    vk::Format,
    vk::Extent2D,
    Vec<vk::Image>,
    Vec<vk::ImageView>,
);

pub(crate) type ShadowResourceBundle = (
    vk::Image,
    vk::DeviceMemory,
    vk::ImageView,
    vk::Sampler,
    vk::RenderPass,
    vk::RenderPass,
    vk::Framebuffer,
    vk::PipelineLayout,
    vk::Pipeline,
    vk::Pipeline,
);

pub(crate) unsafe fn query_supported_present_modes(
    surface_loader: &ash::khr::surface::Instance,
    pd: vk::PhysicalDevice,
    surface: vk::SurfaceKHR,
) -> Result<Vec<vk::PresentModeKHR>> {
    let modes = surface_loader.get_physical_device_surface_present_modes(pd, surface)?;
    Ok(modes)
}

/// Human-readable name for a `vk::PresentModeKHR`.
pub fn present_mode_name(mode: vk::PresentModeKHR) -> &'static str {
    match mode {
        vk::PresentModeKHR::IMMEDIATE => "IMMEDIATE",
        vk::PresentModeKHR::MAILBOX => "MAILBOX",
        vk::PresentModeKHR::FIFO => "FIFO",
        vk::PresentModeKHR::FIFO_RELAXED => "FIFO_RELAXED",
        _ => "OTHER",
    }
}

/// Selects the best actually-supported `vk::PresentModeKHR` according to `FramePacingConfig`,
/// returning `(selected_mode, optional_device_driver_limitation_message)` (Mandato 11 P1).
pub fn select_present_mode(
    supported: &[vk::PresentModeKHR],
    cfg: &engine_core::perf_budget::FramePacingConfig,
) -> (vk::PresentModeKHR, Option<String>) {
    use engine_core::perf_budget::PresentModePreference;
    let has = |m: vk::PresentModeKHR| supported.contains(&m);

    match cfg.present_mode {
        PresentModePreference::Fifo => (vk::PresentModeKHR::FIFO, None),
        PresentModePreference::FifoRelaxed => {
            if has(vk::PresentModeKHR::FIFO_RELAXED) {
                (vk::PresentModeKHR::FIFO_RELAXED, None)
            } else {
                (
                    vk::PresentModeKHR::FIFO,
                    Some(
                        "Requested FIFO_RELAXED not supported by device/driver; fell back to FIFO."
                            .to_string(),
                    ),
                )
            }
        }
        PresentModePreference::Mailbox => {
            if has(vk::PresentModeKHR::MAILBOX) {
                (vk::PresentModeKHR::MAILBOX, None)
            } else if has(vk::PresentModeKHR::IMMEDIATE) {
                (
                    vk::PresentModeKHR::IMMEDIATE,
                    Some(
                        "Requested MAILBOX not supported by device/driver; fell back to IMMEDIATE."
                            .to_string(),
                    ),
                )
            } else {
                (
                    vk::PresentModeKHR::FIFO,
                    Some("Requested MAILBOX not supported by device/driver; fell back to FIFO (display-rate limited).".to_string()),
                )
            }
        }
        PresentModePreference::Immediate => {
            if has(vk::PresentModeKHR::IMMEDIATE) {
                (vk::PresentModeKHR::IMMEDIATE, None)
            } else if has(vk::PresentModeKHR::MAILBOX) {
                (
                    vk::PresentModeKHR::MAILBOX,
                    Some(
                        "Requested IMMEDIATE not supported by device/driver; fell back to MAILBOX."
                            .to_string(),
                    ),
                )
            } else {
                (
                    vk::PresentModeKHR::FIFO,
                    Some("Requested IMMEDIATE not supported by device/driver; OS/driver enforces FIFO (V-Sync).".to_string()),
                )
            }
        }
        PresentModePreference::Auto => {
            if cfg.vsync {
                if cfg.low_latency && has(vk::PresentModeKHR::FIFO_RELAXED) {
                    (vk::PresentModeKHR::FIFO_RELAXED, None)
                } else {
                    (vk::PresentModeKHR::FIFO, None)
                }
            } else {
                // V-Sync OFF: always prefer MAILBOX before IMMEDIATE on Windows WDDM so `vkQueuePresentKHR`
                // queues flips asynchronously on the GPU semaphore rather than stalling the CPU thread for a full GPU frame!
                let order = [
                    vk::PresentModeKHR::MAILBOX,
                    vk::PresentModeKHR::IMMEDIATE,
                    vk::PresentModeKHR::FIFO_RELAXED,
                    vk::PresentModeKHR::FIFO,
                ];
                for m in order {
                    if has(m) {
                        let note = if m == vk::PresentModeKHR::FIFO {
                            Some("V-Sync disabled, but device/driver/OS only exposes FIFO; framerate is capped by display refresh.".to_string())
                        } else {
                            None
                        };
                        return (m, note);
                    }
                }
                (
                    vk::PresentModeKHR::FIFO,
                    Some(
                        "No non-FIFO present mode reported by Vulkan surface; using FIFO."
                            .to_string(),
                    ),
                )
            }
        }
    }
}

pub(crate) unsafe fn create_swapchain(
    surface_loader: &ash::khr::surface::Instance,
    swapchain_loader: &ash::khr::swapchain::Device,
    pd: vk::PhysicalDevice,
    device: &ash::Device,
    surface: vk::SurfaceKHR,
    width: u32,
    height: u32,
    present_mode: vk::PresentModeKHR,
) -> Result<SwapchainBundle> {
    let caps = surface_loader.get_physical_device_surface_capabilities(pd, surface)?;
    let formats = surface_loader.get_physical_device_surface_formats(pd, surface)?;
    let fmt = formats
        .iter()
        .copied()
        .find(|f| f.format == vk::Format::B8G8R8A8_UNORM)
        .or_else(|| formats.first().copied())
        .ok_or_else(|| anyhow::anyhow!("Vulkan surface exposes no formats"))?;

    let extent = if caps.current_extent.width != u32::MAX {
        caps.current_extent
    } else {
        vk::Extent2D {
            width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
            height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height),
        }
    };
    anyhow::ensure!(
        extent.width > 0 && extent.height > 0,
        "Vulkan surface extent is 0x0 (window minimized); skip swapchain creation until restored"
    );

    let preferred_image_count = caps.min_image_count.saturating_add(1);
    let image_count = preferred_image_count.min(if caps.max_image_count > 0 {
        caps.max_image_count
    } else {
        preferred_image_count
    });

    let mut img_usage = vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC;
    if caps
        .supported_usage_flags
        .contains(vk::ImageUsageFlags::TRANSFER_DST)
    {
        img_usage |= vk::ImageUsageFlags::TRANSFER_DST;
    }
    let sc_info = vk::SwapchainCreateInfoKHR::default()
        .surface(surface)
        .min_image_count(image_count)
        .image_format(fmt.format)
        .image_color_space(fmt.color_space)
        .image_extent(extent)
        .image_array_layers(1)
        .image_usage(img_usage)
        .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
        .pre_transform(caps.current_transform)
        .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
        .present_mode(present_mode)
        .clipped(true);

    let swapchain = swapchain_loader.create_swapchain(&sc_info, None)?;
    let images = match swapchain_loader.get_swapchain_images(swapchain) {
        Ok(images) => images,
        Err(error) => {
            swapchain_loader.destroy_swapchain(swapchain, None);
            return Err(error.into());
        }
    };
    let mut views = Vec::with_capacity(images.len());
    for &img in &images {
        let view = device.create_image_view(
            &vk::ImageViewCreateInfo::default()
                .image(img)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(fmt.format)
                .subresource_range(
                    vk::ImageSubresourceRange::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .level_count(1)
                        .layer_count(1),
                ),
            None,
        );
        match view {
            Ok(view) => views.push(view),
            Err(error) => {
                for view in views {
                    device.destroy_image_view(view, None);
                }
                swapchain_loader.destroy_swapchain(swapchain, None);
                return Err(error.into());
            }
        }
    }
    Ok((swapchain, fmt.format, extent, images, views))
}

pub(crate) unsafe fn create_depth_resources(
    instance: &ash::Instance,
    pd: vk::PhysicalDevice,
    device: &ash::Device,
    extent: vk::Extent2D,
) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView)> {
    create_attachment(
        instance,
        pd,
        device,
        extent,
        vk::Format::D32_SFLOAT,
        vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
        vk::ImageAspectFlags::DEPTH,
    )
}

pub(crate) unsafe fn create_attachment(
    instance: &ash::Instance,
    pd: vk::PhysicalDevice,
    device: &ash::Device,
    extent: vk::Extent2D,
    format: vk::Format,
    usage: vk::ImageUsageFlags,
    aspect: vk::ImageAspectFlags,
) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView)> {
    let image = device.create_image(
        &vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D {
                width: extent.width,
                height: extent.height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage),
        None,
    )?;
    let req = device.get_image_memory_requirements(image);
    let mem_type = match find_memory_type(
        instance,
        pd,
        req.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    ) {
        Ok(mem_type) => mem_type,
        Err(error) => {
            device.destroy_image(image, None);
            return Err(error);
        }
    };
    let memory = match device.allocate_memory(
        &vk::MemoryAllocateInfo::default()
            .allocation_size(req.size)
            .memory_type_index(mem_type),
        None,
    ) {
        Ok(memory) => memory,
        Err(error) => {
            device.destroy_image(image, None);
            return Err(error.into());
        }
    };
    if let Err(error) = device.bind_image_memory(image, memory, 0) {
        device.destroy_image(image, None);
        device.free_memory(memory, None);
        return Err(error.into());
    }
    let view = device.create_image_view(
        &vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(
                vk::ImageSubresourceRange::default()
                    .aspect_mask(aspect)
                    .level_count(1)
                    .layer_count(1),
            ),
        None,
    );
    match view {
        Ok(view) => Ok((image, memory, view)),
        Err(error) => {
            device.destroy_image(image, None);
            device.free_memory(memory, None);
            Err(error.into())
        }
    }
}

pub(crate) unsafe fn create_render_pass(
    device: &ash::Device,
    color_fmt: vk::Format,
) -> Result<vk::RenderPass> {
    scene_render_pass(device, color_fmt, false, false)
}

pub(crate) unsafe fn create_ui_overlay_render_pass(
    device: &ash::Device,
    color_fmt: vk::Format,
) -> Result<vk::RenderPass> {
    scene_render_pass(device, color_fmt, false, true)
}

#[allow(dead_code)]
pub(crate) unsafe fn create_sampled_scene_pass(
    device: &ash::Device,
    color_fmt: vk::Format,
) -> Result<vk::RenderPass> {
    create_sampled_scene_pass_with_formats(
        device,
        color_fmt,
        vk::Format::R16G16B16A16_SFLOAT,
        color_fmt,
    )
}

pub(crate) unsafe fn create_sampled_scene_pass_with_formats(
    device: &ash::Device,
    color_fmt: vk::Format,
    normal_fmt: vk::Format,
    env_fmt: vk::Format,
) -> Result<vk::RenderPass> {
    scene_render_pass_with_formats(device, color_fmt, normal_fmt, env_fmt, true, false)
}

unsafe fn scene_render_pass(
    device: &ash::Device,
    color_fmt: vk::Format,
    sampled: bool,
    overlay: bool,
) -> Result<vk::RenderPass> {
    scene_render_pass_with_formats(
        device,
        color_fmt,
        vk::Format::R16G16B16A16_SFLOAT,
        color_fmt,
        sampled,
        overlay,
    )
}

unsafe fn scene_render_pass_with_formats(
    device: &ash::Device,
    color_fmt: vk::Format,
    normal_fmt: vk::Format,
    env_fmt: vk::Format,
    sampled: bool,
    overlay: bool,
) -> Result<vk::RenderPass> {
    let attachments = [
        vk::AttachmentDescription::default()
            .format(color_fmt)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(if overlay {
                vk::AttachmentLoadOp::LOAD
            } else {
                vk::AttachmentLoadOp::CLEAR
            })
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(if overlay {
                vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL
            } else {
                vk::ImageLayout::UNDEFINED
            })
            .final_layout(if sampled {
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
            } else {
                vk::ImageLayout::PRESENT_SRC_KHR
            }),
        vk::AttachmentDescription::default()
            .format(vk::Format::D32_SFLOAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(if overlay {
                vk::AttachmentLoadOp::DONT_CARE
            } else {
                vk::AttachmentLoadOp::CLEAR
            })
            .store_op(if sampled {
                vk::AttachmentStoreOp::STORE
            } else {
                vk::AttachmentStoreOp::DONT_CARE
            })
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(if sampled {
                vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL
            } else {
                vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL
            }),
    ];
    let mut attachments = attachments.to_vec();
    // Extra Lit targets: normal/roughness, environment specular, specular and diffuse response.
    let mut colors = vec![0];
    if sampled {
        for format in [normal_fmt, env_fmt,
                       vk::Format::R8G8B8A8_UNORM, vk::Format::R8G8B8A8_UNORM] {
            colors.push(attachments.len() as u32);
            attachments.push(attachments[0].format(format).load_op(vk::AttachmentLoadOp::DONT_CARE));
        }
    }
    let color_ref: Vec<_> = colors.into_iter().map(|index|vk::AttachmentReference::default()
        .attachment(index).layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)).collect();
    let depth_ref = vk::AttachmentReference::default()
        .attachment(1)
        .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color_ref)
        .depth_stencil_attachment(&depth_ref)];
    // All swapchain framebuffers share one depth attachment. Synchronize its previous
    // writes (including late tests) with this submission's attachment transition and tests.
    let dep = [vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
        )
        .dst_stage_mask(
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
        )
        .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
        .dst_access_mask(
            vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE
                | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ,
        )];
    Ok(device.create_render_pass(
        &vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpass)
            .dependencies(&dep),
        None,
    )?)
}

pub(crate) unsafe fn create_framebuffers(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    color_views: &[vk::ImageView],
    depth_view: vk::ImageView,
    extent: vk::Extent2D,
) -> Result<Vec<vk::Framebuffer>> {
    let mut fbs = Vec::with_capacity(color_views.len());
    for &cv in color_views {
        let atts = [cv, depth_view];
        let fb = device.create_framebuffer(
            &vk::FramebufferCreateInfo::default()
                .render_pass(render_pass)
                .attachments(&atts)
                .width(extent.width)
                .height(extent.height)
                .layers(1),
            None,
        );
        match fb {
            Ok(fb) => fbs.push(fb),
            Err(error) => {
                for framebuffer in fbs {
                    device.destroy_framebuffer(framebuffer, None);
                }
                return Err(error.into());
            }
        }
    }
    Ok(fbs)
}

pub(crate) unsafe fn create_scene_pipelines(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    desc_layout: vk::DescriptorSetLayout,
    gpu_inst_desc_layout: Option<vk::DescriptorSetLayout>,
    pipeline_cache: vk::PipelineCache,
    hdr: bool,
) -> Result<(
    vk::PipelineLayout,
    vk::Pipeline,
    vk::Pipeline,
    vk::Pipeline,
    vk::Pipeline,
)> {
    let source = SCENE_WGSL.replace("const HDR_TARGET: bool = false;", if hdr {
        "const HDR_TARGET: bool = true;"
    } else {
        "const HDR_TARGET: bool = false;"
    });
    let vs_spv = compile_wgsl_to_spirv(&source, "vs_main", naga::ShaderStage::Vertex)?;
    let fs_spv = compile_wgsl_to_spirv(&source, if hdr {"fs_hdr"} else {"fs_main"}, naga::ShaderStage::Fragment)?;
    let vs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vs_spv), None)?;
    let fs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&fs_spv), None)?;

    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vs_mod)
            .name(c"vs_main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fs_mod)
            .name(if hdr {c"fs_hdr"} else {c"fs_main"}),
    ];

    let binding = [vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(std::mem::size_of::<Vertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX)];
    let attrs = [
        vk::VertexInputAttributeDescription::default()
            .location(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(1)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(12),
        vk::VertexInputAttributeDescription::default()
            .location(2)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(24),
        vk::VertexInputAttributeDescription::default()
            .location(3)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(32),
    ];
    let v_in = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&binding)
        .vertex_attribute_descriptions(&attrs);
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let vp = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let ms = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(vk::CompareOp::LESS);
    // Mandato 43 WS01/WS10: Opaque pipeline writes MRTs 1..4 without redundant ROP blending;
    // Translucent & additive pipelines mask off MRTs 1..4 so glass/particles never corrupt GBuffer normals/env!
    let alpha_blend_0 = vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ZERO)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA);
    let gbuf_opaque = vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(false)
        .color_write_mask(vk::ColorComponentFlags::RGBA);
    let gbuf_masked = vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(false)
        .color_write_mask(vk::ColorComponentFlags::empty());
    let blend_att_opaque = [alpha_blend_0, gbuf_opaque, gbuf_opaque, gbuf_opaque, gbuf_opaque];
    let blend_att_translucent = [alpha_blend_0, gbuf_masked, gbuf_masked, gbuf_masked, gbuf_masked];
    let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att_opaque[..if hdr {5} else {1}]);
    let cb_translucent = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att_translucent[..if hdr {5} else {1}]);
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);

    let pc_range = [vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
        .offset(0)
        .size(std::mem::size_of::<ObjectPush>() as u32)];
    let mut layouts = vec![desc_layout];
    if let Some(inst_layout) = gpu_inst_desc_layout {
        layouts.push(inst_layout);
    }
    let pipeline_layout = device.create_pipeline_layout(
        &vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&layouts)
            .push_constant_ranges(&pc_range),
        None,
    )?;

    let rast_fill = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let rast_wire = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::LINE)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);

    let info_fill = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&v_in)
        .input_assembly_state(&ia)
        .viewport_state(&vp)
        .rasterization_state(&rast_fill)
        .multisample_state(&ms)
        .depth_stencil_state(&depth)
        .color_blend_state(&cb)
        .dynamic_state(&ds)
        .layout(pipeline_layout)
        .render_pass(render_pass);

    let info_wire = info_fill.rasterization_state(&rast_wire);

    // Depth-Read-Only VFX Pipelines (`depth_write_enable = false` eliminates overlapping billboard cutouts;
    // Additive `SRC_ALPHA + ONE` gives true order-independent HDR emissive glow for fire, beams, sparks & anime!)
    let depth_vfx = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(false)
        .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
    let add_blend_0 = vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA);
    let blend_add_att = [add_blend_0, gbuf_masked, gbuf_masked, gbuf_masked, gbuf_masked];
    let cb_add = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_add_att[..if hdr {5} else {1}]);

    let info_vfx_alpha = info_fill
        .depth_stencil_state(&depth_vfx)
        .color_blend_state(&cb_translucent);
    let info_vfx_additive = info_fill
        .depth_stencil_state(&depth_vfx)
        .color_blend_state(&cb_add);

    let pipelines = device
        .create_graphics_pipelines(
            pipeline_cache,
            &[info_fill, info_wire, info_vfx_alpha, info_vfx_additive],
            None,
        )
        .map_err(|(_, e)| anyhow::anyhow!("Scene pipeline creation failed: {:?}", e))?;

    device.destroy_shader_module(vs_mod, None);
    device.destroy_shader_module(fs_mod, None);
    Ok((
        pipeline_layout,
        pipelines[0],
        pipelines[1],
        pipelines[2],
        pipelines[3],
    ))
}

/// Depth-test-disabled VFX overlay pipelines for compositing Niagara particles over the RTX frame
/// inside `ui_overlay_render_pass` (reusing `scene_pipeline_layout` and `SCENE_WGSL`).
pub(crate) unsafe fn create_vfx_overlay_pipelines(
    device: &ash::Device,
    overlay_render_pass: vk::RenderPass,
    pipeline_layout: vk::PipelineLayout,
    pipeline_cache: vk::PipelineCache,
) -> Result<(vk::Pipeline, vk::Pipeline)> {
    let vs_spv = compile_wgsl_to_spirv(SCENE_WGSL, "vs_main", naga::ShaderStage::Vertex)?;
    let fs_spv = compile_wgsl_to_spirv(SCENE_WGSL, "fs_main", naga::ShaderStage::Fragment)?;
    let vs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vs_spv), None)?;
    let fs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&fs_spv), None)?;
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vs_mod)
            .name(c"vs_main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fs_mod)
            .name(c"fs_main"),
    ];
    let binding = [vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(std::mem::size_of::<Vertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX)];
    let attrs = [
        vk::VertexInputAttributeDescription::default()
            .location(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(1)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(12),
        vk::VertexInputAttributeDescription::default()
            .location(2)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(24),
        vk::VertexInputAttributeDescription::default()
            .location(3)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(32),
    ];
    let v_in = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&binding)
        .vertex_attribute_descriptions(&attrs);
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let vp = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let ms = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let rast = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let depth_disabled = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(false)
        .depth_write_enable(false);
    let alpha_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ZERO)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let add_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let cb_alpha = vk::PipelineColorBlendStateCreateInfo::default().attachments(&alpha_att);
    let cb_add = vk::PipelineColorBlendStateCreateInfo::default().attachments(&add_att);
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);
    let info_alpha = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&v_in)
        .input_assembly_state(&ia)
        .viewport_state(&vp)
        .rasterization_state(&rast)
        .multisample_state(&ms)
        .depth_stencil_state(&depth_disabled)
        .color_blend_state(&cb_alpha)
        .dynamic_state(&ds)
        .layout(pipeline_layout)
        .render_pass(overlay_render_pass);
    let info_add = info_alpha.color_blend_state(&cb_add);
    let pipelines = device
        .create_graphics_pipelines(pipeline_cache, &[info_alpha, info_add], None)
        .map_err(|(_, e)| anyhow::anyhow!("RTX VFX overlay pipeline creation failed: {:?}", e))?;
    device.destroy_shader_module(vs_mod, None);
    device.destroy_shader_module(fs_mod, None);
    Ok((pipelines[0], pipelines[1]))
}

/// Mandato 45 WS01: Adaptive Vertex-Only Depth Prepass + 100% Hardware Early-Z Opaque PBR Pipeline!
/// - `hdr_depth_prepass`: Vertex-only (no fragment shader, zero color writes, `LESS`), fills Hi-Z depth buffer cleanly.
/// - `hdr_fill_early_z`: Strips all `/*EARLY_Z_DISCARD*/ discard;` statements from `SCENE_WGSL` so SPIR-V emits ZERO
///   `OpDemoteToHelperInvocation`/`OpKill` instructions, unlocking 100% NVIDIA Hardware Early-Z + Hi-Z (`LESS_OR_EQUAL`, no ROP blend)!
pub(crate) unsafe fn create_depth_prepass_and_early_z_pipelines(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    desc_layout: vk::DescriptorSetLayout,
    gpu_inst_desc_layout: Option<vk::DescriptorSetLayout>,
    pipeline_cache: vk::PipelineCache,
) -> Result<(vk::PipelineLayout, vk::Pipeline, vk::Pipeline)> {
    let source = SCENE_WGSL
        .replace("const HDR_TARGET: bool = false;", "const HDR_TARGET: bool = true;")
        .replace("/*EARLY_Z_DISCARD*/ discard;", "{}");
    let vs_spv = compile_wgsl_to_spirv(&source, "vs_main", naga::ShaderStage::Vertex)?;
    let fs_spv = compile_wgsl_to_spirv(&source, "fs_hdr", naga::ShaderStage::Fragment)?;
    let vs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vs_spv), None)?;
    let fs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&fs_spv), None)?;

    let vs_stage = vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::VERTEX)
        .module(vs_mod)
        .name(c"vs_main");
    let stages_depth = [vs_stage];
    let stages_early_z = [
        vs_stage,
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fs_mod)
            .name(c"fs_hdr"),
    ];

    let binding = [vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(std::mem::size_of::<Vertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX)];
    let attrs = [
        vk::VertexInputAttributeDescription::default()
            .location(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(1)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(12),
        vk::VertexInputAttributeDescription::default()
            .location(2)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(24),
        vk::VertexInputAttributeDescription::default()
            .location(3)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(32),
    ];
    let v_in = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&binding)
        .vertex_attribute_descriptions(&attrs);
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let vp = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let ms = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let rast = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);

    let depth_pre = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(vk::CompareOp::LESS);
    let depth_ez = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);

    let no_write = vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(false)
        .color_write_mask(vk::ColorComponentFlags::empty());
    let opaque_write = vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(false)
        .color_write_mask(vk::ColorComponentFlags::RGBA);
    let blend_pre = [no_write; 5];
    let blend_ez = [opaque_write; 5];
    let cb_pre = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_pre);
    let cb_ez = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_ez);

    let pc_range = [vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
        .offset(0)
        .size(std::mem::size_of::<ObjectPush>() as u32)];
    let mut layouts = vec![desc_layout];
    if let Some(inst_layout) = gpu_inst_desc_layout {
        layouts.push(inst_layout);
    }
    let pipeline_layout = device.create_pipeline_layout(
        &vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&layouts)
            .push_constant_ranges(&pc_range),
        None,
    )?;

    let info_pre = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages_depth)
        .vertex_input_state(&v_in)
        .input_assembly_state(&ia)
        .viewport_state(&vp)
        .rasterization_state(&rast)
        .multisample_state(&ms)
        .depth_stencil_state(&depth_pre)
        .color_blend_state(&cb_pre)
        .dynamic_state(&ds)
        .layout(pipeline_layout)
        .render_pass(render_pass);
    let info_ez = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages_early_z)
        .vertex_input_state(&v_in)
        .input_assembly_state(&ia)
        .viewport_state(&vp)
        .rasterization_state(&rast)
        .multisample_state(&ms)
        .depth_stencil_state(&depth_ez)
        .color_blend_state(&cb_ez)
        .dynamic_state(&ds)
        .layout(pipeline_layout)
        .render_pass(render_pass);

    let res = device.create_graphics_pipelines(pipeline_cache, &[info_pre, info_ez], None);
    device.destroy_shader_module(vs_mod, None);
    device.destroy_shader_module(fs_mod, None);
    let pipelines = match res {
        Ok(pipelines) => pipelines,
        Err((partial, e)) => {
            for handle in partial {
                if handle != vk::Pipeline::null() {
                    device.destroy_pipeline(handle, None);
                }
            }
            device.destroy_pipeline_layout(pipeline_layout, None);
            return Err(anyhow::anyhow!(
                "Early-Z / Depth prepass pipeline creation failed: {:?}",
                e
            ));
        }
    };
    Ok((pipeline_layout, pipelines[0], pipelines[1]))
}

pub(crate) unsafe fn create_sky_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    desc_layout: vk::DescriptorSetLayout,
    pipeline_cache: vk::PipelineCache,
    hdr: bool,
) -> Result<(vk::PipelineLayout, vk::Pipeline)> {
    let source = SKY_WGSL.replace("const HDR_TARGET: bool = false;", if hdr {
        "const HDR_TARGET: bool = true;"
    } else {
        "const HDR_TARGET: bool = false;"
    });
    create_fullscreen_pipeline(
        device,
        render_pass,
        desc_layout,
        pipeline_cache,
        &source,
        c"vs_sky",
        if hdr {c"fs_sky_hdr"} else {c"fs_sky"},
        64,
        if hdr {5} else {1},
        None,
    )
}

pub(crate) unsafe fn create_fullscreen_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    desc_layout: vk::DescriptorSetLayout,
    pipeline_cache: vk::PipelineCache,
    wgsl: &str,
    vs_name: &std::ffi::CStr,
    fs_name: &std::ffi::CStr,
    push_bytes: u32,
    attachments: usize,
    previous_vertex_stride: Option<u32>,
) -> Result<(vk::PipelineLayout, vk::Pipeline)> {
    let vs_spv = compile_wgsl_to_spirv(wgsl, vs_name.to_str()?, naga::ShaderStage::Vertex)?;
    let fs_spv = compile_wgsl_to_spirv(wgsl, fs_name.to_str()?, naga::ShaderStage::Fragment)?;
    let vs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vs_spv), None)?;
    let fs_mod = match device
        .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&fs_spv), None)
    {
        Ok(module) => module,
        Err(error) => {
            device.destroy_shader_module(vs_mod, None);
            return Err(error.into());
        }
    };

    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vs_mod)
            .name(vs_name),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fs_mod)
            .name(fs_name),
    ];
    let stride = std::mem::size_of::<Vertex>() as u32;
    let bindings = [
        vk::VertexInputBindingDescription::default()
            .binding(0)
            .stride(stride),
        vk::VertexInputBindingDescription::default()
            .binding(1)
            .stride(previous_vertex_stride.unwrap_or(stride)),
    ];
    let attributes = [0, 1].map(|i| {
        vk::VertexInputAttributeDescription::default()
            .binding(i)
            .location(i)
            .format(vk::Format::R32G32B32_SFLOAT)
    });
    let mut v_in = vk::PipelineVertexInputStateCreateInfo::default();
    if previous_vertex_stride.is_some() {
        v_in = v_in
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attributes);
    }
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let vp = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let rast = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .line_width(1.0);
    let ms = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(false)
        .depth_write_enable(false);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(false)
        .color_write_mask(vk::ColorComponentFlags::RGBA); 5];
    let cb =
        vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att[..attachments]);
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);

    let pc_range = [vk::PushConstantRange::default()
        .stage_flags(if previous_vertex_stride.is_some() {
            vk::ShaderStageFlags::VERTEX
        } else {
            vk::ShaderStageFlags::FRAGMENT
        })
        .offset(0)
        .size(push_bytes)];
    let layouts = [desc_layout];
    let layout = match device.create_pipeline_layout(
        &vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&layouts)
            .push_constant_ranges(&pc_range),
        None,
    ) {
        Ok(layout) => layout,
        Err(error) => {
            device.destroy_shader_module(vs_mod, None);
            device.destroy_shader_module(fs_mod, None);
            return Err(error.into());
        }
    };
    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&v_in)
        .input_assembly_state(&ia)
        .viewport_state(&vp)
        .rasterization_state(&rast)
        .multisample_state(&ms)
        .depth_stencil_state(&depth)
        .color_blend_state(&cb)
        .dynamic_state(&ds)
        .layout(layout)
        .render_pass(render_pass);
    let result = device.create_graphics_pipelines(pipeline_cache, &[info], None);
    device.destroy_shader_module(vs_mod, None);
    device.destroy_shader_module(fs_mod, None);
    match result {
        Ok(handles) => Ok((layout, handles[0])),
        Err((handles, error)) => {
            for handle in handles {
                device.destroy_pipeline(handle, None);
            }
            device.destroy_pipeline_layout(layout, None);
            Err(error.into())
        }
    }
}

pub(crate) unsafe fn create_ui_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    desc_layout: vk::DescriptorSetLayout,
    pipeline_cache: vk::PipelineCache,
) -> Result<(vk::PipelineLayout, vk::Pipeline)> {
    let vs_spv = compile_wgsl_to_spirv(EGUI_WGSL, "vs_ui", naga::ShaderStage::Vertex)?;
    let fs_spv = compile_wgsl_to_spirv(EGUI_WGSL, "fs_ui", naga::ShaderStage::Fragment)?;
    let vs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vs_spv), None)?;
    let fs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&fs_spv), None)?;

    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vs_mod)
            .name(c"vs_ui"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fs_mod)
            .name(c"fs_ui"),
    ];

    let binding = [vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(std::mem::size_of::<UiVertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX)];
    let attrs = [
        vk::VertexInputAttributeDescription::default()
            .location(0)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(1)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(8),
        vk::VertexInputAttributeDescription::default()
            .location(2)
            .format(vk::Format::R8G8B8A8_UNORM)
            .offset(16),
    ];
    let v_in = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&binding)
        .vertex_attribute_descriptions(&attrs);
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let vp = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let rast = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .line_width(1.0);
    let ms = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(false)
        .depth_write_enable(false);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::ONE)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_DST_ALPHA)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);

    let pc_range = [vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::VERTEX)
        .offset(0)
        .size(8)];
    let layouts = [desc_layout];
    let layout = device.create_pipeline_layout(
        &vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&layouts)
            .push_constant_ranges(&pc_range),
        None,
    )?;

    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&v_in)
        .input_assembly_state(&ia)
        .viewport_state(&vp)
        .rasterization_state(&rast)
        .multisample_state(&ms)
        .depth_stencil_state(&depth)
        .color_blend_state(&cb)
        .dynamic_state(&ds)
        .layout(layout)
        .render_pass(render_pass);

    let pipeline = device
        .create_graphics_pipelines(pipeline_cache, &[info], None)
        .map_err(|(_, e)| anyhow::anyhow!("UI pipeline creation failed: {:?}", e))?[0];

    device.destroy_shader_module(vs_mod, None);
    device.destroy_shader_module(fs_mod, None);
    Ok((layout, pipeline))
}

pub(crate) unsafe fn create_shadow_resources(
    instance: &ash::Instance,
    pd: vk::PhysicalDevice,
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    scene_layout: vk::DescriptorSetLayout,
) -> Result<ShadowResourceBundle> {
    let image = device.create_image(
        &vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(vk::Format::D32_SFLOAT)
            .extent(vk::Extent3D {
                width: SHADOW_MAP_SIZE,
                height: SHADOW_MAP_SIZE,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED),
        None,
    )?;
    let req = device.get_image_memory_requirements(image);
    let mem_type = find_memory_type(
        instance,
        pd,
        req.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    )?;
    let memory = device.allocate_memory(
        &vk::MemoryAllocateInfo::default()
            .allocation_size(req.size)
            .memory_type_index(mem_type),
        None,
    )?;
    device.bind_image_memory(image, memory, 0)?;

    let view = device.create_image_view(
        &vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(vk::Format::D32_SFLOAT)
            .subresource_range(
                vk::ImageSubresourceRange::default()
                    .aspect_mask(vk::ImageAspectFlags::DEPTH)
                    .level_count(1)
                    .layer_count(1),
            ),
        None,
    )?;

    let sampler = device.create_sampler(
        &vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_BORDER)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_BORDER)
            .border_color(vk::BorderColor::FLOAT_OPAQUE_WHITE)
            .compare_enable(true)
            .compare_op(vk::CompareOp::LESS_OR_EQUAL),
        None,
    )?;

    let depth_att = [vk::AttachmentDescription::default()
        .format(vk::Format::D32_SFLOAT)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let depth_ref = vk::AttachmentReference::default()
        .attachment(0)
        .layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL);
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .depth_stencil_attachment(&depth_ref)];
    let deps = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .dst_stage_mask(
                vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                    | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
            )
            .src_access_mask(vk::AccessFlags::SHADER_READ)
            .dst_access_mask(
                vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                    | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            ),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(
                vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS
                    | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
            )
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ),
    ];
    let render_pass = device.create_render_pass(
        &vk::RenderPassCreateInfo::default()
            .attachments(&depth_att)
            .subpasses(&subpass)
            .dependencies(&deps),
        None,
    )?;
    // Compatible with the initialization pass and its framebuffer and pipelines.
    let retained_depth = [depth_att[0]
        .load_op(vk::AttachmentLoadOp::LOAD)
        .initial_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let retained_render_pass = device.create_render_pass(
        &vk::RenderPassCreateInfo::default()
            .attachments(&retained_depth)
            .subpasses(&subpass)
            .dependencies(&deps),
        None,
    )?;

    let atts = [view];
    let framebuffer = device.create_framebuffer(
        &vk::FramebufferCreateInfo::default()
            .render_pass(render_pass)
            .attachments(&atts)
            .width(SHADOW_MAP_SIZE)
            .height(SHADOW_MAP_SIZE)
            .layers(1),
        None,
    )?;

    let vs_spv = compile_wgsl_to_spirv(SHADOW_WGSL, "vs_shadow", naga::ShaderStage::Vertex)?;
    let vs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vs_spv), None)?;
    let stages = [vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::VERTEX)
        .module(vs_mod)
        .name(c"vs_shadow")];
    let masked_vs_spv =
        compile_wgsl_to_spirv(SHADOW_WGSL, "vs_shadow_masked", naga::ShaderStage::Vertex)?;
    let masked_fs_spv =
        compile_wgsl_to_spirv(SHADOW_WGSL, "fs_shadow_masked", naga::ShaderStage::Fragment)?;
    let masked_vs = device.create_shader_module(
        &vk::ShaderModuleCreateInfo::default().code(&masked_vs_spv),
        None,
    )?;
    let masked_fs = device.create_shader_module(
        &vk::ShaderModuleCreateInfo::default().code(&masked_fs_spv),
        None,
    )?;
    let masked_stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(masked_vs)
            .name(c"vs_shadow_masked"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(masked_fs)
            .name(c"fs_shadow_masked"),
    ];
    let color_blend = vk::PipelineColorBlendStateCreateInfo::default();
    let binding = [vk::VertexInputBindingDescription::default()
        .binding(0)
        .stride(std::mem::size_of::<Vertex>() as u32)
        .input_rate(vk::VertexInputRate::VERTEX)];
    let attrs = [
        vk::VertexInputAttributeDescription::default()
            .location(0)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(0),
        vk::VertexInputAttributeDescription::default()
            .location(1)
            .format(vk::Format::R32G32B32_SFLOAT)
            .offset(12),
        vk::VertexInputAttributeDescription::default()
            .location(2)
            .format(vk::Format::R32G32_SFLOAT)
            .offset(24),
        vk::VertexInputAttributeDescription::default()
            .location(3)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .offset(32),
    ];
    let v_in = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&binding)
        .vertex_attribute_descriptions(&attrs);
    let ia = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let vp = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let rast = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .depth_bias_enable(true)
        .depth_bias_constant_factor(1.25)
        .depth_bias_slope_factor(1.75)
        .line_width(1.0);
    let ms = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);

    let pc_range = [vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
        .offset(0)
        .size(std::mem::size_of::<ShadowPush>() as u32)];
    let set_layouts = [scene_layout];
    let pipeline_layout = device.create_pipeline_layout(
        &vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&set_layouts)
            .push_constant_ranges(&pc_range),
        None,
    )?;
    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&v_in)
        .input_assembly_state(&ia)
        .viewport_state(&vp)
        .rasterization_state(&rast)
        .multisample_state(&ms)
        .depth_stencil_state(&depth)
        .dynamic_state(&ds)
        .layout(pipeline_layout)
        .render_pass(render_pass);
    let masked_info = info.stages(&masked_stages).color_blend_state(&color_blend);
    let result = device.create_graphics_pipelines(pipeline_cache, &[info, masked_info], None);
    device.destroy_shader_module(vs_mod, None);
    device.destroy_shader_module(masked_vs, None);
    device.destroy_shader_module(masked_fs, None);
    let pipelines = result.map_err(|(partial, error)| {
        for pipeline in partial
            .into_iter()
            .filter(|pipeline| *pipeline != vk::Pipeline::null())
        {
            device.destroy_pipeline(pipeline, None);
        }
        anyhow::anyhow!("Shadow pipeline creation failed: {error:?}")
    })?;
    Ok((
        image,
        memory,
        view,
        sampler,
        render_pass,
        retained_render_pass,
        framebuffer,
        pipeline_layout,
        pipelines[0],
        pipelines[1],
    ))
}
