//! NavMesh Grid & A* Pathfinding for NPC AI (RPG, Survival Horror, City Crowds).
//! Automatically bakes walkable cells from `engine_core::World` obstacles and computes
//! smooth shortest paths around buildings, props, and GeoJSON structures.

use engine_core::world::World;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavGrid {
    pub origin_x: f32,
    pub origin_z: f32,
    pub cell_size: f32,
    pub width: usize,
    pub depth: usize,
    /// `true` = walkable, `false` = blocked obstacle.
    pub walkable: Vec<bool>,
}

impl NavGrid {
    pub fn new(origin_x: f32, origin_z: f32, width: usize, depth: usize, cell_size: f32) -> Self {
        Self {
            origin_x,
            origin_z,
            cell_size: cell_size.max(0.25),
            width: width.max(2),
            depth: depth.max(2),
            walkable: vec![true; width.max(2) * depth.max(2)],
        }
    }

    /// Bake obstacles directly from all active non-floor entities in `World`.
    pub fn bake_from_world(&mut self, world: &World, agent_radius: f32) {
        self.walkable.fill(true);
        for ent in world.entities.values() {
            if !ent.active
                || ent.tags.contains("Landscape")
                || ent.tags.contains("SkeletalMesh")
                || ent.tags.contains("NPC")
            {
                continue;
            }
            let pos = ent.transform.position;
            let rad = ent.transform.scale.x.max(ent.transform.scale.z) * 0.5 + agent_radius;
            for z in 0..self.depth {
                for x in 0..self.width {
                    let wp = self.cell_to_world(x, z);
                    let dx = wp.x - pos.x;
                    let dz = wp.z - pos.z;
                    if dx * dx + dz * dz <= rad * rad {
                        self.walkable[z * self.width + x] = false;
                    }
                }
            }
        }
    }

    pub fn world_to_cell(&self, p: Vec3) -> (usize, usize) {
        let cx = ((p.x - self.origin_x) / self.cell_size).floor() as isize;
        let cz = ((p.z - self.origin_z) / self.cell_size).floor() as isize;
        (
            cx.clamp(0, self.width as isize - 1) as usize,
            cz.clamp(0, self.depth as isize - 1) as usize,
        )
    }

    /// Bounds-checked conversion for path queries. `world_to_cell` remains available for
    /// callers that intentionally need edge clamping; navigation must not route an
    /// out-of-grid goal to an unrelated boundary cell.
    pub fn try_world_to_cell(&self, p: Vec3) -> Option<(usize, usize)> {
        if !p.x.is_finite() || !p.z.is_finite() {
            return None;
        }
        let cx = ((p.x - self.origin_x) / self.cell_size).floor();
        let cz = ((p.z - self.origin_z) / self.cell_size).floor();
        if cx < 0.0 || cz < 0.0 || cx >= self.width as f32 || cz >= self.depth as f32 {
            return None;
        }
        Some((cx as usize, cz as usize))
    }

    pub fn cell_to_world(&self, x: usize, z: usize) -> Vec3 {
        Vec3::new(
            self.origin_x + (x as f32 + 0.5) * self.cell_size,
            0.0,
            self.origin_z + (z as f32 + 0.5) * self.cell_size,
        )
    }

    /// Compute an 8-directional A* shortest path in world coordinates from `start` to `goal`.
    pub fn find_path(&self, start: Vec3, goal: Vec3) -> Vec<Vec3> {
        let Some(s) = self.try_world_to_cell(start) else {
            return Vec::new();
        };
        let Some(g) = self.try_world_to_cell(goal) else {
            return Vec::new();
        };
        if !self.walkable[s.1 * self.width + s.0] || !self.walkable[g.1 * self.width + g.0] {
            return Vec::new();
        }
        if s == g {
            return vec![goal];
        }

        #[derive(Copy, Clone, Eq, PartialEq)]
        struct OpenNode {
            f: i32,
            pos: (usize, usize),
        }
        impl Ord for OpenNode {
            fn cmp(&self, other: &Self) -> Ordering {
                other.f.cmp(&self.f)
            }
        }
        impl PartialOrd for OpenNode {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        let heur = |a: (usize, usize), b: (usize, usize)| -> i32 {
            let dx = (a.0 as i32 - b.0 as i32).abs();
            let dz = (a.1 as i32 - b.1 as i32).abs();
            10 * (dx + dz) - 6 * dx.min(dz)
        };

        let mut open = BinaryHeap::new();
        let mut came_from: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
        let mut g_score: HashMap<(usize, usize), i32> = HashMap::new();
        g_score.insert(s, 0);
        open.push(OpenNode {
            f: heur(s, g),
            pos: s,
        });

        let dirs: [(isize, isize, i32); 8] = [
            (1, 0, 10),
            (-1, 0, 10),
            (0, 1, 10),
            (0, -1, 10),
            (1, 1, 14),
            (1, -1, 14),
            (-1, 1, 14),
            (-1, -1, 14),
        ];

        while let Some(OpenNode { pos: curr, .. }) = open.pop() {
            if curr == g {
                let mut path = vec![self.cell_to_world(curr.0, curr.1)];
                let mut c = curr;
                while let Some(&prev) = came_from.get(&c) {
                    path.push(self.cell_to_world(prev.0, prev.1));
                    c = prev;
                }
                path.reverse();
                return path;
            }

            let curr_g = *g_score.get(&curr).unwrap_or(&i32::MAX);
            for (dx, dz, step_cost) in dirs {
                let nx = curr.0 as isize + dx;
                let nz = curr.1 as isize + dz;
                if nx < 0 || nz < 0 || nx >= self.width as isize || nz >= self.depth as isize {
                    continue;
                }
                let next = (nx as usize, nz as usize);
                if next != g && !self.walkable[next.1 * self.width + next.0] {
                    continue;
                }
                // Disallow diagonal corner cutting through two blocked orthogonal cells.
                if dx != 0 && dz != 0 {
                    let side_a = (curr.0 as isize + dx, curr.1 as isize);
                    let side_b = (curr.0 as isize, curr.1 as isize + dz);
                    let a_idx = side_a.1 as usize * self.width + side_a.0 as usize;
                    let b_idx = side_b.1 as usize * self.width + side_b.0 as usize;
                    if !self.walkable[a_idx] || !self.walkable[b_idx] {
                        continue;
                    }
                }
                let tentative = curr_g + step_cost;
                if tentative < *g_score.get(&next).unwrap_or(&i32::MAX) {
                    came_from.insert(next, curr);
                    g_score.insert(next, tentative);
                    open.push(OpenNode {
                        f: tentative + heur(next, g),
                        pos: next,
                    });
                }
            }
        }
        Vec::new()
    }
}

/// Autonomous NavMesh NPC Agent that follows A* waypoints cleanly around obstacles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavAgent {
    pub entity_name: String,
    pub speed: f32,
    pub path: Vec<Vec3>,
    pub current_wp: usize,
}

impl NavAgent {
    pub fn new(entity_name: impl Into<String>, speed: f32) -> Self {
        Self {
            entity_name: entity_name.into(),
            speed,
            path: Vec::new(),
            current_wp: 0,
        }
    }

    pub fn set_destination(&mut self, from: Vec3, to: Vec3, grid: &NavGrid) {
        self.path = grid.find_path(from, to);
        self.current_wp = 0;
    }

    /// Advance along the A* path; returns `(new_position, yaw_rad, moving)`.
    pub fn step(&mut self, current_pos: Vec3, dt: f32) -> (Vec3, f32, bool) {
        if self.current_wp >= self.path.len() {
            return (current_pos, 0.0, false);
        }
        let target = Vec3::new(
            self.path[self.current_wp].x,
            current_pos.y,
            self.path[self.current_wp].z,
        );
        let to_wp = target - current_pos;
        let dist = to_wp.length();
        if dist < 0.25 {
            self.current_wp += 1;
            return (current_pos, 0.0, self.current_wp < self.path.len());
        }
        let dir = to_wp / dist;
        let step_dist = (self.speed * dt).min(dist);
        let yaw = dir.x.atan2(dir.z);
        (current_pos + dir * step_dist, yaw, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::world::{Entity, Transform};

    #[test]
    fn test_navmesh_astar_avoids_obstacle() {
        let mut world = World::new("NavTest");
        world.spawn(
            Entity::new("Wall")
                .with_transform(Transform {
                    position: Vec3::new(0.0, 1.0, 0.0),
                    rotation: glam::Quat::IDENTITY,
                    scale: Vec3::new(2.0, 2.0, 2.0),
                })
                .with_tag("Obstacle"),
        );
        let mut grid = NavGrid::new(-10.0, -10.0, 40, 40, 0.5);
        grid.bake_from_world(&world, 0.4);
        let path = grid.find_path(Vec3::new(-4.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0));
        assert!(path.len() > 4, "A* should route around central wall");
        // Verify no interior waypoint passes directly through (0,0)
        for p in &path {
            assert!(p.length() > 0.8, "Waypoint {:?} collided with obstacle", p);
        }
        assert!(grid
            .find_path(Vec3::new(-100.0, 0.0, 0.0), Vec3::ZERO)
            .is_empty());
    }
}
