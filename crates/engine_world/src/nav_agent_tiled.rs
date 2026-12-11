//! TiledNavMesh Agent, Async Path Request Queue & Path Cache (MANDATO P01 — WS27).
//!
//! Bridges navigation agents cleanly onto `TiledNavMesh` with:
//! - Priority-ordered asynchronous path request queue + cancellation
//! - Quantized path cache invalidated automatically on `mesh_revision` changes
//! - Repath scheduling & local avoidance steering
//! - Zero coupling to rendering or virtualized geometry streaming.

use crate::tiled_navmesh::{NavPath, NavPathFailure, TiledNavMesh};
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct PathCacheKey {
    sx: i32,
    sz: i32,
    gx: i32,
    gz: i32,
    revision: u64,
}

impl PathCacheKey {
    fn from_positions(start: Vec3, goal: Vec3, revision: u64) -> Self {
        Self {
            sx: (start.x * 2.0).round() as i32,
            sz: (start.z * 2.0).round() as i32,
            gx: (goal.x * 2.0).round() as i32,
            gz: (goal.z * 2.0).round() as i32,
            revision,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PathRequest {
    pub request_id: u64,
    pub agent_id: u64,
    pub start: Vec3,
    pub goal: Vec3,
    pub priority: u8,
    pub cancelled: bool,
}

#[derive(Debug, Clone)]
pub struct PathResponse {
    pub request_id: u64,
    pub agent_id: u64,
    pub result: Result<NavPath, NavPathFailure>,
    pub from_cache: bool,
}

/// Budget-bounded asynchronous pathfinding queue with automatic revision-keyed caching.
pub struct AsyncPathRequestQueue {
    pending: VecDeque<PathRequest>,
    cache: HashMap<PathCacheKey, NavPath>,
    max_cache_entries: usize,
    next_request_id: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
}

impl Default for AsyncPathRequestQueue {
    fn default() -> Self {
        Self::new(512)
    }
}

impl AsyncPathRequestQueue {
    pub fn new(max_cache_entries: usize) -> Self {
        Self {
            pending: VecDeque::new(),
            cache: HashMap::new(),
            max_cache_entries: max_cache_entries.max(32),
            next_request_id: 1,
            cache_hits: 0,
            cache_misses: 0,
        }
    }

    pub fn enqueue(&mut self, agent_id: u64, start: Vec3, goal: Vec3, priority: u8) -> u64 {
        let id = self.next_request_id;
        self.next_request_id += 1;
        let req = PathRequest {
            request_id: id,
            agent_id,
            start,
            goal,
            priority,
            cancelled: false,
        };
        if priority >= 128 {
            self.pending.push_front(req);
        } else {
            self.pending.push_back(req);
        }
        id
    }

    pub fn cancel(&mut self, request_id: u64) -> bool {
        for r in &mut self.pending {
            if r.request_id == request_id {
                r.cancelled = true;
                return true;
            }
        }
        false
    }

    pub fn pending_count(&self) -> usize {
        self.pending.iter().filter(|r| !r.cancelled).count()
    }

    /// Processes up to `max_queries` queued path requests against `navmesh`.
    pub fn process_budget(&mut self, navmesh: &TiledNavMesh, max_queries: usize) -> Vec<PathResponse> {
        let mut responses = Vec::new();
        let mut solved = 0usize;
        let rev = navmesh.revision();

        while solved < max_queries {
            let Some(req) = self.pending.pop_front() else {
                break;
            };
            if req.cancelled {
                continue;
            }
            let key = PathCacheKey::from_positions(req.start, req.goal, rev);
            if let Some(cached) = self.cache.get(&key) {
                self.cache_hits += 1;
                responses.push(PathResponse {
                    request_id: req.request_id,
                    agent_id: req.agent_id,
                    result: Ok(cached.clone()),
                    from_cache: true,
                });
            } else {
                self.cache_misses += 1;
                let res = navmesh.find_path(req.start, req.goal);
                if let Ok(ref path) = res {
                    if self.cache.len() >= self.max_cache_entries {
                        self.cache.clear();
                    }
                    self.cache.insert(key, path.clone());
                }
                responses.push(PathResponse {
                    request_id: req.request_id,
                    agent_id: req.agent_id,
                    result: res,
                    from_cache: false,
                });
            }
            solved += 1;
        }
        responses
    }
}

/// Navigation agent following `TiledNavMesh` paths with local avoidance and repath scheduling.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TiledNavAgent {
    pub id: u64,
    pub position: [f32; 3],
    pub radius: f32,
    pub height: f32,
    pub speed: f32,
    pub waypoint_tolerance: f32,
    pub repath_interval_s: f32,
    pub repath_timer_s: f32,
    pub active_path: Option<NavPath>,
    pub waypoint_index: usize,
}

impl TiledNavAgent {
    pub fn new(id: u64, position: Vec3, radius: f32, height: f32, speed: f32) -> Self {
        Self {
            id,
            position: position.to_array(),
            radius: radius.max(0.2),
            height: height.max(0.5),
            speed: speed.max(0.1),
            waypoint_tolerance: 0.35,
            repath_interval_s: 0.5,
            repath_timer_s: 0.0,
            active_path: None,
            waypoint_index: 0,
        }
    }

    pub fn set_path(&mut self, path: NavPath) {
        self.active_path = Some(path);
        self.waypoint_index = 0;
        self.repath_timer_s = 0.0;
    }

    pub fn needs_repath(&self, current_mesh_revision: u64) -> bool {
        match &self.active_path {
            None => true,
            Some(p) => p.mesh_revision != current_mesh_revision && self.repath_timer_s >= self.repath_interval_s,
        }
    }

    /// Advances agent along its active path with simple repulsive local avoidance from neighbor positions.
    pub fn step(&mut self, dt: f32, neighbor_positions: &[Vec3]) -> bool {
        self.repath_timer_s += dt.max(0.0);
        let Some(ref path) = self.active_path else {
            return false;
        };
        if self.waypoint_index >= path.waypoints.len() {
            return false;
        }

        let pos = Vec3::from_array(self.position);
        let target = path.waypoints[self.waypoint_index].position;
        let to_target = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z);
        let dist = to_target.length();
        if dist <= self.waypoint_tolerance {
            self.waypoint_index += 1;
            return self.waypoint_index < path.waypoints.len();
        }

        let mut dir = to_target / dist.max(1e-5);
        // Local avoidance repulsion
        let avoid_radius = self.radius * 2.5;
        for &other in neighbor_positions {
            let diff = Vec3::new(pos.x - other.x, 0.0, pos.z - other.z);
            let d = diff.length();
            if d > 1e-4 && d < avoid_radius {
                let strength = (1.0 - d / avoid_radius) * 0.75;
                dir += (diff / d) * strength;
            }
        }
        let move_dir = dir.normalize_or_zero();
        let step_dist = (self.speed * dt.max(0.0)).min(dist);
        let next = pos + move_dir * step_dist;
        self.position = [next.x, target.y, next.z];
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiled_navmesh::TiledNavMeshConfig;

    #[test]
    fn async_path_queue_caches_cancels_and_drives_tiled_nav_agent() {
        let mut nav = TiledNavMesh::new(TiledNavMeshConfig {
            cells_per_tile: 8,
            cell_size_m: 1.0,
            ..Default::default()
        });
        nav.ensure_region(Vec3::ZERO, Vec3::new(14.0, 0.0, 14.0), 0);
        nav.rebuild_dirty(&[]);

        let mut queue = AsyncPathRequestQueue::new(64);
        let c_id = queue.enqueue(99, Vec3::new(1.0, 0.0, 1.0), Vec3::new(10.0, 0.0, 10.0), 10);
        assert!(queue.cancel(c_id));

        let r1 = queue.enqueue(1, Vec3::new(2.0, 0.0, 2.0), Vec3::new(10.0, 0.0, 10.0), 200);
        let r2 = queue.enqueue(2, Vec3::new(2.0, 0.0, 2.0), Vec3::new(10.0, 0.0, 10.0), 100);
        let responses = queue.process_budget(&nav, 4);
        assert_eq!(responses.len(), 2);
        assert_eq!(responses[0].request_id, r1);
        assert!(!responses[0].from_cache);
        assert_eq!(responses[1].request_id, r2);
        assert!(responses[1].from_cache);
        assert_eq!(queue.cache_hits, 1);

        let path = responses[0].result.as_ref().unwrap().clone();
        let mut agent = TiledNavAgent::new(1, Vec3::new(2.0, 0.0, 2.0), 0.4, 1.8, 5.0);
        agent.set_path(path);
        for _ in 0..40 {
            agent.step(0.1, &[Vec3::new(5.0, 0.0, 5.0)]);
        }
        let final_pos = Vec3::from_array(agent.position);
        assert!(final_pos.distance(Vec3::new(2.0, 0.0, 2.0)) > 2.0);
    }
}
