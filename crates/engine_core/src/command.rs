//! Universal Command System & Smart Dirty Change-Tracking Graph (`engine_core::command`).
//!
//! Covers Mandate §5, §18, §22, §23, §31:
//! - Single shared command pipeline usable by Editor, Blueprint, AI/MCP, and CLI
//! - Input validation (NaN/Inf guards, entity/batch safety budgets) & `dry_run` preview mode
//! - Compact per-entity `UndoDelta` records (eliminates full-`World` cloning on every edit!)
//! - Selective `DirtyFlags` propagation (`SceneChangeTracker`) so local edits only invalidate
//!   affected subsystems (Mesh, Bounds, Collision, NavMesh, LOD, Occlusion, Lighting, Acoustics, Streaming).

use crate::asset_registry::{AssetRegistry, ContentHash};
use crate::mesh::MeshData;
use crate::world::{Entity, EntityId, Transform, World};
use crate::EngineContext;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};

// ============================================================================
// 1. SMART DIRTY CHANGE-TRACKING GRAPH (§5)
// ============================================================================

/// Bitmask of subsystems that need selective incremental refresh after a scene mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DirtyFlags(pub u32);

impl DirtyFlags {
    pub const NONE: Self = Self(0);
    pub const VISUAL_MESH: Self = Self(1 << 0);
    pub const BOUNDS: Self = Self(1 << 1);
    pub const COLLISION: Self = Self(1 << 2);
    pub const NAVMESH: Self = Self(1 << 3);
    pub const LOD: Self = Self(1 << 4);
    pub const OCCLUSION: Self = Self(1 << 5);
    pub const MATERIAL_SLOTS: Self = Self(1 << 6);
    pub const DESTRUCTIBLE: Self = Self(1 << 7);
    pub const LIGHTING: Self = Self(1 << 8);
    pub const ACOUSTICS: Self = Self(1 << 9);
    pub const STREAMING: Self = Self(1 << 10);
    pub const EDITOR_PREVIEW: Self = Self(1 << 11);

    pub const GEOMETRY_ALL: Self = Self(
        Self::VISUAL_MESH.0
            | Self::BOUNDS.0
            | Self::COLLISION.0
            | Self::NAVMESH.0
            | Self::LOD.0
            | Self::OCCLUSION.0
            | Self::DESTRUCTIBLE.0
            | Self::ACOUSTICS.0
            | Self::STREAMING.0
            | Self::EDITOR_PREVIEW.0,
    );

    pub const TRANSFORM_ALL: Self = Self(
        Self::BOUNDS.0
            | Self::COLLISION.0
            | Self::NAVMESH.0
            | Self::OCCLUSION.0
            | Self::LIGHTING.0
            | Self::STREAMING.0
            | Self::EDITOR_PREVIEW.0,
    );

    pub const MATERIAL_ONLY: Self = Self(
        Self::MATERIAL_SLOTS.0 | Self::LIGHTING.0 | Self::ACOUSTICS.0 | Self::EDITOR_PREVIEW.0,
    );

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }
}

/// Tracks per-entity dirty flags so each engine subsystem drains ONLY changed entities.
#[derive(Debug, Default)]
pub struct SceneChangeTracker {
    dirty: HashMap<EntityId, DirtyFlags>,
    pub total_invalidations: u64,
}

impl SceneChangeTracker {
    pub fn mark(&mut self, id: EntityId, flags: DirtyFlags) {
        let entry = self.dirty.entry(id).or_insert(DirtyFlags::NONE);
        *entry = entry.union(flags);
        self.total_invalidations += 1;
    }

    pub fn pending_count(&self) -> usize {
        self.dirty.len()
    }

    pub fn flags_for(&self, id: EntityId) -> DirtyFlags {
        self.dirty.get(&id).copied().unwrap_or(DirtyFlags::NONE)
    }

    /// Drains only entities that have `flag` set, clearing that bit without touching other pending flags.
    pub fn drain_subsystem(&mut self, flag: DirtyFlags) -> Vec<EntityId> {
        let mut out = Vec::new();
        let mut empty_ids = Vec::new();
        for (&id, f) in &mut self.dirty {
            if f.contains(flag) {
                out.push(id);
                f.0 &= !flag.0;
                if f.0 == 0 {
                    empty_ids.push(id);
                }
            }
        }
        for id in empty_ids {
            self.dirty.remove(&id);
        }
        out
    }
}

// ============================================================================
// 2. UNIVERSAL ENGINE COMMANDS, VALIDATION & COMPACT UNDO DELTAS (§22–§23, §31)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandBudget {
    pub max_batch_size: usize,
    pub max_total_entities: usize,
    pub max_undo_entries: usize,
}

impl Default for CommandBudget {
    fn default() -> Self {
        Self {
            max_batch_size: 4096,
            max_total_entities: 500_000,
            max_undo_entries: 256,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EngineCommand {
    SpawnEntity {
        name: String,
        class_name: Option<String>,
        transform: Transform,
        mesh: Option<String>,
        material: Option<String>,
    },
    DeleteEntity {
        entity_id: EntityId,
    },
    SetTransform {
        entity_id: EntityId,
        transform: Transform,
    },
    AssignMesh {
        entity_id: EntityId,
        mesh_name: String,
    },
    AssignMaterial {
        entity_id: EntityId,
        material_name: String,
    },
    Batch(Vec<EngineCommand>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandReceipt {
    pub command_name: String,
    pub dry_run: bool,
    pub affected_entities: Vec<EntityId>,
    pub dirty_flags: DirtyFlags,
}

#[derive(Debug, Clone)]
pub enum UndoDelta {
    Despawn(EntityId),
    RestoreEntity(Entity),
    RestoreTransform {
        entity_id: EntityId,
        previous: Transform,
        next: Transform,
    },
    RestoreMesh {
        entity_id: EntityId,
        previous: Option<String>,
        next: Option<String>,
    },
    RestoreMaterial {
        entity_id: EntityId,
        previous: Option<String>,
        next: Option<String>,
    },
    Batch(Vec<UndoDelta>),
}

#[derive(Debug)]
pub struct CommandProcessor {
    pub budget: CommandBudget,
    undo_stack: VecDeque<UndoDelta>,
    redo_stack: Vec<UndoDelta>,
    pub executed_count: u64,
}

impl Default for CommandProcessor {
    fn default() -> Self {
        Self {
            budget: CommandBudget::default(),
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            executed_count: 0,
        }
    }
}

impl CommandProcessor {
    pub fn validate(
        cmd: &EngineCommand,
        world: &World,
        budget: &CommandBudget,
    ) -> Result<(), String> {
        match cmd {
            EngineCommand::SpawnEntity {
                name, transform, ..
            } => {
                if name.trim().is_empty() {
                    return Err("SpawnEntity: entity name cannot be empty".into());
                }
                if world.entities.len() >= budget.max_total_entities {
                    return Err(format!(
                        "SpawnEntity: world entity budget ({}) exceeded",
                        budget.max_total_entities
                    ));
                }
                Self::validate_transform(transform)?;
                Ok(())
            }
            EngineCommand::DeleteEntity { entity_id } => {
                if !world.entities.contains_key(entity_id) {
                    return Err(format!("DeleteEntity: entity {} not found", entity_id));
                }
                Ok(())
            }
            EngineCommand::SetTransform {
                entity_id,
                transform,
            } => {
                if !world.entities.contains_key(entity_id) {
                    return Err(format!("SetTransform: entity {} not found", entity_id));
                }
                Self::validate_transform(transform)?;
                Ok(())
            }
            EngineCommand::AssignMesh {
                entity_id,
                mesh_name,
            } => {
                if !world.entities.contains_key(entity_id) {
                    return Err(format!("AssignMesh: entity {} not found", entity_id));
                }
                if mesh_name.trim().is_empty() {
                    return Err("AssignMesh: mesh_name cannot be empty".into());
                }
                Ok(())
            }
            EngineCommand::AssignMaterial {
                entity_id,
                material_name,
            } => {
                if !world.entities.contains_key(entity_id) {
                    return Err(format!("AssignMaterial: entity {} not found", entity_id));
                }
                if material_name.trim().is_empty() {
                    return Err("AssignMaterial: material_name cannot be empty".into());
                }
                Ok(())
            }
            EngineCommand::Batch(cmds) => {
                if cmds.len() > budget.max_batch_size {
                    return Err(format!(
                        "Batch size {} exceeds max_batch_size {}",
                        cmds.len(),
                        budget.max_batch_size
                    ));
                }
                for c in cmds {
                    Self::validate(c, world, budget)?;
                }
                Ok(())
            }
        }
    }

    fn validate_transform(t: &Transform) -> Result<(), String> {
        if !t.position.is_finite() || !t.scale.is_finite() || !t.rotation.is_finite() {
            return Err("Invalid transform: NaN or Infinite component rejected".into());
        }
        Ok(())
    }

    /// Executes a validated `EngineCommand` on `ctx` with optional `dry_run` preview and compact `UndoDelta`.
    pub fn execute(
        &mut self,
        ctx: &EngineContext,
        cmd: EngineCommand,
        dry_run: bool,
    ) -> Result<CommandReceipt, String> {
        {
            let world = ctx.world.read();
            Self::validate(&cmd, &world, &self.budget)?;
        }
        if dry_run {
            return Ok(CommandReceipt {
                command_name: Self::cmd_name(&cmd).into(),
                dry_run: true,
                affected_entities: Vec::new(),
                dirty_flags: DirtyFlags::NONE,
            });
        }

        let (receipt, delta) = self.apply_live(ctx, cmd)?;
        self.redo_stack.clear();
        self.undo_stack.push_back(delta);
        while self.undo_stack.len() > self.budget.max_undo_entries {
            self.undo_stack.pop_front();
        }
        self.executed_count += 1;
        Ok(receipt)
    }

    fn cmd_name(cmd: &EngineCommand) -> &'static str {
        match cmd {
            EngineCommand::SpawnEntity { .. } => "SpawnEntity",
            EngineCommand::DeleteEntity { .. } => "DeleteEntity",
            EngineCommand::SetTransform { .. } => "SetTransform",
            EngineCommand::AssignMesh { .. } => "AssignMesh",
            EngineCommand::AssignMaterial { .. } => "AssignMaterial",
            EngineCommand::Batch(_) => "Batch",
        }
    }

    fn apply_live(
        &self,
        ctx: &EngineContext,
        cmd: EngineCommand,
    ) -> Result<(CommandReceipt, UndoDelta), String> {
        match cmd {
            EngineCommand::SpawnEntity {
                name,
                class_name,
                transform,
                mesh,
                material,
            } => {
                let mut ent = Entity::new(name);
                if let Some(cls) = class_name {
                    ent = ent.with_class(cls);
                }
                ent.transform = transform;
                ent.mesh = mesh;
                ent.material = material;
                let id = ctx.world.write().spawn(ent);
                ctx.changes.write().mark(id, DirtyFlags::GEOMETRY_ALL);
                Ok((
                    CommandReceipt {
                        command_name: "SpawnEntity".into(),
                        dry_run: false,
                        affected_entities: vec![id],
                        dirty_flags: DirtyFlags::GEOMETRY_ALL,
                    },
                    UndoDelta::Despawn(id),
                ))
            }
            EngineCommand::DeleteEntity { entity_id } => {
                let removed = ctx
                    .world
                    .write()
                    .entities
                    .remove(&entity_id)
                    .ok_or_else(|| format!("Entity {} not found", entity_id))?;
                ctx.changes
                    .write()
                    .mark(entity_id, DirtyFlags::GEOMETRY_ALL);
                Ok((
                    CommandReceipt {
                        command_name: "DeleteEntity".into(),
                        dry_run: false,
                        affected_entities: vec![entity_id],
                        dirty_flags: DirtyFlags::GEOMETRY_ALL,
                    },
                    UndoDelta::RestoreEntity(removed),
                ))
            }
            EngineCommand::SetTransform {
                entity_id,
                transform,
            } => {
                let prev = {
                    let mut w = ctx.world.write();
                    let ent = w
                        .entities
                        .get_mut(&entity_id)
                        .ok_or_else(|| format!("Entity {} not found", entity_id))?;
                    let old = ent.transform;
                    ent.transform = transform;
                    w.invalidate_caches();
                    old
                };
                ctx.changes
                    .write()
                    .mark(entity_id, DirtyFlags::TRANSFORM_ALL);
                Ok((
                    CommandReceipt {
                        command_name: "SetTransform".into(),
                        dry_run: false,
                        affected_entities: vec![entity_id],
                        dirty_flags: DirtyFlags::TRANSFORM_ALL,
                    },
                    UndoDelta::RestoreTransform {
                        entity_id,
                        previous: prev,
                        next: transform,
                    },
                ))
            }
            EngineCommand::AssignMesh {
                entity_id,
                mesh_name,
            } => {
                let prev = {
                    let mut w = ctx.world.write();
                    let ent = w
                        .entities
                        .get_mut(&entity_id)
                        .ok_or_else(|| format!("Entity {} not found", entity_id))?;
                    let old = ent.mesh.clone();
                    ent.mesh = Some(mesh_name.clone());
                    w.invalidate_caches();
                    old
                };
                ctx.changes
                    .write()
                    .mark(entity_id, DirtyFlags::GEOMETRY_ALL);
                Ok((
                    CommandReceipt {
                        command_name: "AssignMesh".into(),
                        dry_run: false,
                        affected_entities: vec![entity_id],
                        dirty_flags: DirtyFlags::GEOMETRY_ALL,
                    },
                    UndoDelta::RestoreMesh {
                        entity_id,
                        previous: prev,
                        next: Some(mesh_name),
                    },
                ))
            }
            EngineCommand::AssignMaterial {
                entity_id,
                material_name,
            } => {
                let prev = {
                    let mut w = ctx.world.write();
                    let ent = w
                        .entities
                        .get_mut(&entity_id)
                        .ok_or_else(|| format!("Entity {} not found", entity_id))?;
                    let old = ent.material.clone();
                    ent.material = Some(material_name.clone());
                    w.invalidate_caches();
                    old
                };
                ctx.changes
                    .write()
                    .mark(entity_id, DirtyFlags::MATERIAL_ONLY);
                Ok((
                    CommandReceipt {
                        command_name: "AssignMaterial".into(),
                        dry_run: false,
                        affected_entities: vec![entity_id],
                        dirty_flags: DirtyFlags::MATERIAL_ONLY,
                    },
                    UndoDelta::RestoreMaterial {
                        entity_id,
                        previous: prev,
                        next: Some(material_name),
                    },
                ))
            }
            EngineCommand::Batch(cmds) => {
                let mut affected = Vec::new();
                let mut flags = DirtyFlags::NONE;
                let mut deltas = Vec::with_capacity(cmds.len());
                for c in cmds {
                    let (r, d) = self.apply_live(ctx, c)?;
                    affected.extend(r.affected_entities);
                    flags = flags.union(r.dirty_flags);
                    deltas.push(d);
                }
                Ok((
                    CommandReceipt {
                        command_name: "Batch".into(),
                        dry_run: false,
                        affected_entities: affected,
                        dirty_flags: flags,
                    },
                    UndoDelta::Batch(deltas),
                ))
            }
        }
    }

    pub fn undo(&mut self, ctx: &EngineContext) -> bool {
        let Some(delta) = self.undo_stack.pop_back() else {
            return false;
        };
        let inv = Self::apply_delta(ctx, delta);
        self.redo_stack.push(inv);
        true
    }

    pub fn redo(&mut self, ctx: &EngineContext) -> bool {
        let Some(delta) = self.redo_stack.pop() else {
            return false;
        };
        let inv = Self::apply_delta(ctx, delta);
        self.undo_stack.push_back(inv);
        true
    }

    fn apply_delta(ctx: &EngineContext, delta: UndoDelta) -> UndoDelta {
        match delta {
            UndoDelta::Despawn(id) => {
                let removed = ctx.world.write().entities.remove(&id);
                ctx.changes.write().mark(id, DirtyFlags::GEOMETRY_ALL);
                match removed {
                    Some(ent) => UndoDelta::RestoreEntity(ent),
                    None => UndoDelta::Despawn(id),
                }
            }
            UndoDelta::RestoreEntity(ent) => {
                let id = ent.id;
                ctx.world.write().entities.insert(id, ent);
                ctx.changes.write().mark(id, DirtyFlags::GEOMETRY_ALL);
                UndoDelta::Despawn(id)
            }
            UndoDelta::RestoreTransform {
                entity_id,
                previous,
                next,
            } => {
                let mut w = ctx.world.write();
                if let Some(ent) = w.entities.get_mut(&entity_id) {
                    ent.transform = previous;
                    w.invalidate_caches();
                }
                drop(w);
                ctx.changes
                    .write()
                    .mark(entity_id, DirtyFlags::TRANSFORM_ALL);
                UndoDelta::RestoreTransform {
                    entity_id,
                    previous: next,
                    next: previous,
                }
            }
            UndoDelta::RestoreMesh {
                entity_id,
                previous,
                next,
            } => {
                let mut w = ctx.world.write();
                if let Some(ent) = w.entities.get_mut(&entity_id) {
                    ent.mesh = previous.clone();
                    w.invalidate_caches();
                }
                drop(w);
                ctx.changes
                    .write()
                    .mark(entity_id, DirtyFlags::GEOMETRY_ALL);
                UndoDelta::RestoreMesh {
                    entity_id,
                    previous: next,
                    next: previous,
                }
            }
            UndoDelta::RestoreMaterial {
                entity_id,
                previous,
                next,
            } => {
                let mut w = ctx.world.write();
                if let Some(ent) = w.entities.get_mut(&entity_id) {
                    ent.material = previous.clone();
                    w.invalidate_caches();
                }
                drop(w);
                ctx.changes
                    .write()
                    .mark(entity_id, DirtyFlags::MATERIAL_ONLY);
                UndoDelta::RestoreMaterial {
                    entity_id,
                    previous: next,
                    next: previous,
                }
            }
            UndoDelta::Batch(list) => {
                let mut inv = Vec::with_capacity(list.len());
                for d in list.into_iter().rev() {
                    inv.push(Self::apply_delta(ctx, d));
                }
                UndoDelta::Batch(inv)
            }
        }
    }

    pub fn undo_depth(&self) -> usize {
        self.undo_stack.len()
    }
}

/// Helper for Asset Deduplication (§18): registers a mesh via `ContentHash` and returns `(handle, hash, was_deduplicated)`.
pub fn register_deduplicated_mesh(
    registry: &mut AssetRegistry,
    name: impl Into<String>,
    mesh: MeshData,
    pinned: bool,
) -> (crate::asset_registry::MeshHandle, ContentHash, bool) {
    let hash = ContentHash::for_mesh(&mesh);
    let before = registry.mesh_count();
    let handle = registry.register_mesh(name, mesh, pinned);
    let deduplicated = registry.mesh_count() == before;
    (handle, hash, deduplicated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn test_universal_command_system_dry_run_undo_redo_and_smart_dirty_flags() {
        let ctx = EngineContext::new();
        let mut proc = CommandProcessor::default();

        // NaN transform must be rejected (§31)
        let bad_cmd = EngineCommand::SpawnEntity {
            name: "Bad".into(),
            class_name: None,
            transform: Transform::from_xyz(f32::NAN, 0.0, 0.0),
            mesh: Some("cube".into()),
            material: None,
        };
        assert!(proc.execute(&ctx, bad_cmd, false).is_err());

        // Dry run validates without mutating World
        let spawn = EngineCommand::SpawnEntity {
            name: "House_01".into(),
            class_name: Some("BuildingActor".into()),
            transform: Transform::from_xyz(10.0, 0.0, 20.0),
            mesh: Some("cube".into()),
            material: Some("concrete".into()),
        };
        let dry = proc.execute(&ctx, spawn.clone(), true).unwrap();
        assert!(dry.dry_run);
        assert!(ctx.world.read().entities.is_empty());

        // Real execution spawns + marks GEOMETRY_ALL
        let receipt = proc.execute(&ctx, spawn, false).unwrap();
        let id = receipt.affected_entities[0];
        assert!(ctx.world.read().entities.contains_key(&id));
        assert!(ctx
            .changes
            .read()
            .flags_for(id)
            .contains(DirtyFlags::COLLISION));
        assert!(ctx
            .changes
            .read()
            .flags_for(id)
            .contains(DirtyFlags::NAVMESH));

        // Drain only COLLISION subsystem -> NAVMESH remains pending!
        let col_dirty = ctx.changes.write().drain_subsystem(DirtyFlags::COLLISION);
        assert_eq!(col_dirty, vec![id]);
        assert!(!ctx
            .changes
            .read()
            .flags_for(id)
            .contains(DirtyFlags::COLLISION));
        assert!(ctx
            .changes
            .read()
            .flags_for(id)
            .contains(DirtyFlags::NAVMESH));

        // Material change marks MATERIAL_ONLY (does NOT dirty COLLISION!)
        proc.execute(
            &ctx,
            EngineCommand::AssignMaterial {
                entity_id: id,
                material_name: "brick".into(),
            },
            false,
        )
        .unwrap();
        assert!(!ctx
            .changes
            .read()
            .flags_for(id)
            .contains(DirtyFlags::COLLISION));
        assert!(ctx
            .changes
            .read()
            .flags_for(id)
            .contains(DirtyFlags::MATERIAL_SLOTS));

        // Compact Undo restores previous material without cloning World
        assert!(proc.undo(&ctx));
        assert_eq!(
            ctx.world.read().entities[&id].material.as_deref(),
            Some("concrete")
        );
        assert!(proc.redo(&ctx));
        assert_eq!(
            ctx.world.read().entities[&id].material.as_deref(),
            Some("brick")
        );

        // Transform update + Undo
        proc.execute(
            &ctx,
            EngineCommand::SetTransform {
                entity_id: id,
                transform: Transform::from_xyz(50.0, 5.0, 0.0),
            },
            false,
        )
        .unwrap();
        assert_eq!(
            ctx.world.read().entities[&id].transform.position,
            Vec3::new(50.0, 5.0, 0.0)
        );
        assert!(proc.undo(&ctx));
        assert_eq!(
            ctx.world.read().entities[&id].transform.position,
            Vec3::new(10.0, 0.0, 20.0)
        );
    }

    #[test]
    fn test_asset_content_hash_deduplication_1000_shared_windows() {
        let mut reg = AssetRegistry::default();
        let window_mesh = MeshData::cube(1.2);
        let (h0, hash0, dedup0) =
            register_deduplicated_mesh(&mut reg, "window_0", window_mesh.clone(), false);
        assert!(!dedup0);
        for i in 1..1000 {
            let (hi, hashi, dedupi) = register_deduplicated_mesh(
                &mut reg,
                format!("window_{}", i),
                window_mesh.clone(),
                false,
            );
            assert_eq!(hi, h0);
            assert_eq!(hashi, hash0);
            assert!(dedupi);
        }
        // 1,000 logical window names share 1 physical MeshAssetEntry!
        assert_eq!(reg.mesh_count(), 1);
    }
}
