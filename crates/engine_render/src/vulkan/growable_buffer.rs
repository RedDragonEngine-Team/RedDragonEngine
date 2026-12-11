//! Zero-Stall Growable Host-Visible Vulkan Buffer (`GrowableGpuBuffer`).
//! Eliminates per-frame `vkCreateBuffer` / `vkAllocateMemory` / `vkFreeMemory` churn
//! for dynamic UI (`egui`) and Niagara particle geometry by growing geometrically (2x)
//! and performing fast in-place `memcpy` uploads whenever capacity is sufficient.

use super::GpuBuffer;
use crate::vulkan_helpers::{create_buffer, destroy_buffer, upload_to_buffer};
use anyhow::Result;
use ash::vk;
use std::ops::Range;

const DIRTY_CHUNK_BYTES: usize = 256;
const MAX_DIRTY_RANGES: usize = 32;

#[derive(Default)]
pub(super) struct BufferDelta {
    pub bytes: usize,
    pub copies: usize,
    pub allocation: bool,
}

pub(super) fn dirty_buffer_ranges(
    previous: &[u8],
    next: &[u8],
    ranges: &mut [Range<usize>; MAX_DIRTY_RANGES],
) -> Option<usize> {
    let mut count = 0;
    let mut changed_bytes = 0;
    for (index, chunk) in next.chunks(DIRTY_CHUNK_BYTES).enumerate() {
        let start = index * DIRTY_CHUNK_BYTES;
        let end = start + chunk.len();
        if previous.get(start..end) == Some(chunk) {
            continue;
        }
        changed_bytes += chunk.len();
        if changed_bytes > next.len() / 2 {
            return None;
        }
        if count > 0 && ranges[count - 1].end == start {
            ranges[count - 1].end = end;
        } else {
            *ranges.get_mut(count)? = start..end;
            count += 1;
        }
    }
    Some(count)
}

pub struct GrowableGpuBuffer {
    buffer: Option<GpuBuffer>,
    usage: vk::BufferUsageFlags,
}

impl GrowableGpuBuffer {
    pub fn new(usage: vk::BufferUsageFlags) -> Self {
        Self {
            buffer: None,
            usage,
        }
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
            let cap = (needed * 2).max(16 * 1024);
            let new_buf = create_buffer(instance, physical_device, device, cap, self.usage)?;
            if let Err(error) = upload_to_buffer(device, &new_buf, bytes) {
                destroy_buffer(device, new_buf);
                return Err(error);
            }
            let handle = new_buf.buffer;
            if let Some(old) = self.buffer.replace(new_buf) {
                destroy_buffer(device, old);
            }
            Ok(Some(handle))
        } else if let Some(b) = &self.buffer {
            upload_to_buffer(device, b, bytes)?;
            Ok(Some(b.buffer))
        } else {
            Ok(None)
        }
    }

    /// Uploads changed chunks into an idle frame slot. The shadow is updated only after success.
    /// The caller must wait for every submission using this buffer before writing or replacing it.
    pub(super) unsafe fn upload_delta(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        shadow: &mut Vec<u8>,
        next: &[u8],
    ) -> Result<BufferDelta> {
        if next.is_empty() {
            shadow.clear();
            return Ok(BufferDelta::default());
        }
        let buffer = self
            .buffer
            .as_ref()
            .filter(|buffer| buffer.size >= next.len() as u64);
        let mut ranges = std::array::from_fn(|_| 0..0);
        if let Some((buffer, count)) = buffer.and_then(|buffer| {
            dirty_buffer_ranges(shadow, next, &mut ranges).map(|count| (buffer, count))
        }) {
            if count == 0 {
                shadow.truncate(next.len());
                return Ok(BufferDelta::default());
            }
            // Memory is coherent and the slot fence has signaled. Map at offset zero once,
            // then copy the planned byte spans before the next submission owns this slot.
            let mapped = device.map_memory(
                buffer.memory,
                0,
                next.len() as u64,
                vk::MemoryMapFlags::empty(),
            )?;
            let mut transferred = 0;
            shadow.resize(next.len(), 0);
            for range in &ranges[..count] {
                let part = &next[range.clone()];
                std::ptr::copy_nonoverlapping(
                    part.as_ptr(),
                    mapped.cast::<u8>().add(range.start),
                    part.len(),
                );
                shadow[range.clone()].copy_from_slice(part);
                transferred += part.len();
            }
            device.unmap_memory(buffer.memory);
            return Ok(BufferDelta {
                bytes: transferred,
                copies: count,
                allocation: false,
            });
        }

        let allocated = buffer.is_none();
        self.upload(instance, physical_device, device, next)?;
        shadow.clear();
        shadow.extend_from_slice(next);
        Ok(BufferDelta {
            bytes: next.len(),
            copies: 1,
            allocation: allocated,
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_delta_preserves_unchanged_chunks_and_merges_adjacent_changes() {
        let previous = vec![0; DIRTY_CHUNK_BYTES * 8];
        let mut next = previous.clone();
        next[DIRTY_CHUNK_BYTES + 1] = 1;
        next[DIRTY_CHUNK_BYTES * 2] = 2;
        next[DIRTY_CHUNK_BYTES * 6] = 3;
        let mut ranges = std::array::from_fn(|_| 0..0);
        assert_eq!(dirty_buffer_ranges(&previous, &next, &mut ranges), Some(2));
        assert_eq!(ranges[0], DIRTY_CHUNK_BYTES..DIRTY_CHUNK_BYTES * 3);
        assert_eq!(ranges[1], DIRTY_CHUNK_BYTES * 6..DIRTY_CHUNK_BYTES * 7);
        assert_eq!(dirty_buffer_ranges(&next, &next, &mut ranges), Some(0));
    }

    #[test]
    fn ui_delta_uses_full_copy_for_dense_or_highly_fragmented_changes() {
        let previous = vec![0; DIRTY_CHUNK_BYTES * 100];
        let mut next = vec![1; previous.len()];
        let mut ranges = std::array::from_fn(|_| 0..0);
        assert_eq!(dirty_buffer_ranges(&previous, &next, &mut ranges), None);
        next.fill(0);
        for index in 0..=MAX_DIRTY_RANGES {
            next[index * DIRTY_CHUNK_BYTES * 2] = 1;
        }
        assert_eq!(dirty_buffer_ranges(&previous, &next, &mut ranges), None);
    }
}
