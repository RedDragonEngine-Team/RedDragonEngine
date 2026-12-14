//! Mandato 65 (WS066–WS113 & §6, §8, §9, §20) — Independent Hierarchical Building System,
//! Arbitrary Polygonal Footprints, Facade Grammar with Constraint Solver, Roofs, Urban LOD 0–4,
//! Style Profiles & Dragon Interior Accessibility.

use crate::arch_components_m65::{
    generate_balcony_m65_lod, generate_door_m65_lod, generate_staircase_m65,
    generate_urban_detail_m65, generate_window_m65_lod, BalconySpec, ComponentColliderBox,
    ComponentLodDetail, DoorSpec, DoorStyle, MultiPartMesh, RailingStyle, StaircaseKind,
    StaircaseSpec, UrbanDetailKind, WindowSpec, WindowStyle,
};
use crate::geometry_core::primitive_box;
use crate::geometry_m65::{
    bevel_box_3d, extrude_polygon_with_holes, merge_transformed_meshes, offset_polygon_2d,
    GlbSceneNode,
};
use engine_core::mesh::MeshData;
use glam::{Mat4, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ============================================================================
// 1. CORE PROFILES & ENUMS (§6, §8, §14, §20)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RenderStyleProfile {
    Realistic,
    Stylized,
    Anime,
    Cinematic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UrbanLodLevel {
    Lod0Hero,
    Lod1Near,
    Lod2Medium,
    Lod3FarHlod,
    Lod4DistantSkyline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InteriorAccessibility {
    ExteriorOnly,
    LobbyAccessible,
    PartialInterior,
    FullInterior,
    GameplayCriticalInterior,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoofKindM65 {
    FlatParapet,
    PitchedGable,
    PitchedHip,
    TerraceAccessible,
    Mansard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildingArchetypeM65 {
    PalermoNovecentoResidential,
    PalermoHistoricMediterranean,
    PalermoLibertyVilla,
    NoceCondominio,
    CasaBassa,
    CommercialCorner,
    ModernOffice,
    IndustrialWarehouse,
    PublicCivic,
    CourtyardPalazzo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataProvenance {
    GeographicReal,
    Observed,
    Derived,
    Inferred,
    ProceduralSynthetic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingComponentM65 {
    pub component_id: String,
    pub parent_id: String,
    pub floor_index: i32, // -1 = Foundation, 0..N = Floors, 99 = Roof, 100 = Utility
    pub kind: String,
    pub preset_id: String,
    pub local_pos: [f32; 3],
    pub local_rot_yaw_rad: f32,
    pub size: [f32; 3],
    pub material_override: Option<String>,
    pub open_state: f32, // 0.0 closed .. 1.0 open (for doors/shutters)
    pub manual_override: bool,
    pub provenance: DataProvenance,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InteriorRoomM65 {
    pub room_id: String,
    pub floor_index: usize,
    pub room_kind: String, // "Lobby", "LivingRoom", "Bedroom", "Kitchen", "ShopFloor", "Corridor", "Stairwell"
    pub min_xz: [f32; 2],
    pub max_xz: [f32; 2],
    pub floor_y: f32,
    pub ceiling_y: f32,
    pub lighting_anchors: Vec<[f32; 3]>,
    pub furniture_anchors: Vec<(String, [f32; 3])>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingM65 {
    pub building_id: String,
    pub source_id: String,
    pub display_name: String,
    pub geo_origin_xz: [f64; 2],
    pub ground_elevation_y: f32,
    pub local_translation: [f32; 3],
    pub local_yaw_rad: f32,
    /// Local-space 2D polygon footprint around `(0, 0)` in meters (arbitrary concave supported).
    pub footprint_local: Vec<[f32; 2]>,
    pub floors: usize,
    pub ground_floor_h: f32,
    pub upper_floor_h: f32,
    pub archetype: BuildingArchetypeM65,
    pub roof_kind: RoofKindM65,
    pub accessibility: InteriorAccessibility,
    pub lod_level: UrbanLodLevel,
    pub style_profile: RenderStyleProfile,
    pub seed: u64,
    pub wall_material: String,
    pub ground_material: String,
    pub trim_material: String,
    pub roof_material: String,
    pub tile_key: String,
    pub provenance_footprint: DataProvenance,
    pub provenance_facade: DataProvenance,
    pub components: Vec<BuildingComponentM65>,
    pub interior_rooms: Vec<InteriorRoomM65>,
    pub manual_overrides: HashMap<String, serde_json::Value>,
    pub constraint_violations: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltBuildingOutput {
    pub building_id: String,
    pub node_count: usize,
    pub material_parts: MultiPartMesh,
    pub glb_root: GlbSceneNode,
    pub colliders: Vec<ComponentColliderBox>,
    pub nav_waypoints: Vec<[f32; 3]>,
    pub total_triangles: usize,
    pub total_vertices: usize,
    pub constraint_violations: Vec<String>,
}

impl BuildingM65 {
    /// Creates a new independent building from an arbitrary 2D footprint (local meters).
    pub fn from_footprint(
        building_id: impl Into<String>,
        source_id: impl Into<String>,
        geo_origin_xz: [f64; 2],
        ground_y: f32,
        footprint_local: Vec<[f32; 2]>,
        floors: usize,
        archetype: BuildingArchetypeM65,
        seed: u64,
    ) -> Self {
        let (wall_mat, ground_mat, trim_mat, roof_mat, roof_kind) = match archetype {
            BuildingArchetypeM65::PalermoHistoricMediterranean | BuildingArchetypeM65::CourtyardPalazzo => (
                "mat_plaster_ochre",
                "mat_stone_tufo",
                "mat_stone_travertine",
                "mat_roof_terracotta",
                RoofKindM65::PitchedHip,
            ),
            BuildingArchetypeM65::PalermoNovecentoResidential | BuildingArchetypeM65::NoceCondominio => (
                if seed % 3 == 0 { "mat_plaster_warm" } else if seed % 3 == 1 { "mat_plaster_terracotta" } else { "mat_plaster_weathered" },
                "mat_stone_travertine",
                "mat_concrete",
                "mat_concrete",
                RoofKindM65::FlatParapet,
            ),
            BuildingArchetypeM65::PalermoLibertyVilla => (
                "mat_plaster_warm",
                "mat_stone_travertine",
                "mat_stone_travertine",
                "mat_roof_terracotta",
                RoofKindM65::PitchedGable,
            ),
            BuildingArchetypeM65::CasaBassa => (
                "mat_plaster_weathered",
                "mat_stone_tufo",
                "mat_stone_tufo",
                "mat_roof_terracotta",
                RoofKindM65::TerraceAccessible,
            ),
            BuildingArchetypeM65::CommercialCorner => (
                "mat_plaster_warm",
                "mat_glass_shop",
                "mat_stone_travertine",
                "mat_concrete",
                RoofKindM65::FlatParapet,
            ),
            BuildingArchetypeM65::ModernOffice => (
                "mat_concrete",
                "mat_glass_shop",
                "mat_metal_aluminum",
                "mat_concrete",
                RoofKindM65::FlatParapet,
            ),
            BuildingArchetypeM65::IndustrialWarehouse => (
                "mat_concrete",
                "mat_brick",
                "mat_iron_wrought",
                "mat_metal_aluminum",
                RoofKindM65::PitchedGable,
            ),
            BuildingArchetypeM65::PublicCivic => (
                "mat_stone_travertine",
                "mat_stone_tufo",
                "mat_stone_travertine",
                "mat_roof_terracotta",
                RoofKindM65::PitchedHip,
            ),
        };

        let mut b = Self {
            building_id: building_id.into(),
            source_id: source_id.into(),
            display_name: String::new(),
            geo_origin_xz,
            ground_elevation_y: ground_y,
            local_translation: [geo_origin_xz[0] as f32, ground_y, geo_origin_xz[1] as f32],
            local_yaw_rad: 0.0,
            footprint_local,
            floors: floors.clamp(1, 18),
            ground_floor_h: 3.8,
            upper_floor_h: 3.1,
            archetype,
            roof_kind,
            accessibility: InteriorAccessibility::ExteriorOnly,
            lod_level: UrbanLodLevel::Lod0Hero,
            style_profile: RenderStyleProfile::Realistic,
            seed,
            wall_material: wall_mat.into(),
            ground_material: ground_mat.into(),
            trim_material: trim_mat.into(),
            roof_material: roof_mat.into(),
            tile_key: "0_0".into(),
            provenance_footprint: DataProvenance::GeographicReal,
            provenance_facade: DataProvenance::ProceduralSynthetic,
            components: Vec::new(),
            interior_rooms: Vec::new(),
            manual_overrides: HashMap::new(),
            constraint_violations: Vec::new(),
        };
        b.display_name = format!("Building_{}", b.building_id);
        b.regenerate_hierarchy();
        b
    }

    pub fn rectangular(
        building_id: impl Into<String>,
        w: f32,
        d: f32,
        floors: usize,
        archetype: BuildingArchetypeM65,
        seed: u64,
    ) -> Self {
        let hw = w * 0.5;
        let hd = d * 0.5;
        let fp = vec![[-hw, -hd], [hw, -hd], [hw, hd], [-hw, hd]];
        let mut b = Self::from_footprint(building_id, "procedural", [0.0, 0.0], 0.0, fp, floors, archetype, seed);
        b.provenance_footprint = DataProvenance::ProceduralSynthetic;
        b
    }

    pub fn footprint_bounds(&self) -> (Vec2, Vec2) {
        let mut min_p = Vec2::splat(f32::INFINITY);
        let mut max_p = Vec2::splat(f32::NEG_INFINITY);
        for p in &self.footprint_local {
            min_p.x = min_p.x.min(p[0]);
            min_p.y = min_p.y.min(p[1]);
            max_p.x = max_p.x.max(p[0]);
            max_p.y = max_p.y.max(p[1]);
        }
        if !min_p.x.is_finite() {
            return (Vec2::new(-4.0, -4.0), Vec2::new(4.0, 4.0));
        }
        (min_p, max_p)
    }

    pub fn total_height(&self) -> f32 {
        self.ground_floor_h + (self.floors.saturating_sub(1) as f32) * self.upper_floor_h
    }

    /// Generates the complete per-building logical hierarchy (Foundation, Floors, Walls,
    /// Openings, Doors, Storefronts, Windows, Balconies, Cornices, Roof, Utilities, and Interiors),
    /// preserving any manual component overrides!
    pub fn regenerate_hierarchy(&mut self) {
        let preserved_manual: Vec<BuildingComponentM65> = self
            .components
            .iter()
            .filter(|c| c.manual_override)
            .cloned()
            .collect();
        self.components.clear();
        self.interior_rooms.clear();
        self.constraint_violations.clear();

        let root_id = format!("Root_{}", self.building_id);
        let (fmin, fmax) = self.footprint_bounds();
        let bw = (fmax.x - fmin.x).max(2.0);
        let bd = (fmax.y - fmin.y).max(2.0);

        // 1. Foundation (WS068 — adapts to terrain contact with 0.6m skirt below ground)
        self.components.push(BuildingComponentM65 {
            component_id: format!("{}_Foundation", self.building_id),
            parent_id: root_id.clone(),
            floor_index: -1,
            kind: "Foundation".into(),
            preset_id: "foundation_skirt".into(),
            local_pos: [0.0, -0.3, 0.0],
            local_rot_yaw_rad: 0.0,
            size: [bw, 0.6, bd],
            material_override: Some(self.ground_material.clone()),
            open_state: 0.0,
            manual_override: false,
            provenance: self.provenance_footprint,
        });

        // Collect facade edges from arbitrary polygon footprint (WS067, WS070-075)
        let n_edges = self.footprint_local.len();
        let has_ground_shop = matches!(
            self.archetype,
            BuildingArchetypeM65::PalermoNovecentoResidential
                | BuildingArchetypeM65::NoceCondominio
                | BuildingArchetypeM65::CommercialCorner
                | BuildingArchetypeM65::PalermoHistoricMediterranean
        );

        let mut y_cursor = 0.0f32;
        for fl in 0..self.floors {
            let fh = if fl == 0 { self.ground_floor_h } else { self.upper_floor_h };
            let floor_id = format!("{}_Floor_{:02}", self.building_id, fl);

            // Floor structural slab / shell node
            self.components.push(BuildingComponentM65 {
                component_id: format!("{}_Shell", floor_id),
                parent_id: floor_id.clone(),
                floor_index: fl as i32,
                kind: "ExternalWalls".into(),
                preset_id: "floor_shell".into(),
                local_pos: [0.0, y_cursor, 0.0],
                local_rot_yaw_rad: 0.0,
                size: [bw, fh, bd],
                material_override: Some(if fl == 0 { self.ground_material.clone() } else { self.wall_material.clone() }),
                open_state: 0.0,
                manual_override: false,
                provenance: self.provenance_facade,
            });

            // Place facade components along each sufficiently wide edge of the arbitrary polygon!
            for ei in 0..n_edges {
                let a = Vec2::from_array(self.footprint_local[ei]);
                let b = Vec2::from_array(self.footprint_local[(ei + 1) % n_edges]);
                let edge = b - a;
                let edge_len = edge.length();
                if edge_len < 2.2 {
                    continue;
                }
                let dir = edge / edge_len;
                // Outward normal for CCW polygon in XZ: (dir.y, -dir.x)
                let out_n = Vec2::new(dir.y, -dir.x);
                let yaw = out_n.x.atan2(out_n.y);
                let margin = 0.85;
                let usable = edge_len - margin * 2.0;
                if usable < 1.1 {
                    continue;
                }
                let bay_spacing = 2.8f32;
                let bays = ((usable / bay_spacing).floor() as usize).clamp(1, 10);
                let step = usable / bays as f32;

                for bi in 0..bays {
                    let dist = margin + step * (bi as f32 + 0.5);
                    let pt = a + dir * dist + out_n * 0.04;
                    if fl == 0 {
                        if ei == 0 && bi == 0 {
                            // Main entrance portone
                            self.components.push(BuildingComponentM65 {
                                component_id: format!("{}_EntranceDoor_E{}_B{}", floor_id, ei, bi),
                                parent_id: floor_id.clone(),
                                floor_index: 0,
                                kind: "EntranceDoor".into(),
                                preset_id: "door_07_palermo_portone_v1".into(),
                                local_pos: [pt.x, y_cursor, pt.y],
                                local_rot_yaw_rad: yaw,
                                size: [1.45, 2.75, 0.35],
                                material_override: None,
                                open_state: 0.0,
                                manual_override: false,
                                provenance: self.provenance_facade,
                            });
                        } else if has_ground_shop && step >= 2.2 {
                            // Ground-floor commercial storefront + awning
                            self.components.push(BuildingComponentM65 {
                                component_id: format!("{}_Storefront_E{}_B{}", floor_id, ei, bi),
                                parent_id: floor_id.clone(),
                                floor_index: 0,
                                kind: "Storefront".into(),
                                preset_id: "storefront_01_bar_pasticceria_v1".into(),
                                local_pos: [pt.x, y_cursor, pt.y],
                                local_rot_yaw_rad: yaw,
                                size: [(step - 0.5).min(2.6), 2.8, 0.30],
                                material_override: None,
                                open_state: 0.0,
                                manual_override: false,
                                provenance: self.provenance_facade,
                            });
                        } else {
                            // Ground floor window
                            self.components.push(BuildingComponentM65 {
                                component_id: format!("{}_Window_E{}_B{}", floor_id, ei, bi),
                                parent_id: floor_id.clone(),
                                floor_index: 0,
                                kind: "Window".into(),
                                preset_id: "window_13_louvered_open_v1".into(),
                                local_pos: [pt.x, y_cursor + 1.8, pt.y],
                                local_rot_yaw_rad: yaw,
                                size: [1.15, 1.55, 0.24],
                                material_override: None,
                                open_state: 0.75,
                                manual_override: false,
                                provenance: self.provenance_facade,
                            });
                        }
                    } else {
                        // Upper floor: balcony + French window on primary bays, shuttered window on others
                        let place_balcony = (ei == 0 || ei == 2) && ((bi + fl) % 2 == 0 || bays <= 2);
                        let win_y = y_cursor + if place_balcony { 1.15 } else { 1.55 };
                        let win_h = if place_balcony { 2.15 } else { 1.60 };
                        let win_w = (step * 0.48).clamp(0.95, 1.35);
                        // Constraint check (WS071): never exceed bay width
                        if win_w > step - 0.2 {
                            self.constraint_violations.push(format!("Window exceeds bay at F{}E{}B{}", fl, ei, bi));
                        }
                        self.components.push(BuildingComponentM65 {
                            component_id: format!("{}_Window_E{}_B{}", floor_id, ei, bi),
                            parent_id: floor_id.clone(),
                            floor_index: fl as i32,
                            kind: "Window".into(),
                            preset_id: if place_balcony { "window_33_french_balcony_v1".into() } else { "window_14_louvered_open_v2".into() },
                            local_pos: [pt.x, win_y, pt.y],
                            local_rot_yaw_rad: yaw,
                            size: [win_w, win_h, 0.24],
                            material_override: None,
                            open_state: 0.75,
                            manual_override: false,
                            provenance: self.provenance_facade,
                        });
                        if place_balcony {
                            let bal_w = (step * 0.82).clamp(1.6, 2.7);
                            self.components.push(BuildingComponentM65 {
                                component_id: format!("{}_Balcony_E{}_B{}", floor_id, ei, bi),
                                parent_id: floor_id.clone(),
                                floor_index: fl as i32,
                                kind: "Balcony".into(),
                                preset_id: "balcony_01_single_rect_v1".into(),
                                local_pos: [pt.x, y_cursor + 0.08, pt.y],
                                local_rot_yaw_rad: yaw,
                                size: [bal_w, 1.05, 1.0],
                                material_override: None,
                                open_state: 0.0,
                                manual_override: false,
                                provenance: self.provenance_facade,
                            });
                        }
                        // Occasional AC unit on upper floors (WS061)
                        if ei == 1 && bi == 0 && fl == 1 {
                            self.components.push(BuildingComponentM65 {
                                component_id: format!("{}_ACUnit_E{}", floor_id, ei),
                                parent_id: floor_id.clone(),
                                floor_index: 100,
                                kind: "UtilityAC".into(),
                                preset_id: "urban_23_ac_outdoor_unit_v1".into(),
                                local_pos: [pt.x, y_cursor + 0.5, pt.y],
                                local_rot_yaw_rad: yaw,
                                size: [0.82, 0.56, 0.32],
                                material_override: None,
                                open_state: 0.0,
                                manual_override: false,
                                provenance: DataProvenance::ProceduralSynthetic,
                            });
                        }
                    }
                }
            }

            // Interior generation according to Accessibility level (WS096–WS113)
            let want_interior = match self.accessibility {
                InteriorAccessibility::ExteriorOnly => false,
                InteriorAccessibility::LobbyAccessible => fl == 0,
                InteriorAccessibility::PartialInterior => fl <= 1,
                InteriorAccessibility::FullInterior | InteriorAccessibility::GameplayCriticalInterior => true,
            };
            if want_interior {
                let inset = 0.45;
                let ix0 = fmin.x + inset;
                let ix1 = fmax.x - inset;
                let iz0 = fmin.y + inset;
                let iz1 = fmax.y - inset;
                if ix1 - ix0 > 2.5 && iz1 - iz0 > 2.5 {
                    let mid_x = (ix0 + ix1) * 0.5;
                    // Split into two rooms + stairwell/corridor
                    self.interior_rooms.push(InteriorRoomM65 {
                        room_id: format!("{}_Room_Main", floor_id),
                        floor_index: fl,
                        room_kind: if fl == 0 { "Lobby".into() } else { "LivingRoom".into() },
                        min_xz: [ix0, iz0],
                        max_xz: [mid_x, iz1],
                        floor_y: y_cursor + 0.08,
                        ceiling_y: y_cursor + fh - 0.12,
                        lighting_anchors: vec![[(ix0 + mid_x) * 0.5, y_cursor + fh - 0.25, (iz0 + iz1) * 0.5]],
                        furniture_anchors: vec![("table".into(), [(ix0 + mid_x) * 0.5, y_cursor + 0.08, (iz0 + iz1) * 0.5])],
                    });
                    self.interior_rooms.push(InteriorRoomM65 {
                        room_id: format!("{}_Room_Side", floor_id),
                        floor_index: fl,
                        room_kind: if fl == 0 { "ShopFloor".into() } else { "Bedroom".into() },
                        min_xz: [mid_x, iz0],
                        max_xz: [ix1, iz1],
                        floor_y: y_cursor + 0.08,
                        ceiling_y: y_cursor + fh - 0.12,
                        lighting_anchors: vec![[(mid_x + ix1) * 0.5, y_cursor + fh - 0.25, (iz0 + iz1) * 0.5]],
                        furniture_anchors: vec![("wardrobe".into(), [ix1 - 0.6, y_cursor + 0.08, iz0 + 0.8])],
                    });
                    if fl + 1 < self.floors {
                        self.components.push(BuildingComponentM65 {
                            component_id: format!("{}_Staircase", floor_id),
                            parent_id: floor_id.clone(),
                            floor_index: fl as i32,
                            kind: "Staircase".into(),
                            preset_id: "stair_01_straight_v1".into(),
                            local_pos: [mid_x - 0.7, y_cursor + 0.08, iz0 + 0.4],
                            local_rot_yaw_rad: 0.0,
                            size: [1.15, fh, 3.8],
                            material_override: None,
                            open_state: 0.0,
                            manual_override: false,
                            provenance: DataProvenance::ProceduralSynthetic,
                        });
                    }
                }
            }

            y_cursor += fh;
        }

        // Roof + Cornice (WS076–WS081)
        self.components.push(BuildingComponentM65 {
            component_id: format!("{}_Roof", self.building_id),
            parent_id: root_id,
            floor_index: 99,
            kind: "Roof".into(),
            preset_id: format!("roof_{:?}", self.roof_kind),
            local_pos: [0.0, y_cursor, 0.0],
            local_rot_yaw_rad: 0.0,
            size: [bw + 0.35, 0.65, bd + 0.35],
            material_override: Some(self.roof_material.clone()),
            open_state: 0.0,
            manual_override: false,
            provenance: self.provenance_facade,
        });

        // Re-apply preserved manual overrides
        for mc in preserved_manual {
            if let Some(existing) = self.components.iter_mut().find(|c| c.component_id == mc.component_id) {
                *existing = mc;
            } else {
                self.components.push(mc);
            }
        }
    }

    /// Independent building mutation API (§6, §15, AI05/AI06/GEO10)
    pub fn edit_component_material(&mut self, component_id: &str, new_mat: &str) -> bool {
        if let Some(c) = self.components.iter_mut().find(|c| c.component_id == component_id) {
            c.material_override = Some(new_mat.to_string());
            c.manual_override = true;
            return true;
        }
        false
    }

    /// Independent component parameter mutation preserving logical ownership & override across regeneration (M67-D Activity 5–6).
    pub fn edit_component_params(
        &mut self,
        component_id: &str,
        preset_id: Option<&str>,
        size: Option<[f32; 3]>,
        local_pos: Option<[f32; 3]>,
        material_override: Option<&str>,
        open_state: Option<f32>,
    ) -> bool {
        if let Some(c) = self.components.iter_mut().find(|c| c.component_id == component_id) {
            if let Some(p) = preset_id {
                c.preset_id = p.to_string();
            }
            if let Some(s) = size {
                c.size = s;
            }
            if let Some(pos) = local_pos {
                c.local_pos = pos;
            }
            if let Some(mat) = material_override {
                c.material_override = Some(mat.to_string());
            }
            if let Some(op) = open_state {
                c.open_state = op.clamp(0.0, 1.0);
            }
            c.manual_override = true;
            return true;
        }
        false
    }

    pub fn set_door_open_state(&mut self, open_0_to_1: f32) -> usize {
        let mut count = 0;
        for c in &mut self.components {
            if c.kind == "EntranceDoor" {
                c.open_state = open_0_to_1.clamp(0.0, 1.0);
                c.manual_override = true;
                count += 1;
            }
        }
        count
    }

    pub fn add_floor(&mut self) {
        self.floors = (self.floors + 1).min(24);
        self.regenerate_hierarchy();
    }

    pub fn move_building(&mut self, delta: [f32; 3]) {
        self.local_translation[0] += delta[0];
        self.local_translation[1] += delta[1];
        self.local_translation[2] += delta[2];
    }

    /// Generates actual multi-material 3D meshes, hierarchical `GlbSceneNode` tree,
    /// dynamic colliders, and interior navigation waypoints respecting `self.lod_level`!
    pub fn build(&self) -> BuiltBuildingOutput {
        let mut by_mat: HashMap<String, Vec<(MeshData, Mat4)>> = HashMap::new();
        let mut colliders = Vec::new();
        let mut nav_waypoints = Vec::new();

        let mut glb_root = GlbSceneNode::new(&self.display_name);
        glb_root.translation = self.local_translation;
        let root_rot = Quat::from_rotation_y(self.local_yaw_rad);
        glb_root.rotation = [root_rot.x, root_rot.y, root_rot.z, root_rot.w];
        glb_root.extras = serde_json::json!({
            "building_id": self.building_id,
            "source_id": self.source_id,
            "archetype": format!("{:?}", self.archetype),
            "floors": self.floors,
            "lod_level": format!("{:?}", self.lod_level),
            "accessibility": format!("{:?}", self.accessibility),
            "style_profile": format!("{:?}", self.style_profile),
            "provenance_footprint": format!("{:?}", self.provenance_footprint),
            "provenance_facade": format!("{:?}", self.provenance_facade),
        });

        let mut push_part = |mat: &str, mesh: MeshData, xf: Mat4| {
            by_mat.entry(mat.to_string()).or_default().push((mesh, xf));
        };

        // Fast-path for distant Urban LOD 3 / 4 (HLOD & Skyline silhouette — §20)
        if matches!(self.lod_level, UrbanLodLevel::Lod3FarHlod | UrbanLodLevel::Lod4DistantSkyline) {
            let total_h = self.total_height();
            let hull = extrude_polygon_with_holes(
                &format!("{}_lod_hull", self.building_id),
                &self.footprint_local,
                &[],
                total_h,
                0.25,
                &self.wall_material,
            );
            let tris = hull.indices.len() / 3;
            let verts = hull.vertices.len();
            glb_root.mesh_parts.push((self.wall_material.clone(), hull.clone()));
            return BuiltBuildingOutput {
                building_id: self.building_id.clone(),
                node_count: 1,
                material_parts: vec![(self.wall_material.clone(), hull)],
                glb_root,
                colliders,
                nav_waypoints,
                total_triangles: tris,
                total_vertices: verts,
                constraint_violations: self.constraint_violations.clone(),
            };
        }

        let detailed = matches!(self.lod_level, UrbanLodLevel::Lod0Hero | UrbanLodLevel::Lod1Near);
        let (fmin, fmax) = self.footprint_bounds();
        let inner_hole = offset_polygon_2d(&self.footprint_local, -0.35);

        // Emit per-floor nodes & components
        let mut floor_nodes: HashMap<i32, GlbSceneNode> = HashMap::new();
        for c in &self.components {
            let xf = Mat4::from_rotation_translation(
                Quat::from_rotation_y(c.local_rot_yaw_rad),
                Vec3::from_array(c.local_pos),
            );
            let mut comp_node = GlbSceneNode::new(&c.component_id);
            comp_node.translation = c.local_pos;
            let q = Quat::from_rotation_y(c.local_rot_yaw_rad);
            comp_node.rotation = [q.x, q.y, q.z, q.w];
            comp_node.extras = serde_json::json!({
                "component_id": c.component_id,
                "kind": c.kind,
                "preset_id": c.preset_id,
                "manual_override": c.manual_override,
            });

            match c.kind.as_str() {
                "Foundation" => {
                    let mat = c.material_override.as_deref().unwrap_or(&self.ground_material);
                    let skirt_h = c.size[1].clamp(0.6, 5.0);
                    let m = extrude_polygon_with_holes(&c.component_id, &self.footprint_local, &[], skirt_h, 0.5, mat);
                    comp_node.mesh_parts.push((mat.into(), m.clone()));
                    push_part(mat, m, Mat4::from_translation(Vec3::new(0.0, -skirt_h, 0.0)));
                }
                "ExternalWalls" => {
                    let mat = c.material_override.as_deref().unwrap_or(&self.wall_material);
                    let fl_idx = c.floor_index.max(0) as usize;
                    let has_int = self.interior_rooms.iter().any(|r| r.floor_index == fl_idx);
                    // Hollow perimeter walls if floor has accessible interior, solid extruded footprint otherwise!
                    let m = if has_int && inner_hole.len() >= 3 {
                        extrude_polygon_with_holes(&c.component_id, &self.footprint_local, &[inner_hole.clone()], c.size[1], 0.5, mat)
                    } else {
                        extrude_polygon_with_holes(&c.component_id, &self.footprint_local, &[], c.size[1], 0.5, mat)
                    };
                    comp_node.mesh_parts.push((mat.into(), m.clone()));
                    push_part(mat, m, xf);

                    // Floor slab
                    let slab = extrude_polygon_with_holes(
                        &format!("{}_slab", c.component_id),
                        &self.footprint_local,
                        &[],
                        0.12,
                        0.5,
                        "mat_interior_floor_tile",
                    );
                    push_part("mat_interior_floor_tile", slab, xf);
                    colliders.push(ComponentColliderBox {
                        label: format!("floor_slab_{}", fl_idx),
                        center: [(fmin.x + fmax.x) * 0.5, c.local_pos[1] + 0.06, (fmin.y + fmax.y) * 0.5],
                        half_extents: [(fmax.x - fmin.x) * 0.5, 0.06, (fmax.y - fmin.y) * 0.5],
                        walkable: true,
                        blocking: true,
                    });

                    // Decorative marcapiano cornice band between floors
                    if detailed {
                        let outer_band = offset_polygon_2d(&self.footprint_local, 0.09);
                        let band = extrude_polygon_with_holes(&format!("{}_marcapiano", c.component_id), &outer_band, &[], 0.16, 0.5, &self.trim_material);
                        push_part(&self.trim_material, band, Mat4::from_translation(Vec3::new(0.0, c.local_pos[1] + c.size[1] - 0.16, 0.0)));
                    }
                }
                "EntranceDoor" => {
                    let comp_lod = match self.lod_level {
                        UrbanLodLevel::Lod0Hero | UrbanLodLevel::Lod1Near => ComponentLodDetail::High,
                        UrbanLodLevel::Lod2Medium => ComponentLodDetail::Medium,
                        _ => ComponentLodDetail::Low,
                    };
                    let pl = c.preset_id.to_lowercase();
                    let style = if pl.contains("modern") {
                        DoorStyle::ModernFlush
                    } else if pl.contains("arched") {
                        DoorStyle::ArchedPortone
                    } else if pl.contains("shop") {
                        DoorStyle::ShopEntranceGlazed
                    } else if matches!(self.archetype, BuildingArchetypeM65::ModernOffice | BuildingArchetypeM65::IndustrialWarehouse) {
                        DoorStyle::ModernFlush
                    } else {
                        DoorStyle::PalermoPortone
                    };
                    let mut spec = DoorSpec {
                        style,
                        width: c.size[0],
                        height: c.size[1],
                        wall_depth: c.size[2],
                        open_angle_deg: c.open_state * 90.0,
                        ..DoorSpec::default()
                    };
                    if let Some(ref mo) = c.material_override {
                        spec.leaf_mat = mo.clone();
                    }
                    let gen = generate_door_m65_lod(&c.preset_id, &spec, comp_lod);
                    for (mname, mesh) in gen.parts {
                        comp_node.mesh_parts.push((mname.clone(), mesh.clone()));
                        push_part(&mname, mesh, xf);
                    }
                    for col in gen.colliders {
                        let wc = xf.transform_point3(Vec3::from_array(col.center));
                        colliders.push(ComponentColliderBox {
                            label: format!("{}_{}", c.component_id, col.label),
                            center: wc.to_array(),
                            half_extents: col.half_extents,
                            walkable: col.walkable,
                            blocking: col.blocking,
                        });
                    }
                }
                "Storefront" => {
                    let comp_lod = match self.lod_level {
                        UrbanLodLevel::Lod0Hero | UrbanLodLevel::Lod1Near => ComponentLodDetail::High,
                        UrbanLodLevel::Lod2Medium => ComponentLodDetail::Medium,
                        _ => ComponentLodDetail::Low,
                    };
                    let mut spec = WindowSpec {
                        style: WindowStyle::StorefrontDisplay,
                        width: c.size[0],
                        height: c.size[1],
                        recess_depth: 0.28,
                        mullion_cols: 3,
                        mullion_rows: 1,
                        frame_mat: "mat_iron_wrought".into(),
                        glass_mat: "mat_glass_shop".into(),
                        ..WindowSpec::default()
                    };
                    if let Some(ref mo) = c.material_override {
                        spec.frame_mat = mo.clone();
                    }
                    let gen = generate_window_m65_lod(&c.preset_id, &spec, comp_lod);
                    let sf_xf = xf * Mat4::from_translation(Vec3::new(0.0, c.size[1] * 0.5, 0.0));
                    for (mname, mesh) in gen.parts {
                        comp_node.mesh_parts.push((mname.clone(), mesh.clone()));
                        push_part(&mname, mesh, sf_xf);
                    }
                    if detailed {
                        let awn = generate_urban_detail_m65("shop_awning", UrbanDetailKind::ShopAwning);
                        let awn_xf = xf * Mat4::from_translation(Vec3::new(0.0, c.size[1] + 0.15, 0.05));
                        for (mname, mesh) in awn.parts {
                            push_part(&mname, mesh, awn_xf);
                        }
                    }
                }
                "Window" => {
                    let comp_lod = match self.lod_level {
                        UrbanLodLevel::Lod0Hero | UrbanLodLevel::Lod1Near => ComponentLodDetail::High,
                        UrbanLodLevel::Lod2Medium => ComponentLodDetail::Medium,
                        _ => ComponentLodDetail::Low,
                    };
                    if detailed || matches!(self.lod_level, UrbanLodLevel::Lod2Medium) {
                        let pl = c.preset_id.to_lowercase();
                        let style = if pl.contains("rolling") {
                            WindowStyle::RollingShutter
                        } else if pl.contains("arched") {
                            WindowStyle::ArchedMediterranean
                        } else if pl.contains("french") {
                            WindowStyle::FrenchBalconyDoorWindow
                        } else if matches!(self.archetype, BuildingArchetypeM65::NoceCondominio) && (c.floor_index % 2 == 1) {
                            WindowStyle::RollingShutter
                        } else {
                            WindowStyle::LouveredShuttersOpen
                        };
                        let mut spec = WindowSpec {
                            style,
                            width: c.size[0],
                            height: c.size[1],
                            recess_depth: c.size[2],
                            shutter_open_deg: 20.0 + c.open_state * 130.0,
                            ..WindowSpec::default()
                        };
                        if let Some(ref mo) = c.material_override {
                            spec.shutter_mat = mo.clone();
                        }
                        let gen = generate_window_m65_lod(&c.preset_id, &spec, comp_lod);
                        for (mname, mesh) in gen.parts {
                            comp_node.mesh_parts.push((mname.clone(), mesh.clone()));
                            push_part(&mname, mesh, xf);
                        }
                    } else {
                        let mat = c.material_override.as_deref().unwrap_or("mat_glass_clear");
                        let m = primitive_box(&c.component_id, [c.size[0], c.size[1], 0.08], mat);
                        comp_node.mesh_parts.push((mat.into(), m.clone()));
                        push_part(mat, m, xf);
                    }
                }
                "Balcony" => {
                    let comp_lod = match self.lod_level {
                        UrbanLodLevel::Lod0Hero | UrbanLodLevel::Lod1Near => ComponentLodDetail::High,
                        UrbanLodLevel::Lod2Medium => ComponentLodDetail::Medium,
                        _ => ComponentLodDetail::Low,
                    };
                    if detailed || matches!(self.lod_level, UrbanLodLevel::Lod2Medium) {
                        let pl = c.preset_id.to_lowercase();
                        let style = if pl.contains("baroque") {
                            RailingStyle::BaroqueBellyIron
                        } else if pl.contains("glass") {
                            RailingStyle::ModernGlassPanel
                        } else if pl.contains("stone") {
                            RailingStyle::StoneBalustrade
                        } else {
                            match self.archetype {
                                BuildingArchetypeM65::PalermoHistoricMediterranean | BuildingArchetypeM65::PalermoLibertyVilla => RailingStyle::BaroqueBellyIron,
                                BuildingArchetypeM65::ModernOffice => RailingStyle::ModernGlassPanel,
                                _ => RailingStyle::WroughtIronScroll,
                            }
                        };
                        let curved = pl.contains("curved")
                            || matches!(self.archetype, BuildingArchetypeM65::PalermoLibertyVilla);
                        let mut spec = BalconySpec {
                            width: c.size[0],
                            depth: c.size[2],
                            railing_height: c.size[1],
                            railing_style: style,
                            curved_front: curved,
                            ..BalconySpec::default()
                        };
                        if let Some(ref mo) = c.material_override {
                            spec.railing_mat = mo.clone();
                        }
                        let gen = generate_balcony_m65_lod(&c.preset_id, &spec, comp_lod);
                        for (mname, mesh) in gen.parts {
                            comp_node.mesh_parts.push((mname.clone(), mesh.clone()));
                            push_part(&mname, mesh, xf);
                        }
                        for col in gen.colliders {
                            let wc = xf.transform_point3(Vec3::from_array(col.center));
                            colliders.push(ComponentColliderBox {
                                label: format!("{}_{}", c.component_id, col.label),
                                center: wc.to_array(),
                                half_extents: col.half_extents,
                                walkable: col.walkable,
                                blocking: col.blocking,
                            });
                        }
                    } else {
                        let m = primitive_box(&c.component_id, [c.size[0], 0.18, c.size[2]], &self.trim_material);
                        push_part(&self.trim_material, m, xf * Mat4::from_translation(Vec3::new(0.0, 0.0, c.size[2] * 0.5)));
                    }
                }
                "Staircase" => {
                    let spec = StaircaseSpec {
                        kind: StaircaseKind::Straight,
                        total_height: c.size[1],
                        step_count: 14,
                        width: c.size[0],
                        ..StaircaseSpec::default()
                    };
                    let gen = generate_staircase_m65(&c.preset_id, &spec);
                    for (mname, mesh) in gen.parts {
                        comp_node.mesh_parts.push((mname.clone(), mesh.clone()));
                        push_part(&mname, mesh, xf);
                    }
                    for col in gen.colliders {
                        let wc = xf.transform_point3(Vec3::from_array(col.center));
                        colliders.push(ComponentColliderBox {
                            label: format!("{}_{}", c.component_id, col.label),
                            center: wc.to_array(),
                            half_extents: col.half_extents,
                            walkable: true,
                            blocking: true,
                        });
                    }
                }
                "UtilityAC" => {
                    if detailed {
                        let gen = generate_urban_detail_m65(&c.preset_id, UrbanDetailKind::AcOutdoorUnit);
                        for (mname, mesh) in gen.parts {
                            comp_node.mesh_parts.push((mname.clone(), mesh.clone()));
                            push_part(&mname, mesh, xf);
                        }
                    }
                }
                "Roof" => {
                    let mat = c.material_override.as_deref().unwrap_or(&self.roof_material);
                    let overhang = offset_polygon_2d(&self.footprint_local, 0.22);
                    // Roof cornice & main slab
                    let cornice = extrude_polygon_with_holes(&format!("{}_cornice", c.component_id), &overhang, &[], 0.24, 0.5, &self.trim_material);
                    comp_node.mesh_parts.push((self.trim_material.clone(), cornice.clone()));
                    push_part(&self.trim_material, cornice, xf);

                    // Parapet or pitched cap
                    match self.roof_kind {
                        RoofKindM65::FlatParapet | RoofKindM65::TerraceAccessible => {
                            let inner = offset_polygon_2d(&self.footprint_local, -0.25);
                            if inner.len() >= 3 {
                                let parapet = extrude_polygon_with_holes(&format!("{}_parapet", c.component_id), &self.footprint_local, &[inner], 0.85, 0.5, mat);
                                comp_node.mesh_parts.push((mat.into(), parapet.clone()));
                                push_part(mat, parapet, xf * Mat4::from_translation(Vec3::new(0.0, 0.24, 0.0)));
                            }
                            // Rooftop technical access cabin (WS081)
                            let tech = bevel_box_3d("rooftop_access", [2.4, 2.2, 2.4], 0.04, 1, &self.wall_material);
                            push_part(&self.wall_material, tech, xf * Mat4::from_translation(Vec3::new(0.0, 1.34, 0.0)));
                        }
                        RoofKindM65::PitchedGable | RoofKindM65::PitchedHip | RoofKindM65::Mansard => {
                            let ridge_h = (fmax.x - fmin.x).min(fmax.y - fmin.y) * 0.22;
                            let stepped1 = offset_polygon_2d(&overhang, -0.5);
                            let cap1 = extrude_polygon_with_holes(&format!("{}_slope1", c.component_id), &overhang, &[], ridge_h * 0.5, 0.5, mat);
                            comp_node.mesh_parts.push((mat.into(), cap1.clone()));
                            push_part(mat, cap1, xf * Mat4::from_translation(Vec3::new(0.0, 0.24, 0.0)));
                            if stepped1.len() >= 3 {
                                let cap2 = extrude_polygon_with_holes(&format!("{}_slope2", c.component_id), &stepped1, &[], ridge_h * 0.5, 0.5, mat);
                                push_part(mat, cap2, xf * Mat4::from_translation(Vec3::new(0.0, 0.24 + ridge_h * 0.5, 0.0)));
                            }
                        }
                    }
                }
                _ => {}
            }

            let fl_node = floor_nodes.entry(c.floor_index).or_insert_with(|| {
                let label = match c.floor_index {
                    -1 => "Foundation".into(),
                    99 => "Roof".into(),
                    100 => "UtilityComponents".into(),
                    k => format!("Floor_{:02}", k),
                };
                GlbSceneNode::new(label)
            });
            fl_node.children.push(comp_node);
        }

        // Interior partition walls & nav waypoints (WS097–WS112)
        for r in &self.interior_rooms {
            let cx = (r.min_xz[0] + r.max_xz[0]) * 0.5;
            let cz = (r.min_xz[1] + r.max_xz[1]) * 0.5;
            nav_waypoints.push([cx, r.floor_y + 0.1, cz]);
            let part_h = r.ceiling_y - r.floor_y;
            let div_wall = primitive_box(&format!("{}_partition", r.room_id), [0.14, part_h, (r.max_xz[1] - r.min_xz[1]) * 0.55], "mat_interior_wall");
            push_part("mat_interior_wall", div_wall, Mat4::from_translation(Vec3::new(r.max_xz[0], r.floor_y + part_h * 0.5, cz)));
        }

        let mut fl_keys: Vec<i32> = floor_nodes.keys().copied().collect();
        fl_keys.sort();
        let mut node_count = 1usize;
        for k in fl_keys {
            if let Some(fn_node) = floor_nodes.remove(&k) {
                node_count += 1 + fn_node.children.len();
                glb_root.children.push(fn_node);
            }
        }

        let mut material_parts = Vec::new();
        let mut total_triangles = 0usize;
        let mut total_vertices = 0usize;
        let mut mat_keys: Vec<String> = by_mat.keys().cloned().collect();
        mat_keys.sort();
        for mk in mat_keys {
            let merged = merge_transformed_meshes(&format!("{}_{}", self.building_id, mk), &by_mat[&mk]);
            total_triangles += merged.indices.len() / 3;
            total_vertices += merged.vertices.len();
            material_parts.push((mk, merged));
        }

        BuiltBuildingOutput {
            building_id: self.building_id.clone(),
            node_count,
            material_parts,
            glb_root,
            colliders,
            nav_waypoints,
            total_triangles,
            total_vertices,
            constraint_violations: self.constraint_violations.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_independent_building_hierarchy_and_mutations() {
        let mut b1 = BuildingM65::rectangular("B001", 12.0, 9.0, 5, BuildingArchetypeM65::PalermoNovecentoResidential, 42);
        let mut b2 = BuildingM65::rectangular("B002", 12.0, 9.0, 5, BuildingArchetypeM65::PalermoNovecentoResidential, 42);
        b1.accessibility = InteriorAccessibility::FullInterior;
        b1.regenerate_hierarchy();

        let win_id = b1.components.iter().find(|c| c.kind == "Window").unwrap().component_id.clone();
        assert!(b1.edit_component_material(&win_id, "mat_wood_shutter_brown"));
        // Verify b2 is completely unaffected!
        let b2_same = b2.components.iter().find(|c| c.kind == "Window").unwrap();
        assert_eq!(b2_same.material_override, None);

        // Add floor preserves manual override on b1
        b1.add_floor();
        assert_eq!(b1.floors, 6);
        let win_after = b1.components.iter().find(|c| c.component_id == win_id).unwrap();
        assert_eq!(win_after.material_override.as_deref(), Some("mat_wood_shutter_brown"));

        let out = b1.build();
        assert!(out.node_count > 20, "Expected rich hierarchical tree, got {} nodes", out.node_count);
        assert!(out.total_triangles > 2000, "Expected detailed geometry, got {} tris", out.total_triangles);
        assert!(!out.nav_waypoints.is_empty());
        assert!(out.constraint_violations.is_empty());

        // Test LOD 3 far hull is ultra-lightweight
        b2.lod_level = UrbanLodLevel::Lod3FarHlod;
        let out_lod3 = b2.build();
        assert!(out_lod3.total_triangles < 100);
    }

    #[test]
    fn test_irregular_concave_footprint_building() {
        let l_fp = vec![[-6.0, -5.0], [6.0, -5.0], [6.0, 0.0], [0.0, 0.0], [0.0, 5.0], [-6.0, 5.0]];
        let b = BuildingM65::from_footprint("B_IRREG", "osm_123", [100.0, 200.0], 15.0, l_fp, 4, BuildingArchetypeM65::PalermoHistoricMediterranean, 7);
        let out = b.build();
        assert!(out.total_triangles > 1000);
        assert!(out.constraint_violations.is_empty());
    }
}
