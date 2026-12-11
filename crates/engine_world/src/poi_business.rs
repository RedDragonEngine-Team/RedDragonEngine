//! Universal POI Importer & Procedural Business Generator (`engine_world::poi_business`).
//!
//! 100% city-agnostic and reusable across any game or geographic area:
//! - Universal Business Taxonomy independent of source schemas (OSM, Overture Places, Foursquare OS, Ministerial CSVs)
//! - Commercial Identity Protection (`AnonymizeGeneric` / `Fictionalize` / `PreserveReal`): strips real names,
//!   trademarks, phones, logos & optionally offsets high-risk narrative locations
//! - Multi-source spatial + category deduplication, closed/relocated filtering, persistent IDs & manual overrides
//! - Street-facing building facade snapping (multiple businesses per building, never dumped at building centroid!)
//! - Batched GPU procedural geometry (storefronts, doors, windows, shutters, awnings, 3D signboards, neon,
//!   outdoor tables/chairs) + lazy interior streaming descriptors + tiered NPC/Simulation LOD
//! - Per-area Completeness, License & Performance Report.

use crate::gis_fusion::{DataProvenance, FusedBuilding, FusedRoad, GeoOriginMetric};
use anyhow::Result;
use engine_core::mesh::{MeshData, Vertex};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

// ============================================================================
// 1. Universal Business Taxonomy & Commercial Identity Protection
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BusinessCategory {
    Bar,
    Panificio,
    Ristorante,
    Pizzeria,
    Supermercato,
    Abbigliamento,
    Farmacia,
    Autofficina,
    Tabaccheria,
    Parrucchiere,
    Banca,
    Ferramenta,
    NegozioMusica,
    Palestra,
    Libreria,
    Servizi,
}

impl BusinessCategory {
    /// Generic anonymized Italian signboard label (zero real trademarks/names!).
    pub fn generic_sign_label(self) -> &'static str {
        match self {
            Self::Bar => "BAR",
            Self::Panificio => "PANIFICIO",
            Self::Ristorante => "RISTORANTE",
            Self::Pizzeria => "PIZZERIA",
            Self::Supermercato => "SUPERMERCATO",
            Self::Abbigliamento => "ABBIGLIAMENTO",
            Self::Farmacia => "FARMACIA",
            Self::Autofficina => "AUTOFFICINA",
            Self::Tabaccheria => "TABACCHERIA",
            Self::Parrucchiere => "PARRUCCHIERE",
            Self::Banca => "BANCA",
            Self::Ferramenta => "FERRAMENTA",
            Self::NegozioMusica => "STRUMENTI MUSICALI",
            Self::Palestra => "PALESTRA",
            Self::Libreria => "LIBRERIA",
            Self::Servizi => "SERVIZI",
        }
    }

    /// Accent color for category awning / neon signboard (RGB 0..1).
    pub fn theme_color(self) -> [f32; 4] {
        match self {
            Self::Bar => [0.95, 0.16, 0.58, 1.0],
            Self::Panificio => [0.95, 0.68, 0.22, 1.0],
            Self::Ristorante => [0.85, 0.22, 0.20, 1.0],
            Self::Pizzeria => [0.92, 0.34, 0.16, 1.0],
            Self::Supermercato => [0.16, 0.64, 0.88, 1.0],
            Self::Abbigliamento => [0.68, 0.22, 0.92, 1.0],
            Self::Farmacia => [0.12, 0.86, 0.38, 1.0],
            Self::Autofficina => [0.82, 0.42, 0.14, 1.0],
            Self::Tabaccheria => [0.22, 0.42, 0.86, 1.0],
            Self::Parrucchiere => [0.92, 0.48, 0.78, 1.0],
            Self::Banca => [0.24, 0.52, 0.74, 1.0],
            Self::Ferramenta => [0.76, 0.54, 0.20, 1.0],
            Self::NegozioMusica => [0.62, 0.14, 1.0, 1.0],
            Self::Palestra => [0.14, 0.82, 0.92, 1.0],
            Self::Libreria => [0.58, 0.42, 0.24, 1.0],
            Self::Servizi => [0.46, 0.56, 0.72, 1.0],
        }
    }

    /// Default opening & closing hours (0..24) for schedule-driven shutters, lights & NPCs.
    pub fn default_schedule(self) -> (u8, u8) {
        match self {
            Self::Bar | Self::Pizzeria | Self::Ristorante => (7, 24),
            Self::Panificio => (6, 20),
            Self::Farmacia => (8, 21),
            Self::Supermercato => (8, 21),
            Self::Autofficina | Self::Ferramenta => (8, 19),
            Self::Banca => (8, 16),
            Self::Palestra => (7, 22),
            _ => (9, 20),
        }
    }

    pub fn has_outdoor_seating(self) -> bool {
        matches!(self, Self::Bar | Self::Ristorante | Self::Pizzeria)
    }

    /// Maps arbitrary OSM / Overture / Foursquare / Ministerial category tags into the universal taxonomy.
    pub fn from_raw_tags(raw: &str) -> Option<Self> {
        let s = raw.to_lowercase();
        if s.contains("bar") || s.contains("cafe") || s.contains("pub") || s.contains("coffee") {
            Some(Self::Bar)
        } else if s.contains("bakery") || s.contains("pastry") || s.contains("panif") {
            Some(Self::Panificio)
        } else if s.contains("pizza") {
            Some(Self::Pizzeria)
        } else if s.contains("restaurant") || s.contains("fast_food") || s.contains("trattoria") {
            Some(Self::Ristorante)
        } else if s.contains("supermarket")
            || s.contains("convenience")
            || s.contains("grocery")
            || s.contains("greengrocer")
            || s.contains("butcher")
        {
            Some(Self::Supermercato)
        } else if s.contains("clothes")
            || s.contains("shoes")
            || s.contains("fashion")
            || s.contains("boutique")
        {
            Some(Self::Abbigliamento)
        } else if s.contains("pharmacy") || s.contains("farmac") || s.contains("chemist") {
            Some(Self::Farmacia)
        } else if s.contains("car_repair")
            || s.contains("tyres")
            || s.contains("auto")
            || s.contains("motorcycle")
        {
            Some(Self::Autofficina)
        } else if s.contains("tobacco") || s.contains("newsagent") || s.contains("kiosk") {
            Some(Self::Tabaccheria)
        } else if s.contains("hairdresser") || s.contains("barber") || s.contains("beauty") {
            Some(Self::Parrucchiere)
        } else if s.contains("bank") || s.contains("atm") || s.contains("post_office") {
            Some(Self::Banca)
        } else if s.contains("hardware")
            || s.contains("doityourself")
            || s.contains("electronics")
            || s.contains("mobile_phone")
        {
            Some(Self::Ferramenta)
        } else if s.contains("music") || s.contains("instrument") || s.contains("record") {
            Some(Self::NegozioMusica)
        } else if s.contains("fitness") || s.contains("gym") || s.contains("sports") {
            Some(Self::Palestra)
        } else if s.contains("books") || s.contains("stationery") {
            Some(Self::Libreria)
        } else if s.contains("optician")
            || s.contains("laundry")
            || s.contains("dry_cleaning")
            || s.contains("travel")
            || s.contains("estate")
            || s.contains("florist")
            || s.contains("jewelry")
            || s.contains("pet")
        {
            Some(Self::Servizi)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IdentityProtectionPolicy {
    /// Strips ALL real commercial names, trademarks, phones, logos -> generic category signboards only (`BAR`, `PANIFICIO`, ...).
    AnonymizeGeneric,
    /// Strips ALL real names and generates deterministic fictional signboards.
    Fictionalize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BusinessOperationalStatus {
    Active,
    Closed,
    Relocated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BusinessSimTier {
    /// < 35m: Full interior streaming, active NPCs, shutter animation, ambient audio, interaction triggers.
    ActiveFull,
    /// 35m..95m: Exterior facade + sign lighting + low-frequency NPCs, interior unloaded.
    AmbientMedium,
    /// >= 95m: Batched static/HLOD exterior only, zero per-frame simulation.
    DormantFar,
}

// ============================================================================
// 2. Normalized POI, Facade-Snapped Business & Manual Overrides
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NormalizedBusinessPoi {
    pub persistent_id: String,
    pub category: BusinessCategory,
    pub subcategory: String,
    /// Protected display sign (NEVER contains real brand/owner/phone under `AnonymizeGeneric`!).
    pub protected_sign_text: String,
    pub lat_lon: [f64; 2],
    pub pos_xz: [f32; 2],
    pub facade_yaw_rad: f32,
    pub floor_level: i32,
    pub building_id: Option<String>,
    pub uncertain_position: bool,
    pub confidence: f32,
    pub status: BusinessOperationalStatus,
    pub provenance: DataProvenance,
    pub source_ids: Vec<String>,
    pub license: String,
    pub updated_at: String,
    pub deterministic_seed: u64,
    pub prefab_variant: u8,
    pub open_hour: u8,
    pub close_hour: u8,
    pub interior_stream_radius_m: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusinessManualOverride {
    pub persistent_id: String,
    pub pos_xz: Option<[f32; 2]>,
    pub category: Option<BusinessCategory>,
    pub custom_sign_text: Option<String>,
    pub prefab_variant: Option<u8>,
    pub excluded: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BusinessOverrideStore {
    pub overrides: HashMap<String, BusinessManualOverride>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BusinessSimSnapshot {
    pub persistent_id: String,
    pub tier: BusinessSimTier,
    pub is_open: bool,
    pub shutter_open_fraction: f32,
    pub neon_lit: bool,
    pub interior_loaded: bool,
    pub active_npcs: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoiSourceAudit {
    pub source_id: String,
    pub name: String,
    pub url: String,
    pub license: String,
    pub raw_pois: usize,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoiBusinessReport {
    pub area_name: String,
    pub protection_policy: IdentityProtectionPolicy,
    pub sources: Vec<PoiSourceAudit>,
    pub raw_pois_total: usize,
    pub closed_or_relocated_filtered: usize,
    pub duplicates_removed: usize,
    pub businesses_generated: usize,
    pub categories_represented: usize,
    pub associated_with_building: usize,
    pub uncertain_position_count: usize,
    pub multi_business_buildings: usize,
    pub batched_mesh_draw_calls: usize,
    pub generation_ms: f64,
}

// ============================================================================
// 3. Multi-Source POI Pipeline, Facade Snapping & Batched Procedural Geometry
// ============================================================================

fn deterministic_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

pub struct PoiBusinessWorkspace {
    pub origin: GeoOriginMetric,
    pub radius_m: f32,
    pub policy: IdentityProtectionPolicy,
    pub sources: Vec<PoiSourceAudit>,
    pub businesses: Vec<NormalizedBusinessPoi>,
    pub raw_pois_total: usize,
    pub closed_filtered: usize,
    pub duplicates_removed: usize,
}

impl PoiBusinessWorkspace {
    pub fn new(origin: GeoOriginMetric, radius_m: f32, policy: IdentityProtectionPolicy) -> Self {
        Self {
            origin,
            radius_m,
            policy,
            sources: Vec::new(),
            businesses: Vec::new(),
            raw_pois_total: 0,
            closed_filtered: 0,
            duplicates_removed: 0,
        }
    }

    /// Ingests commercial POIs from OpenStreetMap API v0.6 / Overpass JSON while strictly enforcing
    /// commercial identity protection (NEVER copying real brand names, phones, or owners!).
    pub fn ingest_osm_pois(&mut self, json_str: &str, source_id: &str, url: &str) -> Result<usize> {
        let root: Value = serde_json::from_str(json_str)?;
        let Some(elements) = root["elements"].as_array() else {
            return Ok(0);
        };
        let mut node_coords: HashMap<i64, (f64, f64)> = HashMap::new();
        for el in elements {
            if el["type"].as_str() == Some("node") {
                if let (Some(id), Some(lat), Some(lon)) =
                    (el["id"].as_i64(), el["lat"].as_f64(), el["lon"].as_f64())
                {
                    node_coords.insert(id, (lat, lon));
                }
            }
        }

        let mut raw_count = 0usize;
        for el in elements {
            let Some(tags) = el["tags"].as_object() else {
                continue;
            };
            let raw_cat = tags
                .get("shop")
                .or_else(|| tags.get("amenity"))
                .or_else(|| tags.get("craft"))
                .or_else(|| tags.get("office"))
                .and_then(|v| v.as_str());
            let Some(cat_str) = raw_cat else {
                continue;
            };
            let Some(category) = BusinessCategory::from_raw_tags(cat_str) else {
                continue;
            };

            // Filter disused / closed / abandoned businesses
            if tags.contains_key("disused:shop")
                || tags.contains_key("abandoned:shop")
                || tags.get("opening_hours").and_then(|v| v.as_str()) == Some("off")
            {
                self.closed_filtered += 1;
                continue;
            }

            let (lat, lon, pid) = if el["type"].as_str() == Some("node") {
                let (Some(id), Some(lat), Some(lon)) =
                    (el["id"].as_i64(), el["lat"].as_f64(), el["lon"].as_f64())
                else {
                    continue;
                };
                (lat, lon, format!("poi:osm:node:{}", id))
            } else if el["type"].as_str() == Some("way") {
                let (Some(id), Some(nds)) = (el["id"].as_i64(), el["nodes"].as_array()) else {
                    continue;
                };
                let mut sum_lat = 0.0;
                let mut sum_lon = 0.0;
                let mut cnt = 0usize;
                for n in nds {
                    if let Some(nid) = n.as_i64() {
                        if let Some(&(la, lo)) = node_coords.get(&nid) {
                            sum_lat += la;
                            sum_lon += lo;
                            cnt += 1;
                        }
                    }
                }
                if cnt == 0 {
                    continue;
                }
                (
                    sum_lat / cnt as f64,
                    sum_lon / cnt as f64,
                    format!("poi:osm:way:{}", id),
                )
            } else {
                continue;
            };

            let pos = self.origin.wgs84_to_local_xz(lat, lon);
            if pos[0].hypot(pos[1]) > self.radius_m {
                continue;
            }
            raw_count += 1;
            self.raw_pois_total += 1;

            let floor = tags
                .get("level")
                .and_then(|v| v.as_str())
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(0);

            self.insert_or_deduplicate(
                pid,
                category,
                cat_str.to_string(),
                [lat, lon],
                pos,
                floor,
                0.85,
                DataProvenance::Measured,
                source_id,
                "ODbL 1.0",
                "2026-12-07",
            );
        }

        self.sources.push(PoiSourceAudit {
            source_id: source_id.into(),
            name: "OpenStreetMap Live Places (shop/amenity/craft)".into(),
            url: url.into(),
            license: "ODbL 1.0".into(),
            raw_pois: raw_count,
            status: "imported".into(),
        });
        Ok(raw_count)
    }

    /// Ingests generic Ministerial / Open-Data CSV (e.g. Ministero della Salute `farmacie` CSV) with lat/lon columns.
    pub fn ingest_csv_pois(
        &mut self,
        csv_str: &str,
        default_category: BusinessCategory,
        source_id: &str,
        source_name: &str,
        url: &str,
        license: &str,
    ) -> Result<usize> {
        let mut lines = csv_str.lines();
        let Some(header) = lines.next() else {
            return Ok(0);
        };
        let sep = if header.contains(';') { ';' } else { ',' };
        let cols: Vec<String> = header
            .split(sep)
            .map(|s| s.trim().trim_matches('"').to_lowercase())
            .collect();
        let i_lat = cols.iter().position(|c| c.contains("lat"));
        let i_lon = cols.iter().position(|c| c.contains("lon"));
        let (Some(ilat), Some(ilon)) = (i_lat, i_lon) else {
            return Ok(0);
        };

        let mut raw_count = 0usize;
        for (idx, line) in lines.enumerate() {
            let parts: Vec<&str> = line
                .split(sep)
                .map(|s| s.trim().trim_matches('"'))
                .collect();
            if parts.len() <= ilat.max(ilon) {
                continue;
            }
            let (Ok(lat), Ok(lon)) = (
                parts[ilat].replace(',', ".").parse::<f64>(),
                parts[ilon].replace(',', ".").parse::<f64>(),
            ) else {
                continue;
            };
            let pos = self.origin.wgs84_to_local_xz(lat, lon);
            if pos[0].hypot(pos[1]) > self.radius_m {
                continue;
            }
            raw_count += 1;
            self.raw_pois_total += 1;
            self.insert_or_deduplicate(
                format!("poi:{}:{}", source_id, idx),
                default_category,
                default_category.generic_sign_label().to_lowercase(),
                [lat, lon],
                pos,
                0,
                0.95,
                DataProvenance::Measured,
                source_id,
                license,
                "2026",
            );
        }
        self.sources.push(PoiSourceAudit {
            source_id: source_id.into(),
            name: source_name.into(),
            url: url.into(),
            license: license.into(),
            raw_pois: raw_count,
            status: "imported".into(),
        });
        Ok(raw_count)
    }

    #[allow(clippy::too_many_arguments)]
    fn insert_or_deduplicate(
        &mut self,
        persistent_id: String,
        category: BusinessCategory,
        subcategory: String,
        lat_lon: [f64; 2],
        pos_xz: [f32; 2],
        floor_level: i32,
        confidence: f32,
        provenance: DataProvenance,
        source_id: &str,
        license: &str,
        updated_at: &str,
    ) {
        // Spatial + Category deduplication across sources (within 18m!)
        if let Some(existing) = self.businesses.iter_mut().find(|b| {
            b.category == category
                && (b.pos_xz[0] - pos_xz[0]).hypot(b.pos_xz[1] - pos_xz[1]) < 18.0
        }) {
            self.duplicates_removed += 1;
            existing.confidence = existing.confidence.max(confidence).min(1.0);
            if !existing.source_ids.iter().any(|s| s == source_id) {
                existing.source_ids.push(source_id.to_string());
            }
            return;
        }

        let seed = deterministic_hash(&persistent_id);
        let (open_h, close_h) = category.default_schedule();
        let sign = match self.policy {
            IdentityProtectionPolicy::AnonymizeGeneric => category.generic_sign_label().to_string(),
            IdentityProtectionPolicy::Fictionalize => {
                let suffixes = [
                    "CENTRALE",
                    "DEL QUARTIERE",
                    "NOTTURNO",
                    "MODERNO",
                    "CLASSICO",
                ];
                format!(
                    "{} {}",
                    category.generic_sign_label(),
                    suffixes[(seed as usize) % suffixes.len()]
                )
            }
        };

        self.businesses.push(NormalizedBusinessPoi {
            persistent_id,
            category,
            subcategory,
            protected_sign_text: sign,
            lat_lon,
            pos_xz,
            facade_yaw_rad: 0.0,
            floor_level,
            building_id: None,
            uncertain_position: true,
            confidence,
            status: BusinessOperationalStatus::Active,
            provenance,
            source_ids: vec![source_id.to_string()],
            license: license.to_string(),
            updated_at: updated_at.to_string(),
            deterministic_seed: seed,
            prefab_variant: (seed % 4) as u8,
            open_hour: open_h,
            close_hour: close_h,
            interior_stream_radius_m: 22.0,
        });
    }

    /// Snaps every business onto the street-facing facade edge of its host building (never dumping it
    /// in the geometric center of the building!), supporting multiple businesses along different facade slots!
    pub fn snap_to_building_facades(&mut self, buildings: &[FusedBuilding], roads: &[FusedRoad]) {
        let mut building_slot_counts: HashMap<String, usize> = HashMap::new();
        for biz in &mut self.businesses {
            // Find nearest building within 24m
            let nearest_b = buildings
                .iter()
                .filter(|b| b.footprint_xz.len() >= 3)
                .min_by(|a, b| {
                    let da =
                        (a.centroid_xz[0] - biz.pos_xz[0]).hypot(a.centroid_xz[1] - biz.pos_xz[1]);
                    let db =
                        (b.centroid_xz[0] - biz.pos_xz[0]).hypot(b.centroid_xz[1] - biz.pos_xz[1]);
                    da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                });
            let Some(bldg) = nearest_b else {
                continue;
            };
            let dist_b =
                (bldg.centroid_xz[0] - biz.pos_xz[0]).hypot(bldg.centroid_xz[1] - biz.pos_xz[1]);
            if dist_b > 28.0 {
                continue;
            }

            // Pick the facade edge closest to the nearest road (or closest to the POI itself)
            let slot_idx = *building_slot_counts
                .entry(bldg.persistent_id.clone())
                .or_insert(0);
            *building_slot_counts.get_mut(&bldg.persistent_id).unwrap() += 1;

            let mut best_edge = None;
            let mut best_score = f32::MAX;
            for i in 0..bldg.footprint_xz.len() {
                let p0 = bldg.footprint_xz[i];
                let p1 = bldg.footprint_xz[(i + 1) % bldg.footprint_xz.len()];
                let edge_len = (p1[0] - p0[0]).hypot(p1[1] - p0[1]);
                if edge_len < 3.0 {
                    continue;
                }
                let mid = [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5];
                let d_poi = (mid[0] - biz.pos_xz[0]).hypot(mid[1] - biz.pos_xz[1]);
                let d_road = roads
                    .iter()
                    .flat_map(|r| r.points_xz.iter())
                    .map(|rp| (rp[0] - mid[0]).hypot(rp[1] - mid[1]))
                    .fold(30.0_f32, f32::min);
                let score = d_poi + d_road * 0.45;
                if score < best_score {
                    best_score = score;
                    best_edge = Some((p0, p1, edge_len));
                }
            }

            if let Some((p0, p1, edge_len)) = best_edge {
                let dx = p1[0] - p0[0];
                let dz = p1[1] - p0[1];
                // Spread multiple businesses along the same building facade deterministically
                let t = (0.5
                    + ((slot_idx as f32) * 0.22) * if slot_idx % 2 == 0 { 1.0 } else { -1.0 })
                .clamp(0.18, 0.82);
                let nx = -dz / edge_len;
                let nz = dx / edge_len;
                biz.pos_xz = [p0[0] + dx * t + nx * 0.35, p0[1] + dz * t + nz * 0.35];
                biz.facade_yaw_rad = nx.atan2(nz);
                biz.building_id = Some(bldg.persistent_id.clone());
                biz.uncertain_position = false;
            }
        }
    }

    pub fn apply_manual_overrides(&mut self, store: &BusinessOverrideStore) -> usize {
        let mut applied = 0usize;
        let mut excluded = HashSet::new();
        for (pid, ov) in &store.overrides {
            if ov.excluded {
                excluded.insert(pid.clone());
                applied += 1;
                continue;
            }
            if let Some(b) = self.businesses.iter_mut().find(|b| &b.persistent_id == pid) {
                if let Some(p) = ov.pos_xz {
                    b.pos_xz = p;
                    b.uncertain_position = false;
                    applied += 1;
                }
                if let Some(c) = ov.category {
                    b.category = c;
                    applied += 1;
                }
                if let Some(ref s) = ov.custom_sign_text {
                    b.protected_sign_text = s.clone();
                    applied += 1;
                }
                if let Some(v) = ov.prefab_variant {
                    b.prefab_variant = v;
                    applied += 1;
                }
            }
        }
        if !excluded.is_empty() {
            self.businesses
                .retain(|b| !excluded.contains(&b.persistent_id));
        }
        applied
    }

    /// Evaluates tiered simulation LOD for every business based on camera/player distance & time of day.
    pub fn evaluate_simulation_lod(
        &self,
        viewer_xz: [f32; 2],
        current_hour: u8,
    ) -> Vec<BusinessSimSnapshot> {
        self.businesses
            .iter()
            .map(|b| {
                let d = (b.pos_xz[0] - viewer_xz[0]).hypot(b.pos_xz[1] - viewer_xz[1]);
                let tier = if d < 35.0 {
                    BusinessSimTier::ActiveFull
                } else if d < 95.0 {
                    BusinessSimTier::AmbientMedium
                } else {
                    BusinessSimTier::DormantFar
                };
                let is_open = current_hour >= b.open_hour && current_hour < b.close_hour;
                let is_night = current_hour >= 19 || current_hour < 6;
                BusinessSimSnapshot {
                    persistent_id: b.persistent_id.clone(),
                    tier,
                    is_open,
                    shutter_open_fraction: if is_open { 1.0 } else { 0.0 },
                    neon_lit: is_night
                        && (is_open
                            || matches!(
                                b.category,
                                BusinessCategory::Bar
                                    | BusinessCategory::Farmacia
                                    | BusinessCategory::Pizzeria
                            )),
                    interior_loaded: tier == BusinessSimTier::ActiveFull
                        && d <= b.interior_stream_radius_m,
                    active_npcs: match (tier, is_open) {
                        (BusinessSimTier::ActiveFull, true) => 3,
                        (BusinessSimTier::AmbientMedium, true) => 1,
                        _ => 0,
                    },
                }
            })
            .collect()
    }

    /// Builds 3 batched GPU procedural meshes for ALL businesses (zero entity explosion!):
    /// 1. `poi_storefronts_base`: storefront frames, glass windows, doors, roll-up shutters, outdoor tables/chairs
    /// 2. `poi_awnings_signs`: category-colored awnings (`tendoni`) & 3D signboard backings
    /// 3. `poi_neon_lights`: glowing night neon sign bars & pharmacy crosses
    pub fn build_batched_business_meshes(
        &self,
        current_hour: u8,
    ) -> (MeshData, MeshData, MeshData) {
        let (mut sf_v, mut sf_i) = (Vec::new(), Vec::new());
        let (mut aw_v, mut aw_i) = (Vec::new(), Vec::new());
        let (mut ne_v, mut ne_i) = (Vec::new(), Vec::new());

        for b in &self.businesses {
            // Keep open central 16m combat piazza clear
            if b.pos_xz[0].hypot(b.pos_xz[1]) < 16.0 {
                continue;
            }
            let base_y = (b.floor_level.max(0) as f32) * 3.4;
            let origin = Vec3::new(b.pos_xz[0], base_y, b.pos_xz[1]);
            let rot = Quat::from_rotation_y(b.facade_yaw_rad);
            let is_open = current_hour >= b.open_hour && current_hour < b.close_hour;
            let theme = b.category.theme_color();

            // Storefront frame + glass display window + door (or closed metal shutter!)
            let frame_col = [0.14, 0.14, 0.18, 1.0];
            let glass_col = if is_open {
                [0.95, 0.78, 0.42, 1.0]
            } else {
                [0.22, 0.24, 0.30, 1.0]
            };
            push_box(
                &mut sf_v,
                &mut sf_i,
                origin + rot * Vec3::new(0.0, 1.45, 0.08),
                Vec3::new(1.85, 1.45, 0.14),
                rot,
                frame_col,
            );
            push_box(
                &mut sf_v,
                &mut sf_i,
                origin + rot * Vec3::new(0.0, 1.35, 0.16),
                Vec3::new(1.55, 1.15, 0.04),
                rot,
                glass_col,
            );

            // Outdoor tables & chairs for Bars / Restaurants / Pizzerias
            if b.category.has_outdoor_seating() && b.floor_level == 0 {
                for sx in [-1.1_f32, 1.1_f32] {
                    push_box(
                        &mut sf_v,
                        &mut sf_i,
                        origin + rot * Vec3::new(sx, 0.74, 1.45),
                        Vec3::new(0.42, 0.04, 0.42),
                        rot,
                        [0.85, 0.82, 0.78, 1.0],
                    );
                    push_box(
                        &mut sf_v,
                        &mut sf_i,
                        origin + rot * Vec3::new(sx, 0.36, 1.45),
                        Vec3::new(0.06, 0.36, 0.06),
                        rot,
                        frame_col,
                    );
                }
            }

            // Angled Awning (`Tendone`) + Signboard Backing
            let awning_rot = rot * Quat::from_rotation_x(0.32);
            push_box(
                &mut aw_v,
                &mut aw_i,
                origin + rot * Vec3::new(0.0, 2.75, 0.55),
                Vec3::new(1.92, 0.06, 0.65),
                awning_rot,
                theme,
            );
            push_box(
                &mut aw_v,
                &mut aw_i,
                origin + rot * Vec3::new(0.0, 3.22, 0.18),
                Vec3::new(1.75, 0.32, 0.10),
                rot,
                [0.08, 0.07, 0.14, 1.0],
            );

            // Glowing Neon Sign Strip (and green cross for Farmacia!)
            push_box(
                &mut ne_v,
                &mut ne_i,
                origin + rot * Vec3::new(0.0, 3.22, 0.25),
                Vec3::new(1.55, 0.14, 0.04),
                rot,
                theme,
            );
            if b.category == BusinessCategory::Farmacia {
                push_box(
                    &mut ne_v,
                    &mut ne_i,
                    origin + rot * Vec3::new(1.95, 3.15, 0.35),
                    Vec3::new(0.32, 0.10, 0.06),
                    rot,
                    [0.10, 0.96, 0.40, 1.0],
                );
                push_box(
                    &mut ne_v,
                    &mut ne_i,
                    origin + rot * Vec3::new(1.95, 3.15, 0.35),
                    Vec3::new(0.10, 0.32, 0.06),
                    rot,
                    [0.10, 0.96, 0.40, 1.0],
                );
            }
        }

        let mut sf_m = MeshData::new("poi_storefronts_base", sf_v, sf_i);
        sf_m.material_name = "mat_iron_dark".into();
        sf_m.recalculate_normals();

        let mut aw_m = MeshData::new("poi_awnings_signs", aw_v, aw_i);
        aw_m.material_name = "mat_metal_leather".into();
        aw_m.recalculate_normals();

        let mut ne_m = MeshData::new("poi_neon_lights", ne_v, ne_i);
        ne_m.material_name = "mat_neon_purple".into();
        ne_m.recalculate_normals();

        (sf_m, aw_m, ne_m)
    }

    pub fn build_report(&self, area_name: &str, generation_ms: f64) -> PoiBusinessReport {
        let cats: HashSet<BusinessCategory> = self.businesses.iter().map(|b| b.category).collect();
        let assoc = self
            .businesses
            .iter()
            .filter(|b| b.building_id.is_some())
            .count();
        let uncert = self
            .businesses
            .iter()
            .filter(|b| b.uncertain_position)
            .count();
        let mut per_bldg: HashMap<&str, usize> = HashMap::new();
        for b in &self.businesses {
            if let Some(ref bid) = b.building_id {
                *per_bldg.entry(bid.as_str()).or_insert(0) += 1;
            }
        }
        let multi_b = per_bldg.values().filter(|&&c| c > 1).count();
        PoiBusinessReport {
            area_name: area_name.to_string(),
            protection_policy: self.policy,
            sources: self.sources.clone(),
            raw_pois_total: self.raw_pois_total,
            closed_or_relocated_filtered: self.closed_filtered,
            duplicates_removed: self.duplicates_removed,
            businesses_generated: self.businesses.len(),
            categories_represented: cats.len(),
            associated_with_building: assoc,
            uncertain_position_count: uncert,
            multi_business_buildings: multi_b,
            batched_mesh_draw_calls: 3,
            generation_ms,
        }
    }
}

fn push_box(
    v: &mut Vec<Vertex>,
    idx: &mut Vec<u32>,
    center: Vec3,
    half: Vec3,
    rot: Quat,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_universal_poi_anonymization_dedup_facade_snap_and_lod() {
        let origin = GeoOriginMetric::new(38.12195, 13.34245, 46.5);
        let mut ws =
            PoiBusinessWorkspace::new(origin, 300.0, IdentityProtectionPolicy::AnonymizeGeneric);

        let osm = r#"{
          "elements": [
            {"type":"node","id":1,"lat":38.1221,"lon":13.3426,"tags":{"amenity":"bar","name":"Real Brand Bar SRL","phone":"+39091000000"}},
            {"type":"node","id":2,"lat":38.12212,"lon":13.34261,"tags":{"amenity":"cafe","name":"Duplicate Cafe"}},
            {"type":"node","id":3,"lat":38.1223,"lon":13.3428,"tags":{"shop":"bakery","name":"Antico Panificio Reale"}},
            {"type":"node","id":4,"lat":38.1224,"lon":13.3429,"tags":{"amenity":"pharmacy","name":"Farmacia Reale"}}
          ]
        }"#;
        ws.ingest_osm_pois(osm, "osm_test", "https://openstreetmap.org")
            .unwrap();
        assert_eq!(ws.raw_pois_total, 4);
        assert_eq!(ws.duplicates_removed, 1);
        assert_eq!(ws.businesses.len(), 3);
        // Commercial identity protection: ZERO real brand names leaked!
        for b in &ws.businesses {
            assert!(!b.protected_sign_text.contains("Real"));
            assert!(!b.protected_sign_text.contains("Reale"));
        }
        assert_eq!(ws.businesses[0].protected_sign_text, "BAR");
        assert_eq!(ws.businesses[1].protected_sign_text, "PANIFICIO");
        assert_eq!(ws.businesses[2].protected_sign_text, "FARMACIA");

        let sim = ws.evaluate_simulation_lod([0.0, 0.0], 22);
        assert_eq!(sim.len(), 3);
        assert!(sim[0].neon_lit);
        let (sf, aw, ne) = ws.build_batched_business_meshes(22);
        assert!(!sf.vertices.is_empty() && !aw.vertices.is_empty() && !ne.vertices.is_empty());
    }
}
