//! Incremental tiled navigation mesh with area costs, vertical layers and traversal links.
//!
//! The legacy [`crate::navmesh::NavGrid`] remains available for small fixed levels. This
//! runtime stores independently rebuildable tiles, routes across tile portals first, then
//! searches cells inside the resulting corridor. Missing tiles and blocked endpoints are
//! reported as path failures instead of silently clamping a request to an unrelated edge.

use engine_core::world::World;
use glam::Vec3;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NavTileCoord {
    pub x: i32,
    pub z: i32,
    pub layer: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NavCellCoord {
    pub x: i32,
    pub z: i32,
    pub layer: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TiledNavMeshConfig {
    pub origin_x: f32,
    pub origin_z: f32,
    pub cell_size_m: f32,
    pub cells_per_tile: u16,
    pub layer_height_m: f32,
    pub agent_radius_m: f32,
    #[serde(default = "default_agent_height_m")]
    pub agent_height_m: f32,
}

fn default_agent_height_m() -> f32 {
    1.8
}

impl Default for TiledNavMeshConfig {
    fn default() -> Self {
        Self {
            origin_x: 0.0,
            origin_z: 0.0,
            cell_size_m: 0.5,
            cells_per_tile: 32,
            layer_height_m: 3.0,
            agent_radius_m: 0.35,
            agent_height_m: default_agent_height_m(),
        }
    }
}

impl TiledNavMeshConfig {
    fn normalized(mut self) -> Self {
        if !self.origin_x.is_finite() {
            self.origin_x = 0.0;
        }
        if !self.origin_z.is_finite() {
            self.origin_z = 0.0;
        }
        self.cell_size_m = self.cell_size_m.clamp(0.1, 20.0);
        self.cells_per_tile = self.cells_per_tile.clamp(4, 256);
        self.layer_height_m = self.layer_height_m.clamp(1.0, 100.0);
        self.agent_radius_m = self.agent_radius_m.max(0.0);
        self.agent_height_m = self.agent_height_m.clamp(0.1, 10.0);
        self
    }

    pub fn tile_size_m(self) -> f32 {
        self.normalized().cell_size_m * f32::from(self.cells_per_tile)
    }

    pub fn world_to_cell(self, pos: Vec3) -> NavCellCoord {
        let c = self.normalized();
        NavCellCoord {
            x: ((pos.x - c.origin_x) / c.cell_size_m).floor() as i32,
            z: ((pos.z - c.origin_z) / c.cell_size_m).floor() as i32,
            layer: (pos.y / c.layer_height_m).round() as i16,
        }
    }

    pub fn tile_for_cell(self, cell: NavCellCoord) -> NavTileCoord {
        let n = i32::from(self.normalized().cells_per_tile);
        NavTileCoord {
            x: cell.x.div_euclid(n),
            z: cell.z.div_euclid(n),
            layer: cell.layer,
        }
    }

    fn local_index(self, cell: NavCellCoord) -> usize {
        let n = i32::from(self.normalized().cells_per_tile);
        cell.z.rem_euclid(n) as usize * n as usize + cell.x.rem_euclid(n) as usize
    }

    fn cell_center(self, cell: NavCellCoord, y: f32) -> Vec3 {
        let c = self.normalized();
        Vec3::new(
            c.origin_x + (cell.x as f32 + 0.5) * c.cell_size_m,
            y,
            c.origin_z + (cell.z as f32 + 0.5) * c.cell_size_m,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NavCell {
    pub walkable: bool,
    pub area_id: u16,
    /// Multiplicative local cost. Must be finite and positive; invalid values are treated as 1.
    pub traversal_cost: f32,
    /// Walkable surface elevation in world metres.
    pub height_m: f32,
}

impl NavCell {
    pub fn walkable(height_m: f32) -> Self {
        Self {
            walkable: true,
            area_id: 0,
            traversal_cost: 1.0,
            height_m,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NavTile {
    pub coord: NavTileCoord,
    pub cells: Vec<NavCell>,
    /// Monotonically incremented on each rebuild or authored cell mutation.
    pub revision: u64,
}

/// Versioned, self-describing tile file used by editor saves and world streaming.
/// A tile authored with a different coordinate system must not silently enter a mesh.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct NavTileAsset {
    format_version: u32,
    config: TiledNavMeshConfig,
    tile: NavTile,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavTileAssetError {
    InvalidJson(String),
    UnsupportedVersion(u32),
    ConfigMismatch,
    TileNotLoaded(NavTileCoord),
    InvalidCoordinate,
    InvalidCellCount { expected: usize, actual: usize },
    InvalidCell { index: usize },
}

impl std::fmt::Display for NavTileAssetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidJson(message) => write!(f, "invalid nav tile JSON: {message}"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported nav tile version {version}")
            }
            Self::ConfigMismatch => write!(f, "nav tile uses a different mesh configuration"),
            Self::TileNotLoaded(coord) => write!(
                f,
                "nav tile ({}, {}, layer {}) is not loaded",
                coord.x, coord.z, coord.layer
            ),
            Self::InvalidCoordinate => write!(f, "nav tile coordinate is invalid"),
            Self::InvalidCellCount { expected, actual } => {
                write!(f, "nav tile has {actual} cells; expected {expected}")
            }
            Self::InvalidCell { index } => write!(
                f,
                "nav tile cell {index} has a non-finite height or invalid traversal cost"
            ),
        }
    }
}

impl std::error::Error for NavTileAssetError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OffMeshLinkKind {
    Step,
    Jump,
    Climb,
    Door,
    Elevator,
    Swim,
    Fly,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OffMeshLink {
    pub id: u64,
    pub start: Vec3,
    pub end: Vec3,
    pub kind: OffMeshLinkKind,
    pub cost: f32,
    pub bidirectional: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavWaypoint {
    pub position: Vec3,
    pub via_link: Option<(u64, OffMeshLinkKind)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavPath {
    pub waypoints: Vec<NavWaypoint>,
    pub tile_corridor: Vec<NavTileCoord>,
    pub total_cost: f32,
    pub mesh_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavPathFailure {
    InvalidPosition,
    StartTileNotLoaded,
    GoalTileNotLoaded,
    StartBlocked,
    GoalBlocked,
    NoTileRoute,
    NoCellPath,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavObstacle {
    pub center: Vec3,
    pub half_extents: Vec3,
    pub enabled: bool,
}

/// Deterministic, serializable tiled navigation data. Dirty rebuilds touch only intersecting tiles.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TiledNavMesh {
    pub config: TiledNavMeshConfig,
    #[serde(with = "tile_map_serde")]
    pub tiles: BTreeMap<NavTileCoord, NavTile>,
    pub links: Vec<OffMeshLink>,
    pub area_costs: BTreeMap<u16, f32>,
    dirty_tiles: BTreeSet<NavTileCoord>,
    next_revision: u64,
    /// Runtime-only owner tracking for regions entering/leaving World Partition.
    #[serde(skip, default)]
    pub stream_bridge: NavMeshRegionStreamBridge,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NavMeshStreamRegion {
    pub min: Vec3,
    pub max: Vec3,
    pub layer: i16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct NavMeshStreamState {
    schema_version: u32,
    revision: u64,
    regions: Vec<(String, NavMeshStreamRegion)>,
}

/// Event-driven bridge from a World Partition/ChunkStreamer region delta to tile assets.
/// The bridge keeps shared-tile ownership so an exiting region cannot evict a tile still
/// requested by an overlapping region. Tile data itself remains owned by `TiledNavMesh`.
#[derive(Debug, Clone, Default)]
pub struct NavMeshRegionStreamBridge {
    regions: BTreeMap<String, NavMeshStreamRegion>,
    loaded_from_assets: BTreeSet<NavTileCoord>,
    missing_assets: BTreeSet<NavTileCoord>,
    revision: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NavMeshStreamReport {
    pub loaded_tiles: Vec<NavTileCoord>,
    pub missing_tiles: Vec<NavTileCoord>,
    pub unloaded_tiles: Vec<NavTileCoord>,
    pub failed_tiles: Vec<(NavTileCoord, String)>,
    pub revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavMeshStreamStateError {
    InvalidJson(String),
    UnsupportedVersion(u32),
    InvalidRegion(String),
    DuplicateRegion(String),
}

impl std::fmt::Display for NavMeshStreamStateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidJson(message) => write!(f, "invalid navmesh stream state: {message}"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported navmesh stream state version {version}")
            }
            Self::InvalidRegion(name) => write!(
                f,
                "stream region '{name}' has an empty name or non-finite bounds"
            ),
            Self::DuplicateRegion(name) => {
                write!(f, "stream state contains duplicate region '{name}'")
            }
        }
    }
}

impl std::error::Error for NavMeshStreamStateError {}

impl NavMeshRegionStreamBridge {
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn missing_tiles(&self) -> impl Iterator<Item = NavTileCoord> + '_ {
        self.missing_assets.iter().copied()
    }

    /// Enter/update a named streamed region. Tile files use the same stable naming as the editor
    /// inspector. Missing files are returned explicitly and never replaced with fake walkable data.
    pub fn enter_region(
        &mut self,
        mesh: &mut TiledNavMesh,
        asset_dir: &Path,
        region_id: impl Into<String>,
        region: NavMeshStreamRegion,
    ) -> Result<NavMeshStreamReport, NavMeshStreamStateError> {
        let region_id = region_id.into();
        validate_stream_region(&region_id, region)?;
        if self
            .regions
            .get(&region_id)
            .is_some_and(|existing| *existing == region)
        {
            return Ok(self.load_region_tiles(mesh, asset_dir, region));
        }
        if self.regions.contains_key(&region_id) {
            let _ = self.exit_region(mesh, &region_id);
        }
        self.regions.insert(region_id, region);
        self.revision = self.revision.saturating_add(1);
        Ok(self.load_region_tiles(mesh, asset_dir, region))
    }

    /// Exit a region and unload bridge-loaded tiles no longer owned by any active region.
    pub fn exit_region(&mut self, mesh: &mut TiledNavMesh, region_id: &str) -> NavMeshStreamReport {
        let mut report = NavMeshStreamReport::default();
        let Some(region) = self.regions.remove(region_id) else {
            report.revision = self.revision;
            return report;
        };
        self.revision = self.revision.saturating_add(1);
        let exiting = region_tiles(mesh, region);
        for coord in exiting {
            self.missing_assets.remove(&coord);
            if self.loaded_from_assets.contains(&coord)
                && !self
                    .regions
                    .values()
                    .any(|other| region_tiles(mesh, *other).contains(&coord))
            {
                self.loaded_from_assets.remove(&coord);
                if mesh.unload_tile(coord) {
                    report.unloaded_tiles.push(coord);
                }
            }
        }
        report.revision = self.revision;
        report
    }

    /// Rehydrates persisted region subscriptions after project load. Already baked/loaded tiles
    /// are preserved; absent tile assets remain missing until the owner bakes or supplies them.
    pub fn reconcile(&mut self, mesh: &mut TiledNavMesh, asset_dir: &Path) -> NavMeshStreamReport {
        let regions: Vec<_> = self.regions.values().copied().collect();
        let mut total = NavMeshStreamReport::default();
        for region in regions {
            let report = self.load_region_tiles(mesh, asset_dir, region);
            total.loaded_tiles.extend(report.loaded_tiles);
            total.missing_tiles.extend(report.missing_tiles);
            total.failed_tiles.extend(report.failed_tiles);
        }
        total.loaded_tiles.sort();
        total.loaded_tiles.dedup();
        total.missing_tiles.sort();
        total.missing_tiles.dedup();
        total.revision = self.revision;
        total
    }

    pub fn serialize_state(&self) -> Result<String, NavMeshStreamStateError> {
        let state = NavMeshStreamState {
            schema_version: 1,
            revision: self.revision,
            regions: self
                .regions
                .iter()
                .map(|(name, region)| (name.clone(), *region))
                .collect(),
        };
        serde_json::to_string_pretty(&state)
            .map_err(|error| NavMeshStreamStateError::InvalidJson(error.to_string()))
    }

    pub fn restore_state(&mut self, source: &str) -> Result<(), NavMeshStreamStateError> {
        let state: NavMeshStreamState = serde_json::from_str(source)
            .map_err(|error| NavMeshStreamStateError::InvalidJson(error.to_string()))?;
        if state.schema_version != 1 {
            return Err(NavMeshStreamStateError::UnsupportedVersion(
                state.schema_version,
            ));
        }
        let mut regions = BTreeMap::new();
        for (name, region) in state.regions {
            validate_stream_region(&name, region)?;
            if regions.insert(name.clone(), region).is_some() {
                return Err(NavMeshStreamStateError::DuplicateRegion(name));
            }
        }
        self.regions = regions;
        self.loaded_from_assets.clear();
        self.missing_assets.clear();
        self.revision = state.revision;
        Ok(())
    }

    fn load_region_tiles(
        &mut self,
        mesh: &mut TiledNavMesh,
        asset_dir: &Path,
        region: NavMeshStreamRegion,
    ) -> NavMeshStreamReport {
        let mut report = NavMeshStreamReport::default();
        for coord in region_tiles(mesh, region) {
            if mesh.tiles.contains_key(&coord) {
                self.missing_assets.remove(&coord);
                continue;
            }
            let path = nav_tile_asset_path(asset_dir, coord);
            match std::fs::read_to_string(&path) {
                Ok(source) => match mesh.load_tile_asset(&source) {
                    Ok(loaded) => {
                        self.loaded_from_assets.insert(loaded);
                        self.missing_assets.remove(&loaded);
                        report.loaded_tiles.push(loaded);
                    }
                    Err(error) => report.failed_tiles.push((coord, error.to_string())),
                },
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    self.missing_assets.insert(coord);
                    report.missing_tiles.push(coord);
                }
                Err(error) => report.failed_tiles.push((coord, error.to_string())),
            }
        }
        report.revision = self.revision;
        report
    }
}

pub fn nav_tile_asset_path(asset_dir: &Path, coord: NavTileCoord) -> std::path::PathBuf {
    asset_dir.join(format!(
        "tile_{}_{}_{}.rnav.json",
        coord.layer, coord.x, coord.z
    ))
}

fn validate_stream_region(
    region_id: &str,
    region: NavMeshStreamRegion,
) -> Result<(), NavMeshStreamStateError> {
    if region_id.trim().is_empty() || !region.min.is_finite() || !region.max.is_finite() {
        return Err(NavMeshStreamStateError::InvalidRegion(region_id.to_owned()));
    }
    Ok(())
}

fn region_tiles(mesh: &TiledNavMesh, region: NavMeshStreamRegion) -> Vec<NavTileCoord> {
    let min_cell = mesh.config.world_to_cell(Vec3::new(
        region.min.x.min(region.max.x),
        0.0,
        region.min.z.min(region.max.z),
    ));
    let max_cell = mesh.config.world_to_cell(Vec3::new(
        region.min.x.max(region.max.x),
        0.0,
        region.min.z.max(region.max.z),
    ));
    let a = mesh.config.tile_for_cell(min_cell);
    let b = mesh.config.tile_for_cell(max_cell);
    let mut coords = Vec::new();
    for z in a.z.min(b.z)..=a.z.max(b.z) {
        for x in a.x.min(b.x)..=a.x.max(b.x) {
            coords.push(NavTileCoord {
                x,
                z,
                layer: region.layer,
            });
        }
    }
    coords
}

mod tile_map_serde {
    use super::{NavTile, NavTileCoord};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S>(
        tiles: &BTreeMap<NavTileCoord, NavTile>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        tiles.values().collect::<Vec<_>>().serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<BTreeMap<NavTileCoord, NavTile>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let tiles = Vec::<NavTile>::deserialize(deserializer)?;
        Ok(tiles.into_iter().map(|tile| (tile.coord, tile)).collect())
    }
}

impl TiledNavMesh {
    pub fn new(config: TiledNavMeshConfig) -> Self {
        let config = config.normalized();
        Self {
            config,
            tiles: BTreeMap::new(),
            links: Vec::new(),
            area_costs: BTreeMap::from([(0, 1.0)]),
            dirty_tiles: BTreeSet::new(),
            next_revision: 1,
            stream_bridge: NavMeshRegionStreamBridge::default(),
        }
    }

    pub fn revision(&self) -> u64 {
        self.next_revision.saturating_sub(1)
    }
    pub fn dirty_tile_count(&self) -> usize {
        self.dirty_tiles.len()
    }

    pub fn is_tile_dirty(&self, coord: NavTileCoord) -> bool {
        self.dirty_tiles.contains(&coord)
    }

    /// Serializes one loaded tile as an independently streamable versioned JSON asset.
    pub fn serialize_tile(&self, coord: NavTileCoord) -> Result<String, NavTileAssetError> {
        let tile = self
            .tiles
            .get(&coord)
            .ok_or(NavTileAssetError::TileNotLoaded(coord))?;
        serde_json::to_string(&NavTileAsset {
            format_version: 1,
            config: self.config,
            tile: tile.clone(),
        })
        .map_err(|error| NavTileAssetError::InvalidJson(error.to_string()))
    }

    /// Loads a tile asset after checking format, coordinate system and exact cell shape.
    /// Replaces a currently loaded copy of the same coordinate, as a streaming refresh should.
    pub fn load_tile_asset(&mut self, source: &str) -> Result<NavTileCoord, NavTileAssetError> {
        let asset: NavTileAsset = serde_json::from_str(source)
            .map_err(|error| NavTileAssetError::InvalidJson(error.to_string()))?;
        if asset.format_version != 1 {
            return Err(NavTileAssetError::UnsupportedVersion(asset.format_version));
        }
        if asset.config != self.config {
            return Err(NavTileAssetError::ConfigMismatch);
        }
        if asset.tile.coord.x.unsigned_abs() > i32::MAX as u32
            || asset.tile.coord.z.unsigned_abs() > i32::MAX as u32
        {
            return Err(NavTileAssetError::InvalidCoordinate);
        }
        let expected = usize::from(self.config.cells_per_tile).pow(2);
        if asset.tile.cells.len() != expected {
            return Err(NavTileAssetError::InvalidCellCount {
                expected,
                actual: asset.tile.cells.len(),
            });
        }
        if let Some((index, _)) = asset.tile.cells.iter().enumerate().find(|(_, cell)| {
            !cell.height_m.is_finite()
                || !cell.traversal_cost.is_finite()
                || cell.traversal_cost <= 0.0
        }) {
            return Err(NavTileAssetError::InvalidCell { index });
        }
        let coord = asset.tile.coord;
        self.next_revision = self
            .next_revision
            .max(asset.tile.revision.saturating_add(1));
        self.tiles.insert(coord, asset.tile);
        self.dirty_tiles.remove(&coord);
        Ok(coord)
    }

    /// Unloads one tile from memory. Paths crossing it will explicitly report a missing tile.
    pub fn unload_tile(&mut self, coord: NavTileCoord) -> bool {
        self.dirty_tiles.remove(&coord);
        self.tiles.remove(&coord).is_some()
    }

    /// Loads empty walkable tiles covering a world-space rectangle on one floor layer.
    /// Existing tiles keep their data and revision.
    pub fn ensure_region(&mut self, min: Vec3, max: Vec3, layer: i16) -> usize {
        let min_cell = self.config.world_to_cell(Vec3::new(
            min.x,
            layer as f32 * self.config.layer_height_m,
            min.z,
        ));
        let max_cell = self.config.world_to_cell(Vec3::new(
            max.x,
            layer as f32 * self.config.layer_height_m,
            max.z,
        ));
        let min_tile = self.config.tile_for_cell(min_cell);
        let max_tile = self.config.tile_for_cell(max_cell);
        let mut added = 0;
        for z in min_tile.z.min(max_tile.z)..=min_tile.z.max(max_tile.z) {
            for x in min_tile.x.min(max_tile.x)..=min_tile.x.max(max_tile.x) {
                let key = NavTileCoord { x, z, layer };
                if let std::collections::btree_map::Entry::Vacant(entry) = self.tiles.entry(key) {
                    let n = usize::from(self.config.cells_per_tile);
                    let y = layer as f32 * self.config.layer_height_m;
                    entry.insert(NavTile {
                        coord: key,
                        cells: vec![NavCell::walkable(y); n * n],
                        revision: 0,
                    });
                    self.dirty_tiles.insert(key);
                    added += 1;
                }
            }
        }
        added
    }

    pub fn insert_tile(&mut self, tile: NavTile) {
        let expected = usize::from(self.config.cells_per_tile).pow(2);
        let mut tile = tile;
        tile.cells.truncate(expected);
        tile.cells.resize(
            expected,
            NavCell {
                walkable: false,
                area_id: 0,
                traversal_cost: 1.0,
                height_m: tile.coord.layer as f32 * self.config.layer_height_m,
            },
        );
        self.tiles.insert(tile.coord, tile);
    }

    pub fn mark_tile_dirty(&mut self, coord: NavTileCoord) -> bool {
        if self.tiles.contains_key(&coord) {
            self.dirty_tiles.insert(coord);
            true
        } else {
            false
        }
    }

    /// Marks just tiles intersecting an axis-aligned world-space bounds dirty.
    pub fn mark_dirty_bounds(&mut self, min: Vec3, max: Vec3, layer: i16) -> usize {
        let a = self.config.world_to_cell(Vec3::new(
            min.x,
            layer as f32 * self.config.layer_height_m,
            min.z,
        ));
        let b = self.config.world_to_cell(Vec3::new(
            max.x,
            layer as f32 * self.config.layer_height_m,
            max.z,
        ));
        let ta = self.config.tile_for_cell(a);
        let tb = self.config.tile_for_cell(b);
        let mut marked = 0;
        for z in ta.z.min(tb.z)..=ta.z.max(tb.z) {
            for x in ta.x.min(tb.x)..=ta.x.max(tb.x) {
                if self.mark_tile_dirty(NavTileCoord { x, z, layer }) {
                    marked += 1;
                }
            }
        }
        marked
    }

    pub fn set_area_cost(&mut self, area_id: u16, cost: f32) -> bool {
        if !cost.is_finite() || cost <= 0.0 {
            return false;
        }
        self.area_costs.insert(area_id, cost);
        true
    }

    pub fn set_cell(&mut self, coord: NavCellCoord, mut cell: NavCell) -> bool {
        let tile_coord = self.config.tile_for_cell(coord);
        let Some(tile) = self.tiles.get_mut(&tile_coord) else {
            return false;
        };
        if !cell.traversal_cost.is_finite() || cell.traversal_cost <= 0.0 {
            cell.traversal_cost = 1.0;
        }
        if !cell.height_m.is_finite() {
            cell.height_m = coord.layer as f32 * self.config.layer_height_m;
        }
        let idx = self.config.local_index(coord);
        let Some(slot) = tile.cells.get_mut(idx) else {
            return false;
        };
        *slot = cell;
        tile.revision = self.next_revision;
        self.next_revision = self.next_revision.saturating_add(1);
        true
    }

    pub fn cell(&self, coord: NavCellCoord) -> Option<NavCell> {
        let tile = self.tiles.get(&self.config.tile_for_cell(coord))?;
        tile.cells.get(self.config.local_index(coord)).copied()
    }

    pub fn add_link(&mut self, link: OffMeshLink) -> Result<(), &'static str> {
        if link.id == 0
            || !link.start.is_finite()
            || !link.end.is_finite()
            || !link.cost.is_finite()
            || link.cost <= 0.0
        {
            return Err(
                "off-mesh link requires nonzero id, finite endpoints, and positive finite cost",
            );
        }
        if self.links.iter().any(|existing| existing.id == link.id) {
            return Err("off-mesh link id already exists");
        }
        self.links.push(link);
        self.links.sort_by_key(|item| item.id);
        Ok(())
    }

    pub fn remove_link(&mut self, id: u64) -> bool {
        let old_len = self.links.len();
        self.links.retain(|link| link.id != id);
        self.links.len() != old_len
    }

    /// Rebuilds only dirty tiles from explicit nav obstacles. Rotation-safe world AABBs are
    /// represented by callers through their already-expanded `half_extents`.
    pub fn rebuild_dirty(&mut self, obstacles: &[NavObstacle]) -> usize {
        let dirty = std::mem::take(&mut self.dirty_tiles);
        let n = usize::from(self.config.cells_per_tile);
        let mut rebuilt = 0;
        for key in dirty {
            let Some(tile) = self.tiles.get_mut(&key) else {
                continue;
            };
            tile.cells.resize(
                n * n,
                NavCell {
                    walkable: false,
                    area_id: 0,
                    traversal_cost: 1.0,
                    height_m: key.layer as f32 * self.config.layer_height_m,
                },
            );
            tile.cells.truncate(n * n);
            let layer_y = key.layer as f32 * self.config.layer_height_m;
            for local_z in 0..n {
                for local_x in 0..n {
                    let global = NavCellCoord {
                        x: key.x * n as i32 + local_x as i32,
                        z: key.z * n as i32 + local_z as i32,
                        layer: key.layer,
                    };
                    let idx = local_z * n + local_x;
                    let mut cell = tile.cells[idx];
                    cell.walkable = true;
                    cell.height_m = if cell.height_m.is_finite() {
                        cell.height_m
                    } else {
                        layer_y
                    };
                    let point = self.config.cell_center(global, cell.height_m);
                    for obstacle in obstacles.iter().filter(|item| item.enabled) {
                        let ext = obstacle.half_extents.abs()
                            + Vec3::new(
                                self.config.agent_radius_m,
                                0.0,
                                self.config.agent_radius_m,
                            );
                        if (point.x - obstacle.center.x).abs() <= ext.x
                            && (point.z - obstacle.center.z).abs() <= ext.z
                            && point.y <= obstacle.center.y + obstacle.half_extents.y
                            && point.y + self.config.agent_height_m
                                >= obstacle.center.y - obstacle.half_extents.y
                        {
                            cell.walkable = false;
                            break;
                        }
                    }
                    tile.cells[idx] = cell;
                }
            }
            tile.revision = self.next_revision;
            self.next_revision = self.next_revision.saturating_add(1);
            rebuilt += 1;
        }
        rebuilt
    }

    /// Marks and bakes the region containing `world_bounds` against entities explicitly tagged
    /// `NavObstacle` or `Obstacle`. The caller controls the region to avoid whole-map rebakes.
    pub fn rebuild_region_from_world(
        &mut self,
        world: &World,
        min: Vec3,
        max: Vec3,
        layer: i16,
    ) -> usize {
        self.ensure_region(min, max, layer);
        self.mark_dirty_bounds(min, max, layer);
        let obstacles: Vec<_> = world
            .entities
            .values()
            .filter(|entity| {
                entity.active
                    && (entity.tags.contains("NavObstacle") || entity.tags.contains("Obstacle"))
            })
            .map(|entity| {
                let rotation = entity.transform.rotation;
                let scale = entity.transform.scale.abs() * 0.5;
                // Project the rotated local X/Z box into a conservative world-aligned X/Z AABB.
                let axis_x = rotation * Vec3::X;
                let axis_y = rotation * Vec3::Y;
                let axis_z = rotation * Vec3::Z;
                let half = Vec3::new(
                    axis_x.x.abs() * scale.x + axis_y.x.abs() * scale.y + axis_z.x.abs() * scale.z,
                    axis_x.y.abs() * scale.x + axis_y.y.abs() * scale.y + axis_z.y.abs() * scale.z,
                    axis_x.z.abs() * scale.x + axis_y.z.abs() * scale.y + axis_z.z.abs() * scale.z,
                );
                NavObstacle {
                    center: entity.transform.position,
                    half_extents: half,
                    enabled: true,
                }
            })
            .collect();
        self.rebuild_dirty(&obstacles)
    }

    /// Rasterizes walkable surfaces from the indexed triangle meshes assigned to active world
    /// entities, then carves tagged world-space obstacle boxes from the baked cells. This is a
    /// deterministic CPU raster baker for the engine's current static mesh representation; it
    /// does not perform voxelization, agent-height clearance, or mesh simplification.
    pub fn rebuild_region_from_geometry(
        &mut self,
        world: &World,
        meshes: &engine_core::asset_registry::AssetRegistry,
        min: Vec3,
        max: Vec3,
        layer: i16,
        max_slope_degrees: f32,
    ) -> usize {
        if !min.is_finite() || !max.is_finite() {
            return 0;
        }
        let (min, max) = (min.min(max), min.max(max));
        // Keep full-tile coverage; cell filtering below clips writes to the requested bounds.
        let layer_y = f32::from(layer) * self.config.layer_height_m;
        let min_cell = self.config.world_to_cell(Vec3::new(min.x, layer_y, min.z));
        let max_cell = self.config.world_to_cell(Vec3::new(max.x, layer_y, max.z));
        let min_tile = self.config.tile_for_cell(min_cell);
        let max_tile = self.config.tile_for_cell(max_cell);
        let mut keys = Vec::new();
        for z in min_tile.z.min(max_tile.z)..=min_tile.z.max(max_tile.z) {
            for x in min_tile.x.min(max_tile.x)..=min_tile.x.max(max_tile.x) {
                let coord = NavTileCoord { x, z, layer };
                let n = usize::from(self.config.cells_per_tile);
                self.tiles.entry(coord).or_insert_with(|| NavTile {
                    coord,
                    cells: vec![
                        NavCell {
                            walkable: false,
                            area_id: 0,
                            traversal_cost: 1.0,
                            height_m: layer_y
                        };
                        n * n
                    ],
                    revision: 0,
                });
                self.dirty_tiles.remove(&coord);
                keys.push(coord);
            }
        }

        let n = i32::from(self.config.cells_per_tile);
        for coord in &keys {
            if let Some(tile) = self.tiles.get_mut(coord) {
                for cell in &mut tile.cells {
                    *cell = NavCell {
                        walkable: false,
                        area_id: 0,
                        traversal_cost: 1.0,
                        height_m: layer_y,
                    };
                }
            }
        }

        let max_slope_cos = max_slope_degrees.clamp(0.0, 89.0).to_radians().cos();
        let cells_per_tile = usize::from(self.config.cells_per_tile);
        for entity in world.entities.values().filter(|entity| entity.active) {
            let Some(mesh_name) = &entity.mesh else {
                continue;
            };
            let Some(mesh) = meshes.peek_mesh_by_name(mesh_name) else {
                continue;
            };
            if mesh.indices.len() < 3 {
                continue;
            }
            let transform = entity.transform.matrix();
            for triangle in mesh.indices.chunks_exact(3) {
                let Some((&ia, &ib, &ic)) = triangle
                    .first()
                    .zip(triangle.get(1))
                    .zip(triangle.get(2))
                    .map(|((a, b), c)| (a, b, c))
                else {
                    continue;
                };
                let (Some(a), Some(b), Some(c)) = (
                    mesh.vertices.get(ia as usize),
                    mesh.vertices.get(ib as usize),
                    mesh.vertices.get(ic as usize),
                ) else {
                    continue;
                };
                let a = transform.transform_point3(Vec3::from_array(a.position));
                let b = transform.transform_point3(Vec3::from_array(b.position));
                let c = transform.transform_point3(Vec3::from_array(c.position));
                let normal = (b - a).cross(c - a).normalize_or_zero();
                if normal.length_squared() < 0.5 || normal.y < max_slope_cos {
                    continue;
                }
                let tri_layer = (a.y + b.y + c.y) / 3.0 / self.config.layer_height_m;
                if tri_layer.round() as i16 != layer {
                    continue;
                }
                let x_min = a.x.min(b.x).min(c.x).max(min.x);
                let x_max = a.x.max(b.x).max(c.x).min(max.x);
                let z_min = a.z.min(b.z).min(c.z).max(min.z);
                let z_max = a.z.max(b.z).max(c.z).min(max.z);
                if x_min > x_max || z_min > z_max {
                    continue;
                }
                let cell_min = self.config.world_to_cell(Vec3::new(x_min, layer_y, z_min));
                let cell_max = self.config.world_to_cell(Vec3::new(x_max, layer_y, z_max));
                let denominator = (b.z - c.z) * (a.x - c.x) + (c.x - b.x) * (a.z - c.z);
                if denominator.abs() < 1e-8 {
                    continue;
                }
                for z in cell_min.z..=cell_max.z {
                    for x in cell_min.x..=cell_max.x {
                        let coord = NavCellCoord { x, z, layer };
                        let tile_coord = self.config.tile_for_cell(coord);
                        if !self.tiles.contains_key(&tile_coord) {
                            continue;
                        }
                        let point = self.config.cell_center(coord, layer_y);
                        let u = ((b.z - c.z) * (point.x - c.x) + (c.x - b.x) * (point.z - c.z))
                            / denominator;
                        let v = ((c.z - a.z) * (point.x - c.x) + (a.x - c.x) * (point.z - c.z))
                            / denominator;
                        let w = 1.0 - u - v;
                        if u < -1e-5 || v < -1e-5 || w < -1e-5 {
                            continue;
                        }
                        let y = u * a.y + v * b.y + w * c.y;
                        let tile = self.tiles.get_mut(&tile_coord).expect("tile ensured above");
                        let idx = self.config.local_index(coord);
                        let cell = &mut tile.cells[idx];
                        if !cell.walkable || y > cell.height_m {
                            *cell = NavCell::walkable(y);
                        }
                    }
                }
            }
        }

        let obstacles: Vec<NavObstacle> = world
            .entities
            .values()
            .filter(|entity| {
                entity.active
                    && (entity.tags.contains("NavObstacle") || entity.tags.contains("Obstacle"))
            })
            .map(|entity| {
                let rotation = entity.transform.rotation;
                let scale = entity.transform.scale.abs() * 0.5;
                let axis_x = rotation * Vec3::X;
                let axis_y = rotation * Vec3::Y;
                let axis_z = rotation * Vec3::Z;
                let half = Vec3::new(
                    axis_x.x.abs() * scale.x + axis_y.x.abs() * scale.y + axis_z.x.abs() * scale.z,
                    axis_x.y.abs() * scale.x + axis_y.y.abs() * scale.y + axis_z.y.abs() * scale.z,
                    axis_x.z.abs() * scale.x + axis_y.z.abs() * scale.y + axis_z.z.abs() * scale.z,
                );
                NavObstacle {
                    center: entity.transform.position,
                    half_extents: half,
                    enabled: true,
                }
            })
            .collect();
        for coord in &keys {
            let Some(tile) = self.tiles.get_mut(coord) else {
                continue;
            };
            for local_z in 0..cells_per_tile {
                for local_x in 0..cells_per_tile {
                    let cell = &mut tile.cells[local_z * cells_per_tile + local_x];
                    let global = NavCellCoord {
                        x: coord.x * n + local_x as i32,
                        z: coord.z * n + local_z as i32,
                        layer,
                    };
                    let point = self.config.cell_center(global, cell.height_m);
                    if point.x < min.x || point.x > max.x || point.z < min.z || point.z > max.z {
                        continue;
                    }
                    for obstacle in obstacles.iter().filter(|obstacle| obstacle.enabled) {
                        let ext = obstacle.half_extents.abs()
                            + Vec3::new(
                                self.config.agent_radius_m,
                                0.0,
                                self.config.agent_radius_m,
                            );
                        if (point.x - obstacle.center.x).abs() <= ext.x
                            && (point.z - obstacle.center.z).abs() <= ext.z
                            && point.y <= obstacle.center.y + obstacle.half_extents.y
                            && point.y + self.config.agent_height_m
                                >= obstacle.center.y - obstacle.half_extents.y
                        {
                            cell.walkable = false;
                            break;
                        }
                    }
                }
            }
            tile.revision = self.next_revision;
            self.next_revision = self.next_revision.saturating_add(1);
        }
        keys.len()
    }

    pub fn find_path(&self, start: Vec3, goal: Vec3) -> Result<NavPath, NavPathFailure> {
        if !start.is_finite() || !goal.is_finite() {
            return Err(NavPathFailure::InvalidPosition);
        }
        let start_cell = self.config.world_to_cell(start);
        let goal_cell = self.config.world_to_cell(goal);
        let start_tile = self.config.tile_for_cell(start_cell);
        let goal_tile = self.config.tile_for_cell(goal_cell);
        if !self.tiles.contains_key(&start_tile) {
            return Err(NavPathFailure::StartTileNotLoaded);
        }
        if !self.tiles.contains_key(&goal_tile) {
            return Err(NavPathFailure::GoalTileNotLoaded);
        }
        if !self.cell(start_cell).is_some_and(|cell| cell.walkable) {
            return Err(NavPathFailure::StartBlocked);
        }
        if !self.cell(goal_cell).is_some_and(|cell| cell.walkable) {
            return Err(NavPathFailure::GoalBlocked);
        }

        let tile_corridor = self
            .find_tile_route(start_tile, goal_tile)
            .ok_or(NavPathFailure::NoTileRoute)?;
        let corridor: HashSet<_> = tile_corridor.iter().copied().collect();
        let links_by_cell = self.link_adjacency();
        let mut open = BinaryHeap::new();
        let mut came_from: HashMap<NavCellCoord, (NavCellCoord, Option<(u64, OffMeshLinkKind)>)> =
            HashMap::new();
        let mut g: HashMap<NavCellCoord, f32> = HashMap::from([(start_cell, 0.0)]);
        let min_cost = if self.links.iter().any(|link| link.enabled) {
            0.0
        } else {
            self.minimum_step_cost()
        };
        open.push(CellQueueNode {
            f: heuristic(start_cell, goal_cell, min_cost),
            coord: start_cell,
        });
        let dirs = [
            (1, 0),
            (0, 1),
            (-1, 0),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ];
        while let Some(CellQueueNode { coord, .. }) = open.pop() {
            if coord == goal_cell {
                let mut rev = vec![(coord, None)];
                let mut at = coord;
                while let Some(&(parent, link)) = came_from.get(&at) {
                    if let Some(last) = rev.last_mut() {
                        last.1 = link;
                    }
                    rev.push((parent, None));
                    at = parent;
                }
                rev.reverse();
                let waypoints = rev
                    .iter()
                    .enumerate()
                    .map(|(index, (cell, via_link))| {
                        let nav_cell = self.cell(*cell).unwrap();
                        let link_position = via_link.and_then(|(id, _)| {
                            let previous = index
                                .checked_sub(1)
                                .and_then(|i| rev.get(i))
                                .map(|item| item.0)?;
                            let link = self.links.iter().find(|link| link.id == id)?;
                            let previous_cell = self.config.world_to_cell(link.start);
                            Some(if previous == previous_cell {
                                link.end
                            } else {
                                link.start
                            })
                        });
                        NavWaypoint {
                            position: link_position.unwrap_or_else(|| {
                                self.config.cell_center(*cell, nav_cell.height_m)
                            }),
                            via_link: *via_link,
                        }
                    })
                    .collect();
                return Ok(NavPath {
                    waypoints,
                    tile_corridor,
                    total_cost: *g.get(&goal_cell).unwrap_or(&0.0),
                    mesh_revision: self.revision(),
                });
            }
            let curr_g = *g.get(&coord).unwrap_or(&f32::INFINITY);
            for (dx, dz) in dirs {
                let next = NavCellCoord {
                    x: coord.x + dx,
                    z: coord.z + dz,
                    layer: coord.layer,
                };
                let next_tile = self.config.tile_for_cell(next);
                if !corridor.contains(&next_tile) || !self.tiles.contains_key(&next_tile) {
                    continue;
                }
                let Some(next_cell) = self.cell(next).filter(|cell| cell.walkable) else {
                    continue;
                };
                if dx != 0 && dz != 0 {
                    let side_a = NavCellCoord {
                        x: coord.x + dx,
                        z: coord.z,
                        layer: coord.layer,
                    };
                    let side_b = NavCellCoord {
                        x: coord.x,
                        z: coord.z + dz,
                        layer: coord.layer,
                    };
                    if !self.cell(side_a).is_some_and(|cell| cell.walkable)
                        || !self.cell(side_b).is_some_and(|cell| cell.walkable)
                    {
                        continue;
                    }
                }
                self.relax_cell(
                    coord,
                    next,
                    None,
                    curr_g,
                    next_cell,
                    if dx != 0 && dz != 0 {
                        std::f32::consts::SQRT_2
                    } else {
                        1.0
                    },
                    goal_cell,
                    min_cost,
                    &mut g,
                    &mut came_from,
                    &mut open,
                );
            }
            if let Some(links) = links_by_cell.get(&coord) {
                for &(link_id, kind, next, cost) in links {
                    let next_tile = self.config.tile_for_cell(next);
                    if !corridor.contains(&next_tile) {
                        continue;
                    }
                    let Some(next_cell) = self.cell(next).filter(|cell| cell.walkable) else {
                        continue;
                    };
                    self.relax_cell(
                        coord,
                        next,
                        Some((link_id, kind)),
                        curr_g,
                        next_cell,
                        cost,
                        goal_cell,
                        min_cost,
                        &mut g,
                        &mut came_from,
                        &mut open,
                    );
                }
            }
        }
        Err(NavPathFailure::NoCellPath)
    }

    fn relax_cell(
        &self,
        from: NavCellCoord,
        to: NavCellCoord,
        link: Option<(u64, OffMeshLinkKind)>,
        from_g: f32,
        cell: NavCell,
        distance_cost: f32,
        goal: NavCellCoord,
        min_cost: f32,
        g: &mut HashMap<NavCellCoord, f32>,
        came: &mut HashMap<NavCellCoord, (NavCellCoord, Option<(u64, OffMeshLinkKind)>)>,
        open: &mut BinaryHeap<CellQueueNode>,
    ) {
        let area_cost = self
            .area_costs
            .get(&cell.area_id)
            .copied()
            .unwrap_or(1.0)
            .max(0.01);
        let step = distance_cost
            * area_cost
            * if cell.traversal_cost.is_finite() {
                cell.traversal_cost.max(0.01)
            } else {
                1.0
            };
        let tentative = from_g + step;
        if tentative < *g.get(&to).unwrap_or(&f32::INFINITY) {
            came.insert(to, (from, link));
            g.insert(to, tentative);
            open.push(CellQueueNode {
                f: (tentative * 1000.0) as i64 + heuristic(to, goal, min_cost),
                coord: to,
            });
        }
    }

    fn minimum_step_cost(&self) -> f32 {
        let area_min = self
            .area_costs
            .values()
            .copied()
            .chain(std::iter::once(1.0))
            .fold(f32::INFINITY, f32::min)
            .clamp(0.01, 1.0);
        let cell_min = self
            .tiles
            .values()
            .flat_map(|tile| tile.cells.iter())
            .filter(|cell| cell.walkable)
            .map(|cell| {
                if cell.traversal_cost.is_finite() {
                    cell.traversal_cost.max(0.01)
                } else {
                    1.0
                }
            })
            .fold(1.0_f32, f32::min);
        area_min * cell_min
    }

    fn link_adjacency(
        &self,
    ) -> HashMap<NavCellCoord, Vec<(u64, OffMeshLinkKind, NavCellCoord, f32)>> {
        let mut out: HashMap<_, Vec<_>> = HashMap::new();
        for link in self.links.iter().filter(|link| link.enabled) {
            let a = self.config.world_to_cell(link.start);
            let b = self.config.world_to_cell(link.end);
            out.entry(a)
                .or_default()
                .push((link.id, link.kind, b, link.cost));
            if link.bidirectional {
                out.entry(b)
                    .or_default()
                    .push((link.id, link.kind, a, link.cost));
            }
        }
        out
    }

    /// Coarse A* over neighboring tile portals. Cell-level A* then refines this route.
    fn find_tile_route(
        &self,
        start: NavTileCoord,
        goal: NavTileCoord,
    ) -> Option<Vec<NavTileCoord>> {
        #[derive(Clone, Copy, Eq, PartialEq)]
        struct TileQueue {
            f: i32,
            tile: NavTileCoord,
        }
        impl Ord for TileQueue {
            fn cmp(&self, other: &Self) -> Ordering {
                other
                    .f
                    .cmp(&self.f)
                    .then_with(|| self.tile.cmp(&other.tile))
            }
        }
        impl PartialOrd for TileQueue {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }
        let mut open = BinaryHeap::new();
        let mut g = HashMap::from([(start, 0_i32)]);
        let mut came = HashMap::new();
        let has_links = self.links.iter().any(|link| link.enabled);
        open.push(TileQueue {
            f: tile_heuristic(start, goal, has_links),
            tile: start,
        });
        while let Some(TileQueue { tile, .. }) = open.pop() {
            if tile == goal {
                let mut path = vec![tile];
                let mut at = tile;
                while let Some(prev) = came.get(&at).copied() {
                    path.push(prev);
                    at = prev;
                }
                path.reverse();
                return Some(path);
            }
            let curr_g = *g.get(&tile).unwrap_or(&i32::MAX);
            for next in self.neighbor_tiles(tile) {
                let next_g = curr_g + 10;
                if next_g < *g.get(&next).unwrap_or(&i32::MAX) {
                    came.insert(next, tile);
                    g.insert(next, next_g);
                    open.push(TileQueue {
                        f: next_g + tile_heuristic(next, goal, has_links),
                        tile: next,
                    });
                }
            }
            for link in self.links.iter().filter(|link| link.enabled) {
                let a = self
                    .config
                    .tile_for_cell(self.config.world_to_cell(link.start));
                let b = self
                    .config
                    .tile_for_cell(self.config.world_to_cell(link.end));
                let linked = if tile == a {
                    Some(b)
                } else if link.bidirectional && tile == b {
                    Some(a)
                } else {
                    None
                };
                if let Some(next) = linked.filter(|next| self.tiles.contains_key(next)) {
                    let next_g = curr_g + (link.cost * 10.0).ceil() as i32;
                    if next_g < *g.get(&next).unwrap_or(&i32::MAX) {
                        came.insert(next, tile);
                        g.insert(next, next_g);
                        open.push(TileQueue {
                            f: next_g + tile_heuristic(next, goal, has_links),
                            tile: next,
                        });
                    }
                }
            }
        }
        None
    }

    fn neighbor_tiles(&self, tile: NavTileCoord) -> Vec<NavTileCoord> {
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .filter_map(|(dx, dz)| {
                let next = NavTileCoord {
                    x: tile.x + dx,
                    z: tile.z + dz,
                    layer: tile.layer,
                };
                if !self.tiles.contains_key(&next)
                    || !self.has_portal_connection(tile, next, dx, dz)
                {
                    None
                } else {
                    Some(next)
                }
            })
            .collect()
    }

    fn has_portal_connection(
        &self,
        from: NavTileCoord,
        to: NavTileCoord,
        dx: i32,
        dz: i32,
    ) -> bool {
        let n = i32::from(self.config.cells_per_tile);
        (0..n).any(|i| {
            let (ax, az, bx, bz) = if dx != 0 {
                (
                    from.x * n + if dx > 0 { n - 1 } else { 0 },
                    from.z * n + i,
                    to.x * n + if dx > 0 { 0 } else { n - 1 },
                    to.z * n + i,
                )
            } else {
                (
                    from.x * n + i,
                    from.z * n + if dz > 0 { n - 1 } else { 0 },
                    to.x * n + i,
                    to.z * n + if dz > 0 { 0 } else { n - 1 },
                )
            };
            let a = NavCellCoord {
                x: ax,
                z: az,
                layer: from.layer,
            };
            let b = NavCellCoord {
                x: bx,
                z: bz,
                layer: to.layer,
            };
            self.cell(a).is_some_and(|c| c.walkable) && self.cell(b).is_some_and(|c| c.walkable)
        })
    }

    /// Applies a World Partition enter event through the owned bridge without exposing
    /// overlapping mutable borrows to callers.
    pub fn stream_enter_region(
        &mut self,
        asset_dir: &Path,
        region_id: impl Into<String>,
        region: NavMeshStreamRegion,
    ) -> Result<NavMeshStreamReport, NavMeshStreamStateError> {
        let mut bridge = std::mem::take(&mut self.stream_bridge);
        let result = bridge.enter_region(self, asset_dir, region_id, region);
        self.stream_bridge = bridge;
        result
    }

    pub fn stream_exit_region(&mut self, region_id: &str) -> NavMeshStreamReport {
        let mut bridge = std::mem::take(&mut self.stream_bridge);
        let report = bridge.exit_region(self, region_id);
        self.stream_bridge = bridge;
        report
    }

    pub fn reconcile_streamed_regions(&mut self, asset_dir: &Path) -> NavMeshStreamReport {
        let mut bridge = std::mem::take(&mut self.stream_bridge);
        let report = bridge.reconcile(self, asset_dir);
        self.stream_bridge = bridge;
        report
    }
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
struct CellQueueNode {
    f: i64,
    coord: NavCellCoord,
}
impl Ord for CellQueueNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .cmp(&self.f)
            .then_with(|| self.coord.cmp(&other.coord))
    }
}
impl PartialOrd for CellQueueNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
fn heuristic(a: NavCellCoord, b: NavCellCoord, min_step_cost: f32) -> i64 {
    let dx = (a.x - b.x).abs() as f32;
    let dz = (a.z - b.z).abs() as f32;
    (((dx + dz) + (std::f32::consts::SQRT_2 - 2.0) * dx.min(dz)) * min_step_cost * 1000.0) as i64
}
fn tile_heuristic(a: NavTileCoord, b: NavTileCoord, has_links: bool) -> i32 {
    if has_links {
        0
    } else {
        ((a.x - b.x).abs() + (a.z - b.z).abs()) * 10
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn small_mesh() -> TiledNavMesh {
        let mut mesh = TiledNavMesh::new(TiledNavMeshConfig {
            cells_per_tile: 4,
            cell_size_m: 1.0,
            ..Default::default()
        });
        mesh.ensure_region(Vec3::ZERO, Vec3::new(7.0, 0.0, 3.0), 0);
        mesh.rebuild_dirty(&[]);
        mesh
    }

    #[test]
    fn path_crosses_tiles_and_missing_endpoints_are_explicit() {
        let mesh = small_mesh();
        let path = mesh
            .find_path(Vec3::new(0.5, 0.0, 0.5), Vec3::new(7.5, 0.0, 0.5))
            .unwrap();
        assert!(path.waypoints.len() >= 8);
        assert_eq!(path.tile_corridor.len(), 2);
        assert_eq!(
            mesh.find_path(Vec3::new(-100.0, 0.0, 0.0), Vec3::ZERO),
            Err(NavPathFailure::StartTileNotLoaded)
        );
    }

    #[test]
    fn incremental_rebuild_only_changes_intersecting_tile_revision() {
        let mut mesh = small_mesh();
        let left = NavTileCoord {
            x: 0,
            z: 0,
            layer: 0,
        };
        let right = NavTileCoord {
            x: 1,
            z: 0,
            layer: 0,
        };
        let before_right = mesh.tiles[&right].revision;
        assert_eq!(
            mesh.mark_dirty_bounds(Vec3::new(1.0, 0.0, 1.0), Vec3::new(2.0, 0.0, 2.0), 0),
            1
        );
        assert_eq!(mesh.rebuild_dirty(&[]), 1);
        assert!(mesh.tiles[&left].revision > 0);
        assert_eq!(mesh.tiles[&right].revision, before_right);
    }

    #[test]
    fn area_costs_choose_detour_and_diagonal_cannot_cut_blocked_corner() {
        let mut mesh = small_mesh();
        for x in 1..7 {
            mesh.set_cell(
                NavCellCoord { x, z: 1, layer: 0 },
                NavCell {
                    walkable: true,
                    area_id: 2,
                    traversal_cost: 1.0,
                    height_m: 0.0,
                },
            );
        }
        mesh.set_area_cost(2, 20.0);
        let path = mesh
            .find_path(Vec3::new(0.5, 0.0, 1.5), Vec3::new(7.5, 0.0, 1.5))
            .unwrap();
        assert!(path
            .waypoints
            .iter()
            .any(|point| point.position.z < 1.0 || point.position.z > 2.0));
    }

    #[test]
    fn diagonal_path_does_not_cut_a_blocked_corner() {
        let mut mesh = small_mesh();
        for coord in [
            NavCellCoord {
                x: 1,
                z: 0,
                layer: 0,
            },
            NavCellCoord {
                x: 0,
                z: 1,
                layer: 0,
            },
        ] {
            mesh.set_cell(
                coord,
                NavCell {
                    walkable: false,
                    area_id: 0,
                    traversal_cost: 1.0,
                    height_m: 0.0,
                },
            );
        }
        assert_eq!(
            mesh.find_path(Vec3::new(0.5, 0.0, 0.5), Vec3::new(1.5, 0.0, 1.5)),
            Err(NavPathFailure::NoCellPath)
        );
    }

    #[test]
    fn bidirectional_link_connects_vertical_floors_and_carries_metadata() {
        let mut mesh = small_mesh();
        mesh.ensure_region(Vec3::ZERO, Vec3::new(3.0, 3.0, 3.0), 1);
        mesh.rebuild_dirty(&[]);
        mesh.add_link(OffMeshLink {
            id: 8,
            start: Vec3::new(1.5, 0.0, 1.5),
            end: Vec3::new(1.5, 3.0, 1.5),
            kind: OffMeshLinkKind::Elevator,
            cost: 0.5,
            bidirectional: true,
            enabled: true,
        })
        .unwrap();
        let path = mesh
            .find_path(Vec3::new(1.5, 0.0, 1.5), Vec3::new(1.5, 3.0, 1.5))
            .unwrap();
        assert_eq!(path.waypoints.len(), 2);
        assert_eq!(
            path.waypoints[1].via_link,
            Some((8, OffMeshLinkKind::Elevator))
        );
    }

    #[test]
    fn invalid_costs_and_duplicate_link_ids_are_rejected() {
        let mut mesh = small_mesh();
        assert!(!mesh.set_area_cost(2, f32::NAN));
        let link = OffMeshLink {
            id: 1,
            start: Vec3::ZERO,
            end: Vec3::X,
            kind: OffMeshLinkKind::Door,
            cost: 1.0,
            bidirectional: false,
            enabled: true,
        };
        assert!(mesh.add_link(link.clone()).is_ok());
        assert!(mesh.add_link(link).is_err());
        assert_eq!(
            mesh.find_path(Vec3::splat(f32::NAN), Vec3::ZERO),
            Err(NavPathFailure::InvalidPosition)
        );
    }

    #[test]
    fn mesh_serializes_with_tiles_costs_links_and_revisions() {
        let mut mesh = small_mesh();
        mesh.set_area_cost(3, 4.0);
        mesh.add_link(OffMeshLink {
            id: 21,
            start: Vec3::new(1.0, 0.0, 1.0),
            end: Vec3::new(1.0, 3.0, 1.0),
            kind: OffMeshLinkKind::Elevator,
            cost: 0.8,
            bidirectional: true,
            enabled: false,
        })
        .unwrap();
        let json = serde_json::to_string(&mesh).unwrap();
        let restored: TiledNavMesh = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.tiles.len(), mesh.tiles.len());
        assert_eq!(restored.area_costs.get(&3), Some(&4.0));
        assert_eq!(restored.links, mesh.links);
        assert_eq!(restored.revision(), mesh.revision());
    }

    #[test]
    fn individual_tile_stream_roundtrip_is_versioned_and_config_checked() {
        let mut source = TiledNavMesh::new(TiledNavMeshConfig::default());
        let coord = NavTileCoord {
            x: 0,
            z: 0,
            layer: 0,
        };
        source.ensure_region(Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0), 0);
        source.set_cell(
            NavCellCoord {
                x: 0,
                z: 0,
                layer: 0,
            },
            NavCell {
                area_id: 7,
                ..NavCell::walkable(0.0)
            },
        );
        let asset = source.serialize_tile(coord).unwrap();

        let mut streamed = TiledNavMesh::new(TiledNavMeshConfig::default());
        assert_eq!(streamed.load_tile_asset(&asset), Ok(coord));
        assert_eq!(
            streamed
                .cell(NavCellCoord {
                    x: 0,
                    z: 0,
                    layer: 0
                })
                .unwrap()
                .area_id,
            7
        );
        assert!(streamed
            .find_path(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.75, 0.0, 0.75))
            .is_ok());
        assert!(streamed.unload_tile(coord));
        assert_eq!(
            streamed.find_path(Vec3::new(0.25, 0.0, 0.25), Vec3::new(0.75, 0.0, 0.75)),
            Err(NavPathFailure::StartTileNotLoaded)
        );

        let mut mismatched = TiledNavMesh::new(TiledNavMeshConfig {
            cell_size_m: 0.75,
            ..Default::default()
        });
        assert_eq!(
            mismatched.load_tile_asset(&asset),
            Err(NavTileAssetError::ConfigMismatch)
        );
    }

    #[test]
    fn tile_stream_rejects_bad_schema_and_cell_count() {
        let mut mesh = TiledNavMesh::new(TiledNavMeshConfig::default());
        assert!(matches!(
            mesh.load_tile_asset("not json"),
            Err(NavTileAssetError::InvalidJson(_))
        ));
        let mut source = TiledNavMesh::new(TiledNavMeshConfig::default());
        source.ensure_region(Vec3::ZERO, Vec3::ZERO, 0);
        let mut asset: serde_json::Value = serde_json::from_str(
            &source
                .serialize_tile(NavTileCoord {
                    x: 0,
                    z: 0,
                    layer: 0,
                })
                .unwrap(),
        )
        .unwrap();
        asset["format_version"] = serde_json::json!(999);
        assert_eq!(
            mesh.load_tile_asset(&asset.to_string()),
            Err(NavTileAssetError::UnsupportedVersion(999))
        );
        asset["format_version"] = serde_json::json!(1);
        asset["tile"]["cells"] = serde_json::json!([]);
        assert!(matches!(
            mesh.load_tile_asset(&asset.to_string()),
            Err(NavTileAssetError::InvalidCellCount { .. })
        ));
    }

    #[test]
    fn geometry_baker_rasterizes_walkable_mesh_and_carves_tagged_obstacles() {
        use engine_core::mesh::{MeshData, Vertex};
        use engine_core::world::{Entity, World};

        let vertex = |x: f32, y: f32, z: f32| Vertex {
            position: [x, y, z],
            normal: [0.0, 1.0, 0.0],
            uv: [0.0; 2],
            color: [1.0; 4],
        };
        let floor = MeshData::new(
            "floor",
            vec![
                vertex(0.0, 0.0, 0.0),
                vertex(4.0, 0.0, 0.0),
                vertex(4.0, 0.0, 4.0),
                vertex(0.0, 0.0, 4.0),
            ],
            vec![0, 2, 1, 0, 3, 2],
        );
        let mut meshes = engine_core::asset_registry::AssetRegistry::default();
        meshes.register_mesh("floor", floor, true);
        let mut world = World::default();
        let mut floor_entity = Entity::new("walkable floor");
        floor_entity.mesh = Some("floor".into());
        world.spawn(floor_entity);
        let mut blocker = Entity::new("pillar");
        blocker.transform.position = Vec3::new(2.0, 0.5, 2.0);
        blocker.transform.scale = Vec3::splat(0.5);
        blocker.tags.insert("NavObstacle".into());
        world.spawn(blocker);

        let mut mesh = TiledNavMesh::new(TiledNavMeshConfig::default());
        assert_eq!(
            mesh.rebuild_region_from_geometry(
                &world,
                &meshes,
                Vec3::ZERO,
                Vec3::new(4.0, 0.0, 4.0),
                0,
                45.0
            ),
            1
        );
        assert_eq!(
            mesh.cell(NavCellCoord {
                x: 0,
                z: 0,
                layer: 0
            })
            .unwrap()
            .walkable,
            true
        );
        assert_eq!(
            mesh.cell(NavCellCoord {
                x: 4,
                z: 4,
                layer: 0
            })
            .unwrap()
            .walkable,
            false
        );
        assert_eq!(
            mesh.cell(NavCellCoord {
                x: 12,
                z: 12,
                layer: 0
            })
            .unwrap()
            .walkable,
            false
        );
    }

    #[test]
    fn region_stream_bridge_restores_state_loads_assets_and_unloads_after_last_owner() {
        let root = std::env::temp_dir().join(format!("navmesh-stream-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let coord = NavTileCoord {
            x: 0,
            z: 0,
            layer: 0,
        };
        let mut baked = TiledNavMesh::new(TiledNavMeshConfig {
            cells_per_tile: 4,
            cell_size_m: 1.0,
            ..Default::default()
        });
        baked.ensure_region(Vec3::ZERO, Vec3::new(3.0, 0.0, 3.0), 0);
        baked.rebuild_dirty(&[]);
        std::fs::write(
            nav_tile_asset_path(&root, coord),
            baked.serialize_tile(coord).unwrap(),
        )
        .unwrap();

        let region = NavMeshStreamRegion {
            min: Vec3::ZERO,
            max: Vec3::new(3.0, 0.0, 3.0),
            layer: 0,
        };
        let mut runtime = TiledNavMesh::new(baked.config);
        let first = runtime
            .stream_enter_region(&root, "chunk_0_0", region)
            .unwrap();
        assert_eq!(first.loaded_tiles, vec![coord]);
        assert!(runtime.tiles.contains_key(&coord));

        let state = runtime.stream_bridge.serialize_state().unwrap();
        let mut restored = TiledNavMesh::new(baked.config);
        restored.stream_bridge.restore_state(&state).unwrap();
        let rehydrated = restored.reconcile_streamed_regions(&root);
        assert_eq!(rehydrated.loaded_tiles, vec![coord]);
        assert!(restored
            .stream_exit_region("chunk_0_0")
            .unloaded_tiles
            .contains(&coord));
        assert!(!restored.tiles.contains_key(&coord));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn region_stream_bridge_reports_missing_assets_and_keeps_shared_tiles_loaded() {
        let root =
            std::env::temp_dir().join(format!("navmesh-stream-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut mesh = TiledNavMesh::new(TiledNavMeshConfig {
            cells_per_tile: 4,
            cell_size_m: 1.0,
            ..Default::default()
        });
        let left = NavMeshStreamRegion {
            min: Vec3::ZERO,
            max: Vec3::new(3.0, 0.0, 3.0),
            layer: 0,
        };
        let right = NavMeshStreamRegion {
            min: Vec3::new(1.0, 0.0, 1.0),
            max: Vec3::new(2.0, 0.0, 2.0),
            layer: 0,
        };
        let missing = mesh.stream_enter_region(&root, "left", left).unwrap();
        assert_eq!(
            missing.missing_tiles,
            vec![NavTileCoord {
                x: 0,
                z: 0,
                layer: 0
            }]
        );
        assert_eq!(
            mesh.find_path(Vec3::new(0.5, 0.0, 0.5), Vec3::new(1.5, 0.0, 1.5)),
            Err(NavPathFailure::StartTileNotLoaded)
        );

        let mut baked = TiledNavMesh::new(mesh.config);
        baked.ensure_region(Vec3::ZERO, Vec3::new(3.0, 0.0, 3.0), 0);
        baked.rebuild_dirty(&[]);
        let coord = NavTileCoord {
            x: 0,
            z: 0,
            layer: 0,
        };
        std::fs::write(
            nav_tile_asset_path(&root, coord),
            baked.serialize_tile(coord).unwrap(),
        )
        .unwrap();
        assert_eq!(
            mesh.stream_enter_region(&root, "left", left)
                .unwrap()
                .loaded_tiles,
            vec![coord]
        );
        mesh.stream_enter_region(&root, "right", right).unwrap();
        assert!(mesh.stream_exit_region("left").unloaded_tiles.is_empty());
        assert!(mesh.tiles.contains_key(&coord));
        assert_eq!(mesh.stream_exit_region("right").unloaded_tiles, vec![coord]);
        let state = mesh.stream_bridge.serialize_state().unwrap();
        let mut bridge = NavMeshRegionStreamBridge::default();
        assert!(bridge.restore_state(&state).is_ok());
        let _ = std::fs::remove_dir_all(root);
    }
}
