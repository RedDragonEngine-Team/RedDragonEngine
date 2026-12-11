//! Procedural Traffic Signage, Road Markings & Traffic Graph (`engine_world`).
//!
//! 100% game-agnostic, deterministic, and integrated with `UrbanWorldModel`.

use crate::urban_model::{UrbanRoadNode, UrbanTrafficSign};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadClass {
    Motorway,
    Primary,
    Secondary,
    Tertiary,
    Residential,
    Pedestrian,
    Tramway,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrafficSignKind {
    Stop,
    Yield,
    SpeedLimit(u16),
    OneWay,
    NoEntry,
    Crosswalk,
    BusLane,
    DisabledParking,
    PaidParkingBlue,
    TrafficLightPole,
    DirectionSign { target: String, distance_m: u32 },
    ExpresswayExit { exit_name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoadMarkingKind {
    CenterDashed,
    CenterSolid,
    CrosswalkZebra,
    StopLine,
    LaneArrow,
    TramTrack,
    BlueParkingZone,
    YellowBusLane,
    DisabledParkingBox,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoadMarking {
    pub road_id: u64,
    pub kind: RoadMarkingKind,
    pub start: [f32; 3],
    pub end: [f32; 3],
    pub width: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrafficLaneNode {
    pub id: u64,
    pub position: [f32; 3],
    pub speed_limit_kmh: u16,
    pub next_nodes: Vec<u64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrafficGraph {
    pub nodes: Vec<TrafficLaneNode>,
}

impl TrafficGraph {
    pub fn nearest_node(&self, pos: [f32; 3]) -> Option<&TrafficLaneNode> {
        self.nodes.iter().min_by(|a, b| {
            let da = (a.position[0] - pos[0]).powi(2) + (a.position[2] - pos[2]).powi(2);
            let db = (b.position[0] - pos[0]).powi(2) + (b.position[2] - pos[2]).powi(2);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
    }

    /// Shortest-path A* vehicle routing respecting directed lane edges.
    pub fn find_route(&self, start_id: u64, goal_id: u64) -> Option<Vec<u64>> {
        use std::cmp::Ordering;
        use std::collections::{BinaryHeap, HashMap};

        #[derive(Copy, Clone)]
        struct State {
            cost: f32,
            id: u64,
        }
        impl PartialEq for State {
            fn eq(&self, other: &Self) -> bool {
                self.id == other.id
            }
        }
        impl Eq for State {}
        impl Ord for State {
            fn cmp(&self, other: &Self) -> Ordering {
                other
                    .cost
                    .partial_cmp(&self.cost)
                    .unwrap_or(Ordering::Equal)
            }
        }
        impl PartialOrd for State {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        let by_id: HashMap<u64, &TrafficLaneNode> = self.nodes.iter().map(|n| (n.id, n)).collect();
        let goal_pos = by_id.get(&goal_id)?.position;
        let dist =
            |a: [f32; 3], b: [f32; 3]| ((a[0] - b[0]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();

        let mut open = BinaryHeap::new();
        let mut g_score: HashMap<u64, f32> = HashMap::new();
        let mut came_from: HashMap<u64, u64> = HashMap::new();
        g_score.insert(start_id, 0.0);
        open.push(State {
            cost: dist(by_id.get(&start_id)?.position, goal_pos),
            id: start_id,
        });

        while let Some(State { id, .. }) = open.pop() {
            if id == goal_id {
                let mut path = vec![id];
                let mut cur = id;
                while let Some(&prev) = came_from.get(&cur) {
                    path.push(prev);
                    cur = prev;
                }
                path.reverse();
                return Some(path);
            }
            let Some(node) = by_id.get(&id) else { continue };
            let cur_g = g_score.get(&id).copied().unwrap_or(f32::INFINITY);
            for &next_id in &node.next_nodes {
                let Some(next_node) = by_id.get(&next_id) else {
                    continue;
                };
                let tentative_g = cur_g + dist(node.position, next_node.position);
                if tentative_g < g_score.get(&next_id).copied().unwrap_or(f32::INFINITY) {
                    came_from.insert(next_id, id);
                    g_score.insert(next_id, tentative_g);
                    open.push(State {
                        cost: tentative_g + dist(next_node.position, goal_pos),
                        id: next_id,
                    });
                }
            }
        }
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicTransportStop {
    pub id: u64,
    pub name: String,
    pub position: [f32; 3],
    pub dwell_time_sec: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicTransportLine {
    pub id: String,
    pub vehicle_kind: String,
    pub headway_sec: f32,
    pub capacity: u32,
    pub stops: Vec<PublicTransportStop>,
}

/// Procedurally generates traffic signs and road markings for an `UrbanRoadNode`.
pub fn generate_signage_for_road(
    road: &UrbanRoadNode,
    next_sign_id: &mut u64,
) -> (Vec<UrbanTrafficSign>, Vec<RoadMarking>) {
    let mut signs = Vec::new();
    let mut markings = Vec::new();
    if road.points.len() < 2 {
        return (signs, markings);
    }

    let p0 = road.points[0];
    let p1 = road.points[1];
    let dx = p1[0] - p0[0];
    let dz = p1[2] - p0[2];
    let yaw = dx.atan2(dz);

    // Speed limit sign at road start
    *next_sign_id += 1;
    signs.push(UrbanTrafficSign {
        id: *next_sign_id,
        sign_kind: format!("SpeedLimit_{}", road.speed_limit_kmh),
        position: [p0[0] + 2.0, p0[1], p0[2]],
        yaw,
        road_id: Some(road.id),
        locked: false,
    });

    if road.one_way {
        *next_sign_id += 1;
        signs.push(UrbanTrafficSign {
            id: *next_sign_id,
            sign_kind: "OneWay".into(),
            position: [p0[0] - 2.0, p0[1], p0[2]],
            yaw,
            road_id: Some(road.id),
            locked: false,
        });
    }

    if road.has_markings {
        for win in road.points.windows(2) {
            markings.push(RoadMarking {
                road_id: road.id,
                kind: if road.lanes >= 2 {
                    RoadMarkingKind::CenterDashed
                } else {
                    RoadMarkingKind::CenterSolid
                },
                start: win[0],
                end: win[1],
                width: 0.15,
            });
        }
        // Stop line + crosswalk at road end
        let last = road.points[road.points.len() - 1];
        markings.push(RoadMarking {
            road_id: road.id,
            kind: RoadMarkingKind::StopLine,
            start: [last[0] - road.width * 0.4, last[1], last[2]],
            end: [last[0] + road.width * 0.4, last[1], last[2]],
            width: 0.4,
        });
        markings.push(RoadMarking {
            road_id: road.id,
            kind: RoadMarkingKind::CrosswalkZebra,
            start: [last[0] - road.width * 0.45, last[1], last[2] + 1.2],
            end: [last[0] + road.width * 0.45, last[1], last[2] + 1.2],
            width: 2.5,
        });
        // Paid blue parking zone along residential/secondary roads
        if road.width >= 7.0 {
            markings.push(RoadMarking {
                road_id: road.id,
                kind: RoadMarkingKind::BlueParkingZone,
                start: [p0[0] + road.width * 0.42, p0[1], p0[2] + 4.0],
                end: [p0[0] + road.width * 0.42, p0[1], p0[2] + 14.0],
                width: 2.0,
            });
            *next_sign_id += 1;
            signs.push(UrbanTrafficSign {
                id: *next_sign_id,
                sign_kind: "PaidParkingBlue".into(),
                position: [p0[0] + road.width * 0.48, p0[1], p0[2] + 4.0],
                yaw,
                road_id: Some(road.id),
                locked: false,
            });
        }
        // Stop / Yield sign at road end
        *next_sign_id += 1;
        signs.push(UrbanTrafficSign {
            id: *next_sign_id,
            sign_kind: if road.lanes >= 2 {
                "Stop".into()
            } else {
                "Yield".into()
            },
            position: [last[0] + 2.0, last[1], last[2]],
            yaw,
            road_id: Some(road.id),
            locked: false,
        });
    }

    (signs, markings)
}

/// Explicit provenance of every road sign / rule (never presenting procedural signs as official data).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SignProvenance {
    RealOsm,
    DerivedFromRule,
    ProceduralPlausible,
    ManualEditor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedOsmSign {
    pub kind: TrafficSignKind,
    pub provenance: SignProvenance,
    pub raw_code: String,
}

/// Parses OpenStreetMap tags (`traffic_sign`, `highway=*`, `maxspeed`, `oneway`, `parking:*`,
/// `junction=roundabout`, `busway`, `cycleway`) including Italian national codes (`IT:*`)
/// while strictly separating physically documented signs (`RealOsm`) from rule-derived signs (`DerivedFromRule`).
pub fn parse_osm_traffic_sign_tags(tags: &[(&str, &str)]) -> Vec<ParsedOsmSign> {
    let mut out = Vec::new();
    for &(k, v) in tags {
        match (k, v) {
            ("traffic_sign" | "traffic_sign:forward" | "traffic_sign:backward", raw) => {
                for tok in raw.split(&[';', ','][..]).map(str::trim) {
                    let up = tok.to_ascii_uppercase();
                    if up.contains("IT:B6") || up == "STOP" {
                        out.push(ParsedOsmSign {
                            kind: TrafficSignKind::Stop,
                            provenance: SignProvenance::RealOsm,
                            raw_code: tok.into(),
                        });
                    } else if up.contains("IT:B5") || up.contains("GIVE_WAY") {
                        out.push(ParsedOsmSign {
                            kind: TrafficSignKind::Yield,
                            provenance: SignProvenance::RealOsm,
                            raw_code: tok.into(),
                        });
                    } else if up.contains("IT:C2") || up.contains("NO_ENTRY") {
                        out.push(ParsedOsmSign {
                            kind: TrafficSignKind::NoEntry,
                            provenance: SignProvenance::RealOsm,
                            raw_code: tok.into(),
                        });
                    } else if up.contains("MAXSPEED") || up.contains("IT:C14") {
                        let digits: String = tok.chars().filter(|c| c.is_ascii_digit()).collect();
                        let lim = digits.parse::<u16>().unwrap_or(50).clamp(10, 130);
                        out.push(ParsedOsmSign {
                            kind: TrafficSignKind::SpeedLimit(lim),
                            provenance: SignProvenance::RealOsm,
                            raw_code: tok.into(),
                        });
                    } else if up.contains("IT:E1") || up.contains("PARKING") {
                        out.push(ParsedOsmSign {
                            kind: TrafficSignKind::PaidParkingBlue,
                            provenance: SignProvenance::RealOsm,
                            raw_code: tok.into(),
                        });
                    }
                }
            }
            ("highway", "stop") => out.push(ParsedOsmSign {
                kind: TrafficSignKind::Stop,
                provenance: SignProvenance::RealOsm,
                raw_code: "highway=stop".into(),
            }),
            ("highway", "give_way") => out.push(ParsedOsmSign {
                kind: TrafficSignKind::Yield,
                provenance: SignProvenance::RealOsm,
                raw_code: "highway=give_way".into(),
            }),
            ("highway", "crossing") => out.push(ParsedOsmSign {
                kind: TrafficSignKind::Crosswalk,
                provenance: SignProvenance::RealOsm,
                raw_code: "highway=crossing".into(),
            }),
            ("highway", "traffic_signals") => out.push(ParsedOsmSign {
                kind: TrafficSignKind::TrafficLightPole,
                provenance: SignProvenance::RealOsm,
                raw_code: "highway=traffic_signals".into(),
            }),
            ("maxspeed", spd) => {
                if let Ok(lim) = spd.trim().parse::<u16>() {
                    out.push(ParsedOsmSign {
                        kind: TrafficSignKind::SpeedLimit(lim),
                        provenance: SignProvenance::DerivedFromRule,
                        raw_code: format!("maxspeed={}", lim),
                    });
                }
            }
            ("oneway", "yes" | "1" | "true") => out.push(ParsedOsmSign {
                kind: TrafficSignKind::OneWay,
                provenance: SignProvenance::DerivedFromRule,
                raw_code: "oneway=yes".into(),
            }),
            ("busway" | "bus:lanes", _) => out.push(ParsedOsmSign {
                kind: TrafficSignKind::BusLane,
                provenance: SignProvenance::DerivedFromRule,
                raw_code: format!("{}={}", k, v),
            }),
            (pk, pv)
                if pk.starts_with("parking:") && (pv.contains("fee") || pv.contains("ticket")) =>
            {
                out.push(ParsedOsmSign {
                    kind: TrafficSignKind::PaidParkingBlue,
                    provenance: SignProvenance::DerivedFromRule,
                    raw_code: format!("{}={}", pk, pv),
                });
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_osm_italian_sign_codes_and_provenance() {
        let parsed = parse_osm_traffic_sign_tags(&[
            ("traffic_sign", "IT:B6;IT:C14[30]"),
            ("oneway", "yes"),
            ("parking:both:fee", "ticket"),
            ("highway", "crossing"),
        ]);
        assert_eq!(parsed.len(), 5);
        assert_eq!(parsed[0].kind, TrafficSignKind::Stop);
        assert_eq!(parsed[0].provenance, SignProvenance::RealOsm);
        assert_eq!(parsed[2].kind, TrafficSignKind::OneWay);
        assert_eq!(parsed[2].provenance, SignProvenance::DerivedFromRule);
        assert_eq!(parsed[3].kind, TrafficSignKind::PaidParkingBlue);
        assert_eq!(parsed[4].kind, TrafficSignKind::Crosswalk);
        assert_eq!(parsed[4].provenance, SignProvenance::RealOsm);
    }

    #[test]
    fn test_generate_signage_for_road() {
        let road = UrbanRoadNode {
            id: 1,
            name: "Main_Ave".into(),
            points: vec![[0.0, 0.0, 0.0], [0.0, 0.0, 50.0]],
            width: 8.0,
            lanes: 2,
            speed_limit_kmh: 50,
            one_way: true,
            has_sidewalks: true,
            has_markings: true,
            locked: false,
        };
        let mut next_id = 100;
        let (signs, markings) = generate_signage_for_road(&road, &mut next_id);
        assert_eq!(signs.len(), 4);
        assert_eq!(markings.len(), 4);
    }

    #[test]
    fn test_traffic_graph_astar_routing() {
        let graph = TrafficGraph {
            nodes: vec![
                TrafficLaneNode {
                    id: 1,
                    position: [0.0, 0.0, 0.0],
                    speed_limit_kmh: 50,
                    next_nodes: vec![2],
                },
                TrafficLaneNode {
                    id: 2,
                    position: [0.0, 0.0, 50.0],
                    speed_limit_kmh: 50,
                    next_nodes: vec![3],
                },
                TrafficLaneNode {
                    id: 3,
                    position: [50.0, 0.0, 50.0],
                    speed_limit_kmh: 50,
                    next_nodes: vec![],
                },
            ],
        };
        let path = graph.find_route(1, 3).unwrap();
        assert_eq!(path, vec![1, 2, 3]);
        assert!(
            graph.find_route(3, 1).is_none(),
            "One-way edges must be respected"
        );
    }
}
