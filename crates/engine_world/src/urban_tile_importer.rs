//! Generic Open-Data Urban LiDAR Tile Importer & Architectural Mesh Builder (`engine_world::urban_tile_importer`).
//!
//! Reads standard tiled municipal LiDAR + volumetric building + road JSON tiles
//! (compatible with CC BY 4.0 / ODbL / MIT open city datasets) and generates:
//! - Real LiDAR terrain mesh centered at `(0, 0, 0)` with exact elevation relief
//! - Real extruded building meshes with world-space facade UVs (aligned per story/window) & roof slabs
//! - Real asphalt road ribbon meshes + 2D road segments for live Minimap rendering
//! - Sculpted procedural prop meshes (e.g. V-shape electric guitar).

use anyhow::Result;
use engine_core::mesh::{MeshData, Vertex};
use glam::Vec3;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

#[path = "urban_traffic_faces.rs"]
mod traffic_faces;

pub struct ImportedUrbanDistrict {
    pub terrain_mesh: MeshData,
    pub buildings_by_mat: Vec<(String, MeshData)>, // Batched per architectural material for ultra-fast GPU draw calls!
    pub roofs_mesh: MeshData,
    pub roads_mesh: MeshData,
    pub props_mesh: MeshData,
    pub fences_mesh: MeshData,
    pub arch_components_mesh: MeshData, // Single-source-of-truth validated 3D balconies, railings & cornices!
    pub surface_meshes: Vec<MeshData>,
    pub arch_audit: crate::building_arch::BuildingAuditReport,
    pub road_segments_2d: Vec<([f32; 2], [f32; 2])>,
    pub building_footprints_2d: Vec<Vec<[f32; 2]>>,
    pub building_count: usize,
    pub road_count: usize,
    pub base_elevation_m: f32,
}

/// Samples bilinear elevation from the tile's LiDAR `near` height grid.
fn sample_lidar_grid(near: &Value, wx: f32, wz: f32, default_y: f32) -> f32 {
    let x0 = near["x0"].as_f64().unwrap_or(0.0) as f32;
    let z0 = near["z0"].as_f64().unwrap_or(0.0) as f32;
    let step = near["s"].as_f64().unwrap_or(10.0) as f32;
    let nx = near["nx"].as_u64().unwrap_or(0) as usize;
    let nz = near["nz"].as_u64().unwrap_or(0) as usize;
    let Some(h_arr) = near["h"].as_array() else {
        return default_y;
    };
    if nx < 2 || nz < 2 || h_arr.len() < nx * nz {
        return default_y;
    }
    let fx = ((wx - x0) / step).clamp(0.0, (nx - 1) as f32);
    let fz = ((wz - z0) / step).clamp(0.0, (nz - 1) as f32);
    let ix = (fx.floor() as usize).min(nx - 2);
    let iz = (fz.floor() as usize).min(nz - 2);
    let tx = fx - ix as f32;
    let tz = fz - iz as f32;
    let get = |x: usize, z: usize| h_arr[z * nx + x].as_f64().unwrap_or(default_y as f64) as f32;
    let h00 = get(ix, iz);
    let h10 = get(ix + 1, iz);
    let h01 = get(ix, iz + 1);
    let h11 = get(ix + 1, iz + 1);
    let hx0 = h00 + (h10 - h00) * tx;
    let hx1 = h01 + (h11 - h01) * tx;
    hx0 + (hx1 - hx0) * tz
}

/// Imports one or multiple real urban LiDAR + building + road JSON tiles centered at `center_xz`
/// within `radius_m`, batching buildings by architectural facade material into minimal draw calls
/// for 60–120 FPS Vulkan performance across an entire city!
pub fn import_urban_lidar_tile(
    tile_json: &str,
    center_xz: [f32; 2],
    radius_m: f32,
    max_buildings: usize,
) -> Result<ImportedUrbanDistrict> {
    import_urban_lidar_tiles(&[tile_json.to_string()], center_xz, radius_m, max_buildings)
}

/// Multi-tile city importer: merges an entire neighborhood/city of LiDAR tiles into 6 batched GPU meshes.
pub fn import_urban_lidar_tiles(
    tile_jsons: &[String],
    center_xz: [f32; 2],
    radius_m: f32,
    max_buildings: usize,
) -> Result<ImportedUrbanDistrict> {
    import_urban_lidar_tiles_at(tile_jsons, center_xz, [0.0, 0.0], radius_m, max_buildings)
}

pub fn import_urban_lidar_tiles_at(
    tile_jsons: &[String],
    center_xz: [f32; 2],
    viewer_local_xz: [f32; 2],
    radius_m: f32,
    max_buildings: usize,
) -> Result<ImportedUrbanDistrict> {
    let mut parsed_tiles = Vec::with_capacity(tile_jsons.len());
    for tj in tile_jsons {
        if let Ok(v) = serde_json::from_str::<Value>(tj) {
            parsed_tiles.push(Arc::new(v));
        }
    }
    build_urban_district(
        &parsed_tiles,
        center_xz,
        viewer_local_xz,
        radius_m,
        max_buildings,
        None,
        &|| false,
    )
}

fn build_urban_district(
    parsed_tiles: &[Arc<Value>],
    center_xz: [f32; 2],
    viewer_local_xz: [f32; 2],
    radius_m: f32,
    max_buildings: usize,
    surface_materials: Option<&crate::urban_surfaces::UrbanSurfaceMaterials>,
    cancelled: &impl Fn() -> bool,
) -> Result<ImportedUrbanDistrict> {
    anyhow::ensure!(
        !parsed_tiles.is_empty(),
        "No valid urban LiDAR tile JSONs provided"
    );
    let primary_near = &parsed_tiles[0]["near"];
    let sample_multi = |wx: f32, wz: f32, def_y: f32| -> f32 {
        for t in parsed_tiles {
            let n = &t["near"];
            let x0 = n["x0"].as_f64().unwrap_or(1e9) as f32;
            let z0 = n["z0"].as_f64().unwrap_or(1e9) as f32;
            let s = n["s"].as_f64().unwrap_or(10.0) as f32;
            let nx = n["nx"].as_u64().unwrap_or(0) as f32;
            let nz = n["nz"].as_u64().unwrap_or(0) as f32;
            if wx >= x0 && wx <= x0 + nx * s && wz >= z0 && wz <= z0 + nz * s {
                return sample_lidar_grid(n, wx, wz, def_y);
            }
        }
        sample_lidar_grid(primary_near, wx, wz, def_y)
    };
    let base_y = surface_materials
        .and_then(|m| m.origin_elevation_m)
        .unwrap_or_else(|| {
            sample_multi(
                center_xz[0] + viewer_local_xz[0],
                center_xz[1] + viewer_local_xz[1],
                46.5,
            )
        });

    // 1. Build Real Multi-Tile LiDAR Terrain Mesh within radius_m (+ margin)
    let grid_half = radius_m + 40.0;
    let cells = 52usize;
    let step = (grid_half * 2.0) / cells as f32;
    let mut t_verts = Vec::with_capacity((cells + 1) * (cells + 1));
    let mut t_idx = Vec::with_capacity(cells * cells * 6);
    for gz in 0..=cells {
        for gx in 0..=cells {
            let lx = viewer_local_xz[0] - grid_half + gx as f32 * step;
            let lz = viewer_local_xz[1] - grid_half + gz as f32 * step;
            let elev = sample_multi(center_xz[0] + lx, center_xz[1] + lz, base_y) - base_y;
            let dx = lx - viewer_local_xz[0];
            let dz = lz - viewer_local_xz[1];
            let dist = if surface_materials.is_some() {
                lx.hypot(lz)
            } else {
                (dx * dx + dz * dz).sqrt()
            };
            let blend = ((dist - 22.0) / 35.0).clamp(0.0, 1.0);
            let y = elev * blend * 0.35;
            t_verts.push(Vertex {
                position: [lx, y, lz],
                normal: [0.0, 1.0, 0.0],
                uv: [lx / 4.0, lz / 4.0],
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
    }
    let row = cells + 1;
    for gz in 0..cells {
        for gx in 0..cells {
            let a = (gz * row + gx) as u32;
            let b = a + 1;
            let c = ((gz + 1) * row + gx) as u32;
            let d = c + 1;
            t_idx.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let mut terrain_mesh = MeshData::new("urban_lidar_terrain", t_verts, t_idx);
    terrain_mesh.material_name = "mat_piazza_stone".into();
    terrain_mesh.recalculate_normals();

    // 2. Build Batched Real Polygon Buildings across ALL tiles (3 alternating Mediterranean facade materials!)
    let mat_names = [
        "mat_facade_ochre",
        "mat_facade_terracotta",
        "mat_facade_cream",
    ];
    let mut b_verts: [Vec<Vertex>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut b_idx: [Vec<u32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut r_verts: Vec<Vertex> = Vec::new();
    let mut r_idx: Vec<u32> = Vec::new();
    let mut building_footprints_2d: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut facade_plans = Vec::new();
    let mut arch_buildings: Vec<crate::building_arch::ArchBuilding> = Vec::new();
    let arch_profile = crate::building_arch::ArchitecturalStyleProfile::default();
    let mut grammar_detail_v: Vec<Vertex> = Vec::new();
    let mut grammar_detail_i: Vec<u32> = Vec::new();
    let mesh_group = |materials: &[String], name: &str| {
        materials
            .iter()
            .enumerate()
            .map(|(i, material)| {
                crate::urban_surfaces::material_mesh(&format!("{name}_{i}"), material)
            })
            .collect::<Vec<_>>()
    };
    let mut windows = surface_materials.map(|m| mesh_group(&m.windows, "urban_window_panes"));
    let mut facades = surface_materials.map(|m| mesh_group(&m.facades, "urban_facade"));

    let mut railing_mesh = MeshData::new("urban_balcony_railings", Vec::new(), Vec::new());
    let mut commercial = surface_materials.map(crate::urban_surfaces::CommercialSurfaces::new);
    let mut variety_report = crate::building_grammar::VarietyReport::default();
    let mut prev_archetype: Option<crate::building_grammar::BuildingArchetype> = None;
    let mut invalid_fp_repaired = 0usize;
    let mut building_count = 0usize;

    for tile_root in parsed_tiles {
        anyhow::ensure!(!cancelled(), "District refresh superseded");
        if let Some(buildings) = tile_root["buildings"].as_array() {
            for (bi, b) in buildings.iter().enumerate() {
                anyhow::ensure!(!cancelled(), "District refresh superseded");
                if building_count >= max_buildings {
                    break;
                }
                let Some(p_arr) = b["p"].as_array() else {
                    continue;
                };
                if p_arr.len() < 6 {
                    continue;
                }
                let mut poly = Vec::with_capacity(p_arr.len() / 2);
                let mut cx = 0.0f32;
                let mut cz = 0.0f32;
                for pair in p_arr.chunks_exact(2) {
                    let lx = pair[0].as_f64().unwrap_or(0.0) as f32 - center_xz[0];
                    let lz = pair[1].as_f64().unwrap_or(0.0) as f32 - center_xz[1];
                    cx += lx;
                    cz += lz;
                    poly.push([lx, lz]);
                }
                if poly.len() < 3 {
                    continue;
                }
                cx /= poly.len() as f32;
                cz /= poly.len() as f32;
                let dist = (cx - viewer_local_xz[0]).hypot(cz - viewer_local_xz[1]);
                let spawn_distance = if surface_materials.is_some() {
                    cx.hypot(cz)
                } else {
                    dist
                };
                if dist > radius_m || spawn_distance < 14.0 {
                    continue;
                }

                let h = (b["h"].as_f64().unwrap_or(12.0) as f32).clamp(4.0, 34.0);
                let ground_off = (sample_multi(center_xz[0] + cx, center_xz[1] + cz, base_y)
                    - base_y)
                    * ((spawn_distance - 22.0) / 35.0).clamp(0.0, 1.0)
                    * 0.35;
                let y0 = ground_off - 0.6;
                let y1 = ground_off + h;

                let mut signed_area = 0.0f32;
                for i in 0..poly.len() {
                    let p0 = poly[i];
                    let p1 = poly[(i + 1) % poly.len()];
                    signed_area += (p0[0] * p1[1]) - (p1[0] * p0[1]);
                }
                if signed_area > 0.0 {
                    poly.reverse();
                }

                let footprint_area = (signed_area.abs() * 0.5).max(12.0);
                let stable_seed = ((cx.to_bits() as u64) << 32) | cz.to_bits() as u64;
                let aligned = surface_materials.is_some();
                let b_seed = if aligned {
                    stable_seed
                } else {
                    stable_seed ^ building_count as u64
                };
                let spec = crate::building_grammar::resolve_building_grammar(
                    b_seed,
                    h,
                    footprint_area,
                    if aligned { None } else { prev_archetype },
                );
                prev_archetype = Some(spec.archetype);
                variety_report.total_buildings += 1;
                *variety_report
                    .archetype_counts
                    .entry(format!("{:?}", spec.archetype))
                    .or_insert(0) += 1;

                let bucket = (bi + building_count) % 3;
                // Surveyed apartment block on the north side of Piazza Noce.
                let olive = (b["id"].as_str() == Some("w279177254"))
                    .then(|| {
                        commercial
                            .as_mut()
                            .and_then(|s| s.finish("piazza_olive_facade"))
                    })
                    .flatten();
                let (vbuf, ibuf) = if let Some(mesh) = olive {
                    (&mut mesh.vertices, &mut mesh.indices)
                } else if let Some(meshes) = &mut facades {
                    let mesh = &mut meshes
                        [crate::urban_surfaces::facade_variant(stable_seed, h, footprint_area)];
                    (&mut mesh.vertices, &mut mesh.indices)
                } else {
                    (&mut b_verts[bucket], &mut b_idx[bucket])
                };

                crate::building_grammar::emit_grammar_facade_walls(
                    &poly, y0, y1, &spec, vbuf, ibuf,
                );

                let roof_role = match spec.roof_style {
                    crate::building_grammar::RoofStyle::PitchedTerracotta
                    | crate::building_grammar::RoofStyle::HipRoofTerracotta => "roof_clay",
                    crate::building_grammar::RoofStyle::IndustrialLowParapet => "roof_zinc",
                    _ => "roof_terrace",
                };
                let (roof_vertices, roof_indices) =
                    match commercial.as_mut().and_then(|s| s.finish(roof_role)) {
                        Some(mesh) => (&mut mesh.vertices, &mut mesh.indices),
                        None => (&mut r_verts, &mut r_idx),
                    };
                let v_dist = dist;
                let is_lod0 = v_dist < 175.0;
                crate::building_grammar::emit_grammar_roof(
                    &poly,
                    [cx, cz],
                    y1,
                    b_seed,
                    &spec,
                    is_lod0,
                    roof_vertices,
                    roof_indices,
                    &mut grammar_detail_v,
                    &mut grammar_detail_i,
                    &mut variety_report,
                );
                if is_lod0 && !aligned {
                    crate::building_grammar::emit_facade_details_with_panes(
                        &poly,
                        y0,
                        y1,
                        b_seed,
                        &spec,
                        &mut grammar_detail_v,
                        &mut grammar_detail_i,
                        &mut variety_report,
                        windows.as_mut().map(|meshes| {
                            let index = (crate::building_grammar::hash_u64(stable_seed) >> 31)
                                as usize
                                % meshes.len();
                            &mut meshes[index]
                        }),
                        commercial.as_mut(),
                        None,
                    );
                }
                building_footprints_2d.push(poly.clone());
                // Generate validated 3D balconies on ALL compatible streamed buildings across the map
                // (excluding industrial warehouses and monumental churches, and adapting style per archetype!)
                let balcony_compatible = h >= 5.5
                    && !matches!(
                        spec.archetype,
                        crate::building_grammar::BuildingArchetype::MagazzinoOfficina
                            | crate::building_grammar::BuildingArchetype::ChiesaMonumentale
                    );
                if (balcony_compatible || aligned) && v_dist < 360.0 {
                    let mut b_profile = arch_profile.clone();
                    b_profile.floor_height_m = spec.floor_h;
                    b_profile.ground_floor_height_m = spec.ground_floor_h;
                    b_profile.slab_color = spec.trim_tint;
                    b_profile.balcony_kind = if spec.has_continuous_balcony {
                        crate::building_arch::BalconyKind::Continuous
                    } else if matches!(
                        spec.archetype,
                        crate::building_grammar::BuildingArchetype::CondominioAnni70
                            | crate::building_grammar::BuildingArchetype::EdificioPopolare
                    ) {
                        crate::building_arch::BalconyKind::MasonryParapet
                    } else {
                        crate::building_arch::BalconyKind::IronRailing
                    };
                    if let Some((ab, rep)) = crate::building_arch::build_arch_building(
                        &if aligned {
                            format!("urban_bldg_{stable_seed:016x}")
                        } else {
                            format!("urban_bldg_{}", building_count)
                        },
                        &poly,
                        if aligned { y0 } else { ground_off },
                        if aligned { y1 - y0 } else { h },
                        &b_profile,
                    ) {
                        if rep {
                            invalid_fp_repaired += 1;
                        }
                        if aligned {
                            facade_plans.push((
                                b_profile,
                                spec,
                                stable_seed,
                                is_lod0,
                                balcony_compatible,
                            ));
                        }
                        arch_buildings.push(ab);
                    }
                }
                building_count += 1;
            }
        }
    }

    let mut buildings_by_mat = Vec::new();
    for (i, mat) in mat_names.iter().enumerate() {
        let mut m = MeshData::new(
            format!("urban_buildings_{}", mat),
            std::mem::take(&mut b_verts[i]),
            std::mem::take(&mut b_idx[i]),
        );
        m.material_name = (*mat).to_string();
        buildings_by_mat.push(((*mat).to_string(), m));
    }
    let mut roofs_mesh = MeshData::new("urban_building_roofs", r_verts, r_idx);
    roofs_mesh.material_name = "mat_palermo_terracotta".into();

    // 3. Build Real Asphalt Road Ribbons across ALL tiles + 2D Minimap Road Segments
    let mut rd_verts = Vec::new();
    let mut rd_idx = Vec::new();
    let mut traffic_mesh = surface_materials
        .and_then(|m| m.traffic_sign_atlas.as_deref())
        .map(|material| crate::urban_surfaces::material_mesh("urban_traffic_sign_faces", material));
    let mut road_segments_2d = Vec::new();
    let mut road_count = 0usize;

    for tile_root in parsed_tiles {
        anyhow::ensure!(!cancelled(), "District refresh superseded");
        if let Some(roads) = tile_root["roads"].as_array() {
            for r in roads {
                let Some(p_arr) = r["p"].as_array() else {
                    continue;
                };
                if p_arr.len() < 4 {
                    continue;
                }
                let half_w = (r["w"].as_f64().unwrap_or(6.0) as f32 * 0.5).clamp(2.2, 7.0);
                let pts: Vec<[f32; 2]> = p_arr
                    .chunks_exact(2)
                    .map(|c| {
                        [
                            c[0].as_f64().unwrap_or(0.0) as f32 - center_xz[0],
                            c[1].as_f64().unwrap_or(0.0) as f32 - center_xz[1],
                        ]
                    })
                    .collect();
                let mut added_any = false;
                for seg in pts.windows(2) {
                    let a = seg[0];
                    let b = seg[1];
                    let mx = (a[0] + b[0]) * 0.5;
                    let mz = (a[1] + b[1]) * 0.5;
                    if (mx - viewer_local_xz[0]).hypot(mz - viewer_local_xz[1]) > radius_m + 15.0 {
                        continue;
                    }
                    let dx = b[0] - a[0];
                    let dz = b[1] - a[1];
                    let len = (dx * dx + dz * dz).sqrt();
                    if len < 0.3 {
                        continue;
                    }
                    let rx = -dz / len * half_w;
                    let rz = dx / len * half_w;
                    let ya = (sample_multi(center_xz[0] + a[0], center_xz[1] + a[1], base_y)
                        - base_y)
                        * (((a[0] * a[0] + a[1] * a[1]).sqrt() - 22.0) / 35.0).clamp(0.0, 1.0)
                        * 0.35
                        + 0.08;
                    let yb = (sample_multi(center_xz[0] + b[0], center_xz[1] + b[1], base_y)
                        - base_y)
                        * (((b[0] * b[0] + b[1] * b[1]).sqrt() - 22.0) / 35.0).clamp(0.0, 1.0)
                        * 0.35
                        + 0.08;
                    let road_kind = r["k"].as_str().unwrap_or("");
                    let road_role = match road_kind {
                        "pedestrian" | "living_street" => Some("road_setts"),
                        "primary" | "secondary" if half_w >= 3.0 => Some("road_edge_lines"),
                        _ if crate::building_grammar::hash_u64(
                            ((a[0].to_bits() as u64) << 32) | a[1].to_bits() as u64,
                        ) % 7
                            == 0 =>
                        {
                            Some("road_repair")
                        }
                        _ => None,
                    };
                    let (rd_verts, rd_idx) =
                        match road_role.and_then(|role| commercial.as_mut()?.finish(role)) {
                            Some(mesh) => (&mut mesh.vertices, &mut mesh.indices),
                            None => (&mut rd_verts, &mut rd_idx),
                        };
                    let base = rd_verts.len() as u32;
                    let v_len = len / 5.0;
                    rd_verts.push(Vertex {
                        position: [a[0] - rx, ya, a[1] - rz],
                        normal: [0.0, 1.0, 0.0],
                        uv: [0.0, 0.0],
                        color: [1.0; 4],
                    });
                    rd_verts.push(Vertex {
                        position: [a[0] + rx, ya, a[1] + rz],
                        normal: [0.0, 1.0, 0.0],
                        uv: [1.0, 0.0],
                        color: [1.0; 4],
                    });
                    rd_verts.push(Vertex {
                        position: [b[0] + rx, yb, b[1] + rz],
                        normal: [0.0, 1.0, 0.0],
                        uv: [1.0, v_len],
                        color: [1.0; 4],
                    });
                    rd_verts.push(Vertex {
                        position: [b[0] - rx, yb, b[1] - rz],
                        normal: [0.0, 1.0, 0.0],
                        uv: [0.0, v_len],
                        color: [1.0; 4],
                    });
                    rd_idx.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
                    road_segments_2d.push((a, b));

                    // Batched 3D Horizontal Road Markings + Vertical Italian Traffic Signs (within 190m of viewer)
                    let seg_vdist = (mx - viewer_local_xz[0]).hypot(mz - viewer_local_xz[1]);
                    if seg_vdist < 190.0 && len >= 4.0 {
                        let dir_x = dx / len;
                        let dir_z = dz / len;
                        let right_x = -dir_z;
                        let right_z = dir_x;
                        let rot_road = glam::Quat::from_rotation_y(dir_x.atan2(dir_z));
                        let ym = (ya + yb) * 0.5 + 0.035; // lifted 3.5cm above asphalt to avoid z-fighting

                        // 1. Dashed white centerlines on two-lane+ roads
                        if half_w >= 3.0 {
                            let dashes = ((len / 5.5).floor() as usize).clamp(1, 8);
                            for di in 0..dashes {
                                let t = (di as f32 + 0.5) / dashes as f32;
                                let px = a[0] + dx * t;
                                let pz = a[1] + dz * t;
                                push_colored_box(
                                    &mut grammar_detail_v,
                                    &mut grammar_detail_i,
                                    Vec3::new(px, ym, pz),
                                    Vec3::new(0.08, 0.012, 1.15),
                                    rot_road,
                                    [0.95, 0.96, 0.98, 1.0],
                                );
                            }
                        }

                        // 2. Blue paid-parking / white edge stalls along right curb on urban roads
                        if half_w >= 3.4 && len >= 10.0 && (road_count % 2 == 0) {
                            let curb_off = half_w - 0.55;
                            let stall_col = if road_count % 4 == 0 {
                                [0.14, 0.48, 0.94, 1.0] // Strisce blu (sosta a pagamento)
                            } else {
                                [0.92, 0.93, 0.96, 1.0] // Strisce bianche (sosta libera)
                            };
                            push_colored_box(
                                &mut grammar_detail_v,
                                &mut grammar_detail_i,
                                Vec3::new(mx + right_x * curb_off, ym, mz + right_z * curb_off),
                                Vec3::new(0.07, 0.012, (len * 0.36).min(6.0)),
                                rot_road,
                                stall_col,
                            );
                        }

                        // 3. Zebra crosswalk + STOP line + Vertical Italian Sign at road segment end
                        if len >= 9.0 && (road_segments_2d.len() % 3 == 0) {
                            let cw_t = (len - 2.6) / len;
                            let cwx = a[0] + dx * cw_t;
                            let cwz = a[1] + dz * cw_t;
                            let stripes = ((half_w * 2.0 / 0.95).floor() as i32).clamp(3, 8);
                            let cross_y = ya + (yb - ya) * cw_t + 0.035;
                            let center = Vec3::new(cwx, cross_y, cwz);
                            let across = Vec3::new(right_x, 0., right_z);
                            let textured = commercial.as_mut().is_some_and(|s| {
                                s.finish_box(
                                    "crossing_tactile",
                                    center + across * (half_w + 0.65) + Vec3::Y * 0.14,
                                    Vec3::new(0.5, 0.015, 0.7),
                                    rot_road,
                                );
                                s.finish_box(
                                    "gutter_drain",
                                    center
                                        - across * (half_w - 0.30)
                                        - Vec3::new(dir_x, 0., dir_z) * 2.2,
                                    Vec3::new(0.24, 0.014, 0.34),
                                    rot_road,
                                );
                                // The authored bars run along the texture's horizontal axis.
                                s.finish_box(
                                    "crossing_paint",
                                    center,
                                    Vec3::new(1.15, 0.012, half_w - 0.3),
                                    rot_road
                                        * glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
                                )
                            });
                            for si in 0..if textured { 0 } else { stripes } {
                                let off = -half_w
                                    + 0.55
                                    + si as f32
                                        * ((half_w * 2.0 - 1.1) / (stripes.max(2) - 1) as f32);
                                push_colored_box(
                                    &mut grammar_detail_v,
                                    &mut grammar_detail_i,
                                    Vec3::new(cwx + right_x * off, ym, cwz + right_z * off),
                                    Vec3::new(0.22, 0.012, 1.15),
                                    rot_road,
                                    [0.96, 0.97, 0.99, 1.0],
                                );
                            }
                            // STOP line just before crosswalk
                            let st_t = ((len - 4.4) / len).max(0.1);
                            push_colored_box(
                                &mut grammar_detail_v,
                                &mut grammar_detail_i,
                                Vec3::new(
                                    a[0] + dx * st_t + right_x * (half_w * 0.45),
                                    ym,
                                    a[1] + dz * st_t + right_z * (half_w * 0.45),
                                ),
                                Vec3::new(half_w * 0.45, 0.012, 0.20),
                                rot_road,
                                [0.96, 0.97, 0.99, 1.0],
                            );
                            // Vertical Italian Traffic Sign on right sidewalk edge facing oncoming drivers
                            let sx = cwx + right_x * (half_w + 0.48);
                            let sz = cwz + right_z * (half_w + 0.48);
                            let sy = yb;
                            // Give surveyed roadside boards in this tile priority over the procedural pole.
                            let surveyed_nearby = traffic_mesh.is_some()
                                && tile_root["signage"]["signs"]
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .filter_map(object_point_xz)
                                    .any(|(x, z)| {
                                        (x - center_xz[0] - sx).hypot(z - center_xz[1] - sz) < 12.0
                                    });
                            if !surveyed_nearby {
                                // Galvanized steel pole
                                push_colored_box(
                                    &mut grammar_detail_v,
                                    &mut grammar_detail_i,
                                    Vec3::new(sx, sy + 1.35, sz),
                                    Vec3::new(0.035, 1.35, 0.035),
                                    rot_road,
                                    [0.64, 0.66, 0.70, 1.0],
                                );
                                if let Some(mesh) = traffic_mesh.as_mut() {
                                    traffic_faces::TrafficFace::STOP.append(
                                        mesh,
                                        Vec3::new(sx, sy + 2.55, sz),
                                        Vec3::new(-dir_x, 0., -dir_z),
                                    );
                                } else {
                                    // Color-coded Italian sign face (Red STOP / Blue Crosswalk / Red-ring Speed Limit)
                                    let (sign_col, inner_col) = match road_segments_2d.len() % 3 {
                                        0 => ([0.88, 0.12, 0.14, 1.0], [0.98, 0.98, 0.99, 1.0]), // STOP
                                        1 => ([0.10, 0.38, 0.84, 1.0], [0.98, 0.98, 0.99, 1.0]), // Crosswalk / One-Way
                                        _ => ([0.92, 0.16, 0.16, 1.0], [0.97, 0.97, 0.98, 1.0]), // Speed Limit 50/30
                                    };
                                    push_colored_box(
                                        &mut grammar_detail_v,
                                        &mut grammar_detail_i,
                                        Vec3::new(sx, sy + 2.55, sz),
                                        Vec3::new(0.32, 0.32, 0.025),
                                        rot_road,
                                        sign_col,
                                    );
                                    push_colored_box(
                                        &mut grammar_detail_v,
                                        &mut grammar_detail_i,
                                        Vec3::new(
                                            sx - dir_x * 0.028,
                                            sy + 2.55,
                                            sz - dir_z * 0.028,
                                        ),
                                        Vec3::new(0.22, 0.18, 0.01),
                                        rot_road,
                                        inner_col,
                                    );
                                }
                            }
                        }
                    }
                    added_any = true;
                }
                if added_any {
                    road_count += 1;
                }
            }
        }
    }
    let mut roads_mesh = MeshData::new("urban_lidar_roads", rd_verts, rd_idx);
    roads_mesh.material_name = "mat_asphalt_wet".into();

    // 3b. Tile-source props (point instances) and fence polylines, batched into two meshes.
    let mut props_v = Vec::new();
    let mut props_i = Vec::new();
    let mut textured_sign_ids = std::collections::HashSet::new();
    let mut fences_v = Vec::new();
    let mut fences_i = Vec::new();
    for tile_root in parsed_tiles {
        anyhow::ensure!(!cancelled(), "District refresh superseded");
        if traffic_mesh.is_some() {
            for mark in ["controls", "laneMarks"]
                .iter()
                .filter_map(|key| tile_root["signage"][*key].as_array())
                .flatten()
            {
                let Some((wx, wz)) = object_point_xz(mark) else {
                    continue;
                };
                let x = wx - center_xz[0];
                let z = wz - center_xz[1];
                if (x - viewer_local_xz[0]).hypot(z - viewer_local_xz[1]) > radius_m.min(190.0) {
                    continue;
                }
                let fade = ((x.hypot(z) - 22.0) / 35.0).clamp(0.0, 1.0) * 0.35;
                let road_y = (sample_multi(wx, wz, base_y) - base_y) * fade + 0.128;
                traffic_faces::road_marking(
                    mark,
                    Vec3::new(x, road_y, z),
                    &mut props_v,
                    &mut props_i,
                );
            }
        }
        let mapped = tile_root["signage"]["signs"]
            .as_array()
            .filter(|_| traffic_mesh.is_some());
        let props = tile_layer_items(&tile_root["props"]);
        {
            for prop in mapped
                .into_iter()
                .flatten()
                .chain(props.into_iter().flatten())
            {
                let Some((wx, wz)) = object_point_xz(prop) else {
                    continue;
                };
                let lx = wx - center_xz[0];
                let lz = wz - center_xz[1];
                if (lx - viewer_local_xz[0]).hypot(lz - viewer_local_xz[1]) > radius_m {
                    continue;
                }
                let ground = sample_multi(wx, wz, base_y) - base_y;
                let kind = ["kind", "type", "k", "name"]
                    .iter()
                    .find_map(|key| prop[*key].as_str())
                    .unwrap_or("generic")
                    .to_ascii_lowercase();
                if kind == "tree"
                    && crate::noce_square::landmark_tree(lx, lz)
                    && surface_materials.is_some_and(|m| m.finishes.contains_key("piazza_island"))
                {
                    continue;
                }
                if kind == "sign" || kind == "cartello" {
                    let id = prop["oid"].as_i64();
                    if id.is_some_and(|id| textured_sign_ids.contains(&id)) {
                        continue;
                    }
                    if let (Some(mesh), Some(face), Some(normal)) = (
                        traffic_mesh.as_mut(),
                        traffic_faces::TrafficFace::from_source(prop),
                        traffic_faces::facing(prop),
                    ) {
                        let ground = Vec3::new(lx, ground, lz);
                        if prop["mount"].as_str() != Some("wall") {
                            push_colored_box(
                                &mut props_v,
                                &mut props_i,
                                ground + Vec3::Y * 1.275 - normal * 0.04,
                                Vec3::new(0.033, 1.275, 0.033),
                                glam::Quat::IDENTITY,
                                [0.49, 0.54, 0.56, 1.],
                            );
                        }
                        face.append(mesh, ground + Vec3::Y * 2.55, normal);
                        if let Some(id) = id {
                            textured_sign_ids.insert(id);
                        }
                        continue;
                    }
                    // Unrecognized source boards keep the original generic prop.
                    if let Some(id) = id {
                        textured_sign_ids.insert(id);
                    }
                }
                emit_city_prop(
                    &kind,
                    Vec3::new(lx, ground, lz),
                    prop,
                    &mut props_v,
                    &mut props_i,
                );
            }
        }
        if let Some(fences) = tile_layer_items(&tile_root["fences"]) {
            for fence in fences {
                let points = object_polyline_xz(fence);
                let height = fence["height"]
                    .as_f64()
                    .or_else(|| fence["h"].as_f64())
                    .unwrap_or(1.2)
                    .clamp(0.25, 4.0) as f32;
                let thickness = fence["thickness"]
                    .as_f64()
                    .or_else(|| fence["w"].as_f64())
                    .unwrap_or(0.08)
                    .clamp(0.025, 0.4) as f32;
                for segment in points.windows(2) {
                    let [ax, az] = segment[0];
                    let [bx, bz] = segment[1];
                    let a = Vec3::new(ax - center_xz[0], 0.0, az - center_xz[1]);
                    let b = Vec3::new(bx - center_xz[0], 0.0, bz - center_xz[1]);
                    let delta = b - a;
                    let length = delta.x.hypot(delta.z);
                    if length < 0.25
                        || (((a.x + b.x) * 0.5 - viewer_local_xz[0])
                            .hypot((a.z + b.z) * 0.5 - viewer_local_xz[1]))
                            > radius_m + length * 0.5
                    {
                        continue;
                    }
                    let angle = (-delta.z).atan2(delta.x);
                    let rotation = glam::Quat::from_rotation_y(angle);
                    let ground_a = sample_multi(ax, az, base_y) - base_y;
                    let ground_b = sample_multi(bx, bz, base_y) - base_y;
                    let center = (a + b) * 0.5;
                    let base_y_segment = (ground_a + ground_b) * 0.5;
                    let color = [0.42, 0.39, 0.33, 1.0];
                    push_colored_box(
                        &mut fences_v,
                        &mut fences_i,
                        center + Vec3::Y * (base_y_segment + height * 0.48),
                        Vec3::new(length * 0.5, thickness * 0.5, thickness * 0.5),
                        rotation,
                        color,
                    );
                    push_colored_box(
                        &mut fences_v,
                        &mut fences_i,
                        center + Vec3::Y * (base_y_segment + height * 0.90),
                        Vec3::new(length * 0.5, thickness * 0.5, thickness * 0.5),
                        rotation,
                        color,
                    );
                    let post_count = (length / 2.4).ceil().max(1.0) as usize;
                    for post in 0..=post_count {
                        let t = post as f32 / post_count as f32;
                        let x = a.x + delta.x * t;
                        let z = a.z + delta.z * t;
                        let y = ground_a + (ground_b - ground_a) * t;
                        push_colored_box(
                            &mut fences_v,
                            &mut fences_i,
                            Vec3::new(x, y + height * 0.5, z),
                            Vec3::new(thickness * 0.5, height * 0.5, thickness * 0.5),
                            glam::Quat::IDENTITY,
                            [0.34, 0.31, 0.27, 1.0],
                        );
                    }
                }
            }
        }
    }
    let mut props_mesh = MeshData::new("urban_lidar_props", props_v, props_i);
    props_mesh.material_name = "mat_urban_city_vertex".into();
    if let Some(square) = commercial
        .as_mut()
        .filter(|_| surface_materials.is_some_and(|m| m.finishes.contains_key("piazza_island")))
    {
        if viewer_local_xz[0].hypot(viewer_local_xz[1]) <= radius_m + 35.0 {
            let mut ground = crate::noce_square::SquareGround::new(&terrain_mesh, &roads_mesh);
            for tile in parsed_tiles {
                crate::noce_square::survey(
                    &tile["streets"],
                    center_xz,
                    square,
                    &mut props_mesh,
                    &ground,
                );
            }
            ground.register_surfaces(square);
            crate::noce_square::landmarks(square, &mut props_mesh, &ground);
            props_mesh.recalculate_bounds();
        }
    }
    let mut fences_mesh = MeshData::new("urban_lidar_fences", fences_v, fences_i);
    fences_mesh.material_name = "mat_urban_city_vertex".into();

    // 4. Single-Source-of-Truth Validated 3D Balconies, Railings & Cornices (ZERO floating objects!)
    let t_arch = std::time::Instant::now();
    if surface_materials.is_some() {
        crate::building_arch::detect_bay_obstructions(&mut arch_buildings);
        for (ab, (profile, spec, seed, near, balconies)) in
            arch_buildings.iter_mut().zip(facade_plans)
        {
            anyhow::ensure!(!cancelled(), "District refresh superseded");
            if balconies {
                crate::building_arch::generate_building_components(ab, &profile);
            }
            if near {
                let panes = windows.as_mut().map(|meshes| {
                    let i = (crate::building_grammar::hash_u64(seed) >> 31) as usize % meshes.len();
                    &mut meshes[i]
                });
                crate::building_grammar::emit_facade_details_with_panes(
                    &ab.footprint_xz,
                    ab.base_y,
                    ab.base_y + ab.height_m,
                    seed,
                    &spec,
                    &mut grammar_detail_v,
                    &mut grammar_detail_i,
                    &mut variety_report,
                    panes,
                    commercial.as_mut(),
                    Some(ab),
                );
            }
        }
    } else {
        crate::building_arch::detect_shared_walls(&mut arch_buildings);
        for ab in &mut arch_buildings {
            anyhow::ensure!(!cancelled(), "District refresh superseded");
            crate::building_arch::generate_building_components(ab, &arch_profile);
        }
    }
    let arch_gen_ms = t_arch.elapsed().as_secs_f64() * 1000.0;
    let mut arch_audit = crate::building_arch::validate_buildings(&arch_buildings, arch_gen_ms);
    arch_audit.invalid_footprints_repaired = invalid_fp_repaired;
    if arch_audit.floating_objects_detected > 0 || arch_audit.duplicate_components_detected > 0 {
        let fixed = crate::building_arch::auto_repair_buildings(&mut arch_buildings);
        arch_audit = crate::building_arch::validate_buildings(&arch_buildings, arch_gen_ms);
        arch_audit.issues_auto_repaired = fixed;
        arch_audit.invalid_footprints_repaired = invalid_fp_repaired;
    }
    let mut arch_components_mesh = crate::building_arch::build_arch_mesh_with_railings(
        &arch_buildings,
        &arch_profile,
        viewer_local_xz,
        360.0,
        surface_materials.map(|_| &mut railing_mesh),
    );
    // Merge 3D grammar details (recessed windows, shutters, sills, marcapiano, pilasters, shopfronts, parapets & penthouses)
    // into the single batched architectural mesh (zero extra draw calls!)
    if !grammar_detail_v.is_empty() {
        let base = arch_components_mesh.vertices.len() as u32;
        arch_components_mesh.vertices.extend(grammar_detail_v);
        arch_components_mesh
            .indices
            .extend(grammar_detail_i.into_iter().map(|i| base + i));
        arch_components_mesh.recalculate_normals();
    }

    let surface_meshes = match surface_materials {
        Some(materials) => {
            railing_mesh.material_name.clone_from(&materials.railings);
            railing_mesh.recalculate_bounds();
            let mut sidewalk =
                crate::urban_surfaces::material_mesh("urban_raised_sidewalks", &materials.sidewalk);
            let mut curbs =
                crate::urban_surfaces::material_mesh("urban_surveyed_curbs", &materials.curb);
            for tile in parsed_tiles {
                anyhow::ensure!(!cancelled(), "District refresh superseded");
                crate::urban_surfaces::add_sidewalks(
                    &tile["streets"],
                    center_xz,
                    &terrain_mesh,
                    &mut sidewalk,
                    &mut curbs,
                );
            }
            sidewalk.recalculate_bounds();
            curbs.recalculate_bounds();
            let mut surfaces = vec![railing_mesh, sidewalk, curbs];
            for mut mesh in facades
                .into_iter()
                .flatten()
                .chain(windows.into_iter().flatten())
            {
                mesh.recalculate_bounds();
                surfaces.push(mesh);
            }
            if let Some(commercial) = commercial {
                surfaces.extend(commercial.into_meshes());
            }
            if let Some(mut signs) = traffic_mesh {
                signs.recalculate_bounds();
                surfaces.push(signs);
            }
            surfaces
        }
        None => Vec::new(),
    };
    Ok(ImportedUrbanDistrict {
        terrain_mesh,
        buildings_by_mat,
        roofs_mesh,
        roads_mesh,
        props_mesh,
        fences_mesh,
        arch_components_mesh,
        surface_meshes,
        arch_audit,
        road_segments_2d,
        building_footprints_2d,
        building_count,
        road_count,
        base_elevation_m: base_y,
    })
}

/// Builds a smooth inward-facing procedural Atmospheric Sky Dome sphere mesh (`sky_dome`).
pub fn build_sky_dome_mesh(radius: f32) -> MeshData {
    let segs = 32usize;
    let rings = 16usize;
    let mut verts = Vec::with_capacity((segs + 1) * (rings + 1));
    let mut indices = Vec::with_capacity(segs * rings * 6);
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = v * std::f32::consts::PI;
        let y = phi.cos() * radius;
        let sin_p = phi.sin() * radius;
        for s in 0..=segs {
            let u = s as f32 / segs as f32;
            let theta = u * std::f32::consts::TAU;
            let x = theta.cos() * sin_p;
            let z = theta.sin() * sin_p;
            let n = Vec3::new(-x, -y, -z).normalize_or_zero();
            verts.push(Vertex {
                position: [x, y, z],
                normal: n.to_array(),
                uv: [u, v],
                color: [1.0; 4],
            });
        }
    }
    let row = segs + 1;
    for r in 0..rings {
        for s in 0..segs {
            let a = (r * row + s) as u32;
            let b = a + 1;
            let c = ((r + 1) * row + s) as u32;
            let d = c + 1;
            // Inward-facing CCW winding so the interior of the Sky Dome renders around the camera!
            indices.extend_from_slice(&[a, c, b, b, c, d]);
        }
    }
    let mut m = MeshData::new("sky_dome", verts, indices);
    m.material_name = "mat_sky_dome".into();
    m
}

/// Builds a detailed sculpted 3D Black Explorer-Style Electric Guitar mesh (`mesh_explorer_guitar` / `mesh_v_guitar`):
/// Asymmetric angular Explorer body extruded from a real 11-vertex polygon contour, white-silver bevel pickguard,
/// dual chrome/black humbucker pickups, Tune-O-Matic bridge + stopbar tailpiece, 3 metallic control knobs,
/// 3-way pickup selector switch, 22-fret ebony fingerboard with metallic fret bars, 6 distinct steel strings,
/// classic angled Explorer hockey-stick headstock with 6 inline chrome tuning machines, and studded strap lugs!
pub fn build_v_guitar_mesh() -> MeshData {
    build_explorer_guitar_mesh()
}

pub fn build_explorer_guitar_mesh() -> MeshData {
    let mut verts = Vec::new();
    let mut indices = Vec::new();

    // 1. Extrude true asymmetric Explorer 11-point body silhouette (glossy obsidian black + subtle bevel)
    let body_poly: Vec<[f32; 2]> = vec![
        [-0.06, 0.24],  // neck pocket left
        [0.06, 0.24],   // neck pocket right
        [0.14, 0.28],   // upper-right horn
        [0.19, 0.14],   // treble cutaway
        [0.16, -0.02],  // waist right
        [0.34, -0.30],  // iconic sharp rear Explorer wing tip!
        [0.14, -0.34],  // lower rear tail
        [-0.14, -0.20], // bottom-left edge
        [-0.25, -0.06], // left hip flare
        [-0.18, 0.14],  // left upper bevel
        [-0.12, 0.26],  // left shoulder
    ];
    let half_t = 0.028_f32;
    let body_col = [0.26, 0.04, 0.10, 1.0]; // deep metallic crimson-obsidian heavy metal finish
    let edge_col = [0.92, 0.14, 0.34, 1.0]; // high-contrast anime neon-crimson bevel trim

    // Triangulate front & back Explorer body faces with earcutr
    let mut flat = Vec::with_capacity(body_poly.len() * 2);
    for p in &body_poly {
        flat.push(p[0] as f64);
        flat.push(p[1] as f64);
    }
    if let Ok(tris) = earcutr::earcut(&flat, &[], 2) {
        let f_base = verts.len() as u32;
        for p in &body_poly {
            verts.push(Vertex {
                position: [p[0], p[1], half_t],
                normal: [0.0, 0.0, 1.0],
                uv: [p[0] + 0.5, p[1] + 0.5],
                color: body_col,
            });
        }
        for tri in tris.chunks_exact(3) {
            indices.extend_from_slice(&[
                f_base + tri[0] as u32,
                f_base + tri[1] as u32,
                f_base + tri[2] as u32,
            ]);
        }
        let b_base = verts.len() as u32;
        for p in &body_poly {
            verts.push(Vertex {
                position: [p[0], p[1], -half_t],
                normal: [0.0, 0.0, -1.0],
                uv: [p[0] + 0.5, p[1] + 0.5],
                color: body_col,
            });
        }
        for tri in tris.chunks_exact(3) {
            indices.extend_from_slice(&[
                b_base + tri[0] as u32,
                b_base + tri[2] as u32,
                b_base + tri[1] as u32,
            ]);
        }
    }
    // Extrude Explorer body perimeter side walls
    for i in 0..body_poly.len() {
        let p0 = body_poly[i];
        let p1 = body_poly[(i + 1) % body_poly.len()];
        let s_base = verts.len() as u32;
        verts.push(Vertex {
            position: [p0[0], p0[1], -half_t],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 0.0],
            color: edge_col,
        });
        verts.push(Vertex {
            position: [p1[0], p1[1], -half_t],
            normal: [0.0, 1.0, 0.0],
            uv: [1.0, 0.0],
            color: edge_col,
        });
        verts.push(Vertex {
            position: [p1[0], p1[1], half_t],
            normal: [0.0, 1.0, 0.0],
            uv: [1.0, 1.0],
            color: edge_col,
        });
        verts.push(Vertex {
            position: [p0[0], p0[1], half_t],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0, 1.0],
            color: edge_col,
        });
        indices.extend_from_slice(&[
            s_base,
            s_base + 1,
            s_base + 2,
            s_base,
            s_base + 2,
            s_base + 3,
        ]);
    }

    let id = glam::Quat::IDENTITY;
    let chrome = [0.88, 0.90, 0.96, 1.0];
    let dark_metal = [0.14, 0.14, 0.18, 1.0];
    let pickguard = [0.90, 0.90, 0.94, 1.0];
    let fretboard = [0.12, 0.09, 0.08, 1.0];

    // 2. Angular Explorer Pickguard + Control Plate
    push_colored_box(
        &mut verts,
        &mut indices,
        Vec3::new(0.11, -0.04, half_t + 0.005),
        Vec3::new(0.065, 0.16, 0.004),
        glam::Quat::from_rotation_z(-0.34),
        pickguard,
    );
    push_colored_box(
        &mut verts,
        &mut indices,
        Vec3::new(0.18, -0.18, half_t + 0.005),
        Vec3::new(0.055, 0.10, 0.004),
        glam::Quat::from_rotation_z(-0.52),
        pickguard,
    );

    // 3. Dual High-Gain Humbucker Pickups (chrome mounting rings + dark bobbins + pole screws)
    for py in [-0.05_f32, 0.09_f32] {
        push_colored_box(
            &mut verts,
            &mut indices,
            Vec3::new(0.0, py, half_t + 0.008),
            Vec3::new(0.048, 0.024, 0.008),
            id,
            chrome,
        );
        push_colored_box(
            &mut verts,
            &mut indices,
            Vec3::new(0.0, py, half_t + 0.013),
            Vec3::new(0.042, 0.019, 0.006),
            id,
            dark_metal,
        );
    }

    // 4. Chrome Tune-O-Matic Bridge + Stopbar Tailpiece
    push_colored_box(
        &mut verts,
        &mut indices,
        Vec3::new(0.0, -0.125, half_t + 0.010),
        Vec3::new(0.052, 0.011, 0.009),
        id,
        chrome,
    );
    push_colored_box(
        &mut verts,
        &mut indices,
        Vec3::new(0.0, -0.175, half_t + 0.008),
        Vec3::new(0.054, 0.010, 0.007),
        id,
        chrome,
    );

    // 5. 3 Metallic Control Knobs + 3-Way Pickup Toggle Selector
    for (kx, ky) in [(0.14, -0.14), (0.19, -0.19), (0.24, -0.24)] {
        push_colored_box(
            &mut verts,
            &mut indices,
            Vec3::new(kx, ky, half_t + 0.012),
            Vec3::new(0.013, 0.013, 0.012),
            id,
            chrome,
        );
    }
    push_colored_box(
        &mut verts,
        &mut indices,
        Vec3::new(0.12, 0.19, half_t + 0.012),
        Vec3::new(0.008, 0.008, 0.014),
        id,
        chrome,
    );

    // 6. Mahogany Neck + Ebony 22-Fret Fingerboard + Metallic Frets
    push_colored_box(
        &mut verts,
        &mut indices,
        Vec3::new(0.0, 0.56, -0.002),
        Vec3::new(0.028, 0.36, 0.016),
        id,
        body_col,
    );
    push_colored_box(
        &mut verts,
        &mut indices,
        Vec3::new(0.0, 0.54, 0.016),
        Vec3::new(0.026, 0.37, 0.005),
        id,
        fretboard,
    );
    for f in 0..16 {
        let fy = 0.22 + f as f32 * 0.042;
        push_colored_box(
            &mut verts,
            &mut indices,
            Vec3::new(0.0, fy, 0.022),
            Vec3::new(0.025, 0.0022, 0.0022),
            id,
            chrome,
        );
    }

    // 7. Six Individual Bright Steel Strings (from tailpiece across pickups & fretboard to nut!)
    for s in 0..6 {
        let sx = -0.018 + s as f32 * 0.0072;
        push_colored_box(
            &mut verts,
            &mut indices,
            Vec3::new(sx, 0.37, half_t + 0.016),
            Vec3::new(0.0011, 0.54, 0.0011),
            id,
            chrome,
        );
    }

    // 8. Classic Angled Explorer Hockey-Stick Headstock + 6 Inline Chrome Tuning Machines
    let hs_rot = glam::Quat::from_rotation_z(-0.42);
    push_colored_box(
        &mut verts,
        &mut indices,
        Vec3::new(0.055, 0.99, 0.004),
        Vec3::new(0.036, 0.125, 0.012),
        hs_rot,
        body_col,
    );
    for t in 0..6 {
        let frac = t as f32 / 5.0;
        let tx = 0.032 + frac * 0.092;
        let ty = 0.91 + frac * 0.165;
        push_colored_box(
            &mut verts,
            &mut indices,
            Vec3::new(tx, ty, 0.004),
            Vec3::new(0.014, 0.007, 0.008),
            id,
            chrome,
        );
    }

    // 9. Black Leather Guitar Strap with Silver Studs (attaches upper horn to rear pin!)
    push_colored_box(
        &mut verts,
        &mut indices,
        Vec3::new(-0.04, 0.10, -half_t - 0.018),
        Vec3::new(0.030, 0.36, 0.006),
        glam::Quat::from_rotation_z(-0.22),
        [0.08, 0.06, 0.10, 1.0],
    );
    for st in 0..5 {
        let sy = -0.14 + st as f32 * 0.12;
        push_colored_box(
            &mut verts,
            &mut indices,
            Vec3::new(-0.04 + st as f32 * 0.012, sy, -half_t - 0.023),
            Vec3::new(0.008, 0.008, 0.004),
            id,
            chrome,
        );
    }

    let mut m = MeshData::new("mesh_v_guitar", verts, indices);
    m.material_name = "mat_guitar_explorer".into();
    m.recalculate_normals();
    m
}

fn object_xy(value: &Value) -> Option<(f32, f32)> {
    let arr = value.as_array()?;
    let x = arr.first()?.as_f64()? as f32;
    let z = arr.get(1)?.as_f64()? as f32;
    (x.is_finite() && z.is_finite()).then_some((x, z))
}

fn tile_layer_items(layer: &Value) -> Option<&Vec<Value>> {
    layer
        .as_array()
        .or_else(|| layer.get("items").and_then(Value::as_array))
}

fn object_point_xz(value: &Value) -> Option<(f32, f32)> {
    for key in ["p", "xy", "coordinates", "position"] {
        if let Some(point) = value.get(key).and_then(object_xy) {
            return Some(point);
        }
        if let Some(point) = value
            .get(key)
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(object_xy)
        {
            return Some(point);
        }
    }
    let x = value.get("x").or_else(|| value.get("e"))?.as_f64()? as f32;
    let z = value.get("z").or_else(|| value.get("n"))?.as_f64()? as f32;
    (x.is_finite() && z.is_finite()).then_some((x, z))
}

fn object_polyline_xz(value: &Value) -> Vec<[f32; 2]> {
    let points = value
        .get("p")
        .or_else(|| value.get("points"))
        .or_else(|| value.get("coordinates"));
    let Some(points) = points.and_then(Value::as_array) else {
        return Vec::new();
    };
    if points.first().is_some_and(Value::is_array) {
        return points
            .iter()
            .filter_map(object_xy)
            .map(|(x, z)| [x, z])
            .collect();
    }
    points
        .chunks_exact(2)
        .filter_map(|pair| Some([pair[0].as_f64()? as f32, pair[1].as_f64()? as f32]))
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .collect()
}

fn emit_city_prop(
    kind: &str,
    ground: Vec3,
    source: &Value,
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
) {
    let size = source
        .get("size")
        .and_then(Value::as_f64)
        .unwrap_or(1.0)
        .clamp(0.25, 4.0) as f32;
    let id = glam::Quat::IDENTITY;
    if kind.contains("tree") || kind.contains("albero") || kind.contains("veget") {
        let trunk_h = 1.8 * size;
        push_colored_box(
            verts,
            indices,
            ground + Vec3::Y * (trunk_h * 0.5),
            Vec3::new(0.12 * size, trunk_h * 0.5, 0.12 * size),
            id,
            [0.35, 0.23, 0.13, 1.0],
        );
        for (height, radius, color) in [
            (trunk_h + 0.35 * size, 0.72 * size, [0.12, 0.36, 0.16, 1.0]),
            (trunk_h + 0.90 * size, 0.55 * size, [0.16, 0.44, 0.19, 1.0]),
        ] {
            push_colored_box(
                verts,
                indices,
                ground + Vec3::Y * height,
                Vec3::new(radius, 0.42 * size, radius),
                id,
                color,
            );
        }
    } else if kind.contains("lamp") || kind.contains("light") || kind.contains("lampione") {
        push_colored_box(
            verts,
            indices,
            ground + Vec3::Y * (2.0 * size),
            Vec3::new(0.055 * size, 2.0 * size, 0.055 * size),
            id,
            [0.18, 0.19, 0.22, 1.0],
        );
        push_colored_box(
            verts,
            indices,
            ground + Vec3::Y * (4.05 * size),
            Vec3::new(0.28 * size, 0.16 * size, 0.28 * size),
            id,
            [1.0, 0.78, 0.38, 1.0],
        );
    } else if kind.contains("bench") || kind.contains("panchina") {
        push_colored_box(
            verts,
            indices,
            ground + Vec3::Y * (0.50 * size),
            Vec3::new(0.70 * size, 0.07 * size, 0.24 * size),
            id,
            [0.48, 0.33, 0.20, 1.0],
        );
        for x in [-0.55_f32, 0.55] {
            push_colored_box(
                verts,
                indices,
                ground + Vec3::new(x * size, 0.24 * size, 0.0),
                Vec3::new(0.06 * size, 0.24 * size, 0.20 * size),
                id,
                [0.17, 0.18, 0.20, 1.0],
            );
        }
    } else if kind.contains("sign") || kind.contains("cartello") {
        push_colored_box(
            verts,
            indices,
            ground + Vec3::Y * (1.15 * size),
            Vec3::new(0.035 * size, 1.15 * size, 0.035 * size),
            id,
            [0.44, 0.46, 0.50, 1.0],
        );
        push_colored_box(
            verts,
            indices,
            ground + Vec3::Y * (2.10 * size),
            Vec3::new(0.32 * size, 0.28 * size, 0.04 * size),
            id,
            [0.12, 0.38, 0.78, 1.0],
        );
    } else {
        push_colored_box(
            verts,
            indices,
            ground + Vec3::Y * (0.35 * size),
            Vec3::new(0.28 * size, 0.35 * size, 0.28 * size),
            id,
            [0.48, 0.42, 0.32, 1.0],
        );
    }
}

/// Adds an oriented box with distinct face normals and the full UV rectangle on each face.
pub(crate) fn append_surface_box(
    mesh: &mut MeshData,
    center: Vec3,
    half: Vec3,
    rot: glam::Quat,
    color: [f32; 4],
) {
    static CUBE: std::sync::OnceLock<MeshData> = std::sync::OnceLock::new();
    let cube = CUBE.get_or_init(|| MeshData::cube(2.0));
    let offset = mesh.vertices.len() as u32;
    mesh.vertices
        .extend(cube.vertices.iter().map(|vertex| Vertex {
            position: (center + rot * (Vec3::from_array(vertex.position) * half)).to_array(),
            normal: (rot * Vec3::from_array(vertex.normal)).to_array(),
            uv: vertex.uv,
            color,
        }));
    mesh.indices
        .extend(cube.indices.iter().map(|index| offset + index));
}

fn push_colored_box(
    v: &mut Vec<Vertex>,
    idx: &mut Vec<u32>,
    center: Vec3,
    half: Vec3,
    rot: glam::Quat,
    col: [f32; 4],
) {
    let base = v.len() as u32;
    let corners = [
        Vec3::new(-half.x, -half.y, -half.z),
        Vec3::new(half.x, -half.y, -half.z),
        Vec3::new(half.x, half.y, -half.z),
        Vec3::new(-half.x, half.y, -half.z),
        Vec3::new(-half.x, -half.y, half.z),
        Vec3::new(half.x, -half.y, half.z),
        Vec3::new(half.x, half.y, half.z),
        Vec3::new(-half.x, half.y, half.z),
    ];
    for c in corners {
        let p = center + rot * c;
        v.push(Vertex {
            position: p.to_array(),
            normal: [0.0, 1.0, 0.0],
            uv: [0.5, 0.5],
            color: col,
        });
    }
    let faces = [
        [0, 3, 2, 1],
        [4, 5, 6, 7],
        [0, 4, 7, 3],
        [1, 2, 6, 5],
        [0, 1, 5, 4],
        [3, 7, 6, 2],
    ];
    for f in faces {
        idx.extend_from_slice(&[
            base + f[0],
            base + f[1],
            base + f[2],
            base + f[0],
            base + f[2],
            base + f[3],
        ]);
    }
}

/// Helper: appends a wheel (octagonal cylinder along local X axis) with tire + alloy rim.
fn push_wheel(v: &mut Vec<Vertex>, idx: &mut Vec<u32>, center: Vec3, radius: f32, half_width: f32) {
    let segs = 10usize;
    let tire_col = [0.08, 0.08, 0.10, 1.0];
    let rim_col = [0.78, 0.80, 0.86, 1.0];
    // Tread ring (outer cylinder)
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
        let (c0, s0) = (a0.cos(), a0.sin());
        let (c1, s1) = (a1.cos(), a1.sin());
        let p00 = center + Vec3::new(-half_width, s0 * radius, c0 * radius);
        let p01 = center + Vec3::new(half_width, s0 * radius, c0 * radius);
        let p11 = center + Vec3::new(half_width, s1 * radius, c1 * radius);
        let p10 = center + Vec3::new(-half_width, s1 * radius, c1 * radius);
        let base = v.len() as u32;
        for p in [p00, p01, p11, p10] {
            v.push(Vertex {
                position: p.to_array(),
                normal: [0.0, s0, c0],
                uv: [0.0, 0.0],
                color: tire_col,
            });
        }
        idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    // Sidewalls + alloy rims on both sides
    for side in [-1.0_f32, 1.0_f32] {
        let x = center.x + side * half_width;
        let rim_x = center.x + side * (half_width + 0.012);
        let rim_r = radius * 0.58;
        let n = [side, 0.0, 0.0];
        let c_tire = v.len() as u32;
        v.push(Vertex {
            position: [x, center.y, center.z],
            normal: n,
            uv: [0.5, 0.5],
            color: tire_col,
        });
        let c_rim = v.len() as u32;
        v.push(Vertex {
            position: [rim_x, center.y, center.z],
            normal: n,
            uv: [0.5, 0.5],
            color: rim_col,
        });
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            let b = v.len() as u32;
            v.push(Vertex {
                position: [
                    x,
                    center.y + a0.sin() * radius,
                    center.z + a0.cos() * radius,
                ],
                normal: n,
                uv: [0.0, 0.0],
                color: tire_col,
            });
            v.push(Vertex {
                position: [
                    x,
                    center.y + a1.sin() * radius,
                    center.z + a1.cos() * radius,
                ],
                normal: n,
                uv: [0.0, 0.0],
                color: tire_col,
            });
            let br = v.len() as u32;
            v.push(Vertex {
                position: [
                    rim_x,
                    center.y + a0.sin() * rim_r,
                    center.z + a0.cos() * rim_r,
                ],
                normal: n,
                uv: [0.0, 0.0],
                color: rim_col,
            });
            v.push(Vertex {
                position: [
                    rim_x,
                    center.y + a1.sin() * rim_r,
                    center.z + a1.cos() * rim_r,
                ],
                normal: n,
                uv: [0.0, 0.0],
                color: rim_col,
            });
            if side > 0.0 {
                idx.extend_from_slice(&[c_tire, b, b + 1, c_rim, br, br + 1]);
            } else {
                idx.extend_from_slice(&[c_tire, b + 1, b, c_rim, br + 1, br]);
            }
        }
    }
}

/// Sculpted 3D compact Italian urban hatchback car (`mesh_city_car`) with OPEN cabin,
/// full 3D interior (dashboard, gauges, steering wheel, console, gear shifter, seats,
/// rear-view mirror), A/B/C pillars, cylindrical wheels, headlights & taillights.
pub fn build_city_car_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let id = glam::Quat::IDENTITY;
    let body = [1.0, 1.0, 1.0, 1.0];
    let trim = [0.11, 0.11, 0.14, 1.0];
    let cabin_dark = [0.16, 0.17, 0.21, 1.0];

    // 1. Floorpan & lower rocker sills (open cabin above y = 0.34)
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.28, 0.0),
        Vec3::new(0.86, 0.08, 1.92),
        id,
        trim,
    );
    // Front engine bay & sloped hood (+Z is forward)
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.56, 1.32),
        Vec3::new(0.85, 0.26, 0.58),
        id,
        body,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.80, 1.26),
        Vec3::new(0.82, 0.05, 0.56),
        glam::Quat::from_rotation_x(0.09),
        body,
    );
    // Front grille & bumper
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.52, 1.91),
        Vec3::new(0.46, 0.12, 0.03),
        id,
        trim,
    );
    // Rear trunk / cargo deck & bumper
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.60, -1.42),
        Vec3::new(0.85, 0.30, 0.48),
        id,
        body,
    );
    // Left & Right lower door panels (hollow interior between x = -0.74 and +0.74!)
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-0.81, 0.58, -0.08),
        Vec3::new(0.06, 0.28, 0.92),
        id,
        body,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.81, 0.58, -0.08),
        Vec3::new(0.06, 0.28, 0.92),
        id,
        body,
    );
    // Interior door armrests
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-0.73, 0.64, -0.04),
        Vec3::new(0.04, 0.05, 0.78),
        id,
        cabin_dark,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.73, 0.64, -0.04),
        Vec3::new(0.04, 0.05, 0.78),
        id,
        cabin_dark,
    );

    // 2. Thin roof + 6 open-view A/B/C pillars (NO solid box blocking the cockpit!)
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 1.42, -0.26),
        Vec3::new(0.72, 0.04, 0.88),
        id,
        [0.95, 0.95, 0.98, 1.0],
    );
    for sx in [-1.0_f32, 1.0_f32] {
        // A-pillar (sloped windshield frame)
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(sx * 0.72, 1.13, 0.72),
            Vec3::new(0.04, 0.34, 0.045),
            glam::Quat::from_rotation_x(-0.42),
            trim,
        );
        // B-pillar (center door frame)
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(sx * 0.74, 1.13, -0.22),
            Vec3::new(0.035, 0.30, 0.055),
            id,
            trim,
        );
        // C-pillar (rear hatchback frame)
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(sx * 0.72, 1.13, -1.08),
            Vec3::new(0.045, 0.34, 0.07),
            glam::Quat::from_rotation_x(0.32),
            body,
        );
        // Exterior side mirrors
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(sx * 0.92, 0.88, 0.62),
            Vec3::new(0.09, 0.05, 0.06),
            id,
            body,
        );
    }
    // Top windshield header
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 1.38, 0.60),
        Vec3::new(0.72, 0.035, 0.04),
        id,
        trim,
    );

    // 3. Glowing warm headlights, crimson taillights & license plate
    // (Note: the 3D Sport Cockpit Interior & Live-Rotating Steering Wheel are spawned as untinted
    // child entities via `mesh_racing_cockpit` / `mesh_racing_steering_wheel` so body paint color
    // `mat_car_red` / `mat_car_blue` / `mat_car_yellow` NEVER tints the interior dashboard or wheel!)
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-0.56, 0.62, 1.91),
        Vec3::new(0.18, 0.09, 0.03),
        id,
        [1.0, 0.94, 0.68, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.56, 0.62, 1.91),
        Vec3::new(0.18, 0.09, 0.03),
        id,
        [1.0, 0.94, 0.68, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-0.56, 0.66, -1.91),
        Vec3::new(0.18, 0.09, 0.03),
        id,
        [0.95, 0.10, 0.14, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.56, 0.66, -1.91),
        Vec3::new(0.18, 0.09, 0.03),
        id,
        [0.95, 0.10, 0.14, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.46, -1.91),
        Vec3::new(0.22, 0.06, 0.02),
        id,
        [0.92, 0.94, 0.98, 1.0],
    );

    let mut m = MeshData::new("mesh_city_car", v, idx);
    m.material_name = "mat_car_red".into();
    m.recalculate_normals();
    m
}

/// Procedural fallback 3D Sport Cockpit Interior (`mesh_racing_cockpit`) used when no custom `.glb`
/// cockpit asset is present in `Content/Models/`.
pub fn build_city_car_cockpit_fallback_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let id = glam::Quat::IDENTITY;
    let trim = [0.11, 0.11, 0.14, 1.0];
    let cabin_dark = [0.16, 0.17, 0.21, 1.0];
    let seat_col = [0.18, 0.19, 0.24, 1.0];
    let dash_col = [0.12, 0.13, 0.17, 1.0];
    let gauge_glow = [0.12, 0.86, 1.0, 1.0];
    let sport_blue = [0.07, 0.46, 0.94, 1.0];
    let ice_white = [0.88, 0.91, 0.96, 1.0];
    let leather_tan = [0.58, 0.34, 0.18, 1.0];
    let brushed_silver = [0.82, 0.85, 0.90, 1.0];
    let amber_led = [1.0, 0.60, 0.14, 1.0];

    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 1.30, 0.52),
        Vec3::new(0.11, 0.032, 0.02),
        id,
        trim,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.74, 0.66),
        Vec3::new(0.73, 0.15, 0.20),
        id,
        dash_col,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.90, 0.70),
        Vec3::new(0.72, 0.035, 0.18),
        id,
        sport_blue,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.77, 0.51),
        Vec3::new(0.70, 0.055, 0.06),
        id,
        ice_white,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-0.36, 0.92, 0.62),
        Vec3::new(0.22, 0.085, 0.10),
        id,
        sport_blue,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-0.36, 0.91, 0.57),
        Vec3::new(0.18, 0.068, 0.012),
        id,
        [0.04, 0.06, 0.12, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-0.44, 0.91, 0.556),
        Vec3::new(0.05, 0.042, 0.006),
        id,
        gauge_glow,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-0.28, 0.91, 0.556),
        Vec3::new(0.05, 0.042, 0.006),
        id,
        gauge_glow,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.10, 0.96, 0.58),
        Vec3::new(0.15, 0.085, 0.016),
        glam::Quat::from_rotation_y(-0.14),
        trim,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.10, 0.96, 0.566),
        Vec3::new(0.135, 0.070, 0.006),
        glam::Quat::from_rotation_y(-0.14),
        [0.10, 0.68, 0.98, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.06, 0.70, 0.45),
        Vec3::new(0.14, 0.038, 0.02),
        glam::Quat::from_rotation_x(-0.22),
        trim,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.06, 0.60, 0.42),
        Vec3::new(0.13, 0.040, 0.02),
        glam::Quat::from_rotation_x(-0.22),
        trim,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.06, 0.60, 0.40),
        Vec3::new(0.06, 0.014, 0.006),
        glam::Quat::from_rotation_x(-0.22),
        amber_led,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.48, 0.08),
        Vec3::new(0.14, 0.14, 0.48),
        id,
        ice_white,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.68, 0.25),
        Vec3::new(0.020, 0.10, 0.020),
        glam::Quat::from_rotation_x(-0.16),
        brushed_silver,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.76, 0.24),
        Vec3::new(0.032, 0.028, 0.038),
        id,
        leather_tan,
    );
    for px in [-0.46_f32, -0.36_f32, -0.26_f32] {
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(px, 0.41, 0.65),
            Vec3::new(0.028, 0.056, 0.012),
            glam::Quat::from_rotation_x(-0.40),
            brushed_silver,
        );
    }
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-0.36, 0.87, 0.49),
        Vec3::new(0.036, 0.036, 0.10),
        glam::Quat::from_rotation_x(-0.30),
        cabin_dark,
    );
    for sx in [-0.36_f32, 0.36_f32] {
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(sx, 0.42, -0.12),
            Vec3::new(0.23, 0.07, 0.25),
            id,
            seat_col,
        );
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(sx, 0.74, -0.34),
            Vec3::new(0.22, 0.27, 0.065),
            glam::Quat::from_rotation_x(-0.18),
            seat_col,
        );
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(sx, 1.07, -0.41),
            Vec3::new(0.11, 0.085, 0.05),
            id,
            ice_white,
        );
    }
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.45, -0.82),
        Vec3::new(0.64, 0.08, 0.24),
        id,
        seat_col,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.78, -1.02),
        Vec3::new(0.64, 0.26, 0.07),
        glam::Quat::from_rotation_x(-0.14),
        seat_col,
    );

    let mut m = MeshData::new("mesh_racing_cockpit", v, idx);
    m.recalculate_normals();
    m
}

/// Procedural fallback centered Z-facing Sport Steering Wheel (`mesh_racing_steering_wheel`).
pub fn build_city_car_steering_wheel_fallback_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let id = glam::Quat::IDENTITY;
    let trim = [0.13, 0.14, 0.17, 1.0];
    let sport_blue = [0.08, 0.68, 1.0, 1.0];
    let leather_tan = [0.58, 0.34, 0.18, 1.0];
    let brushed_silver = [0.84, 0.87, 0.92, 1.0];
    let wheel_r = 0.175_f32;

    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::ZERO,
        Vec3::new(0.060, 0.054, 0.024),
        id,
        trim,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.0, -0.024),
        Vec3::new(0.026, 0.026, 0.006),
        id,
        sport_blue,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-0.09, 0.0, 0.0),
        Vec3::new(0.08, 0.018, 0.012),
        id,
        brushed_silver,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.09, 0.0, 0.0),
        Vec3::new(0.08, 0.018, 0.012),
        id,
        brushed_silver,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, -0.09, 0.0),
        Vec3::new(0.024, 0.085, 0.012),
        id,
        brushed_silver,
    );
    for i in 0..24 {
        let a = (i as f32 / 24.0) * std::f32::consts::TAU;
        let off = Vec3::new(a.cos() * wheel_r, a.sin() * wheel_r, 0.0);
        push_colored_box(
            &mut v,
            &mut idx,
            off,
            Vec3::new(0.018, 0.028, 0.020),
            glam::Quat::from_rotation_z(a),
            leather_tan,
        );
    }

    let mut m = MeshData::new("mesh_racing_steering_wheel", v, idx);
    m.recalculate_normals();
    m
}

/// Wheel mesh used by the city car's articulated child entities. The axle is local X.
pub fn build_city_car_wheel_mesh() -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    push_wheel(&mut vertices, &mut indices, Vec3::ZERO, 0.34, 0.13);
    let mut mesh = MeshData::new("mesh_city_car_wheel", vertices, indices);
    mesh.recalculate_normals();
    mesh
}

/// Local wheel centers for `mesh_city_car`; the first axle is the front (+Z).
pub const CITY_CAR_WHEEL_CENTERS: [[f32; 3]; 4] = [
    [-0.84, 0.34, 1.22],
    [0.84, 0.34, 1.22],
    [-0.84, 0.34, -1.18],
    [0.84, 0.34, -1.18],
];

/// Local front and rear wheel centers for `mesh_city_scooter`.
pub const CITY_SCOOTER_WHEEL_CENTERS: [[f32; 3]; 2] = [[0.0, 0.125, 0.43], [0.0, 0.125, -0.43]];

/// Sculpted 3D Italian Vespa-style urban scooter (`mesh_city_scooter`).
pub fn build_scooter_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let id = glam::Quat::IDENTITY;
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.42, -0.15),
        Vec3::new(0.24, 0.22, 0.62),
        id,
        [1.0, 1.0, 1.0, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.72, 0.48),
        Vec3::new(0.22, 0.36, 0.10),
        glam::Quat::from_rotation_x(-0.22),
        [1.0, 1.0, 1.0, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.74, -0.22),
        Vec3::new(0.18, 0.10, 0.34),
        id,
        [0.10, 0.10, 0.12, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 1.06, 0.42),
        Vec3::new(0.36, 0.04, 0.05),
        id,
        [0.78, 0.80, 0.85, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 1.06, 0.50),
        Vec3::new(0.08, 0.08, 0.06),
        id,
        [1.0, 0.94, 0.68, 1.0],
    );
    let mut m = MeshData::new("mesh_city_scooter", v, idx);
    m.material_name = "mat_scooter_cyan".into();
    m.recalculate_normals();
    m
}

/// Small rubber and alloy wheel mesh for the articulated city scooter.
pub fn build_city_scooter_wheel_mesh() -> MeshData {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    push_wheel(&mut vertices, &mut indices, Vec3::ZERO, 0.125, 0.065);
    let mut mesh = MeshData::new("mesh_city_scooter_wheel", vertices, indices);
    mesh.material_name = "mat_scooter_cyan".into();
    mesh.recalculate_normals();
    mesh
}

/// Sculpted 3D Mediterranean Sicilian Palm Tree (`mesh_sicilian_palm`).
pub fn build_palm_tree_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for s in 0..7 {
        let y = 0.45 + s as f32 * 0.88;
        let lean = (s as f32 * 0.14).sin() * 0.28;
        let rad = 0.28 - s as f32 * 0.018;
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(lean, y, 0.0),
            Vec3::new(rad, 0.48, rad),
            glam::Quat::from_rotation_z(-0.04 * s as f32),
            [0.42, 0.30, 0.20, 1.0],
        );
    }
    let crown = Vec3::new(0.24, 6.45, 0.0);
    for i in 0..8 {
        let ang = i as f32 * (std::f32::consts::TAU / 8.0);
        let dir = Vec3::new(ang.cos(), 0.0, ang.sin());
        let rot = glam::Quat::from_rotation_y(-ang) * glam::Quat::from_rotation_z(-0.38);
        push_colored_box(
            &mut v,
            &mut idx,
            crown + dir * 1.15 + Vec3::new(0.0, 0.12, 0.0),
            Vec3::new(1.25, 0.06, 0.34),
            rot,
            [0.12, 0.44, 0.22, 1.0],
        );
        let rot2 = glam::Quat::from_rotation_y(-ang) * glam::Quat::from_rotation_z(-0.85);
        push_colored_box(
            &mut v,
            &mut idx,
            crown + dir * 2.25 - Vec3::new(0.0, 0.38, 0.0),
            Vec3::new(0.95, 0.05, 0.24),
            rot2,
            [0.10, 0.38, 0.18, 1.0],
        );
    }
    let mut m = MeshData::new("mesh_sicilian_palm", v, idx);
    m.material_name = "mat_palm_foliage".into();
    m.recalculate_normals();
    m
}

/// Sculpted 3D Palermo Piazza Bench (`mesh_urban_bench`).
pub fn build_urban_bench_mesh() -> MeshData {
    let mut m = MeshData::new("mesh_urban_bench", Vec::new(), Vec::new());
    let id = glam::Quat::IDENTITY;
    append_surface_box(
        &mut m,
        Vec3::new(0.0, 0.48, 0.0),
        Vec3::new(0.95, 0.06, 0.26),
        id,
        [0.56, 0.42, 0.26, 1.0],
    );
    append_surface_box(
        &mut m,
        Vec3::new(0.0, 0.80, -0.22),
        Vec3::new(0.95, 0.22, 0.05),
        glam::Quat::from_rotation_x(-0.18),
        [0.56, 0.42, 0.26, 1.0],
    );
    append_surface_box(
        &mut m,
        Vec3::new(-0.78, 0.26, 0.0),
        Vec3::new(0.08, 0.26, 0.24),
        id,
        [0.14, 0.14, 0.18, 1.0],
    );
    append_surface_box(
        &mut m,
        Vec3::new(0.78, 0.26, 0.0),
        Vec3::new(0.08, 0.26, 0.24),
        id,
        [0.14, 0.14, 0.18, 1.0],
    );
    m.recalculate_bounds();
    m.material_name = "mat_iron_dark".into();
    m
}

/// Sculpted 3D Mediterranean Cypress Tree (`mesh_mediterranean_cypress`).
pub fn build_cypress_tree_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let id = glam::Quat::IDENTITY;
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.75, 0.0),
        Vec3::new(0.18, 0.75, 0.18),
        id,
        [0.36, 0.25, 0.18, 1.0],
    );
    for s in 0..8 {
        let u = s as f32 / 7.0;
        let y = 1.45 + s as f32 * 0.72;
        let r = (0.76 * (1.0 - u * 0.78)).max(0.14);
        let rot = glam::Quat::from_rotation_y(s as f32 * 0.42);
        let g = 0.28 + u * 0.10;
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(0.0, y, 0.0),
            Vec3::new(r, 0.44, r),
            rot,
            [0.09, g, 0.14, 1.0],
        );
    }
    let mut m = MeshData::new("mesh_mediterranean_cypress", v, idx);
    m.material_name = "mat_palm_foliage".into();
    m.recalculate_normals();
    m
}

/// Sculpted 3D Mediterranean Stone Pine (`mesh_stone_pine`, *Pinus pinea* umbrella canopy).
pub fn build_stone_pine_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for s in 0..6 {
        let y = 0.60 + s as f32 * 1.05;
        let lean = (s as f32 * 0.18).sin() * 0.16;
        let r = 0.30 - s as f32 * 0.022;
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(lean, y, 0.0),
            Vec3::new(r, 0.56, r),
            glam::Quat::IDENTITY,
            [0.46, 0.30, 0.20, 1.0],
        );
    }
    // Wide multi-tier umbrella canopy
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.10, 6.8, 0.0),
        Vec3::new(2.6, 0.48, 2.4),
        glam::Quat::IDENTITY,
        [0.11, 0.38, 0.18, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.10, 7.35, 0.0),
        Vec3::new(2.1, 0.42, 1.9),
        glam::Quat::from_rotation_y(0.45),
        [0.14, 0.44, 0.21, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.10, 7.80, 0.0),
        Vec3::new(1.3, 0.30, 1.2),
        glam::Quat::IDENTITY,
        [0.17, 0.48, 0.24, 1.0],
    );
    let mut m = MeshData::new("mesh_stone_pine", v, idx);
    m.material_name = "mat_palm_foliage".into();
    m.recalculate_normals();
    m
}

/// Sculpted 3D Mediterranean Olive Tree (`mesh_olive_tree`, gnarled trunk + silvery-green foliage).
pub fn build_olive_tree_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.65, 0.0),
        Vec3::new(0.32, 0.65, 0.28),
        glam::Quat::from_rotation_z(0.10),
        [0.44, 0.40, 0.36, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.14, 1.45, 0.05),
        Vec3::new(0.22, 0.55, 0.20),
        glam::Quat::from_rotation_z(-0.24),
        [0.44, 0.40, 0.36, 1.0],
    );
    for (ox, oy, oz, r) in [
        (0.0, 2.55, 0.0, 1.35),
        (-0.95, 2.30, 0.45, 0.92),
        (0.95, 2.38, -0.35, 0.98),
        (0.15, 2.95, 0.55, 0.85),
    ] {
        push_colored_box(
            &mut v,
            &mut idx,
            Vec3::new(ox, oy, oz),
            Vec3::new(r, 0.58, r),
            glam::Quat::from_rotation_y(ox),
            [0.34, 0.46, 0.32, 1.0],
        );
    }
    let mut m = MeshData::new("mesh_olive_tree", v, idx);
    m.material_name = "mat_palm_foliage".into();
    m.recalculate_normals();
    m
}

/// Sculpted 3D Classical Iron Streetlamp (`mesh_urban_streetlamp`) with glowing amber lantern.
pub fn build_streetlamp_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let id = glam::Quat::IDENTITY;
    let iron = [0.13, 0.14, 0.17, 1.0];
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.35, 0.0),
        Vec3::new(0.16, 0.35, 0.16),
        id,
        iron,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 2.85, 0.0),
        Vec3::new(0.06, 2.40, 0.06),
        id,
        iron,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 5.18, 0.48),
        Vec3::new(0.05, 0.05, 0.52),
        id,
        iron,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 5.00, 0.92),
        Vec3::new(0.15, 0.16, 0.15),
        id,
        [1.0, 0.86, 0.48, 1.0],
    );
    let mut m = MeshData::new("mesh_urban_streetlamp", v, idx);
    m.material_name = "mat_streetlamp_amber".into();
    m.recalculate_normals();
    m
}

/// Sculpted 3D Urban Bus Stop Shelter (`mesh_bus_stop_shelter`) with cantilevered roof, bench & route panel.
pub fn build_bus_stop_shelter_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let id = glam::Quat::IDENTITY;
    let steel = [0.18, 0.20, 0.25, 1.0];
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(-1.45, 1.25, -0.55),
        Vec3::new(0.06, 1.25, 0.06),
        id,
        steel,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(1.45, 1.25, -0.55),
        Vec3::new(0.06, 1.25, 0.06),
        id,
        steel,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 2.52, 0.0),
        Vec3::new(1.75, 0.07, 0.85),
        id,
        steel,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 0.48, -0.28),
        Vec3::new(1.15, 0.05, 0.22),
        id,
        [0.58, 0.44, 0.28, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(1.52, 1.35, -0.10),
        Vec3::new(0.06, 0.85, 0.46),
        id,
        [0.16, 0.72, 0.96, 1.0],
    );
    let mut m = MeshData::new("mesh_bus_stop_shelter", v, idx);
    m.material_name = "mat_iron_dark".into();
    m.recalculate_normals();
    m
}

/// Sculpted 3D Urban Traffic Light (`mesh_traffic_light`) with 3-aspect red/amber/green head.
pub fn build_traffic_light_mesh() -> MeshData {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let id = glam::Quat::IDENTITY;
    let pole = [0.22, 0.24, 0.28, 1.0];
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 2.4, 0.0),
        Vec3::new(0.08, 2.4, 0.08),
        id,
        pole,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 4.55, 0.95),
        Vec3::new(0.06, 0.06, 1.0),
        id,
        pole,
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 4.20, 1.75),
        Vec3::new(0.18, 0.48, 0.16),
        id,
        [0.10, 0.10, 0.12, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 4.48, 1.92),
        Vec3::new(0.10, 0.10, 0.02),
        id,
        [0.98, 0.14, 0.14, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 4.20, 1.92),
        Vec3::new(0.10, 0.10, 0.02),
        id,
        [1.0, 0.76, 0.12, 1.0],
    );
    push_colored_box(
        &mut v,
        &mut idx,
        Vec3::new(0.0, 3.92, 1.92),
        Vec3::new(0.10, 0.10, 0.02),
        id,
        [0.16, 0.94, 0.34, 1.0],
    );
    let mut m = MeshData::new("mesh_traffic_light", v, idx);
    m.material_name = "mat_iron_dark".into();
    m.recalculate_normals();
    m
}

// ============================================================================
// Generic City-Wide Dynamic Tile Streaming Manager (1,000+ Tiles, 6 GPU Draws!)
// ============================================================================

/// Metadata for a single indexed urban LiDAR/Volumetric tile on disk (`<tx>_<tz>.json`).
#[derive(Debug, Clone)]
pub struct IndexedUrbanTile {
    pub tx: i32,
    pub tz: i32,
    pub path: std::path::PathBuf,
    pub world_center_xz: [f32; 2],
}

/// Generic city-wide streaming manager: indexes hundreds or thousands of municipal LiDAR/volumetric
/// tiles in < 2 ms without loading them all into RAM, and dynamically streams the active neighborhood
/// around the player or editor camera into 6 batched GPU meshes!
#[derive(Debug, Clone, Default)]
pub struct CityStreamingManager {
    pub enabled: bool,
    pub tiles_dir: std::path::PathBuf,
    pub origin_world_xz: [f32; 2],
    pub tile_size_m: f32,
    pub stream_radius_m: f32,
    pub max_buildings: usize,
    pub indexed_tiles: Vec<IndexedUrbanTile>,
    pub last_stream_local_xz: [f32; 2],
    pub active_tiles_loaded: usize,
    pub active_buildings_loaded: usize,
    pub surface_materials: Option<crate::urban_surfaces::UrbanSurfaceMaterials>,
    parsed_tiles: HashMap<PathBuf, CachedUrbanTile>,
}

#[derive(Clone, Debug)]
struct CachedUrbanTile {
    modified: Option<SystemTime>,
    length: u64,
    json: Arc<Value>,
}

impl CityStreamingManager {
    pub fn from_config(config: &Value, project: &std::path::Path) -> Option<Self> {
        let directory = config["tiles_dir"].as_str()?;
        let center = &config["center_xz"];
        let mut manager = Self::index_directory(
            project.join(directory),
            [
                center[0].as_f64().unwrap_or(0.0) as f32,
                center[1].as_f64().unwrap_or(0.0) as f32,
            ],
            config["tile_size_m"].as_f64().unwrap_or(500.0) as f32,
            config["radius_m"].as_f64().unwrap_or(150.0) as f32,
            config["max_buildings"].as_u64().unwrap_or(220) as usize,
        );
        manager.surface_materials =
            crate::urban_surfaces::UrbanSurfaceMaterials::from_config(config, project);
        Some(manager)
    }

    /// Indexes all `<tx>_<tz>.json` tile files inside `tiles_dir` in milliseconds.
    pub fn index_directory(
        tiles_dir: std::path::PathBuf,
        origin_world_xz: [f32; 2],
        tile_size_m: f32,
        stream_radius_m: f32,
        max_buildings: usize,
    ) -> Self {
        let mut indexed = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&tiles_dir) {
            for e in entries.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) != Some("json") {
                    continue;
                }
                let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                let parts: Vec<&str> = stem.split('_').collect();
                if parts.len() == 2 {
                    if let (Ok(tx), Ok(tz)) = (parts[0].parse::<i32>(), parts[1].parse::<i32>()) {
                        let wx = (tx as f32 + 0.5) * tile_size_m;
                        let wz = (tz as f32 + 0.5) * tile_size_m;
                        indexed.push(IndexedUrbanTile {
                            tx,
                            tz,
                            path: p,
                            world_center_xz: [wx, wz],
                        });
                    }
                }
            }
        }
        Self {
            enabled: !indexed.is_empty(),
            tiles_dir,
            origin_world_xz,
            tile_size_m,
            stream_radius_m,
            max_buildings,
            indexed_tiles: indexed,
            last_stream_local_xz: [f32::MAX, f32::MAX],
            active_tiles_loaded: 0,
            active_buildings_loaded: 0,
            surface_materials: None,
            parsed_tiles: HashMap::new(),
        }
    }

    pub fn start_worker(
        &mut self,
    ) -> std::io::Result<crate::urban_stream_worker::UrbanStreamWorker> {
        let worker = crate::urban_stream_worker::UrbanStreamWorker::new(self.clone())?;
        // The worker becomes the sole owner of the decoded tile cache.
        self.parsed_tiles.clear();
        Ok(worker)
    }

    /// Returns true if the viewer has moved far enough from the last streamed center to warrant a chunk refresh.
    pub fn needs_stream_update(&self, viewer_local_xz: [f32; 2], hysteresis_m: f32) -> bool {
        if !self.enabled {
            return false;
        }
        let dx = viewer_local_xz[0] - self.last_stream_local_xz[0];
        let dz = viewer_local_xz[1] - self.last_stream_local_xz[1];
        dx.hypot(dz) >= hysteresis_m
    }

    /// Streams the nearest tiles surrounding `viewer_local_xz` (in local metric coordinates relative to `origin_world_xz`)
    /// and returns a freshly batched `ImportedUrbanDistrict` ready for Vulkan GPU upload!
    pub fn stream_around(&mut self, viewer_local_xz: [f32; 2]) -> Result<ImportedUrbanDistrict> {
        self.prepare_district(viewer_local_xz, &|| false)
    }

    pub(crate) fn prepare_district(
        &mut self,
        viewer_local_xz: [f32; 2],
        cancelled: &impl Fn() -> bool,
    ) -> Result<ImportedUrbanDistrict> {
        let vw_x = self.origin_world_xz[0] + viewer_local_xz[0];
        let vw_z = self.origin_world_xz[1] + viewer_local_xz[1];
        let search_r = self.stream_radius_m + self.tile_size_m * 0.85;

        let mut nearby: Vec<(f32, &IndexedUrbanTile)> = self
            .indexed_tiles
            .iter()
            .filter_map(|t| {
                let d = (t.world_center_xz[0] - vw_x).hypot(t.world_center_xz[1] - vw_z);
                if d <= search_r {
                    Some((d, t))
                } else {
                    None
                }
            })
            .collect();
        nearby.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        nearby.truncate(16);

        // Evict tiles outside this request before admitting new ones. The resident
        // parsed cache therefore never exceeds the active tile cap, including on teleport.
        self.parsed_tiles
            .retain(|path, _| nearby.iter().any(|(_, tile)| tile.path == *path));
        let mut parsed = Vec::with_capacity(nearby.len());
        for (_, tile) in nearby {
            anyhow::ensure!(!cancelled(), "District refresh superseded");
            let metadata = std::fs::metadata(&tile.path)?;
            let modified = metadata.modified().ok();
            let length = metadata.len();
            if let Some(entry) = self.parsed_tiles.get(&tile.path) {
                if modified.is_some() && entry.modified == modified && entry.length == length {
                    parsed.push(Arc::clone(&entry.json));
                    continue;
                }
            }
            let mut json = serde_json::from_slice::<Value>(&std::fs::read(&tile.path)?)?;
            if let Some(layers) = self
                .surface_materials
                .as_ref()
                .and_then(|materials| {
                    materials
                        .signage_tiles
                        .get(tile.path.file_stem()?.to_str()?)
                })
                .and_then(Value::as_object)
            {
                if let Some(tile_object) = json.as_object_mut() {
                    if let Some(signage) = tile_object
                        .entry("signage")
                        .or_insert_with(|| serde_json::json!({}))
                        .as_object_mut()
                    {
                        for (layer, records) in layers {
                            signage.entry(layer).or_insert_with(|| records.clone());
                        }
                    }
                }
            }
            let json = Arc::new(json);
            self.parsed_tiles.insert(
                tile.path.clone(),
                CachedUrbanTile {
                    modified,
                    length,
                    json: Arc::clone(&json),
                },
            );
            parsed.push(json);
        }
        let district = build_urban_district(
            &parsed,
            self.origin_world_xz,
            viewer_local_xz,
            self.stream_radius_m,
            self.max_buildings,
            self.surface_materials.as_ref(),
            cancelled,
        )?;
        self.active_tiles_loaded = parsed.len();
        self.last_stream_local_xz = viewer_local_xz;
        self.active_buildings_loaded = district.building_count;
        Ok(district)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_stream_test_tile(tile_x: i32, tile_z: i32, building_x: f32, building_z: f32) -> String {
        let elevation = vec![46.5; 51 * 51];
        serde_json::json!({
            "near": {
                "x0": tile_x as f32 * 500.0,
                "z0": tile_z as f32 * 500.0,
                "s": 10.0,
                "nx": 51,
                "nz": 51,
                "h": elevation
            },
            "buildings": [{
                "id": format!("test_{}_{}", tile_x, tile_z),
                "h": 8.0,
                "p": [building_x - 2.0, building_z - 2.0,
                      building_x + 2.0, building_z - 2.0,
                      building_x + 2.0, building_z + 2.0,
                      building_x - 2.0, building_z + 2.0]
            }],
            "roads": []
        })
        .to_string()
    }

    fn horizontal_bounds(mesh: &MeshData) -> [f32; 4] {
        mesh.vertices.iter().fold(
            [
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ],
            |[min_x, min_z, max_x, max_z], vertex| {
                [
                    min_x.min(vertex.position[0]),
                    min_z.min(vertex.position[2]),
                    max_x.max(vertex.position[0]),
                    max_z.max(vertex.position[2]),
                ]
            },
        )
    }

    #[test]
    fn city_stream_window_stays_fixed_and_follows_viewer_over_multi_kilometer_travel() {
        let tiles_dir = std::env::temp_dir().join(format!(
            "red-dragon-stream-window-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&tiles_dir).unwrap();
        let tiles = [
            (0, 0, 10.0, 10.0),
            (5, 0, 2_510.0, 10.0),
            (6, 2, 3_010.0, 1_210.0),
        ];
        for &(tx, tz, bx, bz) in &tiles {
            std::fs::write(
                tiles_dir.join(format!("{tx}_{tz}.json")),
                make_stream_test_tile(tx, tz, bx, bz),
            )
            .unwrap();
        }

        let radius = 100.0;
        let mut streamer =
            CityStreamingManager::index_directory(tiles_dir.clone(), [0.0, 0.0], 500.0, radius, 16);
        let half_extent = radius + 40.0;
        for viewer in [[0.0, 0.0], [2_500.0, 0.0], [3_000.0, 1_200.0]] {
            let district = streamer.stream_around(viewer).unwrap();
            assert_eq!(streamer.active_tiles_loaded, 1);
            assert_eq!(streamer.parsed_tiles.len(), 1);
            assert_eq!(
                district.building_count, 1,
                "stream should choose the tile around {viewer:?}"
            );
            let [min_x, min_z, max_x, max_z] = horizontal_bounds(&district.terrain_mesh);
            assert!((min_x - (viewer[0] - half_extent)).abs() < 1e-3);
            assert!((max_x - (viewer[0] + half_extent)).abs() < 1e-3);
            assert!((min_z - (viewer[1] - half_extent)).abs() < 1e-3);
            assert!((max_z - (viewer[1] + half_extent)).abs() < 1e-3);
        }

        let last_tile = tiles_dir.join("6_2.json");
        let cached = Arc::clone(&streamer.parsed_tiles[&last_tile].json);
        streamer.stream_around([3_030.0, 1_210.0]).unwrap();
        assert!(Arc::ptr_eq(
            &cached,
            &streamer.parsed_tiles[&last_tile].json
        ));

        // A changed source must be read again; failure cannot advance the active window.
        std::fs::write(&last_tile, "{").unwrap();
        assert!(streamer.stream_around([3_020.0, 1_210.0]).is_err());
        assert_eq!(streamer.last_stream_local_xz, [3_030.0, 1_210.0]);
        assert_eq!(streamer.active_buildings_loaded, 1);
        std::fs::write(
            &last_tile,
            make_stream_test_tile(6, 2, 3_014.0, 1_210.0) + " ",
        )
        .unwrap();
        streamer.stream_around([3_020.0, 1_210.0]).unwrap();
        assert!(!Arc::ptr_eq(
            &cached,
            &streamer.parsed_tiles[&last_tile].json
        ));

        // Teleport while an earlier request is outstanding. Only the latest
        // district may reach the renderer and collider installer.
        let mut worker = streamer.start_worker().unwrap();
        worker.tick(&mut streamer, [0.0, 0.0], 0.016, 50.0).unwrap();
        let destination = [2_500.0, 0.0];
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            if let Some(district) = worker
                .tick(&mut streamer, destination, 0.016, 50.0)
                .unwrap()
            {
                assert_eq!(district.building_count, 1);
                assert_eq!(streamer.last_stream_local_xz, destination);
                assert_eq!(
                    horizontal_bounds(&district.terrain_mesh)[0],
                    destination[0] - half_extent
                );
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "background district did not arrive"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        drop(worker);
        std::fs::remove_dir_all(tiles_dir).unwrap();
    }

    #[test]
    fn urban_facades_and_stacked_balconies_are_stable_across_tile_order_and_viewer_motion() {
        let materials = crate::urban_surfaces::UrbanSurfaceMaterials::from_config(&serde_json::json!({
            "surface_materials": {"windows":["glass"], "facades":["a","b","c","d","e","f","g","h"],
                "sidewalk":"stone", "curb":"curb", "railings":"iron", "sign_atlas":"sign",
                "entrance_atlas":"door", "shutter_atlas":"shutter", "storefront_atlas":"shop",
                "landmark_xz":[1000,1000],"origin_elevation_m":46.5}
        }),std::path::Path::new(".")).unwrap();
        let tile = |x: f32, z: f32| {
            Arc::new(serde_json::json!({"buildings":[{
                "p":[x,z,x,z+11.,x+15.,z+11.,x+15.,z],"h":18.
            }]}))
        };
        let a = tile(28., 24.);
        let b = tile(36., -27.);
        let first = build_urban_district(
            &[a.clone(), b.clone()],
            [0., 0.],
            [0., 0.],
            110.,
            20,
            Some(&materials),
            &|| false,
        )
        .unwrap();
        let next = build_urban_district(
            &[b, a],
            [0., 0.],
            [8., 2.],
            110.,
            20,
            Some(&materials),
            &|| false,
        )
        .unwrap();
        for group in &first.surface_meshes {
            let other = next
                .surface_meshes
                .iter()
                .find(|m| m.name == group.name)
                .unwrap();
            let sorted_vertices = |m: &MeshData| {
                let mut vertices: Vec<_> = m
                    .vertices
                    .iter()
                    .map(|v| (v.position.map(f32::to_bits), v.uv.map(f32::to_bits)))
                    .collect();
                vertices.sort_unstable();
                vertices
            };
            assert_eq!(group.material_name, other.material_name);
            assert_eq!(
                sorted_vertices(group),
                sorted_vertices(other),
                "{}",
                group.name
            );
        }
        assert!(first
            .surface_meshes
            .iter()
            .any(|m| m.name == "urban_balcony_railings" && m.triangle_count() > 0));
    }

    #[test]
    fn test_city_car_mesh_has_open_cabin_and_interior() {
        let m = build_city_car_mesh();
        let cockpit = build_city_car_cockpit_fallback_mesh();
        let sw = build_city_car_steering_wheel_fallback_mesh();
        assert_eq!(m.name, "mesh_city_car");
        assert_eq!(cockpit.name, "mesh_racing_cockpit");
        assert_eq!(sw.name, "mesh_racing_steering_wheel");
        assert!(
            m.vertices.len() + cockpit.vertices.len() + sw.vertices.len() > 350,
            "expected detailed open-cabin car + cockpit + wheel assembly"
        );
        assert_eq!(m.indices.len() % 3, 0);
        assert_eq!(cockpit.indices.len() % 3, 0);
        assert_eq!(sw.indices.len() % 3, 0);
        // Verify glowing gauge vertices exist inside the untinted driver cockpit around (-0.44..-0.28, 0.91, 0.56)
        let has_gauges = cockpit.vertices.iter().any(|v| {
            v.position[0] < -0.15
                && v.position[1] > 0.85
                && v.position[1] < 0.98
                && v.position[2] > 0.50
                && v.color[2] > 0.9
        });
        assert!(
            has_gauges,
            "city car cockpit should include glowing dashboard gauges"
        );
        // Verify driver seat vertices exist around x = -0.36, y = 0.42
        let has_driver_seat = cockpit.vertices.iter().any(|v| {
            (v.position[0] + 0.36).abs() < 0.30
                && v.position[1] > 0.34
                && v.position[1] < 0.52
                && v.position[2].abs() < 0.40
        });
        assert!(
            has_driver_seat,
            "city car cockpit should include sculpted driver seat"
        );
        assert!(
            m.vertices.iter().all(|v| v.position[1] >= 0.19),
            "rolling wheels belong to articulated children, not the fixed chassis mesh"
        );
        let wheels = build_city_car_wheel_mesh();
        assert_eq!(wheels.name, "mesh_city_car_wheel");
        assert!(wheels.vertices.iter().all(|v| v.position[0].abs() <= 0.15
            && v.position[1].abs() <= 0.35
            && v.position[2].abs() <= 0.35));
        assert_eq!(CITY_CAR_WHEEL_CENTERS.len(), 4);
    }

    #[test]
    fn city_scooter_wheels_are_separate_and_match_the_vehicle_preset() {
        let body = build_scooter_mesh();
        assert_eq!(body.name, "mesh_city_scooter");
        assert!(body
            .vertices
            .iter()
            .all(|vertex| vertex.position[1] >= 0.19));
        let wheel = build_city_scooter_wheel_mesh();
        assert_eq!(wheel.name, "mesh_city_scooter_wheel");
        assert!(wheel.vertices.iter().all(|vertex| {
            vertex.position[0].abs() <= 0.08
                && vertex.position[1].abs() <= 0.126
                && vertex.position[2].abs() <= 0.126
        }));
        assert_eq!(
            CITY_SCOOTER_WHEEL_CENTERS,
            [[0.0, 0.125, 0.43], [0.0, 0.125, -0.43]]
        );
    }

    #[test]
    fn tile_props_and_fences_generate_positioned_geometry() {
        let tile = serde_json::json!({
            "near": { "x0": -50.0, "z0": -50.0, "s": 10.0, "nx": 11, "nz": 11, "h": vec![46.5; 121] },
            "props": { "items": [{ "kind": "tree", "p": [12.0, 6.0] }] },
            "fences": { "items": [{ "p": [20.0, 0.0, 24.0, 0.0], "height": 1.2 }] },
            "buildings": [],
            "roads": []
        })
        .to_string();
        let array_layer_tile = serde_json::json!({
            "near": { "x0": -50.0, "z0": -50.0, "s": 10.0, "nx": 11, "nz": 11, "h": vec![46.5; 121] },
            "props": [{ "kind": "bench", "p": [16.0, 8.0] }],
            "fences": [{ "p": [30.0, 0.0, 33.0, 0.0] }],
            "buildings": [],
            "roads": []
        }).to_string();
        let district =
            import_urban_lidar_tiles(&[tile, array_layer_tile], [0.0, 0.0], 100.0, 16).unwrap();
        assert_eq!(district.props_mesh.name, "urban_lidar_props");
        assert_eq!(district.fences_mesh.name, "urban_lidar_fences");
        assert!(district.props_mesh.triangle_count() > 0);
        assert!(district.fences_mesh.triangle_count() > 0);

        let (prop_min_x, prop_max_x) = district
            .props_mesh
            .vertices
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v.position[0]), hi.max(v.position[0]))
            });
        assert!(prop_min_x < 12.0 && prop_max_x > 16.5, "props from object.items and array layers should appear at x=12 and x=16, got [{prop_min_x}, {prop_max_x}]");
        let (fence_min_x, fence_max_x) = district
            .fences_mesh
            .vertices
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v.position[0]), hi.max(v.position[0]))
            });
        assert!(fence_min_x <= 20.0 && fence_max_x >= 33.0, "fences from object.items and array layers should span [20, 24] and [30, 33], got [{fence_min_x}, {fence_max_x}]");
        assert!(
            district
                .fences_mesh
                .vertices
                .iter()
                .any(|v| v.position[1] > 1.0),
            "fence rails/posts should rise above ground"
        );
    }
}
