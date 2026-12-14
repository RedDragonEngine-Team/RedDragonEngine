//! Universal Shape-Grammar Architectural Building Engine, Archetypes, Controlled Anti-Repetition,
//! 3D Recessed Windows, Ground-Floor Basamento/Shopfronts & Varied Roof Generator
//! (`engine_world::building_grammar`).
//!
//! 100% city-agnostic and reusable across any urban/procedural project:
//! - 8 distinct geometric `BuildingArchetype` families (modifying real 3D geometry, not just color!)
//! - Controlled deterministic variety + adjacent-building anti-repetition
//! - Provenance & confidence tagging (`Official | Observed | Inferred | Estimated | Procedural | Manual`)
//! - Batched 3D output (0 per-window or per-chimney ECS entity explosion!).

use engine_core::mesh::Vertex;
use glam::{Mat3, Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AttributeProvenance {
    Official,
    Observed,
    Inferred,
    Estimated,
    Procedural,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BuildingArchetype {
    PalazzinaTradizionale,
    PalazzoOttocentesco,
    PalazzoBarocco,
    PalazzoLiberty,
    CondominioAnni60,
    CondominioAnni70,
    EdificioCommercialeMisto,
    EdificioPopolare,
    VillaSignorile,
    MagazzinoOfficina,
    ChiesaMonumentale,
    EdificioIstituzionale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DistrictZoneProfile {
    HistoricCenter,
    Residential,
    Commercial,
    Industrial,
    Coastal,
    Modern,
    Monumental,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AestheticCondition {
    Restored,
    WellMaintained,
    Ordinary,
    Weathered,
    Aged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RoofStyle {
    FlatTerraceParapet,
    PitchedTerracotta,
    HipRoofTerracotta,
    TerraceWithPenthouse,
    MansardRoof,
    DomeAndLantern,
    IndustrialLowParapet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingGrammarSpec {
    pub archetype: BuildingArchetype,
    pub condition: AestheticCondition,
    pub roof_style: RoofStyle,
    pub provenance: AttributeProvenance,
    pub confidence: f32,
    pub wall_tint: [f32; 4],
    pub basamento_tint: [f32; 4],
    pub trim_tint: [f32; 4],
    pub shutter_tint: [f32; 4],
    pub ground_floor_h: f32,
    pub floor_h: f32,
    pub has_marcapiano: bool,
    pub has_pilasters: bool,
    pub has_shopfront: bool,
    pub has_continuous_balcony: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VarietyReport {
    pub total_buildings: usize,
    pub archetype_counts: HashMap<String, usize>,
    pub pitched_roofs: usize,
    pub flat_terrace_roofs: usize,
    pub rooftop_structures: usize,
    pub windows_3d_generated: usize,
    pub shopfronts_generated: usize,
    pub adjacent_pairs_checked: usize,
    pub adjacent_same_archetype: usize,
}

pub(crate) fn hash_u64(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e3779b97f4a7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

/// Deterministically selects a geometric `BuildingArchetype` + Mediterranean-harmonious palette
/// based on building height, footprint area, seed, and optional neighbor archetype to prevent clones.
pub fn resolve_building_grammar(
    seed: u64,
    height_m: f32,
    footprint_area_m2: f32,
    prev_archetype: Option<BuildingArchetype>,
) -> BuildingGrammarSpec {
    resolve_building_grammar_zoned(
        seed,
        height_m,
        footprint_area_m2,
        prev_archetype,
        DistrictZoneProfile::Residential,
    )
}

/// Zone-aware deterministic architectural grammar resolver supporting 12 archetypes,
/// 7 roof styles, district zoning profiles, and neighbor anti-repetition.
pub fn resolve_building_grammar_zoned(
    seed: u64,
    height_m: f32,
    footprint_area_m2: f32,
    prev_archetype: Option<BuildingArchetype>,
    zone: DistrictZoneProfile,
) -> BuildingGrammarSpec {
    let h = hash_u64(seed);
    let mut archetype = match zone {
        DistrictZoneProfile::HistoricCenter => {
            if footprint_area_m2 > 420.0 && height_m >= 12.0 && h % 7 == 0 {
                BuildingArchetype::ChiesaMonumentale
            } else {
                match h % 4 {
                    0 => BuildingArchetype::PalazzoBarocco,
                    1 => BuildingArchetype::PalazzoOttocentesco,
                    2 => BuildingArchetype::PalazzoLiberty,
                    _ => BuildingArchetype::PalazzinaTradizionale,
                }
            }
        }
        DistrictZoneProfile::Monumental => match h % 4 {
            0 => BuildingArchetype::ChiesaMonumentale,
            1 => BuildingArchetype::EdificioIstituzionale,
            2 => BuildingArchetype::PalazzoBarocco,
            _ => BuildingArchetype::PalazzoLiberty,
        },
        DistrictZoneProfile::Industrial => {
            if h % 3 != 0 {
                BuildingArchetype::MagazzinoOfficina
            } else {
                BuildingArchetype::EdificioCommercialeMisto
            }
        }
        DistrictZoneProfile::Coastal => match h % 3 {
            0 => BuildingArchetype::VillaSignorile,
            1 => BuildingArchetype::PalazzinaTradizionale,
            _ => BuildingArchetype::PalazzoLiberty,
        },
        DistrictZoneProfile::Commercial => match h % 3 {
            0 => BuildingArchetype::EdificioCommercialeMisto,
            1 => BuildingArchetype::PalazzoLiberty,
            _ => BuildingArchetype::CondominioAnni60,
        },
        DistrictZoneProfile::Modern => match h % 3 {
            0 => BuildingArchetype::CondominioAnni70,
            1 => BuildingArchetype::CondominioAnni60,
            _ => BuildingArchetype::EdificioCommercialeMisto,
        },
        DistrictZoneProfile::Residential => {
            if height_m <= 6.8 {
                if footprint_area_m2 > 220.0 && h % 3 == 0 {
                    BuildingArchetype::MagazzinoOfficina
                } else if h % 2 == 0 {
                    BuildingArchetype::VillaSignorile
                } else {
                    BuildingArchetype::PalazzinaTradizionale
                }
            } else if height_m <= 13.5 {
                match h % 5 {
                    0 => BuildingArchetype::PalazzinaTradizionale,
                    1 => BuildingArchetype::PalazzoOttocentesco,
                    2 => BuildingArchetype::PalazzoLiberty,
                    3 => BuildingArchetype::EdificioCommercialeMisto,
                    _ => BuildingArchetype::EdificioPopolare,
                }
            } else if height_m <= 20.5 {
                match h % 5 {
                    0 => BuildingArchetype::CondominioAnni60,
                    1 => BuildingArchetype::PalazzoOttocentesco,
                    2 => BuildingArchetype::PalazzoBarocco,
                    3 => BuildingArchetype::EdificioCommercialeMisto,
                    _ => BuildingArchetype::EdificioPopolare,
                }
            } else {
                match h % 3 {
                    0 => BuildingArchetype::CondominioAnni70,
                    1 => BuildingArchetype::CondominioAnni60,
                    _ => BuildingArchetype::EdificioCommercialeMisto,
                }
            }
        }
    };

    // Anti-repetition: nudge if identical to immediate neighbor
    if prev_archetype == Some(archetype) {
        archetype = match archetype {
            BuildingArchetype::PalazzinaTradizionale => BuildingArchetype::PalazzoOttocentesco,
            BuildingArchetype::PalazzoOttocentesco => BuildingArchetype::PalazzoLiberty,
            BuildingArchetype::PalazzoBarocco => BuildingArchetype::PalazzoOttocentesco,
            BuildingArchetype::PalazzoLiberty => BuildingArchetype::EdificioCommercialeMisto,
            BuildingArchetype::CondominioAnni60 => BuildingArchetype::CondominioAnni70,
            BuildingArchetype::CondominioAnni70 => BuildingArchetype::EdificioPopolare,
            BuildingArchetype::EdificioCommercialeMisto => BuildingArchetype::CondominioAnni60,
            BuildingArchetype::EdificioPopolare => BuildingArchetype::PalazzinaTradizionale,
            BuildingArchetype::VillaSignorile => BuildingArchetype::PalazzinaTradizionale,
            BuildingArchetype::MagazzinoOfficina => BuildingArchetype::EdificioCommercialeMisto,
            BuildingArchetype::ChiesaMonumentale => BuildingArchetype::EdificioIstituzionale,
            BuildingArchetype::EdificioIstituzionale => BuildingArchetype::PalazzoBarocco,
        };
    }

    let condition = match (h >> 8) % 5 {
        0 => AestheticCondition::Restored,
        1 => AestheticCondition::WellMaintained,
        2 | 3 => AestheticCondition::Ordinary,
        _ => {
            if matches!(zone, DistrictZoneProfile::HistoricCenter) {
                AestheticCondition::Aged
            } else {
                AestheticCondition::Weathered
            }
        }
    };
    let patina = match condition {
        AestheticCondition::Restored => 1.04,
        AestheticCondition::WellMaintained => 1.0,
        AestheticCondition::Ordinary => 0.94,
        AestheticCondition::Weathered => 0.87,
        AestheticCondition::Aged => 0.80,
    };

    // Harmonious Mediterranean / Palermo Art. 74 plaster palettes (tinted per building!)
    let palettes: &[[f32; 3]] = &[
        [0.94, 0.78, 0.56], // Warm Palermo Ochre
        [0.90, 0.68, 0.52], // Terracotta Sienna
        [0.95, 0.89, 0.78], // Limestone Cream / Tufo
        [0.88, 0.73, 0.68], // Antique Palermo Rose
        [0.82, 0.80, 0.75], // 1960s Warm Grey-Beige
        [0.77, 0.80, 0.82], // 1970s Cool Architectural Grey
        [0.91, 0.84, 0.67], // Sand Yellow
    ];
    let pal_idx = match archetype {
        BuildingArchetype::CondominioAnni60 | BuildingArchetype::CondominioAnni70 => {
            4 + ((h >> 4) as usize % 2)
        }
        BuildingArchetype::PalazzoOttocentesco => (h >> 4) as usize % 4,
        BuildingArchetype::MagazzinoOfficina => 5,
        _ => (h >> 4) as usize % palettes.len(),
    };
    let base_rgb = palettes[pal_idx];
    let wall_tint = [
        (base_rgb[0] * patina).clamp(0.45, 1.0),
        (base_rgb[1] * patina).clamp(0.45, 1.0),
        (base_rgb[2] * patina).clamp(0.45, 1.0),
        1.0,
    ];
    let basamento_tint = [
        (wall_tint[0] * 0.68).clamp(0.28, 0.75),
        (wall_tint[1] * 0.67).clamp(0.28, 0.75),
        (wall_tint[2] * 0.69).clamp(0.30, 0.78),
        1.0,
    ];
    let trim_tint = [0.84 * patina, 0.80 * patina, 0.73 * patina, 1.0];
    let shutter_tint = match (h >> 12) % 4 {
        0 => [0.11, 0.25, 0.16, 1.0], // Sicilian dark green
        1 => [0.28, 0.17, 0.11, 1.0], // Warm chestnut wood
        2 => [0.18, 0.23, 0.30, 1.0], // Slate grey-blue
        _ => [0.36, 0.34, 0.32, 1.0], // Painted metal grey
    };

    let (
        roof_style,
        ground_floor_h,
        floor_h,
        has_marcapiano,
        has_pilasters,
        has_shopfront,
        has_continuous_balcony,
    ) = match archetype {
        BuildingArchetype::PalazzinaTradizionale => (
            RoofStyle::PitchedTerracotta,
            3.6,
            3.2,
            true,
            false,
            h % 3 == 0,
            false,
        ),
        BuildingArchetype::PalazzoOttocentesco => (
            RoofStyle::FlatTerraceParapet,
            4.2,
            3.6,
            true,
            false,
            h % 2 == 0,
            false,
        ),
        BuildingArchetype::PalazzoBarocco => (
            RoofStyle::HipRoofTerracotta,
            4.5,
            3.8,
            true,
            true,
            h % 2 == 0,
            false,
        ),
        BuildingArchetype::PalazzoLiberty => (
            RoofStyle::MansardRoof,
            4.1,
            3.5,
            true,
            true,
            h % 2 == 0,
            true,
        ),
        BuildingArchetype::CondominioAnni60 => (
            RoofStyle::TerraceWithPenthouse,
            3.9,
            3.1,
            false,
            false,
            true,
            true,
        ),
        BuildingArchetype::CondominioAnni70 => (
            RoofStyle::TerraceWithPenthouse,
            3.8,
            3.1,
            false,
            true,
            h % 2 == 0,
            false,
        ),
        BuildingArchetype::EdificioCommercialeMisto => (
            RoofStyle::FlatTerraceParapet,
            4.4,
            3.2,
            true,
            false,
            true,
            false,
        ),
        BuildingArchetype::EdificioPopolare => (
            RoofStyle::FlatTerraceParapet,
            3.4,
            3.0,
            false,
            true,
            false,
            false,
        ),
        BuildingArchetype::VillaSignorile => (
            RoofStyle::HipRoofTerracotta,
            3.5,
            3.2,
            true,
            false,
            false,
            false,
        ),
        BuildingArchetype::MagazzinoOfficina => (
            RoofStyle::IndustrialLowParapet,
            4.2,
            3.4,
            false,
            true,
            true,
            false,
        ),
        BuildingArchetype::ChiesaMonumentale => (
            RoofStyle::DomeAndLantern,
            5.2,
            4.2,
            true,
            true,
            false,
            false,
        ),
        BuildingArchetype::EdificioIstituzionale => {
            (RoofStyle::MansardRoof, 4.8, 3.9, true, true, false, false)
        }
    };

    BuildingGrammarSpec {
        archetype,
        condition,
        roof_style,
        provenance: AttributeProvenance::Procedural,
        confidence: 0.72,
        wall_tint,
        basamento_tint,
        trim_tint,
        shutter_tint,
        ground_floor_h,
        floor_h,
        has_marcapiano,
        has_pilasters,
        has_shopfront,
        has_continuous_balcony,
    }
}

/// Emits 2-tier wall extrusion (distinct Ground Floor `Basamento` + Upper Facade with subtle vertical AO)
/// directly into the batched wall vertex/index buffers.
#[allow(clippy::too_many_arguments)]
pub fn emit_grammar_facade_walls(
    poly: &[[f32; 2]],
    y0: f32,
    y1: f32,
    spec: &BuildingGrammarSpec,
    vbuf: &mut Vec<Vertex>,
    ibuf: &mut Vec<u32>,
) {
    let total_h = (y1 - y0).max(2.0);
    let y_split = (y0 + spec.ground_floor_h).min(y1 - 0.4);
    let has_split = total_h > spec.ground_floor_h + 1.2;

    for i in 0..poly.len() {
        let p0 = poly[i];
        let p1 = poly[(i + 1) % poly.len()];
        let edge_len = ((p1[0] - p0[0]).powi(2) + (p1[1] - p0[1]).powi(2)).sqrt();
        if edge_len < 0.2 {
            continue;
        }
        let n = Vec3::new(-(p1[1] - p0[1]), 0.0, p1[0] - p0[0]).normalize_or_zero();
        let u_max = (edge_len / 6.0).max(0.5);

        if has_split {
            // Tier 1: Ground Floor Basamento (darker stone/plinth)
            let v_low = ((y_split - y0) / 5.0).max(0.4);
            let base = vbuf.len() as u32;
            vbuf.push(Vertex {
                position: [p0[0], y0, p0[1]],
                normal: n.to_array(),
                uv: [0.0, v_low],
                color: spec.basamento_tint,
            });
            vbuf.push(Vertex {
                position: [p1[0], y0, p1[1]],
                normal: n.to_array(),
                uv: [u_max, v_low],
                color: spec.basamento_tint,
            });
            vbuf.push(Vertex {
                position: [p1[0], y_split, p1[1]],
                normal: n.to_array(),
                uv: [u_max, 0.0],
                color: spec.basamento_tint,
            });
            vbuf.push(Vertex {
                position: [p0[0], y_split, p0[1]],
                normal: n.to_array(),
                uv: [0.0, 0.0],
                color: spec.basamento_tint,
            });
            ibuf.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);

            // Tier 2: Upper Facade (with subtle top-to-bottom AO gradient)
            let v_hi = ((y1 - y_split) / 5.5).max(0.5);
            let low_col = [
                spec.wall_tint[0] * 0.90,
                spec.wall_tint[1] * 0.90,
                spec.wall_tint[2] * 0.90,
                1.0,
            ];
            let base2 = vbuf.len() as u32;
            vbuf.push(Vertex {
                position: [p0[0], y_split, p0[1]],
                normal: n.to_array(),
                uv: [0.0, v_hi],
                color: low_col,
            });
            vbuf.push(Vertex {
                position: [p1[0], y_split, p1[1]],
                normal: n.to_array(),
                uv: [u_max, v_hi],
                color: low_col,
            });
            vbuf.push(Vertex {
                position: [p1[0], y1, p1[1]],
                normal: n.to_array(),
                uv: [u_max, 0.0],
                color: spec.wall_tint,
            });
            vbuf.push(Vertex {
                position: [p0[0], y1, p0[1]],
                normal: n.to_array(),
                uv: [0.0, 0.0],
                color: spec.wall_tint,
            });
            ibuf.extend_from_slice(&[base2, base2 + 1, base2 + 2, base2, base2 + 2, base2 + 3]);
        } else {
            let v_max = (total_h / 5.5).max(0.5);
            let base = vbuf.len() as u32;
            vbuf.push(Vertex {
                position: [p0[0], y0, p0[1]],
                normal: n.to_array(),
                uv: [0.0, v_max],
                color: spec.wall_tint,
            });
            vbuf.push(Vertex {
                position: [p1[0], y0, p1[1]],
                normal: n.to_array(),
                uv: [u_max, v_max],
                color: spec.wall_tint,
            });
            vbuf.push(Vertex {
                position: [p1[0], y1, p1[1]],
                normal: n.to_array(),
                uv: [u_max, 0.0],
                color: spec.wall_tint,
            });
            vbuf.push(Vertex {
                position: [p0[0], y1, p0[1]],
                normal: n.to_array(),
                uv: [0.0, 0.0],
                color: spec.wall_tint,
            });
            ibuf.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
}

/// Emits varied 3D Roofs: Pitched/Hipped Terracotta roofs for Palazzine/Villas, OR
/// Flat Terraces with 3D Parapets + Rooftop Stairwell Penthouse (`Torrino`) + Chimneys/Antennas!
#[allow(clippy::too_many_arguments)]
pub fn emit_grammar_roof(
    poly: &[[f32; 2]],
    centroid_xz: [f32; 2],
    y1: f32,
    seed: u64,
    spec: &BuildingGrammarSpec,
    is_lod0: bool,
    r_verts: &mut Vec<Vertex>,
    r_idx: &mut Vec<u32>,
    detail_verts: &mut Vec<Vertex>,
    detail_idx: &mut Vec<u32>,
    report: &mut VarietyReport,
) {
    let mut flat = Vec::with_capacity(poly.len() * 2);
    for p in poly {
        flat.push(p[0] as f64);
        flat.push(p[1] as f64);
    }

    // A fan to the centroid only covers convex footprints correctly. Concave
    // courtyards use the triangulated roof below and keep their original outline.
    let mut positive = false;
    let mut negative = false;
    for i in 0..poly.len() {
        let [a, b, c] = [
            poly[i],
            poly[(i + 1) % poly.len()],
            poly[(i + 2) % poly.len()],
        ];
        let turn = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        positive |= turn > 0.001;
        negative |= turn < -0.001;
    }
    if matches!(
        spec.roof_style,
        RoofStyle::PitchedTerracotta | RoofStyle::HipRoofTerracotta
    ) && poly.len() <= 12
        && !(positive && negative)
    {
        report.pitched_roofs += 1;
        // Hipped terracotta roof rising to apex above centroid
        let ridge_h = if spec.roof_style == RoofStyle::HipRoofTerracotta {
            2.15
        } else {
            1.65
        } + (hash_u64(seed) % 100) as f32 * 0.012;
        for i in 0..poly.len() {
            let p0 = poly[i];
            let p1 = poly[(i + 1) % poly.len()];
            let v0 = Vec3::new(p0[0], y1 + 0.04, p0[1]);
            let v1 = Vec3::new(p1[0], y1 + 0.04, p1[1]);
            let va = Vec3::new(centroid_xz[0], y1 + ridge_h, centroid_xz[1]);
            let cross = (v1 - v0).cross(va - v0);
            let forward = cross.y >= 0.0;
            let n = (if forward { cross } else { -cross }).normalize_or_zero();
            let base = r_verts.len() as u32;
            r_verts.push(Vertex {
                position: v0.to_array(),
                normal: n.to_array(),
                uv: [p0[0] / 3.0, p0[1] / 3.0],
                color: [0.90, 0.76, 0.70, 1.0],
            });
            r_verts.push(Vertex {
                position: v1.to_array(),
                normal: n.to_array(),
                uv: [p1[0] / 3.0, p1[1] / 3.0],
                color: [0.90, 0.76, 0.70, 1.0],
            });
            r_verts.push(Vertex {
                position: va.to_array(),
                normal: n.to_array(),
                uv: [centroid_xz[0] / 3.0, centroid_xz[1] / 3.0],
                color: [0.92, 0.78, 0.72, 1.0],
            });
            if forward {
                r_idx.extend_from_slice(&[base, base + 1, base + 2]);
            } else {
                r_idx.extend_from_slice(&[base + 1, base, base + 2]);
            }
        }
        return;
    }

    if spec.roof_style == RoofStyle::DomeAndLantern {
        report.rooftop_structures += 1;
        // Octagonal classical drum + ribbed dome + lantern finial (Chiese & Monumenti)
        let drum_c = Vec3::new(centroid_xz[0], y1 + 1.2, centroid_xz[1]);
        push_box(
            detail_verts,
            detail_idx,
            drum_c,
            Vec3::new(2.4, 1.2, 2.4),
            Quat::IDENTITY,
            spec.trim_tint,
        );
        push_box(
            detail_verts,
            detail_idx,
            drum_c,
            Vec3::new(2.4, 1.2, 2.4),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_4),
            spec.trim_tint,
        );
        push_box(
            detail_verts,
            detail_idx,
            drum_c + Vec3::Y * 1.9,
            Vec3::new(1.85, 0.85, 1.85),
            Quat::from_rotation_y(std::f32::consts::FRAC_PI_4),
            [0.74, 0.44, 0.34, 1.0],
        );
        push_box(
            detail_verts,
            detail_idx,
            drum_c + Vec3::Y * 2.9,
            Vec3::new(0.55, 0.65, 0.55),
            Quat::IDENTITY,
            spec.trim_tint,
        );
    } else if spec.roof_style == RoofStyle::MansardRoof && is_lod0 {
        report.rooftop_structures += 1;
        // Stepped Liberty/Institutional mansard attic cap
        let mansard_c = Vec3::new(centroid_xz[0], y1 + 0.95, centroid_xz[1]);
        push_box(
            detail_verts,
            detail_idx,
            mansard_c,
            Vec3::new(2.6, 0.95, 2.2),
            Quat::IDENTITY,
            [0.34, 0.36, 0.42, 1.0],
        );
        push_box(
            detail_verts,
            detail_idx,
            mansard_c + Vec3::Y * 1.0,
            Vec3::new(2.75, 0.10, 2.35),
            Quat::IDENTITY,
            spec.trim_tint,
        );
    }

    report.flat_terrace_roofs += 1;
    if let Ok(tris) = earcutr::earcut(&flat, &[], 2) {
        let rbase = r_verts.len() as u32;
        let roof_col = [0.62, 0.60, 0.58, 1.0];
        for p in poly {
            r_verts.push(Vertex {
                position: [p[0], y1 + 0.05, p[1]],
                normal: [0.0, 1.0, 0.0],
                uv: [p[0] / 3.0, p[1] / 3.0],
                color: roof_col,
            });
        }
        for tri in tris.chunks_exact(3) {
            let p0 = poly[tri[0]];
            let p1 = poly[tri[1]];
            let p2 = poly[tri[2]];
            // Ensure CCW winding facing +Y upward in right-handed (X, Y, Z) so Vulkan never backface-culls roofs
            let e1x = p1[0] - p0[0];
            let e1z = p1[1] - p0[1];
            let e2x = p2[0] - p0[0];
            let e2z = p2[1] - p0[1];
            // cross(e1, e2).y = e1z * e2x - e1x * e2z
            let cross_y = e1z * e2x - e1x * e2z;
            if cross_y >= 0.0 {
                r_idx.extend_from_slice(&[
                    rbase + tri[0] as u32,
                    rbase + tri[1] as u32,
                    rbase + tri[2] as u32,
                ]);
            } else {
                r_idx.extend_from_slice(&[
                    rbase + tri[0] as u32,
                    rbase + tri[2] as u32,
                    rbase + tri[1] as u32,
                ]);
            }
        }
    }

    if is_lod0 {
        // 3D Perimeter Parapet Wall around flat terrace
        for i in 0..poly.len() {
            let p0 = poly[i];
            let p1 = poly[(i + 1) % poly.len()];
            let dx = p1[0] - p0[0];
            let dz = p1[1] - p0[1];
            let len = dx.hypot(dz);
            if len < 0.8 {
                continue;
            }
            let tu = Vec3::new(dx / len, 0.0, dz / len);
            let on = Vec3::new(-dz / len, 0.0, dx / len);
            let rot = Quat::from_mat3(&Mat3::from_cols(tu, Vec3::Y, on));
            let mid =
                Vec3::new((p0[0] + p1[0]) * 0.5, y1 + 0.42, (p0[1] + p1[1]) * 0.5) - on * 0.14;
            push_box(
                detail_verts,
                detail_idx,
                mid,
                Vec3::new(len * 0.5, 0.42, 0.14),
                rot,
                spec.trim_tint,
            );
        }
        // Rooftop Stairwell Penthouse (`Torrino Scala`) + Chimney / Water Tank on Condo/Palazzo terraces
        let h = hash_u64(seed);
        if spec.roof_style == RoofStyle::TerraceWithPenthouse || h % 3 == 0 {
            let torrino = Vec3::new(centroid_xz[0], y1 + 1.35, centroid_xz[1]);
            push_box(
                detail_verts,
                detail_idx,
                torrino,
                Vec3::new(1.6, 1.35, 1.4),
                Quat::IDENTITY,
                spec.wall_tint,
            );
            push_box(
                detail_verts,
                detail_idx,
                torrino + Vec3::Y * 1.42,
                Vec3::new(1.75, 0.12, 1.55),
                Quat::IDENTITY,
                spec.trim_tint,
            );
            // TV Antenna mast
            push_box(
                detail_verts,
                detail_idx,
                torrino + Vec3::new(0.8, 2.4, 0.0),
                Vec3::new(0.03, 1.2, 0.03),
                Quat::IDENTITY,
                [0.35, 0.36, 0.40, 1.0],
            );
            push_box(
                detail_verts,
                detail_idx,
                torrino + Vec3::new(0.8, 3.2, 0.0),
                Vec3::new(0.45, 0.02, 0.02),
                Quat::IDENTITY,
                [0.45, 0.46, 0.50, 1.0],
            );
            report.rooftop_structures += 1;
        }
    }
}

/// Emits 3D recessed windows (stone sills, lintels, dark/selective warm-lit glass, shutters),
/// floor stringcourses (`marcapiano`), vertical pilasters, and ground-floor shopfronts/portals
/// directly into the batched `detail_verts`/`detail_idx` mesh!
#[allow(clippy::too_many_arguments)]
pub fn emit_grammar_facade_details(
    poly: &[[f32; 2]],
    y0: f32,
    y1: f32,
    seed: u64,
    spec: &BuildingGrammarSpec,
    detail_verts: &mut Vec<Vertex>,
    detail_idx: &mut Vec<u32>,
    report: &mut VarietyReport,
) {
    emit_facade_details_with_panes(
        poly,
        y0,
        y1,
        seed,
        spec,
        detail_verts,
        detail_idx,
        report,
        None,
        None,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn emit_facade_details_with_panes(
    poly: &[[f32; 2]],
    y0: f32,
    y1: f32,
    seed: u64,
    spec: &BuildingGrammarSpec,
    detail_verts: &mut Vec<Vertex>,
    detail_idx: &mut Vec<u32>,
    report: &mut VarietyReport,
    mut panes: Option<&mut engine_core::mesh::MeshData>,
    mut commercial: Option<&mut crate::urban_surfaces::CommercialSurfaces>,
    plan: Option<&crate::building_arch::ArchBuilding>,
) {
    let h_total = (y1 - y0).max(3.0);
    let upper_start = y0 + spec.ground_floor_h;
    let upper_floors = (((y1 - upper_start) / spec.floor_h).floor() as usize).clamp(0, 8);

    for (ei, _) in poly.iter().enumerate() {
        let p0 = poly[ei];
        let p1 = poly[(ei + 1) % poly.len()];
        let dx = p1[0] - p0[0];
        let dz = p1[1] - p0[1];
        let len = dx.hypot(dz);
        if len < 3.6 {
            continue;
        }
        let tu = Vec3::new(dx / len, 0.0, dz / len);
        let on = Vec3::new(-dz / len, 0.0, dx / len);
        let rot = Quat::from_mat3(&Mat3::from_cols(tu, Vec3::Y, on));
        let start = Vec3::new(p0[0], 0.0, p0[1]);

        let facade = plan.and_then(|b| {
            b.facades
                .iter()
                .find(|f| f.start_xz == p0 && f.end_xz == p1)
        });
        if facade.is_some_and(|f| f.is_shared_wall) {
            continue;
        }
        // 1. Floor Stringcourse (`Marcapiano`) between ground floor and upper floors
        if spec.has_marcapiano && upper_floors > 0 {
            let mp = start + tu * (len * 0.5) + Vec3::Y * upper_start + on * 0.08;
            push_box(
                detail_verts,
                detail_idx,
                mp,
                Vec3::new(len * 0.5, 0.11, 0.10),
                rot,
                spec.trim_tint,
            );
        }

        // 2. Vertical Concrete Pilasters for 1970s / Popolare facades
        if spec.has_pilasters && len >= 6.5 {
            let n_pil = ((len / 5.0).floor() as usize).clamp(2, 5);
            for pi in 0..=n_pil {
                let u = 0.25 + (pi as f32 / n_pil as f32) * (len - 0.5);
                let pp = start + tu * u + Vec3::Y * (y0 + h_total * 0.5) + on * 0.07;
                let half = Vec3::new(0.16, h_total * 0.5, 0.08);
                if !commercial
                    .as_deref_mut()
                    .is_some_and(|s| s.finish_box("rendered_pilaster", pp, half, rot))
                {
                    push_box(detail_verts, detail_idx, pp, half, rot, spec.trim_tint);
                }
            }
        }

        // 3. Ground Floor: Commercial Shopfronts (`Vetrine` + Striped Awnings) or Residential Portal (`Portone`)
        let (bays, step_u) = crate::building_arch::opening_bays(len);
        if bays >= 1 {
            for bi in 0..bays {
                let u = 0.6 + (bi as f32 + 0.5) * step_u;
                let bh = hash_u64(seed ^ ((ei as u64) << 16) ^ (bi as u64));
                let sp = start + tu * u + Vec3::Y * (y0 + 1.85) + on * 0.06;
                let obstruction = facade
                    .and_then(|f| f.bay_occlusion.get(bi))
                    .copied()
                    .unwrap_or(0.);
                let textured = obstruction < 0.1
                    && commercial
                        .as_deref_mut()
                        .is_some_and(|surfaces| surfaces.storefront(sp, rot));
                if textured || (commercial.is_none() && spec.has_shopfront && bh % 3 != 0) {
                    // Dark glass shopfront frame + warm lit interior + awning
                    let lit = bh % 2 == 0;
                    let glass_col = if lit {
                        [0.95, 0.78, 0.48, 1.0]
                    } else {
                        [0.14, 0.16, 0.22, 1.0]
                    };
                    push_box(
                        detail_verts,
                        detail_idx,
                        sp,
                        Vec3::new(1.15, 1.25, 0.06),
                        rot,
                        [0.15, 0.15, 0.18, 1.0],
                    );
                    push_box(
                        detail_verts,
                        detail_idx,
                        sp + on * 0.03,
                        Vec3::new(1.02, 1.12, 0.04),
                        rot,
                        glass_col,
                    );
                    // Shop awning
                    let awn_col = match bh % 3 {
                        0 => [0.68, 0.18, 0.20, 1.0],
                        1 => [0.15, 0.36, 0.26, 1.0],
                        _ => [0.24, 0.22, 0.44, 1.0],
                    };
                    let center = start + tu * u + Vec3::Y * (y0 + 3.22) + on * 0.48;
                    let half = Vec3::new(1.22, 0.06, 0.48);
                    let rotation = rot * Quat::from_rotation_x(0.32);
                    let striped = center.x.hypot(center.z) < 55.0
                        && bh % 3 != 0
                        && commercial
                            .as_deref_mut()
                            .is_some_and(|s| s.finish_box("piazza_awning", center, half, rotation));
                    if !striped {
                        push_box(detail_verts, detail_idx, center, half, rotation, awn_col);
                    }
                    report.shopfronts_generated += 1;
                } else if obstruction < 0.1 && bi == bays / 2 {
                    // Tall wooden residential portal (`Portone`)
                    let pp = start + tu * u + Vec3::Y * (y0 + 1.75) + on * 0.06;
                    push_box(
                        detail_verts,
                        detail_idx,
                        pp,
                        Vec3::new(0.76, 1.35, 0.07),
                        rot,
                        spec.trim_tint,
                    );
                    push_box(
                        detail_verts,
                        detail_idx,
                        pp + on * 0.03,
                        Vec3::new(0.62, 1.22, 0.05),
                        rot,
                        [0.24, 0.15, 0.10, 1.0],
                    );
                    if let Some(surfaces) = commercial.as_deref_mut() {
                        surfaces.entrance(pp, rot, h_total, len);
                    }
                }

                // 4. Upper-Floor 3D Recessed Windows (Stone Sill + Lintel + Selective Warm Lit Glass + Shutters)
                for fl in 0..upper_floors.min(5) {
                    let floor = upper_start + fl as f32 * spec.floor_h;
                    if floor - y0 < obstruction + 0.2 {
                        continue;
                    }
                    if let (Some(b), Some(f)) = (plan, facade) {
                        if b.components.iter().any(|c| {
                            c.kind == crate::building_arch::ArchComponentKind::BalconySlab
                                && c.anchor.facade_index == f.facade_index
                                && c.anchor.floor_index == fl + 1
                                && (c.anchor.local_u - u).abs() < 0.05
                        }) {
                            continue;
                        }
                    }
                    let wy = floor + spec.floor_h * 0.52;
                    if wy + 0.9 > y1 - 0.3 {
                        continue;
                    }
                    let wh = hash_u64(bh ^ ((fl as u64) << 8));
                    let wp = start + tu * u + Vec3::Y * wy + on * 0.05;
                    // Selective warm night illumination (~28% lit, 72% dark realistic glass!)
                    let is_lit = (wh % 100) < 28;
                    let pane_col = if is_lit {
                        [0.96, 0.78, 0.44, 1.0]
                    } else {
                        [0.11, 0.13, 0.20, 1.0]
                    };
                    // Outer window frame + recessed pane
                    push_box(
                        detail_verts,
                        detail_idx,
                        wp,
                        Vec3::new(0.56, 0.78, 0.05),
                        rot,
                        spec.trim_tint,
                    );
                    let pane_center = wp + on * 0.025;
                    let pane_half = Vec3::new(0.46, 0.68, 0.04);
                    if let Some(mesh) = panes.as_deref_mut() {
                        crate::urban_tile_importer::append_surface_box(
                            mesh,
                            pane_center,
                            pane_half,
                            rot,
                            if is_lit {
                                [1.0, 0.92, 0.78, 1.0]
                            } else {
                                [0.74, 0.83, 1.0, 1.0]
                            },
                        );
                    } else {
                        push_box(
                            detail_verts,
                            detail_idx,
                            pane_center,
                            pane_half,
                            rot,
                            pane_col,
                        );
                    }
                    // Protruding Stone Sill (`Davanzale`) & Lintel
                    push_box(
                        detail_verts,
                        detail_idx,
                        wp + Vec3::Y * -0.80 + on * 0.08,
                        Vec3::new(0.64, 0.06, 0.11),
                        rot,
                        spec.trim_tint,
                    );
                    push_box(
                        detail_verts,
                        detail_idx,
                        wp + Vec3::Y * 0.80 + on * 0.06,
                        Vec3::new(0.62, 0.05, 0.08),
                        rot,
                        spec.trim_tint,
                    );
                    // Side Sicilian Shutters (`Persiane`) with varied open/closed/roller-shutter state
                    match (wh >> 4) % 5 {
                        0 => {
                            // Closed shutters across the glass
                            let center = wp + on * 0.06;
                            let half = Vec3::new(0.46, 0.68, 0.03);
                            if !commercial
                                .as_deref_mut()
                                .is_some_and(|s| s.finish_box("wood_shutter", center, half, rot))
                            {
                                push_box(
                                    detail_verts,
                                    detail_idx,
                                    center,
                                    half,
                                    rot,
                                    spec.shutter_tint,
                                );
                            }
                        }
                        1 => {
                            // Half-lowered roller shutter (`Tapparella`)
                            let center = wp + Vec3::Y * 0.34 + on * 0.055;
                            let half = Vec3::new(0.46, 0.34, 0.03);
                            if !(wp.x.hypot(wp.z) < 60.0
                                && commercial.as_deref_mut().is_some_and(|s| {
                                    s.finish_box("piazza_roller", center, half, rot)
                                }))
                            {
                                push_box(
                                    detail_verts,
                                    detail_idx,
                                    center,
                                    half,
                                    rot,
                                    [0.42, 0.40, 0.38, 1.0],
                                );
                            }
                        }
                        _ => {
                            // Open louvered shutters flanking the window
                            for sx in [-1.0_f32, 1.0_f32] {
                                push_box(
                                    detail_verts,
                                    detail_idx,
                                    wp + tu * (sx * 0.68) + on * 0.05,
                                    Vec3::new(0.16, 0.74, 0.03),
                                    rot,
                                    spec.shutter_tint,
                                );
                            }
                        }
                    }
                    // Environmental Mediterranean detail: terracotta flowerbox on sill (~22% of windows)
                    if (wh >> 9) % 9 == 0 {
                        push_box(
                            detail_verts,
                            detail_idx,
                            wp + Vec3::Y * -0.68 + on * 0.14,
                            Vec3::new(0.32, 0.09, 0.09),
                            rot,
                            [0.74, 0.36, 0.24, 1.0],
                        );
                        push_box(
                            detail_verts,
                            detail_idx,
                            wp + Vec3::Y * -0.56 + on * 0.14,
                            Vec3::new(0.30, 0.09, 0.09),
                            rot,
                            [0.18, 0.48, 0.22, 1.0],
                        );
                    }
                    report.windows_3d_generated += 1;
                }
            }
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
    fn test_building_grammar_archetype_variety_and_anti_repetition() {
        let mut prev = None;
        let mut seen = std::collections::HashSet::new();
        let mut same_adj = 0usize;
        for i in 0..40u64 {
            let h = 5.0 + (i % 7) as f32 * 3.5;
            let spec = resolve_building_grammar(i * 131 + 7, h, 180.0, prev);
            if prev == Some(spec.archetype) {
                same_adj += 1;
            }
            seen.insert(spec.archetype);
            prev = Some(spec.archetype);
        }
        assert_eq!(
            same_adj, 0,
            "Adjacent anti-repetition must avoid immediate duplicates"
        );
        assert!(
            seen.len() >= 6,
            "Expected >= 6 distinct archetypes, got {}",
            seen.len()
        );
    }
}
