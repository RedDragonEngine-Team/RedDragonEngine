//! Universal World Time Domains, Calendar & Simulation Scheduler (`engine_core::world_time`) — §18, §19, §36.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WorldCalendar {
    pub year: u32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub total_game_seconds: f64,
}

impl Default for WorldCalendar {
    fn default() -> Self {
        Self {
            year: 2026,
            month: 6,
            day: 15,
            hour: 10,
            minute: 30,
            total_game_seconds: 0.0,
        }
    }
}

impl WorldCalendar {
    /// Bounded catch-up time advance (e.g., sleep, fast travel, region catch-up) without ticking every frame (§36).
    pub fn advance_catchup(&mut self, game_seconds: f64, max_step_s: f64) {
        let clamped = game_seconds.clamp(0.0, max_step_s.max(0.0));
        self.total_game_seconds += clamped;
        let total_mins = (self.total_game_seconds / 60.0) as u64 + 10 * 60 + 30;
        self.minute = (total_mins % 60) as u8;
        let total_hours = total_mins / 60;
        self.hour = (total_hours % 24) as u8;
        let total_days = total_hours / 24;
        self.day = ((total_days % 30) + 1) as u8;
        let total_months = total_days / 30;
        self.month = ((total_months % 12) + 1) as u8;
        self.year = 2026 + (total_months / 12) as u32;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldTimeState {
    pub real_dt: f32,
    pub unscaled_dt: f32,
    pub sim_dt: f32,
    pub game_dt: f32,
    pub physics_dt: f32,
    pub time_scale: f32,
    pub paused: bool,
    pub calendar: WorldCalendar,
}

impl Default for WorldTimeState {
    fn default() -> Self {
        Self {
            real_dt: 0.0,
            unscaled_dt: 0.0,
            sim_dt: 0.0,
            game_dt: 0.0,
            physics_dt: 0.0,
            time_scale: 1.0,
            paused: false,
            calendar: WorldCalendar::default(),
        }
    }
}

impl WorldTimeState {
    pub fn tick(&mut self, raw_dt: f32, game_seconds_per_real_second: f64) {
        let dt = raw_dt.clamp(0.0, 0.1);
        self.real_dt = dt;
        self.unscaled_dt = dt;
        if self.paused {
            self.sim_dt = 0.0;
            self.game_dt = 0.0;
            self.physics_dt = 0.0;
        } else {
            let scaled = dt * self.time_scale.clamp(0.0, 10.0);
            self.sim_dt = scaled;
            self.game_dt = scaled;
            self.physics_dt = scaled;
            self.calendar
                .advance_catchup(scaled as f64 * game_seconds_per_real_second, 86_400.0);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct ScheduledTimer {
    trigger_at_s: f64,
    interval_s: Option<f64>,
    event_name: String,
    priority: u8,
}

impl Eq for ScheduledTimer {}
impl Ord for ScheduledTimer {
    fn cmp(&self, other: &Self) -> Ordering {
        // Min-heap by trigger_at_s, then higher priority
        other
            .trigger_at_s
            .total_cmp(&self.trigger_at_s)
            .then_with(|| self.priority.cmp(&other.priority))
    }
}
impl PartialOrd for ScheduledTimer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Priority min-heap Simulation Scheduler avoiding full-world polling (§19).
#[derive(Debug, Default)]
pub struct WorldSimulationScheduler {
    heap: BinaryHeap<ScheduledTimer>,
}

impl WorldSimulationScheduler {
    pub fn schedule_at(
        &mut self,
        trigger_at_s: f64,
        event_name: impl Into<String>,
        priority: u8,
        repeat_interval_s: Option<f64>,
    ) {
        self.heap.push(ScheduledTimer {
            trigger_at_s,
            interval_s: repeat_interval_s,
            event_name: event_name.into(),
            priority,
        });
    }

    pub fn poll_due(&mut self, current_game_s: f64, max_events: usize) -> Vec<String> {
        let mut fired = Vec::new();
        while fired.len() < max_events {
            let Some(top) = self.heap.peek() else { break };
            if top.trigger_at_s > current_game_s {
                break;
            }
            let item = self.heap.pop().unwrap();
            fired.push(item.event_name.clone());
            if let Some(iv) = item.interval_s {
                if iv > 0.001 {
                    self.heap.push(ScheduledTimer {
                        trigger_at_s: item.trigger_at_s + iv,
                        interval_s: Some(iv),
                        event_name: item.event_name,
                        priority: item.priority,
                    });
                }
            }
        }
        fired
    }
}
