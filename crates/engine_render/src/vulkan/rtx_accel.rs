//! Real Hardware Vulkan Ray Tracing Acceleration Structures (`VK_KHR_acceleration_structure` +
//! `VK_KHR_buffer_device_address` + `VK_KHR_ray_query`) executed directly on RTX / RT-capable GPUs.
//!
//! Allocates genuine GPU BLAS & TLAS buffers, builds them via `vkCmdBuildAccelerationStructuresKHR`,
//! and measures actual GPU hardware execution time using `vk::QueryType::TIMESTAMP`.

use super::resource_manager::VulkanMemoryManager;
use anyhow::{Context, Result};
use ash::vk;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RtxHwBenchmarkResult {
    pub hw_rtx_executed: bool,
    pub gpu_name: String,
    pub triangle_count: u32,
    pub instance_count: u32,
    pub blas_bytes: u64,
    pub tlas_bytes: u64,
    pub blas_device_address: u64,
    pub tlas_device_address: u64,
    pub gpu_blas_tlas_build_ms: f64,
}

unsafe fn buffer_device_address(device: &ash::Device, buffer: vk::Buffer) -> u64 {
    let info = vk::BufferDeviceAddressInfo::default().buffer(buffer);
    device.get_buffer_device_address(&info)
}

/// Builds a REAL GPU Bottom-Level Acceleration Structure (BLAS) + Top-Level Acceleration Structure
/// (TLAS) on the live Vulkan RTX device, times the hardware execution with GPU timestamps, and
/// cleanly releases all temporary Vulkan acceleration structure and scratch resources.
pub(crate) fn run_real_gpu_blas_tlas_build(
    instance: &ash::Instance,
    device: &ash::Device,
    graphics_queue: vk::Queue,
    command_pool: vk::CommandPool,
    mem: &mut VulkanMemoryManager,
    timestamp_period_ns: f32,
    gpu_name: &str,
    triangle_count: u32,
    instance_count: u32,
) -> Result<RtxHwBenchmarkResult> {
    let as_loader = ash::khr::acceleration_structure::Device::new(instance, device);
    let tri_count = triangle_count.clamp(1, 200_000);
    let inst_count = instance_count.clamp(1, 4_096);

    // 1. Build real triangle vertex buffer (3 * vec3<f32> per triangle)
    let mut verts: Vec<[f32; 3]> = Vec::with_capacity((tri_count * 3) as usize);
    for i in 0..tri_count {
        let f = (i % 256) as f32 * 0.25;
        let r = (i / 256) as f32 * 0.25;
        verts.push([f, 0.0, r]);
        verts.push([f + 0.2, 0.25, r]);
        verts.push([f, 0.0, r + 0.2]);
    }
    let vert_bytes = bytemuck::cast_slice(&verts);
    let vbuf = unsafe {
        mem.create_host_buffer(
            device,
            "rtx_blas_vertices",
            vert_bytes,
            vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR
                | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
        )?
    };
    let vbuf_addr = unsafe { buffer_device_address(device, vbuf.buffer) };

    // 2. Describe BLAS triangle geometry & query hardware build sizes
    let triangles = vk::AccelerationStructureGeometryTrianglesDataKHR::default()
        .vertex_format(vk::Format::R32G32B32_SFLOAT)
        .vertex_data(vk::DeviceOrHostAddressConstKHR {
            device_address: vbuf_addr,
        })
        .vertex_stride(std::mem::size_of::<[f32; 3]>() as u64)
        .max_vertex(tri_count * 3 - 1)
        .index_type(vk::IndexType::NONE_KHR);
    let blas_geom = [vk::AccelerationStructureGeometryKHR::default()
        .geometry_type(vk::GeometryTypeKHR::TRIANGLES)
        .flags(vk::GeometryFlagsKHR::OPAQUE)
        .geometry(vk::AccelerationStructureGeometryDataKHR { triangles })];
    let blas_build_info_query = vk::AccelerationStructureBuildGeometryInfoKHR::default()
        .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL)
        .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE)
        .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
        .geometries(&blas_geom);
    let mut blas_sizes = vk::AccelerationStructureBuildSizesInfoKHR::default();
    unsafe {
        as_loader.get_acceleration_structure_build_sizes(
            vk::AccelerationStructureBuildTypeKHR::DEVICE,
            &blas_build_info_query,
            &[tri_count],
            &mut blas_sizes,
        );
    }

    let blas_zeros = vec![0u8; blas_sizes.acceleration_structure_size.max(256) as usize];
    let blas_buf = unsafe {
        mem.create_device_local_buffer(
            device,
            command_pool,
            graphics_queue,
            "rtx_blas_storage",
            &blas_zeros,
            vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR
                | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
        )?
    };
    let blas_create = vk::AccelerationStructureCreateInfoKHR::default()
        .buffer(blas_buf.buffer)
        .size(blas_sizes.acceleration_structure_size)
        .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL);
    let blas_handle = unsafe {
        as_loader
            .create_acceleration_structure(&blas_create, None)
            .context("vkCreateAccelerationStructureKHR (BLAS) failed")?
    };
    let blas_addr = unsafe {
        as_loader.get_acceleration_structure_device_address(
            &vk::AccelerationStructureDeviceAddressInfoKHR::default()
                .acceleration_structure(blas_handle),
        )
    };

    // 3. Build TLAS instances referencing the live GPU BLAS device address
    let mut instances_raw: Vec<vk::AccelerationStructureInstanceKHR> =
        Vec::with_capacity(inst_count as usize);
    for i in 0..inst_count {
        let tx = (i % 32) as f32 * 2.5;
        let tz = (i / 32) as f32 * 2.5;
        let xform = vk::TransformMatrixKHR {
            matrix: [1.0, 0.0, 0.0, tx, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, tz],
        };
        instances_raw.push(vk::AccelerationStructureInstanceKHR {
            transform: xform,
            instance_custom_index_and_mask: vk::Packed24_8::new(i & 0x00FF_FFFF, 0xFF),
            instance_shader_binding_table_record_offset_and_flags: vk::Packed24_8::new(
                0,
                vk::GeometryInstanceFlagsKHR::TRIANGLE_FACING_CULL_DISABLE.as_raw() as u8,
            ),
            acceleration_structure_reference: vk::AccelerationStructureReferenceKHR {
                device_handle: blas_addr,
            },
        });
    }
    let inst_bytes: &[u8] = unsafe {
        std::slice::from_raw_parts(
            instances_raw.as_ptr() as *const u8,
            instances_raw.len() * std::mem::size_of::<vk::AccelerationStructureInstanceKHR>(),
        )
    };
    let ibuf = unsafe {
        mem.create_host_buffer(
            device,
            "rtx_tlas_instances",
            inst_bytes,
            vk::BufferUsageFlags::ACCELERATION_STRUCTURE_BUILD_INPUT_READ_ONLY_KHR
                | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
        )?
    };
    let ibuf_addr = unsafe { buffer_device_address(device, ibuf.buffer) };

    let tlas_inst_data = vk::AccelerationStructureGeometryInstancesDataKHR::default()
        .array_of_pointers(false)
        .data(vk::DeviceOrHostAddressConstKHR {
            device_address: ibuf_addr,
        });
    let tlas_geom = [vk::AccelerationStructureGeometryKHR::default()
        .geometry_type(vk::GeometryTypeKHR::INSTANCES)
        .flags(vk::GeometryFlagsKHR::OPAQUE)
        .geometry(vk::AccelerationStructureGeometryDataKHR {
            instances: tlas_inst_data,
        })];
    let tlas_build_info_query = vk::AccelerationStructureBuildGeometryInfoKHR::default()
        .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL)
        .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE)
        .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
        .geometries(&tlas_geom);
    let mut tlas_sizes = vk::AccelerationStructureBuildSizesInfoKHR::default();
    unsafe {
        as_loader.get_acceleration_structure_build_sizes(
            vk::AccelerationStructureBuildTypeKHR::DEVICE,
            &tlas_build_info_query,
            &[inst_count],
            &mut tlas_sizes,
        );
    }

    let tlas_zeros = vec![0u8; tlas_sizes.acceleration_structure_size.max(256) as usize];
    let tlas_buf = unsafe {
        mem.create_device_local_buffer(
            device,
            command_pool,
            graphics_queue,
            "rtx_tlas_storage",
            &tlas_zeros,
            vk::BufferUsageFlags::ACCELERATION_STRUCTURE_STORAGE_KHR
                | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
        )?
    };
    let tlas_create = vk::AccelerationStructureCreateInfoKHR::default()
        .buffer(tlas_buf.buffer)
        .size(tlas_sizes.acceleration_structure_size)
        .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL);
    let tlas_handle = unsafe {
        as_loader
            .create_acceleration_structure(&tlas_create, None)
            .context("vkCreateAccelerationStructureKHR (TLAS) failed")?
    };
    let tlas_addr = unsafe {
        as_loader.get_acceleration_structure_device_address(
            &vk::AccelerationStructureDeviceAddressInfoKHR::default()
                .acceleration_structure(tlas_handle),
        )
    };

    // Scratch buffer aligned to 256 bytes for both BLAS & TLAS
    let scratch_size = blas_sizes
        .build_scratch_size
        .max(tlas_sizes.build_scratch_size)
        + 256;
    let scratch_zeros = vec![0u8; scratch_size.max(256) as usize];
    let scratch_buf = unsafe {
        mem.create_device_local_buffer(
            device,
            command_pool,
            graphics_queue,
            "rtx_as_scratch",
            &scratch_zeros,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS,
        )?
    };
    let scratch_raw = unsafe { buffer_device_address(device, scratch_buf.buffer) };
    let scratch_addr = (scratch_raw + 255) & !255;

    // 4. Record GPU timestamps + BLAS build + memory barrier + TLAS build!
    let qpool_info = vk::QueryPoolCreateInfo::default()
        .query_type(vk::QueryType::TIMESTAMP)
        .query_count(2);
    let qpool = unsafe { device.create_query_pool(&qpool_info, None)? };

    let cmd = unsafe {
        device.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )?[0]
    };
    let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None)? };

    unsafe {
        device.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        device.cmd_reset_query_pool(cmd, qpool, 0, 2);
        device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, qpool, 0);

        let blas_info = [vk::AccelerationStructureBuildGeometryInfoKHR::default()
            .ty(vk::AccelerationStructureTypeKHR::BOTTOM_LEVEL)
            .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE)
            .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
            .dst_acceleration_structure(blas_handle)
            .geometries(&blas_geom)
            .scratch_data(vk::DeviceOrHostAddressKHR {
                device_address: scratch_addr,
            })];
        let blas_range =
            [vk::AccelerationStructureBuildRangeInfoKHR::default().primitive_count(tri_count)];
        as_loader.cmd_build_acceleration_structures(cmd, &blas_info, &[&blas_range]);

        // Synchronize BLAS writes before TLAS build reads BLAS address
        let barrier = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR)
            .dst_access_mask(
                vk::AccessFlags::ACCELERATION_STRUCTURE_READ_KHR
                    | vk::AccessFlags::ACCELERATION_STRUCTURE_WRITE_KHR,
            )];
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
            vk::PipelineStageFlags::ACCELERATION_STRUCTURE_BUILD_KHR,
            vk::DependencyFlags::empty(),
            &barrier,
            &[],
            &[],
        );

        let tlas_info = [vk::AccelerationStructureBuildGeometryInfoKHR::default()
            .ty(vk::AccelerationStructureTypeKHR::TOP_LEVEL)
            .flags(vk::BuildAccelerationStructureFlagsKHR::PREFER_FAST_TRACE)
            .mode(vk::BuildAccelerationStructureModeKHR::BUILD)
            .dst_acceleration_structure(tlas_handle)
            .geometries(&tlas_geom)
            .scratch_data(vk::DeviceOrHostAddressKHR {
                device_address: scratch_addr,
            })];
        let tlas_range =
            [vk::AccelerationStructureBuildRangeInfoKHR::default().primitive_count(inst_count)];
        as_loader.cmd_build_acceleration_structures(cmd, &tlas_info, &[&tlas_range]);

        device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, qpool, 1);
        device.end_command_buffer(cmd)?;

        let submit = [vk::SubmitInfo::default().command_buffers(std::slice::from_ref(&cmd))];
        device.queue_submit(graphics_queue, &submit, fence)?;
        device.wait_for_fences(&[fence], true, u64::MAX)?;
    }

    let mut ts = [0u64; 2];
    let gpu_ms = unsafe {
        if device
            .get_query_pool_results(
                qpool,
                0,
                &mut ts,
                vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
            )
            .is_ok()
            && ts[1] >= ts[0]
        {
            ((ts[1] - ts[0]) as f64 * timestamp_period_ns as f64) / 1_000_000.0
        } else {
            0.0
        }
    };

    // Cleanly release temporary Vulkan resources
    unsafe {
        device.destroy_fence(fence, None);
        device.free_command_buffers(command_pool, &[cmd]);
        device.destroy_query_pool(qpool, None);
        as_loader.destroy_acceleration_structure(tlas_handle, None);
        as_loader.destroy_acceleration_structure(blas_handle, None);
    }
    unsafe {
        mem.free_buffer_immediate(device, scratch_buf);
        mem.free_buffer_immediate(device, tlas_buf);
        mem.free_buffer_immediate(device, ibuf);
        mem.free_buffer_immediate(device, blas_buf);
        mem.free_buffer_immediate(device, vbuf);
    }

    Ok(RtxHwBenchmarkResult {
        hw_rtx_executed: true,
        gpu_name: gpu_name.to_string(),
        triangle_count: tri_count,
        instance_count: inst_count,
        blas_bytes: blas_sizes.acceleration_structure_size,
        tlas_bytes: tlas_sizes.acceleration_structure_size,
        blas_device_address: blas_addr,
        tlas_device_address: tlas_addr,
        gpu_blas_tlas_build_ms: gpu_ms,
    })
}
