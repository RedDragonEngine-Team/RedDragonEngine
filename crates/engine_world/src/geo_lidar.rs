//! Data-Driven 3D Generation from Coordinates, JSON, GeoJSON/OpenStreetMap (e.g. Palermo
//! municipal buildings, roads, street signs), and LiDAR Point Clouds (XYZ / CSV / LAS).

use crate::blockout::{bevel_polygon_2d, extrude_polygon};
use crate::terrain::Terrain;
use engine_core::mesh::MeshData;
use engine_core::world::{Entity, Transform};
use engine_core::EngineContext;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeoOrigin {
    pub lat: f64,
    pub lon: f64,
}

impl GeoOrigin {
    /// Default Palermo, Italy municipal reference origin (Teatro Massimo / Quattro Canti area).
    pub fn palermo() -> Self {
        Self {
            lat: 38.1157,
            lon: 13.3615,
        }
    }

    /// Convert WGS84 (lat, lon) to local engine meters (X=East, Z=-North).
    pub fn to_local_xz(&self, lat: f64, lon: f64) -> [f32; 2] {
        let meters_per_deg_lat = 111_320.0;
        let meters_per_deg_lon = 111_320.0 * self.lat.to_radians().cos();
        let x = ((lon - self.lon) * meters_per_deg_lon) as f32;
        let z = -((lat - self.lat) * meters_per_deg_lat) as f32;
        [x, z]
    }
}

/// Import a GeoJSON FeatureCollection (buildings with polygons + height/levels, street signs as points)
/// and spawn real 3D meshes directly into the Engine World!
pub fn import_geojson_city(
    geojson_str: &str,
    origin: GeoOrigin,
    bevel_corners: f32,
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

        if gtype == "Polygon" {
            if let Some(ring) = geom
                .get("coordinates")
                .and_then(|c| c.as_array())
                .and_then(|a| a.first())
                .and_then(|r| r.as_array())
            {
                let mut pts: Vec<[f32; 2]> = ring
                    .iter()
                    .filter_map(|p| {
                        let arr = p.as_array()?;
                        let lon = arr.first()?.as_f64()?;
                        let lat = arr.get(1)?.as_f64()?;
                        Some(origin.to_local_xz(lat, lon))
                    })
                    .collect();

                // Drop closing duplicate vertex if present
                if pts.len() > 2 && pts.first() == pts.last() {
                    pts.pop();
                }
                if bevel_corners > 0.0 {
                    pts = bevel_polygon_2d(&pts, bevel_corners, 2);
                }

                let height = props
                    .get("height")
                    .and_then(|h| h.as_f64())
                    .or_else(|| {
                        props
                            .get("building:levels")
                            .and_then(|l| l.as_f64())
                            .map(|l| l * 3.4)
                    })
                    .unwrap_or(10.0) as f32;

                let mesh_name = format!("geo_mesh_{}", name);
                let mut mesh = extrude_polygon(&mesh_name, &pts, 0.0, height);
                mesh.material_name = props
                    .get("material")
                    .and_then(|m| m.as_str())
                    .unwrap_or("rock")
                    .to_string();

                ctx.meshes.write().insert(mesh_name.clone(), mesh);
                let entity = Entity::new(name.clone())
                    .with_mesh(mesh_name, "rock")
                    .with_tag("geojson")
                    .with_tag("building")
                    .with_component("geo_properties", props);
                ctx.world.write().spawn(entity);
                spawned.push(name);
            }
        } else if gtype == "Point" {
            // Street signs, streetlights, municipal POIs
            if let Some(arr) = geom.get("coordinates").and_then(|c| c.as_array()) {
                if let (Some(lon), Some(lat)) = (arr.first().and_then(|v| v.as_f64()), arr.get(1).and_then(|v| v.as_f64())) {
                    let [x, z] = origin.to_local_xz(lat, lon);
                    let kind = props.get("kind").and_then(|k| k.as_str()).unwrap_or("street_sign");
                    let entity = Entity::new(name.clone())
                        .with_transform(Transform {
                            position: glam::Vec3::new(x, 1.5, z),
                            rotation: glam::Quat::IDENTITY,
                            scale: glam::Vec3::new(0.2, 3.0, 0.2),
                        })
                        .with_mesh("cube", "metal")
                        .with_tag("geojson")
                        .with_tag(kind)
                        .with_component("geo_properties", props);
                    ctx.world.write().spawn(entity);
                    spawned.push(name);
                }
            }
        }
    }

    ctx.logger.info("GeoImport", format!("Imported {} GeoJSON features", spawned.len()));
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
        if parts.len() >= 3 {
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
        let spawned = import_geojson_city(&sample_palermo_geojson(), GeoOrigin::palermo(), 0.4, &ctx).unwrap();
        assert_eq!(spawned.len(), 2);
        assert!(ctx.world.read().find_by_name("Palazzo_Palermo_01").is_some());

        let lidar = "0 1.0 0\n10 2.5 0\n0 1.5 10\n10 4.0 10\n5 3.0 5\n";
        let (terrain, mesh) = import_lidar_xyz_to_terrain("MontePellegrino", lidar, 8).unwrap();
        assert_eq!(terrain.width_verts, 8);
        assert!(mesh.triangle_count() > 0);
    }
}
