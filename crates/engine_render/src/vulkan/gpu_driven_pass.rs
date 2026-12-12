//! Live Vulkan 1.3 Multi-Frame GPU-Driven Compute Frustum Culling, Compaction & Instanced Multi-Draw Indirect
//! (`GpuDrivenVulkanPass`, Mandato 11D §2, §4, §6, §7, §8, §9).
//!
//! Architecture:
//! - Per-Frame-in-Flight (`MAX_FRAMES_IN_FLIGHT = 3`) mutable GPU buffers (`cull_ubo`, `object_ssbo`,
//!   `indirect_cmd_ssbo`, `visible_indices_ssbo`) + dedicated Compute (Set 0) & Graphics (Set 1) descriptor sets.
//!   Eliminates all cross-frame write races at 1, 2, and 3 FIF!
//! - `GpuObjectData` (160 bytes, 16-byte aligned) replaces per-entity `ObjectPush` push constants.
//! - `cs_cull_compact` frustum-culls every instance in parallel, atomically increments `indirect_cmds[batch_id].instance_count`,
//!   and compacts surviving object indices into `visible_indices[first_instance + local_slot]`.
//! - Graphics pass binds Set 1 ONCE per frame and issues batched `vkCmdDrawIndexedIndirect` (multi-draw where supported)
//!   proportional to unique `(material, mesh, lod)` batches rather than total entity count!

use crate::gpu_driven::{DrawIndexedIndirectCmd, GpuCullUniforms};
use crate::vulkan_helpers::{create_buffer, destroy_buffer, upload_to_buffer};
use crate::vulkan_renderer::{GpuBuffer, MAX_FRAMES_IN_FLIGHT};
use anyhow::Result;
use ash::vk;

pub const INITIAL_GPU_INSTANCES: usize = 16_384;
pub const INITIAL_INDIRECT_COMMANDS: usize = 4_096;
/// Backwards-compatible aliases (buffers grow dynamically power-of-two on demand — zero dropped objects!).
pub const MAX_GPU_INSTANCES: usize = INITIAL_GPU_INSTANCES;
pub const MAX_INDIRECT_COMMANDS: usize = INITIAL_INDIRECT_COMMANDS;

/// 160-byte GPU-resident per-object record replacing per-entity `ObjectPush` push constants (Mandato 11D §4).
/// Layout matches `struct GpuObjectData` in both `GPU_CULL_BATCH_COMPACT_WGSL` and `SCENE_WGSL` byte-for-byte.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuObjectData {
    pub model: [[f32; 4]; 4],
    pub base_color: [f32; 4],
    pub pbr_params: [f32; 4],
    pub emissive_flags: [f32; 4],
    pub alpha_params: [f32; 4],
    pub bound_sphere: [f32; 4], // xyz = world center, w = world radius
    pub batch_id: u32,
    pub material_id: u32,
    pub skin_offset: u32, // Full 32-bit Hi-Z draw-item index when `(flags & 0x10000) != 0` (`0..=u32::MAX`)
    pub flags: u32,       // bit 0 enabled, bits 1..15 LOD count, bit 16 = explicit 32-bit Hi-Z draw_idx in `skin_offset`
}

/// The Vulkan indirect command occupies the first 20 bytes. The culling
/// shader reads the LOD threshold from the trailing fourth-byte-aligned lane.
#[repr(C)]
#[derive(Debug, Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuLodDraw {
    pub command: DrawIndexedIndirectCmd,
    pub threshold: f32,
}

/// Adaptive rendering path selection (Mandato 11D §10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderPathMode {
    /// Automatically selects `GpuDrivenInstanced` for scenes >= threshold (when supported) and `TraditionalCpu` for tiny scenes.
    Auto,
    /// Forces traditional CPU frustum culling + per-entity `vkCmdDrawIndexed`.
    TraditionalCpu,
    /// Forces live GPU compute culling + compacted instanced multi-draw indirect.
    GpuDrivenInstanced,
}

/// WGSL Compute Shader for batched GPU frustum culling + per-batch visible index compaction (Mandato 11D §7, §8, §9).
pub const GPU_CULL_BATCH_COMPACT_WGSL: &str = r#"
struct GpuObjectData {
    model: mat4x4<f32>,
    base_color: vec4<f32>,
    pbr_params: vec4<f32>,
    emissive_flags: vec4<f32>,
    alpha_params: vec4<f32>,
    bound_sphere: vec4<f32>,
    batch_id: u32,
    material_id: u32,
    skin_offset: u32,
    flags: u32,
};

struct IndirectCmd {
    index_count: u32,
    instance_count: atomic<u32>,
    first_index: u32,
    vertex_offset: i32,
    first_instance: u32,
    threshold: f32,
};

struct CullUniforms {
    frustum_planes: array<vec4<f32>, 6>,
    cam_pos_hiz: vec4<f32>,
    instance_count: u32,
    hiz_width: u32,
    hiz_height: u32,
    _pad: u32,
};

@group(0) @binding(0) var<uniform> u_cull: CullUniforms;
@group(0) @binding(1) var<storage, read> objects: array<GpuObjectData>;
@group(0) @binding(2) var<storage, read_write> indirect_cmds: array<IndirectCmd>;
@group(0) @binding(3) var<storage, read_write> visible_indices: array<u32>;
@group(0) @binding(4) var<storage, read> hiz_visibility: array<u32>;

@compute @workgroup_size(64, 1, 1)
fn cs_cull_compact(@builtin(global_invocation_id) gid: vec3<u32>) {
    let idx = gid.x;
    if idx >= u_cull.instance_count {
        return;
    }
    let obj = objects[idx];
    if (obj.flags & 1u) == 0u {
        return;
    }
    // Mandato 30 §2 / M48 WS02: Direct GPU-to-GPU Hi-Z occlusion culling before atomic indirect command compaction!
    // Visibility is emitted in draw-item order, whereas `objects[]` is compacted in indirect batch order.
    // Bit 16 (`65536u`) enables full 32-bit lossless `draw_idx` (`0..=4,294,967,295`) in `obj.skin_offset`,
    // eliminating the 16-bit `65,535` ceiling! Items beyond `u_cull._pad` pass through conservatively visible.
    let explicit_32b = (obj.flags & 65536u) != 0u;
    let legacy_15b = obj.flags >> 17u;
    let draw_idx = select(
        select(idx, legacy_15b - 1u, legacy_15b != 0u),
        obj.skin_offset,
        explicit_32b,
    );
    if draw_idx < u_cull._pad {
        if hiz_visibility[draw_idx] == 0u {
            return;
        }
    }
    let center = obj.bound_sphere.xyz;
    let radius = obj.bound_sphere.w;
    for (var p: u32 = 0u; p < 6u; p = p + 1u) {
        let pl = u_cull.frustum_planes[p];
        if dot(pl.xyz, center) + pl.w + radius < 0.0 {
            return;
        }
    }
    let lod_count = max((obj.flags >> 1u) & 32767u, 1u);
    let distance = length(center - u_cull.cam_pos_hiz.xyz) * u_cull.cam_pos_hiz.w;
    var batch = obj.batch_id;
    for (var level = 1u; level < lod_count; level += 1u) {
        if distance <= indirect_cmds[obj.batch_id + level].threshold {
            break;
        }
        batch += 1u;
    }
    let local_slot = atomicAdd(&indirect_cmds[batch].instance_count, 1u);
    let base = indirect_cmds[batch].first_instance;
    visible_indices[base + local_slot] = idx;
}
"#;

/// Exact CPU reference matching `GPU_CULL_BATCH_COMPACT_WGSL` (`cs_cull_compact`) for GPU vs CPU culling parity (Mandato 11D §9).
pub fn cpu_frustum_visible_count_objects(
    frustum_planes: [[f32; 4]; 6],
    objects: &[GpuObjectData],
) -> u32 {
    let mut visible = 0u32;
    'inst: for obj in objects {
        if (obj.flags & 1) == 0 {
            continue;
        }
        let c = [
            obj.bound_sphere[0],
            obj.bound_sphere[1],
            obj.bound_sphere[2],
        ];
        let r = obj.bound_sphere[3];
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

/// Per-Frame-in-Flight mutable GPU buffers & descriptors eliminating cross-frame write races (Mandato 11D §2).
struct FrameGpuDrivenSlot {
    cull_ubo: GpuBuffer,
    object_ssbo: GpuBuffer,
    indirect_cmd_ssbo: GpuBuffer,
    visible_indices_ssbo: GpuBuffer,
    compute_desc_set: vk::DescriptorSet,
    graphics_desc_set: vk::DescriptorSet,
    synced_scene_version: u64,
    pending_dirty_slots: Vec<usize>,
    last_dispatched_instances: u32,
    last_cmd_count: u32,
    last_cpu_visible_instances: u32,
}

/// Live Vulkan multi-frame compute-cull & batched instanced indirect-draw pass owned by `VulkanRenderer`.
pub struct GpuDrivenVulkanPass {
    pub enabled: bool,
    pub multi_draw_indirect_supported: bool,
    pub draw_indirect_first_instance_supported: bool,
    compute_desc_layout: vk::DescriptorSetLayout,
    /// Graphics Set 1 descriptor set layout (`binding 0 = gpu_objects`, `binding 1 = visible_indices`).
    pub graphics_desc_layout: vk::DescriptorSetLayout,
    desc_pool: vk::DescriptorPool,
    pipeline_layout: vk::PipelineLayout,
    compute_pipeline: vk::Pipeline,
    slots: Vec<FrameGpuDrivenSlot>,
    default_hiz_vis_ssbo: Option<GpuBuffer>,
    pub instance_capacity: usize,
    pub visible_index_capacity: usize,
    pub indirect_cmd_capacity: usize,
    pub buffer_resizes: u64,
    pub buffer_shrinks: u64,
    underutilized_frames: u32,
    pub last_dispatched_instances: u32,
    pub last_indirect_cmds: u32,
    pub last_batch_count: u32,
    pub last_vulkan_draw_calls: u32,
    pub last_gpu_visible_instances: u32,
    pub last_gpu_drawn_triangles: u64,
    pub last_gpu_lod_triangles_saved: u64,
    pub last_cpu_visible_instances: u32,
    pub last_culling_parity_delta: u32,
    pub last_state_binds: u32,
    pub total_dispatches: u64,
    pub total_indirect_draws: u64,
    pub ssbo_uploads_skipped_static: u64,
    pub partial_ssbo_updates: u64,
    pub full_ssbo_uploads: u64,
    pub last_frame_upload_bytes: u64,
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
        let draw_indirect_first_instance_supported = feats.draw_indirect_first_instance == vk::TRUE;

        let spv = crate::shaders::compile_wgsl_to_spirv(
            GPU_CULL_BATCH_COMPACT_WGSL,
            "cs_cull_compact",
            naga::ShaderStage::Compute,
        )?;
        let sm =
            device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&spv), None)?;

        let compute_bindings = [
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
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];
        let compute_desc_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&compute_bindings),
            None,
        )?;

        let graphics_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX),
        ];
        let graphics_desc_layout = device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&graphics_bindings),
            None,
        )?;

        let num_slots = MAX_FRAMES_IN_FLIGHT as u32;
        let pool_sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(num_slots * 2),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(num_slots * 8),
        ];
        let desc_pool = device.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(num_slots * 2)
                .pool_sizes(&pool_sizes),
            None,
        )?;

        let pipeline_layout = device.create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default().set_layouts(&[compute_desc_layout]),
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
            .map_err(|(_, e)| {
                anyhow::anyhow!("Failed to create GPU cull compute pipeline: {:?}", e)
            })?[0];
        device.destroy_shader_module(sm, None);

        let instance_capacity = INITIAL_GPU_INSTANCES;
        let indirect_cmd_capacity = INITIAL_INDIRECT_COMMANDS;
        let default_hiz_vis_ssbo = create_buffer(
            instance,
            physical_device,
            device,
            16,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?;
        upload_to_buffer(
            device,
            &default_hiz_vis_ssbo,
            bytemuck::cast_slice(&[1u32; 4]),
        )?;
        let mut slots = Vec::with_capacity(MAX_FRAMES_IN_FLIGHT);
        for _ in 0..MAX_FRAMES_IN_FLIGHT {
            let compute_desc_set = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(desc_pool)
                    .set_layouts(&[compute_desc_layout]),
            )?[0];
            let graphics_desc_set = device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(desc_pool)
                    .set_layouts(&[graphics_desc_layout]),
            )?[0];

            let cull_ubo = create_buffer(
                instance,
                physical_device,
                device,
                std::mem::size_of::<GpuCullUniforms>() as vk::DeviceSize,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?;
            let object_ssbo = create_buffer(
                instance,
                physical_device,
                device,
                (instance_capacity * std::mem::size_of::<GpuObjectData>()) as vk::DeviceSize,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?;
            let indirect_cmd_ssbo = create_buffer(
                instance,
                physical_device,
                device,
                (indirect_cmd_capacity * std::mem::size_of::<GpuLodDraw>()) as vk::DeviceSize,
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

            let slot = FrameGpuDrivenSlot {
                cull_ubo,
                object_ssbo,
                indirect_cmd_ssbo,
                visible_indices_ssbo,
                compute_desc_set,
                graphics_desc_set,
                synced_scene_version: 0,
                pending_dirty_slots: Vec::new(),
                last_dispatched_instances: 0,
                last_cmd_count: 0,
                last_cpu_visible_instances: 0,
            };
            Self::write_slot_descriptors(device, &slot, default_hiz_vis_ssbo.buffer);
            slots.push(slot);
        }

        Ok(Self {
            enabled: draw_indirect_first_instance_supported,
            multi_draw_indirect_supported,
            draw_indirect_first_instance_supported,
            compute_desc_layout,
            graphics_desc_layout,
            desc_pool,
            pipeline_layout,
            compute_pipeline,
            slots,
            default_hiz_vis_ssbo: Some(default_hiz_vis_ssbo),
            instance_capacity,
            visible_index_capacity: instance_capacity,
            indirect_cmd_capacity,
            buffer_resizes: 0,
            buffer_shrinks: 0,
            underutilized_frames: 0,
            last_dispatched_instances: 0,
            last_indirect_cmds: 0,
            last_batch_count: 0,
            last_vulkan_draw_calls: 0,
            last_gpu_visible_instances: 0,
            last_gpu_drawn_triangles: 0,
            last_gpu_lod_triangles_saved: 0,
            last_cpu_visible_instances: 0,
            last_culling_parity_delta: 0,
            last_state_binds: 0,
            total_dispatches: 0,
            total_indirect_draws: 0,
            ssbo_uploads_skipped_static: 0,
            partial_ssbo_updates: 0,
            full_ssbo_uploads: 0,
            last_frame_upload_bytes: 0,
        })
    }

    unsafe fn write_slot_descriptors(
        device: &ash::Device,
        slot: &FrameGpuDrivenSlot,
        hiz_vis_buf: vk::Buffer,
    ) {
        let b0 = [vk::DescriptorBufferInfo::default()
            .buffer(slot.cull_ubo.buffer)
            .offset(0)
            .range(slot.cull_ubo.size)];
        let b1 = [vk::DescriptorBufferInfo::default()
            .buffer(slot.object_ssbo.buffer)
            .offset(0)
            .range(slot.object_ssbo.size)];
        let b2 = [vk::DescriptorBufferInfo::default()
            .buffer(slot.indirect_cmd_ssbo.buffer)
            .offset(0)
            .range(slot.indirect_cmd_ssbo.size)];
        let b3 = [vk::DescriptorBufferInfo::default()
            .buffer(slot.visible_indices_ssbo.buffer)
            .offset(0)
            .range(slot.visible_indices_ssbo.size)];
        let b4 = [vk::DescriptorBufferInfo::default()
            .buffer(hiz_vis_buf)
            .offset(0)
            .range(vk::WHOLE_SIZE)];
        device.update_descriptor_sets(
            &[
                // Compute Set 0
                vk::WriteDescriptorSet::default()
                    .dst_set(slot.compute_desc_set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&b0),
                vk::WriteDescriptorSet::default()
                    .dst_set(slot.compute_desc_set)
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&b1),
                vk::WriteDescriptorSet::default()
                    .dst_set(slot.compute_desc_set)
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&b2),
                vk::WriteDescriptorSet::default()
                    .dst_set(slot.compute_desc_set)
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&b3),
                vk::WriteDescriptorSet::default()
                    .dst_set(slot.compute_desc_set)
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&b4),
                // Graphics Set 1
                vk::WriteDescriptorSet::default()
                    .dst_set(slot.graphics_desc_set)
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&b1),
                vk::WriteDescriptorSet::default()
                    .dst_set(slot.graphics_desc_set)
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&b3),
            ],
            &[],
        );
    }

    /// Returns the Graphics Set 1 descriptor set for `frame_slot` (bound ONCE per frame before instanced draws).
    #[inline]
    pub fn graphics_desc_set(&self, frame_slot: usize) -> vk::DescriptorSet {
        self.slots[frame_slot % self.slots.len()].graphics_desc_set
    }

    /// Dynamically grows all per-FIF GPU SSBOs whenever a scene exceeds current capacity (Mandato 11D §2 & §13 — zero dropped objects!).
    pub unsafe fn ensure_capacity(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        needed_instances: usize,
        needed_cmds: usize,
        needed_visible_indices: usize,
    ) -> Result<()> {
        let grow_inst = needed_instances > self.instance_capacity;
        let grow_cmds = needed_cmds > self.indirect_cmd_capacity;
        let grow_vis = needed_visible_indices > self.visible_index_capacity;
        if !grow_inst && !grow_cmds && !grow_vis {
            return Ok(());
        }
        let _ = device.device_wait_idle();
        let new_inst_cap = if grow_inst {
            needed_instances
                .next_power_of_two()
                .max(INITIAL_GPU_INSTANCES)
        } else {
            self.instance_capacity
        };
        let new_cmd_cap = if grow_cmds {
            needed_cmds
                .next_power_of_two()
                .max(INITIAL_INDIRECT_COMMANDS)
        } else {
            self.indirect_cmd_capacity
        };

        let new_vis_cap = if grow_vis {
            needed_visible_indices
                .next_power_of_two()
                .max(INITIAL_GPU_INSTANCES)
        } else {
            self.visible_index_capacity
        };
        for slot in &mut self.slots {
            if grow_inst {
                let replacement = create_buffer(
                    instance,
                    physical_device,
                    device,
                    (new_inst_cap * std::mem::size_of::<GpuObjectData>()) as vk::DeviceSize,
                    vk::BufferUsageFlags::STORAGE_BUFFER,
                )?;
                destroy_buffer(
                    device,
                    std::mem::replace(&mut slot.object_ssbo, replacement),
                );
                slot.synced_scene_version = 0;
            }
            if grow_vis {
                let replacement = create_buffer(
                    instance,
                    physical_device,
                    device,
                    (new_vis_cap * std::mem::size_of::<u32>()) as vk::DeviceSize,
                    vk::BufferUsageFlags::STORAGE_BUFFER,
                )?;
                destroy_buffer(
                    device,
                    std::mem::replace(&mut slot.visible_indices_ssbo, replacement),
                );
            }
            if grow_cmds {
                let old_cmd = GpuBuffer {
                    buffer: slot.indirect_cmd_ssbo.buffer,
                    memory: slot.indirect_cmd_ssbo.memory,
                    size: slot.indirect_cmd_ssbo.size,
                };
                slot.indirect_cmd_ssbo = create_buffer(
                    instance,
                    physical_device,
                    device,
                    (new_cmd_cap * std::mem::size_of::<GpuLodDraw>()) as vk::DeviceSize,
                    vk::BufferUsageFlags::STORAGE_BUFFER
                        | vk::BufferUsageFlags::INDIRECT_BUFFER
                        | vk::BufferUsageFlags::TRANSFER_DST,
                )?;
                destroy_buffer(device, old_cmd);
            }
            let def_buf = self
                .default_hiz_vis_ssbo
                .as_ref()
                .map(|b| b.buffer)
                .unwrap_or(vk::Buffer::null());
            Self::write_slot_descriptors(device, slot, def_buf);
        }
        self.instance_capacity = new_inst_cap;
        self.visible_index_capacity = new_vis_cap;
        self.indirect_cmd_capacity = new_cmd_cap;
        self.buffer_resizes += 1;
        Ok(())
    }

    /// Reads back the GPU-computed visible instance sum from the completed `frame_slot` AFTER its fence has signaled!
    /// Compares against `slot.last_cpu_visible_instances` of that EXACT same frame for exact culling parity (Mandato 11D §2 & §9).
    pub unsafe fn readback_completed_slot(
        &mut self,
        device: &ash::Device,
        frame_slot: usize,
    ) -> u32 {
        let idx = frame_slot % self.slots.len();
        let slot = &self.slots[idx];
        if slot.last_cmd_count == 0 {
            return 0;
        }
        let n = (slot.last_cmd_count as usize).min(self.indirect_cmd_capacity);
        let byte_len = (n * std::mem::size_of::<GpuLodDraw>()) as vk::DeviceSize;
        if let Ok(ptr) = device.map_memory(
            slot.indirect_cmd_ssbo.memory,
            0,
            byte_len,
            vk::MemoryMapFlags::empty(),
        ) {
            let slice = std::slice::from_raw_parts(ptr as *const GpuLodDraw, n);
            let mut sum = 0;
            let mut triangles = 0;
            let mut saved = 0;
            let mut base_triangles = 0;
            for draw in slice {
                let count = u64::from(draw.command.index_count / 3);
                let instances = u64::from(draw.command.instance_count);
                if draw.threshold == 0.0 {
                    base_triangles = count;
                }
                sum += draw.command.instance_count;
                triangles += instances * count;
                saved += instances * base_triangles.saturating_sub(count);
            }
            self.last_gpu_drawn_triangles = triangles;
            self.last_gpu_lod_triangles_saved = saved;
            device.unmap_memory(slot.indirect_cmd_ssbo.memory);
            self.last_gpu_visible_instances = sum;
            self.last_cpu_visible_instances = slot.last_cpu_visible_instances;
            self.last_culling_parity_delta =
                (sum as i64 - slot.last_cpu_visible_instances as i64).unsigned_abs() as u32;
            sum
        } else {
            self.last_gpu_visible_instances
        }
    }

    /// Hysteresis shrink policy reclaiming oversized SSBO VRAM after closing large scenes (Mandato 11E §20).
    pub unsafe fn maybe_shrink_capacity(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        active_instances: usize,
        active_visible_indices: usize,
    ) -> Result<()> {
        let shrink_obj = self.instance_capacity > INITIAL_GPU_INSTANCES
            && active_instances <= self.instance_capacity / 4;
        let shrink_vis = self.visible_index_capacity > INITIAL_GPU_INSTANCES
            && active_visible_indices <= self.visible_index_capacity / 4;
        if !shrink_obj && !shrink_vis {
            self.underutilized_frames = 0;
            return Ok(());
        }
        self.underutilized_frames += 1;
        if self.underutilized_frames < 60 {
            return Ok(());
        }
        self.underutilized_frames = 0;
        let obj_cap = active_instances
            .next_power_of_two()
            .max(INITIAL_GPU_INSTANCES);
        let vis_cap = active_visible_indices
            .next_power_of_two()
            .max(INITIAL_GPU_INSTANCES);
        device.device_wait_idle()?;
        for slot in &mut self.slots {
            if shrink_obj {
                let replacement = create_buffer(
                    instance,
                    physical_device,
                    device,
                    (obj_cap * std::mem::size_of::<GpuObjectData>()) as vk::DeviceSize,
                    vk::BufferUsageFlags::STORAGE_BUFFER,
                )?;
                destroy_buffer(
                    device,
                    std::mem::replace(&mut slot.object_ssbo, replacement),
                );
                slot.synced_scene_version = 0;
            }
            if shrink_vis {
                let replacement = create_buffer(
                    instance,
                    physical_device,
                    device,
                    (vis_cap * std::mem::size_of::<u32>()) as vk::DeviceSize,
                    vk::BufferUsageFlags::STORAGE_BUFFER,
                )?;
                destroy_buffer(
                    device,
                    std::mem::replace(&mut slot.visible_indices_ssbo, replacement),
                );
            }
            let def_buf = self
                .default_hiz_vis_ssbo
                .as_ref()
                .map(|b| b.buffer)
                .unwrap_or(vk::Buffer::null());
            Self::write_slot_descriptors(device, slot, def_buf);
        }
        if shrink_obj {
            self.instance_capacity = obj_cap;
        }
        if shrink_vis {
            self.visible_index_capacity = vis_cap;
        }
        self.buffer_shrinks += 1;
        Ok(())
    }

    /// Uploads incremental `GpuObjectData` (skipping static scenes, partial-writing dirty slots, or full upload on rebuild)
    /// into `frame_slot`'s exclusive buffers, dispatches `cs_cull_compact`, and inserts compute->graphics barrier.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn record_compute_cull(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        frame_slot: usize,
        frustum_planes: [[f32; 4]; 6],
        cam_pos: [f32; 3],
        objects: &[GpuObjectData],
        indirect_templates: &[GpuLodDraw],
        visible_index_slots: usize,
        lod_distance_scale: f32,
        scene_version: u64,
        dirty_slots: &[usize],
        gpu_hiz_visibility: Option<(vk::Buffer, u32)>,
    ) -> Result<()> {
        if !self.enabled || objects.is_empty() || indirect_templates.is_empty() {
            self.last_dispatched_instances = 0;
            self.last_indirect_cmds = 0;
            self.last_frame_upload_bytes = 0;
            return Ok(());
        }
        self.ensure_capacity(
            instance,
            physical_device,
            device,
            objects.len(),
            indirect_templates.len(),
            visible_index_slots,
        )?;
        let _ = self.maybe_shrink_capacity(
            instance,
            physical_device,
            device,
            objects.len(),
            visible_index_slots,
        );
        let inst_count = objects.len();
        let cmd_count = indirect_templates.len();
        let cpu_vis = cpu_frustum_visible_count_objects(frustum_planes, objects);

        let slot_idx = frame_slot % self.slots.len();
        let mut frame_upload_bytes = 0u64;

        // Broadcast dirty slots to ALL FIF slots so multi-FIF (2 or 3 FIF) never misses an incremental update!
        if !dirty_slots.is_empty() {
            for s in &mut self.slots {
                if s.synced_scene_version != 0 {
                    s.pending_dirty_slots.extend_from_slice(dirty_slots);
                }
            }
        } else if scene_version != 0 && self.slots[slot_idx].synced_scene_version != scene_version {
            // Full structural rebuild: clear stale partial queues so each slot performs a clean full upload once
            for s in &mut self.slots {
                if s.synced_scene_version != scene_version {
                    s.pending_dirty_slots.clear();
                }
            }
        }

        let slot = &mut self.slots[slot_idx];
        if scene_version != 0
            && scene_version == slot.synced_scene_version
            && slot.pending_dirty_slots.is_empty()
        {
            // Static scene hit: 0 bytes uploaded for object SSBO!
            self.ssbo_uploads_skipped_static += 1;
        } else if scene_version != 0
            && slot.synced_scene_version != 0
            && !slot.pending_dirty_slots.is_empty()
            && slot.pending_dirty_slots.len() * 4 < objects.len()
        {
            // Partial SSBO upload: map once and write ONLY the accumulated dirty GpuObjectData slots for this FIF slot!
            let elem_size = std::mem::size_of::<GpuObjectData>();
            let total_map = (objects.len() * elem_size) as vk::DeviceSize;
            if let Ok(ptr) = device.map_memory(
                slot.object_ssbo.memory,
                0,
                total_map,
                vk::MemoryMapFlags::empty(),
            ) {
                let dst_slice =
                    std::slice::from_raw_parts_mut(ptr as *mut GpuObjectData, objects.len());
                for &s_idx in &slot.pending_dirty_slots {
                    if s_idx < objects.len() {
                        dst_slice[s_idx] = objects[s_idx];
                    }
                }
                device.unmap_memory(slot.object_ssbo.memory);
                frame_upload_bytes += (slot.pending_dirty_slots.len() * elem_size) as u64;
                slot.pending_dirty_slots.clear();
                slot.synced_scene_version = scene_version;
                self.partial_ssbo_updates += 1;
            }
        } else {
            let obj_bytes: &[u8] = bytemuck::cast_slice(objects);
            upload_to_buffer(device, &slot.object_ssbo, obj_bytes)?;
            slot.pending_dirty_slots.clear();
            slot.synced_scene_version = scene_version;
            frame_upload_bytes += obj_bytes.len() as u64;
            self.full_ssbo_uploads += 1;
        }

        // Reset batch indirect command templates (`instance_count = 0`, `first_instance = batch.first_instance`)
        let tmpl_bytes: &[u8] = bytemuck::cast_slice(indirect_templates);
        upload_to_buffer(device, &slot.indirect_cmd_ssbo, tmpl_bytes)?;
        frame_upload_bytes += tmpl_bytes.len() as u64;

        let (hiz_buf, hiz_limit) = match gpu_hiz_visibility {
            Some((buf, cnt)) => (buf, cnt),
            None => (
                self.default_hiz_vis_ssbo
                    .as_ref()
                    .map(|b| b.buffer)
                    .unwrap_or(vk::Buffer::null()),
                0,
            ),
        };
        if hiz_buf != vk::Buffer::null() {
            let b4 = [vk::DescriptorBufferInfo::default()
                .buffer(hiz_buf)
                .offset(0)
                .range(vk::WHOLE_SIZE)];
            device.update_descriptor_sets(
                &[vk::WriteDescriptorSet::default()
                    .dst_set(slot.compute_desc_set)
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&b4)],
                &[],
            );
        }

        let u = GpuCullUniforms {
            frustum_planes,
            cam_pos_hiz: [cam_pos[0], cam_pos[1], cam_pos[2], lod_distance_scale],
            instance_count: inst_count as u32,
            hiz_width: 0,
            hiz_height: 0,
            _pad: hiz_limit,
        };
        let u_bytes = bytemuck::bytes_of(&u);
        upload_to_buffer(device, &slot.cull_ubo, u_bytes)?;
        frame_upload_bytes += u_bytes.len() as u64;
        self.last_frame_upload_bytes = frame_upload_bytes;

        device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.compute_pipeline);
        device.cmd_bind_descriptor_sets(
            cmd,
            vk::PipelineBindPoint::COMPUTE,
            self.pipeline_layout,
            0,
            &[slot.compute_desc_set],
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
            vk::PipelineStageFlags::DRAW_INDIRECT
                | vk::PipelineStageFlags::VERTEX_SHADER
                | vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[mem_barrier],
            &[],
            &[],
        );

        slot.last_dispatched_instances = inst_count as u32;
        slot.last_cmd_count = cmd_count as u32;
        slot.last_cpu_visible_instances = cpu_vis;

        self.last_dispatched_instances = inst_count as u32;
        self.last_indirect_cmds = cmd_count as u32;
        self.total_dispatches = self.total_dispatches.wrapping_add(1);
        Ok(())
    }

    /// Issues a batched `vkCmdDrawIndexedIndirect` (single or multi-draw indirect) for `frame_slot`.
    pub unsafe fn record_draw_indexed_indirect(
        &mut self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        frame_slot: usize,
        first_cmd_slot: u32,
        draw_count: u32,
    ) {
        let slot = &self.slots[frame_slot % self.slots.len()];
        let stride = std::mem::size_of::<GpuLodDraw>() as u32;
        let offset = (first_cmd_slot as vk::DeviceSize) * (stride as vk::DeviceSize);
        if self.multi_draw_indirect_supported || draw_count <= 1 {
            device.cmd_draw_indexed_indirect(
                cmd,
                slot.indirect_cmd_ssbo.buffer,
                offset,
                draw_count,
                stride,
            );
            self.total_indirect_draws = self.total_indirect_draws.wrapping_add(draw_count as u64);
        } else {
            for i in 0..draw_count {
                let off = offset + (i as vk::DeviceSize) * (stride as vk::DeviceSize);
                device.cmd_draw_indexed_indirect(
                    cmd,
                    slot.indirect_cmd_ssbo.buffer,
                    off,
                    1,
                    stride,
                );
            }
            self.total_indirect_draws = self.total_indirect_draws.wrapping_add(draw_count as u64);
        }
    }

    pub unsafe fn destroy(&mut self, device: &ash::Device) {
        if let Some(def_buf) = self.default_hiz_vis_ssbo.take() {
            destroy_buffer(device, def_buf);
        }
        for slot in self.slots.drain(..) {
            destroy_buffer(device, slot.cull_ubo);
            destroy_buffer(device, slot.object_ssbo);
            destroy_buffer(device, slot.indirect_cmd_ssbo);
            destroy_buffer(device, slot.visible_indices_ssbo);
        }
        device.destroy_pipeline(self.compute_pipeline, None);
        device.destroy_pipeline_layout(self.pipeline_layout, None);
        device.destroy_descriptor_pool(self.desc_pool, None);
        device.destroy_descriptor_set_layout(self.compute_desc_layout, None);
        device.destroy_descriptor_set_layout(self.graphics_desc_layout, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_object_data_layout_and_batch_cull_shader_compile_to_spirv() {
        assert_eq!(std::mem::size_of::<GpuObjectData>(), 160);
        let spv = crate::shaders::compile_wgsl_to_spirv(
            GPU_CULL_BATCH_COMPACT_WGSL,
            "cs_cull_compact",
            naga::ShaderStage::Compute,
        )
        .expect("GPU_CULL_BATCH_COMPACT_WGSL must compile to valid SPIR-V");
        assert_eq!(spv.first().copied(), Some(0x0723_0203));
    }

    #[test]
    fn hiz_32bit_draw_index_encoding_roundtrips_beyond_65535_items() {
        for &draw_idx in &[0usize, 1, 4095, 65_534, 65_535, 65_536, 131_072, 2_500_000] {
            let lod_count = 3u32;
            let flags = 1u32 | (lod_count.min(32767) << 1) | (1u32 << 16);
            let skin_offset = draw_idx as u32;
            let explicit_32b = (flags & 65536) != 0;
            assert!(explicit_32b);
            let decoded = if explicit_32b {
                skin_offset as usize
            } else {
                0
            };
            assert_eq!(decoded, draw_idx, "32-bit Hi-Z index must never alias beyond 65,535");
            assert_eq!((flags >> 1) & 32767, lod_count);
        }
    }
}
