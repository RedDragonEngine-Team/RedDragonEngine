//! Decoupled Typed & Topic Event Bus for zero-JSON cross-subsystem and frame-queued communication.
//!
//! Covers Mandate §4 & §7:
//! - Typed zero-serialization event channels (`publish_typed<E>` / `drain_typed<E>`)
//! - O(N) in-place `drain_topic` without extra `VecDeque` heap reallocations
//! - Optional history ring-buffer for Editor/AI inspection without hot-path `Utc::now()` overhead on typed events.

use chrono::{DateTime, Utc};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::any::{Any, TypeId};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineEvent {
    pub topic: String,
    pub sender: String,
    pub payload: Value,
    pub timestamp: DateTime<Utc>,
}

trait ErasedTypedChannel: Send + Sync {
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn clear(&mut self);
    fn len(&self) -> usize;
}

struct TypedChannel<E: 'static + Send + Sync> {
    events: Vec<E>,
}

impl<E: 'static + Send + Sync> ErasedTypedChannel for TypedChannel<E> {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn clear(&mut self) {
        self.events.clear();
    }

    fn len(&self) -> usize {
        self.events.len()
    }
}

#[derive(Default)]
pub struct EventBus {
    queue: Mutex<VecDeque<EngineEvent>>,
    history: RwLock<VecDeque<EngineEvent>>,
    typed_channels: Mutex<HashMap<TypeId, Box<dyn ErasedTypedChannel>>>,
    max_history: usize,
    record_topic_history: std::sync::atomic::AtomicBool,
}

impl EventBus {
    pub fn new(max_history: usize) -> Arc<Self> {
        Arc::new(Self {
            queue: Mutex::new(VecDeque::with_capacity(64)),
            history: RwLock::new(VecDeque::with_capacity(max_history.min(512))),
            typed_channels: Mutex::new(HashMap::new()),
            max_history,
            record_topic_history: std::sync::atomic::AtomicBool::new(false),
        })
    }

    /// Enable or disable retaining JSON topic history for Editor/MCP debugging.
    pub fn set_record_history(&self, enabled: bool) {
        self.record_topic_history
            .store(enabled, std::sync::atomic::Ordering::Relaxed);
    }

    /// Publish a strongly-typed cross-subsystem event with zero JSON serialization or clock syscalls.
    pub fn publish_typed<E: 'static + Send + Sync>(&self, event: E) {
        let mut channels = self.typed_channels.lock();
        let ch = channels
            .entry(TypeId::of::<E>())
            .or_insert_with(|| {
                Box::new(TypedChannel::<E> {
                    events: Vec::with_capacity(16),
                })
            })
            .as_any_mut()
            .downcast_mut::<TypedChannel<E>>()
            .expect("TypeId mismatch in EventBus::publish_typed");
        ch.events.push(event);
    }

    /// Drain all queued typed events of type `E` in O(1) buffer swap.
    pub fn drain_typed<E: 'static + Send + Sync>(&self) -> Vec<E> {
        let mut channels = self.typed_channels.lock();
        let Some(boxed) = channels.get_mut(&TypeId::of::<E>()) else {
            return Vec::new();
        };
        let ch = boxed
            .as_any_mut()
            .downcast_mut::<TypedChannel<E>>()
            .expect("TypeId mismatch in EventBus::drain_typed");
        std::mem::take(&mut ch.events)
    }

    pub fn pending_typed_count<E: 'static + Send + Sync>(&self) -> usize {
        let channels = self.typed_channels.lock();
        channels
            .get(&TypeId::of::<E>())
            .map(|c| c.len())
            .unwrap_or(0)
    }

    pub fn clear_all_typed(&self) {
        for ch in self.typed_channels.lock().values_mut() {
            ch.clear();
        }
    }

    pub fn publish(&self, topic: impl Into<String>, sender: impl Into<String>, payload: Value) {
        let evt = EngineEvent {
            topic: topic.into(),
            sender: sender.into(),
            payload,
            timestamp: Utc::now(),
        };
        if self
            .record_topic_history
            .load(std::sync::atomic::Ordering::Relaxed)
            && self.max_history > 0
        {
            let mut hist = self.history.write();
            if hist.len() >= self.max_history {
                hist.pop_front();
            }
            hist.push_back(evt.clone());
        }
        self.queue.lock().push_back(evt);
    }

    pub fn drain(&self) -> Vec<EngineEvent> {
        let mut q = self.queue.lock();
        q.drain(..).collect()
    }

    /// Drains matching topic events in-place without allocating a replacement `VecDeque`.
    pub fn drain_topic(&self, topic: &str) -> Vec<EngineEvent> {
        let mut q = self.queue.lock();
        if q.is_empty() {
            return Vec::new();
        }
        let mut matched = Vec::new();
        let mut i = 0;
        while i < q.len() {
            if q[i].topic == topic {
                if let Some(evt) = q.remove(i) {
                    matched.push(evt);
                }
            } else {
                i += 1;
            }
        }
        matched
    }

    pub fn recent(&self, limit: usize) -> Vec<EngineEvent> {
        let hist = self.history.read();
        hist.iter().rev().take(limit).cloned().collect()
    }
}
