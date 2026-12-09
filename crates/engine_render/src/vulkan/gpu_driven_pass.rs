//! Live Vulkan 1.3 Compute Frustum Culling & Indirect Draw Pipeline (`GpuDrivenVulkanPass`, Mandato 11B §1).
//!
//! Actually executes `GPU_CULL_COMPACT_WGSL` (`cs_cull_compact`) on the GPU inside `VulkanRenderer::render_frame`:
//! - Persistent `GpuInstanceRecord` SSBO + `GpuCullUniforms` UBO + `VkDrawIndexedIndirectCommand` SSBO/IndirectBuffer
//! - Real `vkCmdDispatch` + `COMPUTE_SHADER -> DRAW_INDIRECT | VERTEX_SHADER` pipeline barrier
//! - Real `vkCmdDrawIndexedIndirect` submission with hardware fallback if compute/indirect is unavailable

use crate::gpu_driven::{DrawIndexedIndirectCmd, GpuCullUniforms, GpuInstanceRecord, GPU_CULL_COMPACT_WGSL};
use crate::vulkan_helpers::{create_buffer, destroy_buffer, upload_to_buffer};
use crate::vulkan_renderer::GpuBuffer;
use anyhow::Result;
use ash::vk;

pub const INITIAL_GPU_INSTANCES: usize = 16_384;
pub const INITIAL_INDIRECT_COMMANDS: usize = 4_096;
/// Backwards-compatible aliases (buffers now grow dynamically on demand — zero dropped objects!).
pub const MAX_GPU_INSTANCES: usize = INITIAL_GPU_INSTANCES;
pub const MAX_INDIRECT_COMMANDS: usize = INITIAL_INDIRECT_COMMANDS;

/// Exact CPU reference matching `GPU_CULL_COMPACT_WGSL` (`cs_cull_compact`) for GPU vs CPU culling parity validation (Mandato 11C §4).
pub fn cpu_frustum_visible_count(
    frustum_planes: [[f32; 4]; 6],
    instances: &[GpuInstanceRecord],
) -> u32 {
    let mut visible = 0u32;
    'inst: for inst in instances {
        if (inst.flags & 1) == 0 {
            continue;
        }
        let c = [inst.bound_sphere[0], inst.bound_sphere[1], inst.bound_sphere[2]];
        let r = inst.bound_sphere[3];
        for pl in &frustum_planes {
            let dist = pl[0] * c[0] + pl[1] * c[1] + pl[2] * c[2] + pl[3] + r;
            if dist < 0.0 {
                continue 'inst;
            }
        }
        visible += 1;
    }
    visible
}

/// Live Vulkan compute-cull & indirect-draw pass owned by `VulkanRenderer`.
pub struct GpuDrivenVulkanPass {
    pub enabled: bool,
    pub multi_draw_indirect_supported: bool,
    desc_layout: vk::DescriptorSetLayout,
    desc_pool: vk::DescriptorPool,
    desc_set: vk::DescriptorSet,
    pipeline_layout: vk::PipelineLayout,
    compute_pipeline: vk::Pipeline,
    cull_ubo: GpuBuffer,
    instance_ssbo: GpuBuffer,
    pub(crate) indirect_cmd_ssbo: GpuBuffer,
    visible_indices_ssbo: GpuBuffer,
    pub instance_capacity: usize,
    pub indirect_cmd_capacity: usize,
    pub buffer_resizes: u64,
    last_uploaded_instance_hash: u64,
    pub last_dispatched_instances: u32,
    pub last_indirect_cmds: u32,
    pub last_gpu_visible_instances: u32,
    pub last_cpu_visible_instances: u32,
    pub last_state_binds: u32,
    pub total_dispatches: u64,
    pub total_indirect_draws: u64,
}

impl GpuDrivenVulkanPass {
    pub unsafe fn new(
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        pipeline_cache: vk::PipelineCache,
    ) -> Result<Self> {
        let feats = instance.get_physical_device_features(physical_device);
        let multi_draw_indirect_supported = feats.multi_draw_indirect == vk::TRUE;

        let spv = crate::shaders::compile_wgsl_to_spirv(
            GPU_CULL_COMPACT_WGSL,
            "cs_cull_compact",
            naga::ShaderStage::Compute,
        )?;
        let sm = device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&spv), None)?;

        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];
        let desc_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        )?;
        let pool_sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(2),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(6),
        ];
        let desc_pool = device.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(2)
                .pool_sizes(&pool_sizes),
            None,
        )?;
        let desc_set = device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(desc_pool)
                .set_layouts(&[desc_layout]),
        )?[0];

        let pipeline_layout = device.create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default().set_layouts(&[desc_layout]),
            None,
        )?;
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(sm)
            .name(c"cs_cull_compact");
        let compute_pipeline = device
            .create_compute_pipelines(
                pipeline_cache,
                &[vk::ComputePipelineCreateInfo::default()
                    .stage(stage)
                    .layout(pipeline_layout)],
                None,
            )
            .map_err(|(_, e)| anyhow::anyhow!("Failed to create GPU cull compute pipeline: {:?}", e))?[0];
        device.destroy_shader_module(sm, None);

        let cull_ubo = create_buffer(
            instance,
            physical_device,
            device,
            std::mem::size_of::<GpuCullUniforms>() as vk::DeviceSize,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
        )?;
        let instance_capacity = INITIAL_GPU_INSTANCES;
        let indirect_cmd_capacity = INITIAL_INDIRECT_COMMANDS;
        let instance_ssbo = create_buffer(
            instance,
            physical_device,
            device,
            (instance_capacity * std::mem::size_of::<GpuInstanceRecord>()) as vk::DeviceSize,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?;
        let indirect_cmd_ssbo = create_buffer(
            instance,
            physical_device,
            device,
            (indirect_cmd_capacity * std::mem::size_of::<DrawIndexedIndirectCmd>()) as vk::DeviceSize,
            vk::BufferUsageFlags::STORAGE_BUFFER
                | vk::BufferUsageFlags::INDIRECT_BUFFER
                | vk::BufferUsageFlags::TRANSFER_DST,
        )?;
        let visible_indices_ssbo = create_buffer(
            instance,
            physical_device,
            device,
            (instance_capacity * std::mem::size_of::<u32>()) as vk::DeviceSize,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?;

        let b0 = [vk::DescriptorBufferInfo::default()
            .buffer(cull_ubo.buffer)
            .offset(0)
            .range(cull_ubo.size)];
        let b1 = [vk::DescriptorBufferInfo::default()
            .buffer(instance_ssbo.buffer)
            .offset(0)
            .range(instance_ssbo.size)];
        let b2 = [vk::DescriptorBufferInfo::default()
            .buffer(indirect_cmd_ssbo.buffer)
            .offset(0)
            .range(indirect_cmd_ssbo.size)];
        let b3 = [vk::DescriptorBufferInfo::default()
            .buffer(visible_indices_ssbo.buffer)
            .offset(0)
            .range(visible_indices_ssbo.size)];
        device.update_descriptor_sets(
            &[
                vk::WriteDescriptorSet::default()
                    .dst_set(desc_set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&b0),
                vk::WriteDescriptorSet::default()
                    .dst_set(desc_set)
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&b1),
                vk::WriteDescriptorSet::default()
                    .dst_set(desc_set)
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&b2),
                vk::WriteDescriptorSet::default()
                    .dst_set(desc_set)
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&b3),
            ],
            &[],
        );

        Ok(Self {
            enabled: true,
            multi_draw_indirect_supported,
            desc_layout,
            desc_pool,
            desc_set,
            pipeline_layout,
            compute_pipeline,
            cull_ubo,
            instance_ssbo,
            indirect_cmd_ssbo,
            visible_indices_ssbo,
            instance_capacity,
            indirect_cmd_capacity,
            buffer_resizes: 0,
            last_uploaded_instance_hash: 0,
            last_dispatched_instances: 0,
            last_indirect_cmds: 0,
            last_gpu_visible_instances: 0,
            last_cpu_visible_instances: 0,
            last_state_binds: 0,
            total_dispatches: 0,
            total_indirect_draws: 0,
        })
    }

    /// Dynamically grows GPU SSBOs whenever a scene exceeds current capacity (Mandato 11C §2 — zero dropped objects!).
    pub unsafe fn ensure_capacity(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        needed_instances: usize,
        needed_cmds: usize,
    ) -> Result<()> {
        let grow_inst = needed_instances > self.instance_capacity;
        let grow_cmds = needed_cmds > self.indirect_cmd_capacity;
        if !grow_inst && !grow_cmds {
            return Ok(());
        }
        let _ = device.device_wait_idle();
        if grow_inst {
            let new_cap = needed_instances.next_power_of_two().max(INITIAL_GPU_INSTANCES);
            let old_inst = GpuBuffer { buffer: self.instance_ssbo.buffer, memory: self.instance_ssbo.memory, size: self.instance_ssbo.size };
            let old_vis = GpuBuffer { buffer: self.visible_indices_ssbo.buffer, memory: self.visible_indices_ssbo.memory, size: self.visible_indices_ssbo.size };
            self.instance_ssbo = create_buffer(
                instance,
                physical_device,
                device,
                (new_cap * std::mem::size_of::<GpuInstanceRecord>()) as vk::DeviceSize,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?;
            self.visible_indices_ssbo = create_buffer(
                instance,
                physical_device,
                device,
                (new_cap * std::mem::size_of::<u32>()) as vk::DeviceSize,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?;
            destroy_buffer(device, old_inst);
            destroy_buffer(device, old_vis);
            self.instance_capacity = new_cap;
            self.last_uploaded_instance_hash = 0;
        }
        if grow_cmds {
            let new_cmd_cap = needed_cmds.next_power_of_two().max(INITIAL_INDIRECT_COMMANDS);
            let old_cmd = GpuBuffer { buffer: self.indirect_cmd_ssbo.buffer, memory: self.indirect_cmd_ssbo.memory, size: self.indirect_cmd_ssbo.size };
            self.indirect_cmd_ssbo = create_buffer(
                instance,
                physical_device,
                device,
                (new_cmd_cap * std::mem::size_of::<DrawIndexedIndirectCmd>()) as vk::DeviceSize,
                vk::BufferUsageFlags::STORAGE_BUFFER
                    | vk::BufferUsageFlags::INDIRECT_BUFFER
                    | vk::BufferUsageFlags::TRANSFER_DST,
            )?;
            destroy_buffer(device, old_cmd);
            self.indirect_cmd_capacity = new_cmd_cap;
        }
        let b1 = [vk::DescriptorBufferInfo::default().buffer(self.instance_ssbo.buffer).offset(0).range(self.instance_ssbo.size)];
        let b2 = [vk::DescriptorBufferInfo::default().buffer(self.indirect_cmd_ssbo.buffer).offset(0).range(self.indirect_cmd_ssbo.size)];
        let b3 = [vk::DescriptorBufferInfo::default().buffer(self.visible_indices_ssbo.buffer).offset(0).range(self.visible_indices_ssbo.size)];
        device.update_descriptor_sets(
            &[
                vk::WriteDescriptorSet::default().dst_set(self.desc_set).dst_binding(1).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&b1),
                vk::WriteDescriptorSet::default().dst_set(self.desc_set).dst_binding(2).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&b2),
                vk::WriteDescriptorSet::default().dst_set(self.desc_set).dst_binding(3).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&b3),
            ],
            &[],
        );
        self.buffer_resizes += 1;
        Ok(())
    }

    /// Reads back the GPU-computed visible instance sum from the previous completed frame's `indirect_cmd_ssbo`.
    pub unsafe fn readback_visible_count(&mut self, device: &ash::Device) -> u32 {
        if self.last_indirect_cmds == 0 {
            return 0;
        }
        let n = (self.last_indirect_cmds as usize).min(self.indirect_cmd_capacity);
        let byte_len = (n * std::mem::size_of::<DrawIndexedIndirectCmd>()) as vk::DeviceSize;
        if let Ok(ptr) = device.map_memory(self.indirect_cmd_ssbo.memory, 0, byte_len, vk::MemoryMapFlags::empty()) {
            let slice = std::slice::from_raw_parts(ptr as *const DrawIndexedIndirectCmd, n);
            let sum: u32 = slice.iter().map(|c| c.instance_count).sum();
            device.unmap_memory(self.indirect_cmd_ssbo.memory);
            self.last_gpu_visible_instances = sum;
            sum
        } else {
            self.last_gpu_visible_instances
        }
    }

    /// Uploads incremental scene instances + indirect command templates, dynamically growing buffers if needed,
    /// dispatches `cs_cull_compact` on GPU, and inserts the `COMPUTE_SHADER -> DRAW_INDIRECT | VERTEX_SHADER` barrier.
    pub unsafe fn record_compute_cull(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        frustum_planes: [[f32; 4]; 6],
        cam_pos: [f32; 3],
        instances: &[GpuInstanceRecord],
        indirect_templates: &[DrawIndexedIndirectCmd],
    ) -> Result<()> {
        if !self.enabled || instances.is_empty() || indirect_templates.is_empty() {
            self.last_dispatched_instances = 0;
            self.last_indirect_cmds = 0;
            self.last_cpu_visible_instances = 0;
            return Ok(());
        }
        self.ensure_capacity(instance, physical_device, device, instances.len(), indirect_templates.len())?;
        let inst_count = instances.len();
        let cmd_count = indirect_templates.len();
        self.last_cpu_visible_instances = cpu_frustum_visible_count(frustum_planes, instances);

        // Incremental SSBO upload: hash instance buffer so static scenes avoid redundant memcpy every frame
        let inst_bytes: &[u8] = bytemuck::cast_slice(&instances[..inst_count]);
        let mut h: u64 = 0xcbf29ce484222325;
        for chunk in inst_bytes.chunks(64) {
            for &b in chunk.iter().take(8) {
                h ^= b as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
        }
        h ^= inst_count as u64;
        if h != self.last_uploaded_instance_hash {
            upload_to_buffer(device, &self.instance_ssbo, inst_bytes)?;
            self.last_uploaded_instance_hash = h;
        }

        // Reset indirect command templates (instance_count = 0) before GPU atomicAdd compaction
        let tmpl_bytes: &[u8] = bytemuck::cast_slice(&indirect_templates[..cmd_count]);
        upload_to_buffer(device, &self.indirect_cmd_ssbo, tmpl_bytes)?;

        let u = GpuCullUniforms {
            frustum_planes,
            cam_pos_hiz: [cam_pos[0], cam_pos[1], cam_pos[2], 0.0],
            instance_count: inst_count as u32,
            hiz_width: 0,
            hiz_height: 0,
            _pad: 0,
        };
        upload_to_buffer(device, &self.cull_ubo, bytemuck::bytes_of(&u))?;

        device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.compute_pipeline);
        device.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::COMPUTE,
            self.pipeline_layout,
            0,
            &[self.desc_set],
            &[],
        );
        let groups = ((inst_count as u32) + 63) / 64;
        device.cmd_dispatch(cmd, groups, 1, 1);

        // Compute -> Graphics/IndirectDraw synchronization barrier
        let mem_barrier = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(vk::AccessFlags::INDIRECT_COMMAND_READ | vk::AccessFlags::SHADER_READ);
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::PipelineStageFlags::DRAW_INDIRECT | vk::PipelineStageFlags::VERTEX_SHADER,
            vk::DependencyFlags::empty(),
            &[mem_barrier],
            &[],
            &[],
        );

        self.last_dispatched_instances = inst_count as u32;
        self.last_indirect_cmds = cmd_count as u32;
        self.total_dispatches = self.total_dispatches.wrapping_add(1);
        Ok(())
    }

    /// Issues a real `vkCmdDrawIndexedIndirect` for command slot `cmd_slot`.
    pub unsafe fn record_draw_indexed_indirect(
        &mut self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        cmd_slot: u32,
        draw_count: u32,
    ) {
        let stride = std::mem::size_of::<DrawIndexedIndirectCmd>() as u32;
        let offset = (cmd_slot as vk::DeviceSize) * (stride as vk::DeviceSize);
        device.cmd_draw_indexed_indirect(cmd, self.indirect_cmd_ssbo.buffer, offset, draw_count, stride);
        self.total_indirect_draws = self.total_indirect_draws.wrapping_add(draw_count as u64);
    }

    pub unsafe fn destroy(&mut self, device: &ash::Device) {
        destroy_buffer(device, GpuBuffer { buffer: self.cull_ubo.buffer, memory: self.cull_ubo.memory, size: self.cull_ubo.size });
        destroy_buffer(device, GpuBuffer { buffer: self.instance_ssbo.buffer, memory: self.instance_ssbo.memory, size: self.instance_ssbo.size });
        destroy_buffer(device, GpuBuffer { buffer: self.indirect_cmd_ssbo.buffer, memory: self.indirect_cmd_ssbo.memory, size: self.indirect_cmd_ssbo.size });
        destroy_buffer(device, GpuBuffer { buffer: self.visible_indices_ssbo.buffer, memory: self.visible_indices_ssbo.memory, size: self.visible_indices_ssbo.size });
        device.destroy_pipeline(self.compute_pipeline, None);
        device.destroy_pipeline_layout(self.pipeline_layout, None);
        device.destroy_descriptor_pool(self.desc_pool, None);
        device.destroy_descriptor_set_layout(self.desc_layout, None);
    }
}
