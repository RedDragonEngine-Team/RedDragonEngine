//! Adapters from the engine's city/GIS artifacts to the neutral population and
//! traffic graph. Geometry without explicit sidewalk/crossing/entrance metadata
//! is surfaced as inferred or missing instead of silently claimed as authored.
use crate::urban_simulation::{
    PedestrianAgent, PedestrianRouteGraph, PublicTransportLine, PublicTransportStop, RoadClass,
    RouteEdge, RouteLinkKind, RouteNode, RouteNodeId, UrbanRoadNetwork, UrbanRoadNode,
    UrbanRoadSegment, UrbanSimulation, UrbanTrafficSignal,
};
use crate::vehicle::{
    select_vehicle_sim_lod, TrafficAgent, TrafficBehaviorProfile, VehicleSimLod, VehicleState,
};
use engine_core::world::{EntityId, World};
use engine_world::gis_fusion::{
    FusedBuilding, FusedRoad, FusedUrbanPoi, RoadGraphEdge, UrbanPoiKind,
};
use glam::{EulerRot, Vec3};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Default)]
pub struct CityRouteImport {
    pub pedestrian_graph: PedestrianRouteGraph,
    pub road_network: UrbanRoadNetwork,
    pub bus_stops: Vec<PublicTransportStop>,
    pub bus_routes: Vec<PublicTransportLine>,
    pub traffic_signals: Vec<UrbanTrafficSignal>,
    /// A suggested nearby sidewalk node, not an authored door or guaranteed entrance.
    pub building_access_suggestions: BTreeMap<String, Option<RouteNodeId>>,
    pub diagnostics: CityImportDiagnostics,
    source_stop_ids: HashMap<String, (u64, RouteNodeId)>,
}

#[derive(Debug, Clone)]
pub struct TransitRouteInput {
    pub id: String,
    /// Persistent IDs of fused stop features, preserving importer provenance.
    pub stop_feature_ids: Vec<String>,
    pub headway_s: f32,
    pub capacity: u32,
}

#[derive(Debug, Clone)]
pub struct ScenePopulationConfig {
    pub observer_position: Vec3,
    /// Applied only when a VehicleActor has no authored prefab or traffic data.
    pub fallback_vehicle_speed_mps: f32,
    pub fallback_safe_distance_m: f32,
    pub fallback_traffic_profile: TrafficBehaviorProfile,
    pub road_snap_radius_m: f32,
    pub default_pedestrian_speed_mps: f32,
}

impl Default for ScenePopulationConfig {
    fn default() -> Self {
        Self {
            observer_position: Vec3::ZERO,
            fallback_vehicle_speed_mps: 13.8,
            fallback_safe_distance_m: 6.0,
            fallback_traffic_profile: TrafficBehaviorProfile::Normal,
            road_snap_radius_m: 80.0,
            default_pedestrian_speed_mps: 1.35,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SceneTrafficVehicle {
    pub entity_id: EntityId,
    pub entity_name: String,
    pub traffic: TrafficAgent,
    pub nearest_road_node: Option<u64>,
    pub has_authored_vehicle_config: bool,
    pub has_authored_runtime_state: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScenePopulationDiagnostics {
    pub road_network_actors: usize,
    pub imported_road_graph_edges: usize,
    pub vehicle_actors_seen: usize,
    pub traffic_vehicles_mapped: usize,
    pub vehicles_using_fallback_config: usize,
    pub vehicles_without_nearby_road: usize,
    pub enemies_seen: usize,
    pub pedestrian_actors_seen: usize,
    pub pedestrian_agents_created: usize,
    pub pedestrians_without_authored_destination: usize,
    pub poi_bus_stops_imported: usize,
    pub poi_crossings_imported: usize,
}

#[derive(Debug, Clone)]
pub struct ScenePopulationBuild {
    pub simulation: UrbanSimulation,
    pub traffic_vehicles: Vec<SceneTrafficVehicle>,
    pub diagnostics: ScenePopulationDiagnostics,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CityImportDiagnostics {
    pub input_roads: usize,
    pub pedestrian_edges: usize,
    pub vehicle_segments: usize,
    pub crossings_connected: usize,
    pub bus_stops_connected: usize,
    pub bus_routes_added: usize,
    pub traffic_signals_linked: usize,
    pub buildings_without_authored_entrance: usize,
    pub skipped_non_finite_features: usize,
}

impl CityRouteImport {
    /// Compiles a GTFS or authored route after stops have been spatially fused.
    /// The caller resolves source stop IDs to persistent fused feature IDs.
    pub fn add_transit_route(&mut self, route: TransitRouteInput) -> Result<(), String> {
        if route.id.trim().is_empty() || route.stop_feature_ids.len() < 2 {
            return Err("transit route needs an ID and at least two stops".into());
        }
        if !route.headway_s.is_finite() || route.headway_s <= 0.0 || route.capacity == 0 {
            return Err("transit route headway and capacity must be positive".into());
        }
        let mut stop_ids = Vec::with_capacity(route.stop_feature_ids.len());
        let mut route_nodes = Vec::with_capacity(route.stop_feature_ids.len());
        for feature_id in &route.stop_feature_ids {
            let Some((stop_id, route_node)) = self.source_stop_ids.get(feature_id).copied() else {
                return Err(format!(
                    "transit route '{}' references unknown stop feature '{feature_id}'",
                    route.id
                ));
            };
            stop_ids.push(stop_id);
            route_nodes.push(route_node);
        }
        self.bus_routes.push(PublicTransportLine {
            id: route.id,
            route_nodes,
            stop_ids,
            headway_s: route.headway_s,
            capacity: route.capacity,
        });
        self.diagnostics.bus_routes_added += 1;
        Ok(())
    }

    /// Installs the compiled data into a live simulation owner. This changes
    /// route data only; callers still choose when/how to spawn population agents.
    pub fn install_into(self, simulation: &mut UrbanSimulation) {
        simulation.graph = self.pedestrian_graph;
        simulation.road_network = self.road_network;
        simulation.transit_stops = self.bus_stops;
        simulation.transit_lines = self.bus_routes;
        simulation.traffic_signals = self.traffic_signals;
        simulation.building_access_suggestions =
            self.building_access_suggestions.into_iter().collect();
    }
}

/// Converts fused GIS data into navigation inputs. This is intentionally a
/// compile step: imported points keep their source coordinates and IDs are stable
/// across runs for the same feature IDs/quantized route points.
pub fn compile_fused_city(
    roads: &[FusedRoad],
    pois: &[FusedUrbanPoi],
    buildings: &[FusedBuilding],
) -> CityRouteImport {
    let mut result = CityRouteImport::default();
    result.diagnostics.input_roads = roads.len();
    let mut point_ids = HashMap::<(i64, i64), RouteNodeId>::new();
    let mut occupied_ids = HashMap::<RouteNodeId, (i64, i64)>::new();
    let mut traffic_point_ids = HashMap::<(i64, i64), u64>::new();
    let mut traffic_occupied_ids = HashMap::<u64, (i64, i64)>::new();
    let signal_points: Vec<(u64, [f32; 2])> = pois
        .iter()
        .filter(|poi| poi.kind == UrbanPoiKind::TrafficSignal)
        .filter(|poi| poi.pos_xz[0].is_finite() && poi.pos_xz[1].is_finite())
        .map(|poi| (stable_hash(&poi.persistent_id), poi.pos_xz))
        .collect();

    for road in roads {
        if road
            .points_xz
            .iter()
            .any(|p| !p[0].is_finite() || !p[1].is_finite())
        {
            result.diagnostics.skipped_non_finite_features += 1;
            continue;
        }
        let class = road_class_from_name(&road.highway_class, road.is_pedestrian);
        let traffic_nodes: Vec<u64> = road
            .points_xz
            .iter()
            .map(|p| {
                add_traffic_point(
                    &mut result.road_network,
                    &mut traffic_point_ids,
                    &mut traffic_occupied_ids,
                    *p,
                )
            })
            .collect();
        for i in 0..road.points_xz.len().saturating_sub(1) {
            let a = road.points_xz[i];
            let b = road.points_xz[i + 1];
            let length = Vec3::new(a[0], 0.0, a[1]).distance(Vec3::new(b[0], 0.0, b[1]));
            if length <= 0.05 {
                continue;
            }
            if !road.is_pedestrian {
                let signal_id = nearest_signal_on_segment(a, b, &signal_points, 14.0);
                let id = stable_hash(&format!("{}:segment:{i}", road.persistent_id));
                result.road_network.segments.insert(
                    id,
                    UrbanRoadSegment {
                        id,
                        from: traffic_nodes[i],
                        to: traffic_nodes[i + 1],
                        class,
                        length_m: length,
                        speed_limit_mps: road.maxspeed_kmh.max(5) as f32 / 3.6,
                        lane_count: ((road.width_m.max(2.5) / 3.2).round() as u8).clamp(1, 8),
                        capacity_vehicles_per_minute: 12.0,
                        parking_allowed: matches!(
                            class,
                            RoadClass::Residential | RoadClass::Service
                        ),
                        bus_stop_id: None,
                        traffic_signal_id: signal_id,
                        turn_priority: 0,
                    },
                );
                result.diagnostics.vehicle_segments += 1;
                if signal_id.is_some() {
                    result.diagnostics.traffic_signals_linked += 1;
                }
                if !road.oneway {
                    let reverse_id =
                        stable_hash(&format!("{}:segment:{i}:reverse", road.persistent_id));
                    result.road_network.segments.insert(
                        reverse_id,
                        UrbanRoadSegment {
                            id: reverse_id,
                            from: traffic_nodes[i + 1],
                            to: traffic_nodes[i],
                            class,
                            length_m: length,
                            speed_limit_mps: road.maxspeed_kmh.max(5) as f32 / 3.6,
                            lane_count: ((road.width_m.max(2.5) / 3.2).round() as u8).clamp(1, 8),
                            capacity_vehicles_per_minute: 12.0,
                            parking_allowed: matches!(
                                class,
                                RoadClass::Residential | RoadClass::Service
                            ),
                            bus_stop_id: None,
                            traffic_signal_id: signal_id,
                            turn_priority: 0,
                        },
                    );
                    result.diagnostics.vehicle_segments += 1;
                    if signal_id.is_some() {
                        result.diagnostics.traffic_signals_linked += 1;
                    }
                }
            }
        }
        let has_walkable_edge = road.is_pedestrian || road.has_sidewalk;
        if !has_walkable_edge || road.points_xz.len() < 2 {
            continue;
        }
        let sides: &[f32] = if road.is_pedestrian {
            &[0.0]
        } else {
            &[-1.0, 1.0]
        };
        for side in sides {
            let line = densify_polyline(
                &offset_polyline(
                    &road.points_xz,
                    if *side == 0.0 {
                        0.0
                    } else {
                        (road.width_m.max(2.0) * 0.5 + 0.7) * *side
                    },
                ),
                8.0,
            );
            let ids: Vec<_> = line
                .iter()
                .map(|p| {
                    add_route_point(
                        &mut result.pedestrian_graph,
                        &mut point_ids,
                        &mut occupied_ids,
                        *p,
                    )
                })
                .collect();
            for i in 0..ids.len().saturating_sub(1) {
                let a = ids[i];
                let b = ids[i + 1];
                if a == b {
                    continue;
                }
                connect(
                    &mut result.pedestrian_graph,
                    a,
                    b,
                    RouteLinkKind::Sidewalk,
                    None,
                );
                result.diagnostics.pedestrian_edges += 2;
            }
        }
    }

    // Junction identity is derived from shared road topology, not a city-specific
    // naming convention. This lets route planning cross separately imported ways.
    let mut degree = HashMap::<u64, usize>::new();
    for segment in result.road_network.segments.values() {
        *degree.entry(segment.from).or_default() += 1;
        *degree.entry(segment.to).or_default() += 1;
    }
    for (node_id, node) in &mut result.road_network.nodes {
        if degree.get(node_id).copied().unwrap_or(0) > 2 {
            node.junction_id = Some(*node_id);
        }
    }

    for poi in pois {
        let [x, z] = poi.pos_xz;
        if !x.is_finite() || !z.is_finite() {
            result.diagnostics.skipped_non_finite_features += 1;
            continue;
        }
        match poi.kind {
            UrbanPoiKind::TrafficSignal => result.traffic_signals.push(UrbanTrafficSignal {
                id: stable_hash(&poi.persistent_id),
                position: Vec3::new(x, 0.0, z),
                program: None,
            }),
            UrbanPoiKind::Crossing => {
                let id = add_route_point(
                    &mut result.pedestrian_graph,
                    &mut point_ids,
                    &mut occupied_ids,
                    [x, z],
                );
                let nearby =
                    nearest_route_nodes(&result.pedestrian_graph, Vec3::new(x, 0.0, z), 7.0, 8);
                let mut connected = false;
                for (other, distance) in nearby {
                    if other != id && distance > 0.05 {
                        connect(
                            &mut result.pedestrian_graph,
                            id,
                            other,
                            RouteLinkKind::Crossing,
                            None,
                        );
                        connected = true;
                    }
                }
                if connected {
                    result.diagnostics.crossings_connected += 1;
                }
            }
            UrbanPoiKind::BusStop => {
                let id = stable_hash(&poi.persistent_id);
                let node = add_route_point(
                    &mut result.pedestrian_graph,
                    &mut point_ids,
                    &mut occupied_ids,
                    [x, z],
                );
                let nearby =
                    nearest_route_nodes(&result.pedestrian_graph, Vec3::new(x, 0.0, z), 18.0, 1);
                if let Some((other, _)) = nearby.into_iter().find(|(other, _)| *other != node) {
                    connect(
                        &mut result.pedestrian_graph,
                        node,
                        other,
                        RouteLinkKind::Transit,
                        None,
                    );
                    result.diagnostics.bus_stops_connected += 1;
                }
                result.bus_stops.push(PublicTransportStop {
                    id,
                    name: poi.label.clone().unwrap_or_else(|| format!("Stop {id}")),
                    position: Vec3::new(x, 0.0, z),
                    dwell_s: 20.0,
                });
                result
                    .source_stop_ids
                    .insert(poi.persistent_id.clone(), (id, node));
            }
            _ => {}
        }
    }

    for building in buildings {
        // FusedBuilding has no authored entrance coordinate. Offer a proximity
        // suggestion for an editor to review, but do not forge a traversable Door edge.
        let center = Vec3::new(building.centroid_xz[0], 0.0, building.centroid_xz[1]);
        let closest = nearest_route_nodes(&result.pedestrian_graph, center, 60.0, 1)
            .first()
            .map(|(id, _)| *id);
        result
            .building_access_suggestions
            .insert(building.persistent_id.clone(), closest);
        result.diagnostics.buildings_without_authored_entrance += 1;
    }
    result
}

/// Builds an in-memory population and traffic snapshot from scene actors plus
/// optional fused map data. RoadNetworkActor meshes are counted as scene assets,
/// but their display mesh is never treated as route geometry. The separately
/// supplied fused road graph/POIs are the authoritative navigable source.
pub fn build_population_from_scene(
    world: &World,
    road_graph: &[RoadGraphEdge],
    pois: &[FusedUrbanPoi],
    buildings: &[FusedBuilding],
    config: &ScenePopulationConfig,
) -> ScenePopulationBuild {
    let fused_roads: Vec<FusedRoad> = road_graph
        .iter()
        .enumerate()
        .map(|(index, edge)| {
            FusedRoad {
                persistent_id: format!(
                    "road-graph-edge:{}",
                    stable_hash(&format!(
                        "{:.2}:{:.2}:{:.2}:{:.2}:{}",
                        edge.from[0], edge.from[1], edge.to[0], edge.to[1], index
                    ))
                ),
                points_xz: vec![edge.from, edge.to],
                // Width and OSM class are absent from RoadGraphEdge; keep zero so
                // compile_fused_city uses its explicit structural minimum and marks
                // no authored sidewalk on motor roads.
                width_m: 0.0,
                highway_class: if edge.pedestrian_only {
                    "pedestrian"
                } else {
                    "residential"
                }
                .into(),
                name: None,
                oneway: edge.oneway,
                maxspeed_kmh: edge.maxspeed_kmh,
                has_sidewalk: edge.pedestrian_only,
                is_pedestrian: edge.pedestrian_only,
                provenance: engine_world::gis_fusion::DataProvenance::Estimated,
                source_ids: Vec::new(),
            }
        })
        .collect();
    let imported_city = compile_fused_city(&fused_roads, pois, buildings);
    let mut simulation = UrbanSimulation::default();
    imported_city.install_into(&mut simulation);
    let mut diagnostics = ScenePopulationDiagnostics {
        imported_road_graph_edges: road_graph.len(),
        poi_bus_stops_imported: pois
            .iter()
            .filter(|poi| poi.kind == UrbanPoiKind::BusStop)
            .count(),
        poi_crossings_imported: pois
            .iter()
            .filter(|poi| poi.kind == UrbanPoiKind::Crossing)
            .count(),
        ..Default::default()
    };
    let mut traffic_vehicles = Vec::new();

    for entity in world.entities.values().filter(|entity| entity.active) {
        let is_road_actor =
            entity.class_name == "RoadNetworkActor" || entity.tags.contains("RoadNetwork");
        if is_road_actor {
            diagnostics.road_network_actors += 1;
        }
        let is_enemy = entity.class_name == "EnemyActor"
            || entity.class_name == "BossActor"
            || entity.tags.contains("Enemy");
        if is_enemy {
            diagnostics.enemies_seen += 1;
        }

        let is_vehicle = entity.class_name == "VehicleActor" || entity.tags.contains("Vehicle");
        if is_vehicle {
            diagnostics.vehicle_actors_seen += 1;
            let matrix = world.world_matrix(entity.id);
            let (_, rotation, position) = matrix.to_scale_rotation_translation();
            if !position.is_finite() || !rotation.is_finite() {
                continue;
            }
            let traffic_component = entity
                .components
                .get("TrafficAgent")
                .and_then(|value| serde_json::from_value::<TrafficAgent>(value.clone()).ok());
            let traffic_state = entity
                .components
                .get("VehicleState")
                .and_then(|value| serde_json::from_value::<VehicleState>(value.clone()).ok());
            let has_runtime_state = traffic_component.is_some() || traffic_state.is_some();
            let prefab = entity.components.get("VehiclePrefabState");
            let prefab_speed = prefab
                .and_then(|value| value.pointer("/base/spec/max_speed_mps"))
                .and_then(|value| value.as_f64())
                .map(|speed| speed as f32)
                .filter(|speed| speed.is_finite() && *speed > 0.0);
            let has_authored_vehicle_config = traffic_component.is_some() || prefab.is_some();
            if !has_authored_vehicle_config {
                diagnostics.vehicles_using_fallback_config += 1;
            }
            let mut state = traffic_component
                .as_ref()
                .map(|traffic| traffic.state.clone())
                .or(traffic_state)
                .unwrap_or_default();
            if !has_runtime_state {
                state.position = position.to_array();
                state.yaw = rotation.to_euler(EulerRot::YXZ).0;
            } else if !state.position.iter().all(|value| value.is_finite())
                || !state.yaw.is_finite()
            {
                state.position = position.to_array();
                state.yaw = rotation.to_euler(EulerRot::YXZ).0;
            }
            let desired_speed = traffic_component
                .as_ref()
                .map(|traffic| traffic.desired_speed_mps)
                .filter(|speed| speed.is_finite() && *speed > 0.0)
                .or(prefab_speed)
                .unwrap_or(config.fallback_vehicle_speed_mps.max(0.1));
            let safe_distance = traffic_component
                .as_ref()
                .map(|traffic| traffic.safe_distance_m)
                .filter(|distance| distance.is_finite() && *distance > 0.0)
                .or_else(|| {
                    entity
                        .components
                        .get("TrafficSafeDistanceM")
                        .and_then(|v| v.as_f64())
                        .map(|v| v as f32)
                        .filter(|v| v.is_finite() && *v > 0.0)
                })
                .unwrap_or(config.fallback_safe_distance_m.max(0.5));
            let profile = traffic_component
                .as_ref()
                .map(|traffic| traffic.profile)
                .or_else(|| {
                    entity
                        .components
                        .get("TrafficBehaviorProfile")
                        .and_then(|value| {
                            serde_json::from_value::<TrafficBehaviorProfile>(value.clone()).ok()
                        })
                })
                .unwrap_or(config.fallback_traffic_profile);
            let initial_lod = traffic_component
                .as_ref()
                .map(|traffic| traffic.sim_lod)
                .unwrap_or(VehicleSimLod::Full);
            let sim_lod =
                select_vehicle_sim_lod(position.distance(config.observer_position), initial_lod);
            let mut traffic = traffic_component.unwrap_or(TrafficAgent {
                id: stable_hash(&entity.id.to_string()),
                desired_speed_mps: desired_speed,
                safe_distance_m: safe_distance,
                profile,
                sim_lod,
                state: state.clone(),
            });
            traffic.id = stable_hash(&entity.id.to_string());
            traffic.desired_speed_mps = desired_speed;
            traffic.safe_distance_m = safe_distance;
            traffic.profile = profile;
            traffic.sim_lod = sim_lod;
            traffic.state = state;
            let nearest_road_node = simulation
                .road_network
                .nodes
                .values()
                .map(|node| (node.position.distance(position), node.id))
                .filter(|(distance, _)| *distance <= config.road_snap_radius_m.max(0.0))
                .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
                .map(|(_, id)| id);
            if nearest_road_node.is_none() {
                diagnostics.vehicles_without_nearby_road += 1;
            }
            diagnostics.traffic_vehicles_mapped += 1;
            traffic_vehicles.push(SceneTrafficVehicle {
                entity_id: entity.id,
                entity_name: entity.name.clone(),
                traffic,
                nearest_road_node,
                has_authored_vehicle_config,
                has_authored_runtime_state: has_runtime_state,
            });
            continue;
        }

        // Enemy gameplay agents retain their own controller/combat ownership;
        // only explicitly pedestrian/civilian scene actors join crowd simulation.
        let explicitly_pedestrian = !is_enemy
            && (entity.class_name == "PedestrianActor"
                || entity.class_name == "CivilianActor"
                || entity.tags.contains("Pedestrian")
                || entity.tags.contains("Civilian")
                || entity.tags.contains("CrowdAgent"));
        if explicitly_pedestrian {
            diagnostics.pedestrian_actors_seen += 1;
            let position = world.world_matrix(entity.id).transform_point3(Vec3::ZERO);
            if !position.is_finite() {
                continue;
            }
            let id = stable_hash(&entity.id.to_string());
            let speed = entity
                .components
                .get("PedestrianSpeedMps")
                .and_then(|value| value.as_f64())
                .map(|value| value as f32)
                .filter(|value| value.is_finite() && *value > 0.0)
                .unwrap_or(config.default_pedestrian_speed_mps.clamp(0.2, 3.2));
            let mut pedestrian = PedestrianAgent::new(id, position, speed);
            pedestrian.group_id = entity
                .components
                .get("CrowdGroupId")
                .and_then(|value| value.as_u64());
            simulation.add_agent(pedestrian);
            let destination = entity
                .components
                .get("PedestrianDestinationNode")
                .and_then(|value| value.as_u64());
            if destination.is_none()
                || !simulation.set_destination(id, destination.unwrap_or_default(), true)
            {
                diagnostics.pedestrians_without_authored_destination += 1;
            }
            diagnostics.pedestrian_agents_created += 1;
        }
    }
    ScenePopulationBuild {
        simulation,
        traffic_vehicles,
        diagnostics,
    }
}

/// Builds an in-memory population and traffic snapshot from scene actors plus
/// optional fused map data. RoadNetworkActor meshes are counted as scene assets,
/// but their display mesh is never treated as route geometry. The separately
/// supplied fused road graph/POIs are the authoritative navigable source.
fn road_class_from_name(name: &str, pedestrian: bool) -> RoadClass {
    if pedestrian {
        return RoadClass::Pedestrian;
    }
    match name.to_ascii_lowercase().as_str() {
        "motorway" | "trunk" | "motorway_link" | "trunk_link" => RoadClass::Motorway,
        "primary" | "primary_link" => RoadClass::Primary,
        "secondary" | "secondary_link" => RoadClass::Secondary,
        "tertiary" => RoadClass::Secondary,
        "bus_only" | "busway" => RoadClass::BusOnly,
        "tram" | "tramway" => RoadClass::Tram,
        "service" | "track" => RoadClass::Service,
        "pedestrian" | "footway" | "path" | "steps" | "cycleway" => RoadClass::Pedestrian,
        _ => RoadClass::Residential,
    }
}

fn offset_polyline(points: &[[f32; 2]], offset: f32) -> Vec<[f32; 2]> {
    points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let prev = points[i.saturating_sub(1)];
            let next = points[(i + 1).min(points.len() - 1)];
            let dx = next[0] - prev[0];
            let dz = next[1] - prev[1];
            let len = (dx * dx + dz * dz).sqrt().max(1e-4);
            [p[0] - dz / len * offset, p[1] + dx / len * offset]
        })
        .collect()
}

fn densify_polyline(points: &[[f32; 2]], max_spacing_m: f32) -> Vec<[f32; 2]> {
    let mut result = Vec::new();
    for pair in points.windows(2) {
        let dx = pair[1][0] - pair[0][0];
        let dz = pair[1][1] - pair[0][1];
        let length = (dx * dx + dz * dz).sqrt();
        let steps = (length / max_spacing_m.max(1.0)).ceil().max(1.0) as usize;
        for step in 0..steps {
            let t = step as f32 / steps as f32;
            result.push([pair[0][0] + dx * t, pair[0][1] + dz * t]);
        }
    }
    if let Some(last) = points.last() {
        result.push(*last);
    }
    result
}

fn add_route_point(
    graph: &mut PedestrianRouteGraph,
    points: &mut HashMap<(i64, i64), u64>,
    ids: &mut HashMap<u64, (i64, i64)>,
    p: [f32; 2],
) -> u64 {
    let key = (
        (p[0] as f64 * 100.0).round() as i64,
        (p[1] as f64 * 100.0).round() as i64,
    );
    if let Some(id) = points.get(&key) {
        return *id;
    }
    let mut id = hash_pair(key.0, key.1);
    while ids.get(&id).is_some_and(|existing| *existing != key) {
        id = id.wrapping_add(1).max(1);
    }
    ids.insert(id, key);
    points.insert(key, id);
    graph.insert_node(RouteNode {
        id,
        position: Vec3::new(p[0], 0.0, p[1]),
        outgoing: Vec::new(),
    });
    id
}

fn add_traffic_point(
    network: &mut UrbanRoadNetwork,
    points: &mut HashMap<(i64, i64), u64>,
    ids: &mut HashMap<u64, (i64, i64)>,
    p: [f32; 2],
) -> u64 {
    let key = (
        (p[0] as f64 * 100.0).round() as i64,
        (p[1] as f64 * 100.0).round() as i64,
    );
    if let Some(id) = points.get(&key) {
        return *id;
    }
    let mut id = hash_pair(key.0, key.1);
    while ids.get(&id).is_some_and(|existing| *existing != key) {
        id = id.wrapping_add(1).max(1);
    }
    ids.insert(id, key);
    points.insert(key, id);
    network.nodes.insert(
        id,
        UrbanRoadNode {
            id,
            position: Vec3::new(p[0], 0.0, p[1]),
            junction_id: None,
        },
    );
    id
}

fn connect(
    graph: &mut PedestrianRouteGraph,
    a: u64,
    b: u64,
    kind: RouteLinkKind,
    controller: Option<u64>,
) {
    let Some(pa) = graph.nodes.get(&a).map(|n| n.position) else {
        return;
    };
    let Some(pb) = graph.nodes.get(&b).map(|n| n.position) else {
        return;
    };
    let accessibility_cost = if matches!(kind, RouteLinkKind::Stair) {
        f32::INFINITY
    } else {
        0.0
    };
    if let Some(node) = graph.nodes.get_mut(&a) {
        node.outgoing.push(RouteEdge {
            to: b,
            kind,
            cost_multiplier: 1.0,
            accessibility_cost,
            crossing_controller: controller,
        });
    }
    if let Some(node) = graph.nodes.get_mut(&b) {
        node.outgoing.push(RouteEdge {
            to: a,
            kind,
            cost_multiplier: 1.0,
            accessibility_cost,
            crossing_controller: controller,
        });
    }
    let _ = (pa, pb);
}

fn nearest_route_nodes(
    graph: &PedestrianRouteGraph,
    point: Vec3,
    radius: f32,
    limit: usize,
) -> Vec<(u64, f32)> {
    let mut nodes: Vec<_> = graph
        .nodes
        .values()
        .filter_map(|n| {
            let d = Vec3::new(n.position.x, 0.0, n.position.z).distance(point);
            (d <= radius && d > 0.05).then_some((n.id, d))
        })
        .collect();
    nodes.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    nodes.truncate(limit);
    nodes
}

fn nearest_signal_on_segment(
    a: [f32; 2],
    b: [f32; 2],
    signals: &[(u64, [f32; 2])],
    max_distance_m: f32,
) -> Option<u64> {
    let dx = b[0] - a[0];
    let dz = b[1] - a[1];
    let length_sq = dx * dx + dz * dz;
    signals
        .iter()
        .filter_map(|(id, p)| {
            let t = if length_sq <= 1e-8 {
                0.0
            } else {
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / length_sq).clamp(0.0, 1.0)
            };
            let q = [a[0] + dx * t, a[1] + dz * t];
            let d = (p[0] - q[0]).hypot(p[1] - q[1]);
            (d <= max_distance_m).then_some((*id, d))
        })
        .min_by(|x, y| x.1.total_cmp(&y.1))
        .map(|(id, _)| id)
}

fn stable_hash(s: &str) -> u64 {
    s.bytes()
        .fold(0xcbf29ce484222325_u64, |h, b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        })
        .max(1)
}
fn hash_pair(x: i64, z: i64) -> u64 {
    stable_hash(&format!("route:{x}:{z}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::urban_simulation::{
        DailyRoutine, DailyRoutineAsset, PedestrianAgent, RoutineActivity, RoutineStop,
    };
    use engine_world::gis_fusion::{DataProvenance, FusedBuilding, FusedRoad, FusedUrbanPoi};

    #[test]
    fn compiles_generic_city_roads_crossings_stops_and_building_suggestions() {
        let roads = vec![
            FusedRoad {
                persistent_id: "way:sidewalked".into(),
                points_xz: vec![[0.0, 0.0], [30.0, 0.0]],
                width_m: 8.0,
                highway_class: "residential".into(),
                name: Some("North Road".into()),
                oneway: false,
                maxspeed_kmh: 30,
                has_sidewalk: true,
                is_pedestrian: false,
                provenance: DataProvenance::Measured,
                source_ids: vec!["fixture:1".into()],
            },
            FusedRoad {
                persistent_id: "way:footpath".into(),
                points_xz: vec![[0.0, 8.0], [30.0, 8.0]],
                width_m: 2.0,
                highway_class: "footway".into(),
                name: None,
                oneway: false,
                maxspeed_kmh: 5,
                has_sidewalk: true,
                is_pedestrian: true,
                provenance: DataProvenance::Measured,
                source_ids: vec!["fixture:2".into()],
            },
            FusedRoad {
                persistent_id: "way:east".into(),
                points_xz: vec![[30.0, 0.0], [30.0, 20.0]],
                width_m: 7.0,
                highway_class: "residential".into(),
                name: Some("East Road".into()),
                oneway: false,
                maxspeed_kmh: 30,
                has_sidewalk: true,
                is_pedestrian: false,
                provenance: DataProvenance::Measured,
                source_ids: vec!["fixture:3".into()],
            },
        ];
        let pois = vec![
            FusedUrbanPoi {
                persistent_id: "node:crossing".into(),
                kind: UrbanPoiKind::Crossing,
                pos_xz: [15.0, 4.0],
                label: None,
                provenance: DataProvenance::Measured,
                source_id: "fixture".into(),
            },
            FusedUrbanPoi {
                persistent_id: "node:stop".into(),
                kind: UrbanPoiKind::BusStop,
                pos_xz: [29.0, 2.0],
                label: Some("North Terminal".into()),
                provenance: DataProvenance::Measured,
                source_id: "fixture".into(),
            },
            FusedUrbanPoi {
                persistent_id: "node:stop-west".into(),
                kind: UrbanPoiKind::BusStop,
                pos_xz: [1.0, 2.0],
                label: Some("West Terminal".into()),
                provenance: DataProvenance::Measured,
                source_id: "fixture".into(),
            },
            FusedUrbanPoi {
                persistent_id: "node:signal".into(),
                kind: UrbanPoiKind::TrafficSignal,
                pos_xz: [15.0, 1.0],
                label: None,
                provenance: DataProvenance::Measured,
                source_id: "fixture".into(),
            },
        ];
        let buildings = vec![FusedBuilding {
            persistent_id: "building:library".into(),
            footprint_xz: vec![],
            centroid_xz: [12.0, 5.0],
            height_m: 8.0,
            height_provenance: DataProvenance::Estimated,
            footprint_provenance: DataProvenance::Measured,
            levels: Some(2),
            roof_shape: "flat".into(),
            street_name: Some("North Road".into()),
            house_number: None,
            ground_shop: None,
            source_ids: vec![],
        }];
        let import = compile_fused_city(&roads, &pois, &buildings);
        assert_eq!(import.diagnostics.input_roads, 3);
        assert!(import.diagnostics.vehicle_segments > 0);
        let road_start = hash_pair(0, 0);
        let road_corner = hash_pair(3000, 0);
        let road_end = hash_pair(3000, 2000);
        assert_eq!(
            import.road_network.route_by_time(
                road_start,
                road_end,
                crate::urban_simulation::RoadVehicleClass::Car
            ),
            Some(vec![road_start, road_corner, road_end])
        );
        assert!(import.diagnostics.pedestrian_edges > 0);
        assert_eq!(import.diagnostics.crossings_connected, 1);
        assert_eq!(import.diagnostics.bus_stops_connected, 2);
        assert_eq!(import.diagnostics.traffic_signals_linked, 2);
        assert_eq!(import.traffic_signals.len(), 1);
        assert!(import.traffic_signals[0].program.is_none());
        assert_eq!(import.bus_stops[0].name, "North Terminal");
        assert_eq!(import.diagnostics.buildings_without_authored_entrance, 1);
        assert!(import.building_access_suggestions["building:library"].is_some());
        let encoded = serde_json::to_string(&import.pedestrian_graph).unwrap();
        let decoded: PedestrianRouteGraph = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.nodes.len(), import.pedestrian_graph.nodes.len());
        let routine = DailyRoutineAsset {
            schema_version: 1,
            name: "commuter".into(),
            routine: DailyRoutine {
                stops: vec![RoutineStop {
                    start_minute: 540,
                    end_minute: 600,
                    destination_node: import
                        .pedestrian_graph
                        .nearest_node(Vec3::new(29.0, 0.0, 2.0), 5.0)
                        .unwrap(),
                    activity: RoutineActivity::RidingTransit,
                    dwell_minutes: 5,
                }],
            },
        };
        routine.validate(&import.pedestrian_graph).unwrap();
        let routine_ron = ron::to_string(&routine).unwrap();
        let reloaded: DailyRoutineAsset = ron::from_str(&routine_ron).unwrap();
        reloaded.validate(&import.pedestrian_graph).unwrap();
        let mut bad_routine = reloaded.clone();
        bad_routine.routine.stops[0].destination_node = u64::MAX;
        assert!(bad_routine.validate(&import.pedestrian_graph).is_err());
        let mut import = import;
        import
            .add_transit_route(TransitRouteInput {
                id: "route:fixture".into(),
                stop_feature_ids: vec!["node:stop-west".into(), "node:stop".into()],
                headway_s: 600.0,
                capacity: 40,
            })
            .unwrap();
        assert_eq!(import.diagnostics.bus_routes_added, 1);
        assert_eq!(import.bus_routes[0].route_nodes.len(), 2);
        assert!(import
            .add_transit_route(TransitRouteInput {
                id: "invalid".into(),
                stop_feature_ids: vec!["missing".into()],
                headway_s: 0.0,
                capacity: 0
            })
            .is_err());
        let mut simulation = UrbanSimulation::default();
        import.install_into(&mut simulation);
        assert_eq!(simulation.road_network.segments.len(), 4); // both directions across two connected roads
        assert_eq!(simulation.transit_stops.len(), 2);
        assert_eq!(simulation.transit_lines.len(), 1);
        let pedestrian = PedestrianAgent::new(1, Vec3::new(0.0, 0.0, 4.7), 1.2);
        let destination = simulation
            .graph
            .nearest_node(Vec3::new(29.0, 0.0, 2.0), 5.0)
            .unwrap();
        simulation.add_agent(pedestrian);
        simulation
            .set_routine(
                1,
                DailyRoutine {
                    stops: vec![RoutineStop {
                        start_minute: 540,
                        end_minute: 600,
                        destination_node: destination,
                        activity: RoutineActivity::RidingTransit,
                        dwell_minutes: 5,
                    }],
                },
            )
            .unwrap();
    }
}
