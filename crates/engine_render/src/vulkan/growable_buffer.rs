//! Zero-Stall Growable Host-Visible Vulkan Buffer (`GrowableGpuBuffer`).
//! Eliminates per-frame `vkCreateBuffer` / `vkAllocateMemory` / `vkFreeMemory` churn
//! for dynamic UI (`egui`) and Niagara particle geometry by growing geometrically (2x)
//! and performing fast in-place `memcpy` uploads whenever capacity is sufficient.

use super::GpuBuffer;
use crate::vulkan_helpers::{create_buffer, destroy_buffer, upload_to_buffer};
use anyhow::Result;
use ash::vk;

pub struct GrowableGpuBuffer {
    buffer: Option<GpuBuffer>,
    usage: vk::BufferUsageFlags,
}

impl GrowableGpuBuffer {
    pub fn new(usage: vk::BufferUsageFlags) -> Self {
        Self { buffer: None, usage }
    }

    /// Uploads `bytes` in-place if the existing buffer has enough capacity; otherwise
    /// allocates a new buffer with 2x headroom (min 16 KB) and uploads.
    pub unsafe fn upload(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        bytes: &[u8],
    ) -> Result<Option<vk::Buffer>> {
        if bytes.is_empty() {
            return Ok(self.buffer.as_ref().map(|b| b.buffer));
        }
        let needed = bytes.len() as vk::DeviceSize;
        let needs_alloc = match &self.buffer {
            Some(b) => needed > b.size,
            None => true,
        };
        if needs_alloc {
            if let Some(old) = self.buffer.take() {
                destroy_buffer(device, old);
            }
            let cap = (needed * 2).max(16 * 1024);
            let new_buf = create_buffer(instance, physical_device, device, cap, self.usage)?;
            upload_to_buffer(device, &new_buf, bytes)?;
            let handle = new_buf.buffer;
            self.buffer = Some(new_buf);
            Ok(Some(handle))
        } else if let Some(b) = &self.buffer {
            upload_to_buffer(device, b, bytes)?;
            Ok(Some(b.buffer))
        } else {
            Ok(None)
        }
    }

    pub fn raw(&self) -> Option<vk::Buffer> {
        self.buffer.as_ref().map(|b| b.buffer)
    }

    pub unsafe fn destroy(&mut self, device: &ash::Device) {
        if let Some(old) = self.buffer.take() {
            destroy_buffer(device, old);
        }
    }
}
