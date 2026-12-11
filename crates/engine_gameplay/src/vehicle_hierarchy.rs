//! Modular High-Fidelity Vehicle Hierarchy, Interiors, Working Instrumentation,
//! Multi-Layer Physical Destruction, Interior Streaming & Data-Driven Asset Prefabs.
//!
//! Strictly game-agnostic and data-driven: contains zero embedded mesh buffers or trademarks.
//! Connects `VehicleAsset` to `engine_core::surface_material` and `engine_physics::material_physics`.

use crate::vehicle::{VehicleAsset, VehicleKind};
use engine_core::surface_material::{
    AutomotiveFinishKind, AutomotivePaintProfile, GlassOpticalProfile,
};
use engine_physics::material_physics::{
    DamageStage, DestructionBudgetManager, ImpactResponse, LayeredCompositeMaterial,
    MaterialSimLod, ProgressiveDamageState,
};
use engine_physics::materials::MaterialKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehiclePartCategory {
    Chassis,
    BodyPanel,
    Hood,
    Trunk,
    Bumper,
    Fender,
    Door,
    WindowGlass,
    Mirror,
    WheelTire,
    WheelRim,
    BrakeDisc,
    BrakeCaliper,
    SuspensionStrut,
    EngineBlock,
    Radiator,
    BatteryPack,
    TransmissionCase,
    Exhaust,
    Dashboard,
    SteeringWheel,
    Pedal,
    GearShifter,
    HandbrakeLever,
    Seat,
    InstrumentCluster,
    InfotainmentDisplay,
    Handrail,
    StopRequestButton,
    WheelchairRamp,
    DestinationDisplay,
    Handlebar,
    FrontFork,
    Swingarm,
    ChainDrive,
    DeckPlatform,
    FoldingStem,
    Kickstand,
    Headlight,
    Taillight,
    TurnSignal,
    Wiper,
}

/// Separate collider roles (§18): solver physics vs interaction raycasts vs localized impact vs walkable interior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleColliderRole {
    PhysicalSolver,
    InteractionRaycast,
    LocalizedDamageDetail,
    InteriorWalkable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartArticulation {
    pub axis: [f32; 3],
    /// Hinge pivot relative to the part mesh center. `None` keeps legacy
    /// prefab compatibility and lets tools infer a pivot from the part shape.
    #[serde(default)]
    pub pivot_local: Option<[f32; 3]>,
    pub min_deg: f32,
    pub max_deg: f32,
    pub current_deg: f32,
    pub target_deg: f32,
    pub speed_deg_per_sec: f32,
    pub motorized: bool,
    pub jammed: bool,
}

impl PartArticulation {
    pub fn hinged(axis: [f32; 3], max_deg: f32, motorized: bool) -> Self {
        Self {
            axis,
            pivot_local: None,
            min_deg: 0.0,
            max_deg,
            current_deg: 0.0,
            target_deg: 0.0,
            speed_deg_per_sec: 110.0,
            motorized,
            jammed: false,
        }
    }

    pub fn hinged_at(axis: [f32; 3], pivot_local: [f32; 3], max_deg: f32, motorized: bool) -> Self {
        let mut articulation = Self::hinged(axis, max_deg, motorized);
        articulation.pivot_local = Some(pivot_local);
        articulation
    }

    pub fn step(&mut self, dt: f32) {
        if self.jammed
            || !dt.is_finite()
            || dt <= 0.0
            || !self.speed_deg_per_sec.is_finite()
            || !self.current_deg.is_finite()
            || !self.target_deg.is_finite()
            || !self.min_deg.is_finite()
            || !self.max_deg.is_finite()
        {
            return;
        }
        self.target_deg = self.target_deg.clamp(self.min_deg, self.max_deg);
        let diff = self.target_deg - self.current_deg;
        let max_step = self.speed_deg_per_sec.max(0.0) * dt;
        if diff.abs() <= max_step {
            self.current_deg = self.target_deg;
        } else {
            self.current_deg += diff.signum() * max_step;
        }
    }
}

/// Gives legacy or procedurally authored parts a deterministic local hinge
/// edge. Reference prefab builders persist this result into the articulation
/// data; custom assets can instead author `pivot_local` directly.
pub fn infer_vehicle_part_pivot(
    category: VehiclePartCategory,
    local_offset: [f32; 3],
    dimensions: [f32; 3],
    axis: [f32; 3],
) -> [f32; 3] {
    let axis_len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if !axis_len.is_finite() || axis_len <= f32::EPSILON {
        return [0.0; 3];
    }
    let normalized = [axis[0] / axis_len, axis[1] / axis_len, axis[2] / axis_len];
    let mut hinge_axis = None;
    for i in 0..3 {
        if normalized[i].abs() < 0.5
            && hinge_axis.is_none_or(|current| dimensions[i] > dimensions[current])
        {
            hinge_axis = Some(i);
        }
    }
    let Some(hinge_axis) = hinge_axis else {
        return [0.0; 3];
    };
    let sign = match category {
        VehiclePartCategory::Hood | VehiclePartCategory::FoldingStem => -1.0,
        VehiclePartCategory::Mirror => local_offset[0].signum(),
        _ => 1.0,
    };
    let mut pivot = [0.0; 3];
    pivot[hinge_axis] = dimensions[hinge_axis].max(0.0) * 0.5 * sign;
    pivot
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehiclePartNode {
    pub id: String,
    pub parent_id: Option<String>,
    pub category: VehiclePartCategory,
    pub local_offset: [f32; 3],
    pub dimensions: [f32; 3],
    pub mass_kg: f32,
    pub physical_material: MaterialKind,
    pub layered_composite: Option<LayeredCompositeMaterial>,
    pub damage: ProgressiveDamageState,
    pub collider_role: VehicleColliderRole,
    pub articulation: Option<PartArticulation>,
    pub detach_energy_j: Option<f32>,
    pub attached: bool,
    /// Maximum Interior Streaming LOD where this part stays resident (`0` = close cockpit only, `3` = always visible).
    pub interior_lod_max: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VehicleDamageLod {
    DynamicDeform0,
    ParametricMorph1,
    PrebakedSwap2,
    LogicalState3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum InteriorStreamingLod {
    FullCabin0 = 0,
    SimplifiedCabin1 = 1,
    GlassSilhouette2 = 2,
    Minimal3 = 3,
}

impl InteriorStreamingLod {
    pub fn select(
        distance_m: f32,
        is_occupied_by_player: bool,
        enter_requested: bool,
        interior_camera_active: bool,
    ) -> Self {
        if is_occupied_by_player || enter_requested || interior_camera_active || distance_m < 6.0 {
            Self::FullCabin0
        } else if distance_m < 18.0 {
            Self::SimplifiedCabin1
        } else if distance_m < 48.0 {
            Self::GlassSilhouette2
        } else {
            Self::Minimal3
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstrumentKind {
    SpeedometerKmh,
    TachometerRpm,
    OdometerKm,
    FuelOrBatteryPct,
    CoolantTempC,
    GearIndicator,
    RangeKm,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstrumentGaugeSpec {
    pub id: String,
    pub kind: InstrumentKind,
    pub digital: bool,
    pub min_value: f32,
    pub max_value: f32,
    pub current_value: f32,
    pub unit: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IndicatorLightMode {
    Off,
    SolidOn,
    Blinking,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InfotainmentUnit {
    pub powered_on: bool,
    pub source: String, // "Radio", "Playlist", "GPS", "Muted"
    pub active_station_or_track: String,
    pub volume: f32,
    pub gps_route_active: bool,
}

impl Default for InfotainmentUnit {
    fn default() -> Self {
        Self {
            powered_on: true,
            source: "Radio".into(),
            active_station_or_track: "FM 101.5 Studio".into(),
            volume: 0.65,
            gps_route_active: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InteriorControlState {
    pub steering_wheel_deg: f32,
    pub throttle_pedal: f32,
    pub brake_pedal: f32,
    pub clutch_pedal: f32,
    pub wipers_speed: f32,
    pub interior_light_on: bool,
    pub scooter_folded: bool,
    pub kickstand_deployed: bool,
    pub bus_kneeling_active: bool,
    pub bus_stop_requested: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VehicleCameraSocket {
    pub id: String,
    pub local_pos: [f32; 3],
    pub look_dir: [f32; 3],
    pub fov_deg: f32,
    pub interior_view: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirrorRenderConfig {
    pub enabled: bool,
    pub resolution_px: [u32; 2],
    pub update_hz: u32,
    pub alternating_eyes: bool,
    pub cull_distance_m: f32,
}

impl Default for MirrorRenderConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            resolution_px: [512, 256],
            update_hz: 30,
            alternating_eyes: true,
            cull_distance_m: 120.0,
        }
    }
}

/// Longitudinal curved body cross-section data used by the geometry loft generator
/// (keeps mesh generation 100% data-driven rather than hardcoded in the runtime plugin).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CoachworkStationSpec {
    pub z: f32,
    pub center_y: f32,
    pub half_width: f32,
    pub half_height: f32,
    pub roundness_power: f32,
}

/// Real functional gameplay penalties derived from physical part damage (§22).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionalDamagePenalties {
    pub engine_torque_mult: f32,
    pub cooling_efficiency: f32,
    pub tire_grip_mult: f32,
    pub steering_pull_bias: f32,
    pub headlights_working: usize,
    pub jammed_doors: usize,
    pub detached_parts: usize,
    pub windshield_visibility: f32,
}

/// Complete High-Fidelity Data-Driven Vehicle Asset Prefab (§5, §13–§17, §49).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HighFidelityVehiclePrefab {
    pub schema_version: u32,
    pub base: VehicleAsset,
    pub paint: AutomotivePaintProfile,
    pub glass: GlassOpticalProfile,
    pub coachwork_profile: Vec<CoachworkStationSpec>,
    pub parts: Vec<VehiclePartNode>,
    pub gauges: Vec<InstrumentGaugeSpec>,
    pub indicators: BTreeMap<String, IndicatorLightMode>,
    pub infotainment: InfotainmentUnit,
    pub controls: InteriorControlState,
    pub cameras: Vec<VehicleCameraSocket>,
    pub mirrors: MirrorRenderConfig,
    pub damage_lod: VehicleDamageLod,
    pub interior_lod: InteriorStreamingLod,
}

impl HighFidelityVehiclePrefab {
    /// Updates gauges, warning indicators, steering wheel, and pedals from live vehicle telemetry.
    pub fn sync_cockpit_telemetry(
        &mut self,
        speed_kmh: f32,
        rpm: f32,
        gear: i32,
        throttle: f32,
        brake: f32,
        steer_norm: f32,
        handbrake: bool,
        energy_pct: f32,
    ) {
        self.controls.steering_wheel_deg = steer_norm.clamp(-1.0, 1.0) * 450.0;
        self.controls.throttle_pedal = throttle.clamp(0.0, 1.0);
        self.controls.brake_pedal = brake.clamp(0.0, 1.0);

        let penalties = self.evaluate_functional_damage();
        for g in &mut self.gauges {
            let target = match g.kind {
                InstrumentKind::SpeedometerKmh => speed_kmh,
                InstrumentKind::TachometerRpm => rpm,
                InstrumentKind::FuelOrBatteryPct => energy_pct.clamp(0.0, 100.0),
                InstrumentKind::GearIndicator => gear as f32,
                InstrumentKind::CoolantTempC => 88.0 + (1.0 - penalties.cooling_efficiency) * 38.0,
                InstrumentKind::RangeKm => energy_pct * 3.8,
                InstrumentKind::OdometerKm => g.current_value + (speed_kmh / 3600.0) * (1.0 / 60.0),
            };
            g.current_value = target.clamp(g.min_value, g.max_value);
        }

        let any_door_open = self.parts.iter().any(|p| {
            p.category == VehiclePartCategory::Door
                && p.articulation.as_ref().is_some_and(|a| a.current_deg > 1.0)
        });
        self.indicators.insert(
            "Handbrake".into(),
            if handbrake {
                IndicatorLightMode::SolidOn
            } else {
                IndicatorLightMode::Off
            },
        );
        self.indicators.insert(
            "DoorOpen".into(),
            if any_door_open {
                IndicatorLightMode::SolidOn
            } else {
                IndicatorLightMode::Off
            },
        );
        self.indicators.insert(
            "LowEnergy".into(),
            if energy_pct < 15.0 {
                IndicatorLightMode::Blinking
            } else {
                IndicatorLightMode::Off
            },
        );
        self.indicators.insert(
            "CheckEngine".into(),
            if penalties.engine_torque_mult < 0.75 {
                IndicatorLightMode::SolidOn
            } else {
                IndicatorLightMode::Off
            },
        );
    }

    pub fn set_part_open(&mut self, part_id: &str, open: bool) -> bool {
        if let Some(p) = self
            .parts
            .iter_mut()
            .find(|p| p.id == part_id && p.attached)
        {
            if let Some(art) = &mut p.articulation {
                if art.jammed {
                    return false;
                }
                art.target_deg = if open { art.max_deg } else { art.min_deg };
                return true;
            }
        }
        false
    }

    /// Advances attached articulated parts toward their requested angles without allocating.
    pub fn step_articulations(&mut self, dt: f32) {
        for part in &mut self.parts {
            if part.attached {
                if let Some(articulation) = &mut part.articulation {
                    articulation.step(dt);
                }
            }
        }
    }

    /// Applies localized physical impact energy (Joules) to a specific modular part,
    /// evaluating multilayer composite penetration, ductile denting / brittle shatter,
    /// door jamming, and part detachment.
    pub fn apply_localized_impact(
        &mut self,
        part_id: &str,
        impact_energy_j: f32,
        budget: &mut DestructionBudgetManager,
    ) -> Option<(ImpactResponse, Option<String>)> {
        let p = self.parts.iter_mut().find(|p| p.id == part_id)?;
        let exposed_layer = p
            .layered_composite
            .as_mut()
            .and_then(|stack| stack.apply_surface_penetration(impact_energy_j));
        let resp = p.damage.apply_impact(impact_energy_j, 0.5, budget);

        if p.category == VehiclePartCategory::WindowGlass && p.damage.integrity < 0.65 {
            self.glass.crack_density = (1.0 - p.damage.integrity).clamp(0.0, 1.0);
        }
        if p.category == VehiclePartCategory::Door && p.damage.plastic_dent_mm > 18.0 {
            if let Some(art) = &mut p.articulation {
                art.jammed = true;
            }
        }
        if let Some(thresh) = p.detach_energy_j {
            if impact_energy_j >= thresh || p.damage.stage == DamageStage::Destroyed {
                p.attached = false;
            }
        }
        Some((resp, exposed_layer))
    }

    pub fn repair_all(&mut self) {
        self.glass.crack_density = 0.0;
        for p in &mut self.parts {
            p.damage.repair(1.0);
            p.attached = true;
            if let Some(stack) = &mut p.layered_composite {
                for l in &mut stack.layers {
                    l.integrity = 1.0;
                }
            }
            if let Some(art) = &mut p.articulation {
                art.jammed = false;
            }
        }
    }

    pub fn evaluate_functional_damage(&self) -> FunctionalDamagePenalties {
        let mut engine_mult = 1.0f32;
        let mut cooling = 1.0f32;
        let mut tire_sum = 0.0f32;
        let mut tire_cnt = 0usize;
        let mut pull = 0.0f32;
        let mut lights_ok = 0usize;
        let mut jammed = 0usize;
        let mut detached = 0usize;
        let mut visibility = 1.0f32;

        for p in &self.parts {
            if !p.attached {
                detached += 1;
            }
            let integ = if p.attached { p.damage.integrity } else { 0.0 };
            match p.category {
                VehiclePartCategory::EngineBlock | VehiclePartCategory::BatteryPack => {
                    engine_mult = engine_mult.min(0.25 + 0.75 * integ);
                }
                VehiclePartCategory::Radiator => {
                    cooling = cooling.min(integ);
                }
                VehiclePartCategory::WheelTire => {
                    tire_sum += 0.30 + 0.70 * integ;
                    tire_cnt += 1;
                    if integ < 0.7 {
                        pull += p.local_offset[0].signum() * (1.0 - integ) * 0.35;
                    }
                }
                VehiclePartCategory::Headlight if integ > 0.35 => {
                    lights_ok += 1;
                }
                VehiclePartCategory::Door => {
                    if p.articulation.as_ref().is_some_and(|a| a.jammed) {
                        jammed += 1;
                    }
                }
                VehiclePartCategory::WindowGlass if p.id.contains("windshield") => {
                    visibility = (0.35 + 0.65 * integ).clamp(0.35, 1.0);
                }
                _ => {}
            }
        }

        FunctionalDamagePenalties {
            engine_torque_mult: engine_mult,
            cooling_efficiency: cooling,
            tire_grip_mult: if tire_cnt > 0 {
                tire_sum / tire_cnt as f32
            } else {
                1.0
            },
            steering_pull_bias: pull.clamp(-0.6, 0.6),
            headlights_working: lights_ok,
            jammed_doors: jammed,
            detached_parts: detached,
            windshield_visibility: visibility,
        }
    }

    pub fn visible_parts_for_interior_lod(&self) -> Vec<&VehiclePartNode> {
        let max_lod = self.interior_lod as u8;
        self.parts
            .iter()
            .filter(|p| p.attached && p.interior_lod_max >= max_lod)
            .collect()
    }

    pub fn save_to_json(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn load_from_json(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&raw).map_err(|e| e.to_string())
    }

    // ========================================================================
    // 4 DELIVERABLE REFERENCE VEHICLE ASSET BUILDERS (§13–§16, §49)
    // ========================================================================

    fn mk_part(
        id: &str,
        parent: Option<&str>,
        cat: VehiclePartCategory,
        pos: [f32; 3],
        dim: [f32; 3],
        mass: f32,
        mat: MaterialKind,
        thick_m: f32,
        stack: Option<LayeredCompositeMaterial>,
        role: VehicleColliderRole,
        art: Option<PartArticulation>,
        detach_j: Option<f32>,
        int_lod: u8,
    ) -> VehiclePartNode {
        let articulation = art.map(|mut articulation| {
            if articulation.pivot_local.is_none() {
                articulation.pivot_local =
                    Some(infer_vehicle_part_pivot(cat, pos, dim, articulation.axis));
            }
            articulation
        });
        VehiclePartNode {
            id: id.into(),
            parent_id: parent.map(Into::into),
            category: cat,
            local_offset: pos,
            dimensions: dim,
            mass_kg: mass,
            physical_material: mat,
            layered_composite: stack,
            damage: ProgressiveDamageState::new(mat, thick_m, MaterialSimLod::Destructible),
            collider_role: role,
            articulation,
            detach_energy_j: detach_j,
            attached: true,
            interior_lod_max: int_lod,
        }
    }

    /// Vehicle Asset 001 — High-Fidelity Original Sedan Automobile (§13, §49).
    pub fn build_reference_automobile() -> Self {
        use VehicleColliderRole::*;
        use VehiclePartCategory::*;
        let base = VehicleAsset::from_preset("vehicle_001_automobile", VehicleKind::Sedan);
        let panel = || Some(LayeredCompositeMaterial::car_body_panel());
        let parts = vec![
            Self::mk_part(
                "chassis_frame",
                None,
                Chassis,
                [0.0, 0.28, 0.0],
                [1.78, 0.22, 4.45],
                420.0,
                MaterialKind::HighStrengthSteel,
                0.004,
                None,
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "hood_front",
                Some("chassis_frame"),
                Hood,
                [0.0, 0.82, 1.55],
                [1.56, 0.08, 1.25],
                22.0,
                MaterialKind::Aluminum,
                0.0012,
                panel(),
                LocalizedDamageDetail,
                Some(PartArticulation::hinged_at(
                    [1.0, 0.0, 0.0],
                    [0.0, 0.0, -0.625],
                    68.0,
                    false,
                )),
                Some(18_000.0),
                3,
            ),
            Self::mk_part(
                "bumper_front",
                Some("chassis_frame"),
                Bumper,
                [0.0, 0.42, 2.24],
                [1.76, 0.34, 0.28],
                9.5,
                MaterialKind::Polycarbonate,
                0.0035,
                None,
                PhysicalSolver,
                None,
                Some(9_500.0),
                3,
            ),
            Self::mk_part(
                "bumper_rear",
                Some("chassis_frame"),
                Bumper,
                [0.0, 0.44, -2.22],
                [1.76, 0.36, 0.28],
                9.5,
                MaterialKind::Polycarbonate,
                0.0035,
                None,
                PhysicalSolver,
                None,
                Some(9_500.0),
                3,
            ),
            Self::mk_part(
                "trunk_lid",
                Some("chassis_frame"),
                Trunk,
                [0.0, 0.92, -1.78],
                [1.48, 0.10, 0.88],
                18.0,
                MaterialKind::Steel,
                0.001,
                panel(),
                LocalizedDamageDetail,
                Some(PartArticulation::hinged_at(
                    [-1.0, 0.0, 0.0],
                    [0.0, 0.0, 0.44],
                    72.0,
                    false,
                )),
                Some(16_500.0),
                3,
            ),
            Self::mk_part(
                "door_front_left",
                Some("chassis_frame"),
                Door,
                [-0.89, 0.72, 0.32],
                [0.12, 0.88, 1.06],
                28.0,
                MaterialKind::Steel,
                0.001,
                panel(),
                InteractionRaycast,
                Some(PartArticulation::hinged_at(
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.53],
                    70.0,
                    false,
                )),
                Some(24_000.0),
                3,
            ),
            Self::mk_part(
                "door_front_right",
                Some("chassis_frame"),
                Door,
                [0.89, 0.72, 0.32],
                [0.12, 0.88, 1.06],
                28.0,
                MaterialKind::Steel,
                0.001,
                panel(),
                InteractionRaycast,
                Some(PartArticulation::hinged_at(
                    [0.0, -1.0, 0.0],
                    [0.0, 0.0, 0.53],
                    70.0,
                    false,
                )),
                Some(24_000.0),
                3,
            ),
            Self::mk_part(
                "door_rear_left",
                Some("chassis_frame"),
                Door,
                [-0.89, 0.72, -0.68],
                [0.12, 0.88, 0.96],
                24.0,
                MaterialKind::Steel,
                0.001,
                panel(),
                InteractionRaycast,
                Some(PartArticulation::hinged_at(
                    [0.0, 1.0, 0.0],
                    [0.0, 0.0, 0.48],
                    68.0,
                    false,
                )),
                Some(24_000.0),
                3,
            ),
            Self::mk_part(
                "door_rear_right",
                Some("chassis_frame"),
                Door,
                [0.89, 0.72, -0.68],
                [0.12, 0.88, 0.96],
                24.0,
                MaterialKind::Steel,
                0.001,
                panel(),
                InteractionRaycast,
                Some(PartArticulation::hinged_at(
                    [0.0, -1.0, 0.0],
                    [0.0, 0.0, 0.48],
                    68.0,
                    false,
                )),
                Some(24_000.0),
                3,
            ),
            Self::mk_part(
                "windshield_front",
                Some("chassis_frame"),
                WindowGlass,
                [0.0, 1.12, 0.82],
                [1.46, 0.62, 0.01],
                14.0,
                MaterialKind::LaminatedGlass,
                0.005,
                Some(LayeredCompositeMaterial::laminated_windshield()),
                LocalizedDamageDetail,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "rear_window",
                Some("chassis_frame"),
                WindowGlass,
                [0.0, 1.14, -1.25],
                [1.38, 0.54, 0.008],
                11.0,
                MaterialKind::TemperedGlass,
                0.004,
                None,
                LocalizedDamageDetail,
                None,
                Some(2_200.0),
                3,
            ),
            Self::mk_part(
                "mirror_left",
                Some("door_front_left"),
                Mirror,
                [-0.98, 0.98, 0.68],
                [0.18, 0.12, 0.14],
                1.4,
                MaterialKind::Polycarbonate,
                0.003,
                None,
                LocalizedDamageDetail,
                Some(PartArticulation::hinged_at(
                    [0.0, 1.0, 0.0],
                    [-0.09, 0.0, 0.0],
                    85.0,
                    true,
                )),
                Some(1_800.0),
                3,
            ),
            Self::mk_part(
                "mirror_right",
                Some("door_front_right"),
                Mirror,
                [0.98, 0.98, 0.68],
                [0.18, 0.12, 0.14],
                1.4,
                MaterialKind::Polycarbonate,
                0.003,
                None,
                LocalizedDamageDetail,
                Some(PartArticulation::hinged_at(
                    [0.0, -1.0, 0.0],
                    [0.09, 0.0, 0.0],
                    85.0,
                    true,
                )),
                Some(1_800.0),
                3,
            ),
            Self::mk_part(
                "engine_i4_turbo",
                Some("chassis_frame"),
                EngineBlock,
                [0.0, 0.58, 1.48],
                [0.62, 0.56, 0.68],
                145.0,
                MaterialKind::Aluminum,
                0.012,
                None,
                LocalizedDamageDetail,
                None,
                None,
                1,
            ),
            Self::mk_part(
                "radiator_front",
                Some("chassis_frame"),
                Radiator,
                [0.0, 0.56, 2.02],
                [0.78, 0.44, 0.08],
                8.5,
                MaterialKind::Aluminum,
                0.002,
                None,
                LocalizedDamageDetail,
                None,
                None,
                1,
            ),
            Self::mk_part(
                "wheel_fl_tire",
                Some("chassis_frame"),
                WheelTire,
                [-0.82, 0.34, 1.35],
                [0.23, 0.68, 0.68],
                11.0,
                MaterialKind::TireRubber,
                0.014,
                Some(LayeredCompositeMaterial::radial_tire_assembly()),
                PhysicalSolver,
                None,
                Some(32_000.0),
                3,
            ),
            Self::mk_part(
                "wheel_fr_tire",
                Some("chassis_frame"),
                WheelTire,
                [0.82, 0.34, 1.35],
                [0.23, 0.68, 0.68],
                11.0,
                MaterialKind::TireRubber,
                0.014,
                Some(LayeredCompositeMaterial::radial_tire_assembly()),
                PhysicalSolver,
                None,
                Some(32_000.0),
                3,
            ),
            Self::mk_part(
                "wheel_rl_tire",
                Some("chassis_frame"),
                WheelTire,
                [-0.82, 0.34, -1.32],
                [0.23, 0.68, 0.68],
                11.0,
                MaterialKind::TireRubber,
                0.014,
                Some(LayeredCompositeMaterial::radial_tire_assembly()),
                PhysicalSolver,
                None,
                Some(32_000.0),
                3,
            ),
            Self::mk_part(
                "wheel_rr_tire",
                Some("chassis_frame"),
                WheelTire,
                [0.82, 0.34, -1.32],
                [0.23, 0.68, 0.68],
                11.0,
                MaterialKind::TireRubber,
                0.014,
                Some(LayeredCompositeMaterial::radial_tire_assembly()),
                PhysicalSolver,
                None,
                Some(32_000.0),
                3,
            ),
            Self::mk_part(
                "brake_disc_fl",
                Some("wheel_fl_tire"),
                BrakeDisc,
                [-0.76, 0.34, 1.35],
                [0.03, 0.33, 0.33],
                6.5,
                MaterialKind::Iron,
                0.024,
                None,
                LocalizedDamageDetail,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "brake_disc_fr",
                Some("wheel_fr_tire"),
                BrakeDisc,
                [0.76, 0.34, 1.35],
                [0.03, 0.33, 0.33],
                6.5,
                MaterialKind::Iron,
                0.024,
                None,
                LocalizedDamageDetail,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "headlight_left",
                Some("chassis_frame"),
                Headlight,
                [-0.66, 0.68, 2.15],
                [0.32, 0.16, 0.22],
                2.4,
                MaterialKind::Polycarbonate,
                0.004,
                None,
                LocalizedDamageDetail,
                None,
                Some(2_800.0),
                3,
            ),
            Self::mk_part(
                "headlight_right",
                Some("chassis_frame"),
                Headlight,
                [0.66, 0.68, 2.15],
                [0.32, 0.16, 0.22],
                2.4,
                MaterialKind::Polycarbonate,
                0.004,
                None,
                LocalizedDamageDetail,
                None,
                Some(2_800.0),
                3,
            ),
            // Open-Cabin Roof, Pillars & Interior Mirror (§13 — clear unobstructed 1st-person windshield!)
            Self::mk_part(
                "roof_panel",
                Some("chassis_frame"),
                BodyPanel,
                [0.0, 1.41, -0.24],
                [1.38, 0.05, 1.58],
                26.0,
                MaterialKind::HighStrengthSteel,
                0.0012,
                panel(),
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "pillar_a_left",
                Some("chassis_frame"),
                BodyPanel,
                [-0.70, 1.11, 0.66],
                [0.07, 0.54, 0.10],
                4.5,
                MaterialKind::HighStrengthSteel,
                0.002,
                panel(),
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "pillar_a_right",
                Some("chassis_frame"),
                BodyPanel,
                [0.70, 1.11, 0.66],
                [0.07, 0.54, 0.10],
                4.5,
                MaterialKind::HighStrengthSteel,
                0.002,
                panel(),
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "pillar_c_left",
                Some("chassis_frame"),
                BodyPanel,
                [-0.69, 1.12, -1.04],
                [0.09, 0.52, 0.18],
                5.2,
                MaterialKind::HighStrengthSteel,
                0.002,
                panel(),
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "pillar_c_right",
                Some("chassis_frame"),
                BodyPanel,
                [0.69, 1.12, -1.04],
                [0.09, 0.52, 0.18],
                5.2,
                MaterialKind::HighStrengthSteel,
                0.002,
                panel(),
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "rearview_mirror_interior",
                Some("windshield_front"),
                Mirror,
                [0.0, 1.30, 0.52],
                [0.22, 0.06, 0.03],
                0.45,
                MaterialKind::Polycarbonate,
                0.003,
                None,
                InteractionRaycast,
                None,
                None,
                1,
            ),
            // Complete Cockpit Interior (§13)
            Self::mk_part(
                "dashboard_main",
                Some("chassis_frame"),
                Dashboard,
                [0.0, 0.80, 0.66],
                [1.46, 0.34, 0.42],
                24.0,
                MaterialKind::Leather,
                0.005,
                None,
                InteriorWalkable,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "steering_wheel",
                Some("dashboard_main"),
                SteeringWheel,
                [-0.36, 0.90, 0.40],
                [0.35, 0.35, 0.05],
                2.8,
                MaterialKind::Leather,
                0.008,
                None,
                InteractionRaycast,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "instrument_cluster",
                Some("dashboard_main"),
                InstrumentCluster,
                [-0.36, 0.92, 0.58],
                [0.36, 0.16, 0.04],
                1.6,
                MaterialKind::Polycarbonate,
                0.003,
                None,
                InteractionRaycast,
                None,
                None,
                1,
            ),
            Self::mk_part(
                "infotainment_screen",
                Some("dashboard_main"),
                InfotainmentDisplay,
                [0.10, 0.96, 0.57],
                [0.30, 0.17, 0.03],
                1.2,
                MaterialKind::Glass,
                0.003,
                None,
                InteractionRaycast,
                None,
                None,
                0,
            ),
            Self::mk_part(
                "pedal_throttle",
                Some("chassis_frame"),
                Pedal,
                [-0.26, 0.40, 0.66],
                [0.05, 0.12, 0.04],
                0.6,
                MaterialKind::Aluminum,
                0.005,
                None,
                InteractionRaycast,
                None,
                None,
                0,
            ),
            Self::mk_part(
                "pedal_brake",
                Some("chassis_frame"),
                Pedal,
                [-0.36, 0.40, 0.66],
                [0.08, 0.12, 0.04],
                0.8,
                MaterialKind::Aluminum,
                0.006,
                None,
                InteractionRaycast,
                None,
                None,
                0,
            ),
            Self::mk_part(
                "gear_shifter",
                Some("chassis_frame"),
                GearShifter,
                [0.0, 0.66, 0.24],
                [0.08, 0.20, 0.08],
                1.1,
                MaterialKind::Leather,
                0.006,
                None,
                InteractionRaycast,
                None,
                None,
                0,
            ),
            Self::mk_part(
                "seat_driver",
                Some("chassis_frame"),
                Seat,
                [-0.36, 0.56, -0.14],
                [0.50, 0.84, 0.54],
                21.0,
                MaterialKind::Leather,
                0.02,
                Some(LayeredCompositeMaterial::upholstered_seat()),
                InteriorWalkable,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "seat_passenger",
                Some("chassis_frame"),
                Seat,
                [0.36, 0.56, -0.14],
                [0.50, 0.84, 0.54],
                21.0,
                MaterialKind::Leather,
                0.02,
                Some(LayeredCompositeMaterial::upholstered_seat()),
                InteriorWalkable,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "seat_rear_bench",
                Some("chassis_frame"),
                Seat,
                [0.0, 0.58, -0.86],
                [1.32, 0.82, 0.56],
                32.0,
                MaterialKind::Leather,
                0.02,
                Some(LayeredCompositeMaterial::upholstered_seat()),
                InteriorWalkable,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "wipers_front",
                Some("windshield_front"),
                Wiper,
                [0.0, 0.86, 0.92],
                [1.18, 0.03, 0.05],
                1.3,
                MaterialKind::Rubber,
                0.005,
                None,
                LocalizedDamageDetail,
                None,
                None,
                1,
            ),
        ];

        // Beltline-level coachwork hull across the cabin (`z = -0.95..+0.85`, top `Y <= 0.80m`) so the
        // windshield and side windows remain genuinely open in 1st-person cockpit and exterior views!
        let coachwork_profile = vec![
            CoachworkStationSpec {
                z: -2.25,
                center_y: 0.60,
                half_width: 0.82,
                half_height: 0.25,
                roundness_power: 3.6,
            },
            CoachworkStationSpec {
                z: -1.65,
                center_y: 0.68,
                half_width: 0.88,
                half_height: 0.30,
                roundness_power: 3.8,
            },
            CoachworkStationSpec {
                z: -0.95,
                center_y: 0.56,
                half_width: 0.88,
                half_height: 0.24,
                roundness_power: 3.6,
            },
            CoachworkStationSpec {
                z: 0.05,
                center_y: 0.55,
                half_width: 0.89,
                half_height: 0.23,
                roundness_power: 3.6,
            },
            CoachworkStationSpec {
                z: 0.85,
                center_y: 0.60,
                half_width: 0.88,
                half_height: 0.25,
                roundness_power: 3.8,
            },
            CoachworkStationSpec {
                z: 1.75,
                center_y: 0.63,
                half_width: 0.86,
                half_height: 0.25,
                roundness_power: 3.6,
            },
            CoachworkStationSpec {
                z: 2.26,
                center_y: 0.52,
                half_width: 0.80,
                half_height: 0.21,
                roundness_power: 3.2,
            },
        ];

        Self {
            schema_version: 1,
            base,
            paint: AutomotivePaintProfile::preset(
                AutomotiveFinishKind::MetallicFlake,
                [0.76, 0.11, 0.14],
            ),
            glass: GlassOpticalProfile::automotive_windshield(),
            coachwork_profile,
            parts,
            gauges: vec![
                InstrumentGaugeSpec {
                    id: "speedo".into(),
                    kind: InstrumentKind::SpeedometerKmh,
                    digital: false,
                    min_value: 0.0,
                    max_value: 260.0,
                    current_value: 0.0,
                    unit: "km/h".into(),
                },
                InstrumentGaugeSpec {
                    id: "tacho".into(),
                    kind: InstrumentKind::TachometerRpm,
                    digital: false,
                    min_value: 0.0,
                    max_value: 8000.0,
                    current_value: 850.0,
                    unit: "RPM".into(),
                },
                InstrumentGaugeSpec {
                    id: "fuel".into(),
                    kind: InstrumentKind::FuelOrBatteryPct,
                    digital: true,
                    min_value: 0.0,
                    max_value: 100.0,
                    current_value: 85.0,
                    unit: "%".into(),
                },
                InstrumentGaugeSpec {
                    id: "temp".into(),
                    kind: InstrumentKind::CoolantTempC,
                    digital: true,
                    min_value: 40.0,
                    max_value: 130.0,
                    current_value: 88.0,
                    unit: "C".into(),
                },
                InstrumentGaugeSpec {
                    id: "gear".into(),
                    kind: InstrumentKind::GearIndicator,
                    digital: true,
                    min_value: -1.0,
                    max_value: 6.0,
                    current_value: 1.0,
                    unit: "G".into(),
                },
            ],
            indicators: BTreeMap::new(),
            infotainment: InfotainmentUnit::default(),
            controls: InteriorControlState::default(),
            cameras: vec![
                VehicleCameraSocket {
                    id: "CloseChase".into(),
                    local_pos: [0.0, 1.92, -5.1],
                    look_dir: [0.0, -0.15, 1.0],
                    fov_deg: 68.0,
                    interior_view: false,
                },
                VehicleCameraSocket {
                    id: "TopDownChase".into(),
                    local_pos: [0.0, 6.8, -6.4],
                    look_dir: [0.0, -0.66, 0.75],
                    fov_deg: 64.0,
                    interior_view: false,
                },
                VehicleCameraSocket {
                    id: "DriverFirstPerson".into(),
                    local_pos: [-0.36, 1.07, -0.02],
                    look_dir: [0.07, -0.13, 1.0],
                    fov_deg: 78.0,
                    interior_view: true,
                },
                VehicleCameraSocket {
                    id: "HoodCam".into(),
                    local_pos: [0.0, 1.06, 0.92],
                    look_dir: [0.0, -0.04, 1.0],
                    fov_deg: 74.0,
                    interior_view: false,
                },
                VehicleCameraSocket {
                    id: "PassengerFirstPerson".into(),
                    local_pos: [0.36, 1.07, -0.02],
                    look_dir: [-0.07, -0.13, 1.0],
                    fov_deg: 78.0,
                    interior_view: true,
                },
                VehicleCameraSocket {
                    id: "ReverseCam".into(),
                    local_pos: [0.0, 1.28, -2.26],
                    look_dir: [0.0, -0.18, -1.0],
                    fov_deg: 92.0,
                    interior_view: false,
                },
            ],
            mirrors: MirrorRenderConfig::default(),
            damage_lod: VehicleDamageLod::DynamicDeform0,
            interior_lod: InteriorStreamingLod::FullCabin0,
        }
    }

    /// Vehicle Asset 002 — High-Fidelity 12m Urban Transit Bus (§14, §49).
    pub fn build_reference_urban_bus() -> Self {
        use VehicleColliderRole::*;
        use VehiclePartCategory::*;
        let base = VehicleAsset::from_preset("vehicle_002_urban_bus", VehicleKind::UrbanBus);
        let mut parts = vec![
            Self::mk_part(
                "bus_chassis",
                None,
                Chassis,
                [0.0, 0.36, 0.0],
                [2.52, 0.32, 11.8],
                3800.0,
                MaterialKind::StructuralSteel,
                0.008,
                None,
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "bus_floor_walkable",
                Some("bus_chassis"),
                BodyPanel,
                [0.0, 0.42, 0.2],
                [2.42, 0.08, 10.8],
                480.0,
                MaterialKind::Aluminum,
                0.006,
                None,
                InteriorWalkable,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "door_front_double",
                Some("bus_chassis"),
                Door,
                [1.26, 1.35, 4.15],
                [0.10, 2.15, 1.22],
                65.0,
                MaterialKind::LaminatedGlass,
                0.006,
                None,
                InteractionRaycast,
                Some(PartArticulation::hinged([0.0, 1.0, 0.0], 88.0, true)),
                None,
                3,
            ),
            Self::mk_part(
                "door_middle_double",
                Some("bus_chassis"),
                Door,
                [1.26, 1.35, 0.15],
                [0.10, 2.15, 1.25],
                65.0,
                MaterialKind::LaminatedGlass,
                0.006,
                None,
                InteractionRaycast,
                Some(PartArticulation::hinged([0.0, 1.0, 0.0], 88.0, true)),
                None,
                3,
            ),
            Self::mk_part(
                "door_rear_double",
                Some("bus_chassis"),
                Door,
                [1.26, 1.35, -4.05],
                [0.10, 2.15, 1.22],
                65.0,
                MaterialKind::LaminatedGlass,
                0.006,
                None,
                InteractionRaycast,
                Some(PartArticulation::hinged([0.0, 1.0, 0.0], 88.0, true)),
                None,
                3,
            ),
            Self::mk_part(
                "wheelchair_ramp",
                Some("bus_chassis"),
                WheelchairRamp,
                [1.24, 0.38, 0.15],
                [0.95, 0.04, 1.10],
                24.0,
                MaterialKind::Aluminum,
                0.005,
                None,
                InteriorWalkable,
                Some(PartArticulation::hinged([0.0, 0.0, -1.0], 168.0, true)),
                None,
                1,
            ),
            Self::mk_part(
                "windshield_panoramic",
                Some("bus_chassis"),
                WindowGlass,
                [0.0, 1.85, 5.86],
                [2.38, 1.55, 0.012],
                58.0,
                MaterialKind::LaminatedGlass,
                0.008,
                Some(LayeredCompositeMaterial::laminated_windshield()),
                LocalizedDamageDetail,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "led_destination_front",
                Some("bus_chassis"),
                DestinationDisplay,
                [0.0, 2.74, 5.84],
                [1.65, 0.24, 0.08],
                8.0,
                MaterialKind::Polycarbonate,
                0.004,
                None,
                LocalizedDamageDetail,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "driver_cockpit_dash",
                Some("bus_chassis"),
                Dashboard,
                [-0.72, 1.12, 5.15],
                [1.05, 0.55, 0.62],
                42.0,
                MaterialKind::Polycarbonate,
                0.006,
                None,
                InteriorWalkable,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "driver_steering_wheel",
                Some("driver_cockpit_dash"),
                SteeringWheel,
                [-0.82, 1.28, 4.88],
                [0.46, 0.46, 0.08],
                4.2,
                MaterialKind::Rubber,
                0.01,
                None,
                InteractionRaycast,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "handrails_stanchions",
                Some("bus_floor_walkable"),
                Handrail,
                [0.0, 1.65, 0.0],
                [1.65, 2.10, 9.2],
                85.0,
                MaterialKind::StructuralSteel,
                0.004,
                None,
                InteriorWalkable,
                None,
                None,
                1,
            ),
            Self::mk_part(
                "stop_request_buttons",
                Some("handrails_stanchions"),
                StopRequestButton,
                [0.55, 1.45, 0.5],
                [0.06, 0.10, 0.04],
                0.4,
                MaterialKind::Polycarbonate,
                0.003,
                None,
                InteractionRaycast,
                None,
                None,
                0,
            ),
            Self::mk_part(
                "engine_rear_diesel",
                Some("bus_chassis"),
                EngineBlock,
                [0.0, 0.85, -5.15],
                [1.10, 0.92, 1.25],
                640.0,
                MaterialKind::Iron,
                0.016,
                None,
                LocalizedDamageDetail,
                None,
                None,
                1,
            ),
            Self::mk_part(
                "headlight_left",
                Some("bus_chassis"),
                Headlight,
                [-0.98, 0.82, 5.88],
                [0.34, 0.18, 0.16],
                3.2,
                MaterialKind::Polycarbonate,
                0.004,
                None,
                LocalizedDamageDetail,
                None,
                Some(4_000.0),
                3,
            ),
            Self::mk_part(
                "headlight_right",
                Some("bus_chassis"),
                Headlight,
                [0.98, 0.82, 5.88],
                [0.34, 0.18, 0.16],
                3.2,
                MaterialKind::Polycarbonate,
                0.004,
                None,
                LocalizedDamageDetail,
                None,
                Some(4_000.0),
                3,
            ),
        ];
        for (wi, w) in base.wheels.iter().enumerate() {
            parts.push(Self::mk_part(
                &format!("bus_wheel_{wi}"),
                Some("bus_chassis"),
                WheelTire,
                w.local_pos,
                [w.width, w.radius * 2.0, w.radius * 2.0],
                58.0,
                MaterialKind::TireRubber,
                0.022,
                Some(LayeredCompositeMaterial::radial_tire_assembly()),
                PhysicalSolver,
                None,
                None,
                3,
            ));
        }

        let coachwork_profile = vec![
            CoachworkStationSpec {
                z: -5.90,
                center_y: 1.65,
                half_width: 1.24,
                half_height: 1.32,
                roundness_power: 5.5,
            },
            CoachworkStationSpec {
                z: -3.00,
                center_y: 1.65,
                half_width: 1.26,
                half_height: 1.34,
                roundness_power: 5.8,
            },
            CoachworkStationSpec {
                z: 3.00,
                center_y: 1.65,
                half_width: 1.26,
                half_height: 1.34,
                roundness_power: 5.8,
            },
            CoachworkStationSpec {
                z: 5.90,
                center_y: 1.62,
                half_width: 1.23,
                half_height: 1.30,
                roundness_power: 5.2,
            },
        ];

        Self {
            schema_version: 1,
            base,
            paint: AutomotivePaintProfile::preset(
                AutomotiveFinishKind::GlossClearCoat,
                [0.92, 0.56, 0.10],
            ),
            glass: GlassOpticalProfile::automotive_windshield(),
            coachwork_profile,
            parts,
            gauges: vec![
                InstrumentGaugeSpec {
                    id: "speedo".into(),
                    kind: InstrumentKind::SpeedometerKmh,
                    digital: false,
                    min_value: 0.0,
                    max_value: 120.0,
                    current_value: 0.0,
                    unit: "km/h".into(),
                },
                InstrumentGaugeSpec {
                    id: "tacho".into(),
                    kind: InstrumentKind::TachometerRpm,
                    digital: false,
                    min_value: 0.0,
                    max_value: 3000.0,
                    current_value: 700.0,
                    unit: "RPM".into(),
                },
                InstrumentGaugeSpec {
                    id: "fuel".into(),
                    kind: InstrumentKind::FuelOrBatteryPct,
                    digital: true,
                    min_value: 0.0,
                    max_value: 100.0,
                    current_value: 90.0,
                    unit: "%".into(),
                },
            ],
            indicators: BTreeMap::new(),
            infotainment: InfotainmentUnit {
                powered_on: true,
                source: "TransitPA".into(),
                active_station_or_track: "Line 101 Central Loop".into(),
                volume: 0.75,
                gps_route_active: true,
            },
            controls: InteriorControlState::default(),
            cameras: vec![
                VehicleCameraSocket {
                    id: "DriverCockpit".into(),
                    local_pos: [-0.82, 1.88, 4.45],
                    look_dir: [0.0, -0.05, 1.0],
                    fov_deg: 80.0,
                    interior_view: true,
                },
                VehicleCameraSocket {
                    id: "PassengerCabinCenter".into(),
                    local_pos: [0.0, 2.05, 0.5],
                    look_dir: [0.0, -0.08, 1.0],
                    fov_deg: 82.0,
                    interior_view: true,
                },
                VehicleCameraSocket {
                    id: "DoorBoardingCam".into(),
                    local_pos: [1.10, 2.35, 0.15],
                    look_dir: [0.35, -0.75, 0.0],
                    fov_deg: 95.0,
                    interior_view: true,
                },
                VehicleCameraSocket {
                    id: "FarChase".into(),
                    local_pos: [0.0, 3.6, -11.5],
                    look_dir: [0.0, -0.15, 1.0],
                    fov_deg: 68.0,
                    interior_view: false,
                },
            ],
            mirrors: MirrorRenderConfig::default(),
            damage_lod: VehicleDamageLod::ParametricMorph1,
            interior_lod: InteriorStreamingLod::FullCabin0,
        }
    }

    /// Vehicle Asset 003 — High-Fidelity Sport-Naked Motorcycle (§15, §49).
    pub fn build_reference_motorcycle() -> Self {
        use VehicleColliderRole::*;
        use VehiclePartCategory::*;
        let base = VehicleAsset::from_preset("vehicle_003_motorcycle", VehicleKind::Motorcycle);
        let parts = vec![
            Self::mk_part(
                "trellis_frame",
                None,
                Chassis,
                [0.0, 0.58, 0.05],
                [0.38, 0.46, 1.25],
                24.0,
                MaterialKind::HighStrengthSteel,
                0.003,
                None,
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "fuel_tank_sculpted",
                Some("trellis_frame"),
                BodyPanel,
                [0.0, 0.86, 0.18],
                [0.42, 0.28, 0.58],
                8.5,
                MaterialKind::Steel,
                0.0012,
                Some(LayeredCompositeMaterial::car_body_panel()),
                LocalizedDamageDetail,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "twin_engine_block",
                Some("trellis_frame"),
                EngineBlock,
                [0.0, 0.44, 0.10],
                [0.40, 0.42, 0.44],
                58.0,
                MaterialKind::Aluminum,
                0.010,
                None,
                LocalizedDamageDetail,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "radiator_curved",
                Some("trellis_frame"),
                Radiator,
                [0.0, 0.58, 0.44],
                [0.38, 0.26, 0.06],
                3.2,
                MaterialKind::Aluminum,
                0.002,
                None,
                LocalizedDamageDetail,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "exhaust_titanium",
                Some("twin_engine_block"),
                Exhaust,
                [0.22, 0.34, -0.35],
                [0.12, 0.16, 0.92],
                5.4,
                MaterialKind::StructuralSteel,
                0.002,
                None,
                LocalizedDamageDetail,
                None,
                Some(12_000.0),
                3,
            ),
            Self::mk_part(
                "front_fork_usd",
                Some("trellis_frame"),
                FrontFork,
                [0.0, 0.58, 0.62],
                [0.24, 0.72, 0.12],
                11.0,
                MaterialKind::Aluminum,
                0.005,
                None,
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "rear_swingarm",
                Some("trellis_frame"),
                Swingarm,
                [0.0, 0.34, -0.46],
                [0.26, 0.14, 0.58],
                7.5,
                MaterialKind::Aluminum,
                0.006,
                None,
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "chain_and_sprocket",
                Some("rear_swingarm"),
                ChainDrive,
                [-0.12, 0.34, -0.44],
                [0.03, 0.22, 0.62],
                2.8,
                MaterialKind::HighStrengthSteel,
                0.005,
                None,
                LocalizedDamageDetail,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "handlebar_assembly",
                Some("front_fork_usd"),
                Handlebar,
                [0.0, 0.98, 0.48],
                [0.76, 0.12, 0.16],
                3.4,
                MaterialKind::Aluminum,
                0.004,
                None,
                InteractionRaycast,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "tft_dash_cluster",
                Some("handlebar_assembly"),
                InstrumentCluster,
                [0.0, 1.04, 0.56],
                [0.16, 0.10, 0.03],
                0.6,
                MaterialKind::Polycarbonate,
                0.003,
                None,
                InteractionRaycast,
                None,
                None,
                1,
            ),
            Self::mk_part(
                "rider_saddle",
                Some("trellis_frame"),
                Seat,
                [0.0, 0.78, -0.24],
                [0.32, 0.12, 0.68],
                3.8,
                MaterialKind::Leather,
                0.015,
                Some(LayeredCompositeMaterial::upholstered_seat()),
                InteractionRaycast,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "kickstand_side",
                Some("trellis_frame"),
                Kickstand,
                [-0.18, 0.22, -0.05],
                [0.04, 0.28, 0.06],
                1.1,
                MaterialKind::StructuralSteel,
                0.006,
                None,
                InteractionRaycast,
                Some(PartArticulation::hinged([1.0, 0.0, 0.0], 82.0, false)),
                None,
                2,
            ),
            Self::mk_part(
                "wheel_front_tire",
                Some("front_fork_usd"),
                WheelTire,
                [0.0, 0.31, 0.72],
                [0.13, 0.62, 0.62],
                8.5,
                MaterialKind::TireRubber,
                0.012,
                Some(LayeredCompositeMaterial::radial_tire_assembly()),
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "wheel_rear_tire",
                Some("rear_swingarm"),
                WheelTire,
                [0.0, 0.31, -0.72],
                [0.18, 0.62, 0.62],
                10.2,
                MaterialKind::TireRubber,
                0.014,
                Some(LayeredCompositeMaterial::radial_tire_assembly()),
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "headlight_led",
                Some("front_fork_usd"),
                Headlight,
                [0.0, 0.84, 0.68],
                [0.22, 0.18, 0.14],
                1.5,
                MaterialKind::Polycarbonate,
                0.004,
                None,
                LocalizedDamageDetail,
                None,
                Some(2_000.0),
                3,
            ),
        ];

        let coachwork_profile = vec![
            CoachworkStationSpec {
                z: -0.75,
                center_y: 0.82,
                half_width: 0.12,
                half_height: 0.10,
                roundness_power: 2.6,
            },
            CoachworkStationSpec {
                z: -0.25,
                center_y: 0.76,
                half_width: 0.16,
                half_height: 0.14,
                roundness_power: 2.8,
            },
            CoachworkStationSpec {
                z: 0.18,
                center_y: 0.84,
                half_width: 0.22,
                half_height: 0.22,
                roundness_power: 2.4,
            },
            CoachworkStationSpec {
                z: 0.58,
                center_y: 0.78,
                half_width: 0.17,
                half_height: 0.18,
                roundness_power: 2.6,
            },
        ];

        Self {
            schema_version: 1,
            base,
            paint: AutomotivePaintProfile::preset(
                AutomotiveFinishKind::Pearlescent,
                [0.10, 0.36, 0.86],
            ),
            glass: GlassOpticalProfile::automotive_windshield(),
            coachwork_profile,
            parts,
            gauges: vec![
                InstrumentGaugeSpec {
                    id: "speedo".into(),
                    kind: InstrumentKind::SpeedometerKmh,
                    digital: true,
                    min_value: 0.0,
                    max_value: 299.0,
                    current_value: 0.0,
                    unit: "km/h".into(),
                },
                InstrumentGaugeSpec {
                    id: "tacho".into(),
                    kind: InstrumentKind::TachometerRpm,
                    digital: true,
                    min_value: 0.0,
                    max_value: 13000.0,
                    current_value: 1100.0,
                    unit: "RPM".into(),
                },
                InstrumentGaugeSpec {
                    id: "gear".into(),
                    kind: InstrumentKind::GearIndicator,
                    digital: true,
                    min_value: 0.0,
                    max_value: 6.0,
                    current_value: 1.0,
                    unit: "G".into(),
                },
            ],
            indicators: BTreeMap::new(),
            infotainment: InfotainmentUnit::default(),
            controls: InteriorControlState::default(),
            cameras: vec![
                VehicleCameraSocket {
                    id: "HelmetFirstPerson".into(),
                    local_pos: [0.0, 1.36, -0.08],
                    look_dir: [0.0, -0.08, 1.0],
                    fov_deg: 86.0,
                    interior_view: true,
                },
                VehicleCameraSocket {
                    id: "HandlebarCam".into(),
                    local_pos: [0.0, 1.12, 0.35],
                    look_dir: [0.0, -0.06, 1.0],
                    fov_deg: 82.0,
                    interior_view: true,
                },
                VehicleCameraSocket {
                    id: "DynamicChase".into(),
                    local_pos: [0.0, 1.48, -2.9],
                    look_dir: [0.0, -0.14, 1.0],
                    fov_deg: 72.0,
                    interior_view: false,
                },
            ],
            mirrors: MirrorRenderConfig::default(),
            damage_lod: VehicleDamageLod::DynamicDeform0,
            interior_lod: InteriorStreamingLod::FullCabin0,
        }
    }

    /// Vehicle Asset 004 — High-Fidelity Electric Kick-Scooter (§16, §49).
    pub fn build_reference_electric_scooter() -> Self {
        use VehicleColliderRole::*;
        use VehiclePartCategory::*;
        let base =
            VehicleAsset::from_preset("vehicle_004_electric_scooter", VehicleKind::ElectricScooter);
        let parts = vec![
            Self::mk_part(
                "alloy_deck_frame",
                None,
                DeckPlatform,
                [0.0, 0.14, 0.0],
                [0.19, 0.055, 0.72],
                5.8,
                MaterialKind::Aluminum,
                0.004,
                None,
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "battery_pack_lithium",
                Some("alloy_deck_frame"),
                BatteryPack,
                [0.0, 0.125, 0.0],
                [0.14, 0.04, 0.48],
                4.2,
                MaterialKind::Aluminum,
                0.003,
                None,
                LocalizedDamageDetail,
                None,
                None,
                2,
            ),
            Self::mk_part(
                "folding_stem_hinge",
                Some("alloy_deck_frame"),
                FoldingStem,
                [0.0, 0.62, 0.38],
                [0.05, 0.96, 0.05],
                2.6,
                MaterialKind::Aluminum,
                0.0035,
                None,
                InteractionRaycast,
                Some(PartArticulation::hinged([-1.0, 0.0, 0.0], 78.0, false)),
                None,
                3,
            ),
            Self::mk_part(
                "scooter_handlebar",
                Some("folding_stem_hinge"),
                Handlebar,
                [0.0, 1.12, 0.36],
                [0.48, 0.05, 0.08],
                1.1,
                MaterialKind::Aluminum,
                0.003,
                None,
                InteractionRaycast,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "oled_stem_display",
                Some("scooter_handlebar"),
                InstrumentCluster,
                [0.0, 1.14, 0.37],
                [0.05, 0.09, 0.02],
                0.2,
                MaterialKind::Polycarbonate,
                0.002,
                None,
                InteractionRaycast,
                None,
                None,
                1,
            ),
            Self::mk_part(
                "kickstand_compact",
                Some("alloy_deck_frame"),
                Kickstand,
                [-0.09, 0.09, -0.18],
                [0.02, 0.13, 0.03],
                0.25,
                MaterialKind::Aluminum,
                0.004,
                None,
                InteractionRaycast,
                Some(PartArticulation::hinged([1.0, 0.0, 0.0], 75.0, false)),
                None,
                2,
            ),
            Self::mk_part(
                "wheel_front_hub",
                Some("folding_stem_hinge"),
                WheelTire,
                [0.0, 0.125, 0.43],
                [0.065, 0.25, 0.25],
                2.1,
                MaterialKind::TireRubber,
                0.008,
                None,
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "wheel_rear_motor_hub",
                Some("alloy_deck_frame"),
                WheelTire,
                [0.0, 0.125, -0.43],
                [0.065, 0.25, 0.25],
                3.4,
                MaterialKind::TireRubber,
                0.008,
                None,
                PhysicalSolver,
                None,
                None,
                3,
            ),
            Self::mk_part(
                "headlight_stem_led",
                Some("folding_stem_hinge"),
                Headlight,
                [0.0, 1.04, 0.40],
                [0.05, 0.05, 0.05],
                0.15,
                MaterialKind::Polycarbonate,
                0.002,
                None,
                LocalizedDamageDetail,
                None,
                Some(600.0),
                3,
            ),
        ];

        let coachwork_profile = vec![
            CoachworkStationSpec {
                z: -0.36,
                center_y: 0.14,
                half_width: 0.09,
                half_height: 0.03,
                roundness_power: 4.5,
            },
            CoachworkStationSpec {
                z: 0.00,
                center_y: 0.14,
                half_width: 0.095,
                half_height: 0.03,
                roundness_power: 4.5,
            },
            CoachworkStationSpec {
                z: 0.36,
                center_y: 0.16,
                half_width: 0.085,
                half_height: 0.03,
                roundness_power: 4.0,
            },
        ];

        Self {
            schema_version: 1,
            base,
            paint: AutomotivePaintProfile::preset(AutomotiveFinishKind::Matte, [0.16, 0.18, 0.20]),
            glass: GlassOpticalProfile::automotive_windshield(),
            coachwork_profile,
            parts,
            gauges: vec![
                InstrumentGaugeSpec {
                    id: "speedo".into(),
                    kind: InstrumentKind::SpeedometerKmh,
                    digital: true,
                    min_value: 0.0,
                    max_value: 35.0,
                    current_value: 0.0,
                    unit: "km/h".into(),
                },
                InstrumentGaugeSpec {
                    id: "battery".into(),
                    kind: InstrumentKind::FuelOrBatteryPct,
                    digital: true,
                    min_value: 0.0,
                    max_value: 100.0,
                    current_value: 96.0,
                    unit: "%".into(),
                },
                InstrumentGaugeSpec {
                    id: "range".into(),
                    kind: InstrumentKind::RangeKm,
                    digital: true,
                    min_value: 0.0,
                    max_value: 45.0,
                    current_value: 38.0,
                    unit: "km".into(),
                },
            ],
            indicators: BTreeMap::new(),
            infotainment: InfotainmentUnit {
                powered_on: false,
                source: "BLEApp".into(),
                active_station_or_track: "Eco / Drive / Sport".into(),
                volume: 0.0,
                gps_route_active: false,
            },
            controls: InteriorControlState::default(),
            cameras: vec![
                VehicleCameraSocket {
                    id: "RiderFirstPerson".into(),
                    local_pos: [0.0, 1.68, -0.08],
                    look_dir: [0.0, -0.14, 1.0],
                    fov_deg: 84.0,
                    interior_view: true,
                },
                VehicleCameraSocket {
                    id: "StemDisplayCam".into(),
                    local_pos: [0.0, 1.32, 0.15],
                    look_dir: [0.0, -0.55, 0.85],
                    fov_deg: 65.0,
                    interior_view: true,
                },
                VehicleCameraSocket {
                    id: "CloseChase".into(),
                    local_pos: [0.0, 1.35, -2.1],
                    look_dir: [0.0, -0.12, 1.0],
                    fov_deg: 72.0,
                    interior_view: false,
                },
            ],
            mirrors: MirrorRenderConfig {
                enabled: false,
                ..Default::default()
            },
            damage_lod: VehicleDamageLod::ParametricMorph1,
            interior_lod: InteriorStreamingLod::FullCabin0,
        }
    }

    pub fn write_reference_asset_library(dir: &Path) -> Result<Vec<std::path::PathBuf>, String> {
        let items = [
            (
                "vehicle_001_automobile.json",
                Self::build_reference_automobile(),
            ),
            (
                "vehicle_002_urban_bus.json",
                Self::build_reference_urban_bus(),
            ),
            (
                "vehicle_003_motorcycle.json",
                Self::build_reference_motorcycle(),
            ),
            (
                "vehicle_004_electric_scooter.json",
                Self::build_reference_electric_scooter(),
            ),
        ];
        let mut paths = Vec::with_capacity(items.len());
        for (filename, asset) in items {
            let p = dir.join(filename);
            asset.save_to_json(&p)?;
            paths.push(p);
        }
        Ok(paths)
    }
}

/// Resolves the local-space hinge pivot of an articulated vehicle part.
pub fn articulation_pivot(part: &VehiclePartNode) -> [f32; 3] {
    if let Some(pivot) = part.articulation.as_ref().and_then(|art| art.pivot_local) {
        if pivot.iter().all(|coordinate| coordinate.is_finite()) {
            return pivot;
        }
    }
    let axis = part
        .articulation
        .as_ref()
        .map(|art| art.axis)
        .unwrap_or([0.0; 3]);
    infer_vehicle_part_pivot(part.category, part.local_offset, part.dimensions, axis)
}

/// Selects the primary user-interactable articulated part (preferring attached doors, then first movable part).
pub fn preferred_articulated_vehicle_part(prefab: &HighFidelityVehiclePrefab) -> Option<&str> {
    prefab
        .parts
        .iter()
        .find(|part| {
            part.attached
                && part.category == VehiclePartCategory::Door
                && part.articulation.is_some()
        })
        .or_else(|| {
            prefab
                .parts
                .iter()
                .find(|part| part.attached && part.articulation.is_some())
        })
        .map(|part| part.id.as_str())
}

/// Steps all `HighFidelityVehiclePrefab` entities in `world` using native dense `TypedComponentRegistry`
/// storage instead of per-frame `serde_json` round-tripping (~6,500x faster when articulations are at rest!).
pub fn step_world_vehicle_prefabs(world: &mut engine_core::world::World, dt: f32) {
    #[derive(Default)]
    struct VehicleHydrationWatch {
        last_world_entity_count: usize,
    }
    let cur_world_len = world.entities.len();
    let needs_hydration_scan = world
        .typed_components
        .column::<VehicleHydrationWatch>()
        .and_then(|c| c.as_slice().first())
        .map(|w| w.last_world_entity_count != cur_world_len)
        .unwrap_or(true);

    if needs_hydration_scan {
        let (entities, typed) = world.split_entities_and_typed();
        typed.register_serializable_column::<HighFidelityVehiclePrefab>("VehiclePrefabState");
        for (&id, ent) in entities.iter() {
            if typed.get::<HighFidelityVehiclePrefab>(id).is_none() {
                if let Some(val) = ent.components.get("VehiclePrefabState") {
                    if let Ok(prefab) =
                        serde_json::from_value::<HighFidelityVehiclePrefab>(val.clone())
                    {
                        typed.insert(id, prefab);
                    }
                }
            }
        }
        typed.insert(
            engine_core::world::EntityId::nil(),
            VehicleHydrationWatch {
                last_world_entity_count: cur_world_len,
            },
        );
    }

    // Collect only vehicles whose articulations actually moved this frame!
    let mut moved_vehicles: Vec<(
        engine_core::world::EntityId,
        Option<serde_json::Value>,
        std::collections::HashMap<String, (glam::Vec3, glam::Quat, bool)>,
    )> = Vec::new();

    {
        let tick = world.typed_components.advance_tick();
        if let Some(col) = world
            .typed_components
            .column_mut::<HighFidelityVehiclePrefab>()
        {
            for (vid, prefab) in col.iter_mut(tick) {
                let is_moving = prefab.parts.iter().any(|p| {
                    p.articulation
                        .as_ref()
                        .is_some_and(|a| !a.jammed && (a.current_deg - a.target_deg).abs() > 1e-4)
                });
                if !is_moving {
                    continue;
                }
                prefab.step_articulations(dt);
                let mut poses = std::collections::HashMap::new();
                for part in &prefab.parts {
                    let Some(articulation) = part.articulation.as_ref() else {
                        continue;
                    };
                    let axis = glam::Vec3::from_array(articulation.axis).normalize_or_zero();
                    if axis.length_squared() < 0.5 {
                        continue;
                    }
                    let rotation =
                        glam::Quat::from_axis_angle(axis, articulation.current_deg.to_radians());
                    let pivot = glam::Vec3::from_array(articulation_pivot(part));
                    let center = glam::Vec3::from_array(part.local_offset);
                    poses.insert(
                        part.id.clone(),
                        (center + pivot - rotation * pivot, rotation, part.attached),
                    );
                }
                let updated_json = serde_json::to_value(&*prefab).ok();
                moved_vehicles.push((vid, updated_json, poses));
            }
        }
    }

    if moved_vehicles.is_empty() {
        return;
    }

    for (vehicle_id, updated_json, poses) in moved_vehicles {
        if let (Some(vehicle), Some(val)) = (world.get_mut(vehicle_id), updated_json) {
            vehicle.components.insert("VehiclePrefabState".into(), val);
        }
        let children: Vec<(engine_core::world::EntityId, String)> = world
            .entities
            .values()
            .filter(|entity| entity.parent == Some(vehicle_id))
            .filter_map(|entity| {
                entity
                    .components
                    .get("VehiclePartId")
                    .and_then(serde_json::Value::as_str)
                    .map(|part_id| (entity.id, part_id.to_owned()))
            })
            .collect();
        for (child_id, part_id) in children {
            if let (Some(entity), Some(&(position, rotation, attached))) =
                (world.get_mut(child_id), poses.get(&part_id))
            {
                entity.transform.position = position;
                entity.transform.rotation = rotation;
                entity.active = attached;
            }
        }
    }
}

/// Toggles the preferred articulated vehicle part (e.g. driver door) in both dense typed storage and JSON bag.
pub fn toggle_world_vehicle_part(
    world: &mut engine_core::world::World,
    vehicle_id: engine_core::world::EntityId,
) -> Option<(String, bool)> {
    let (entities, typed) = world.split_entities_and_typed();
    let vehicle = entities.get_mut(&vehicle_id)?;
    let prefab = typed.get_or_hydrate_mut::<HighFidelityVehiclePrefab>(
        vehicle_id,
        &vehicle.components,
        "VehiclePrefabState",
    )?;
    let part_id = preferred_articulated_vehicle_part(prefab)?.to_owned();
    let open = prefab
        .parts
        .iter()
        .find(|part| part.id == part_id)
        .and_then(|part| part.articulation.as_ref())
        .is_some_and(|art| art.target_deg <= art.min_deg + 1.0);
    if prefab.set_part_open(&part_id, open) {
        if let Ok(value) = serde_json::to_value(&*prefab) {
            vehicle
                .components
                .insert("VehiclePrefabState".into(), value);
        }
        return Some((part_id, open));
    }
    None
}

/// Explicitly sets the preferred articulated driver door (`door_front_left` / `door_front_double`) open or closed (§8).
pub fn set_world_vehicle_driver_door_open(
    world: &mut engine_core::world::World,
    vehicle_id: engine_core::world::EntityId,
    open: bool,
) -> bool {
    let (entities, typed) = world.split_entities_and_typed();
    let Some(vehicle) = entities.get_mut(&vehicle_id) else {
        return false;
    };
    let Some(prefab) = typed.get_or_hydrate_mut::<HighFidelityVehiclePrefab>(
        vehicle_id,
        &vehicle.components,
        "VehiclePrefabState",
    ) else {
        return false;
    };
    let Some(part_id) = preferred_articulated_vehicle_part(prefab).map(str::to_owned) else {
        return false;
    };
    if prefab.set_part_open(&part_id, open) {
        if let Ok(value) = serde_json::to_value(&*prefab) {
            vehicle
                .components
                .insert("VehiclePrefabState".into(), value);
        }
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_articulation_data_loads_without_authored_pivot() {
        let legacy = serde_json::json!({
            "axis": [0.0, 1.0, 0.0], "min_deg": 0.0, "max_deg": 70.0,
            "current_deg": 0.0, "target_deg": 0.0, "speed_deg_per_sec": 110.0,
            "motorized": false, "jammed": false
        });
        let articulation: PartArticulation = serde_json::from_value(legacy).unwrap();
        assert_eq!(articulation.pivot_local, None);

        let car = HighFidelityVehiclePrefab::build_reference_automobile();
        assert_eq!(
            car.parts
                .iter()
                .find(|part| part.id == "door_front_left")
                .unwrap()
                .articulation
                .as_ref()
                .unwrap()
                .pivot_local,
            Some([0.0, 0.0, 0.53])
        );
    }

    #[test]
    fn checked_in_vehicle_assets_have_persisted_articulation_pivots() {
        let assets_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/vehicles");
        for file in [
            "vehicle_001_automobile.json",
            "vehicle_002_urban_bus.json",
            "vehicle_003_motorcycle.json",
            "vehicle_004_electric_scooter.json",
        ] {
            let prefab = HighFidelityVehiclePrefab::load_from_json(&assets_dir.join(file))
                .unwrap_or_else(|error| panic!("{file}: {error}"));
            for part in prefab
                .parts
                .iter()
                .filter(|part| part.articulation.is_some())
            {
                let pivot = part.articulation.as_ref().unwrap().pivot_local;
                assert!(
                    pivot
                        .is_some_and(|pivot| pivot.iter().all(|coordinate| coordinate.is_finite())),
                    "{file}: {} needs a finite, saved hinge pivot",
                    part.id
                );
            }
        }
    }

    #[test]
    fn test_four_reference_vehicles_hierarchy_destruction_and_streaming() {
        let mut car = HighFidelityVehiclePrefab::build_reference_automobile();
        let bus = HighFidelityVehiclePrefab::build_reference_urban_bus();
        let moto = HighFidelityVehiclePrefab::build_reference_motorcycle();
        let scooter = HighFidelityVehiclePrefab::build_reference_electric_scooter();

        assert!(car.parts.len() >= 30);
        assert!(bus.parts.len() >= 18);
        assert!(moto.parts.len() >= 14);
        assert!(scooter.parts.len() >= 9);

        // Interior streaming culling reduces resident interior parts at far distance
        car.interior_lod = InteriorStreamingLod::FullCabin0;
        let full_cnt = car.visible_parts_for_interior_lod().len();
        car.interior_lod = InteriorStreamingLod::Minimal3;
        let far_cnt = car.visible_parts_for_interior_lod().len();
        assert!(
            far_cnt < full_cnt,
            "Far InteriorLOD must cull detailed cockpit parts"
        );

        // Localized impact: dent & jam door, shatter headlight, puncture tire -> functional penalties
        let mut budget = DestructionBudgetManager::default();
        assert!(car.set_part_open("door_front_left", true));
        assert!(car.set_part_open("door_front_left", false));
        car.apply_localized_impact("door_front_left", 14_000.0, &mut budget);
        car.apply_localized_impact("engine_i4_turbo", 45_000.0, &mut budget);
        car.apply_localized_impact("bumper_front", 12_000.0, &mut budget);

        let pen = car.evaluate_functional_damage();
        assert!(pen.engine_torque_mult < 1.0);
        assert!(
            pen.detached_parts >= 1,
            "Front bumper must detach above threshold"
        );

        car.repair_all();
        let repaired = car.evaluate_functional_damage();
        assert_eq!(repaired.detached_parts, 0);
        assert!((repaired.engine_torque_mult - 1.0).abs() < 1e-4);
    }

    #[test]
    fn articulated_parts_open_and_close_over_time_and_stop_when_jammed() {
        let mut car = HighFidelityVehiclePrefab::build_reference_automobile();
        let art = car
            .parts
            .iter()
            .find(|p| p.id == "door_front_left")
            .unwrap()
            .articulation
            .as_ref()
            .unwrap();
        let closed = art.min_deg;
        let open = art.max_deg;
        let speed = art.speed_deg_per_sec;

        assert!(car.set_part_open("door_front_left", true));
        let art = car
            .parts
            .iter()
            .find(|p| p.id == "door_front_left")
            .unwrap()
            .articulation
            .as_ref()
            .unwrap();
        assert_eq!(
            art.current_deg, closed,
            "request must not teleport the door"
        );
        assert_eq!(art.target_deg, open);

        car.step_articulations(0.25);
        let art = car
            .parts
            .iter()
            .find(|p| p.id == "door_front_left")
            .unwrap()
            .articulation
            .as_ref()
            .unwrap();
        assert!((art.current_deg - (closed + speed * 0.25)).abs() < 1e-4);
        car.step_articulations(1.0);
        assert_eq!(
            car.parts
                .iter()
                .find(|p| p.id == "door_front_left")
                .unwrap()
                .articulation
                .as_ref()
                .unwrap()
                .current_deg,
            open
        );

        assert!(car.set_part_open("door_front_left", false));
        assert_eq!(
            car.parts
                .iter()
                .find(|p| p.id == "door_front_left")
                .unwrap()
                .articulation
                .as_ref()
                .unwrap()
                .current_deg,
            open
        );
        car.step_articulations(0.1);
        let art = car
            .parts
            .iter()
            .find(|p| p.id == "door_front_left")
            .unwrap()
            .articulation
            .as_ref()
            .unwrap();
        assert!((art.current_deg - (open - speed * 0.1)).abs() < 1e-4);

        let art = car
            .parts
            .iter_mut()
            .find(|p| p.id == "door_front_left")
            .unwrap()
            .articulation
            .as_mut()
            .unwrap();
        art.jammed = true;
        let jammed_angle = art.current_deg;
        assert!(!car.set_part_open("door_front_left", true));
        car.step_articulations(1.0);
        assert_eq!(
            car.parts
                .iter()
                .find(|p| p.id == "door_front_left")
                .unwrap()
                .articulation
                .as_ref()
                .unwrap()
                .current_deg,
            jammed_angle
        );
    }

    #[test]
    fn test_write_and_load_4_vehicle_assets_in_temporary_directory() {
        // Never overwrite the repository's (possibly user-edited) vehicle assets.
        let assets_dir =
            std::env::temp_dir().join(format!("red-dragon-vehicle-test-{}", uuid::Uuid::new_v4()));
        let written =
            HighFidelityVehiclePrefab::write_reference_asset_library(&assets_dir).unwrap();
        assert_eq!(written.len(), 4);
        for path in &written {
            assert!(
                path.exists(),
                "Deliverable vehicle asset missing: {}",
                path.display()
            );
            let loaded = HighFidelityVehiclePrefab::load_from_json(path).unwrap();
            assert!(!loaded.parts.is_empty());
            assert!(!loaded.cameras.is_empty());
            assert!(!loaded.gauges.is_empty());
        }
        std::fs::remove_dir_all(&assets_dir).unwrap();
    }
}
