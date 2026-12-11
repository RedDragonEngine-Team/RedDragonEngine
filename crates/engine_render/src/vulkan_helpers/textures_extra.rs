use super::{create_buffer, destroy_buffer, find_memory_type, upload_to_buffer};
use crate::shaders::{compile_wgsl_to_spirv, PRERENDERED_WGSL};
use anyhow::Result;
use ash::vk;

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn create_rgba_texture(
    instance: &ash::Instance,
    pd: vk::PhysicalDevice,
    device: &ash::Device,
    command_pool: vk::CommandPool,
    queue: vk::Queue,
    w: u32,
    h: u32,
    pixels: &[u8],
) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView)> {
    create_rgba_texture_with_format(
        instance,
        pd,
        device,
        command_pool,
        queue,
        w,
        h,
        pixels,
        vk::Format::R8G8B8A8_UNORM,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn create_rgba_texture_with_format(
    instance: &ash::Instance,
    pd: vk::PhysicalDevice,
    device: &ash::Device,
    command_pool: vk::CommandPool,
    queue: vk::Queue,
    w: u32,
    h: u32,
    pixels: &[u8],
    format: vk::Format,
) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView)> {
    let staging = create_buffer(
        instance,
        pd,
        device,
        pixels.len() as vk::DeviceSize,
        vk::BufferUsageFlags::TRANSFER_SRC,
    )?;
    upload_to_buffer(device, &staging, pixels)?;

    let mip_levels = if w > 1 || h > 1 {
        (w.max(h) as f32).log2().floor() as u32 + 1
    } else {
        1
    };

    let image = device.create_image(
        &vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D {
                width: w,
                height: h,
                depth: 1,
            })
            .mip_levels(mip_levels)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(
                vk::ImageUsageFlags::TRANSFER_SRC
                    | vk::ImageUsageFlags::TRANSFER_DST
                    | vk::ImageUsageFlags::SAMPLED,
            ),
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

    let cmd = device.allocate_command_buffers(
        &vk::CommandBufferAllocateInfo::default()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1),
    )?[0];
    device.begin_command_buffer(
        cmd,
        &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
    )?;
    let sub_all = vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .base_mip_level(0)
        .level_count(mip_levels)
        .layer_count(1);
    let to_dst = vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::UNDEFINED)
        .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
        .image(image)
        .subresource_range(sub_all)
        .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
    device.cmd_pipeline_barrier(
        cmd,
        vk::PipelineStageFlags::TOP_OF_PIPE,
        vk::PipelineStageFlags::TRANSFER,
        vk::DependencyFlags::empty(),
        &[],
        &[],
        &[to_dst],
    );
    let copy = vk::BufferImageCopy::default()
        .image_subresource(
            vk::ImageSubresourceLayers::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR)
                .mip_level(0)
                .layer_count(1),
        )
        .image_extent(vk::Extent3D {
            width: w,
            height: h,
            depth: 1,
        });
    device.cmd_copy_buffer_to_image(
        cmd,
        staging.buffer,
        image,
        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
        &[copy],
    );

    // Generate full GPU mipmap chain via linear vkCmdBlitImage (crisp distant textures, zero shimmering!)
    let mut mip_w = w as i32;
    let mut mip_h = h as i32;
    for i in 1..mip_levels {
        let prev_sub = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .base_mip_level(i - 1)
            .level_count(1)
            .layer_count(1);
        let to_src = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .image(image)
            .subresource_range(prev_sub)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[to_src],
        );
        let next_w = (mip_w / 2).max(1);
        let next_h = (mip_h / 2).max(1);
        let blit = vk::ImageBlit::default()
            .src_offsets([
                vk::Offset3D { x: 0, y: 0, z: 0 },
                vk::Offset3D {
                    x: mip_w,
                    y: mip_h,
                    z: 1,
                },
            ])
            .src_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .mip_level(i - 1)
                    .layer_count(1),
            )
            .dst_offsets([
                vk::Offset3D { x: 0, y: 0, z: 0 },
                vk::Offset3D {
                    x: next_w,
                    y: next_h,
                    z: 1,
                },
            ])
            .dst_subresource(
                vk::ImageSubresourceLayers::default()
                    .aspect_mask(vk::ImageAspectFlags::COLOR)
                    .mip_level(i)
                    .layer_count(1),
            );
        device.cmd_blit_image(
            cmd,
            image,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[blit],
            vk::Filter::LINEAR,
        );
        let to_shader = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .image(image)
            .subresource_range(prev_sub)
            .src_access_mask(vk::AccessFlags::TRANSFER_READ)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[to_shader],
        );
        mip_w = next_w;
        mip_h = next_h;
    }

    let last_sub = vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .base_mip_level(mip_levels - 1)
        .level_count(1)
        .layer_count(1);
    let to_shader = vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
        .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
        .image(image)
        .subresource_range(last_sub)
        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
        .dst_access_mask(vk::AccessFlags::SHADER_READ);
    device.cmd_pipeline_barrier(
        cmd,
        vk::PipelineStageFlags::TRANSFER,
        vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::COMPUTE_SHADER,
        vk::DependencyFlags::empty(),
        &[],
        &[],
        &[to_shader],
    );
    device.end_command_buffer(cmd)?;
    let cmds = [cmd];
    device.queue_submit(
        queue,
        &[vk::SubmitInfo::default().command_buffers(&cmds)],
        vk::Fence::null(),
    )?;
    device.queue_wait_idle(queue)?;
    device.free_command_buffers(command_pool, &[cmd]);
    destroy_buffer(device, staging);

    let view = device.create_image_view(
        &vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(sub_all),
        None,
    )?;
    Ok((image, memory, view))
}

pub(crate) unsafe fn create_prerendered_pipeline(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    desc_layout: vk::DescriptorSetLayout,
    pipeline_cache: vk::PipelineCache,
) -> Result<(vk::PipelineLayout, vk::Pipeline)> {
    let vs_spv = compile_wgsl_to_spirv(
        PRERENDERED_WGSL,
        "vs_prerendered",
        naga::ShaderStage::Vertex,
    )?;
    let fs_spv = compile_wgsl_to_spirv(
        PRERENDERED_WGSL,
        "fs_prerendered",
        naga::ShaderStage::Fragment,
    )?;
    let vs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vs_spv), None)?;
    let fs_mod =
        device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&fs_spv), None)?;

    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vs_mod)
            .name(c"vs_prerendered"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fs_mod)
            .name(c"fs_prerendered"),
    ];
    let v_in = vk::PipelineVertexInputStateCreateInfo::default();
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
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(vk::CompareOp::ALWAYS);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(false)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let cb = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let ds = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);

    let layouts = [desc_layout];
    let layout = device.create_pipeline_layout(
        &vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts),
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
        .map_err(|(_, e)| anyhow::anyhow!("Prerendered pipeline creation failed: {:?}", e))?[0];
    device.destroy_shader_module(vs_mod, None);
    device.destroy_shader_module(fs_mod, None);
    Ok((layout, pipeline))
}

/// Generate a procedural mansion hallway plate and a matching depth mask for the foreground pillar.
pub(crate) fn generate_demo_prerendered_mansion_plates(w: u32, h: u32) -> (Vec<u8>, Vec<u8>) {
    let mut color = vec![0u8; (w * h * 4) as usize];
    let mut depth = vec![255u8; (w * h * 4) as usize];
    for y in 0..h {
        let v = y as f32 / h as f32;
        for x in 0..w {
            let u = x as f32 / w as f32;
            let idx = ((y * w + x) * 4) as usize;
            // Atmospheric Gothic hallway gradient + warm candlelight vignette
            let vig = 1.0 - ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt() * 1.1;
            let floor = v > 0.58;
            let mut r = if floor { 46.0 } else { 32.0 } * vig.max(0.25);
            let mut g = if floor { 34.0 } else { 28.0 } * vig.max(0.25);
            let mut b = if floor { 28.0 } else { 40.0 } * vig.max(0.25);
            let mut z = 250u8; // far background (behind 3D actors)

            // Foreground gothic pillar on the left (u in 0.14..0.24) -> low Z value so 3D actors walk BEHIND it!
            if u > 0.14 && u < 0.24 && v > 0.12 {
                r = 58.0;
                g = 52.0;
                b = 48.0;
                z = 110u8; // close foreground depth occlusion mask!
            }
            color[idx] = r as u8;
            color[idx + 1] = g as u8;
            color[idx + 2] = b as u8;
            color[idx + 3] = 255;

            depth[idx] = z;
            depth[idx + 1] = z;
            depth[idx + 2] = z;
            depth[idx + 3] = 255;
        }
    }
    (color, depth)
}
