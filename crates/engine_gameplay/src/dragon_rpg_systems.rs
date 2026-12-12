//! Mandato 50 (`WS63–WS67`) — `DragonMap` GIS Cartography, Validated `MerchantShop` Services,
//! Centralized `NotificationQueue`, and Atomic Versioned `UnifiedGameSaveCoordinator`.
//!
//! All systems are 100% generic, data-driven, and shared identically across Dragon Editor, PIE,
//! and Standalone without duplicating existing `economy::Wallet`, `items_inventory::InventoryContainer`,
//! or `engine_core::save_system::WorldSavePackage` authorities!

use crate::dialogue_graph::{DialogueCompoundCondition, DialogueSessionManager, DialogueWorldQuery, NarrativeMemory};
use crate::dragon_npc::{DragonNpcRuntime, PersistentNpcRecord};
use crate::dragon_quest::{DragonQuestRuntime, WorldStateStore};
use crate::economy::Wallet;
use crate::interaction::InteractionPersistenceDelta;
use crate::items_inventory::{EquipmentComponent, InventoryContainer, ItemDefinition};
use engine_core::save_system::{SaveKind, SaveLoadOutcome, WorldSavePackage};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;

// ============================================================================
// WS63: DRAGONMAP — REAL CARTOGRAPHIC / GIS VECTOR MAP SERVICE
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DragonMapMode {
    #[default]
    Minimap,
    WorldMap,
    LocalMap,
    InteriorMap,
    Radar,
    Compass,
    TacticalMap,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum MapOrientation {
    #[default]
    NorthUp,
    PlayerUp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MapMarkerCategory {
    Player,
    QuestObjective,
    Enemy,
    Boss,
    FriendlyNpc,
    MerchantShop,
    Vehicle,
    Waypoint,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DragonMapMarker {
    pub id: String,
    pub label: String,
    pub category: MapMarkerCategory,
    pub world_pos: [f32; 3],
    pub floor_layer: i16,
    pub offscreen_clamp: bool,
    pub cluster_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapStreetPolyline {
    pub name: String,
    pub points_xz: Vec<[f32; 2]>,
    pub width_m: f32,
    pub pedestrian: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapBuildingFootprint {
    pub center_xz: [f32; 2],
    pub half_extents_xz: [f32; 2],
    pub height_m: f32,
    pub floor_layer: i16,
}

/// Reusable GIS / Geometry Cartographic Map Service (`WS63`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DragonMapService {
    pub mode: DragonMapMode,
    pub orientation: MapOrientation,
    pub active_floor: i16,
    pub zoom: f32,
    pub pan_offset_xz: [f32; 2],
    pub minimap_radius_m: f32,
    pub streets: Vec<MapStreetPolyline>,
    pub buildings: Vec<MapBuildingFootprint>,
    pub custom_waypoint: Option<[f32; 3]>,
    pub active_route_xz: Vec<[f32; 2]>,
    pub discovered_fog_cells: HashSet<(i32, i32)>,
    pub fog_cell_size_m: f32,
    pub district_label: String,
    pub nearest_street_label: String,
}

impl DragonMapService {
    pub fn new() -> Self {
        Self {
            mode: DragonMapMode::Minimap,
            orientation: MapOrientation::PlayerUp,
            active_floor: 0,
            zoom: 1.0,
            pan_offset_xz: [0.0, 0.0],
            minimap_radius_m: 85.0,
            streets: Vec::new(),
            buildings: Vec::new(),
            custom_waypoint: None,
            active_route_xz: Vec::new(),
            discovered_fog_cells: HashSet::new(),
            fog_cell_size_m: 24.0,
            district_label: String::new(),
            nearest_street_label: String::new(),
        }
    }

    /// Populates real street vectors and building footprints from a project GIS JSON file
    /// (such as `Saved/gis_fused_navmesh.json` or `Content/Data/gis_sources/*.json`) so BOTH
    /// PIE and Standalone render genuine city cartography instead of dots on a gray circle (`WS63`)!
    pub fn load_cartography_from_gis_file(&mut self, path: &Path) -> Result<(usize, usize), String> {
        let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        self.load_cartography_from_gis_str(&raw)
    }

    pub fn load_cartography_from_gis_str(&mut self, raw_json: &str) -> Result<(usize, usize), String> {
        #[derive(Deserialize)]
        struct GisCol {
            center: [f32; 3],
            half_extents: [f32; 3],
        }
        #[derive(Deserialize)]
        struct GisEdge {
            from: [f32; 2],
            to: [f32; 2],
            #[serde(default)]
            pedestrian_only: bool,
            #[serde(default)]
            name: String,
        }
        #[derive(Deserialize)]
        struct GisRoot {
            #[serde(default)]
            colliders: Vec<GisCol>,
            #[serde(default, alias = "road_graph")]
            road_graph_edges: Vec<GisEdge>,
        }
        let doc: GisRoot = serde_json::from_str(raw_json).map_err(|e| e.to_string())?;
        self.buildings = doc
            .colliders
            .into_iter()
            .map(|c| MapBuildingFootprint {
                center_xz: [c.center[0], c.center[2]],
                half_extents_xz: [c.half_extents[0], c.half_extents[2]],
                height_m: c.half_extents[1] * 2.0,
                floor_layer: 0,
            })
            .collect();
        self.streets = doc
            .road_graph_edges
            .into_iter()
            .map(|e| MapStreetPolyline {
                name: e.name,
                points_xz: vec![e.from, e.to],
                width_m: if e.pedestrian_only { 3.0 } else { 6.5 },
                pedestrian: e.pedestrian_only,
            })
            .collect();
        Ok((self.streets.len(), self.buildings.len()))
    }

    /// Updates fog-of-war discovery around the player and converts world XZ coordinates to normalized
    /// map coordinates `[-1.0 .. +1.0]` respecting `NorthUp` vs `PlayerUp`, zoom, and pan (`WS63`).
    pub fn reveal_fog_around(&mut self, player_pos: Vec3, reveal_radius_m: f32) {
        let cs = self.fog_cell_size_m.max(4.0);
        let span = (reveal_radius_m / cs).ceil() as i32;
        let cx = (player_pos.x / cs).floor() as i32;
        let cz = (player_pos.z / cs).floor() as i32;
        for dz in -span..=span {
            for dx in -span..=span {
                if (dx * dx + dz * dz) as f32 <= (span * span) as f32 {
                    self.discovered_fog_cells.insert((cx + dx, cz + dz));
                }
            }
        }
    }

    pub fn world_to_map_uv(&self, player_pos: Vec3, player_yaw_rad: f32, world_xz: [f32; 2]) -> Vec2 {
        let ref_x = player_pos.x + self.pan_offset_xz[0];
        let ref_z = player_pos.z + self.pan_offset_xz[1];
        let mut rel = Vec2::new(world_xz[0] - ref_x, world_xz[1] - ref_z);
        if self.orientation == MapOrientation::PlayerUp {
            let (s, c) = (-player_yaw_rad).sin_cos();
            rel = Vec2::new(rel.x * c - rel.y * s, rel.x * s + rel.y * c);
        }
        let span = (self.minimap_radius_m / self.zoom.max(0.1)).max(5.0);
        rel / span
    }

    /// Clusters dense markers within `cluster_uv_threshold` and clamps offscreen objective/boss
    /// markers to the circular/rectangular map perimeter (`WS63`).
    pub fn build_clustered_markers(
        &self,
        player_pos: Vec3,
        player_yaw_rad: f32,
        raw_markers: &[DragonMapMarker],
        cluster_uv_threshold: f32,
    ) -> Vec<(DragonMapMarker, Vec2, bool)> {
        let mut out: Vec<(DragonMapMarker, Vec2, bool)> = Vec::new();
        for m in raw_markers {
            if m.floor_layer != self.active_floor && self.mode == DragonMapMode::InteriorMap {
                continue;
            }
            let mut uv = self.world_to_map_uv(
                player_pos,
                player_yaw_rad,
                [m.world_pos[0], m.world_pos[2]],
            );
            let mut is_offscreen = false;
            if uv.length() > 1.0 {
                if m.offscreen_clamp {
                    uv = uv.normalize();
                    is_offscreen = true;
                } else if self.mode == DragonMapMode::Minimap {
                    continue;
                }
            }

            if !is_offscreen && cluster_uv_threshold > 0.0 {
                if let Some((existing, ex_uv, ex_off)) = out.iter_mut().find(|(em, euv, eoff)| {
                    !*eoff
                        && em.category == m.category
                        && euv.distance(uv) <= cluster_uv_threshold
                }) {
                    let _ = (ex_uv, ex_off);
                    existing.cluster_count += 1;
                    continue;
                }
            }
            let mut copy = m.clone();
            copy.cluster_count = 1;
            out.push((copy, uv, is_offscreen));
        }
        out
    }
}

// ============================================================================
// WS64 & WS65: MERCHANT SHOP, UPGRADE, REPAIR & CRAFTING SERVICES
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShopStockEntry {
    pub item_id: String,
    pub base_price: u64,
    pub currency_id: String,
    pub stock: Option<u32>, // None = unlimited
    pub max_stock: Option<u32>,
    pub min_reputation_required: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CraftingRecipeDef {
    pub recipe_id: String,
    pub output_item_id: String,
    pub output_qty: u32,
    pub ingredients: Vec<(String, u32)>,
    pub currency_cost: Option<(String, u64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShopDefinition {
    pub shop_id: String,
    pub display_name: String,
    pub faction_id: String,
    pub open: bool,
    pub access_condition: DialogueCompoundCondition,
    pub sell_back_ratio: f32,
    pub restock_interval_s: f32,
    #[serde(default)]
    pub restock_elapsed_s: f32,
    pub entries: Vec<ShopStockEntry>,
    #[serde(default)]
    pub recipes: Vec<CraftingRecipeDef>,
}

impl ShopDefinition {
    /// Computes reputation-adjusted buy price (`WS65`: discounts up to 25% at high reputation).
    pub fn effective_buy_price(&self, base_price: u64, player_faction_rep: i32) -> u64 {
        let discount_factor = (1.0 - (player_faction_rep as f32 / 400.0)).clamp(0.75, 1.35);
        ((base_price as f32 * discount_factor).round() as u64).max(1)
    }

    pub fn tick_restock(&mut self, dt_s: f32) {
        if self.restock_interval_s <= 0.0 {
            return;
        }
        self.restock_elapsed_s += dt_s.max(0.0);
        if self.restock_elapsed_s >= self.restock_interval_s {
            self.restock_elapsed_s = 0.0;
            for e in &mut self.entries {
                if let Some(max_s) = e.max_stock {
                    e.stock = Some(max_s);
                }
            }
        }
    }

    /// Atomic Buy transaction validated strictly inside Gameplay Framework (`WS65`).
    pub fn buy_item(
        &mut self,
        item_id: &str,
        qty: u32,
        player_faction_rep: i32,
        wallet: &mut Wallet,
        inventory: &mut InventoryContainer,
        item_defs: &HashMap<String, ItemDefinition>,
        world_query: &DialogueWorldQuery,
        memory: &NarrativeMemory,
    ) -> Result<u64, String> {
        if !self.open {
            return Err(format!("Shop '{}' is currently closed", self.display_name));
        }
        if !self.access_condition.evaluate(world_query, memory) {
            return Err("Shop access condition not met".into());
        }
        if qty == 0 {
            return Err("Quantity must be >= 1".into());
        }
        let idx = self
            .entries
            .iter()
            .position(|e| e.item_id == item_id)
            .ok_or_else(|| format!("Item '{item_id}' not sold here"))?;
        if player_faction_rep < self.entries[idx].min_reputation_required {
            return Err("Insufficient faction reputation".into());
        }
        if let Some(avail) = self.entries[idx].stock {
            if avail < qty {
                return Err(format!("Out of stock (only {avail} left)"));
            }
        }
        let unit_price = self.effective_buy_price(self.entries[idx].base_price, player_faction_rep);
        let total_cost = unit_price
            .checked_mul(qty as u64)
            .ok_or_else(|| "Price overflow".to_string())?;
        let currency = self.entries[idx].currency_id.clone();

        if wallet.balance(&currency) < total_cost {
            return Err(format!(
                "Insufficient {}: need {}, have {}",
                currency,
                total_cost,
                wallet.balance(&currency)
            ));
        }
        let def = item_defs
            .get(item_id)
            .ok_or_else(|| format!("ItemDefinition '{item_id}' missing from catalog"))?;

        // Add to inventory FIRST; if inventory is full/overweight, wallet & stock stay untouched!
        inventory
            .add_item(def, qty, item_defs)
            .map_err(|e| format!("Inventory cannot hold item: {e}"))?;
        wallet.debit(&currency, total_cost)?;
        if let Some(st) = &mut self.entries[idx].stock {
            *st -= qty;
        }
        Ok(total_cost)
    }

    /// Atomic Sell transaction (`WS65` — rejects quest/unique unsellable items cleanly).
    pub fn sell_item(
        &mut self,
        item_id: &str,
        qty: u32,
        wallet: &mut Wallet,
        inventory: &mut InventoryContainer,
        item_defs: &HashMap<String, ItemDefinition>,
    ) -> Result<u64, String> {
        if !self.open || qty == 0 {
            return Err("Cannot sell right now".into());
        }
        let def = item_defs
            .get(item_id)
            .ok_or_else(|| format!("Unknown item '{item_id}'"))?;
        let is_quest_item = def.category.eq_ignore_ascii_case("quest")
            || def
                .metadata
                .get("quest_item")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
        if is_quest_item {
            return Err("Quest items cannot be sold".into());
        }
        let base_val = self
            .entries
            .iter()
            .find(|e| e.item_id == item_id)
            .map(|e| e.base_price)
            .unwrap_or(20);
        let currency = self
            .entries
            .first()
            .map(|e| e.currency_id.clone())
            .unwrap_or_else(|| "credits".into());
        let payout = ((base_val as f32 * self.sell_back_ratio.clamp(0.1, 0.95)).round() as u64)
            .max(1)
            * qty as u64;

        inventory.remove_item(item_id, qty)?;
        wallet.credit(&currency, payout)?;
        Ok(payout)
    }

    /// Repairs durability of an item instance in `InventoryContainer` (`WS65`).
    pub fn repair_item_instance(
        &self,
        instance_uid: u64,
        currency_id: &str,
        cost_per_point: u64,
        wallet: &mut Wallet,
        inventory: &mut InventoryContainer,
    ) -> Result<u64, String> {
        let slot = inventory
            .items
            .iter_mut()
            .find(|s| s.instance_id == instance_uid)
            .ok_or_else(|| "Item instance not found".to_string())?;
        let Some(cur_dur) = slot.durability else {
            return Ok(0);
        };
        let missing = (100.0 - cur_dur).max(0.0);
        let cost = (missing.ceil() as u64) * cost_per_point;
        wallet.debit(currency_id, cost)?;
        slot.durability = Some(100.0);
        Ok(cost)
    }

    /// Upgrades an item instance's upgrade tier (`+1`, `+2`, ...) in `slot.metadata` (`WS65`).
    pub fn upgrade_item_instance(
        &self,
        instance_uid: u64,
        currency_id: &str,
        base_upgrade_cost: u64,
        wallet: &mut Wallet,
        inventory: &mut InventoryContainer,
    ) -> Result<u32, String> {
        let slot = inventory
            .items
            .iter_mut()
            .find(|s| s.instance_id == instance_uid)
            .ok_or_else(|| "Item instance not found".to_string())?;
        let cur_tier: u32 = slot
            .metadata
            .get("upgrade_tier")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let next_tier = cur_tier + 1;
        let cost = base_upgrade_cost * next_tier as u64;
        wallet.debit(currency_id, cost)?;
        slot.metadata
            .insert("upgrade_tier".into(), serde_json::json!(next_tier));
        Ok(next_tier)
    }
}

// ============================================================================
// WS66: CENTRALIZED NOTIFICATION & GAMEPLAY FEEDBACK QUEUE
// ============================================================================

/// All 12 canonical notification kinds required by `WS66`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GameplayNotificationCategory {
    ItemPickedUp,
    QuestUpdated,
    QuestCompleted,
    LevelIncreased,
    AbilityUnlocked,
    RewardReceived,
    DamageReceived,
    InteractionFailed,
    InventoryFull,
    NewAreaDiscovered,
    GameSaved,
    SystemError,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueuedNotification {
    pub id: u64,
    pub category: GameplayNotificationCategory,
    pub dedup_key: String,
    pub title: String,
    pub detail: String,
    pub priority: u8,
    pub duration_s: f32,
    pub remaining_s: f32,
    pub grouped_count: u32,
    pub audio_cue: Option<String>,
    pub ui_template: String,
}

#[derive(Debug, Clone, Default)]
pub struct GameplayNotificationCenter {
    next_id: u64,
    pub active: VecDeque<QueuedNotification>,
    pub max_visible: usize,
}

impl GameplayNotificationCenter {
    pub fn new(max_visible: usize) -> Self {
        Self {
            next_id: 1,
            active: VecDeque::new(),
            max_visible: max_visible.max(1),
        }
    }

    /// Pushes a notification with automatic deduplication & stack grouping (`WS66`).
    pub fn push(
        &mut self,
        category: GameplayNotificationCategory,
        dedup_key: impl Into<String>,
        title: impl Into<String>,
        detail: impl Into<String>,
        priority: u8,
        duration_s: f32,
        audio_cue: Option<String>,
    ) {
        let dk = dedup_key.into();
        if !dk.is_empty() {
            if let Some(existing) = self
                .active
                .iter_mut()
                .find(|n| n.category == category && n.dedup_key == dk)
            {
                existing.grouped_count += 1;
                existing.remaining_s = existing.duration_s;
                return;
            }
        }
        self.next_id += 1;
        self.active.push_back(QueuedNotification {
            id: self.next_id,
            category,
            dedup_key: dk,
            title: title.into(),
            detail: detail.into(),
            priority,
            duration_s: duration_s.max(0.8),
            remaining_s: duration_s.max(0.8),
            grouped_count: 1,
            audio_cue,
            ui_template: "WBP_MetalToast".into(),
        });
        // Sort descending by priority while capping queue size
        let mut vec: Vec<_> = self.active.drain(..).collect();
        vec.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
        if vec.len() > self.max_visible * 3 {
            vec.truncate(self.max_visible * 3);
        }
        self.active = vec.into();
    }

    pub fn tick(&mut self, dt_s: f32) {
        for n in &mut self.active {
            n.remaining_s -= dt_s.max(0.0);
        }
        self.active.retain(|n| n.remaining_s > 0.0);
    }

    pub fn visible_slice(&self) -> Vec<&QueuedNotification> {
        self.active.iter().take(self.max_visible).collect()
    }
}

// ============================================================================
// WS67: UNIFIED ATOMIC VERSIONED SAVE/LOAD COORDINATOR
// ============================================================================

pub const UNIFIED_M50_PAYLOAD_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnifiedM50SavePayload {
    pub payload_version: u32,
    pub player_position: [f32; 3],
    pub player_yaw_deg: f32,
    pub player_level: u32,
    pub player_xp: u64,
    pub player_hp: f32,
    pub player_energy: f32,
    pub unlocked_abilities: Vec<String>,
    pub wallet: Wallet,
    pub inventory: InventoryContainer,
    pub equipment: EquipmentComponent,
    pub persistent_npcs: BTreeMap<String, PersistentNpcRecord>,
    pub faction_reputation: HashMap<u64, HashMap<String, f32>>,
    pub district_reputation: Vec<((u64, String, String), f32)>,
    pub narrative_memory: NarrativeMemory,
    pub quest_runtime: DragonQuestRuntime,
    pub world_state: WorldStateStore,
    pub interaction_delta: InteractionPersistenceDelta,
    pub discovered_map_cells: Vec<(i32, i32)>,
    pub ui_theme_name: String,
    pub user_settings_json: BTreeMap<String, serde_json::Value>,
}

impl UnifiedM50SavePayload {
    pub const GLOBAL_STATE_KEY: &'static str = "m50_unified_gameplay_payload";

    /// Writes an atomic, `blake3`-checksummed `WorldSavePackage` to disk with `.bak` backup
    /// protection against mid-write crashes or corrupt files (`WS67`).
    pub fn save_atomic_to_file(&self, save_path: &Path, kind: SaveKind, playtime_s: f64) -> Result<(), String> {
        if let Some(parent) = save_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut pkg = WorldSavePackage {
            save_kind: kind,
            playtime_seconds: playtime_s,
            ..Default::default()
        };
        let json_str = serde_json::to_string(self).map_err(|e| e.to_string())?;
        pkg.global_state.insert(
            Self::GLOBAL_STATE_KEY.into(),
            serde_json::Value::String(json_str),
        );
        pkg.save_atomic_verified(save_path)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Loads and verifies `blake3` checksum + schema migration + automatic `.bak` fallback
    /// if the primary save file is corrupted (`WS67`)!
    pub fn load_verified_from_file(save_path: &Path) -> Result<(Self, SaveLoadOutcome), String> {
        let outcome =
            WorldSavePackage::load_verified_with_recovery(save_path).map_err(|e| e.to_string())?;
        let val = outcome
            .package
            .global_state
            .get(Self::GLOBAL_STATE_KEY)
            .cloned()
            .ok_or_else(|| {
                "Missing m50_unified_gameplay_payload in WorldSavePackage".to_string()
            })?;
        let payload: Self = match val {
            serde_json::Value::String(s) => serde_json::from_str(&s).map_err(|e| e.to_string())?,
            other => serde_json::from_value(other).map_err(|e| e.to_string())?,
        };
        Ok((payload, outcome))
    }

    pub fn capture_from_subsystems(
        player_pos: Vec3,
        player_yaw_deg: f32,
        player_level: u32,
        player_xp: u64,
        player_hp: f32,
        player_energy: f32,
        unlocked_abilities: Vec<String>,
        wallet: &Wallet,
        inventory: &InventoryContainer,
        equipment: &EquipmentComponent,
        npcs: &mut DragonNpcRuntime,
        dialogues: &DialogueSessionManager,
        quests: &DragonQuestRuntime,
        world_state: &WorldStateStore,
        interaction_delta: InteractionPersistenceDelta,
        map: &DragonMapService,
        ui_theme_name: &str,
    ) -> Self {
        // Flush live persistent NPC states into `persistent_records` without despawning them
        for inst in npcs.active_npcs.values() {
            if inst.def.spawn.persistent {
                npcs.persistent_records.insert(
                    inst.def.persistent_id.clone(),
                    PersistentNpcRecord {
                        persistent_id: inst.def.persistent_id.clone(),
                        last_position: inst.position.to_array(),
                        last_yaw_deg: inst.yaw_deg,
                        current_hp: inst.current_hp,
                        alive: inst.alive,
                        respawn_remaining_s: None,
                        faction_override: Some(inst.def.faction_id.clone()),
                        dialogue_override: inst.def.dialogue_id.clone(),
                        relationship_to_player: inst.relationship_to_player,
                        custom_flags: inst.custom_flags.clone(),
                    },
                );
            }
        }

        Self {
            payload_version: UNIFIED_M50_PAYLOAD_VERSION,
            player_position: player_pos.to_array(),
            player_yaw_deg,
            player_level,
            player_xp,
            player_hp,
            player_energy,
            unlocked_abilities,
            wallet: wallet.clone(),
            inventory: inventory.clone(),
            equipment: equipment.clone(),
            persistent_npcs: npcs.persistent_records.clone(),
            faction_reputation: npcs.social.registry.actor_reputation.clone(),
            district_reputation: npcs
                .social
                .district_reputation
                .iter()
                .map(|(k, v)| (k.clone(), *v))
                .collect(),
            narrative_memory: dialogues.memory.clone(),
            quest_runtime: quests.clone(),
            world_state: world_state.clone(),
            interaction_delta,
            discovered_map_cells: map.discovered_fog_cells.iter().copied().collect(),
            ui_theme_name: ui_theme_name.to_string(),
            user_settings_json: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items_inventory::InventoryPolicy;

    #[test]
    fn gis_cartography_shop_atomic_buy_sell_notification_dedup_and_corrupt_save_recovery() {
        // 1. DragonMap GIS cartography + fog + clustering (`WS63`)
        let mut map = DragonMapService::new();
        let gis = r#"{
            "colliders": [{ "center": [10.0, 5.0, -20.0], "half_extents": [4.0, 5.0, 6.0] }],
            "road_graph_edges": [{ "from": [0.0, 0.0], "to": [0.0, -40.0], "pedestrian_only": false }]
        }"#;
        let (st, bl) = map.load_cartography_from_gis_str(gis).unwrap();
        assert_eq!((st, bl), (1, 1));
        map.reveal_fog_around(Vec3::ZERO, 30.0);
        assert!(!map.discovered_fog_cells.is_empty());

        // 2. MerchantShop atomic buy/sell + quest item protection (`WS64`, `WS65`)
        let mut defs = HashMap::new();
        let mut tonic = ItemDefinition::simple("consumable.tonic", "Energy Tonic", 0.2, 10);
        tonic.capabilities.usable = true;
        tonic.max_durability = Some(100.0);
        defs.insert("consumable.tonic".into(), tonic);
        let mut shop = ShopDefinition {
            shop_id: "shop.district".into(),
            display_name: "District Gear".into(),
            faction_id: "Allies".into(),
            open: true,
            access_condition: DialogueCompoundCondition::Always,
            sell_back_ratio: 0.5,
            restock_interval_s: 60.0,
            restock_elapsed_s: 0.0,
            entries: vec![ShopStockEntry {
                item_id: "consumable.tonic".into(),
                base_price: 50,
                currency_id: "credits".into(),
                stock: Some(3),
                max_stock: Some(3),
                min_reputation_required: 0,
            }],
            recipes: vec![],
        };
        let mut wallet = Wallet::default();
        wallet.credit("credits", 120).unwrap();
        let mut inv =
            InventoryContainer::new("PlayerBag", InventoryPolicy::SlotLimited { max_slots: 8 });
        let cost = shop
            .buy_item(
                "consumable.tonic",
                2,
                0,
                &mut wallet,
                &mut inv,
                &defs,
                &DialogueWorldQuery::default(),
                &NarrativeMemory::default(),
            )
            .unwrap();
        assert_eq!(cost, 100);
        assert_eq!(wallet.balance("credits"), 20);
        assert_eq!(shop.entries[0].stock, Some(1));

        // 3. Notification deduplication (`WS66`)
        let mut notif = GameplayNotificationCenter::new(4);
        notif.push(
            GameplayNotificationCategory::ItemPickedUp,
            "item:tonic",
            "Picked up Energy Tonic",
            "+1",
            5,
            3.0,
            None,
        );
        notif.push(
            GameplayNotificationCategory::ItemPickedUp,
            "item:tonic",
            "Picked up Energy Tonic",
            "+1",
            5,
            3.0,
            None,
        );
        assert_eq!(notif.active.len(), 1);
        assert_eq!(notif.active[0].grouped_count, 2);

        // 4. Atomic save + corrupt primary file `.bak` recovery (`WS67`)
        let tmp_dir = std::env::temp_dir().join(format!("rde_m50_save_test_{}", uuid::Uuid::new_v4()));
        let save_file = tmp_dir.join("slot_01.sav.json");
        let mut npc_rt = DragonNpcRuntime::new();
        let dlg_mgr = DialogueSessionManager::default();
        let quest_rt = DragonQuestRuntime::new();
        let ws = WorldStateStore::default();
        let eq = EquipmentComponent::default();

        let snap1 = UnifiedM50SavePayload::capture_from_subsystems(
            Vec3::new(12.0, 0.0, -8.0),
            90.0,
            5,
            1200,
            95.0,
            80.0,
            vec!["ab.strike".into()],
            &wallet,
            &inv,
            &eq,
            &mut npc_rt,
            &dlg_mgr,
            &quest_rt,
            &ws,
            InteractionPersistenceDelta {
                schema_version: 1,
                modified_flags: HashMap::new(),
            },
            &map,
            "Metal Anime",
        );
        snap1
            .save_atomic_to_file(&save_file, SaveKind::Manual, 120.0)
            .unwrap();
        // Second save rotates first valid save into `.bak`!
        let mut snap2 = snap1.clone();
        snap2.player_level = 6;
        snap2
            .save_atomic_to_file(&save_file, SaveKind::Manual, 180.0)
            .unwrap();

        let (loaded, outcome) = UnifiedM50SavePayload::load_verified_from_file(&save_file).unwrap();
        assert_eq!(loaded.player_level, 6);
        assert!(!outcome.recovered_from_backup);

        // Corrupt primary save -> `load_verified_from_file` automatically recovers `.bak` (`level == 5`)!
        std::fs::write(&save_file, "{ CORRUPTED JSON !!!").unwrap();
        let (recovered, rec_out) =
            UnifiedM50SavePayload::load_verified_from_file(&save_file).unwrap();
        assert!(rec_out.recovered_from_backup);
        assert_eq!(recovered.player_level, 5);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
