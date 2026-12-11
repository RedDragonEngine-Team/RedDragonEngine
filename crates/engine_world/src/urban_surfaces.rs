use crate::poi_business::{BusinessCategory, BusinessOperationalStatus, NormalizedBusinessPoi};
use engine_core::mesh::{MeshData, Vertex};
use glam::{Quat, Vec3};
use serde::Deserialize;
use std::path::Path;

#[derive(Clone, Debug, Deserialize)]
pub struct UrbanSurfaceMaterials {
    pub windows: Vec<String>,
    #[serde(default)]
    pub finishes: std::collections::BTreeMap<String, String>,
    pub facades: [String; 8],
    pub sidewalk: String,
    pub curb: String,
    pub railings: String,
    pub sign_atlas: String,
    pub entrance_atlas: String,
    #[serde(default)]
    pub traffic_sign_atlas: Option<String>,
    #[serde(skip)]
    pub(crate) signage_tiles: std::sync::Arc<std::collections::HashMap<String, serde_json::Value>>,
    pub shutter_atlas: String,
    pub storefront_atlas: String,
    pub landmark_xz: [f32; 2],
    #[serde(default)]
    pub origin_elevation_m: Option<f32>,
    #[serde(skip)]
    businesses: Vec<([f32; 2], usize)>,
}

impl UrbanSurfaceMaterials {
    pub fn from_config(config: &serde_json::Value, project: &Path) -> Option<Self> {
        let mut materials: Self =
            serde_json::from_value(config["surface_materials"].clone()).ok()?;
        if materials.windows.is_empty() {
            return None;
        }
        if let Some(file) = config["surface_materials"]["traffic_signage_catalog"].as_str() {
            #[derive(Deserialize)]
            struct Catalog {
                tiles: std::collections::HashMap<String, serde_json::Value>,
            }
            if let Some(catalog) = std::fs::read(project.join(file))
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Catalog>(&bytes).ok())
            {
                materials.signage_tiles = std::sync::Arc::new(catalog.tiles);
            }
        }
        if let Some(file) = config["surface_materials"]["business_catalog"].as_str() {
            let catalog = std::fs::read(project.join(file)).ok().and_then(|bytes| {
                serde_json::from_slice::<Vec<NormalizedBusinessPoi>>(&bytes).ok()
            });
            for record in catalog.into_iter().flatten() {
                if record.floor_level == 0
                    && !record.uncertain_position
                    && record.confidence >= 0.75
                    && record.status == BusinessOperationalStatus::Active
                {
                    use BusinessCategory::*;
                    let cell = match record.category {
                        Ristorante | Pizzeria => 0,
                        Bar => 1,
                        Abbigliamento => 2,
                        Servizi => 3,
                        Supermercato => 4,
                        Banca => 5,
                        Farmacia => 6,
                        Tabaccheria => 7,
                        Parrucchiere => 8,
                        Panificio => 9,
                        Libreria => 10,
                        Ferramenta => 11,
                        Autofficina => 12,
                        NegozioMusica => 13,
                        Palestra => 14,
                    };
                    let cell = match record.subcategory.as_str() {
                        "post_office" | "post_depot" => 16,
                        "caf" | "tax_advisor" => 17,
                        "office" | "estate_agent" | "administrative" => 18,
                        "greengrocer" => 19,
                        _ => cell,
                    };
                    materials.businesses.push((record.pos_xz, cell));
                }
            }
        }
        Some(materials)
    }
}

pub(crate) struct CommercialSurfaces<'a> {
    materials: &'a UrbanSurfaceMaterials,
    finishes: std::collections::BTreeMap<String, MeshData>,
    signs: MeshData,
    entrances: MeshData,
    shutters: MeshData,
    storefronts: MeshData,
}

impl<'a> CommercialSurfaces<'a> {
    pub fn new(materials: &'a UrbanSurfaceMaterials) -> Self {
        let new_mesh = |name, material: &String| {
            let mut mesh = MeshData::new(name, Vec::new(), Vec::new());
            mesh.material_name.clone_from(material);
            mesh
        };
        Self {
            materials,
            finishes: materials
                .finishes
                .iter()
                .map(|(role, name)| {
                    (
                        role.clone(),
                        material_mesh(&format!("urban_finish_{role}"), name),
                    )
                })
                .collect(),
            signs: new_mesh("urban_shop_signs", &materials.sign_atlas),
            entrances: new_mesh("urban_entrances", &materials.entrance_atlas),
            shutters: new_mesh("urban_shop_shutters", &materials.shutter_atlas),
            storefronts: new_mesh("urban_shop_windows", &materials.storefront_atlas),
        }
    }

    /// Select stable bays from their coordinates; tile order and building budgets vary between requests.
    pub fn storefront(&mut self, center: Vec3, rotation: Quat) -> bool {
        let normal = rotation * Vec3::Z;
        let tangent = rotation * Vec3::X;
        let sign_center = center + Vec3::Y * 1.86 + normal * 0.10;
        let landmark = (sign_center.x - self.materials.landmark_xz[0])
            .hypot(sign_center.z - self.materials.landmark_xz[1])
            < 0.4;
        let point = |v: f32| (v * 10.0).round() as i32 as u32 as u64;
        let seed = crate::building_grammar::hash_u64(point(center.x) << 32 | point(center.z));
        let poi = self
            .materials
            .businesses
            .iter()
            .filter_map(|(pos, category)| {
                let delta = Vec3::new(pos[0] - center.x, 0.0, pos[1] - center.z);
                let depth = delta.dot(normal);
                (delta.dot(tangent).abs() <= 1.5 && (-2.0..=4.0).contains(&depth))
                    .then_some((delta.length_squared(), *category))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if !landmark && poi.is_none() && seed % 9 != 0 {
            return false;
        }
        let category = if landmark {
            15
        } else {
            let fallback = (seed >> 8) as usize % 19;
            poi.map_or(
                if fallback >= 15 {
                    fallback + 1
                } else {
                    fallback
                },
                |(_, category)| category,
            )
        };
        atlas_quad(
            &mut self.signs,
            sign_center + normal * 0.06,
            rotation,
            [1.15, 0.35],
            [4, 5],
            category,
        );
        let front = center + normal * 0.10;
        if !landmark && seed % 5 == 0 {
            atlas_quad(
                &mut self.shutters,
                front,
                rotation,
                [1.02, 1.12],
                [2, 2],
                (seed >> 32) as usize % 4,
            );
        } else {
            let window = match category {
                0 | 1 | 4 | 9 | 15 | 19 => 0,
                2 | 8 => 1,
                11 | 12 => 2,
                _ => 3,
            };
            atlas_quad(
                &mut self.storefronts,
                front,
                rotation,
                [1.02, 1.12],
                [2, 2],
                window,
            );
        }
        true
    }

    pub fn entrance(&mut self, center: Vec3, rotation: Quat, height: f32, frontage: f32) {
        let seed = crate::building_grammar::hash_u64(
            ((center.x.to_bits() as u64) << 32) | center.z.to_bits() as u64,
        );
        let styles: &[usize] = if height <= 8.0 && frontage >= 9.0 {
            &[0, 1, 5, 6, 7]
        } else if height >= 16.0 {
            &[1, 2, 3, 4, 5]
        } else {
            &[0, 1, 2, 3, 4, 6]
        };
        let cell = styles[seed as usize % styles.len()];
        let threshold = match cell {
            4 | 5 => "threshold_limestone",
            3 | 7 => "threshold_terrazzo",
            0 | 6 => "threshold_dark_stone",
            _ => "threshold_ceramic",
        };
        self.finish_box(
            threshold,
            center - Vec3::Y * 1.24 + rotation * Vec3::Z * 0.18,
            Vec3::new(0.7, 0.045, 0.19),
            rotation,
        );
        atlas_quad(
            &mut self.entrances,
            center + rotation * Vec3::Z * 0.10,
            rotation,
            [0.62, 1.22],
            [4, 2],
            cell,
        );
    }

    pub fn finish(&mut self, role: &str) -> Option<&mut MeshData> {
        self.finishes.get_mut(role)
    }

    pub fn finish_box(&mut self, role: &str, center: Vec3, half: Vec3, rotation: Quat) -> bool {
        let Some(mesh) = self.finish(role) else {
            return false;
        };
        crate::urban_tile_importer::append_surface_box(mesh, center, half, rotation, [1.; 4]);
        true
    }

    pub fn into_meshes(self) -> Vec<MeshData> {
        let mut meshes = vec![self.signs, self.shutters, self.storefronts, self.entrances];
        meshes.extend(self.finishes.into_values());
        for mesh in &mut meshes {
            mesh.recalculate_bounds();
        }
        meshes
    }
}

fn atlas_quad(
    mesh: &mut MeshData,
    center: Vec3,
    rotation: Quat,
    half: [f32; 2],
    grid: [usize; 2],
    cell: usize,
) {
    let base = mesh.vertices.len() as u32;
    let normal = (rotation * Vec3::Z).to_array();
    let column = (cell % grid[0]) as f32;
    let row = (cell / grid[0]) as f32;
    for (x, y, u, v) in [
        (-1., -1., 0.025, 0.975),
        (1., -1., 0.975, 0.975),
        (1., 1., 0.975, 0.025),
        (-1., 1., 0.025, 0.025),
    ] {
        mesh.vertices.push(Vertex {
            position: (center + rotation * Vec3::new(x * half[0], y * half[1], 0.)).to_array(),
            normal,
            uv: [(column + u) / grid[0] as f32, (row + v) / grid[1] as f32],
            color: [1.; 4],
        });
    }
    mesh.indices
        .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
}

pub(crate) fn material_mesh(name: &str, material: &str) -> MeshData {
    let mut mesh = MeshData::new(name, Vec::new(), Vec::new());
    mesh.material_name = material.to_owned();
    mesh
}

pub(crate) fn facade_variant(seed: u64, height: f32, area: f32) -> usize {
    use crate::building_grammar::{resolve_building_grammar, BuildingArchetype::*};
    let styles: &[usize] = match resolve_building_grammar(seed, height, area, None).archetype {
        PalazzoBarocco | PalazzoOttocentesco | ChiesaMonumentale | EdificioIstituzionale => {
            &[0, 3, 4, 6]
        }
        PalazzoLiberty | VillaSignorile | PalazzinaTradizionale => &[0, 1, 2, 3, 4],
        MagazzinoOfficina => &[5, 7],
        CondominioAnni60 | CondominioAnni70 => &[0, 2, 5, 6, 7],
        EdificioPopolare | EdificioCommercialeMisto => &[0, 1, 2, 3, 5, 7],
    };
    styles[(crate::building_grammar::hash_u64(seed) >> 17) as usize % styles.len()]
}

/// Reuse the tile's surveyed raised polygon rings and curb polylines, including
/// courtyard holes. Heights follow the triangles of the active collision terrain.
pub(crate) fn add_sidewalks(
    streets: &serde_json::Value,
    origin: [f32; 2],
    terrain: &MeshData,
    sidewalks: &mut MeshData,
    curbs: &mut MeshData,
) {
    let bounds = terrain.aabb();
    let cols = terrain.vertices.len().isqrt();
    let step = (bounds.max.x - bounds.min.x) / (cols - 1) as f32;
    let height = |x: f32, z: f32| {
        let u = ((x - bounds.min.x) / step).clamp(0.0, (cols - 1) as f32);
        let v = ((z - bounds.min.z) / step).clamp(0.0, (cols - 1) as f32);
        let col = (u as usize).min(cols - 2);
        let row = (v as usize).min(cols - 2);
        let dx = u - col as f32;
        let dz = v - row as f32;
        let i = row * cols + col;
        let get = |i: usize| terrain.vertices[i].position[1];
        if dx + dz <= 1.0 {
            get(i) + dx * (get(i + 1) - get(i)) + dz * (get(i + cols) - get(i))
        } else {
            let d = get(i + cols + 1);
            d + (1.0 - dx) * (get(i + cols) - d) + (1.0 - dz) * (get(i + 1) - d)
        }
    };
    let points = |ring: &serde_json::Value| -> Vec<[f32; 2]> {
        ring.as_array()
            .into_iter()
            .flat_map(|values| values.chunks_exact(2))
            .filter_map(|pair| {
                Some([
                    pair[0].as_f64()? as f32 - origin[0],
                    pair[1].as_f64()? as f32 - origin[1],
                ])
            })
            .collect()
    };
    let overlaps = |pts: &[[f32; 2]]| {
        !pts.is_empty()
            && !pts.iter().all(|p| p[0] < bounds.min.x)
            && !pts.iter().all(|p| p[0] > bounds.max.x)
            && !pts.iter().all(|p| p[1] < bounds.min.z)
            && !pts.iter().all(|p| p[1] > bounds.max.z)
    };
    let vertex = |x: f32, z: f32, lift: f32, uv| Vertex {
        position: [x, height(x, z) + lift, z],
        normal: [0., 1., 0.],
        uv,
        color: [1.; 4],
    };
    for polygon in streets["raised"].as_array().into_iter().flatten() {
        let Some(rings) = polygon.as_array() else {
            continue;
        };
        let Some(first) = rings.first() else { continue };
        let mut outer = points(first);
        if outer.len() < 3 || !overlaps(&outer) {
            continue;
        }
        let mut holes = Vec::new();
        for hole in rings.iter().skip(1) {
            let ring = points(hole);
            if ring.len() >= 3 {
                holes.push(outer.len());
                outer.extend(ring);
            }
        }
        let flat: Vec<_> = outer.iter().flatten().map(|c| *c as f64).collect();
        let Ok(tris) = earcutr::earcut(&flat, &holes, 2) else {
            continue;
        };
        let base = sidewalks.vertices.len() as u32;
        sidewalks.vertices.extend(
            outer
                .iter()
                .map(|&[x, z]| vertex(x, z, 0.18, [x / 1.8, z / 1.8])),
        );
        for tri in tris.chunks_exact(3) {
            let [a, b, c] = [outer[tri[0]], outer[tri[1]], outer[tri[2]]];
            let signed = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            let order = if signed > 0. {
                [tri[0], tri[2], tri[1]]
            } else {
                [tri[0], tri[1], tri[2]]
            };
            sidewalks.indices.extend(order.map(|idx| base + idx as u32));
        }
    }
    for line in streets["curbs"].as_array().into_iter().flatten() {
        let line = points(line);
        for segment in line.windows(2) {
            if !overlaps(segment) {
                continue;
            }
            let [ax, az] = segment[0];
            let [bx, bz] = segment[1];
            let dx = bx - ax;
            let dz = bz - az;
            let len = dx.hypot(dz);
            if len < 0.1 {
                continue;
            }
            let nx = -dz * 0.105 / len;
            let nz = dx * 0.105 / len;
            let base = curbs.vertices.len() as u32;
            curbs.vertices.extend([
                vertex(ax - nx, az - nz, 0.20, [0., 0.]),
                vertex(ax + nx, az + nz, 0.20, [1., 0.]),
                vertex(bx + nx, bz + nz, 0.20, [1., len]),
                vertex(bx - nx, bz - nz, 0.20, [0., len]),
            ]);
            curbs
                .indices
                .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storefront_panels_share_exact_uv_cells_and_keep_one_landmark() {
        let materials = UrbanSurfaceMaterials {
            windows: Default::default(),
            finishes: Default::default(),
            facades: Default::default(),
            sidewalk: String::new(),
            curb: String::new(),
            railings: String::new(),
            sign_atlas: String::new(),
            entrance_atlas: String::new(),
            traffic_sign_atlas: None,
            signage_tiles: Default::default(),
            shutter_atlas: String::new(),
            storefront_atlas: String::new(),
            landmark_xz: [0., 0.1],
            origin_elevation_m: None,
            businesses: vec![([30., 0.], 16)],
        };
        let mut batch = CommercialSurfaces::new(&materials);
        assert!(batch.storefront(Vec3::ZERO, Quat::IDENTITY));
        assert!(batch.storefront(Vec3::X * 30., Quat::IDENTITY));
        let occupied = |quad: &[Vertex]| {
            let cell = |v: &Vertex| (v.uv[0] * 4.) as usize + 4 * (v.uv[1] * 5.) as usize;
            let first = cell(&quad[0]);
            assert!(quad.iter().all(|v| cell(v) == first));
            first
        };
        assert_eq!(
            batch
                .signs
                .vertices
                .chunks_exact(4)
                .map(occupied)
                .collect::<Vec<_>>(),
            [15, 16]
        );
        assert_eq!(
            batch.shutters.triangle_count() + batch.storefronts.triangle_count(),
            4
        );
    }

    #[test]
    fn surveyed_sidewalk_holes_stay_open_and_face_up() {
        let terrain = MeshData::plane(10., 10., 1);
        let streets = serde_json::json!({"raised":[[[-4,-4,4,-4,4,4,-4,4], [-1,-1,-1,1,1,1,1,-1]]],
            "curbs":[[-4,-4,4,-4]]});
        let mut sidewalks = material_mesh("walk", "concrete");
        let mut curbs = material_mesh("curb", "stone");
        add_sidewalks(&streets, [0., 0.], &terrain, &mut sidewalks, &mut curbs);
        let area: f32 = sidewalks
            .indices
            .chunks_exact(3)
            .map(|t| {
                let p = |i: usize| Vec3::from_array(sidewalks.vertices[t[i] as usize].position);
                let area = (p(1) - p(0)).cross(p(2) - p(0)).y * 0.5;
                assert!(area > 0.);
                area
            })
            .sum();
        assert!((area - 60.).abs() < 0.001);
        assert_eq!(curbs.triangle_count(), 2);
    }
}
