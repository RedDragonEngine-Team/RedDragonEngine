//! Decoupled Typed & Topic Event Bus for zero-JSON cross-subsystem and frame-queued communication.
//!
//! Covers Mandate §4, §7 & MANDATO P01 WS01:
//! - Typed zero-serialization event channels (`publish_typed<E>` / `drain_typed<E>`)
//! - Multi-consumer double-buffered typed broadcasts (`publish_broadcast<E>` / `read_broadcast<E>`)
//! - Subscription registry with entity/owner lifetime tracking (`subscribe_topic`, `unsubscribe_owner`)
//! - Event filtering (`EventFilter`) and deferred frame queues (`publish_deferred` / `flush_deferred`)
//! - Recursion depth guard preventing uncontrolled recursive event loops
//! - O(N) in-place `drain_topic` without extra `VecDeque` heap reallocations
//! - Optional history ring-buffer for Editor/AI inspection without hot-path `Utc::now()` overhead on typed events.

use chrono::{DateTime, Utc};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::any::{Any, TypeId};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineEvent {
    pub topic: String,
    pub sender: String,
    pub payload: Value,
    pub timestamp: DateTime<Utc>,
}

/// Unique handle returned when registering an event subscription.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SubscriptionId(pub u64);

/// Logical owner (e.g. EntityId or subsystem ID) used to clean up all subscriptions on destruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SubscriptionOwner(pub u64);

/// Declarative filter for topic subscriptions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EventFilter {
    All,
    ExactTopic(String),
    TopicPrefix(String),
    Sender(String),
    TopicAndSender { topic: String, sender: String },
}

impl EventFilter {
    pub fn matches(&self, event: &EngineEvent) -> bool {
        match self {
            EventFilter::All => true,
            EventFilter::ExactTopic(t) => event.topic == *t,
            EventFilter::TopicPrefix(p) => event.topic.starts_with(p.as_str()),
            EventFilter::Sender(s) => event.sender == *s,
            EventFilter::TopicAndSender { topic, sender } => {
                event.topic == *topic && event.sender == *sender
            }
        }
    }
}

type TopicCallback = Arc<dyn Fn(&EngineEvent) + Send + Sync>;

struct TopicSubscription {
    id: SubscriptionId,
    owner: Option<SubscriptionOwner>,
    filter: EventFilter,
    callback: TopicCallback,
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

trait ErasedBroadcastChannel: Send + Sync {
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
    fn swap_buffers(&mut self);
    fn clear(&mut self);
}

struct BroadcastChannel<E: 'static + Send + Sync + Clone> {
    write_buf: Vec<E>,
    read_buf: Vec<E>,
}

impl<E: 'static + Send + Sync + Clone> ErasedBroadcastChannel for BroadcastChannel<E> {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn swap_buffers(&mut self) {
        self.read_buf.clear();
        std::mem::swap(&mut self.write_buf, &mut self.read_buf);
    }

    fn clear(&mut self) {
        self.write_buf.clear();
        self.read_buf.clear();
    }
}

pub struct EventBus {
    queue: Mutex<VecDeque<EngineEvent>>,
    deferred_queue: Mutex<VecDeque<EngineEvent>>,
    history: RwLock<VecDeque<EngineEvent>>,
    typed_channels: Mutex<HashMap<TypeId, Box<dyn ErasedTypedChannel>>>,
    broadcast_channels: RwLock<HashMap<TypeId, Box<dyn ErasedBroadcastChannel>>>,
    subscriptions: RwLock<Vec<TopicSubscription>>,
    next_sub_id: AtomicU64,
    recursion_depth: AtomicUsize,
    max_recursion_depth: AtomicUsize,
    dropped_recursive_events: AtomicU64,
    max_history: usize,
    record_topic_history: AtomicBool,
}

impl Default for EventBus {
    fn default() -> Self {
        Self {
            queue: Mutex::new(VecDeque::with_capacity(64)),
            deferred_queue: Mutex::new(VecDeque::with_capacity(32)),
            history: RwLock::new(VecDeque::new()),
            typed_channels: Mutex::new(HashMap::new()),
            broadcast_channels: RwLock::new(HashMap::new()),
            subscriptions: RwLock::new(Vec::new()),
            next_sub_id: AtomicU64::new(1),
            recursion_depth: AtomicUsize::new(0),
            max_recursion_depth: AtomicUsize::new(8),
            dropped_recursive_events: AtomicU64::new(0),
            max_history: 0,
            record_topic_history: AtomicBool::new(false),
        }
    }
}

impl EventBus {
    pub fn new(max_history: usize) -> Arc<Self> {
        Arc::new(Self {
            queue: Mutex::new(VecDeque::with_capacity(64)),
            deferred_queue: Mutex::new(VecDeque::with_capacity(32)),
            history: RwLock::new(VecDeque::with_capacity(max_history.min(512))),
            typed_channels: Mutex::new(HashMap::new()),
            broadcast_channels: RwLock::new(HashMap::new()),
            subscriptions: RwLock::new(Vec::new()),
            next_sub_id: AtomicU64::new(1),
            recursion_depth: AtomicUsize::new(0),
            max_recursion_depth: AtomicUsize::new(8),
            dropped_recursive_events: AtomicU64::new(0),
            max_history,
            record_topic_history: AtomicBool::new(false),
        })
    }

    /// Configure the maximum allowed nested event dispatch depth (default: 8).
    pub fn set_max_recursion_depth(&self, depth: usize) {
        self.max_recursion_depth
            .store(depth.max(1), Ordering::Relaxed);
    }

    /// Number of events dropped because recursive dispatch exceeded `max_recursion_depth`.
    pub fn dropped_recursive_events(&self) -> u64 {
        self.dropped_recursive_events.load(Ordering::Relaxed)
    }

    /// Enable or disable retaining JSON topic history for Editor/MCP debugging.
    pub fn set_record_history(&self, enabled: bool) {
        self.record_topic_history.store(enabled, Ordering::Relaxed);
    }

    /// Register a filtered topic subscriber with optional entity/system owner lifetime tracking.
    pub fn subscribe_topic<F>(
        &self,
        filter: EventFilter,
        owner: Option<SubscriptionOwner>,
        callback: F,
    ) -> SubscriptionId
    where
        F: Fn(&EngineEvent) + Send + Sync + 'static,
    {
        let id = SubscriptionId(self.next_sub_id.fetch_add(1, Ordering::Relaxed));
        self.subscriptions.write().push(TopicSubscription {
            id,
            owner,
            filter,
            callback: Arc::new(callback),
        });
        id
    }

    /// Remove a single subscription by ID. Returns true if removed.
    pub fn unsubscribe(&self, id: SubscriptionId) -> bool {
        let mut subs = self.subscriptions.write();
        let before = subs.len();
        subs.retain(|s| s.id != id);
        subs.len() != before
    }

    /// Remove all subscriptions owned by a destroyed entity or unloaded subsystem.
    pub fn unsubscribe_owner(&self, owner: SubscriptionOwner) -> usize {
        let mut subs = self.subscriptions.write();
        let before = subs.len();
        subs.retain(|s| s.owner != Some(owner));
        before - subs.len()
    }

    pub fn active_subscription_count(&self) -> usize {
        self.subscriptions.read().len()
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

    /// Publish a typed event into the double-buffered broadcast channel (readable by multiple systems).
    pub fn publish_broadcast<E: 'static + Send + Sync + Clone>(&self, event: E) {
        let mut channels = self.broadcast_channels.write();
        let ch = channels
            .entry(TypeId::of::<E>())
            .or_insert_with(|| {
                Box::new(BroadcastChannel::<E> {
                    write_buf: Vec::with_capacity(16),
                    read_buf: Vec::with_capacity(16),
                })
            })
            .as_any_mut()
            .downcast_mut::<BroadcastChannel<E>>()
            .expect("TypeId mismatch in EventBus::publish_broadcast");
        ch.write_buf.push(event);
    }

    /// Read all broadcast events of type `E` from the last swapped frame without consuming them.
    pub fn read_broadcast<E: 'static + Send + Sync + Clone>(&self) -> Vec<E> {
        let channels = self.broadcast_channels.read();
        let Some(boxed) = channels.get(&TypeId::of::<E>()) else {
            return Vec::new();
        };
        let ch = boxed
            .as_any()
            .downcast_ref::<BroadcastChannel<E>>()
            .expect("TypeId mismatch in EventBus::read_broadcast");
        ch.read_buf.clone()
    }

    /// Swap write -> read buffers on all broadcast channels (call once per simulation tick).
    pub fn swap_broadcast_buffers(&self) {
        for ch in self.broadcast_channels.write().values_mut() {
            ch.swap_buffers();
        }
    }

    pub fn clear_all_broadcasts(&self) {
        for ch in self.broadcast_channels.write().values_mut() {
            ch.clear();
        }
    }

    /// Queue a topic event to be delivered on the next `flush_deferred()` call.
    pub fn publish_deferred(
        &self,
        topic: impl Into<String>,
        sender: impl Into<String>,
        payload: Value,
    ) {
        let evt = EngineEvent {
            topic: topic.into(),
            sender: sender.into(),
            payload,
            timestamp: Utc::now(),
        };
        self.deferred_queue.lock().push_back(evt);
    }

    /// Flush all deferred topic events into the main queue and dispatch subscribers.
    /// Returns the number of flushed events.
    pub fn flush_deferred(&self) -> usize {
        let batch: Vec<EngineEvent> = {
            let mut deferred = self.deferred_queue.lock();
            deferred.drain(..).collect()
        };
        let count = batch.len();
        for evt in batch {
            self.deliver_topic_event(evt);
        }
        count
    }

    pub fn publish(&self, topic: impl Into<String>, sender: impl Into<String>, payload: Value) {
        let evt = EngineEvent {
            topic: topic.into(),
            sender: sender.into(),
            payload,
            timestamp: Utc::now(),
        };
        self.deliver_topic_event(evt);
    }

    fn deliver_topic_event(&self, evt: EngineEvent) {
        let max_depth = self.max_recursion_depth.load(Ordering::Relaxed);
        let prev_depth = self.recursion_depth.fetch_add(1, Ordering::AcqRel);
        if prev_depth >= max_depth {
            self.recursion_depth.fetch_sub(1, Ordering::AcqRel);
            self.dropped_recursive_events
                .fetch_add(1, Ordering::Relaxed);
            return;
        }

        if self.record_topic_history.load(Ordering::Relaxed) && self.max_history > 0 {
            let mut hist = self.history.write();
            if hist.len() >= self.max_history {
                hist.pop_front();
            }
            hist.push_back(evt.clone());
        }
        self.queue.lock().push_back(evt.clone());

        // Snapshot matching callbacks so callbacks can safely subscribe/unsubscribe/publish.
        let matched_callbacks: Vec<TopicCallback> = {
            let subs = self.subscriptions.read();
            subs.iter()
                .filter(|s| s.filter.matches(&evt))
                .map(|s| Arc::clone(&s.callback))
                .collect()
        };
        for cb in matched_callbacks {
            cb(&evt);
        }

        self.recursion_depth.fetch_sub(1, Ordering::AcqRel);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn subscription_filtering_and_owner_lifetime_cleanup() {
        let bus = EventBus::new(16);
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = Arc::clone(&hits);
        let owner = SubscriptionOwner(42);

        bus.subscribe_topic(
            EventFilter::TopicPrefix("quest.".into()),
            Some(owner),
            move |_| {
                hits_clone.fetch_add(1, Ordering::Relaxed);
            },
        );

        bus.publish("quest.started", "director", serde_json::json!({"id": "q1"}));
        bus.publish("audio.played", "mixer", serde_json::json!({}));
        assert_eq!(hits.load(Ordering::Relaxed), 1);

        // Simulate entity destruction -> zero dangling callbacks
        assert_eq!(bus.unsubscribe_owner(owner), 1);
        assert_eq!(bus.active_subscription_count(), 0);
        bus.publish("quest.completed", "director", serde_json::json!({}));
        assert_eq!(hits.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn recursion_guard_stops_infinite_event_loops() {
        let bus = EventBus::new(32);
        bus.set_max_recursion_depth(4);
        let bus_clone = Arc::clone(&bus);
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_clone = Arc::clone(&calls);

        bus.subscribe_topic(
            EventFilter::ExactTopic("loop.ping".into()),
            None,
            move |_| {
                calls_clone.fetch_add(1, Ordering::Relaxed);
                bus_clone.publish("loop.ping", "self", serde_json::json!({}));
            },
        );

        bus.publish("loop.ping", "starter", serde_json::json!({}));
        assert_eq!(calls.load(Ordering::Relaxed), 4);
        assert_eq!(bus.dropped_recursive_events(), 1);
    }

    #[test]
    fn deferred_queue_and_multi_consumer_broadcast() {
        let bus = EventBus::new(16);
        bus.publish_deferred("combat.hit", "sword", serde_json::json!({"dmg": 25}));
        assert!(bus.drain().is_empty());
        assert_eq!(bus.flush_deferred(), 1);
        assert_eq!(bus.drain_topic("combat.hit").len(), 1);

        bus.publish_broadcast(101u32);
        bus.publish_broadcast(202u32);
        assert!(bus.read_broadcast::<u32>().is_empty());
        bus.swap_broadcast_buffers();
        assert_eq!(bus.read_broadcast::<u32>(), vec![101, 202]);
        // Second consumer reads the same frame's broadcast
        assert_eq!(bus.read_broadcast::<u32>(), vec![101, 202]);
        bus.swap_broadcast_buffers();
        assert!(bus.read_broadcast::<u32>().is_empty());
    }
}
