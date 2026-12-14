//! Mandato 65 (WS178–WS190 & §19–§21) — Palermo Dataset Integration, Hierarchy Migration,
//! Noce High-Fidelity Vertical Slice, Citywide Streaming & Persistence.
//!
//! Cleanly separated from generic engine geometry/building/road modules (§3).

use crate::building_m65::{
    BuildingArchetypeM65, BuildingM65, DataProvenance, InteriorAccessibility, UrbanLodLevel,
};
use crate::road_urban_m65::{build_road_ultimate_m65, BuiltRoadOutput, ParkingKind, RoadCrossSectionM65};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Clone, Deserialize)]
pub struct PalermoBuildingRaw {
    #[serde(default)]
    pub id: String,
    #[serde(default = "default_h")]
    pub h: f32,
    #[serde(default)]
    pub c: i32,
    #[serde(default)]
    pub p: Vec<f32>, // flat [x0, z0, x1, z1, ...]
    #[serde(default)]
    pub n: Option<String>,
    #[serde(default)]
    pub am: Option<String>,
    #[serde(default)]
    pub g: Option<f32>,
    #[serde(default)]
    pub r: Option<f32>,
}

fn default_h() -> f32 {
    12.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct PalermoRoadRaw {
    #[serde(default = "default_w")]
    pub w: f32,
    #[serde(default)]
    pub k: String,
    #[serde(default)]
    pub n: Option<String>,
    #[serde(default)]
    pub o: Option<i32>,
    #[serde(default)]
    pub p: Vec<f32>, // flat [x0, z0, x1, z1, ...]
}

fn default_w() -> f32 {
    6.0
}

#[derive(Debug, Clone, Deserialize)]
pub struct PalermoTileRaw {
    #[serde(default)]
    pub buildings: Vec<PalermoBuildingRaw>,
    #[serde(default)]
    pub roads: Vec<PalermoRoadRaw>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PalermoTileSummary {
    pub tile_key: String,
    pub path: String,
    pub building_count: usize,
    pub road_count: usize,
    pub named_buildings: usize,
    pub named_roads: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PalermoDatasetInventory {
    pub data_dir: String,
    pub palermo_tiles_count: usize,
    pub total_buildings: usize,
    pub total_roads: usize,
    pub noce_root_tiles_count: usize,
    pub noce_buildings: usize,
    pub noce_roads: usize,
    pub osm_district_sources: Vec<String>,
    pub scan_elapsed_ms: u128,
    pub sample_tiles: Vec<PalermoTileSummary>,
}

/// Scans the full Palermo dataset directory in parallel using Rayon (WS178).
pub fn scan_palermo_dataset(data_dir: &Path) -> anyhow::Result<PalermoDatasetInventory> {
    let t0 = Instant::now();
    let tiles_dir = data_dir.join("palermo_tiles");
    let mut tile_files: Vec<PathBuf> = Vec::new();
    if tiles_dir.exists() {
        for entry in std::fs::read_dir(&tiles_dir)? {
            let p = entry?.path();
            if p.extension().and_then(|e| e.to_str()) == Some("json") {
                tile_files.push(p);
            }
        }
    }
    tile_files.sort();

    let summaries: Vec<PalermoTileSummary> = tile_files
        .par_iter()
        .filter_map(|p| {
            let raw_str = std::fs::read_to_string(p).ok()?;
            let tile: PalermoTileRaw = serde_json::from_str(&raw_str).ok()?;
            let key = p.file_stem()?.to_string_lossy().to_string();
            let named_b = tile.buildings.iter().filter(|b| b.n.as_deref().map(|s| !s.is_empty()).unwrap_or(false)).count();
            let named_r = tile.roads.iter().filter(|r| r.n.as_deref().map(|s| !s.is_empty()).unwrap_or(false)).count();
            Some(PalermoTileSummary {
                tile_key: key,
                path: p.display().to_string(),
                building_count: tile.buildings.len(),
                road_count: tile.roads.len(),
                named_buildings: named_b,
                named_roads: named_r,
            })
        })
        .collect();

    let total_buildings: usize = summaries.iter().map(|s| s.building_count).sum();
    let total_roads: usize = summaries.iter().map(|s| s.road_count).sum();

    // Scan root Noce tiles (`palermo_tile_*.json`)
    let mut noce_files = Vec::new();
    if data_dir.exists() {
        for entry in std::fs::read_dir(data_dir)? {
            let p = entry?.path();
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                if name.starts_with("palermo_tile_") && name.ends_with(".json") {
                    noce_files.push(p);
                }
            }
        }
    }
    let mut noce_buildings = 0usize;
    let mut noce_roads = 0usize;
    for p in &noce_files {
        if let Ok(raw) = std::fs::read_to_string(p) {
            if let Ok(tile) = serde_json::from_str::<PalermoTileRaw>(&raw) {
                noce_buildings += tile.buildings.len();
                noce_roads += tile.roads.len();
            }
        }
    }

    let mut osm_sources = Vec::new();
    let gis_root = data_dir.join("gis_sources");
    if gis_root.exists() {
        for sub in std::fs::read_dir(&gis_root)?.flatten() {
            let sp = sub.path();
            if sp.is_dir() {
                if let Ok(rd) = std::fs::read_dir(&sp) {
                    for entry in rd.flatten() {
                        let p = entry.path();
                        if p.extension().and_then(|e| e.to_str()) == Some("json") {
                            if let Some(n) = p.file_name().and_then(|x| x.to_str()) {
                                osm_sources.push(n.to_string());
                            }
                        }
                    }
                }
            }
        }
        osm_sources.sort();
    }

    Ok(PalermoDatasetInventory {
        data_dir: data_dir.display().to_string(),
        palermo_tiles_count: summaries.len(),
        total_buildings,
        total_roads,
        noce_root_tiles_count: noce_files.len(),
        noce_buildings,
        noce_roads,
        osm_district_sources: osm_sources,
        scan_elapsed_ms: t0.elapsed().as_millis(),
        sample_tiles: summaries.into_iter().take(20).collect(),
    })
}

/// Deterministic hash for stable per-building seed from OSM ID.
fn stable_seed(id: &str, idx: usize) -> u64 {
    let mut h = 0xcbf29ce484222325u64 ^ (idx as u64);
    for b in id.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Assigns a coherent Palermo architectural archetype based on real metadata & district (WS180).
pub fn assign_palermo_archetype(raw: &PalermoBuildingRaw, tile_key: &str) -> BuildingArchetypeM65 {
    if let Some(ref am) = raw.am {
        let a = am.to_lowercase();
        if a.contains("school") || a.contains("church") || a.contains("hospital") || a.contains("public") || a.contains("theatre") {
            return BuildingArchetypeM65::PublicCivic;
        }
        if a.contains("shop") || a.contains("supermarket") || a.contains("bank") || a.contains("cafe") {
            return BuildingArchetypeM65::CommercialCorner;
        }
        if a.contains("industrial") || a.contains("warehouse") {
            return BuildingArchetypeM65::IndustrialWarehouse;
        }
    }
    let floors = ((raw.h / 3.2).round() as usize).clamp(1, 16);
    if floors <= 2 {
        return BuildingArchetypeM65::CasaBassa;
    }
    if tile_key.contains("-4_") || tile_key.contains("-3_") || tile_key.contains("-5_") {
        // Noce / Zisa / Via Lancia di Brolo urban fabric
        if floors >= 5 {
            BuildingArchetypeM65::NoceCondominio
        } else {
            BuildingArchetypeM65::PalermoNovecentoResidential
        }
    } else if raw.c % 5 == 0 {
        BuildingArchetypeM65::PalermoHistoricMediterranean
    } else if raw.c % 7 == 0 {
        BuildingArchetypeM65::PalermoLibertyVilla
    } else {
        BuildingArchetypeM65::PalermoNovecentoResidential
    }
}

/// Migrates all real Palermo buildings in a tile JSON into independent `BuildingM65` hierarchies (WS181).
pub fn migrate_palermo_tile_buildings(
    tile_path: &Path,
    lod: UrbanLodLevel,
    max_buildings: Option<usize>,
) -> anyhow::Result<Vec<BuildingM65>> {
    let raw_str = std::fs::read_to_string(tile_path)?;
    let tile: PalermoTileRaw = serde_json::from_str(&raw_str)?;
    let tile_key = tile_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "tile".into());

    let limit = max_buildings.unwrap_or(tile.buildings.len()).min(tile.buildings.len());
    let buildings: Vec<BuildingM65> = tile.buildings[..limit]
        .par_iter()
        .enumerate()
        .filter_map(|(i, raw)| {
            if raw.p.len() < 6 {
                return None;
            }
            let n_pts = raw.p.len() / 2;
            let mut cx = 0.0f64;
            let mut cz = 0.0f64;
            for k in 0..n_pts {
                cx += raw.p[k * 2] as f64;
                cz += raw.p[k * 2 + 1] as f64;
            }
            cx /= n_pts as f64;
            cz /= n_pts as f64;

            let mut fp_local: Vec<[f32; 2]> = Vec::with_capacity(n_pts);
            for k in 0..n_pts {
                let lx = (raw.p[k * 2] as f64 - cx) as f32;
                let lz = (raw.p[k * 2 + 1] as f64 - cz) as f32;
                fp_local.push([lx, lz]);
            }
            // Drop duplicate closing vertex if present
            if fp_local.len() > 3 {
                let first = fp_local[0];
                let last = *fp_local.last().unwrap();
                if (first[0] - last[0]).abs() < 1e-3 && (first[1] - last[1]).abs() < 1e-3 {
                    fp_local.pop();
                }
            }
            if fp_local.len() < 3 {
                return None;
            }
            let bid = if raw.id.is_empty() {
                format!("{}_b{:04}", tile_key, i)
            } else {
                raw.id.clone()
            };
            let floors = ((raw.h.max(3.2) / 3.2).round() as usize).clamp(1, 16);
            let arch = assign_palermo_archetype(raw, &tile_key);
            let ground_y = raw.g.unwrap_or(0.0);
            let seed = stable_seed(&bid, i);

            let mut b = BuildingM65::from_footprint(
                bid.clone(),
                bid,
                [cx, cz],
                ground_y,
                fp_local,
                floors,
                arch,
                seed,
            );
            b.tile_key = tile_key.clone();
            b.lod_level = lod;
            b.provenance_footprint = DataProvenance::GeographicReal;
            b.provenance_facade = DataProvenance::ProceduralSynthetic;
            if let Some(ref name) = raw.n {
                if !name.is_empty() {
                    b.display_name = name.clone();
                }
            }
            // Select first few Hero buildings for accessible lobby/interior (WS113)
            if matches!(lod, UrbanLodLevel::Lod0Hero) && i < 3 {
                b.accessibility = InteriorAccessibility::LobbyAccessible;
                b.regenerate_hierarchy();
            }
            Some(b)
        })
        .collect();

    Ok(buildings)
}

/// Converts real Palermo road polylines from a tile JSON into `BuiltRoadOutput`s (WS185).
pub fn migrate_palermo_tile_roads(
    tile_path: &Path,
    max_roads: Option<usize>,
) -> anyhow::Result<Vec<BuiltRoadOutput>> {
    let raw_str = std::fs::read_to_string(tile_path)?;
    let tile: PalermoTileRaw = serde_json::from_str(&raw_str)?;
    let limit = max_roads.unwrap_or(tile.roads.len()).min(tile.roads.len());
    let roads: Vec<BuiltRoadOutput> = tile.roads[..limit]
        .par_iter()
        .enumerate()
        .filter_map(|(i, r)| {
            if r.p.len() < 4 {
                return None;
            }
            let n_pts = r.p.len() / 2;
            let mut pts = Vec::with_capacity(n_pts);
            for k in 0..n_pts {
                pts.push([r.p[k * 2], 0.0, r.p[k * 2 + 1]]);
            }
            let one_way = r.o.unwrap_or(0) != 0;
            let lanes = if r.w >= 10.0 { 4 } else if r.w >= 5.5 { 2 } else { 1 };
            let spec = RoadCrossSectionM65 {
                road_id: format!("palermo_road_{i:04}"),
                street_name: r.n.clone().unwrap_or_else(|| format!("Strada_{i:04}")),
                source_id: "osm_palermo".into(),
                road_kind: if r.k.is_empty() { "residential".into() } else { r.k.clone() },
                one_way,
                lane_count: lanes,
                lane_width_m: (r.w / lanes as f32).clamp(2.4, 3.8),
                parking_right: if lanes >= 2 { ParkingKind::BluePaid } else { ParkingKind::None },
                ..RoadCrossSectionM65::default()
            };
            Some(build_road_ultimate_m65(&pts, &spec, (n_pts * 3).clamp(8, 36)))
        })
        .collect();
    Ok(roads)
}

/// Citywide streaming & per-building persistence manager (WS188–WS189, GEO11/GEO12).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PalermoStreamPersistence {
    pub active_tiles: Vec<String>,
    pub saved_overrides: HashMap<String, HashMap<String, String>>, // building_id -> (component_id -> material)
    pub saved_floor_counts: HashMap<String, usize>,
}

impl PalermoStreamPersistence {
    pub fn record_building_state(&mut self, b: &BuildingM65) {
        self.saved_floor_counts.insert(b.building_id.clone(), b.floors);
        let mut comp_map = HashMap::new();
        for c in &b.components {
            if c.manual_override {
                if let Some(ref m) = c.material_override {
                    comp_map.insert(c.component_id.clone(), m.clone());
                }
            }
        }
        if !comp_map.is_empty() {
            self.saved_overrides.insert(b.building_id.clone(), comp_map);
        }
    }

    pub fn restore_building_state(&self, b: &mut BuildingM65) {
        if let Some(&fl) = self.saved_floor_counts.get(&b.building_id) {
            if fl != b.floors {
                b.floors = fl;
                b.regenerate_hierarchy();
            }
        }
        if let Some(comp_map) = self.saved_overrides.get(&b.building_id) {
            for (cid, mat) in comp_map {
                b.edit_component_material(cid, mat);
            }
        }
    }

    pub fn save_to_disk(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn load_from_disk(path: &Path) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_palermo_persistence_roundtrip() {
        let mut b = BuildingM65::rectangular("w_noce_01", 10.0, 8.0, 4, BuildingArchetypeM65::NoceCondominio, 99);
        let wid = b.components.iter().find(|c| c.kind == "Window").unwrap().component_id.clone();
        b.edit_component_material(&wid, "mat_wood_shutter_brown");
        b.add_floor();

        let mut sp = PalermoStreamPersistence::default();
        sp.record_building_state(&b);
        let tmp = std::env::temp_dir().join("rde_m65_palermo_persist.json");
        sp.save_to_disk(&tmp).unwrap();
        let sp2 = PalermoStreamPersistence::load_from_disk(&tmp).unwrap();

        // Simulate stream-out & stream-in from fresh default building
        let mut b_reloaded = BuildingM65::rectangular("w_noce_01", 10.0, 8.0, 4, BuildingArchetypeM65::NoceCondominio, 99);
        sp2.restore_building_state(&mut b_reloaded);
        assert_eq!(b_reloaded.floors, 5);
        assert_eq!(
            b_reloaded.components.iter().find(|c| c.component_id == wid).unwrap().material_override.as_deref(),
            Some("mat_wood_shutter_brown")
        );
        let _ = std::fs::remove_file(&tmp);
    }
}
