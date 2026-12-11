//! Vulkan 1.3 Sub-Allocated Memory Manager (`gpu-allocator`), `DEVICE_LOCAL` Static Buffers,
//! Persistent Mapped Dynamic Buffers & Frame-Safe Deferred GPU Deletion Queue.
//!
//! Eliminates:
//! - 1:1 `vkAllocateMemory` calls (prevents hitting Windows 4096 `maxMemoryAllocationCount`)
//! - PCIe vertex fetches for static geometry (static VB/IB live in `GpuOnly` / `DEVICE_LOCAL` VRAM)
//! - Runtime `vkDeviceWaitIdle()` stalls when invalidating meshes (resources retire safely after GPU fence completion)

use anyhow::{Context, Result};
use ash::vk;
use gpu_allocator::vulkan::{
    Allocation, AllocationCreateDesc, AllocationScheme, Allocator, AllocatorCreateDesc,
};
use gpu_allocator::MemoryLocation;

/// Makes preceding staging copies visible to vertex/index fetches, compute shaders, and AS builds.
pub(super) unsafe fn mesh_transfer_barrier(device: &ash::Device, cmd: vk::CommandBuffer) {
    let barriers = [vk::MemoryBarrier::default()
        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
        .dst_access_mask(
            vk::AccessFlags::VERTEX_ATTRIBUTE_READ
                | vk::AccessFlags::INDEX_READ
                | vk::AccessFlags::SHADER_READ,
        )];
    device.cmd_pipeline_barrier(
        cmd,
        vk::PipelineStageFlags::TRANSFER,
        vk::PipelineStageFlags::VERTEX_INPUT | vk::PipelineStageFlags::COMPUTE_SHADER,
        vk::DependencyFlags::empty(),
        &barriers,
        &[],
        &[],
    );
}

/// Sub-allocated Vulkan buffer backed by `gpu-allocator` (either `GpuOnly` or persistently mapped `CpuToGpu`).
pub(crate) struct AllocatedBuffer {
    pub(crate) buffer: vk::Buffer,
    pub(crate) allocation: Option<Allocation>,
    pub(crate) size: vk::DeviceSize,
    pub(crate) host_visible: bool,
}

impl AllocatedBuffer {
    /// Zero-stall persistent-mapped write for `CpuToGpu` dynamic/skinned buffers (no `vkMapMemory`/`vkUnmapMemory`!).
    pub(crate) fn write_mapped(&mut self, bytes: &[u8]) -> bool {
        if !self.host_visible || bytes.len() as vk::DeviceSize > self.size {
            return false;
        }
        if let Some(alloc) = self.allocation.as_mut() {
            if let Some(slice) = alloc.mapped_slice_mut() {
                slice[..bytes.len()].copy_from_slice(bytes);
                return true;
            }
        }
        false
    }
}

/// Sub-allocated Vulkan 2D image + view backed by `gpu-allocator` (`GpuOnly` / `DEVICE_LOCAL`).
pub(crate) struct AllocatedImage {
    pub(crate) image: vk::Image,
    pub(crate) allocation: Option<Allocation>,
    pub(crate) view: vk::ImageView,
}

/// Live VRAM telemetry exposed to the Profiler & Asset Cache.
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuMemoryStats {
    pub allocated_bytes: u64,
    pub device_local_bytes: u64,
    pub host_visible_bytes: u64,
    pub texture_vram_bytes: u64,
    pub live_buffers: usize,
    pub live_images: usize,
    pub deferred_pending: usize,
}

/// Sub-allocator + Deferred Deletion Queue owned by `VulkanRenderer`.
pub(crate) struct VulkanMemoryManager {
    allocator: Option<Allocator>,
    deferred_buffers: Vec<(u64, AllocatedBuffer)>,
    deferred_images: Vec<(u64, AllocatedImage)>,
    stats: GpuMemoryStats,
}

impl VulkanMemoryManager {
    pub(crate) fn new(
        instance: &ash::Instance,
        device: &ash::Device,
        physical_device: vk::PhysicalDevice,
        buffer_device_address: bool,
    ) -> Result<Self> {
        let allocator = Allocator::new(&AllocatorCreateDesc {
            instance: instance.clone(),
            device: device.clone(),
            physical_device,
            debug_settings: Default::default(),
            buffer_device_address,
            allocation_sizes: Default::default(),
        })
        .context("Failed to initialize Vulkan gpu-allocator")?;
        Ok(Self {
            allocator: Some(allocator),
            deferred_buffers: Vec::new(),
            deferred_images: Vec::new(),
            stats: GpuMemoryStats::default(),
        })
    }

    pub(crate) fn stats(&self) -> GpuMemoryStats {
        GpuMemoryStats {
            deferred_pending: self.deferred_buffers.len() + self.deferred_images.len(),
            ..self.stats
        }
    }

    /// Allocates a persistently mapped `CpuToGpu` buffer (ideal for live skinned meshes & staging uploads).
    pub(crate) unsafe fn create_host_buffer(
        &mut self,
        device: &ash::Device,
        name: &str,
        bytes: &[u8],
        usage: vk::BufferUsageFlags,
    ) -> Result<AllocatedBuffer> {
        let size = (bytes.len() as vk::DeviceSize).max(16);
        let buffer = device.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(size)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )?;
        let req = device.get_buffer_memory_requirements(buffer);
        let mut allocation = self
            .allocator
            .as_mut()
            .context("Allocator dropped")?
            .allocate(&AllocationCreateDesc {
                name,
                requirements: req,
                location: MemoryLocation::CpuToGpu,
                linear: true,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            })?;
        device.bind_buffer_memory(buffer, allocation.memory(), allocation.offset())?;
        if let Some(slice) = allocation.mapped_slice_mut() {
            slice[..bytes.len()].copy_from_slice(bytes);
        }
        self.stats.allocated_bytes += req.size;
        self.stats.host_visible_bytes += req.size;
        self.stats.live_buffers += 1;
        Ok(AllocatedBuffer {
            buffer,
            allocation: Some(allocation),
            size,
            host_visible: true,
        })
    }

    /// Allocates a `GpuOnly` (`DEVICE_LOCAL`) buffer and uploads `bytes` via a sub-allocated staging buffer.
    pub(crate) unsafe fn create_device_local_buffer(
        &mut self,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        queue: vk::Queue,
        name: &str,
        bytes: &[u8],
        usage: vk::BufferUsageFlags,
    ) -> Result<AllocatedBuffer> {
        let zero_pad = [0u8; 16];
        let src_bytes: &[u8] = if bytes.is_empty() { &zero_pad } else { bytes };
        let size = (src_bytes.len() as vk::DeviceSize).max(16);
        let staging = self.create_host_buffer(
            device,
            "staging_upload",
            src_bytes,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?;

        let buffer = device.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(size)
                .usage(usage | vk::BufferUsageFlags::TRANSFER_DST)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )?;
        let req = device.get_buffer_memory_requirements(buffer);
        let allocation = self
            .allocator
            .as_mut()
            .context("Allocator dropped")?
            .allocate(&AllocationCreateDesc {
                name,
                requirements: req,
                location: MemoryLocation::GpuOnly,
                linear: true,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            })?;
        device.bind_buffer_memory(buffer, allocation.memory(), allocation.offset())?;

        // One-time copy command staging -> DEVICE_LOCAL
        let cmd = device.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )?[0];
        device.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        let region = [vk::BufferCopy::default()
            .src_offset(0)
            .dst_offset(0)
            .size(src_bytes.len() as vk::DeviceSize)];
        device.cmd_copy_buffer(cmd, staging.buffer, buffer, &region);
        mesh_transfer_barrier(device, cmd);
        device.end_command_buffer(cmd)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        device.queue_submit(queue, &submit, vk::Fence::null())?;
        device.queue_wait_idle(queue)?;
        device.free_command_buffers(command_pool, &cmds);

        self.free_buffer_immediate(device, staging);

        self.stats.allocated_bytes += req.size;
        self.stats.device_local_bytes += req.size;
        self.stats.live_buffers += 1;
        Ok(AllocatedBuffer {
            buffer,
            allocation: Some(allocation),
            size,
            host_visible: false,
        })
    }

    /// Allocates a pure `GpuOnly` (`DEVICE_LOCAL`) buffer with ZERO CPU staging allocation or copy.
    /// Ideal for persistent GPU HDR buffers, G-buffers, temporal history, and BLAS/TLAS scratch pools!
    pub(crate) unsafe fn create_device_local_empty_buffer(
        &mut self,
        device: &ash::Device,
        name: &str,
        byte_size: vk::DeviceSize,
        usage: vk::BufferUsageFlags,
    ) -> Result<AllocatedBuffer> {
        let size = byte_size.max(16);
        let buffer = device.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(size)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )?;
        let req = device.get_buffer_memory_requirements(buffer);
        let allocation = self
            .allocator
            .as_mut()
            .context("Allocator dropped")?
            .allocate(&AllocationCreateDesc {
                name,
                requirements: req,
                location: MemoryLocation::GpuOnly,
                linear: true,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            })?;
        device.bind_buffer_memory(buffer, allocation.memory(), allocation.offset())?;
        self.stats.allocated_bytes += req.size;
        self.stats.device_local_bytes += req.size;
        self.stats.live_buffers += 1;
        Ok(AllocatedBuffer {
            buffer,
            allocation: Some(allocation),
            size,
            host_visible: false,
        })
    }

    /// Batched device-local upload for a mesh's Vertex + Index buffers using a single command buffer
    /// and a dedicated transfer `vk::Fence` — eliminates 2 `vkQueueWaitIdle` stalls per mesh (Mandato 11 P8).
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn create_device_local_buffer_pair_fenced(
        &mut self,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        queue: vk::Queue,
        transfer_fence: vk::Fence,
        vb_name: &str,
        vb_bytes: &[u8],
        ib_name: &str,
        ib_bytes: &[u8],
    ) -> Result<(AllocatedBuffer, AllocatedBuffer)> {
        let vb_size = (vb_bytes.len() as vk::DeviceSize).max(16);
        let ib_size = (ib_bytes.len() as vk::DeviceSize).max(16);
        let staging_vb = self.create_host_buffer(
            device,
            "staging_mesh_vb",
            vb_bytes,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?;
        let staging_ib = self.create_host_buffer(
            device,
            "staging_mesh_ib",
            ib_bytes,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?;

        let alloc_gpu_buf = |mgr: &mut Self,
                             name: &str,
                             size: vk::DeviceSize,
                             usage: vk::BufferUsageFlags|
         -> Result<AllocatedBuffer> {
            let buffer = device.create_buffer(
                &vk::BufferCreateInfo::default()
                    .size(size)
                    .usage(usage | vk::BufferUsageFlags::TRANSFER_DST)
                    .sharing_mode(vk::SharingMode::EXCLUSIVE),
                None,
            )?;
            let req = device.get_buffer_memory_requirements(buffer);
            let allocation = mgr
                .allocator
                .as_mut()
                .context("Allocator dropped")?
                .allocate(&AllocationCreateDesc {
                    name,
                    requirements: req,
                    location: MemoryLocation::GpuOnly,
                    linear: true,
                    allocation_scheme: AllocationScheme::GpuAllocatorManaged,
                })?;
            device.bind_buffer_memory(buffer, allocation.memory(), allocation.offset())?;
            mgr.stats.allocated_bytes += req.size;
            mgr.stats.device_local_bytes += req.size;
            mgr.stats.live_buffers += 1;
            Ok(AllocatedBuffer {
                buffer,
                allocation: Some(allocation),
                size,
                host_visible: false,
            })
        };

        let gpu_vb = alloc_gpu_buf(self, vb_name, vb_size, vk::BufferUsageFlags::VERTEX_BUFFER)?;
        let gpu_ib = alloc_gpu_buf(self, ib_name, ib_size, vk::BufferUsageFlags::INDEX_BUFFER)?;

        let cmd = device.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )?[0];
        device.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        let vb_region = [vk::BufferCopy::default()
            .src_offset(0)
            .dst_offset(0)
            .size(vb_bytes.len() as vk::DeviceSize)];
        let ib_region = [vk::BufferCopy::default()
            .src_offset(0)
            .dst_offset(0)
            .size(ib_bytes.len() as vk::DeviceSize)];
        device.cmd_copy_buffer(cmd, staging_vb.buffer, gpu_vb.buffer, &vb_region);
        device.cmd_copy_buffer(cmd, staging_ib.buffer, gpu_ib.buffer, &ib_region);
        mesh_transfer_barrier(device, cmd);
        device.end_command_buffer(cmd)?;

        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        device.reset_fences(&[transfer_fence])?;
        device.queue_submit(queue, &submit, transfer_fence)?;
        device.wait_for_fences(&[transfer_fence], true, u64::MAX)?;
        device.free_command_buffers(command_pool, &cmds);

        // The transfer fence has completed and the command buffer no longer owns these buffers.
        self.free_buffer_immediate(device, staging_vb);
        self.free_buffer_immediate(device, staging_ib);

        Ok((gpu_vb, gpu_ib))
    }

    /// Allocates an uninitialized `DEVICE_LOCAL` buffer for truly non-blocking `VulkanStagingRing` copy (Mandato 11B §7).
    pub unsafe fn alloc_device_local_buffer(
        &mut self,
        device: &ash::Device,
        name: &str,
        byte_len: usize,
        usage: vk::BufferUsageFlags,
    ) -> Result<AllocatedBuffer> {
        let size = (byte_len as vk::DeviceSize).max(16);
        let buffer = device.create_buffer(
            &vk::BufferCreateInfo::default()
                .size(size)
                .usage(usage | vk::BufferUsageFlags::TRANSFER_DST)
                .sharing_mode(vk::SharingMode::EXCLUSIVE),
            None,
        )?;
        let req = device.get_buffer_memory_requirements(buffer);
        let allocation = self
            .allocator
            .as_mut()
            .context("Allocator dropped")?
            .allocate(&AllocationCreateDesc {
                name,
                requirements: req,
                location: MemoryLocation::GpuOnly,
                linear: true,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            })?;
        device.bind_buffer_memory(buffer, allocation.memory(), allocation.offset())?;
        self.stats.allocated_bytes += req.size;
        self.stats.device_local_bytes += req.size;
        self.stats.live_buffers += 1;
        Ok(AllocatedBuffer {
            buffer,
            allocation: Some(allocation),
            size,
            host_visible: false,
        })
    }

    /// Uploads a pre-compressed `CookedBcnTexture` (BC1/BC4/BC5 with full pre-baked mip chain)
    /// directly into `GpuOnly` sub-allocated VRAM in a single command buffer submit!
    /// Eliminates runtime `vkCmdBlitImage` mipmap generation and reduces VRAM by 75%–87.5%.
    pub(crate) unsafe fn create_bcn_image(
        &mut self,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        queue: vk::Queue,
        name: &str,
        tex: &engine_assets::texture_bcn::CookedBcnTexture,
        srgb: bool,
    ) -> Result<AllocatedImage> {
        let vk_format = match tex.format {
            engine_assets::texture_bcn::BcnFormat::Bc1RgbaSrgb if srgb => {
                vk::Format::BC1_RGBA_SRGB_BLOCK
            }
            engine_assets::texture_bcn::BcnFormat::Bc1RgbaSrgb => vk::Format::BC1_RGBA_UNORM_BLOCK,
            engine_assets::texture_bcn::BcnFormat::Bc4Unorm => vk::Format::BC4_UNORM_BLOCK,
            engine_assets::texture_bcn::BcnFormat::Bc5Unorm => vk::Format::BC5_UNORM_BLOCK,
        };
        self.create_sampled_mip_image(
            device,
            command_pool,
            queue,
            name,
            [tex.width, tex.height],
            vk_format,
            &tex.mips,
        )
    }

    /// Uploads a complete CPU-generated mip chain, including uncompressed RGBA8.
    pub(crate) unsafe fn create_sampled_mip_image(
        &mut self,
        device: &ash::Device,
        command_pool: vk::CommandPool,
        queue: vk::Queue,
        name: &str,
        [width, height]: [u32; 2],
        vk_format: vk::Format,
        mips: &[Vec<u8>],
    ) -> Result<AllocatedImage> {
        let mip_levels = mips.len() as u32;
        let total_bytes: usize = mips.iter().map(|m| m.len()).sum();
        let mut flat = Vec::with_capacity(total_bytes);
        let mut copy_regions = Vec::with_capacity(mips.len());
        for (level, mip_bytes) in mips.iter().enumerate() {
            let offset = flat.len() as vk::DeviceSize;
            flat.extend_from_slice(mip_bytes);
            let (mw, mh) = ((width >> level).max(1), (height >> level).max(1));
            copy_regions.push(
                vk::BufferImageCopy::default()
                    .buffer_offset(offset)
                    .image_subresource(
                        vk::ImageSubresourceLayers::default()
                            .aspect_mask(vk::ImageAspectFlags::COLOR)
                            .mip_level(level as u32)
                            .base_array_layer(0)
                            .layer_count(1),
                    )
                    .image_extent(vk::Extent3D {
                        width: mw,
                        height: mh,
                        depth: 1,
                    }),
            );
        }

        let staging = self.create_host_buffer(
            device,
            "sampled_mips_staging",
            &flat,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?;

        let image = match device.create_image(
            &vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(vk_format)
                .extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                })
                .mip_levels(mip_levels)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .initial_layout(vk::ImageLayout::UNDEFINED),
            None,
        ) {
            Ok(image) => image,
            Err(error) => {
                self.free_buffer_immediate(device, staging);
                return Err(error.into());
            }
        };
        let req = device.get_image_memory_requirements(image);
        let allocation = self
            .allocator
            .as_mut()
            .context("Allocator dropped")?
            .allocate(&AllocationCreateDesc {
                name,
                requirements: req,
                location: MemoryLocation::GpuOnly,
                linear: false,
                allocation_scheme: AllocationScheme::GpuAllocatorManaged,
            })?;
        device.bind_image_memory(image, allocation.memory(), allocation.offset())?;

        let cmd = device.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1),
        )?[0];
        device.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        let full_range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .base_mip_level(0)
            .level_count(mip_levels)
            .base_array_layer(0)
            .layer_count(1);
        let to_dst = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(full_range)
            .src_access_mask(vk::AccessFlags::empty())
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
        device.cmd_copy_buffer_to_image(
            cmd,
            staging.buffer,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &copy_regions,
        );
        let to_read = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(full_range)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::COMPUTE_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[to_read],
        );
        device.end_command_buffer(cmd)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        device.queue_submit(queue, &submit, vk::Fence::null())?;
        device.queue_wait_idle(queue)?;
        device.free_command_buffers(command_pool, &cmds);

        self.free_buffer_immediate(device, staging);

        let view = device.create_image_view(
            &vk::ImageViewCreateInfo::default()
                .image(image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(vk_format)
                .subresource_range(full_range),
            None,
        )?;

        self.stats.allocated_bytes += req.size;
        self.stats.device_local_bytes += req.size;
        self.stats.texture_vram_bytes += req.size;
        self.stats.live_images += 1;
        Ok(AllocatedImage {
            image,
            allocation: Some(allocation),
            view,
        })
    }

    /// Schedules a GPU buffer for safe destruction once `completed_frame >= retire_frame` (zero `device_wait_idle()`!).
    pub(crate) fn defer_free_buffer(&mut self, retire_frame: u64, buf: AllocatedBuffer) {
        self.deferred_buffers.push((retire_frame, buf));
    }

    /// Schedules a GPU image + view for safe destruction once `completed_frame >= retire_frame`.
    pub(crate) fn defer_free_image(&mut self, retire_frame: u64, img: AllocatedImage) {
        self.deferred_images.push((retire_frame, img));
    }

    /// Destroys all deferred buffers & images whose GPU frame has completed.
    pub(crate) unsafe fn drain_deferred(&mut self, device: &ash::Device, completed_frame: u64) {
        let mut index = 0;
        while index < self.deferred_buffers.len() {
            if completed_frame >= self.deferred_buffers[index].0 {
                let (_, buf) = self.deferred_buffers.swap_remove(index);
                self.free_buffer_immediate(device, buf);
            } else {
                index += 1;
            }
        }

        let mut index = 0;
        while index < self.deferred_images.len() {
            if completed_frame >= self.deferred_images[index].0 {
                let (_, img) = self.deferred_images.swap_remove(index);
                self.free_image_immediate(device, img);
            } else {
                index += 1;
            }
        }
    }

    /// Immediately destroys an `AllocatedImage` and returns its sub-allocation to `gpu-allocator`.
    pub(crate) unsafe fn free_image_immediate(
        &mut self,
        device: &ash::Device,
        mut img: AllocatedImage,
    ) {
        if img.view != vk::ImageView::null() {
            device.destroy_image_view(img.view, None);
        }
        if img.image != vk::Image::null() {
            device.destroy_image(img.image, None);
        }
        if let Some(alloc) = img.allocation.take() {
            let sz = alloc.size();
            if let Some(allocator) = self.allocator.as_mut() {
                let _ = allocator.free(alloc);
            }
            self.stats.allocated_bytes = self.stats.allocated_bytes.saturating_sub(sz);
            self.stats.device_local_bytes = self.stats.device_local_bytes.saturating_sub(sz);
            self.stats.texture_vram_bytes = self.stats.texture_vram_bytes.saturating_sub(sz);
            self.stats.live_images = self.stats.live_images.saturating_sub(1);
        }
    }

    /// Immediately destroys a buffer and returns its sub-allocation to `gpu-allocator`.
    pub(crate) unsafe fn free_buffer_immediate(
        &mut self,
        device: &ash::Device,
        mut buf: AllocatedBuffer,
    ) {
        device.destroy_buffer(buf.buffer, None);
        if let Some(alloc) = buf.allocation.take() {
            let sz = alloc.size();
            if let Some(allocator) = self.allocator.as_mut() {
                let _ = allocator.free(alloc);
            }
            self.stats.allocated_bytes = self.stats.allocated_bytes.saturating_sub(sz);
            if buf.host_visible {
                self.stats.host_visible_bytes = self.stats.host_visible_bytes.saturating_sub(sz);
            } else {
                self.stats.device_local_bytes = self.stats.device_local_bytes.saturating_sub(sz);
            }
            self.stats.live_buffers = self.stats.live_buffers.saturating_sub(1);
        }
    }

    /// Drains all remaining deferred buffers and drops the `gpu-allocator` instance before `vkDestroyDevice`.
    pub(crate) unsafe fn shutdown(&mut self, device: &ash::Device) {
        self.drain_deferred(device, u64::MAX);
        self.allocator.take();
    }
}
