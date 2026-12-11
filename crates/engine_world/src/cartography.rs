//! Universal Cartographic Map Data, Multi-Layer 2D Vector Loader & Local Reverse Geocoding
//! (`engine_world::cartography`).
//!
//! 100% city-agnostic, deterministic, and decoupled from game-specific projects:
//! - Unified 2D vector representation (`CartographicMapData`) derived from GIS/OSM/GTFS/Volumetric tiles
//!   plus runtime ECS world buildings (single source of truth!).
//! - Pre-triangulated concave building footprints via `earcutr` + AABB spatial culling so L/U/courtyard
//!   buildings never glitch or disappear on minimaps or full-city maps.
//! - Clear separation between full-city 2D vector extent and active 3D playable/loaded bounds.
//! - Local offline Reverse Geocoding (`GeographicLocationQuery`) with point-in-polygon district/piazza
//!   lookup, road-segment distance with intersection hysteresis, nearest civic number, and nearest POI.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::gis_fusion::GeoOriginMetric;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RoadClass {
    Motorway,
    Primary,
    Secondary,
    Tertiary,
    Residential,
    Pedestrian,
    Service,
    Railway,
}

impl RoadClass {
    pub fn from_osm_tags(highway: Option<&str>, railway: Option<&str>) -> Option<Self> {
        if railway.is_some() {
            return Some(Self::Railway);
        }
        let hw = highway?;
        Some(match hw {
            "motorway" | "motorway_link" | "trunk" | "trunk_link" => Self::Motorway,
            "primary" | "primary_link" => Self::Primary,
            "secondary" | "secondary_link" => Self::Secondary,
            "tertiary" | "tertiary_link" => Self::Tertiary,
            "pedestrian" | "footway" | "living_street" | "steps" | "path" => Self::Pedestrian,
            "service" | "track" => Self::Service,
            _ => Self::Residential,
        })
    }

    pub fn default_width_m(self) -> f32 {
        match self {
            Self::Motorway => 13.0,
            Self::Primary => 10.5,
            Self::Secondary => 8.5,
            Self::Tertiary => 7.0,
            Self::Residential => 6.0,
            Self::Pedestrian => 4.2,
            Self::Service => 3.8,
            Self::Railway => 4.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AreaKind {
    Piazza,
    Park,
    Water,
    District,
    PlayableZone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MapPoiKind {
    TransitStop,
    TrainStation,
    Landmark,
    Shop,
    Food,
    Health,
    Parking,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CartographicBuilding {
    pub id: String,
    pub polygon_xz: Vec<[f32; 2]>,
    /// Pre-triangulated indices into `polygon_xz` (via `earcutr`) for glitch-free concave rendering!
    pub tri_indices: Vec<u32>,
    pub bbox_min: [f32; 2],
    pub bbox_max: [f32; 2],
    pub centroid_xz: [f32; 2],
    pub height_m: f32,
    pub street: Option<String>,
    pub house_number: Option<String>,
    pub is_playable_3d: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CartographicRoad {
    pub name: String,
    pub class: RoadClass,
    pub width_m: f32,
    pub surface: Option<String>,
    pub points_xz: Vec<[f32; 2]>,
    pub bbox_min: [f32; 2],
    pub bbox_max: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CartographicArea {
    pub name: String,
    pub circoscrizione: Option<String>,
    pub kind: AreaKind,
    pub polygon_xz: Vec<[f32; 2]>,
    pub bbox_min: [f32; 2],
    pub bbox_max: [f32; 2],
    pub centroid_xz: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CartographicPoi {
    pub name: String,
    pub kind: MapPoiKind,
    pub xz: [f32; 2],
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CartographicAddress {
    pub street: String,
    pub house_number: String,
    pub xz: [f32; 2],
}

/// Complete unified 2D vector map data used identically by Minimap, Full-Screen Map, and Reverse Geocoding.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CartographicMapData {
    pub city_name: String,
    pub origin_wgs84: [f64; 2],
    pub playable_center_xz: [f32; 2],
    pub playable_radius_m: f32,
    pub world_bbox_min: [f32; 2],
    pub world_bbox_max: [f32; 2],
    pub buildings: Vec<CartographicBuilding>,
    pub roads: Vec<CartographicRoad>,
    pub areas: Vec<CartographicArea>,
    pub pois: Vec<CartographicPoi>,
    pub addresses: Vec<CartographicAddress>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GeographicLocation {
    pub city: String,
    pub district: String,
    pub circoscrizione: String,
    pub street: String,
    pub piazza: Option<String>,
    pub nearest_house_number: Option<String>,
    pub nearest_poi: Option<String>,
    pub nearest_poi_dist_m: f32,
    pub wgs84_lat_lon: [f64; 2],
    pub local_xz: [f32; 2],
    pub inside_playable_area: bool,
    pub street_distance_m: f32,
}

/// Stateful reverse-geocoding query with intersection hysteresis so street names never flicker.
#[derive(Debug, Clone, Default)]
pub struct GeographicLocationQuery {
    pub last_street: Option<String>,
    pub last_district: Option<String>,
    pub hysteresis_margin_m: f32,
}

impl GeographicLocationQuery {
    pub fn new(hysteresis_margin_m: f32) -> Self {
        Self {
            last_street: None,
            last_district: None,
            hysteresis_margin_m: hysteresis_margin_m.max(1.5),
        }
    }

    pub fn query_at(&mut self, map: &CartographicMapData, xz: [f32; 2]) -> GeographicLocation {
        let origin = GeoOriginMetric::new(map.origin_wgs84[0], map.origin_wgs84[1], 0.0);
        let (lat, lon) = origin.local_xz_to_wgs84(xz);

        // 1. Point-in-polygon for Piazza / District
        let mut piazza: Option<String> = None;
        let mut district: Option<String> = None;
        let mut circoscrizione: Option<String> = None;

        for a in &map.areas {
            if xz[0] < a.bbox_min[0]
                || xz[0] > a.bbox_max[0]
                || xz[1] < a.bbox_min[1]
                || xz[1] > a.bbox_max[1]
            {
                continue;
            }
            if point_in_polygon(xz, &a.polygon_xz) {
                match a.kind {
                    AreaKind::Piazza if piazza.is_none() => piazza = Some(a.name.clone()),
                    AreaKind::District if district.is_none() => {
                        district = Some(a.name.clone());
                        circoscrizione = a.circoscrizione.clone();
                    }
                    _ => {}
                }
            }
        }

        // Fallback to nearest named district centroid if outside explicit polygon
        if district.is_none() {
            let mut best_d = f32::MAX;
            for a in map.areas.iter().filter(|a| a.kind == AreaKind::District) {
                let d = (xz[0] - a.centroid_xz[0]).hypot(xz[1] - a.centroid_xz[1]);
                if d < best_d {
                    best_d = d;
                    district = Some(a.name.clone());
                    circoscrizione = a.circoscrizione.clone();
                }
            }
        }

        // 2. Nearest named street segment with intersection hysteresis
        let mut best_street: Option<(String, f32)> = None;
        let mut prev_street_dist: Option<f32> = None;
        for r in &map.roads {
            if r.name.is_empty() || r.class == RoadClass::Railway {
                continue;
            }
            if xz[0] < r.bbox_min[0] - 45.0
                || xz[0] > r.bbox_max[0] + 45.0
                || xz[1] < r.bbox_min[1] - 45.0
                || xz[1] > r.bbox_max[1] + 45.0
            {
                continue;
            }
            let d = dist_to_polyline(xz, &r.points_xz);
            if self.last_street.as_deref() == Some(r.name.as_str()) {
                prev_street_dist = Some(prev_street_dist.map_or(d, |cur| cur.min(d)));
            }
            if best_street.as_ref().map_or(true, |(_, bd)| d < *bd) {
                best_street = Some((r.name.clone(), d));
            }
        }

        let (chosen_street, chosen_dist) =
            match (best_street, self.last_street.as_ref(), prev_street_dist) {
                (Some((b_name, b_dist)), Some(prev_name), Some(p_dist)) if b_name != *prev_name => {
                    // Only switch at intersections if the new street is genuinely closer by hysteresis margin
                    if p_dist <= 26.0 && b_dist + self.hysteresis_margin_m > p_dist {
                        (prev_name.clone(), p_dist)
                    } else {
                        (b_name, b_dist)
                    }
                }
                (Some((b_name, b_dist)), _, _) => (b_name, b_dist),
                (None, Some(prev_name), _) => (prev_name.clone(), 999.0),
                (None, None, _) => (
                    piazza.clone().unwrap_or_else(|| "Area Urbana".to_string()),
                    999.0,
                ),
            };
        self.last_street = Some(chosen_street.clone());
        if let Some(ref d) = district {
            self.last_district = Some(d.clone());
        }

        // 3. Nearest reliable civic number (within 35 m)
        let mut nearest_num: Option<String> = None;
        let mut best_addr_d = 35.0_f32;
        for addr in &map.addresses {
            let d = (xz[0] - addr.xz[0]).hypot(xz[1] - addr.xz[1]);
            if d < best_addr_d {
                best_addr_d = d;
                nearest_num = Some(format!("n. {}", addr.house_number));
            }
        }

        // 4. Nearest POI
        let mut nearest_poi: Option<String> = None;
        let mut best_poi_d = f32::MAX;
        for p in &map.pois {
            let d = (xz[0] - p.xz[0]).hypot(xz[1] - p.xz[1]);
            if d < best_poi_d {
                best_poi_d = d;
                nearest_poi = Some(p.name.clone());
            }
        }

        let dist_play =
            (xz[0] - map.playable_center_xz[0]).hypot(xz[1] - map.playable_center_xz[1]);
        GeographicLocation {
            city: if map.city_name.is_empty() {
                "Area Urbana".into()
            } else {
                map.city_name.clone()
            },
            district: district.unwrap_or_else(|| "Centro Urbano".into()),
            circoscrizione: circoscrizione.unwrap_or_default(),
            street: if let Some(ref pz) = piazza {
                if chosen_dist > 14.0 {
                    pz.clone()
                } else {
                    chosen_street
                }
            } else {
                chosen_street
            },
            piazza,
            nearest_house_number: nearest_num,
            nearest_poi,
            nearest_poi_dist_m: if best_poi_d < 10_000.0 {
                best_poi_d
            } else {
                0.0
            },
            wgs84_lat_lon: [lat, lon],
            local_xz: xz,
            inside_playable_area: dist_play <= map.playable_radius_m,
            street_distance_m: chosen_dist,
        }
    }
}

impl CartographicMapData {
    pub fn recompute_bounds(&mut self) {
        let (mut min_x, mut min_z) = (f32::MAX, f32::MAX);
        let (mut max_x, mut max_z) = (f32::MIN, f32::MIN);
        for b in &self.buildings {
            min_x = min_x.min(b.bbox_min[0]);
            min_z = min_z.min(b.bbox_min[1]);
            max_x = max_x.max(b.bbox_max[0]);
            max_z = max_z.max(b.bbox_max[1]);
        }
        for r in &self.roads {
            min_x = min_x.min(r.bbox_min[0]);
            min_z = min_z.min(r.bbox_min[1]);
            max_x = max_x.max(r.bbox_max[0]);
            max_z = max_z.max(r.bbox_max[1]);
        }
        if min_x <= max_x {
            self.world_bbox_min = [min_x, min_z];
            self.world_bbox_max = [max_x, max_z];
        } else {
            self.world_bbox_min = [-250.0, -250.0];
            self.world_bbox_max = [250.0, 250.0];
        }
    }

    /// Registers a building footprint (from streamed tiles, GIS, or manual ECS entities),
    /// automatically pre-triangulating concave polygons with `earcutr`!
    pub fn add_building_polygon(
        &mut self,
        id: String,
        mut poly: Vec<[f32; 2]>,
        height_m: f32,
        street: Option<String>,
        house_number: Option<String>,
        is_playable_3d: bool,
    ) {
        if poly.len() < 3 {
            return;
        }
        // Remove closing duplicate vertex if present
        if poly.len() >= 4 {
            let f = poly[0];
            let l = *poly.last().unwrap();
            if (f[0] - l[0]).hypot(f[1] - l[1]) < 0.05 {
                poly.pop();
            }
        }
        if poly.len() < 3 {
            return;
        }
        let (mut min_x, mut min_z) = (f32::MAX, f32::MAX);
        let (mut max_x, mut max_z) = (f32::MIN, f32::MIN);
        let (mut cx, mut cz) = (0.0f32, 0.0f32);
        let mut flat = Vec::with_capacity(poly.len() * 2);
        for p in &poly {
            min_x = min_x.min(p[0]);
            min_z = min_z.min(p[1]);
            max_x = max_x.max(p[0]);
            max_z = max_z.max(p[1]);
            cx += p[0];
            cz += p[1];
            flat.push(p[0] as f64);
            flat.push(p[1] as f64);
        }
        let n = poly.len() as f32;
        let tri_indices = earcutr::earcut(&flat, &[], 2)
            .unwrap_or_default()
            .into_iter()
            .map(|i| i as u32)
            .collect();
        self.buildings.push(CartographicBuilding {
            id,
            polygon_xz: poly,
            tri_indices,
            bbox_min: [min_x, min_z],
            bbox_max: [max_x, max_z],
            centroid_xz: [cx / n, cz / n],
            height_m,
            street,
            house_number,
            is_playable_3d,
        });
    }

    /// Replaces or supplements 3D-active building footprints from `urban_tile_importer`
    /// while preserving full-city vector buildings outside the active streaming radius.
    pub fn sync_streamed_3d_district(
        &mut self,
        footprints_2d: &[Vec<[f32; 2]>],
        road_segments_2d: &[([f32; 2], [f32; 2])],
        viewer_xz: [f32; 2],
        playable_radius_m: f32,
    ) {
        self.playable_center_xz = viewer_xz;
        self.playable_radius_m = playable_radius_m;

        // Remove previous streamed-only placeholders and re-insert exact active 3D footprints
        self.buildings.retain(|b| !b.id.starts_with("stream3d_"));
        let mut existing_centroids: Vec<[f32; 2]> =
            self.buildings.iter().map(|b| b.centroid_xz).collect();

        for (idx, fp) in footprints_2d.iter().enumerate() {
            if fp.len() < 3 {
                continue;
            }
            let (mut cx, mut cz) = (0.0f32, 0.0f32);
            for p in fp {
                cx += p[0];
                cz += p[1];
            }
            cx /= fp.len() as f32;
            cz /= fp.len() as f32;

            // Mark matching OSM vector building as playable_3d, or add if missing (e.g. LiDAR-only building!)
            let mut matched = false;
            for b in &mut self.buildings {
                if (b.centroid_xz[0] - cx).hypot(b.centroid_xz[1] - cz) < 5.5 {
                    b.is_playable_3d = true;
                    matched = true;
                    break;
                }
            }
            if !matched {
                existing_centroids.push([cx, cz]);
                self.add_building_polygon(
                    format!("stream3d_{}", idx),
                    fp.clone(),
                    12.0,
                    None,
                    None,
                    true,
                );
            }
        }

        // Add any streamed-only roads not yet present
        if self.roads.is_empty() {
            for (i, &(a, b)) in road_segments_2d.iter().enumerate() {
                self.roads.push(CartographicRoad {
                    name: format!("Strada {}", i + 1),
                    class: RoadClass::Residential,
                    width_m: 6.0,
                    surface: None,
                    points_xz: vec![a, b],
                    bbox_min: [a[0].min(b[0]), a[1].min(b[1])],
                    bbox_max: [a[0].max(b[0]), a[1].max(b[1])],
                });
            }
        }
        self.recompute_bounds();
    }

    /// Loads full-city 2D vector cartography generically from any project's `gis_sources/` directory
    /// (all OSM `*.json` files in `gis_sources/` and its subdirectories, plus any GTFS `stops.txt` & `districts.json`).
    pub fn load_from_project_gis(
        city_name: &str,
        origin_wgs84: [f64; 2],
        data_dir: &Path,
        playable_radius_m: f32,
    ) -> Self {
        let mut map = Self {
            city_name: city_name.to_string(),
            origin_wgs84,
            playable_center_xz: [0.0, 0.0],
            playable_radius_m,
            ..Default::default()
        };
        let origin = GeoOriginMetric::new(origin_wgs84[0], origin_wgs84[1], 0.0);

        let mut osm_files = Vec::new();
        let mut gtfs_stops_files = Vec::new();
        let gis_root = data_dir.join("gis_sources");
        if let Ok(entries) = std::fs::read_dir(&gis_root) {
            for e in entries.flatten() {
                let p = e.path();
                if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("json") {
                    osm_files.push(p);
                } else if p.is_dir() {
                    if let Ok(sub) = std::fs::read_dir(&p) {
                        for se in sub.flatten() {
                            let sp = se.path();
                            if sp.is_file() {
                                if sp.extension().and_then(|s| s.to_str()) == Some("json") {
                                    osm_files.push(sp);
                                } else if sp.file_name().and_then(|s| s.to_str())
                                    == Some("stops.txt")
                                {
                                    gtfs_stops_files.push(sp);
                                }
                            }
                        }
                    }
                }
            }
        }

        let mut seen_ways: HashSet<u64> = HashSet::new();
        let mut seen_nodes: HashSet<u64> = HashSet::new();

        for path in osm_files {
            let Ok(txt) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) else {
                continue;
            };
            let Some(elems) = v["elements"].as_array() else {
                continue;
            };

            let mut node_coords: HashMap<u64, [f32; 2]> = HashMap::new();
            for el in elems {
                if el["type"].as_str() == Some("node") {
                    if let (Some(id), Some(lat), Some(lon)) =
                        (el["id"].as_u64(), el["lat"].as_f64(), el["lon"].as_f64())
                    {
                        let xz = origin.wgs84_to_local_xz(lat, lon);
                        node_coords.insert(id, xz);
                        if !seen_nodes.insert(id) {
                            continue;
                        }
                        let tags = &el["tags"];
                        if let (Some(street), Some(num)) = (
                            tags["addr:street"].as_str(),
                            tags["addr:housenumber"].as_str(),
                        ) {
                            map.addresses.push(CartographicAddress {
                                street: street.to_string(),
                                house_number: num.to_string(),
                                xz,
                            });
                        }
                        if let Some(name) = tags["name"].as_str() {
                            let kind = if tags["highway"].as_str() == Some("bus_stop")
                                || tags["public_transport"].is_string()
                            {
                                Some(MapPoiKind::TransitStop)
                            } else if tags["railway"].as_str() == Some("station") {
                                Some(MapPoiKind::TrainStation)
                            } else if tags["amenity"].as_str() == Some("pharmacy")
                                || tags["amenity"].as_str() == Some("hospital")
                            {
                                Some(MapPoiKind::Health)
                            } else if tags["amenity"].as_str() == Some("parking") {
                                Some(MapPoiKind::Parking)
                            } else if tags["tourism"].is_string() || tags["historic"].is_string() {
                                Some(MapPoiKind::Landmark)
                            } else if tags["amenity"].is_string() {
                                Some(MapPoiKind::Food)
                            } else if tags["shop"].is_string() {
                                Some(MapPoiKind::Shop)
                            } else {
                                None
                            };
                            if let Some(k) = kind {
                                map.pois.push(CartographicPoi {
                                    name: name.to_string(),
                                    kind: k,
                                    xz,
                                    category: tags["amenity"]
                                        .as_str()
                                        .or(tags["shop"].as_str())
                                        .unwrap_or("poi")
                                        .to_string(),
                                });
                            }
                        }
                    }
                }
            }

            for el in elems {
                if el["type"].as_str() != Some("way") {
                    continue;
                }
                let Some(id) = el["id"].as_u64() else {
                    continue;
                };
                if !seen_ways.insert(id) {
                    continue;
                }
                let Some(nodes_arr) = el["nodes"].as_array() else {
                    continue;
                };
                let pts: Vec<[f32; 2]> = nodes_arr
                    .iter()
                    .filter_map(|n| n.as_u64().and_then(|nid| node_coords.get(&nid).copied()))
                    .collect();
                if pts.len() < 2 {
                    continue;
                }
                let tags = &el["tags"];

                if tags["building"].is_string() && pts.len() >= 3 {
                    let h = tags["height"]
                        .as_str()
                        .and_then(|s| s.trim_end_matches('m').trim().parse::<f32>().ok())
                        .or_else(|| {
                            tags["building:levels"]
                                .as_str()
                                .and_then(|s| s.parse::<f32>().ok())
                                .map(|lv| lv * 3.4)
                        })
                        .unwrap_or(12.0);
                    let st = tags["addr:street"].as_str().map(str::to_string);
                    let hn = tags["addr:housenumber"].as_str().map(str::to_string);
                    let d = (pts[0][0]).hypot(pts[0][1]);
                    map.add_building_polygon(
                        format!("osm_{}", id),
                        pts,
                        h,
                        st,
                        hn,
                        d <= playable_radius_m,
                    );
                    continue;
                }

                if let Some(cls) =
                    RoadClass::from_osm_tags(tags["highway"].as_str(), tags["railway"].as_str())
                {
                    let name = tags["name"].as_str().unwrap_or("").to_string();
                    let width_m = tags["width"]
                        .as_str()
                        .and_then(|s| s.trim_end_matches('m').trim().parse::<f32>().ok())
                        .unwrap_or_else(|| cls.default_width_m());
                    let surface = tags["surface"].as_str().map(str::to_string);
                    let (mut min_x, mut min_z) = (f32::MAX, f32::MAX);
                    let (mut max_x, mut max_z) = (f32::MIN, f32::MIN);
                    for p in &pts {
                        min_x = min_x.min(p[0]);
                        min_z = min_z.min(p[1]);
                        max_x = max_x.max(p[0]);
                        max_z = max_z.max(p[1]);
                    }
                    // Named pedestrian squares -> register as Piazza area as well!
                    let is_area = tags["area"].as_str() == Some("yes")
                        || (name.to_lowercase().contains("piazza") && pts.len() >= 4);
                    if is_area && !name.is_empty() && pts.len() >= 3 {
                        let (mut cx, mut cz) = (0.0f32, 0.0f32);
                        for p in &pts {
                            cx += p[0];
                            cz += p[1];
                        }
                        map.areas.push(CartographicArea {
                            name: name.clone(),
                            circoscrizione: None,
                            kind: AreaKind::Piazza,
                            polygon_xz: pts.clone(),
                            bbox_min: [min_x, min_z],
                            bbox_max: [max_x, max_z],
                            centroid_xz: [cx / pts.len() as f32, cz / pts.len() as f32],
                        });
                    }
                    map.roads.push(CartographicRoad {
                        name,
                        class: cls,
                        width_m,
                        surface,
                        points_xz: pts,
                        bbox_min: [min_x, min_z],
                        bbox_max: [max_x, max_z],
                    });
                    continue;
                }

                // Parks / Water / Piazza areas
                let area_kind =
                    if tags["natural"].as_str() == Some("water") || tags["waterway"].is_string() {
                        Some(AreaKind::Water)
                    } else if tags["leisure"].as_str() == Some("park")
                        || tags["leisure"].as_str() == Some("garden")
                        || tags["landuse"].as_str() == Some("grass")
                    {
                        Some(AreaKind::Park)
                    } else if tags["place"].as_str() == Some("square") {
                        Some(AreaKind::Piazza)
                    } else {
                        None
                    };
                if let Some(kind) = area_kind {
                    if pts.len() >= 3 {
                        let (mut min_x, mut min_z) = (f32::MAX, f32::MAX);
                        let (mut max_x, mut max_z) = (f32::MIN, f32::MIN);
                        let (mut cx, mut cz) = (0.0f32, 0.0f32);
                        for p in &pts {
                            min_x = min_x.min(p[0]);
                            min_z = min_z.min(p[1]);
                            max_x = max_x.max(p[0]);
                            max_z = max_z.max(p[1]);
                            cx += p[0];
                            cz += p[1];
                        }
                        map.areas.push(CartographicArea {
                            name: tags["name"].as_str().unwrap_or("").to_string(),
                            circoscrizione: None,
                            kind,
                            polygon_xz: pts,
                            bbox_min: [min_x, min_z],
                            bbox_max: [max_x, max_z],
                            centroid_xz: [
                                cx / nodes_arr.len().max(1) as f32,
                                cz / nodes_arr.len().max(1) as f32,
                            ],
                        });
                    }
                }
            }
        }

        // Load GTFS transit stops from any discovered `stops.txt`
        for gtfs_stops in gtfs_stops_files {
            if let Ok(csv) = std::fs::read_to_string(&gtfs_stops) {
                let mut lines = csv.lines();
                if let Some(hdr) = lines.next() {
                    let cols: Vec<&str> =
                        hdr.split(',').map(|s| s.trim_matches('"').trim()).collect();
                    let i_name = cols.iter().position(|&c| c == "stop_name");
                    let i_lat = cols.iter().position(|&c| c == "stop_lat");
                    let i_lon = cols.iter().position(|&c| c == "stop_lon");
                    if let (Some(inm), Some(ila), Some(ilo)) = (i_name, i_lat, i_lon) {
                        for line in lines {
                            let fields: Vec<&str> = line
                                .split(',')
                                .map(|s| s.trim_matches('"').trim())
                                .collect();
                            if let (Some(&nm), Ok(lat), Ok(lon)) = (
                                fields.get(inm),
                                fields.get(ila).unwrap_or(&"").parse::<f64>(),
                                fields.get(ilo).unwrap_or(&"").parse::<f64>(),
                            ) {
                                let xz = origin.wgs84_to_local_xz(lat, lon);
                                if xz[0].hypot(xz[1]) < 6500.0 {
                                    map.pois.push(CartographicPoi {
                                        name: nm.to_string(),
                                        kind: MapPoiKind::TransitStop,
                                        xz,
                                        category: "Transit".into(),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }

        // Optional project-defined district polygons (`districts.json`)
        let districts_json = data_dir.join("districts.json");
        if let Ok(txt) = std::fs::read_to_string(&districts_json) {
            if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(&txt) {
                for d in arr {
                    let name = d["name"].as_str().unwrap_or("Quartiere").to_string();
                    let circ = d["circoscrizione"].as_str().map(str::to_string);
                    if let (Some(lat), Some(lon), Some(rad_m)) =
                        (d["lat"].as_f64(), d["lon"].as_f64(), d["radius_m"].as_f64())
                    {
                        let c = origin.wgs84_to_local_xz(lat, lon);
                        let r = rad_m as f32;
                        let poly = vec![
                            [c[0] - r, c[1] - r],
                            [c[0] + r, c[1] - r],
                            [c[0] + r, c[1] + r],
                            [c[0] - r, c[1] + r],
                        ];
                        map.areas.push(CartographicArea {
                            name,
                            circoscrizione: circ,
                            kind: AreaKind::District,
                            polygon_xz: poly,
                            bbox_min: [c[0] - r, c[1] - r],
                            bbox_max: [c[0] + r, c[1] + r],
                            centroid_xz: c,
                        });
                    }
                }
            }
        }

        map.recompute_bounds();
        map
    }
}

pub fn point_in_polygon(p: [f32; 2], poly: &[[f32; 2]]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let pi = poly[i];
        let pj = poly[j];
        let intersect = ((pi[1] > p[1]) != (pj[1] > p[1]))
            && (p[0]
                < (pj[0] - pi[0]) * (p[1] - pi[1])
                    / ((pj[1] - pi[1]).abs().max(1e-6) * (pj[1] - pi[1]).signum())
                    + pi[0]);
        if intersect {
            inside = !inside;
        }
        j = i;
    }
    inside
}

pub fn dist_to_polyline(p: [f32; 2], pts: &[[f32; 2]]) -> f32 {
    let mut best = f32::MAX;
    for win in pts.windows(2) {
        let a = win[0];
        let b = win[1];
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let l2 = dx * dx + dz * dz;
        let d = if l2 < 1e-6 {
            (p[0] - a[0]).hypot(p[1] - a[1])
        } else {
            let t = (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0);
            let px = a[0] + t * dx;
            let pz = a[1] + t * dz;
            (p[0] - px).hypot(p[1] - pz)
        };
        if d < best {
            best = d;
        }
    }
    best
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CartographySearchResult {
    pub kind: String, // "Street" | "POI" | "District"
    pub name: String,
    pub xz: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpsRoute {
    pub waypoints_xz: Vec<[f32; 2]>,
    pub street_names: Vec<String>,
    pub total_distance_m: f32,
}

impl CartographicMapData {
    /// Instant case-insensitive search across streets, POIs, and districts (works even for unloaded 3D regions!).
    pub fn search_streets_and_pois(
        &self,
        query: &str,
        limit: usize,
    ) -> Vec<CartographySearchResult> {
        let q = query.trim().to_lowercase();
        if q.is_empty() || limit == 0 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for a in &self.areas {
            if a.name.to_lowercase().contains(&q) {
                out.push(CartographySearchResult {
                    kind: "District".into(),
                    name: a.name.clone(),
                    xz: a.centroid_xz,
                });
                if out.len() >= limit {
                    return out;
                }
            }
        }
        for p in &self.pois {
            if p.name.to_lowercase().contains(&q) {
                out.push(CartographySearchResult {
                    kind: "POI".into(),
                    name: p.name.clone(),
                    xz: p.xz,
                });
                if out.len() >= limit {
                    return out;
                }
            }
        }
        for r in &self.roads {
            if !r.name.is_empty() && r.name.to_lowercase().contains(&q) {
                let mid = r.points_xz[r.points_xz.len() / 2];
                out.push(CartographySearchResult {
                    kind: "Street".into(),
                    name: r.name.clone(),
                    xz: mid,
                });
                if out.len() >= limit {
                    return out;
                }
            }
        }
        out
    }

    /// Computes a shortest-path GPS route over the shared cartographic road network using A*.
    pub fn compute_gps_route(&self, start_xz: [f32; 2], goal_xz: [f32; 2]) -> Option<GpsRoute> {
        if self.roads.is_empty() {
            return None;
        }
        // Build quantized road-vertex graph (2m snapping connects intersections cleanly)
        let quant = |p: [f32; 2]| -> (i32, i32) {
            ((p[0] * 0.5).round() as i32, (p[1] * 0.5).round() as i32)
        };
        let mut nodes: Vec<[f32; 2]> = Vec::new();
        let mut node_map: HashMap<(i32, i32), usize> = HashMap::new();
        let mut adj: Vec<Vec<(usize, f32, String)>> = Vec::new();

        for r in &self.roads {
            for win in r.points_xz.windows(2) {
                let a = win[0];
                let b = win[1];
                let ia = *node_map.entry(quant(a)).or_insert_with(|| {
                    let id = nodes.len();
                    nodes.push(a);
                    adj.push(Vec::new());
                    id
                });
                let ib = *node_map.entry(quant(b)).or_insert_with(|| {
                    let id = nodes.len();
                    nodes.push(b);
                    adj.push(Vec::new());
                    id
                });
                if ia != ib {
                    let d = (b[0] - a[0]).hypot(b[1] - a[1]).max(0.1);
                    adj[ia].push((ib, d, r.name.clone()));
                    adj[ib].push((ia, d, r.name.clone()));
                }
            }
        }
        if nodes.is_empty() {
            return None;
        }
        let nearest = |target: [f32; 2]| -> usize {
            nodes
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| {
                    let da = (a[0] - target[0]).hypot(a[1] - target[1]);
                    let db = (b[0] - target[0]).hypot(b[1] - target[1]);
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(i, _)| i)
                .unwrap_or(0)
        };
        let s_idx = nearest(start_xz);
        let g_idx = nearest(goal_xz);
        let goal_p = nodes[g_idx];

        let mut dist = vec![f32::INFINITY; nodes.len()];
        let mut prev: Vec<Option<(usize, String)>> = vec![None; nodes.len()];
        let mut open: Vec<(f32, usize)> = vec![(0.0, s_idx)];
        dist[s_idx] = 0.0;

        while let Some((pos, _)) = open
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
        {
            let (_, u) = open.swap_remove(pos);
            if u == g_idx {
                break;
            }
            let du = dist[u];
            for (v, w, sname) in &adj[u] {
                let nd = du + *w;
                if nd < dist[*v] {
                    dist[*v] = nd;
                    prev[*v] = Some((u, sname.clone()));
                    let h = (nodes[*v][0] - goal_p[0]).hypot(nodes[*v][1] - goal_p[1]);
                    open.push((nd + h, *v));
                }
            }
        }

        if !dist[g_idx].is_finite() {
            return None;
        }
        let mut waypoints = Vec::new();
        let mut streets = Vec::new();
        let mut cur = g_idx;
        waypoints.push(nodes[cur]);
        while let Some((p, ref sname)) = prev[cur] {
            if !sname.is_empty() && streets.last().map(String::as_str) != Some(sname.as_str()) {
                streets.push(sname.clone());
            }
            cur = p;
            waypoints.push(nodes[cur]);
        }
        waypoints.reverse();
        streets.reverse();
        Some(GpsRoute {
            waypoints_xz: waypoints,
            street_names: streets,
            total_distance_m: dist[g_idx],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_concave_triangulation_and_reverse_geocoding_hysteresis() {
        let mut map = CartographicMapData {
            city_name: "TestCity".into(),
            origin_wgs84: [38.12195, 13.34245],
            playable_center_xz: [0.0, 0.0],
            playable_radius_m: 300.0,
            ..Default::default()
        };
        // L-shaped concave building
        let l_poly = vec![
            [10.0, 10.0],
            [30.0, 10.0],
            [30.0, 18.0],
            [18.0, 18.0],
            [18.0, 30.0],
            [10.0, 30.0],
        ];
        map.add_building_polygon(
            "l_bldg".into(),
            l_poly,
            14.0,
            Some("Via Test".into()),
            Some("4".into()),
            true,
        );
        assert_eq!(map.buildings.len(), 1);
        assert_eq!(map.buildings[0].tri_indices.len(), 12); // 4 triangles * 3

        map.areas.push(CartographicArea {
            name: "DistrictAlpha".into(),
            circoscrizione: Some("Zone V".into()),
            kind: AreaKind::District,
            polygon_xz: vec![
                [-100.0, -100.0],
                [100.0, -100.0],
                [100.0, 100.0],
                [-100.0, 100.0],
            ],
            bbox_min: [-100.0, -100.0],
            bbox_max: [100.0, 100.0],
            centroid_xz: [0.0, 0.0],
        });
        map.roads.push(CartographicRoad {
            name: "Via Test A".into(),
            class: RoadClass::Secondary,
            width_m: 8.0,
            surface: None,
            points_xz: vec![[-50.0, 0.0], [50.0, 0.0]],
            bbox_min: [-50.0, 0.0],
            bbox_max: [50.0, 0.0],
        });
        map.roads.push(CartographicRoad {
            name: "Via Test B".into(),
            class: RoadClass::Secondary,
            width_m: 8.0,
            surface: None,
            points_xz: vec![[0.0, -50.0], [0.0, 50.0]],
            bbox_min: [0.0, -50.0],
            bbox_max: [0.0, 50.0],
        });

        let mut geo = GeographicLocationQuery::new(4.5);
        let loc1 = geo.query_at(&map, [15.0, 2.0]);
        assert_eq!(loc1.district, "DistrictAlpha");
        assert_eq!(loc1.street, "Via Test A");

        // Near intersection (0.5m closer to Via Test B, within 4.5m hysteresis): must NOT flicker!
        let loc2 = geo.query_at(&map, [2.0, 2.5]);
        assert_eq!(loc2.street, "Via Test A");

        // Clearly down Via Test B (>4.5m closer): switches cleanly
        let loc3 = geo.query_at(&map, [1.0, 25.0]);
        assert_eq!(loc3.street, "Via Test B");
    }
}
