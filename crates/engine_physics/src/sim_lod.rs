//! Simulation LOD, Dynamic NavMesh Obstacle Dirty Tracker & Breakable Joints (`engine_physics::sim_lod`) — §13, §25, §27, §28.

use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimulationLodTier {
    Full,
    Simplified,
    ReducedRate,
    Aggregate,
    VisualOnly,
    Dormant,
}

impl SimulationLodTier {
    pub fn evaluate(distance_m: f32, visible: bool, quest_critical: bool) -> Self {
        if quest_critical {
            return Self::Full;
        }
        if !visible && distance_m > 35.0 {
            return Self::Dormant;
        }
        if distance_m < 25.0 {
            Self::Full
        } else if distance_m < 60.0 {
            Self::Simplified
        } else if distance_m < 110.0 {
            Self::ReducedRate
        } else if distance_m < 180.0 {
            Self::Aggregate
        } else {
            Self::VisualOnly
        }
    }
}

/// Records dirty world-space AABBs whenever structures collapse or debris blocks paths (§27).
#[derive(Debug, Default, Clone)]
pub struct NavObstacleDirtyTracker {
    pub dirty_aabbs: Vec<[Vec3; 2]>,
}

impl NavObstacleDirtyTracker {
    pub fn mark_fracture_bounds(&mut self, center: Vec3, half_extents: Vec3) {
        self.dirty_aabbs
            .push([center - half_extents, center + half_extents]);
    }

    pub fn drain(&mut self) -> Vec<[Vec3; 2]> {
        std::mem::take(&mut self.dirty_aabbs)
    }
}
