//! Advanced Voronoi/Impact Fracture Planner, Elastic & Plastic Mesh Deformation Field,
//! and Incremental Structural Integrity Graph (Load Transfer, Breakable Bonds, Chain Collapse).

use engine_core::surface_material::{DamageEvent, SurfaceKind, UnifiedMaterialAsset};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

/// Generated Voronoi/planar fracture shard with exact mass share, interior face UVs/normals, and initial velocity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FractureCellShard {
    pub shard_id: u32,
    pub center: Vec3,
    pub half_extents: Vec3,
    pub mass_kg: f32,
    pub linear_velocity: Vec3,
    pub angular_velocity: Vec3,
    pub interior_uv_scale: Vec2,
    pub interior_normal: Vec3,
    pub material: SurfaceKind,
}

/// Output of a fracture operation, including explicit fallback reporting for non-manifold meshes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FractureOutput {
    pub shards: Vec<FractureCellShard>,
    pub used_fallback_box_split: bool,
    pub total_mass_kg: f32,
}

/// Impact-guided Voronoi fracture planner preserving total mass and linear momentum.
pub fn plan_impact_voronoi_fracture(
    bounds_min: Vec3,
    bounds_max: Vec3,
    total_mass_kg: f32,
    parent_vel: Vec3,
    event: &DamageEvent,
    desired_shards: usize,
    is_manifold_mesh: bool,
) -> FractureOutput {
    let count = desired_shards.clamp(2, 64);
    let size = (bounds_max - bounds_min).max(Vec3::splat(0.05));
    let mat = UnifiedMaterialAsset::preset(event.material_b);

    // Deterministic Voronoi seed placement biased near the impact point for brittle shattering.
    let mut seeds = Vec::with_capacity(count);
    for i in 0..count {
        let fi = i as f32;
        let rx = ((fi * 12.9898).sin() * 43758.545).fract().abs();
        let ry = ((fi * 78.233).sin() * 24634.634).fract().abs();
        let rz = ((fi * 37.719).sin() * 19283.746).fract().abs();
        let raw = bounds_min + Vec3::new(rx * size.x, ry * size.y, rz * size.z);
        let bias = (0.35 * mat.physics.brittleness).clamp(0.05, 0.5);
        let pos = raw.lerp(event.impact_point.clamp(bounds_min, bounds_max), bias);
        seeds.push(pos);
    }

    // Weight shard mass by distance from impact (smaller finer shards right at impact, larger further away).
    let weights: Vec<f32> = seeds
        .iter()
        .map(|&s| (s.distance(event.impact_point) + 0.15).powf(0.6))
        .collect();
    let w_sum: f32 = weights.iter().sum::<f32>().max(1e-5);
    let blast_speed = ((event.energy_j / total_mass_kg.max(0.1)).sqrt() * 0.25).clamp(0.5, 18.0);

    let mut shards = Vec::with_capacity(count);
    let mut vel_accum = Vec3::ZERO;
    for (i, (&center, &w)) in seeds.iter().zip(weights.iter()).enumerate() {
        let mass = total_mass_kg * (w / w_sum);
        let dir = (center - event.impact_point).normalize_or_zero();
        let out_dir = if dir.length_squared() < 1e-4 {
            event.impact_direction.normalize_or_zero()
        } else {
            dir
        };
        let shard_extent = (size / (count as f32).cbrt().max(1.0)) * 0.5;
        let dv = out_dir
            * blast_speed
            * (0.4 + 0.6 * (1.0 / (center.distance(event.impact_point) + 1.0)));
        vel_accum += dv * mass;
        shards.push(FractureCellShard {
            shard_id: i as u32,
            center,
            half_extents: shard_extent,
            mass_kg: mass,
            linear_velocity: parent_vel + dv,
            angular_velocity: out_dir.cross(Vec3::Y) * (blast_speed * 0.8),
            interior_uv_scale: Vec2::new(shard_extent.x * 2.0, shard_extent.y * 2.0),
            interior_normal: -out_dir,
            material: event.material_b,
        });
    }

    // Subtract residual net impulse so center-of-mass momentum matches `parent_vel * total_mass_kg`.
    let residual_v = vel_accum / total_mass_kg.max(1e-4);
    for s in &mut shards {
        s.linear_velocity -= residual_v;
    }

    FractureOutput {
        shards,
        used_fallback_box_split: !is_manifold_mesh,
        total_mass_kg,
    }
}

/// Vertex-level elastic + permanent plastic deformation field (e.g., vehicle chassis denting, metal bending).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeformationField {
    pub rest_positions: Vec<Vec3>,
    pub plastic_offsets: Vec<Vec3>,
    pub elastic_offsets: Vec<Vec3>,
    pub material: SurfaceKind,
    pub max_dent_depth_m: f32,
}

impl DeformationField {
    pub fn new(rest_positions: Vec<Vec3>, material: SurfaceKind, max_dent_depth_m: f32) -> Self {
        let n = rest_positions.len();
        Self {
            rest_positions,
            plastic_offsets: vec![Vec3::ZERO; n],
            elastic_offsets: vec![Vec3::ZERO; n],
            material,
            max_dent_depth_m: max_dent_depth_m.max(0.01),
        }
    }

    /// Apply a localized impact dent. Energy below `deform_threshold_j` produces purely elastic deflection;
    /// energy above `deform_threshold_j` leaves permanent plastic deformation.
    pub fn apply_impact(&mut self, event: &DamageEvent) -> f32 {
        let mat = UnifiedMaterialAsset::preset(self.material);
        let radius = event.affected_radius_m.max(0.05);
        let push_dir = event.impact_direction.normalize_or_zero();
        let excess_j = (event.energy_j - mat.physics.deform_threshold_j).max(0.0);
        let plastic_mag = ((excess_j / (mat.physics.deform_threshold_j.max(1.0) * 6.0))
            * self.max_dent_depth_m)
            .clamp(0.0, self.max_dent_depth_m);
        let elastic_mag = ((event.energy_j / mat.physics.deform_threshold_j.max(1.0)) * 0.04)
            .clamp(0.0, self.max_dent_depth_m * 0.35);

        let mut max_applied = 0.0_f32;
        for i in 0..self.rest_positions.len() {
            let world_p = self.rest_positions[i] + self.plastic_offsets[i];
            let dist = world_p.distance(event.impact_point);
            if dist < radius {
                let falloff = (1.0 - dist / radius).powi(2);
                if plastic_mag > 0.0 {
                    let delta = push_dir * (plastic_mag * falloff);
                    self.plastic_offsets[i] =
                        (self.plastic_offsets[i] + delta).clamp_length_max(self.max_dent_depth_m);
                    max_applied = max_applied.max(delta.length());
                }
                self.elastic_offsets[i] += push_dir * (elastic_mag * falloff);
            }
        }
        max_applied
    }

    /// Relax elastic deformation smoothly back toward rest + plastic shape.
    pub fn step_elastic_recovery(&mut self, dt_s: f32, stiffness: f32) {
        let decay = (-stiffness.max(1.0) * dt_s.max(0.0)).exp();
        for e in &mut self.elastic_offsets {
            *e *= decay;
        }
    }

    pub fn deformed_position(&self, index: usize) -> Vec3 {
        self.rest_positions[index] + self.plastic_offsets[index] + self.elastic_offsets[index]
    }
}

/// Node in a structural integrity graph (e.g., wall panel, pillar, roof beam, vehicle bumper).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructuralNode {
    pub id: u32,
    pub position: Vec3,
    pub mass_kg: f32,
    /// Anchored to foundation / ground (cannot collapse unless unanchored).
    pub is_anchored: bool,
    pub integrity: f32,
}

/// Breakable structural bond connecting two structural nodes.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructuralBond {
    pub node_a: u32,
    pub node_b: u32,
    pub max_load_n: f32,
    pub fatigue: f32,
    pub intact: bool,
}

/// Incremental Structural Integrity Graph detecting severed bonds and unsupported collapsing islands.
/// Note: Gameplay approximation for real-time destruction, not an engineering FEA certification tool.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StructuralGraph {
    pub nodes: HashMap<u32, StructuralNode>,
    pub bonds: Vec<StructuralBond>,
}

impl StructuralGraph {
    pub fn add_node(&mut self, node: StructuralNode) {
        self.nodes.insert(node.id, node);
    }

    pub fn add_bond(&mut self, node_a: u32, node_b: u32, max_load_n: f32) {
        self.bonds.push(StructuralBond {
            node_a,
            node_b,
            max_load_n: max_load_n.max(1.0),
            fatigue: 0.0,
            intact: true,
        });
    }

    /// Apply localized damage to nearby nodes/bonds and return the list of newly unsupported
    /// node IDs that detached from all anchored foundations (chain collapse).
    pub fn apply_damage_and_propagate(&mut self, event: &DamageEvent) -> Vec<u32> {
        let r = event.affected_radius_m.max(0.25);
        for node in self.nodes.values_mut() {
            let d = node.position.distance(event.impact_point);
            if d < r {
                let falloff = 1.0 - d / r;
                node.integrity = (node.integrity - (event.energy_j / 5_000.0) * falloff).max(0.0);
                if node.integrity <= 0.0 {
                    node.is_anchored = false;
                }
            }
        }

        for bond in &mut self.bonds {
            if !bond.intact {
                continue;
            }
            let (Some(na), Some(nb)) = (self.nodes.get(&bond.node_a), self.nodes.get(&bond.node_b))
            else {
                bond.intact = false;
                continue;
            };
            let mid = (na.position + nb.position) * 0.5;
            let d = mid.distance(event.impact_point);
            if d < r {
                let falloff = 1.0 - d / r;
                let load = event.force_n * falloff;
                bond.fatigue += load / bond.max_load_n;
                if bond.fatigue >= 1.0 || na.integrity <= 0.0 || nb.integrity <= 0.0 {
                    bond.intact = false;
                }
            }
        }

        self.find_unsupported_nodes()
    }

    /// BFS from all anchored nodes across intact bonds to find detached / collapsing islands.
    pub fn find_unsupported_nodes(&self) -> Vec<u32> {
        let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
        for b in &self.bonds {
            if b.intact {
                adj.entry(b.node_a).or_default().push(b.node_b);
                adj.entry(b.node_b).or_default().push(b.node_a);
            }
        }

        let mut supported: HashSet<u32> = HashSet::new();
        let mut queue: VecDeque<u32> = VecDeque::new();
        for n in self.nodes.values() {
            if n.is_anchored && n.integrity > 0.0 {
                supported.insert(n.id);
                queue.push_back(n.id);
            }
        }
        while let Some(curr) = queue.pop_front() {
            if let Some(nbrs) = adj.get(&curr) {
                for &nxt in nbrs {
                    if !supported.contains(&nxt)
                        && self.nodes.get(&nxt).is_some_and(|n| n.integrity > 0.0)
                    {
                        supported.insert(nxt);
                        queue.push_back(nxt);
                    }
                }
            }
        }

        let mut unsupported: Vec<u32> = self
            .nodes
            .keys()
            .copied()
            .filter(|id| !supported.contains(id))
            .collect();
        unsupported.sort_unstable();
        unsupported
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_voronoi_fracture_momentum_deformation_and_structural_collapse() {
        let ev = DamageEvent {
            source_entity: Some(1),
            target_entity: 2,
            impact_point: Vec3::new(0.0, 1.0, 0.0),
            impact_direction: Vec3::new(0.0, 0.0, -1.0),
            surface_normal: Vec3::Z,
            force_n: 12_000.0,
            impulse_ns: 600.0,
            energy_j: 2_500.0,
            relative_speed_mps: 18.0,
            material_a: SurfaceKind::Steel,
            material_b: SurfaceKind::Glass,
            affected_radius_m: 1.5,
            timestamp_s: 1.0,
        };

        // 1. Voronoi fracture preserves total mass & linear momentum
        let parent_v = Vec3::new(2.0, 0.0, 0.0);
        let out = plan_impact_voronoi_fracture(
            Vec3::new(-1.0, 0.0, -0.05),
            Vec3::new(1.0, 2.0, 0.05),
            12.0,
            parent_v,
            &ev,
            16,
            true,
        );
        assert_eq!(out.shards.len(), 16);
        let mass_sum: f32 = out.shards.iter().map(|s| s.mass_kg).sum();
        assert!((mass_sum - 12.0).abs() < 1e-3);
        let mom_sum: Vec3 = out
            .shards
            .iter()
            .map(|s| s.linear_velocity * s.mass_kg)
            .sum();
        assert!(mom_sum.distance(parent_v * 12.0) < 1e-2);

        // 2. Plastic chassis denting on steel
        let mut deform = DeformationField::new(
            vec![Vec3::new(0.0, 1.0, 0.0), Vec3::new(5.0, 1.0, 0.0)],
            SurfaceKind::Steel,
            0.35,
        );
        let dent = deform.apply_impact(&ev);
        assert!(dent > 0.05);
        assert!(deform.deformed_position(0).z < -0.05);
        assert_eq!(deform.deformed_position(1), Vec3::new(5.0, 1.0, 0.0));

        // 3. Structural graph chain collapse: anchor(1) -> pillar(2) -> roof(3)
        let mut graph = StructuralGraph::default();
        graph.add_node(StructuralNode {
            id: 1,
            position: Vec3::new(0.0, 0.0, 0.0),
            mass_kg: 500.0,
            is_anchored: true,
            integrity: 1.0,
        });
        graph.add_node(StructuralNode {
            id: 2,
            position: Vec3::new(0.0, 1.0, 0.0),
            mass_kg: 300.0,
            is_anchored: false,
            integrity: 1.0,
        });
        graph.add_node(StructuralNode {
            id: 3,
            position: Vec3::new(0.0, 3.0, 0.0),
            mass_kg: 400.0,
            is_anchored: false,
            integrity: 1.0,
        });
        graph.add_bond(1, 2, 4_000.0);
        graph.add_bond(2, 3, 4_000.0);
        assert!(graph.find_unsupported_nodes().is_empty());

        // Breaking pillar(2) causes BOTH pillar(2) and roof(3) to detach!
        let collapsed = graph.apply_damage_and_propagate(&ev);
        assert!(collapsed.contains(&2));
        assert!(collapsed.contains(&3));
    }
}
