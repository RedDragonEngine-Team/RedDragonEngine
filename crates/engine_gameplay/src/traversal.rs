//! Universal Height-Aware Character Traversal System (`engine_gameplay::traversal`).
//!
//! Classifies obstacle geometry into `StepUp`, `Vault`, `Mantle`, or `LedgeGrab` without
//! requiring a separate hardcoded animation per obstacle height, and computes smooth motion-warp targets.

use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TraversalAction {
    None,
    StepUp,
    Vault,
    Mantle,
    LedgeGrab,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TraversalConfig {
    pub max_step_up_m: f32,
    pub max_vault_height_m: f32,
    pub max_vault_depth_m: f32,
    pub max_mantle_height_m: f32,
    pub max_ledge_grab_height_m: f32,
    pub min_ceiling_clearance_m: f32,
}

impl Default for TraversalConfig {
    fn default() -> Self {
        Self {
            max_step_up_m: 0.45,
            max_vault_height_m: 1.25,
            max_vault_depth_m: 0.95,
            max_mantle_height_m: 1.85,
            max_ledge_grab_height_m: 2.55,
            min_ceiling_clearance_m: 1.65,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TraversalProbe {
    pub obstacle_height_m: f32,
    pub obstacle_depth_m: f32,
    pub ceiling_clearance_m: f32,
    pub has_landing_surface: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct TraversalPlan {
    pub action: TraversalAction,
    pub duration_s: f32,
    pub apex_pos: Vec3,
    pub landing_pos: Vec3,
}

/// Evaluates an obstacle probe ahead of the character and returns a motion-warped traversal plan.
pub fn evaluate_traversal(
    char_pos: Vec3,
    forward_xz: Vec3,
    probe: TraversalProbe,
    cfg: &TraversalConfig,
) -> TraversalPlan {
    let fwd = Vec3::new(forward_xz.x, 0.0, forward_xz.z).normalize_or_zero();
    if probe.obstacle_height_m <= 0.05 || probe.ceiling_clearance_m < cfg.min_ceiling_clearance_m {
        return TraversalPlan {
            action: TraversalAction::None,
            duration_s: 0.0,
            apex_pos: char_pos,
            landing_pos: char_pos,
        };
    }

    if probe.obstacle_height_m <= cfg.max_step_up_m {
        let land = char_pos + fwd * 0.45 + Vec3::Y * probe.obstacle_height_m;
        TraversalPlan {
            action: TraversalAction::StepUp,
            duration_s: 0.18,
            apex_pos: land,
            landing_pos: land,
        }
    } else if probe.obstacle_height_m <= cfg.max_vault_height_m
        && probe.obstacle_depth_m <= cfg.max_vault_depth_m
    {
        let apex = char_pos
            + fwd * (probe.obstacle_depth_m * 0.5 + 0.35)
            + Vec3::Y * (probe.obstacle_height_m + 0.25);
        let land = char_pos + fwd * (probe.obstacle_depth_m + 0.85);
        TraversalPlan {
            action: TraversalAction::Vault,
            duration_s: 0.42,
            apex_pos: apex,
            landing_pos: land,
        }
    } else if probe.obstacle_height_m <= cfg.max_mantle_height_m && probe.has_landing_surface {
        let apex = char_pos + fwd * 0.35 + Vec3::Y * (probe.obstacle_height_m + 0.15);
        let land = char_pos + fwd * 0.70 + Vec3::Y * probe.obstacle_height_m;
        TraversalPlan {
            action: TraversalAction::Mantle,
            duration_s: 0.55,
            apex_pos: apex,
            landing_pos: land,
        }
    } else if probe.obstacle_height_m <= cfg.max_ledge_grab_height_m && probe.has_landing_surface {
        let hang = char_pos + fwd * 0.25 + Vec3::Y * (probe.obstacle_height_m - 0.35);
        let land = char_pos + fwd * 0.65 + Vec3::Y * probe.obstacle_height_m;
        TraversalPlan {
            action: TraversalAction::LedgeGrab,
            duration_s: 0.72,
            apex_pos: hang,
            landing_pos: land,
        }
    } else {
        TraversalPlan {
            action: TraversalAction::None,
            duration_s: 0.0,
            apex_pos: char_pos,
            landing_pos: char_pos,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traversal_classifies_step_vault_mantle_ledge_and_ceiling_block() {
        let cfg = TraversalConfig::default();
        let p = Vec3::ZERO;
        let f = Vec3::Z;

        assert_eq!(
            evaluate_traversal(
                p,
                f,
                TraversalProbe {
                    obstacle_height_m: 0.35,
                    obstacle_depth_m: 0.5,
                    ceiling_clearance_m: 2.5,
                    has_landing_surface: true
                },
                &cfg
            )
            .action,
            TraversalAction::StepUp
        );
        assert_eq!(
            evaluate_traversal(
                p,
                f,
                TraversalProbe {
                    obstacle_height_m: 1.0,
                    obstacle_depth_m: 0.6,
                    ceiling_clearance_m: 2.5,
                    has_landing_surface: true
                },
                &cfg
            )
            .action,
            TraversalAction::Vault
        );
        assert_eq!(
            evaluate_traversal(
                p,
                f,
                TraversalProbe {
                    obstacle_height_m: 1.6,
                    obstacle_depth_m: 2.0,
                    ceiling_clearance_m: 2.5,
                    has_landing_surface: true
                },
                &cfg
            )
            .action,
            TraversalAction::Mantle
        );
        assert_eq!(
            evaluate_traversal(
                p,
                f,
                TraversalProbe {
                    obstacle_height_m: 2.3,
                    obstacle_depth_m: 2.0,
                    ceiling_clearance_m: 2.5,
                    has_landing_surface: true
                },
                &cfg
            )
            .action,
            TraversalAction::LedgeGrab
        );
        // Low ceiling blocks traversal
        assert_eq!(
            evaluate_traversal(
                p,
                f,
                TraversalProbe {
                    obstacle_height_m: 1.0,
                    obstacle_depth_m: 0.6,
                    ceiling_clearance_m: 1.0,
                    has_landing_surface: true
                },
                &cfg
            )
            .action,
            TraversalAction::None
        );
    }
}
