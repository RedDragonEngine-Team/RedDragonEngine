//! Data-driven pedestrian/urban population simulation.
//!
//! This module deliberately owns route and routine data instead of depending on a
//! game project or a specific city importer. Importers can translate sidewalk,
//! crossing, road, stop, and destination features into this neutral graph.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

pub type RouteNodeId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RouteLinkKind {
    Sidewalk,
    Crossing,
    Stair,
    Elevator,
    Door,
    Transit,
    Water,
    Air,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteNode {
    pub id: RouteNodeId,
    pub position: Vec3,
    pub outgoing: Vec<RouteEdge>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadClass {
    Motorway,
    Primary,
    Secondary,
    Residential,
    Service,
    BusOnly,
    Pedestrian,
    Tram,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanRoadNode {
    pub id: u64,
    pub position: Vec3,
    pub junction_id: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanRoadSegment {
    pub id: u64,
    pub from: u64,
    pub to: u64,
    pub class: RoadClass,
    pub length_m: f32,
    pub speed_limit_mps: f32,
    pub lane_count: u8,
    pub capacity_vehicles_per_minute: f32,
    pub parking_allowed: bool,
    pub bus_stop_id: Option<u64>,
    pub traffic_signal_id: Option<u64>,
    pub turn_priority: i16,
}

/// Directed road/lane graph independent of any place. OSM or authored map data
/// can be imported without bringing a project's names or rules into the engine.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UrbanRoadNetwork {
    pub nodes: HashMap<u64, UrbanRoadNode>,
    pub segments: HashMap<u64, UrbanRoadSegment>,
}

impl UrbanRoadNetwork {
    pub fn route_by_time(
        &self,
        start: u64,
        goal: u64,
        vehicle: RoadVehicleClass,
    ) -> Option<Vec<u64>> {
        #[derive(Clone, Copy)]
        struct Open {
            f: f32,
            g: f32,
            node: u64,
        }
        impl PartialEq for Open {
            fn eq(&self, other: &Self) -> bool {
                self.node == other.node && self.f == other.f
            }
        }
        impl Eq for Open {}
        impl Ord for Open {
            fn cmp(&self, other: &Self) -> Ordering {
                other
                    .f
                    .total_cmp(&self.f)
                    .then_with(|| other.node.cmp(&self.node))
            }
        }
        impl PartialOrd for Open {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }
        let start_pos = self.nodes.get(&start)?.position;
        let goal_pos = self.nodes.get(&goal)?.position;
        let heuristic = |id: u64| {
            self.nodes
                .get(&id)
                .map(|n| n.position.distance(goal_pos) / 40.0)
                .unwrap_or(f32::INFINITY)
        };
        let mut open = BinaryHeap::new();
        let mut score = HashMap::from([(start, 0.0_f32)]);
        let mut parent = HashMap::new();
        open.push(Open {
            f: start_pos.distance(goal_pos) / 40.0,
            g: 0.0,
            node: start,
        });
        while let Some(Open { node, g, .. }) = open.pop() {
            if node == goal {
                break;
            }
            if g > score.get(&node).copied().unwrap_or(f32::INFINITY) + 1e-5 {
                continue;
            }
            for segment in self
                .segments
                .values()
                .filter(|s| s.from == node && vehicle.can_use(s.class))
            {
                if !self.nodes.contains_key(&segment.to) {
                    continue;
                }
                let speed = segment.speed_limit_mps.max(1.0);
                let congestion = 1.0
                    + (segment.capacity_vehicles_per_minute.max(1.0).recip()
                        * vehicle.density_penalty());
                let cost = segment.length_m.max(0.1) / speed * congestion;
                let tentative = g + cost;
                if tentative + 1e-5 < score.get(&segment.to).copied().unwrap_or(f32::INFINITY) {
                    score.insert(segment.to, tentative);
                    parent.insert(segment.to, node);
                    open.push(Open {
                        f: tentative + heuristic(segment.to),
                        g: tentative,
                        node: segment.to,
                    });
                }
            }
        }
        if start != goal && !parent.contains_key(&goal) {
            return None;
        }
        let mut route = vec![goal];
        let mut cursor = goal;
        while cursor != start {
            cursor = *parent.get(&cursor)?;
            route.push(cursor);
        }
        route.reverse();
        Some(route)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadVehicleClass {
    Car,
    Bus,
    Emergency,
    Bicycle,
}

impl RoadVehicleClass {
    fn can_use(self, class: RoadClass) -> bool {
        match class {
            RoadClass::BusOnly => matches!(self, Self::Bus | Self::Emergency),
            RoadClass::Pedestrian | RoadClass::Tram => matches!(self, Self::Emergency),
            _ => true,
        }
    }
    fn density_penalty(self) -> f32 {
        match self {
            Self::Emergency => 0.1,
            Self::Bicycle => 0.25,
            Self::Bus => 1.0,
            Self::Car => 0.6,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicTransportStop {
    pub id: u64,
    pub name: String,
    pub position: Vec3,
    pub dwell_s: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicTransportLine {
    pub id: String,
    pub route_nodes: Vec<u64>,
    pub stop_ids: Vec<u64>,
    pub headway_s: f32,
    pub capacity: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RouteEdge {
    pub to: RouteNodeId,
    pub kind: RouteLinkKind,
    pub cost_multiplier: f32,
    pub accessibility_cost: f32,
    /// Optional signal or junction controller id. The route planner records the
    /// crossing; the simulation owner supplies signal state at runtime.
    pub crossing_controller: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PedestrianRouteGraph {
    pub nodes: HashMap<RouteNodeId, RouteNode>,
}

impl PedestrianRouteGraph {
    pub fn insert_node(&mut self, node: RouteNode) -> Option<RouteNode> {
        self.nodes.insert(node.id, node)
    }

    pub fn route(
        &self,
        start: RouteNodeId,
        goal: RouteNodeId,
        accessibility: bool,
    ) -> Option<Vec<RouteNodeId>> {
        #[derive(Clone, Copy)]
        struct Open {
            f: f32,
            g: f32,
            id: RouteNodeId,
        }
        impl PartialEq for Open {
            fn eq(&self, other: &Self) -> bool {
                self.id == other.id && self.f == other.f
            }
        }
        impl Eq for Open {}
        impl Ord for Open {
            fn cmp(&self, other: &Self) -> Ordering {
                other
                    .f
                    .total_cmp(&self.f)
                    .then_with(|| other.id.cmp(&self.id))
            }
        }
        impl PartialOrd for Open {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        let start_pos = self.nodes.get(&start)?.position;
        let goal_pos = self.nodes.get(&goal)?.position;
        let heuristic = |id: RouteNodeId| {
            self.nodes
                .get(&id)
                .map(|n| n.position.distance(goal_pos))
                .unwrap_or(f32::INFINITY)
        };
        let mut open = BinaryHeap::new();
        let mut costs = HashMap::from([(start, 0.0_f32)]);
        let mut parent = HashMap::new();
        open.push(Open {
            f: start_pos.distance(goal_pos),
            g: 0.0,
            id: start,
        });
        while let Some(Open { g, id, .. }) = open.pop() {
            if id == goal {
                break;
            }
            if g > costs.get(&id).copied().unwrap_or(f32::INFINITY) + 1e-5 {
                continue;
            }
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            for edge in &node.outgoing {
                if accessibility && edge.accessibility_cost.is_infinite() {
                    continue;
                }
                let Some(next) = self.nodes.get(&edge.to) else {
                    continue;
                };
                let distance = node.position.distance(next.position);
                let edge_cost = distance * edge.cost_multiplier.max(0.05)
                    + if accessibility {
                        edge.accessibility_cost.max(0.0)
                    } else {
                        0.0
                    };
                let tentative = g + edge_cost;
                if tentative + 1e-5 < costs.get(&edge.to).copied().unwrap_or(f32::INFINITY) {
                    costs.insert(edge.to, tentative);
                    parent.insert(edge.to, id);
                    open.push(Open {
                        f: tentative + heuristic(edge.to),
                        g: tentative,
                        id: edge.to,
                    });
                }
            }
        }
        if start != goal && !parent.contains_key(&goal) {
            return None;
        }
        let mut path = vec![goal];
        let mut cursor = goal;
        while cursor != start {
            cursor = *parent.get(&cursor)?;
            path.push(cursor);
        }
        path.reverse();
        Some(path)
    }

    pub fn nearest_node(&self, position: Vec3, max_distance: f32) -> Option<RouteNodeId> {
        self.nodes
            .values()
            .map(|node| (node.position.distance_squared(position), node.id))
            .filter(|(distance_sq, _)| *distance_sq <= max_distance.max(0.0).powi(2))
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum RoutineActivity {
    #[default]
    Walking,
    Waiting,
    EnteringBuilding,
    InsideBuilding,
    ExitingBuilding,
    RidingTransit,
    Interacting,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoutineStop {
    /// Minutes after local midnight, in [0, 1440).
    pub start_minute: u16,
    pub end_minute: u16,
    pub destination_node: RouteNodeId,
    pub activity: RoutineActivity,
    pub dwell_minutes: u16,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DailyRoutine {
    pub stops: Vec<RoutineStop>,
}

impl DailyRoutine {
    pub fn active_stop(&self, minute_of_day: u16) -> Option<&RoutineStop> {
        let m = minute_of_day % 1440;
        self.stops.iter().find(|stop| {
            let start = stop.start_minute % 1440;
            let end = stop.end_minute % 1440;
            if start <= end {
                (start..end).contains(&m)
            } else {
                m >= start || m < end
            }
        })
    }

    pub fn validate(&self, graph: &PedestrianRouteGraph) -> Result<(), String> {
        for (index, stop) in self.stops.iter().enumerate() {
            if stop.start_minute >= 1440
                || stop.end_minute >= 1440
                || stop.start_minute == stop.end_minute
            {
                return Err(format!("routine stop {index} has an invalid time window"));
            }
            if !graph.nodes.contains_key(&stop.destination_node) {
                return Err(format!(
                    "routine stop {index} references missing route node {}",
                    stop.destination_node
                ));
            }
        }
        Ok(())
    }
}

/// Portable authored routine asset; destinations reference stable route node IDs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailyRoutineAsset {
    pub schema_version: u32,
    pub name: String,
    pub routine: DailyRoutine,
}

impl DailyRoutineAsset {
    pub fn validate(&self, graph: &PedestrianRouteGraph) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported routine asset schema {}",
                self.schema_version
            ));
        }
        if self.name.trim().is_empty() {
            return Err("routine asset name cannot be empty".into());
        }
        self.routine.validate(graph)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PedestrianLod {
    #[default]
    Full,
    Reduced,
    Aggregate,
    Dormant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum PedestrianState {
    #[default]
    Walking,
    WaitingAtCrossing,
    WaitingAtDestination,
    InsideBuilding,
    Fleeing,
    Congested,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PedestrianAgent {
    pub id: u64,
    pub position: Vec3,
    pub velocity: Vec3,
    pub desired_speed_m_s: f32,
    pub radius_m: f32,
    pub group_id: Option<u64>,
    pub routine: DailyRoutine,
    pub current_destination: Option<RouteNodeId>,
    pub route: Vec<RouteNodeId>,
    pub route_cursor: usize,
    pub lod: PedestrianLod,
    pub state: PedestrianState,
    pub local_time_minutes: u16,
    #[serde(default)]
    pub active_routine_stop: Option<usize>,
    #[serde(default)]
    pub routine_stop_completed: bool,
    #[serde(default)]
    pub update_accumulator_s: f32,
    #[serde(default)]
    pub dwell_remaining_s: f32,
}

impl PedestrianAgent {
    pub fn new(id: u64, position: Vec3, desired_speed_m_s: f32) -> Self {
        Self {
            id,
            position,
            velocity: Vec3::ZERO,
            desired_speed_m_s: desired_speed_m_s.clamp(0.2, 3.2),
            radius_m: 0.28,
            group_id: None,
            routine: DailyRoutine::default(),
            current_destination: None,
            route: Vec::new(),
            route_cursor: 0,
            lod: PedestrianLod::Full,
            state: PedestrianState::Walking,
            local_time_minutes: 8 * 60,
            active_routine_stop: None,
            routine_stop_completed: false,
            update_accumulator_s: 0.0,
            dwell_remaining_s: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanSimulationConfig {
    pub full_radius_m: f32,
    pub reduced_radius_m: f32,
    pub aggregate_radius_m: f32,
    pub lod_hysteresis_m: f32,
    pub spatial_cell_size_m: f32,
    pub avoidance_radius_m: f32,
    pub max_full_updates_per_tick: usize,
    pub max_reduced_updates_per_tick: usize,
    pub reduced_interval_s: f32,
    pub aggregate_interval_s: f32,
    pub max_speed_m_s: f32,
}

impl Default for UrbanSimulationConfig {
    fn default() -> Self {
        Self {
            full_radius_m: 45.0,
            reduced_radius_m: 140.0,
            aggregate_radius_m: 500.0,
            lod_hysteresis_m: 8.0,
            spatial_cell_size_m: 3.0,
            avoidance_radius_m: 1.25,
            max_full_updates_per_tick: 512,
            max_reduced_updates_per_tick: 2048,
            reduced_interval_s: 0.20,
            aggregate_interval_s: 2.0,
            max_speed_m_s: 3.2,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct UrbanEvent {
    pub position: Vec3,
    pub radius_m: f32,
    pub flee_weight: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UrbanTickReport {
    pub full_agents: usize,
    pub reduced_agents: usize,
    pub aggregate_agents: usize,
    pub dormant_agents: usize,
    pub updated_agents: usize,
    pub neighbor_candidates_checked: usize,
    pub congested_agents: usize,
    pub agents_inside_buildings: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficSignalProgram {
    pub cycle_s: f32,
    pub green_s: f32,
    pub offset_s: f32,
}

impl TrafficSignalProgram {
    pub fn green_for(&self, simulation_time_s: f64) -> bool {
        let cycle = self.cycle_s.max(0.1) as f64;
        let phase = (simulation_time_s + self.offset_s as f64).rem_euclid(cycle);
        phase < self.green_s.clamp(0.0, self.cycle_s.max(0.1)) as f64
    }
}

/// Signal feature metadata imported from GIS. `program` is absent until authored
/// or supplied by a signal controller; the importer never invents timings.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanTrafficSignal {
    pub id: u64,
    pub position: Vec3,
    pub program: Option<TrafficSignalProgram>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JunctionRequestResult {
    Granted,
    Queued,
    Duplicate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct JunctionRequest {
    agent_id: u64,
    approach: u16,
    requested_at_s: f64,
}

/// Deterministic conflict-zone reservation. The owner maps approaches to lane or
/// crossing ids and supplies signal/right-of-way gates before requests enter.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JunctionReservation {
    pub active_agent: Option<u64>,
    pub min_gap_s: f64,
    queue: Vec<JunctionRequest>,
    last_release_s: f64,
}

impl JunctionReservation {
    pub fn request(&mut self, agent_id: u64, approach: u16, at_s: f64) -> JunctionRequestResult {
        if self.active_agent == Some(agent_id) {
            return JunctionRequestResult::Granted;
        }
        if self.queue.iter().any(|r| r.agent_id == agent_id) {
            return JunctionRequestResult::Duplicate;
        }
        self.queue.push(JunctionRequest {
            agent_id,
            approach,
            requested_at_s: at_s,
        });
        self.queue.sort_by(|a, b| {
            a.requested_at_s
                .total_cmp(&b.requested_at_s)
                .then_with(|| a.approach.cmp(&b.approach))
                .then_with(|| a.agent_id.cmp(&b.agent_id))
        });
        if self.active_agent.is_none() && at_s - self.last_release_s >= self.min_gap_s.max(0.0) {
            let next = self.queue.remove(0);
            self.active_agent = Some(next.agent_id);
            JunctionRequestResult::Granted
        } else {
            JunctionRequestResult::Queued
        }
    }
    pub fn release(&mut self, agent_id: u64, at_s: f64) -> bool {
        if self.active_agent != Some(agent_id) {
            return false;
        }
        self.active_agent = None;
        self.last_release_s = at_s.max(0.0);
        true
    }
    pub fn tick(&mut self, at_s: f64) -> Option<u64> {
        if self.active_agent.is_none()
            && !self.queue.is_empty()
            && at_s - self.last_release_s >= self.min_gap_s.max(0.0)
        {
            let next = self.queue.remove(0);
            self.active_agent = Some(next.agent_id);
        }
        self.active_agent
    }
}

/// A lightweight reusable simulation owner. Route/path generation stays behind
/// `PedestrianRouteGraph`, so OSM, authored splines and generated urban data feed
/// the same agent runtime.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrbanSimulation {
    pub config: UrbanSimulationConfig,
    pub graph: PedestrianRouteGraph,
    #[serde(default)]
    pub road_network: UrbanRoadNetwork,
    #[serde(default)]
    pub transit_stops: Vec<PublicTransportStop>,
    #[serde(default)]
    pub transit_lines: Vec<PublicTransportLine>,
    #[serde(default)]
    pub traffic_signals: Vec<UrbanTrafficSignal>,
    #[serde(default)]
    pub building_access_suggestions: HashMap<String, Option<RouteNodeId>>,
    pub agents: Vec<PedestrianAgent>,
    pub simulation_time_s: f64,
    pub minute_of_day: u16,
    #[serde(skip)]
    spatial: HashMap<(i32, i32), Vec<usize>>,
}

impl Default for UrbanSimulation {
    fn default() -> Self {
        Self {
            config: UrbanSimulationConfig::default(),
            graph: PedestrianRouteGraph::default(),
            road_network: UrbanRoadNetwork::default(),
            transit_stops: Vec::new(),
            transit_lines: Vec::new(),
            traffic_signals: Vec::new(),
            building_access_suggestions: HashMap::new(),
            agents: Vec::new(),
            simulation_time_s: 0.0,
            minute_of_day: 8 * 60,
            spatial: HashMap::new(),
        }
    }
}

impl UrbanSimulation {
    pub fn add_agent(&mut self, agent: PedestrianAgent) {
        self.agents.push(agent);
    }

    pub fn set_routine(&mut self, agent_id: u64, routine: DailyRoutine) -> Result<(), String> {
        routine.validate(&self.graph)?;
        let Some(agent) = self.agents.iter_mut().find(|agent| agent.id == agent_id) else {
            return Err(format!("unknown pedestrian agent {agent_id}"));
        };
        agent.routine = routine;
        agent.active_routine_stop = None;
        agent.routine_stop_completed = false;
        Ok(())
    }

    pub fn set_destination(
        &mut self,
        agent_id: u64,
        destination: RouteNodeId,
        accessibility: bool,
    ) -> bool {
        let Some(index) = self.agents.iter().position(|a| a.id == agent_id) else {
            return false;
        };
        let Some(start) = self.graph.nearest_node(self.agents[index].position, 80.0) else {
            return false;
        };
        let Some(route) = self.graph.route(start, destination, accessibility) else {
            return false;
        };
        let agent = &mut self.agents[index];
        agent.current_destination = Some(destination);
        agent.route = route;
        agent.route_cursor = usize::from(agent.route.len() > 1);
        true
    }

    pub fn signal_green_at(&self, signal_id: u64, simulation_time_s: f64) -> Option<bool> {
        self.traffic_signals
            .iter()
            .find(|signal| signal.id == signal_id)?
            .program
            .as_ref()
            .map(|program| program.green_for(simulation_time_s))
    }

    pub fn tick(&mut self, dt_s: f32, observer: Vec3, events: &[UrbanEvent]) -> UrbanTickReport {
        let dt = dt_s.clamp(0.0, 0.25);
        self.simulation_time_s += dt as f64;
        self.minute_of_day =
            ((self.minute_of_day as f32 + dt * (1440.0 / 86400.0)).floor() as u16) % 1440;

        let full_r = self.config.full_radius_m.max(1.0);
        let reduced_r = self.config.reduced_radius_m.max(full_r);
        let aggregate_r = self.config.aggregate_radius_m.max(reduced_r);
        let h = self.config.lod_hysteresis_m.max(0.0);
        let mut order: Vec<(f32, usize)> = self
            .agents
            .iter()
            .enumerate()
            .map(|(i, a)| (a.position.distance_squared(observer), i))
            .collect();
        order.sort_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| self.agents[a.1].id.cmp(&self.agents[b.1].id))
        });

        for (distance_sq, i) in &order {
            let distance = distance_sq.sqrt();
            let previous = self.agents[*i].lod;
            let lod = match previous {
                PedestrianLod::Full if distance <= full_r + h => PedestrianLod::Full,
                PedestrianLod::Reduced if distance > full_r - h && distance <= reduced_r + h => {
                    PedestrianLod::Reduced
                }
                PedestrianLod::Aggregate
                    if distance > reduced_r - h && distance <= aggregate_r + h =>
                {
                    PedestrianLod::Aggregate
                }
                PedestrianLod::Dormant if distance > aggregate_r - h => PedestrianLod::Dormant,
                _ if distance <= full_r => PedestrianLod::Full,
                _ if distance <= reduced_r => PedestrianLod::Reduced,
                _ if distance <= aggregate_r => PedestrianLod::Aggregate,
                _ => PedestrianLod::Dormant,
            };
            self.agents[*i].lod = lod;
            self.agents[*i].update_accumulator_s += dt;
        }

        let mut report = UrbanTickReport::default();
        let full_indices: Vec<usize> = order
            .iter()
            .filter_map(|(_distance, i)| (self.agents[*i].lod == PedestrianLod::Full).then_some(*i))
            .collect();
        let scheduled: std::collections::HashSet<usize> = full_indices
            .into_iter()
            .take(self.config.max_full_updates_per_tick)
            .collect();
        for a in &self.agents {
            match a.lod {
                PedestrianLod::Full => report.full_agents += 1,
                PedestrianLod::Reduced => report.reduced_agents += 1,
                PedestrianLod::Aggregate => report.aggregate_agents += 1,
                PedestrianLod::Dormant => report.dormant_agents += 1,
            }
        }

        self.spatial.clear();
        let cell_size = self.config.spatial_cell_size_m.max(0.5);
        for (i, a) in self.agents.iter().enumerate() {
            if a.lod == PedestrianLod::Dormant {
                continue;
            }
            let key = (
                (a.position.x / cell_size).floor() as i32,
                (a.position.z / cell_size).floor() as i32,
            );
            self.spatial.entry(key).or_default().push(i);
        }

        let snapshot: Vec<(Vec3, Vec3, u64, PedestrianLod, Option<u64>)> = self
            .agents
            .iter()
            .map(|a| (a.position, a.velocity, a.id, a.lod, a.group_id))
            .collect();
        let mut reduced_budget = self.config.max_reduced_updates_per_tick;
        for i in 0..self.agents.len() {
            let lod = self.agents[i].lod;
            if lod == PedestrianLod::Dormant {
                continue;
            }
            let interval = match lod {
                PedestrianLod::Full => 0.0,
                PedestrianLod::Reduced => self.config.reduced_interval_s.max(dt),
                PedestrianLod::Aggregate => self.config.aggregate_interval_s.max(dt),
                PedestrianLod::Dormant => f32::INFINITY,
            };
            if lod == PedestrianLod::Full && !scheduled.contains(&i) {
                continue;
            }
            if lod != PedestrianLod::Full && self.agents[i].update_accumulator_s < interval {
                continue;
            }
            if lod == PedestrianLod::Reduced {
                if reduced_budget == 0 {
                    continue;
                }
                reduced_budget -= 1;
            }
            let update_dt = self.agents[i].update_accumulator_s.min(1.0).max(dt);
            self.agents[i].update_accumulator_s = 0.0;
            self.update_agent(i, &snapshot, update_dt, events, &mut report, cell_size);
            report.updated_agents += 1;
        }
        report
    }

    fn update_agent(
        &mut self,
        i: usize,
        snapshot: &[(Vec3, Vec3, u64, PedestrianLod, Option<u64>)],
        dt: f32,
        events: &[UrbanEvent],
        report: &mut UrbanTickReport,
        cell_size: f32,
    ) {
        let pos = self.agents[i].position;
        let cell = (
            (pos.x / cell_size).floor() as i32,
            (pos.z / cell_size).floor() as i32,
        );
        let search_cells = (self.config.avoidance_radius_m.max(0.1) / cell_size).ceil() as i32;
        let mut separation = Vec3::ZERO;
        let mut alignment = Vec3::ZERO;
        let mut cohesion = Vec3::ZERO;
        let mut neighbors = 0usize;
        for z in cell.1 - search_cells..=cell.1 + search_cells {
            for x in cell.0 - search_cells..=cell.0 + search_cells {
                if let Some(bucket) = self.spatial.get(&(x, z)) {
                    for &j in bucket {
                        if j == i {
                            continue;
                        }
                        report.neighbor_candidates_checked += 1;
                        let delta = pos - snapshot[j].0;
                        let d2 = delta.x * delta.x + delta.z * delta.z;
                        let min_dist = (self.agents[i].radius_m + self.agents[j].radius_m).max(0.2);
                        let radius = self.config.avoidance_radius_m.max(min_dist);
                        if d2 > radius * radius || d2 < 1e-8 {
                            continue;
                        }
                        let d = d2.sqrt();
                        separation += delta / d * ((radius - d) / radius);
                        if let (Some(group), Some(other_group)) =
                            (self.agents[i].group_id, snapshot[j].4)
                        {
                            if group == other_group {
                                alignment += snapshot[j].1;
                                cohesion += snapshot[j].0;
                            }
                        }
                        neighbors += 1;
                    }
                }
            }
        }

        let minute = self.minute_of_day;
        let active_stop = self.agents[i]
            .routine
            .stops
            .iter()
            .enumerate()
            .find(|(_, stop)| {
                let m = minute % 1440;
                let start = stop.start_minute % 1440;
                let end = stop.end_minute % 1440;
                if start <= end {
                    (start..end).contains(&m)
                } else {
                    m >= start || m < end
                }
            })
            .map(|(index, stop)| {
                (
                    index,
                    stop.destination_node,
                    stop.activity,
                    stop.dwell_minutes,
                )
            });
        if let Some((stop_index, destination_node, activity, dwell_minutes)) = active_stop {
            if self.agents[i].active_routine_stop != Some(stop_index) {
                let route = self
                    .graph
                    .nearest_node(pos, 80.0)
                    .and_then(|start| self.graph.route(start, destination_node, false));
                if let Some(route) = route {
                    self.agents[i].current_destination = Some(destination_node);
                    self.agents[i].active_routine_stop = Some(stop_index);
                    self.agents[i].routine_stop_completed = false;
                    self.agents[i].dwell_remaining_s = 0.0;
                    self.agents[i].route = route;
                    self.agents[i].route_cursor =
                        1.min(self.agents[i].route.len().saturating_sub(1));
                }
            }
            if self.agents[i].route_cursor >= self.agents[i].route.len()
                && activity != RoutineActivity::Walking
                && !self.agents[i].routine_stop_completed
            {
                self.agents[i].dwell_remaining_s = dwell_minutes as f32 * 60.0;
                self.agents[i].state = match activity {
                    RoutineActivity::InsideBuilding => PedestrianState::InsideBuilding,
                    _ => PedestrianState::WaitingAtDestination,
                };
                self.agents[i].routine_stop_completed = true;
            }
        }
        if self.agents[i].dwell_remaining_s > 0.0 {
            self.agents[i].dwell_remaining_s = (self.agents[i].dwell_remaining_s - dt).max(0.0);
            self.agents[i].velocity = Vec3::ZERO;
            if self.agents[i].state == PedestrianState::InsideBuilding {
                report.agents_inside_buildings += 1;
            }
            return;
        }

        let target = self.agents[i]
            .route
            .get(self.agents[i].route_cursor)
            .and_then(|id| self.graph.nodes.get(id))
            .map(|n| n.position)
            .or_else(|| {
                self.agents[i]
                    .routine
                    .active_stop(minute)
                    .and_then(|s| self.graph.nodes.get(&s.destination_node))
                    .map(|n| n.position)
            });
        let Some(target) = target else {
            self.agents[i].velocity = Vec3::ZERO;
            return;
        };
        let mut direction = (target - pos).with_y(0.0).normalize_or_zero();
        let mut flee = Vec3::ZERO;
        for event in events {
            let away = (pos - event.position).with_y(0.0);
            let distance = away.length();
            if event.flee_weight > 0.0 && distance < event.radius_m.max(0.1) {
                flee += away.normalize_or_zero()
                    * event.flee_weight.max(0.0)
                    * (1.0 - distance / event.radius_m.max(0.1));
            }
        }
        if flee.length_squared() > 1e-5 {
            direction = flee.normalize();
            self.agents[i].state = PedestrianState::Fleeing;
        } else if neighbors > 0 {
            let group_cohesion = if cohesion.length_squared() > 1e-5 {
                (cohesion / neighbors as f32 - pos).normalize_or_zero() * 0.06
            } else {
                Vec3::ZERO
            };
            direction = (direction
                + separation * 1.4
                + alignment.normalize_or_zero() * 0.08
                + group_cohesion)
                .normalize_or_zero();
            self.agents[i].state = PedestrianState::Walking;
        } else {
            self.agents[i].state = PedestrianState::Walking;
        }

        let speed = self.agents[i]
            .desired_speed_m_s
            .clamp(0.0, self.config.max_speed_m_s.max(0.2));
        let desired_velocity = direction * speed;
        let accel =
            (desired_velocity - self.agents[i].velocity).clamp_length_max(4.0 * dt.max(0.01));
        self.agents[i].velocity = (self.agents[i].velocity + accel).with_y(0.0);
        let velocity = self.agents[i].velocity;
        self.agents[i].position += velocity * dt;
        if self.agents[i].position.distance_squared(target) < 0.25
            && self.agents[i].route_cursor < self.agents[i].route.len()
        {
            self.agents[i].route_cursor += 1;
        }
        if neighbors > 6 {
            self.agents[i].state = PedestrianState::Congested;
            report.congested_agents += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u64, x: f32) -> RouteNode {
        RouteNode {
            id,
            position: Vec3::new(x, 0.0, 0.0),
            outgoing: Vec::new(),
        }
    }

    #[test]
    fn route_graph_supports_accessible_paths_and_routine_wraparound() {
        let mut graph = PedestrianRouteGraph::default();
        let mut a = node(1, 0.0);
        a.outgoing.push(RouteEdge {
            to: 2,
            kind: RouteLinkKind::Stair,
            cost_multiplier: 1.0,
            accessibility_cost: f32::INFINITY,
            crossing_controller: None,
        });
        a.outgoing.push(RouteEdge {
            to: 3,
            kind: RouteLinkKind::Elevator,
            cost_multiplier: 1.0,
            accessibility_cost: 3.0,
            crossing_controller: None,
        });
        let mut b = node(2, 1.0);
        b.outgoing.push(RouteEdge {
            to: 4,
            kind: RouteLinkKind::Sidewalk,
            cost_multiplier: 1.0,
            accessibility_cost: 0.0,
            crossing_controller: None,
        });
        let mut c = node(3, 2.0);
        c.outgoing.push(RouteEdge {
            to: 4,
            kind: RouteLinkKind::Sidewalk,
            cost_multiplier: 1.0,
            accessibility_cost: 0.0,
            crossing_controller: None,
        });
        graph.insert_node(a);
        graph.insert_node(b);
        graph.insert_node(c);
        graph.insert_node(node(4, 3.0));
        assert_eq!(graph.route(1, 4, false).unwrap(), vec![1, 2, 4]);
        assert_eq!(graph.route(1, 4, true).unwrap(), vec![1, 3, 4]);
        let routine = DailyRoutine {
            stops: vec![RoutineStop {
                start_minute: 1380,
                end_minute: 60,
                destination_node: 4,
                activity: RoutineActivity::InsideBuilding,
                dwell_minutes: 45,
            }],
        };
        assert!(routine.active_stop(30).is_some());
        assert!(routine.active_stop(600).is_none());
    }

    #[test]
    fn junction_reservation_is_fifo_and_single_occupancy() {
        let mut junction = JunctionReservation {
            min_gap_s: 0.5,
            ..Default::default()
        };
        assert_eq!(junction.request(10, 1, 1.0), JunctionRequestResult::Granted);
        assert_eq!(junction.request(11, 2, 1.2), JunctionRequestResult::Queued);
        assert!(junction.release(10, 1.5));
        assert_eq!(junction.tick(2.0), Some(11));
        assert!(!junction.release(10, 2.0));
        assert!(junction.release(11, 2.3));
    }

    #[test]
    fn spatial_avoidance_and_lod_budget_scale_without_all_pairs_scan() {
        let mut sim = UrbanSimulation::default();
        sim.config.full_radius_m = 20.0;
        sim.config.reduced_radius_m = 80.0;
        sim.config.max_full_updates_per_tick = 64;
        let mut a = node(1, 0.0);
        a.outgoing.push(RouteEdge {
            to: 2,
            kind: RouteLinkKind::Sidewalk,
            cost_multiplier: 1.0,
            accessibility_cost: 0.0,
            crossing_controller: None,
        });
        sim.graph.insert_node(a);
        sim.graph.insert_node(node(2, 30.0));
        for i in 0..1000 {
            let mut agent = PedestrianAgent::new(
                i,
                Vec3::new(0.1 * (i % 20) as f32, 0.0, 0.1 * (i / 20) as f32),
                1.2,
            );
            agent.route = vec![1, 2];
            agent.route_cursor = 1;
            sim.agents.push(agent);
        }
        let report = sim.tick(1.0 / 30.0, Vec3::ZERO, &[]);
        assert!(report.updated_agents <= 64);
        assert!(
            report.neighbor_candidates_checked < 1000 * 1000 / 5,
            "local grid should avoid all-pairs work: {}",
            report.neighbor_candidates_checked
        );
    }

    #[test]
    fn reproducible_progressive_pedestrian_stress_reports_work_counts() {
        // Deterministic synthetic line of agents; intentionally records work
        // counters rather than asserting wall-clock capacity on unknown hardware.
        for population in [100usize, 1_000, 5_000] {
            let mut sim = UrbanSimulation::default();
            sim.config.full_radius_m = 30.0;
            sim.config.reduced_radius_m = 120.0;
            sim.config.aggregate_radius_m = 500.0;
            sim.config.max_full_updates_per_tick = 128;
            sim.config.max_reduced_updates_per_tick = 512;
            for id in 0..population {
                sim.add_agent(PedestrianAgent::new(
                    id as u64,
                    Vec3::new((id % 100) as f32 * 1.1, 0.0, (id / 100) as f32 * 1.1),
                    1.2,
                ));
            }
            let report = sim.tick(1.0 / 30.0, Vec3::ZERO, &[]);
            assert_eq!(
                report.full_agents
                    + report.reduced_agents
                    + report.aggregate_agents
                    + report.dormant_agents,
                population
            );
            assert!(
                report.updated_agents <= 640,
                "population={population}, updated={}",
                report.updated_agents
            );
            assert!(report.neighbor_candidates_checked < population * population / 4,
                "local neighbor checks unexpectedly approach all-pairs: population={population}, checked={}", report.neighbor_candidates_checked);
            eprintln!("pedestrian-stress population={population} updated={} lod(full/reduced/aggregate/dormant)={}/{}/{}/{} neighbor_candidates={} congested={}",
                report.updated_agents, report.full_agents, report.reduced_agents, report.aggregate_agents,
                report.dormant_agents, report.neighbor_candidates_checked, report.congested_agents);
        }
    }
}
