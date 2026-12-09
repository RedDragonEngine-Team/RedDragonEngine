//! Asynchronous Batched GPU Upload Scheduler & Streaming Budget (Mandato 11 P8).
//!
//! Eliminates synchronous `vkQueueWaitIdle` / `vkDeviceWaitIdle` stalls during urban streaming
//! and runtime asset loading by:
//! - Tracking pending upload tickets with readiness state and cancellation
//! - Enforcing a per-frame byte budget (`UploadBudget`) so streaming never spikes frame time
//! - Batching multiple buffer copies into a single Vulkan command buffer + dedicated transfer fence
//! - Deferring staging buffer destruction until the transfer fence signals (never stalling the whole device)

use std::collections::{HashMap, VecDeque};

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
    pub fn enqueue(&mut self, label: impl Into<String>, byte_size: usize, priority: u8) -> UploadTicket {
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
    pub fn pop_frame_batch(&mut self, current_frame: u64, latency_frames: u64) -> Vec<PendingUploadItem> {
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
            self.in_flight
                .push((current_frame + latency_frames.max(1), item.ticket, item.byte_size));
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
}
