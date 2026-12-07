//! Decoupled Event Bus for asynchronous & frame-queued communication between engine modules.

use chrono::{DateTime, Utc};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineEvent {
    pub topic: String,
    pub sender: String,
    pub payload: Value,
    pub timestamp: DateTime<Utc>,
}

#[derive(Default)]
pub struct EventBus {
    queue: RwLock<VecDeque<EngineEvent>>,
    history: RwLock<VecDeque<EngineEvent>>,
    max_history: usize,
}

impl EventBus {
    pub fn new(max_history: usize) -> Arc<Self> {
        Arc::new(Self {
            queue: RwLock::new(VecDeque::new()),
            history: RwLock::new(VecDeque::with_capacity(max_history)),
            max_history,
        })
    }

    pub fn publish(&self, topic: impl Into<String>, sender: impl Into<String>, payload: Value) {
        let evt = EngineEvent {
            topic: topic.into(),
            sender: sender.into(),
            payload,
            timestamp: Utc::now(),
        };
        self.queue.write().push_back(evt.clone());
        let mut hist = self.history.write();
        if hist.len() >= self.max_history.max(1) {
            hist.pop_front();
        }
        hist.push_back(evt);
    }

    pub fn drain(&self) -> Vec<EngineEvent> {
        let mut q = self.queue.write();
        q.drain(..).collect()
    }

    pub fn drain_topic(&self, topic: &str) -> Vec<EngineEvent> {
        let mut q = self.queue.write();
        let mut matched = Vec::new();
        let mut remaining = VecDeque::new();
        while let Some(evt) = q.pop_front() {
            if evt.topic == topic {
                matched.push(evt);
            } else {
                remaining.push_back(evt);
            }
        }
        *q = remaining;
        matched
    }

    pub fn recent(&self, limit: usize) -> Vec<EngineEvent> {
        let hist = self.history.read();
        hist.iter().rev().take(limit).cloned().collect()
    }
}
