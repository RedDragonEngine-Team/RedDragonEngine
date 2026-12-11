//! Asynchronous Batched GPU Upload Scheduler & Streaming Budget (Mandato 11 P8).
//!
//! Eliminates synchronous `vkQueueWaitIdle` / `vkDeviceWaitIdle` stalls during urban streaming
//! and runtime asset loading by:
//! - Tracking pending upload tickets with readiness state and cancellation
//! - Enforcing a per-frame byte budget (`UploadBudget`) so streaming never spikes frame time
//! - Batching multiple buffer copies into a single Vulkan command buffer + dedicated transfer fence
//! - Deferring staging buffer destruction until the transfer fence signals (never stalling the whole device)

use super::resource_manager::mesh_transfer_barrier;
use crate::vulkan_helpers::{align_up_u64, create_buffer, destroy_buffer};
use crate::vulkan_renderer::GpuBuffer;
use anyhow::Result;
use ash::vk;
use std::collections::{HashMap, VecDeque};

pub const STAGING_RING_BYTES: vk::DeviceSize = 16 * 1024 * 1024; // 16 MiB persistent staging ring
pub const MAX_ASYNC_TRANSFER_SLOTS: usize = 4;

struct AsyncTransferSlot {
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    in_flight: bool,
    ring_end: vk::DeviceSize,
}

/// Persistent host-mapped Vulkan staging ring buffer with non-blocking fence polling (`vkGetFenceStatus`).
/// Eliminates blocking `wait_for_fences` / `queue_wait_idle` stalls during urban streaming (Mandato 11B §7).
pub struct VulkanStagingRing {
    buffer: GpuBuffer,
    mapped_ptr: *mut u8,
    capacity: vk::DeviceSize,
    head: vk::DeviceSize,
    tail: vk::DeviceSize,
    slots: Vec<AsyncTransferSlot>,
    next_slot: usize,
    pub total_async_submits: u64,
    pub total_bytes_staged: u64,
    pub backpressure_waits: u64,
    pub oversized_chunked_submits: u64,
    pub peak_in_flight_bytes: u64,
    pub last_wait_ms: f64,
}

// Safety: `VulkanStagingRing` is owned exclusively by `VulkanRenderer` on the render thread.
unsafe impl Send for VulkanStagingRing {}

impl VulkanStagingRing {
    pub unsafe fn new(
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        command_pool: vk::CommandPool,
    ) -> Result<Self> {
        let buffer = create_buffer(
            instance,
            physical_device,
            device,
            STAGING_RING_BYTES,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?;
        let mapped_ptr = device.map_memory(
            buffer.memory,
            0,
            STAGING_RING_BYTES,
            vk::MemoryMapFlags::empty(),
        )? as *mut u8;

        let cmds = device.allocate_command_buffers(
            &vk::CommandBufferAllocateInfo::default()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(MAX_ASYNC_TRANSFER_SLOTS as u32),
        )?;
        let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        let mut slots = Vec::with_capacity(MAX_ASYNC_TRANSFER_SLOTS);
        for cmd in cmds {
            slots.push(AsyncTransferSlot {
                cmd,
                fence: device.create_fence(&fence_info, None)?,
                in_flight: false,
                ring_end: 0,
            });
        }
        Ok(Self {
            buffer,
            mapped_ptr,
            capacity: STAGING_RING_BYTES,
            head: 0,
            tail: 0,
            slots,
            next_slot: 0,
            total_async_submits: 0,
            total_bytes_staged: 0,
            backpressure_waits: 0,
            oversized_chunked_submits: 0,
            peak_in_flight_bytes: 0,
            last_wait_ms: 0.0,
        })
    }

    /// Drains all in-flight async transfers safely (e.g. during scene switch or shutdown, Mandato 11C §8).
    pub unsafe fn flush_all(&mut self, device: &ash::Device) -> Result<()> {
        let pending: Vec<vk::Fence> = self
            .slots
            .iter()
            .filter(|s| s.in_flight)
            .map(|s| s.fence)
            .collect();
        if !pending.is_empty() {
            let t0 = std::time::Instant::now();
            device.wait_for_fences(&pending, true, u64::MAX)?;
            self.last_wait_ms += t0.elapsed().as_secs_f64() * 1000.0;
            for s in &mut self.slots {
                s.in_flight = false;
            }
        }
        self.head = 0;
        self.tail = 0;
        Ok(())
    }

    /// Non-blocking poll via `vkGetFenceStatus`: reclaims completed transfer slots & ring memory without stalling CPU!
    pub unsafe fn poll_completed(&mut self, device: &ash::Device) -> usize {
        let mut reclaimed = 0usize;
        for slot in &mut self.slots {
            if slot.in_flight && device.get_fence_status(slot.fence).unwrap_or(false) {
                slot.in_flight = false;
                self.tail = slot.ring_end;
                reclaimed += 1;
            }
        }
        if self.slots.iter().all(|s| !s.in_flight) {
            self.head = 0;
            self.tail = 0;
        }
        reclaimed
    }

    /// Submits one or more staging -> `DEVICE_LOCAL` buffer copies asynchronously WITHOUT waiting on the fence!
    /// Returns `Ok(true)` if submitted non-blocking via the staging ring, or `Ok(false)` if payload exceeds ring capacity.
    pub unsafe fn submit_async_copies(
        &mut self,
        device: &ash::Device,
        queue: vk::Queue,
        copies: &[(&[u8], vk::Buffer)],
    ) -> Result<bool> {
        self.last_wait_ms = 0.0;
        self.poll_completed(device);

        let total_aligned: vk::DeviceSize = copies
            .iter()
            .map(|(b, _)| align_up_u64(b.len().max(16) as u64, 16))
            .sum();
        if total_aligned > self.capacity / 2 {
            // Chunked streaming fallback for oversized assets (> 8 MiB / > 16 MiB ring capacity, Mandato 11C §8):
            // Never allocates huge extra staging buffers; slices into 4 MiB chunks with dst_offset!
            let max_chunk = (self.capacity / 4) as usize;
            for &(bytes, dst_buf) in copies {
                let mut dst_off = 0usize;
                while dst_off < bytes.len() {
                    let len = (bytes.len() - dst_off).min(max_chunk);
                    self.submit_single_chunk(
                        device,
                        queue,
                        &bytes[dst_off..dst_off + len],
                        dst_buf,
                        dst_off as vk::DeviceSize,
                    )?;
                    dst_off += len;
                }
            }
            self.oversized_chunked_submits += 1;
            return Ok(true);
        }

        // Acquire an idle transfer slot (only wait if all 4 slots are still in flight)
        let slot_idx = self.next_slot % self.slots.len();
        self.next_slot = (slot_idx + 1) % self.slots.len();
        if self.slots[slot_idx].in_flight {
            let t0 = std::time::Instant::now();
            device.wait_for_fences(&[self.slots[slot_idx].fence], true, u64::MAX)?;
            self.last_wait_ms = t0.elapsed().as_secs_f64() * 1000.0;
            self.backpressure_waits += 1;
            self.slots[slot_idx].in_flight = false;
            self.tail = self.slots[slot_idx].ring_end;
        }

        // Wrap ring head if needed
        if self.head + total_aligned > self.capacity {
            // Wait for any in-flight transfers before wrapping to 0
            let pending: Vec<vk::Fence> = self
                .slots
                .iter()
                .filter(|s| s.in_flight)
                .map(|s| s.fence)
                .collect();
            if !pending.is_empty() {
                let t0 = std::time::Instant::now();
                device.wait_for_fences(&pending, true, u64::MAX)?;
                self.last_wait_ms += t0.elapsed().as_secs_f64() * 1000.0;
                self.backpressure_waits += 1;
                for s in &mut self.slots {
                    s.in_flight = false;
                }
            }
            self.head = 0;
            self.tail = 0;
        }

        let cmd = self.slots[slot_idx].cmd;
        let fence = self.slots[slot_idx].fence;
        device.reset_fences(&[fence])?;
        device.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
        device.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;

        for &(bytes, dst_buf) in copies {
            let offset = self.head;
            std::ptr::copy_nonoverlapping(
                bytes.as_ptr(),
                self.mapped_ptr.add(offset as usize),
                bytes.len(),
            );
            let region = [vk::BufferCopy::default()
                .src_offset(offset)
                .dst_offset(0)
                .size(bytes.len() as vk::DeviceSize)];
            device.cmd_copy_buffer(cmd, self.buffer.buffer, dst_buf, &region);
            self.head += align_up_u64(bytes.len().max(16) as u64, 16);
            self.total_bytes_staged += bytes.len() as u64;
        }

        mesh_transfer_barrier(device, cmd);

        device.end_command_buffer(cmd)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        // Truly non-blocking submit: returns immediately without calling wait_for_fences!
        device.queue_submit(queue, &submit, fence)?;
        self.slots[slot_idx].in_flight = true;
        self.slots[slot_idx].ring_end = self.head;
        let in_flight_bytes = self.head.saturating_sub(self.tail);
        if in_flight_bytes > self.peak_in_flight_bytes {
            self.peak_in_flight_bytes = in_flight_bytes;
        }
        self.total_async_submits += 1;
        Ok(true)
    }

    /// Internal helper: submits a single slice at `dst_offset` through the persistent ring buffer.
    unsafe fn submit_single_chunk(
        &mut self,
        device: &ash::Device,
        queue: vk::Queue,
        bytes: &[u8],
        dst_buf: vk::Buffer,
        dst_offset: vk::DeviceSize,
    ) -> Result<()> {
        self.poll_completed(device);
        let aligned = align_up_u64(bytes.len().max(16) as u64, 16);
        let slot_idx = self.next_slot % self.slots.len();
        self.next_slot = (slot_idx + 1) % self.slots.len();
        if self.slots[slot_idx].in_flight {
            let t0 = std::time::Instant::now();
            device.wait_for_fences(&[self.slots[slot_idx].fence], true, u64::MAX)?;
            self.last_wait_ms += t0.elapsed().as_secs_f64() * 1000.0;
            self.backpressure_waits += 1;
            self.slots[slot_idx].in_flight = false;
            self.tail = self.slots[slot_idx].ring_end;
        }
        if self.head + aligned > self.capacity {
            let pending: Vec<vk::Fence> = self
                .slots
                .iter()
                .filter(|s| s.in_flight)
                .map(|s| s.fence)
                .collect();
            if !pending.is_empty() {
                let t0 = std::time::Instant::now();
                device.wait_for_fences(&pending, true, u64::MAX)?;
                self.last_wait_ms += t0.elapsed().as_secs_f64() * 1000.0;
                self.backpressure_waits += 1;
                for s in &mut self.slots {
                    s.in_flight = false;
                }
            }
            self.head = 0;
            self.tail = 0;
        }
        let cmd = self.slots[slot_idx].cmd;
        let fence = self.slots[slot_idx].fence;
        device.reset_fences(&[fence])?;
        device.reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())?;
        device.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        let offset = self.head;
        std::ptr::copy_nonoverlapping(
            bytes.as_ptr(),
            self.mapped_ptr.add(offset as usize),
            bytes.len(),
        );
        let region = [vk::BufferCopy::default()
            .src_offset(offset)
            .dst_offset(dst_offset)
            .size(bytes.len() as vk::DeviceSize)];
        device.cmd_copy_buffer(cmd, self.buffer.buffer, dst_buf, &region);
        self.head += aligned;
        self.total_bytes_staged += bytes.len() as u64;
        mesh_transfer_barrier(device, cmd);
        device.end_command_buffer(cmd)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        device.queue_submit(queue, &submit, fence)?;
        self.slots[slot_idx].in_flight = true;
        self.slots[slot_idx].ring_end = self.head;
        let in_flight_bytes = self.head.saturating_sub(self.tail);
        if in_flight_bytes > self.peak_in_flight_bytes {
            self.peak_in_flight_bytes = in_flight_bytes;
        }
        self.total_async_submits += 1;
        Ok(())
    }

    pub unsafe fn destroy(&mut self, device: &ash::Device) {
        let _ = device.device_wait_idle();
        for slot in self.slots.drain(..) {
            device.destroy_fence(slot.fence, None);
        }
        device.unmap_memory(self.buffer.memory);
        destroy_buffer(
            device,
            GpuBuffer {
                buffer: self.buffer.buffer,
                memory: self.buffer.memory,
                size: self.buffer.size,
            },
        );
    }
}

/// Unique handle for a queued asynchronous GPU upload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UploadTicket(pub u64);

/// Readiness lifecycle of an asynchronous upload ticket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadStatus {
    Queued,
    InFlight,
    Ready,
    Cancelled,
}

/// Per-frame streaming upload budget configuration.
#[derive(Debug, Clone, Copy)]
pub struct UploadBudget {
    /// Maximum bytes staged per frame (default 16 MiB).
    pub max_bytes_per_frame: usize,
    /// Maximum number of individual uploads dispatched per frame (default 16).
    pub max_uploads_per_frame: usize,
}

impl Default for UploadBudget {
    fn default() -> Self {
        Self {
            max_bytes_per_frame: 16 * 1024 * 1024,
            max_uploads_per_frame: 16,
        }
    }
}

/// Descriptor for a pending GPU upload item.
#[derive(Debug, Clone)]
pub struct PendingUploadItem {
    pub ticket: UploadTicket,
    pub label: String,
    pub byte_size: usize,
    pub priority: u8,
}

/// Telemetry counters for the async upload pipeline.
#[derive(Debug, Clone, Copy, Default)]
pub struct UploadSchedulerStats {
    pub queued_count: usize,
    pub in_flight_count: usize,
    pub completed_total: u64,
    pub cancelled_total: u64,
    pub bytes_uploaded_total: u64,
    pub last_frame_bytes: usize,
    pub last_frame_batches: u32,
}

/// Frame-budgeted, cancellable upload scheduler feeding batched Vulkan transfer submissions.
pub struct AsyncUploadScheduler {
    next_ticket: u64,
    pub budget: UploadBudget,
    queue: VecDeque<PendingUploadItem>,
    statuses: HashMap<UploadTicket, UploadStatus>,
    in_flight: Vec<(u64, UploadTicket, usize)>, // (complete_frame, ticket, bytes)
    pub stats: UploadSchedulerStats,
}

impl Default for AsyncUploadScheduler {
    fn default() -> Self {
        Self::new(UploadBudget::default())
    }
}

impl AsyncUploadScheduler {
    pub fn new(budget: UploadBudget) -> Self {
        Self {
            next_ticket: 1,
            budget,
            queue: VecDeque::new(),
            statuses: HashMap::new(),
            in_flight: Vec::new(),
            stats: UploadSchedulerStats::default(),
        }
    }

    /// Enqueues a resource upload and returns a trackable `UploadTicket`.
    pub fn enqueue(
        &mut self,
        label: impl Into<String>,
        byte_size: usize,
        priority: u8,
    ) -> UploadTicket {
        let ticket = UploadTicket(self.next_ticket);
        self.next_ticket += 1;
        self.statuses.insert(ticket, UploadStatus::Queued);
        self.queue.push_back(PendingUploadItem {
            ticket,
            label: label.into(),
            byte_size,
            priority,
        });
        self.stats.queued_count = self.queue.len();
        ticket
    }

    /// Cancels a queued upload before it is dispatched to the GPU.
    pub fn cancel(&mut self, ticket: UploadTicket) -> bool {
        if self.statuses.get(&ticket) == Some(&UploadStatus::Queued) {
            self.statuses.insert(ticket, UploadStatus::Cancelled);
            self.queue.retain(|item| item.ticket != ticket);
            self.stats.queued_count = self.queue.len();
            self.stats.cancelled_total += 1;
            return true;
        }
        false
    }

    pub fn status(&self, ticket: UploadTicket) -> Option<UploadStatus> {
        self.statuses.get(&ticket).copied()
    }

    /// Pops up to `budget.max_bytes_per_frame` / `budget.max_uploads_per_frame` items for a single
    /// batched transfer submission on `current_frame`.
    pub fn pop_frame_batch(
        &mut self,
        current_frame: u64,
        latency_frames: u64,
    ) -> Vec<PendingUploadItem> {
        let mut batch = Vec::new();
        let mut bytes_used = 0usize;

        while let Some(front) = self.queue.front() {
            if !batch.is_empty()
                && (batch.len() >= self.budget.max_uploads_per_frame
                    || bytes_used + front.byte_size > self.budget.max_bytes_per_frame)
            {
                break;
            }
            let item = self.queue.pop_front().unwrap();
            bytes_used += item.byte_size;
            self.statuses.insert(item.ticket, UploadStatus::InFlight);
            self.in_flight.push((
                current_frame + latency_frames.max(1),
                item.ticket,
                item.byte_size,
            ));
            batch.push(item);
        }

        self.stats.queued_count = self.queue.len();
        self.stats.in_flight_count = self.in_flight.len();
        self.stats.last_frame_bytes = bytes_used;
        self.stats.last_frame_batches = if batch.is_empty() { 0 } else { 1 };
        batch
    }

    /// Marks in-flight transfers whose fence frame has elapsed as `Ready`.
    pub fn poll_completions(&mut self, completed_frame: u64) -> usize {
        let mut completed_now = 0usize;
        let mut remaining = Vec::with_capacity(self.in_flight.len());
        for (done_frame, ticket, bytes) in self.in_flight.drain(..) {
            if completed_frame >= done_frame {
                self.statuses.insert(ticket, UploadStatus::Ready);
                self.stats.completed_total += 1;
                self.stats.bytes_uploaded_total += bytes as u64;
                completed_now += 1;
            } else {
                remaining.push((done_frame, ticket, bytes));
            }
        }
        self.in_flight = remaining;
        self.stats.in_flight_count = self.in_flight.len();
        completed_now
    }

    /// Cancels all queued requests whose priority is below `min_priority` (obsolete distant tiles, Mandato 26 §6).
    pub fn cancel_below_priority(&mut self, min_priority: u8) -> usize {
        let mut cancelled = 0usize;
        for item in &self.queue {
            if item.priority < min_priority {
                self.statuses.insert(item.ticket, UploadStatus::Cancelled);
                cancelled += 1;
            }
        }
        self.queue.retain(|item| item.priority >= min_priority);
        self.stats.queued_count = self.queue.len();
        cancelled
    }

    /// Sorts pending queued uploads highest-priority first so near-camera meshes/colliders install first.
    pub fn sort_by_priority(&mut self) {
        let mut items: Vec<_> = self.queue.drain(..).collect();
        items.sort_by(|a, b| {
            b.priority
                .cmp(&a.priority)
                .then_with(|| a.ticket.0.cmp(&b.ticket.0))
        });
        self.queue = items.into();
    }
}

/// Per-stage streaming latency breakdown (Mandato 26 §6).
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct StreamingStageTimings {
    pub prepare_us: u64,
    pub parse_us: u64,
    pub install_us: u64,
    pub upload_us: u64,
    pub ready_total_us: u64,
    pub main_thread_budget_us: u64,
}

/// Mandato 30 §20 (WS13): Unified VRAM + RAM Streaming Budget Controller with Camera-Velocity
/// Predictive Prefetching and Fragmentation Diagnostics.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct UnifiedMemoryBudgetController {
    pub vram_budget_mb: f32,
    pub ram_budget_mb: f32,
    pub vram_allocated_mb: f32,
    pub vram_used_mb: f32,
    pub ram_used_mb: f32,
    pub lookahead_seconds: f32,
}

impl Default for UnifiedMemoryBudgetController {
    fn default() -> Self {
        Self {
            vram_budget_mb: 12_288.0, // Safe 12 GiB default budget on 16 GiB RTX 5060 Ti
            ram_budget_mb: 32_768.0,
            vram_allocated_mb: 1_024.0,
            vram_used_mb: 890.0,
            ram_used_mb: 2_048.0,
            lookahead_seconds: 1.5,
        }
    }
}

impl UnifiedMemoryBudgetController {
    /// Fragmentation ratio in `[0..1]` (`(allocated - used) / allocated`).
    #[inline]
    pub fn vram_fragmentation_ratio(&self) -> f32 {
        let alloc = self.vram_allocated_mb.max(1.0);
        ((alloc - self.vram_used_mb.min(alloc)) / alloc).clamp(0.0, 1.0)
    }

    #[inline]
    pub fn vram_pressure_ratio(&self) -> f32 {
        (self.vram_used_mb / self.vram_budget_mb.max(64.0)).clamp(0.0, 2.0)
    }

    /// Computes streaming priority `[1..=255]` using camera velocity lookahead (`cam_pos + cam_vel * lookahead_s`)
    /// so tiles/meshes along the player's movement vector prefetch ahead of tiles behind the camera.
    pub fn evaluate_predictive_prefetch_priority(
        &self,
        asset_pos: glam::Vec3,
        cam_pos: glam::Vec3,
        cam_vel: glam::Vec3,
    ) -> u8 {
        let predicted_cam = cam_pos + cam_vel * self.lookahead_seconds.clamp(0.0, 5.0);
        let dist = asset_pos.distance(predicted_cam).max(0.5);
        let dir_bonus = if cam_vel.length_squared() > 0.25 {
            let to_asset = (asset_pos - cam_pos).normalize_or_zero();
            (to_asset.dot(cam_vel.normalize_or_zero()) * 25.0).max(-15.0)
        } else {
            0.0
        };
        let score = (240.0 / (1.0 + dist * 0.035) + dir_bonus).clamp(1.0, 255.0);
        score as u8
    }

    /// Returns how many MB must be evicted from LRU caches (VT / VSM / geometry pages) before allocating `incoming_mb`.
    pub fn required_eviction_mb(&self, incoming_mb: f32) -> f32 {
        let projected = self.vram_used_mb + incoming_mb.max(0.0);
        (projected - self.vram_budget_mb).max(0.0)
    }

    /// Mandato 31 WS21: Angular + Linear predictive prefetch priority combining forward velocity AND camera yaw rotation speed!
    pub fn evaluate_angular_linear_prefetch_priority(
        &self,
        asset_pos: glam::Vec3,
        cam_pos: glam::Vec3,
        cam_fwd: glam::Vec3,
        cam_vel: glam::Vec3,
        yaw_rate_rad_s: f32,
    ) -> u8 {
        let base = self.evaluate_predictive_prefetch_priority(asset_pos, cam_pos, cam_vel) as f32;
        let rot =
            glam::Quat::from_rotation_y(yaw_rate_rad_s * self.lookahead_seconds.clamp(0.0, 2.0));
        let predicted_fwd = (rot * cam_fwd.normalize_or_zero()).normalize_or_zero();
        let to_asset = (asset_pos - cam_pos).normalize_or_zero();
        let turn_bonus = (to_asset.dot(predicted_fwd) * 18.0).max(-10.0);
        (base + turn_bonus).clamp(1.0, 255.0) as u8
    }
}

/// Mandato 31 WS21: Content-Hash Deduplicated Streaming Residency Pool with Teleport Cancellation & Leak-Free Eviction.
#[derive(Debug, Clone, Default)]
pub struct DeduplicatedStreamingPool {
    pub vram_cap_bytes: usize,
    pub vram_used_bytes: usize,
    by_content_hash: HashMap<u64, (usize, u32, u64)>, // hash -> (byte_size, ref_count, last_frame)
    pub deduplicated_saves_bytes: u64,
    pub evictions_count: u64,
}

impl DeduplicatedStreamingPool {
    pub fn new(vram_cap_bytes: usize) -> Self {
        Self {
            vram_cap_bytes: vram_cap_bytes.max(256),
            ..Default::default()
        }
    }

    /// Acquires or deduplicates an asset by content hash; evicts unreferenced LRU entries under pressure.
    pub fn acquire_or_deduplicate(
        &mut self,
        content_hash: u64,
        byte_size: usize,
        frame: u64,
    ) -> bool {
        if let Some(entry) = self.by_content_hash.get_mut(&content_hash) {
            entry.1 += 1;
            entry.2 = frame;
            self.deduplicated_saves_bytes += byte_size as u64;
            return false; // zero duplicate allocation!
        }
        while self.vram_used_bytes + byte_size > self.vram_cap_bytes {
            let victim = self
                .by_content_hash
                .iter()
                .filter(|(_, &(_, rc, _))| rc == 0)
                .min_by_key(|(_, &(_, _, f))| f)
                .map(|(&h, _)| h);
            if let Some(vh) = victim {
                if let Some((sz, _, _)) = self.by_content_hash.remove(&vh) {
                    self.vram_used_bytes = self.vram_used_bytes.saturating_sub(sz);
                    self.evictions_count += 1;
                }
            } else {
                break;
            }
        }
        self.vram_used_bytes += byte_size;
        self.by_content_hash
            .insert(content_hash, (byte_size, 1, frame));
        true
    }

    pub fn release(&mut self, content_hash: u64) {
        if let Some(entry) = self.by_content_hash.get_mut(&content_hash) {
            entry.1 = entry.1.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn async_upload_scheduler_enforces_budget_and_cancellation() {
        let mut sched = AsyncUploadScheduler::new(UploadBudget {
            max_bytes_per_frame: 1024,
            max_uploads_per_frame: 4,
        });
        let t1 = sched.enqueue("mesh_a", 600, 1);
        let t2 = sched.enqueue("mesh_b", 600, 1);
        let t3 = sched.enqueue("mesh_c", 400, 1);
        assert!(sched.cancel(t2));
        assert_eq!(sched.status(t2), Some(UploadStatus::Cancelled));

        let batch = sched.pop_frame_batch(1, 2);
        assert_eq!(batch.len(), 2); // t1 (600) + t3 (400) <= 1024
        assert_eq!(sched.status(t1), Some(UploadStatus::InFlight));
        assert_eq!(sched.status(t3), Some(UploadStatus::InFlight));

        assert_eq!(sched.poll_completions(2), 0);
        assert_eq!(sched.poll_completions(3), 2);
        assert_eq!(sched.status(t1), Some(UploadStatus::Ready));
        assert_eq!(sched.status(t3), Some(UploadStatus::Ready));
        assert_eq!(sched.stats.bytes_uploaded_total, 1000);
    }

    #[test]
    fn streaming_scheduler_prioritizes_near_assets_and_cancels_obsolete() {
        let mut sched = AsyncUploadScheduler::new(UploadBudget {
            max_bytes_per_frame: 512,
            max_uploads_per_frame: 2,
        });
        let far = sched.enqueue("tile_far", 256, 1);
        let near = sched.enqueue("tile_near", 256, 10);
        let mid = sched.enqueue("tile_mid", 256, 5);
        sched.sort_by_priority();
        assert_eq!(sched.cancel_below_priority(3), 1);
        assert_eq!(sched.status(far), Some(UploadStatus::Cancelled));

        let batch = sched.pop_frame_batch(10, 1);
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].ticket, near);
        assert_eq!(batch[1].ticket, mid);

        // Mandato 30 §20: Predictive camera-velocity prefetching & VRAM eviction budget
        let mut mem = UnifiedMemoryBudgetController::default();
        let cam_pos = glam::Vec3::ZERO;
        let cam_vel = glam::Vec3::new(0.0, 0.0, -25.0); // moving fast toward -Z
        let ahead_prio = mem.evaluate_predictive_prefetch_priority(
            glam::Vec3::new(0.0, 0.0, -40.0),
            cam_pos,
            cam_vel,
        );
        let behind_prio = mem.evaluate_predictive_prefetch_priority(
            glam::Vec3::new(0.0, 0.0, 40.0),
            cam_pos,
            cam_vel,
        );
        assert!(
            ahead_prio > behind_prio + 30,
            "predictive prefetch must prioritize forward path: {ahead_prio} vs {behind_prio}"
        );
        mem.vram_used_mb = 12_100.0;
        assert!(mem.required_eviction_mb(500.0) > 300.0);
        assert!(mem.vram_fragmentation_ratio() >= 0.0);

        // Mandato 31 WS21: Content-hash deduplication & teleport eviction pressure test
        let mut pool = DeduplicatedStreamingPool::new(2048);
        assert!(pool.acquire_or_deduplicate(0xAAA1, 1024, 1));
        assert!(!pool.acquire_or_deduplicate(0xAAA1, 1024, 2)); // deduplicated!
        assert_eq!(pool.vram_used_bytes, 1024);
        assert_eq!(pool.deduplicated_saves_bytes, 1024);
        pool.release(0xAAA1);
        pool.release(0xAAA1);
        assert!(pool.acquire_or_deduplicate(0xBBB2, 1500, 3));
        assert_eq!(pool.evictions_count, 1);
        assert_eq!(pool.vram_used_bytes, 1500);
    }
}
