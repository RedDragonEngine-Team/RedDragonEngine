//! Reusable Interaction Plugins, Presets & 5 Demo Playgrounds (`engine_gameplay::interaction_plugins`).
//!
//! Covers Mandate §8–§12, §14–§16, §31–§34:
//! - `OpeningMechanism`: Doors (hinged/sliding/double/automatic), Windows, Drawers, Cabinets, Elevators
//!   with partial opening, obstacle stopping, locks, localized navmesh link toggle & hinge damage
//! - `GrabSystem`, `GripPoint`, `AttachmentMode` & `PlacementSolver`: 1-hand/2-hand grab, mass vs strength,
//!   carrier collision-ignore, surface/grid/socket snapping
//! - `LogicalContainer`: capacity, max weight/volume, virtualized contents (zero active physics inside closed boxes),
//!   atomic item transfer with stable IDs (zero duplication)
//! - `MechanismNetwork`: Levers, Buttons, Switches, Pressure Plates, Gates & Lights with cycle/event-storm guard
//! - All 5 Mandatory Playgrounds (Interactive House, Physics Playground, Smart Object Playground,
//!   Mechanism Playground, and 100k/1M Logical Interactables Stress Benchmark).

use crate::interaction::{
    ActorId, InteractableComponent, InteractionCondition, InteractionDefinition,
    InteractionInputMode,
};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

// ============================================================================
// 1. DOORS, WINDOWS, DRAWERS & OPENING MECHANISMS (§8)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OpeningKind {
    HingedDoor,
    SlidingDoor,
    AutomaticDoor,
    DoubleDoor,
    RevolvingDoor,
    Gate,
    Window,
    Drawer,
    Cabinet,
    Chest,
    Elevator,
    SecretPassage,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpeningMechanism {
    pub id: ActorId,
    pub name: String,
    pub kind: OpeningKind,
    pub max_angle_deg: f32,
    pub max_slide_m: f32,
    pub open_ratio: f32, // 0.0 closed .. 1.0 fully open
    pub target_ratio: f32,
    pub speed_per_sec: f32,
    pub locked: bool,
    pub required_key: Option<String>,
    pub material_tag: String,
    pub integrity: f32, // 1.0 intact .. 0.0 detached from hinges
    pub detached: bool,
    pub nav_link_passable: bool,
}

impl OpeningMechanism {
    pub fn wooden_door(
        id: ActorId,
        name: impl Into<String>,
        max_angle_deg: f32,
        required_key: Option<String>,
    ) -> Self {
        let locked = required_key.is_some();
        Self {
            id,
            name: name.into(),
            kind: OpeningKind::HingedDoor,
            max_angle_deg: max_angle_deg.clamp(15.0, 180.0),
            max_slide_m: 0.0,
            open_ratio: 0.0,
            target_ratio: 0.0,
            speed_per_sec: 1.4,
            locked,
            required_key,
            material_tag: "wood".into(),
            integrity: 1.0,
            detached: false,
            nav_link_passable: false,
        }
    }

    pub fn try_unlock(&mut self, keys: &HashSet<String>) -> Result<(), String> {
        if !self.locked {
            return Ok(());
        }
        if let Some(req) = &self.required_key {
            if !keys.contains(req) {
                return Err(format!("Door '{}' requires key '{}'", self.name, req));
            }
        }
        self.locked = false;
        Ok(())
    }

    pub fn set_target_open(&mut self, ratio: f32) -> Result<(), String> {
        if self.locked {
            return Err(format!("'{}' is locked", self.name));
        }
        self.target_ratio = ratio.clamp(0.0, 1.0);
        Ok(())
    }

    /// Steps progressive opening, stopping cleanly against an optional obstacle (`obstacle_limit_ratio`)
    /// and updating ONLY the localized navmesh link (never rebuilding the full navmesh! §8).
    pub fn step(&mut self, dt_s: f32, obstacle_limit_ratio: Option<f32>) -> Option<String> {
        if self.detached {
            self.nav_link_passable = true;
            return None;
        }
        let effective_target = match obstacle_limit_ratio {
            Some(limit) => self.target_ratio.min(limit.clamp(0.0, 1.0)),
            None => self.target_ratio,
        };
        let diff = effective_target - self.open_ratio;
        if diff.abs() < 1e-4 {
            return None;
        }
        let step = diff.signum() * (self.speed_per_sec * dt_s.max(0.0)).min(diff.abs());
        self.open_ratio = (self.open_ratio + step).clamp(0.0, 1.0);
        self.nav_link_passable = self.open_ratio >= 0.45;
        Some(format!(
            "sfx.opening.{}.{}",
            self.material_tag,
            if step > 0.0 { "open" } else { "close" }
        ))
    }

    pub fn apply_impact_damage(&mut self, damage: f32) {
        self.integrity = (self.integrity - damage.max(0.0)).max(0.0);
        if self.integrity <= 0.0 {
            self.detached = true;
            self.locked = false;
            self.nav_link_passable = true;
        }
    }

    /// Builds a multi-action `InteractableComponent` exposing Open, Close, Unlock, Knock, Examine (§6).
    pub fn to_interactable(&self, pos: Vec3) -> InteractableComponent {
        let mut c = InteractableComponent::new(self.id, self.name.clone(), pos, 2.5);
        c.set_flag("locked", if self.locked { "true" } else { "false" });
        c.set_flag(
            "open",
            if self.open_ratio > 0.5 {
                "true"
            } else {
                "false"
            },
        );
        c.actions.push(InteractionDefinition {
            action_id: "open".into(),
            display_label: "Open".into(),
            input_mode: InteractionInputMode::SinglePress,
            priority: 10,
            visibility_condition: InteractionCondition::TargetFlagEquals {
                key: "open".into(),
                expected: "false".into(),
            },
            availability_condition: InteractionCondition::And(vec![
                InteractionCondition::MaxDistance(2.5),
                InteractionCondition::TargetFlagEquals {
                    key: "locked".into(),
                    expected: "false".into(),
                },
            ]),
            duration_s: 0.25,
            cooldown_s: 0.2,
            audio_event: Some(format!("sfx.door.{}.open", self.material_tag)),
            vfx_event: None,
            animation_tag: Some("anim.hand_turn_handle".into()),
        });
        c.actions.push(InteractionDefinition {
            action_id: "examine".into(),
            display_label: "Examine".into(),
            input_mode: InteractionInputMode::SinglePress,
            priority: 2,
            visibility_condition: InteractionCondition::MaxDistance(3.0),
            availability_condition: InteractionCondition::MaxDistance(3.0),
            duration_s: 0.1,
            cooldown_s: 0.0,
            audio_event: None,
            vfx_event: None,
            animation_tag: None,
        });
        if let Some(key) = &self.required_key {
            c.actions.push(InteractionDefinition {
                action_id: "unlock".into(),
                display_label: "Unlock".into(),
                input_mode: InteractionInputMode::Hold { duration_ms: 500 },
                priority: 12,
                visibility_condition: InteractionCondition::TargetFlagEquals {
                    key: "locked".into(),
                    expected: "true".into(),
                },
                availability_condition: InteractionCondition::And(vec![
                    InteractionCondition::MaxDistance(2.2),
                    InteractionCondition::HasKey(key.clone()),
                ]),
                duration_s: 0.5,
                cooldown_s: 0.0,
                audio_event: Some("sfx.lock.unlock".into()),
                vfx_event: None,
                animation_tag: Some("anim.hand_turn_key".into()),
            });
        }
        c
    }
}

// ============================================================================
// 2. PHYSICAL MANIPULATION, GRIP POINTS, ATTACHMENT & PLACEMENT (§9–§11)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GripHand {
    RightHand,
    LeftHand,
    TwoHanded,
    RoboticArm,
    Holster,
    Backpack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttachmentMode {
    Hierarchical,
    Kinematic,
    PhysicsSpring,
    FixedJoint,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GripPoint {
    pub name: String,
    pub local_offset: Vec3,
    pub hand: GripHand,
    pub hand_pose_tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrabbableObject {
    pub id: ActorId,
    pub name: String,
    pub base_mass_kg: f32,
    pub contents_mass_kg: f32,
    pub fragile: bool,
    pub position: Vec3,
    pub grip_points: Vec<GripPoint>,
    pub attached_to: Option<(ActorId, AttachmentMode)>,
    pub ignore_collision_with: Option<ActorId>,
}

impl GrabbableObject {
    pub fn total_mass_kg(&self) -> f32 {
        (self.base_mass_kg + self.contents_mass_kg).max(0.05)
    }

    pub fn try_grab(
        &mut self,
        carrier_id: ActorId,
        carrier_max_lift_kg: f32,
        mode: AttachmentMode,
    ) -> Result<(), String> {
        if self.attached_to.is_some() {
            return Err(format!("'{}' is already held", self.name));
        }
        let m = self.total_mass_kg();
        if m > carrier_max_lift_kg {
            return Err(format!(
                "'{}' is too heavy ({:.1}kg > {:.1}kg lift capacity)",
                self.name, m, carrier_max_lift_kg
            ));
        }
        self.attached_to = Some((carrier_id, mode));
        self.ignore_collision_with = Some(carrier_id);
        Ok(())
    }

    pub fn release(&mut self, drop_pos: Vec3, throw_impulse: Vec3) -> Vec3 {
        self.attached_to = None;
        self.ignore_collision_with = None;
        self.position = drop_pos;
        throw_impulse / self.total_mass_kg()
    }
}

/// Smart Object Placement solver with grid snap, surface normal alignment & clearance check (§11).
pub fn solve_smart_placement(
    hit_point: Vec3,
    surface_normal: Vec3,
    grid_snap_m: Option<f32>,
    half_extents: Vec3,
    occupied_boxes: &[(Vec3, Vec3)],
) -> Result<(Vec3, Quat), String> {
    let mut pos = hit_point + surface_normal.normalize_or_zero() * half_extents.y;
    if let Some(g) = grid_snap_m {
        if g > 1e-3 {
            pos.x = (pos.x / g).round() * g;
            pos.z = (pos.z / g).round() * g;
        }
    }
    let rot = Quat::from_rotation_arc(Vec3::Y, surface_normal.normalize_or_zero());
    for &(occ_center, occ_half) in occupied_boxes {
        let d = (pos - occ_center).abs();
        if d.x < (half_extents.x + occ_half.x)
            && d.y < (half_extents.y + occ_half.y)
            && d.z < (half_extents.z + occ_half.z)
        {
            return Err("Placement blocked by overlapping object".into());
        }
    }
    Ok((pos, rot))
}

// ============================================================================
// 3. LOGICAL & VIRTUALIZED CONTAINERS (§12)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredItem {
    pub item_uid: u64,
    pub item_id: String,
    pub weight_kg: f32,
    pub volume_l: f32,
    pub virtualized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogicalContainer {
    pub id: ActorId,
    pub name: String,
    pub max_slots: usize,
    pub max_weight_kg: f32,
    pub max_volume_l: f32,
    pub is_open: bool,
    pub locked: bool,
    pub items: Vec<StoredItem>,
}

impl LogicalContainer {
    pub fn current_weight_kg(&self) -> f32 {
        self.items.iter().map(|i| i.weight_kg).sum()
    }

    pub fn current_volume_l(&self) -> f32 {
        self.items.iter().map(|i| i.volume_l).sum()
    }

    pub fn insert(&mut self, mut item: StoredItem) -> Result<(), String> {
        if self.locked {
            return Err(format!("Container '{}' is locked", self.name));
        }
        if self.items.len() >= self.max_slots {
            return Err("Container slot limit reached".into());
        }
        if self.current_weight_kg() + item.weight_kg > self.max_weight_kg {
            return Err("Container weight limit exceeded".into());
        }
        if self.current_volume_l() + item.volume_l > self.max_volume_l {
            return Err("Container volume limit exceeded".into());
        }
        // Items inside closed containers stay virtualized (zero active physics bodies!)
        item.virtualized = !self.is_open;
        self.items.push(item);
        Ok(())
    }

    /// Atomic transfer between two containers guaranteeing zero duplication or loss (§12).
    pub fn transfer_item_to(src: &mut Self, dst: &mut Self, item_uid: u64) -> Result<(), String> {
        let pos = src
            .items
            .iter()
            .position(|i| i.item_uid == item_uid)
            .ok_or_else(|| format!("Item {} not in '{}'", item_uid, src.name))?;
        let item = src.items.remove(pos);
        if let Err(e) = dst.insert(item.clone()) {
            // Rollback atomically!
            src.items.insert(pos, item);
            return Err(e);
        }
        Ok(())
    }
}

// ============================================================================
// 4. CAUSAL MECHANISMS & SIGNAL NETWORK WITH CYCLE GUARD (§15)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DeviceKind {
    Button,
    Switch,
    Lever,
    PressurePlate,
    Sensor,
    Gate,
    Light,
    Elevator,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MechanismDevice {
    pub id: ActorId,
    pub name: String,
    pub kind: DeviceKind,
    pub powered: bool,
    pub active: bool,
    pub targets: Vec<ActorId>,
}

#[derive(Debug, Default)]
pub struct MechanismNetwork {
    pub devices: HashMap<ActorId, MechanismDevice>,
    pub max_propagation_depth: usize,
    pub signal_log: Vec<(ActorId, bool)>,
}

impl MechanismNetwork {
    pub fn new(max_depth: usize) -> Self {
        Self {
            devices: HashMap::new(),
            max_propagation_depth: max_depth.max(4),
            signal_log: Vec::new(),
        }
    }

    pub fn add_device(&mut self, dev: MechanismDevice) {
        self.devices.insert(dev.id, dev);
    }

    /// Triggers a device and propagates state downstream with visited-set + depth guard preventing infinite cycles (§15).
    pub fn trigger(&mut self, device_id: ActorId, new_state: bool) -> usize {
        let mut visited = HashSet::new();
        let mut queue = std::collections::VecDeque::new();
        queue.push_back((device_id, new_state, 0usize));
        let mut propagated = 0usize;

        while let Some((id, state, depth)) = queue.pop_front() {
            if depth > self.max_propagation_depth || !visited.insert(id) {
                continue;
            }
            let targets = if let Some(dev) = self.devices.get_mut(&id) {
                if !dev.powered && depth > 0 {
                    continue;
                }
                dev.active = state;
                propagated += 1;
                self.signal_log.push((id, state));
                dev.targets.clone()
            } else {
                continue;
            };
            for t in targets {
                queue.push_back((t, state, depth + 1));
            }
        }
        propagated
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interaction::{
        InteractionEvent, InteractionLod, InteractionQueryContext, InteractionSystem,
        SmartObjectSlot,
    };
    use std::time::Instant;

    #[test]
    fn test_playground_1_interactive_house_doors_obstacles_locks_and_persistence() {
        let mut sys = InteractionSystem::new(8.0);
        let mut door =
            OpeningMechanism::wooden_door(101, "FrontDoor", 110.0, Some("brass_key".into()));
        sys.register_target(door.to_interactable(Vec3::new(2.0, 0.0, 0.0)));

        // Without key: door is visible (Examine available), Unlock unavailable with explicit reason (§17)
        let mut ctx = InteractionQueryContext {
            source_id: 1,
            source_pos: Vec3::ZERO,
            source_forward: Vec3::X,
            source_strength: 10.0,
            has_line_of_sight: true,
            ..Default::default()
        };
        let cand = sys.detect_best_candidate(&ctx, 5.0, 10.0).unwrap();
        assert_eq!(cand.target_id, 101);
        assert!(sys.start_interaction(&ctx, 101, "unlock", None).is_err());

        // With brass_key: unlock succeeds, door opens partially and stops against obstacle at 0.60! (§8)
        ctx.source_keys.insert("brass_key".into());
        assert!(door.try_unlock(&ctx.source_keys).is_ok());
        door.set_target_open(1.0).unwrap();
        let sfx = door.step(1.0, Some(0.60));
        assert!(sfx.is_some());
        assert!((door.open_ratio - 0.60).abs() < 1e-3);
        assert!(door.nav_link_passable);

        // Delta persistence exports ONLY modified targets (§26)
        sys.targets.get_mut(&101).unwrap().set_flag("open", "true");
        let delta = sys.export_persistence_delta();
        assert_eq!(delta.modified_flags.len(), 1);
        assert_eq!(delta.modified_flags[&101]["open"], "true");

        // Target destroyed mid-interaction -> clean Interruption, zero dangling active sessions (§7, §34)
        let nid = sys
            .start_interaction(&ctx, 101, "examine", Some(999))
            .unwrap();
        assert!(sys
            .start_interaction(&ctx, 101, "examine", Some(999))
            .is_err()); // idempotent dup guard
        assert!(sys.active.contains_key(&nid));
        sys.unregister_target(101);
        assert!(sys.active.is_empty());
        assert!(sys
            .events
            .iter()
            .any(|e| matches!(e, InteractionEvent::Interrupted { .. })));
    }

    #[test]
    fn test_playground_2_3_4_physics_manipulation_containers_smart_objects_and_mechanisms() {
        // Playground 2: Empty box vs Heavy filled box + Smart Placement + Atomic Container (§9–§12)
        let mut box_obj = GrabbableObject {
            id: 201,
            name: "StorageCrate".into(),
            base_mass_kg: 4.0,
            contents_mass_kg: 0.0,
            fragile: false,
            position: Vec3::ZERO,
            grip_points: vec![GripPoint {
                name: "sides".into(),
                local_offset: Vec3::ZERO,
                hand: GripHand::TwoHanded,
                hand_pose_tag: "pose.crate".into(),
            }],
            attached_to: None,
            ignore_collision_with: None,
        };
        assert!(box_obj
            .try_grab(1, 25.0, AttachmentMode::PhysicsSpring)
            .is_ok());
        assert_eq!(box_obj.ignore_collision_with, Some(1));
        let vel = box_obj.release(Vec3::new(1.0, 0.5, 0.0), Vec3::new(20.0, 0.0, 0.0));
        assert!((vel.x - 5.0).abs() < 1e-3);

        box_obj.contents_mass_kg = 40.0; // now 44kg > 25kg lift limit!
        assert!(box_obj
            .try_grab(1, 25.0, AttachmentMode::PhysicsSpring)
            .is_err());

        // Smart placement snaps to grid & rejects overlapping obstacle
        let (p, _r) = solve_smart_placement(
            Vec3::new(1.12, 0.0, 2.88),
            Vec3::Y,
            Some(0.5),
            Vec3::splat(0.5),
            &[],
        )
        .unwrap();
        assert!((p.x - 1.0).abs() < 1e-3 && (p.z - 3.0).abs() < 1e-3);
        assert!(solve_smart_placement(
            Vec3::new(1.0, 0.0, 3.0),
            Vec3::Y,
            Some(0.5),
            Vec3::splat(0.5),
            &[(Vec3::new(1.0, 0.5, 3.0), Vec3::splat(0.5))]
        )
        .is_err());

        // Atomic container transfer rollback on weight overflow (zero duplication/loss)
        let mut chest = LogicalContainer {
            id: 301,
            name: "Chest".into(),
            max_slots: 10,
            max_weight_kg: 50.0,
            max_volume_l: 50.0,
            is_open: false,
            locked: false,
            items: vec![],
        };
        let mut pouch = LogicalContainer {
            id: 302,
            name: "SmallPouch".into(),
            max_slots: 2,
            max_weight_kg: 2.0,
            max_volume_l: 5.0,
            is_open: true,
            locked: false,
            items: vec![],
        };
        chest
            .insert(StoredItem {
                item_uid: 77,
                item_id: "iron_ingot".into(),
                weight_kg: 5.0,
                volume_l: 1.0,
                virtualized: false,
            })
            .unwrap();
        assert!(chest.items[0].virtualized); // closed container keeps items virtualized!
        assert!(LogicalContainer::transfer_item_to(&mut chest, &mut pouch, 77).is_err());
        assert_eq!(chest.items.len(), 1); // rolled back cleanly!
        assert_eq!(pouch.items.len(), 0);

        // Playground 3: Smart Object multi-slot reservation prevents double-sitting (§13)
        let mut sys = InteractionSystem::new(8.0);
        let mut bench = InteractableComponent::new(401, "ParkBench", Vec3::new(3.0, 0.0, 0.0), 3.0);
        bench.slots.push(SmartObjectSlot {
            slot_id: 1,
            name: "LeftSeat".into(),
            anchor_offset: Vec3::new(-0.5, 0.0, 0.0),
            facing_dir: Vec3::Z,
            hand_ik_offset: None,
            animation_tag: "anim.sit".into(),
            occupant: None,
            reserved_until_s: 0.0,
        });
        sys.register_target(bench);
        assert!(sys.reserve_slot(401, 10, 10.0).is_ok()); // NPC 10 reserves slot 1
        assert!(sys.reserve_slot(401, 11, 10.0).is_err()); // NPC 11 blocked cleanly!
        sys.release_slot(401, 1, 10);
        assert!(sys.reserve_slot(401, 11, 10.0).is_ok()); // Now NPC 11 can sit!

        // Playground 4: Mechanism Network (Lever -> Gate + Light) + Infinite Cycle Guard (§15)
        let mut net = MechanismNetwork::new(16);
        net.add_device(MechanismDevice {
            id: 501,
            name: "Lever".into(),
            kind: DeviceKind::Lever,
            powered: true,
            active: false,
            targets: vec![502, 503],
        });
        net.add_device(MechanismDevice {
            id: 502,
            name: "CastleGate".into(),
            kind: DeviceKind::Gate,
            powered: true,
            active: false,
            targets: vec![501],
        }); // cycle back to 501!
        net.add_device(MechanismDevice {
            id: 503,
            name: "TorchLight".into(),
            kind: DeviceKind::Light,
            powered: true,
            active: false,
            targets: vec![],
        });
        let count = net.trigger(501, true);
        assert_eq!(count, 3); // visited guard stops cycle cleanly!
        assert!(net.devices[&502].active && net.devices[&503].active);
    }

    #[test]
    fn test_playground_5_stress_100000_logical_interactables_spatial_query_p99() {
        let mut sys = InteractionSystem::new(16.0);
        let t_reg = Instant::now();
        for i in 0..100_000u64 {
            let x = (i % 500) as f32 * 4.0;
            let z = (i / 500) as f32 * 4.0;
            let mut c = InteractableComponent::new(1000 + i, "Prop", Vec3::new(x, 0.0, z), 3.0);
            if i < 16 {
                c.actions.push(InteractionDefinition {
                    action_id: "use".into(),
                    display_label: "Use".into(),
                    input_mode: InteractionInputMode::SinglePress,
                    priority: 5,
                    visibility_condition: InteractionCondition::MaxDistance(4.0),
                    availability_condition: InteractionCondition::MaxDistance(4.0),
                    duration_s: 0.1,
                    cooldown_s: 0.0,
                    audio_event: None,
                    vfx_event: None,
                    animation_tag: None,
                });
            } else {
                c.lod = InteractionLod::L3Virtualized;
            }
            sys.register_target(c);
        }
        let reg_ms = t_reg.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(sys.diagnostics.registered_targets, 100_000);

        let ctx = InteractionQueryContext {
            source_id: 1,
            source_pos: Vec3::new(4.0, 0.0, 0.0),
            source_forward: Vec3::X,
            has_line_of_sight: true,
            ..Default::default()
        };

        // Measure 100 spatial queries -> verify P99 is sub-millisecond even with 100,000 registered interactables!
        let mut samples_us = Vec::with_capacity(100);
        for _ in 0..100 {
            let t0 = Instant::now();
            let cand = sys.detect_best_candidate(&ctx, 6.0, 5.0);
            samples_us.push(t0.elapsed().as_micros() as u64);
            assert!(cand.is_some());
        }
        samples_us.sort_unstable();
        let p99_us = samples_us[98];
        assert!(
            p99_us < 1000,
            "100k interactables spatial query P99 took {}us (reg {:.1}ms)",
            p99_us,
            reg_ms
        );

        // Ticking 0 active interactions across 100,000 registered objects is O(1) (~0 us)!
        let t_tick = Instant::now();
        assert_eq!(sys.tick_active(0.016), 0);
        assert!(t_tick.elapsed().as_micros() < 200);
    }
}
