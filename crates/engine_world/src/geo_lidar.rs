//! Data-Driven 3D Generation from Coordinates, JSON, GeoJSON/OpenStreetMap (e.g. Palermo
//! municipal buildings, roads, street signs), and LiDAR Point Clouds (XYZ / CSV / LAS).

use crate::blockout::bevel_polygon_2d;
use crate::terrain::Terrain;
use engine_core::mesh::MeshData;
use engine_core::world::{Entity, Transform};
use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeoOrigin {
    pub lat: f64,
    pub lon: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeoCoordinateReferenceSystem {
    Wgs84Epsg4326,
    Etrs89Utm33nEpsg25833,
}

impl GeoCoordinateReferenceSystem {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wgs84Epsg4326 => "WGS84 / EPSG:4326",
            Self::Etrs89Utm33nEpsg25833 => "ETRS89 / UTM 33N / EPSG:25833",
        }
    }
}

impl GeoOrigin {
    /// Generic geographic reference origin from any WGS84 `(lat, lon)` coordinate (Mandato 11 P5).
    pub fn from_lat_lon(lat: f64, lon: f64) -> Self {
        Self { lat, lon }
    }

    /// Generic Mediterranean sample origin (legacy alias for `from_lat_lon`).
    pub fn palermo() -> Self {
        Self::from_lat_lon(38.1157, 13.3615)
    }

    /// Convert WGS84 (lat, lon) to local engine meters (X=East, Z=-North).
    pub fn to_local_xz(&self, lat: f64, lon: f64) -> [f32; 2] {
        crate::gis_fusion::GeoOriginMetric::new(self.lat, self.lon, 0.0).wgs84_to_local_xz(lat, lon)
    }

    pub fn coordinates_to_local_xz(
        &self,
        x: f64,
        y: f64,
        crs: GeoCoordinateReferenceSystem,
    ) -> Option<[f32; 2]> {
        let (lat, lon) = match crs {
            GeoCoordinateReferenceSystem::Wgs84Epsg4326 => {
                if !(-180.0..=180.0).contains(&x) || !(-90.0..=90.0).contains(&y) {
                    return None;
                }
                (y, x)
            }
            GeoCoordinateReferenceSystem::Etrs89Utm33nEpsg25833 => {
                if !(100_000.0..=900_000.0).contains(&x) || !(0.0..=10_000_000.0).contains(&y) {
                    return None;
                }
                crate::gis_fusion::utm_to_wgs84(x, y, 33, true)
            }
        };
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return None;
        }
        let local = self.to_local_xz(lat, lon);
        (local[0].is_finite() && local[1].is_finite()).then_some(local)
    }
}

fn geojson_ring_to_local(
    ring: &[Value],
    origin: &GeoOrigin,
    crs: GeoCoordinateReferenceSystem,
) -> Vec<[f32; 2]> {
    let mut points: Vec<[f32; 2]> = ring
        .iter()
        .filter_map(|point| {
            let coordinates = point.as_array()?;
            let x = coordinates.first()?.as_f64()?;
            let y = coordinates.get(1)?.as_f64()?;
            origin.coordinates_to_local_xz(x, y, crs)
        })
        .collect();
    if points.len() > 2 && points.first() == points.last() {
        points.pop();
    }
    points
}

fn geojson_road_ribbon(name: &str, points: &[[f32; 2]], width_m: f32) -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let half_width = width_m.clamp(1.0, 30.0) * 0.5;
    let mut distance = 0.0_f32;
    for segment in points.windows(2) {
        let a = segment[0];
        let b = segment[1];
        let dx = b[0] - a[0];
        let dz = b[1] - a[1];
        let length = dx.hypot(dz);
        if !length.is_finite() || length < 0.05 {
            continue;
        }
        let nx = -dz / length * half_width;
        let nz = dx / length * half_width;
        let base = vertices.len() as u32;
        let color = [0.17, 0.18, 0.19, 1.0];
        for (x, z, u) in [
            (a[0] - nx, a[1] - nz, 0.0),
            (a[0] + nx, a[1] + nz, 1.0),
            (b[0] + nx, b[1] + nz, 1.0),
            (b[0] - nx, b[1] - nz, 0.0),
        ] {
            vertices.push(engine_core::mesh::Vertex {
                position: [x, 0.025, z],
                normal: [0.0, 1.0, 0.0],
                uv: [u, distance / 8.0],
                color,
            });
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        distance += length;
    }
    let mut mesh = MeshData::new(name, vertices, indices);
    mesh.material_name = "mat_asphalt_wet".into();
    mesh
}

/// Import a GeoJSON FeatureCollection (buildings with polygons + height/levels, street signs as points)
/// and spawn real 3D meshes directly into the Engine World!
pub fn import_geojson_city(
    geojson_str: &str,
    origin: GeoOrigin,
    bevel_corners: f32,
    ctx: &EngineContext,
) -> anyhow::Result<Vec<String>> {
    import_geojson_city_with_crs(
        geojson_str,
        origin,
        bevel_corners,
        GeoCoordinateReferenceSystem::Wgs84Epsg4326,
        ctx,
    )
}

pub fn import_geojson_city_with_crs(
    geojson_str: &str,
    origin: GeoOrigin,
    bevel_corners: f32,
    crs: GeoCoordinateReferenceSystem,
    ctx: &EngineContext,
) -> anyhow::Result<Vec<String>> {
    let root: Value = serde_json::from_str(geojson_str)?;
    let features = root
        .get("features")
        .and_then(|f| f.as_array())
        .ok_or_else(|| anyhow::anyhow!("GeoJSON missing 'features' array"))?;

    let mut spawned = Vec::new();
    for (idx, feat) in features.iter().enumerate() {
        let props = feat.get("properties").cloned().unwrap_or(Value::Null);
        let geom = match feat.get("geometry") {
            Some(g) => g,
            None => continue,
        };
        let gtype = geom.get("type").and_then(|t| t.as_str()).unwrap_or("");
        let name = props
            .get("name")
            .and_then(|n| n.as_str())
            .map(String::from)
            .unwrap_or_else(|| format!("GeoFeature_{}", idx));

        if gtype == "Polygon" || gtype == "MultiPolygon" {
            let Some(coordinates) = geom.get("coordinates").and_then(Value::as_array) else {
                continue;
            };
            let polygons: Vec<&Value> = if gtype == "Polygon" {
                vec![geom.get("coordinates").unwrap_or(&Value::Null)]
            } else {
                coordinates.iter().collect()
            };
            let multipart = polygons.len() > 1;
            let height = props
                .get("height")
                .and_then(Value::as_f64)
                .or_else(|| {
                    props
                        .get("building:levels")
                        .and_then(Value::as_f64)
                        .map(|l| l * 3.4)
                })
                .unwrap_or(10.0) as f32;
            if !height.is_finite() || height <= 0.0 {
                continue;
            }

            for (part_idx, polygon) in polygons.into_iter().enumerate() {
                let Some(rings) = polygon.as_array() else {
                    continue;
                };
                let Some(outer_coords) = rings.first().and_then(Value::as_array) else {
                    continue;
                };
                let mut outer = geojson_ring_to_local(outer_coords, &origin, crs);
                if outer.len() < 3 {
                    continue;
                }
                let holes: Vec<Vec<[f32; 2]>> = rings
                    .iter()
                    .skip(1)
                    .filter_map(Value::as_array)
                    .map(|ring| geojson_ring_to_local(ring, &origin, crs))
                    .filter(|ring| ring.len() >= 3)
                    .collect();
                // Beveling a boundary with holes can invalidate ring containment, so preserve
                // the authored topology in that case.
                if holes.is_empty() && bevel_corners > 0.0 {
                    outer = bevel_polygon_2d(&outer, bevel_corners, 2);
                }

                let mesh_name = if part_idx == 0 {
                    format!("geo_mesh_{}", name)
                } else {
                    format!("geo_mesh_{}_part_{}", name, part_idx)
                };
                let mut mesh = crate::parametric::extrude_profile_with_holes(
                    &mesh_name, &outer, &holes, 0.0, height,
                );
                mesh.material_name = props
                    .get("material")
                    .and_then(Value::as_str)
                    .unwrap_or("rock")
                    .to_string();

                ctx.insert_mesh(mesh_name.clone(), mesh);
                let entity_name = if multipart {
                    format!("{}_part_{}", name, part_idx)
                } else {
                    name.clone()
                };
                let entity = Entity::new(entity_name.clone())
                    .with_mesh(mesh_name, "rock")
                    .with_tag("geojson")
                    .with_tag("building")
                    .with_component("geo_properties", props.clone())
                    .with_component("source_crs", json!(crs.label()));
                ctx.world.write().spawn(entity);
                spawned.push(entity_name);
            }
        } else if gtype == "LineString" || gtype == "MultiLineString" {
            let road_type = props.get("kind").and_then(Value::as_str);
            let is_road = props.get("highway").and_then(Value::as_str).is_some()
                || props.get("road").and_then(Value::as_str).is_some()
                || road_type.is_some_and(|kind| {
                    kind.eq_ignore_ascii_case("road")
                        || kind.eq_ignore_ascii_case("street")
                        || kind.eq_ignore_ascii_case("highway")
                });
            if !is_road {
                continue;
            }
            let Some(coordinates) = geom.get("coordinates").and_then(Value::as_array) else {
                continue;
            };
            let lines: Vec<&Value> = if gtype == "LineString" {
                vec![geom.get("coordinates").unwrap_or(&Value::Null)]
            } else {
                coordinates.iter().collect()
            };
            let multipart = lines.len() > 1;
            let width = props
                .get("width")
                .and_then(Value::as_f64)
                .or_else(|| {
                    props
                        .get("width")
                        .and_then(Value::as_str)
                        .and_then(|s| s.parse().ok())
                })
                .or_else(|| {
                    props
                        .get("lanes")
                        .and_then(Value::as_f64)
                        .map(|lanes| lanes * 3.2)
                })
                .unwrap_or(3.2)
                .clamp(1.0, 30.0) as f32;
            for (part_idx, line) in lines.into_iter().enumerate() {
                let Some(coordinates) = line.as_array() else {
                    continue;
                };
                let points = geojson_ring_to_local(coordinates, &origin, crs);
                if points.len() < 2 {
                    continue;
                }
                let mesh_name = if part_idx == 0 {
                    format!("geo_road_{}", name)
                } else {
                    format!("geo_road_{}_part_{}", name, part_idx)
                };
                let mesh = geojson_road_ribbon(&mesh_name, &points, width);
                if mesh.indices.is_empty() {
                    continue;
                }
                ctx.insert_mesh(mesh_name.clone(), mesh);
                let entity_name = if multipart {
                    format!("{}_part_{}", name, part_idx)
                } else {
                    name.clone()
                };
                let entity = Entity::new(entity_name.clone())
                    .with_mesh(mesh_name, "asphalt")
                    .with_tag("geojson")
                    .with_tag("road")
                    .with_component("geo_properties", props.clone())
                    .with_component("source_crs", json!(crs.label()));
                ctx.world.write().spawn(entity);
                spawned.push(entity_name);
            }
        } else if gtype == "Point" || gtype == "MultiPoint" {
            // Street signs, streetlights, municipal POIs
            let Some(coordinates) = geom.get("coordinates").and_then(Value::as_array) else {
                continue;
            };
            let multipoint = gtype == "MultiPoint";
            let points: Vec<&Value> = if multipoint {
                coordinates.iter().collect()
            } else {
                vec![geom.get("coordinates").unwrap_or(&Value::Null)]
            };
            for (point_idx, point) in points.into_iter().enumerate() {
                let Some(arr) = point.as_array() else {
                    continue;
                };
                if let (Some(x_coord), Some(y_coord)) = (
                    arr.first().and_then(Value::as_f64),
                    arr.get(1).and_then(Value::as_f64),
                ) {
                    let Some([x, z]) = origin.coordinates_to_local_xz(x_coord, y_coord, crs) else {
                        continue;
                    };
                    let entity_name = if multipoint {
                        format!("{}_{}", name, point_idx)
                    } else {
                        name.clone()
                    };
                    let kind = props
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("street_sign");
                    let entity = Entity::new(entity_name.clone())
                        .with_transform(Transform {
                            position: glam::Vec3::new(x, 1.5, z),
                            rotation: glam::Quat::IDENTITY,
                            scale: glam::Vec3::new(0.2, 3.0, 0.2),
                        })
                        .with_mesh("cube", "metal")
                        .with_tag("geojson")
                        .with_tag(kind)
                        .with_component("geo_properties", props.clone())
                        .with_component("source_crs", json!(crs.label()));
                    ctx.world.write().spawn(entity);
                    spawned.push(entity_name);
                }
            }
        }
    }

    if !features.is_empty() && spawned.is_empty() {
        anyhow::bail!(
            "GeoJSON produced no importable features using {}; verify its CRS and geometry types",
            crs.label()
        );
    }
    ctx.logger.info(
        "GeoImport",
        format!("Imported {} GeoJSON features", spawned.len()),
    );
    Ok(spawned)
}

/// Import a LiDAR point cloud from ASCII XYZ/CSV (`x y z` or `x,y,z` per line) and reconstruct
/// a heightmap `Terrain` + `MeshData`.
pub fn import_lidar_xyz_to_terrain(
    name: impl Into<String>,
    xyz_text: &str,
    grid_res: usize,
) -> anyhow::Result<(Terrain, MeshData)> {
    let mut points: Vec<[f32; 3]> = Vec::new();
    for line in xyz_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<f32> = trimmed
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<f32>().ok())
            .collect();
        if parts.len() >= 3 && parts[..3].iter().all(|value| value.is_finite()) {
            points.push([parts[0], parts[1], parts[2]]);
        }
    }
    if points.is_empty() {
        anyhow::bail!("LiDAR input contained no valid XYZ points");
    }

    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    let (mut min_z, mut max_z) = (f32::INFINITY, f32::NEG_INFINITY);
    for p in &points {
        min_x = min_x.min(p[0]);
        max_x = max_x.max(p[0]);
        min_z = min_z.min(p[2]);
        max_z = max_z.max(p[2]);
    }
    let span_x = (max_x - min_x).max(1.0);
    let span_z = (max_z - min_z).max(1.0);
    let res = grid_res.clamp(4, 512);
    let cell_size = (span_x.max(span_z)) / (res as f32 - 1.0);

    let mut terrain = Terrain::new(name, res, res, cell_size);
    let mut counts = vec![0u32; res * res];

    for p in &points {
        let gx = (((p[0] - min_x) / span_x) * (res - 1) as f32).round() as usize;
        let gz = (((p[2] - min_z) / span_z) * (res - 1) as f32).round() as usize;
        let i = gz.min(res - 1) * res + gx.min(res - 1);
        terrain.heights[i] += p[1];
        counts[i] += 1;
    }
    for (h, c) in terrain.heights.iter_mut().zip(counts.iter()) {
        if *c > 0 {
            *h /= *c as f32;
        }
    }

    // Sparse scans leave empty grid cells. Propagate the nearest sampled cell
    // with a multi-source breadth-first pass instead of retaining Terrain's
    // default zero height and producing artificial pits.
    let mut nearest_source = vec![usize::MAX; res * res];
    let mut frontier = VecDeque::new();
    for (index, count) in counts.iter().enumerate() {
        if *count > 0 {
            nearest_source[index] = index;
            frontier.push_back(index);
        }
    }
    while let Some(index) = frontier.pop_front() {
        let x = index % res;
        let z = index / res;
        let source = nearest_source[index];
        let neighbors = [
            (x.checked_sub(1), Some(z)),
            ((x + 1 < res).then_some(x + 1), Some(z)),
            (Some(x), z.checked_sub(1)),
            (Some(x), (z + 1 < res).then_some(z + 1)),
        ];
        for (nx, nz) in neighbors {
            let (Some(nx), Some(nz)) = (nx, nz) else {
                continue;
            };
            let neighbor = nz * res + nx;
            if nearest_source[neighbor] == usize::MAX {
                nearest_source[neighbor] = source;
                frontier.push_back(neighbor);
            }
        }
    }
    for index in 0..terrain.heights.len() {
        if counts[index] == 0 {
            terrain.heights[index] = terrain.heights[nearest_source[index]];
        }
    }

    let mesh = terrain.to_mesh();
    Ok((terrain, mesh))
}

/// Import LAS or LAZ point data into a bounded-memory height grid. Ground-class
/// returns are preferred when present; files without ground labels fall back
/// to all valid returns. Points are streamed in chunks, so import memory is
/// proportional to the requested terrain resolution rather than scan size.
pub fn import_las_laz_to_terrain(
    name: impl Into<String>,
    path: impl AsRef<Path>,
    grid_res: usize,
) -> anyhow::Result<(Terrain, MeshData)> {
    import_las_laz_to_terrain_internal(name, path, grid_res, None)
}

pub fn import_las_laz_to_terrain_with_crs(
    name: impl Into<String>,
    path: impl AsRef<Path>,
    grid_res: usize,
    origin: GeoOrigin,
    crs: GeoCoordinateReferenceSystem,
) -> anyhow::Result<(Terrain, MeshData)> {
    import_las_laz_to_terrain_internal(name, path, grid_res, Some((origin, crs)))
}

fn import_las_laz_to_terrain_internal(
    name: impl Into<String>,
    path: impl AsRef<Path>,
    grid_res: usize,
    transform: Option<(GeoOrigin, GeoCoordinateReferenceSystem)>,
) -> anyhow::Result<(Terrain, MeshData)> {
    let mut reader = las::Reader::from_path(path.as_ref())
        .map_err(|error| anyhow::anyhow!("failed to open LAS/LAZ: {error}"))?;
    let bounds = reader.header().bounds();
    let (source_min_x, source_max_x, source_min_y, source_max_y) =
        (bounds.min.x, bounds.max.x, bounds.min.y, bounds.max.y);
    if ![
        source_min_x,
        source_max_x,
        source_min_y,
        source_max_y,
        bounds.min.z,
        bounds.max.z,
    ]
    .iter()
    .all(|v| v.is_finite())
        || source_max_x < source_min_x
        || source_max_y < source_min_y
        || [source_min_x, source_max_x, source_min_y, source_max_y]
            .iter()
            .any(|v| v.abs() > 1.0e9)
        || [bounds.min.z, bounds.max.z].iter().any(|v| v.abs() > 1.0e6)
    {
        anyhow::bail!("LAS/LAZ contains invalid or unsupported coordinate bounds");
    }

    let (min_x, max_x, min_z, max_z) = if let Some((origin, crs)) = transform.as_ref() {
        let corners = [
            (source_min_x, source_min_y),
            (source_min_x, source_max_y),
            (source_max_x, source_min_y),
            (source_max_x, source_max_y),
        ];
        let projected: Vec<[f32; 2]> = corners
            .into_iter()
            .map(|(x, y)| origin.coordinates_to_local_xz(x, y, *crs))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| anyhow::anyhow!("LAS/LAZ bounds do not match {}", crs.label()))?;
        let min_x = projected
            .iter()
            .map(|point| point[0])
            .fold(f32::INFINITY, f32::min) as f64;
        let max_x = projected
            .iter()
            .map(|point| point[0])
            .fold(f32::NEG_INFINITY, f32::max) as f64;
        let min_z = projected
            .iter()
            .map(|point| point[1])
            .fold(f32::INFINITY, f32::min) as f64;
        let max_z = projected
            .iter()
            .map(|point| point[1])
            .fold(f32::NEG_INFINITY, f32::max) as f64;
        (min_x, max_x, min_z, max_z)
    } else {
        (source_min_x, source_max_x, source_min_y, source_max_y)
    };

    let res = grid_res.clamp(4, 512);
    let span_x = (max_x - min_x).max(1.0);
    let span_z = (max_z - min_z).max(1.0);
    let cell_size = (span_x.max(span_z) / (res as f64 - 1.0)) as f32;
    if !cell_size.is_finite() || cell_size <= 0.0 {
        anyhow::bail!("LAS/LAZ bounds cannot be represented as a terrain grid");
    }
    let width_res = ((span_x / cell_size as f64).round() as usize + 1).clamp(2, res);
    let depth_res = ((span_z / cell_size as f64).round() as usize + 1).clamp(2, res);
    let cell_count = width_res * depth_res;
    let (mut all_sum, mut all_count, mut ground_sum, mut ground_count) = (
        vec![0.0_f64; cell_count],
        vec![0_u64; cell_count],
        vec![0.0_f64; cell_count],
        vec![0_u64; cell_count],
    );
    let mut valid_points = 0_u64;
    loop {
        let chunk = reader
            .read_points(65_536)
            .map_err(|error| anyhow::anyhow!("failed while reading LAS/LAZ points: {error}"))?;
        if chunk.is_empty() {
            break;
        }
        for point in chunk.points() {
            let point =
                point.map_err(|error| anyhow::anyhow!("invalid LAS/LAZ point record: {error}"))?;
            if !point.x.is_finite()
                || !point.y.is_finite()
                || !point.z.is_finite()
                || point.z.abs() > 1.0e6
            {
                continue;
            }
            let (point_x, point_z) = if let Some((origin, crs)) = transform.as_ref() {
                let Some(local) = origin.coordinates_to_local_xz(point.x, point.y, *crs) else {
                    continue;
                };
                (local[0] as f64, local[1] as f64)
            } else {
                (point.x, point.y)
            };
            let gx = (((point_x - min_x) / span_x) * (width_res - 1) as f64)
                .round()
                .clamp(0.0, (width_res - 1) as f64) as usize;
            let gz = (((point_z - min_z) / span_z) * (depth_res - 1) as f64)
                .round()
                .clamp(0.0, (depth_res - 1) as f64) as usize;
            let index = gz * width_res + gx;
            all_sum[index] += point.z;
            all_count[index] += 1;
            if point.classification == las::point::Classification::Ground {
                ground_sum[index] += point.z;
                ground_count[index] += 1;
            }
            valid_points += 1;
        }
    }
    if valid_points == 0 {
        anyhow::bail!("LAS/LAZ input contained no valid points");
    }
    let use_ground = ground_count.iter().any(|count| *count > 0);
    let counts = if use_ground {
        &ground_count
    } else {
        &all_count
    };
    let sums = if use_ground { &ground_sum } else { &all_sum };
    let mut terrain = Terrain::new(name, width_res, depth_res, cell_size);
    if let Some((_, crs)) = transform.as_ref() {
        terrain.origin_xz = [
            ((min_x + max_x) * 0.5) as f32,
            ((min_z + max_z) * 0.5) as f32,
        ];
        terrain.source_crs = Some(crs.label().into());
    }
    for (index, (&sum, &count)) in sums.iter().zip(counts.iter()).enumerate() {
        if count > 0 {
            terrain.heights[index] = (sum / count as f64) as f32;
        }
    }

    let mut nearest_source = vec![usize::MAX; cell_count];
    let mut frontier = VecDeque::new();
    for (index, count) in counts.iter().enumerate() {
        if *count > 0 {
            nearest_source[index] = index;
            frontier.push_back(index);
        }
    }
    while let Some(index) = frontier.pop_front() {
        let x = index % width_res;
        let z = index / width_res;
        let neighbors = [
            (x.checked_sub(1), Some(z)),
            ((x + 1 < width_res).then_some(x + 1), Some(z)),
            (Some(x), z.checked_sub(1)),
            (Some(x), (z + 1 < depth_res).then_some(z + 1)),
        ];
        for (nx, nz) in neighbors {
            let (Some(nx), Some(nz)) = (nx, nz) else {
                continue;
            };
            let neighbor = nz * width_res + nx;
            if nearest_source[neighbor] == usize::MAX {
                nearest_source[neighbor] = nearest_source[index];
                frontier.push_back(neighbor);
            }
        }
    }
    for index in 0..cell_count {
        if counts[index] == 0 {
            terrain.heights[index] = terrain.heights[nearest_source[index]];
        }
    }

    let mesh = terrain.to_mesh();
    Ok((terrain, mesh))
}

/// Sample Palermo GeoJSON snippet useful for instant demos & tests.
pub fn sample_palermo_geojson() -> String {
    json!({
        "type": "FeatureCollection",
        "features": [
            {
                "type": "Feature",
                "properties": { "name": "Palazzo_Palermo_01", "height": 14.0, "material": "rock" },
                "geometry": {
                    "type": "Polygon",
                    "coordinates": [[[13.3614, 38.1156], [13.3616, 38.1156], [13.3616, 38.1158], [13.3614, 38.1158], [13.3614, 38.1156]]]
                }
            },
            {
                "type": "Feature",
                "properties": { "name": "Cartello_Via_Maqueda", "kind": "street_sign" },
                "geometry": {
                    "type": "Point",
                    "coordinates": [13.36165, 38.1157]
                }
            }
        ]
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_palermo_geojson_and_lidar() {
        let ctx = EngineContext::new();
        let spawned =
            import_geojson_city(&sample_palermo_geojson(), GeoOrigin::palermo(), 0.4, &ctx)
                .unwrap();
        assert_eq!(spawned.len(), 2);
        assert!(ctx
            .world
            .read()
            .find_by_name("Palazzo_Palermo_01")
            .is_some());

        let lidar = "0 1.0 0\n10 2.5 0\n0 1.5 10\n10 4.0 10\n5 3.0 5\n";
        let (terrain, mesh) = import_lidar_xyz_to_terrain("MontePellegrino", lidar, 8).unwrap();
        assert_eq!(terrain.width_verts, 8);
        assert!(mesh.triangle_count() > 0);
    }

    #[test]
    fn geojson_import_normalizes_palermo_wgs84_and_utm33_coordinates() {
        let origin = GeoOrigin::palermo();
        let (easting, northing) = crate::gis_fusion::wgs84_to_utm(origin.lat, origin.lon, 33);
        let wgs84 = origin
            .coordinates_to_local_xz(
                origin.lon,
                origin.lat,
                GeoCoordinateReferenceSystem::Wgs84Epsg4326,
            )
            .unwrap();
        let utm33 = origin
            .coordinates_to_local_xz(
                easting,
                northing,
                GeoCoordinateReferenceSystem::Etrs89Utm33nEpsg25833,
            )
            .unwrap();
        assert!(glam::Vec2::from_array(wgs84).distance(glam::Vec2::from_array(utm33)) < 0.02);
        assert!(origin
            .coordinates_to_local_xz(
                origin.lon,
                origin.lat,
                GeoCoordinateReferenceSystem::Etrs89Utm33nEpsg25833,
            )
            .is_none());

        let ctx = EngineContext::new();
        let document = json!({
            "type": "FeatureCollection",
            "features": [{
                "type": "Feature",
                "properties": { "name": "CRS_Control_Point", "kind": "poi" },
                "geometry": { "type": "Point", "coordinates": [easting, northing] }
            }]
        })
        .to_string();
        let spawned = import_geojson_city_with_crs(
            &document,
            origin,
            0.0,
            GeoCoordinateReferenceSystem::Etrs89Utm33nEpsg25833,
            &ctx,
        )
        .unwrap();
        assert_eq!(spawned, ["CRS_Control_Point"]);
        let world = ctx.world.read();
        let entity = world.find_by_name("CRS_Control_Point").unwrap();
        assert!(entity.transform.position.x.abs() < 0.02);
        assert!(entity.transform.position.z.abs() < 0.02);
        assert_eq!(
            entity.components["source_crs"].as_str(),
            Some("ETRS89 / UTM 33N / EPSG:25833")
        );
    }

    #[test]
    fn las_import_streams_points_and_prefers_ground_classification() {
        use las::{point::Classification, Builder, Point, Version, Writer};

        for (extension, compressed) in [("las", false), ("laz", true)] {
            let path = std::env::temp_dir().join(format!(
                "red-dragon-lidar-{}-{}.{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                extension
            ));
            let mut builder = Builder::from(Version::new(1, 2));
            builder.point_format.is_compressed = compressed;
            let header = builder.into_header().unwrap();
            let mut writer = Writer::new(std::fs::File::create(&path).unwrap(), header).unwrap();
            for (x, y, z) in [
                (0.0, 0.0, 1.0),
                (10.0, 0.0, 2.0),
                (0.0, 10.0, 3.0),
                (10.0, 10.0, 4.0),
            ] {
                writer
                    .write_point(Point {
                        x,
                        y,
                        z,
                        classification: Classification::Ground,
                        ..Default::default()
                    })
                    .unwrap();
            }
            writer
                .write_point(Point {
                    x: 5.0,
                    y: 5.0,
                    z: 120.0,
                    classification: Classification::Building,
                    ..Default::default()
                })
                .unwrap();
            writer.close().unwrap();

            let (terrain, mesh) = import_las_laz_to_terrain("ground-scan", &path, 4).unwrap();
            let _ = std::fs::remove_file(path);
            assert_eq!(terrain.width_verts, 4, "{extension}");
            assert!(
                terrain
                    .heights
                    .iter()
                    .copied()
                    .fold(f32::NEG_INFINITY, f32::max)
                    < 10.0
            );
            assert!(mesh.triangle_count() > 0);
        }
    }

    #[test]
    fn las_import_places_utm_terrain_at_local_city_origin() {
        use las::{point::Classification, Builder, Point, Version, Writer};

        let origin = GeoOrigin::palermo();
        let (easting, northing) = crate::gis_fusion::wgs84_to_utm(origin.lat, origin.lon, 33);
        let path = std::env::temp_dir().join(format!(
            "red-dragon-lidar-utm-{}-{}.las",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let mut builder = Builder::from(Version::new(1, 2));
        builder.transforms.x.offset = easting;
        builder.transforms.y.offset = northing;
        let header = builder.into_header().unwrap();
        let mut writer = Writer::new(std::fs::File::create(&path).unwrap(), header).unwrap();
        for (dx, dy, z) in [
            (-10.0, -10.0, 1.0),
            (10.0, -10.0, 2.0),
            (-10.0, 10.0, 3.0),
            (10.0, 10.0, 4.0),
        ] {
            writer
                .write_point(Point {
                    x: easting + dx,
                    y: northing + dy,
                    z,
                    classification: Classification::Ground,
                    ..Default::default()
                })
                .unwrap();
        }
        writer.close().unwrap();
        let (terrain, mesh) = import_las_laz_to_terrain_with_crs(
            "palermo-lidar",
            &path,
            4,
            origin,
            GeoCoordinateReferenceSystem::Etrs89Utm33nEpsg25833,
        )
        .unwrap();
        let _ = std::fs::remove_file(path);
        assert_eq!(
            terrain.source_crs.as_deref(),
            Some("ETRS89 / UTM 33N / EPSG:25833")
        );
        assert!(terrain.origin_xz[0].abs() < 0.1);
        assert!(terrain.origin_xz[1].abs() < 0.1);
        assert_eq!(mesh.vertices.len(), 16);
        assert!(mesh.vertices.iter().all(|vertex| {
            (vertex.position[0] - terrain.origin_xz[0]).abs() < 20.0
                && (vertex.position[2] - terrain.origin_xz[1]).abs() < 20.0
        }));
    }

    #[test]
    fn las_terrain_grid_preserves_non_square_scan_aspect_ratio() {
        use las::{point::Classification, Builder, Point, Version, Writer};

        let path = std::env::temp_dir().join(format!(
            "red-dragon-lidar-aspect-{}-{}.las",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let header = Builder::from(Version::new(1, 2)).into_header().unwrap();
        let mut writer = Writer::new(std::fs::File::create(&path).unwrap(), header).unwrap();
        for (x, y, z) in [
            (0.0, 0.0, 1.0),
            (10.0, 0.0, 2.0),
            (0.0, 2.0, 3.0),
            (10.0, 2.0, 4.0),
        ] {
            writer
                .write_point(Point {
                    x,
                    y,
                    z,
                    classification: Classification::Ground,
                    ..Default::default()
                })
                .unwrap();
        }
        writer.close().unwrap();
        let (terrain, _) = import_las_laz_to_terrain("wide-scan", &path, 5).unwrap();
        let _ = std::fs::remove_file(path);
        assert_eq!((terrain.width_verts, terrain.depth_verts), (5, 2));
    }

    #[test]
    fn geojson_multipolygon_preserves_parts_and_polygon_holes() {
        let ctx = EngineContext::new();
        let document = json!({
            "type": "FeatureCollection",
            "features": [{
                "type": "Feature",
                "properties": { "name": "Courtyard", "height": 12.0 },
                "geometry": {
                    "type": "MultiPolygon",
                    "coordinates": [
                        [
                            [[0.0, 0.0], [0.001, 0.0], [0.001, 0.001], [0.0, 0.001], [0.0, 0.0]],
                            [[0.0003, 0.0003], [0.0007, 0.0003], [0.0007, 0.0007], [0.0003, 0.0007], [0.0003, 0.0003]]
                        ],
                        [
                            [[0.002, 0.0], [0.003, 0.0], [0.003, 0.001], [0.002, 0.001], [0.002, 0.0]]
                        ]
                    ]
                }
            }]
        }).to_string();
        let spawned =
            import_geojson_city(&document, GeoOrigin { lat: 0.0, lon: 0.0 }, 0.25, &ctx).unwrap();

        assert_eq!(spawned, ["Courtyard_part_0", "Courtyard_part_1"]);
        assert!(ctx.world.read().find_by_name("Courtyard_part_0").is_some());
        assert!(ctx.world.read().find_by_name("Courtyard_part_1").is_some());
        let courtyard = ctx.get_mesh_shared("geo_mesh_Courtyard").unwrap();
        let top_y = 12.0;
        let hole_center = [0.0005 * 111_320.0, -0.0005 * 111_320.0];
        let hole_half_extent = 0.0002 * 111_320.0;
        let top_triangles_inside_hole = courtyard.indices.chunks_exact(3).any(|tri| {
            let a = courtyard.vertices[tri[0] as usize].position;
            let b = courtyard.vertices[tri[1] as usize].position;
            let c = courtyard.vertices[tri[2] as usize].position;
            if (a[1] - top_y).abs() > 1e-4
                || (b[1] - top_y).abs() > 1e-4
                || (c[1] - top_y).abs() > 1e-4
            {
                return false;
            }
            let center_x = (a[0] + b[0] + c[0]) / 3.0;
            let center_z = (a[2] + b[2] + c[2]) / 3.0;
            (center_x - hole_center[0]).abs() < hole_half_extent
                && (center_z - hole_center[1]).abs() < hole_half_extent
        });
        assert!(
            !top_triangles_inside_hole,
            "courtyard roof cap must preserve the GeoJSON interior ring"
        );
    }

    #[test]
    fn geo_origin_uses_ellipsoid_metric_transform() {
        let origin = GeoOrigin::palermo();
        let metric = crate::gis_fusion::GeoOriginMetric::new(origin.lat, origin.lon, 0.0);
        for (lat, lon) in [
            (origin.lat, origin.lon),
            (origin.lat + 0.001, origin.lon + 0.001),
            (origin.lat - 0.015, origin.lon + 0.021),
        ] {
            let actual = origin.to_local_xz(lat, lon);
            let expected = metric.wgs84_to_local_xz(lat, lon);
            assert!((actual[0] - expected[0]).abs() < 1e-4);
            assert!((actual[1] - expected[1]).abs() < 1e-4);
        }
        assert_eq!(origin.to_local_xz(origin.lat, origin.lon), [0.0, 0.0]);
    }

    #[test]
    fn geojson_lines_create_roads_and_all_multipart_segments() {
        let ctx = EngineContext::new();
        let document = json!({
            "type": "FeatureCollection",
            "features": [
                {
                    "type": "Feature",
                    "properties": { "name": "Via_Lineare", "highway": "residential", "width": 6.0 },
                    "geometry": {
                        "type": "LineString",
                        "coordinates": [[13.3610, 38.1150], [13.3620, 38.1150], [13.3620, 38.1160]]
                    }
                },
                {
                    "type": "Feature",
                    "properties": { "name": "Strade_Multiple", "highway": "residential", "lanes": 2 },
                    "geometry": {
                        "type": "MultiLineString",
                        "coordinates": [
                            [[13.3600, 38.1150], [13.3605, 38.1150]],
                            [[13.3600, 38.1160], [13.3605, 38.1160]]
                        ]
                    }
                }
            ]
        }).to_string();
        let spawned = import_geojson_city(&document, GeoOrigin::palermo(), 0.0, &ctx).unwrap();
        assert_eq!(
            spawned,
            [
                "Via_Lineare",
                "Strade_Multiple_part_0",
                "Strade_Multiple_part_1"
            ]
        );
        for mesh_name in [
            "geo_road_Via_Lineare",
            "geo_road_Strade_Multiple",
            "geo_road_Strade_Multiple_part_1",
        ] {
            let mesh = ctx.get_mesh_shared(mesh_name).unwrap();
            assert_eq!(mesh.indices.len() % 3, 0);
            assert!(mesh.triangle_count() >= 2);
            assert!(!mesh.vertices.is_empty());
            assert!(mesh
                .vertices
                .iter()
                .all(|vertex| vertex.position.iter().all(|c| c.is_finite())));
        }
        let via = ctx.get_mesh_shared("geo_road_Via_Lineare").unwrap();
        let (min_x, max_x) = via
            .vertices
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), vertex| {
                (lo.min(vertex.position[0]), hi.max(vertex.position[0]))
            });
        assert!(
            max_x - min_x > 80.0,
            "road ribbon should follow geographic coordinates in local meters"
        );
    }

    #[test]
    fn geojson_multipoint_spawns_every_point_with_stable_names() {
        let ctx = EngineContext::new();
        let document = json!({
            "type": "FeatureCollection",
            "features": [{
                "type": "Feature",
                "properties": { "name": "Lampioni", "kind": "street_light" },
                "geometry": {
                    "type": "MultiPoint",
                    "coordinates": [[13.3610, 38.1150], [13.3620, 38.1160], [13.3630, 38.1170]]
                }
            }]
        })
        .to_string();
        let spawned = import_geojson_city(&document, GeoOrigin::palermo(), 0.0, &ctx).unwrap();
        assert_eq!(spawned, ["Lampioni_0", "Lampioni_1", "Lampioni_2"]);
        let world = ctx.world.read();
        for name in spawned {
            let entity = world
                .find_by_name(&name)
                .expect("every GeoJSON point must be present");
            assert!(entity.tags.iter().any(|tag| tag == "street_light"));
            assert!(entity.transform.position.is_finite());
        }
    }

    #[test]
    fn sparse_xyz_fills_empty_cells_and_ignores_non_finite_samples() {
        let points = "0 10 0\n10 20 0\n0 30 10\n10 40 10\nNaN 900 5\n";
        let (terrain, mesh) = import_lidar_xyz_to_terrain("sparse", points, 7).unwrap();
        assert!(mesh
            .vertices
            .iter()
            .all(|vertex| vertex.position.iter().all(|v| v.is_finite())));
        assert!(terrain
            .heights
            .iter()
            .all(|height| (10.0..=40.0).contains(height)));
        assert!(terrain
            .heights
            .iter()
            .any(|height| (*height - 10.0).abs() < 1e-4));
        assert!(terrain
            .heights
            .iter()
            .any(|height| (*height - 40.0).abs() < 1e-4));
    }
}
