//! Reusable Prefab System with Nested Prefabs, Variants, Instance Overrides,
//! Two-Way Propagation & Conflict Resolution (`engine_core::prefab`) — Mandate §4.

use crate::world::{Entity, EntityId, Transform, World};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use uuid::Uuid;

fn default_one_u32() -> u32 {
    1
}

/// Reference to a child prefab nested inside a parent `Prefab` (`§4`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NestedPrefabRef {
    pub prefab_name: String,
    #[serde(default)]
    pub local_offset: Vec3,
    #[serde(default = "default_identity_quat")]
    pub local_rotation: Quat,
    #[serde(default = "default_one_vec3")]
    pub local_scale: Vec3,
    #[serde(default)]
    pub tag_override: Option<String>,
}

fn default_identity_quat() -> Quat {
    Quat::IDENTITY
}
fn default_one_vec3() -> Vec3 {
    Vec3::ONE
}

/// Property override applied by a `Prefab` variant on top of its `base_prefab` (`§4`, `WS84`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PrefabVariantOverride {
    pub entity_index: usize,
    #[serde(default)]
    pub position_delta: Option<Vec3>,
    #[serde(default)]
    pub scale_mult: Option<Vec3>,
    #[serde(default)]
    pub mesh: Option<String>,
    #[serde(default)]
    pub material: Option<String>,
    #[serde(default)]
    pub add_tags: Vec<String>,
    #[serde(default)]
    pub component_overrides: std::collections::BTreeMap<String, serde_json::Value>,
}

/// Structured diff entry computed between a live `Entity` instance and its `Prefab` template (`WS84`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrefabPropertyDiff {
    /// Field path: `"mesh"`, `"material"`, `"scale"`, `"rotation"`, `"tags"`, or `"component:<key>"`.
    pub field_path: String,
    pub category: String,
    pub prefab_value_summary: String,
    pub instance_value_summary: String,
    pub explicitly_marked: bool,
}

/// Component stored inside `Entity.components["PrefabInstance"]` to track provenance & overrides (`§4`).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PrefabInstanceLink {
    pub prefab_name: String,
    pub template_index: usize,
    pub prefab_version: u32,
    #[serde(default)]
    pub overridden_fields: BTreeSet<String>,
}

/// Policy used when propagating Prefab asset edits onto existing World instances (`§4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConflictPolicy {
    PreserveInstanceOverride,
    OverwriteWithPrefab,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefab {
    pub name: String,
    pub category: String,
    #[serde(default = "default_one_u32")]
    pub version: u32,
    #[serde(default)]
    pub base_prefab: Option<String>,
    #[serde(default)]
    pub child_prefabs: Vec<NestedPrefabRef>,
    #[serde(default)]
    pub variant_overrides: Vec<PrefabVariantOverride>,
    pub entities: Vec<Entity>,
}

impl Prefab {
    pub fn from_entity(
        name: impl Into<String>,
        category: impl Into<String>,
        entity: &Entity,
    ) -> Self {
        let mut e = entity.clone();
        e.transform.position = Vec3::ZERO;
        Self {
            name: name.into(),
            category: category.into(),
            version: 1,
            base_prefab: None,
            child_prefabs: Vec::new(),
            variant_overrides: Vec::new(),
            entities: vec![e],
        }
    }

    /// Resolves effective entity templates, inheriting from `base_prefab` and applying `variant_overrides` (`§4`).
    pub fn resolve_effective_entities(&self, library: &PrefabLibrary, depth: usize) -> Vec<Entity> {
        let mut out = if let Some(ref base_name) = self.base_prefab {
            if depth < 8 {
                if let Some(base) = library.get(base_name) {
                    base.resolve_effective_entities(library, depth + 1)
                } else {
                    self.entities.clone()
                }
            } else {
                self.entities.clone()
            }
        } else {
            self.entities.clone()
        };
        if !self.base_prefab.is_some() {
            return out;
        }
        // Append extra entities defined specifically on this variant
        for extra in &self.entities {
            out.push(extra.clone());
        }
        for ov in &self.variant_overrides {
            if let Some(ent) = out.get_mut(ov.entity_index) {
                if let Some(pd) = ov.position_delta {
                    ent.transform.position += pd;
                }
                if let Some(sm) = ov.scale_mult {
                    ent.transform.scale *= sm;
                }
                if let Some(ref m) = ov.mesh {
                    ent.mesh = Some(m.clone());
                }
                if let Some(ref mat) = ov.material {
                    ent.material = Some(mat.clone());
                }
                for t in &ov.add_tags {
                    ent.tags.insert(t.clone());
                }
                for (ck, cv) in &ov.component_overrides {
                    ent.components.insert(ck.clone(), cv.clone());
                }
            }
        }
        out
    }

    pub fn spawn_into(&self, world: &mut World, origin: Vec3) -> Vec<EntityId> {
        self.spawn_into_ex(world, &PrefabLibrary::default(), origin, 0)
    }

    /// Spawns this prefab (including variant inheritance, preserved parent-child links, and nested child prefabs).
    pub fn spawn_into_ex(
        &self,
        world: &mut World,
        library: &PrefabLibrary,
        origin: Vec3,
        depth: usize,
    ) -> Vec<EntityId> {
        let effective = self.resolve_effective_entities(library, depth);
        let mut spawned = Vec::with_capacity(effective.len());
        let mut id_remap: HashMap<EntityId, EntityId> = HashMap::new();
        for template in &effective {
            id_remap.insert(template.id, Uuid::new_v4());
        }
        let suffix = world.entities.len();
        for (i, template) in effective.iter().enumerate() {
            let mut inst = template.clone();
            inst.id = id_remap[&template.id];
            inst.parent = template.parent.and_then(|p| id_remap.get(&p).copied());
            inst.name = format!("{}_{}_{}", self.name, suffix, i);
            if inst.parent.is_none() {
                inst.transform = Transform {
                    position: origin + template.transform.position,
                    rotation: template.transform.rotation,
                    scale: template.transform.scale,
                };
            }
            inst.tags.insert("PrefabInstance".into());
            let link = PrefabInstanceLink {
                prefab_name: self.name.clone(),
                template_index: i,
                prefab_version: self.version,
                overridden_fields: BTreeSet::new(),
            };
            if let Ok(val) = serde_json::to_value(link) {
                inst.components.insert("PrefabInstance".into(), val);
            }
            spawned.push(world.spawn(inst));
        }

        // Spawn nested child prefabs (inherited from base_prefab + local, `depth < 8` prevents cycles)
        if depth < 8 {
            let mut all_children = Vec::new();
            if let Some(ref base_name) = self.base_prefab {
                if let Some(base) = library.get(base_name) {
                    all_children.extend(base.child_prefabs.iter().cloned());
                }
            }
            all_children.extend(self.child_prefabs.iter().cloned());
            let root_id = spawned.first().copied();
            for child_ref in &all_children {
                if let Some(child_pf) = library.get(&child_ref.prefab_name) {
                    let child_origin = origin + child_ref.local_offset;
                    let child_ids = child_pf.spawn_into_ex(world, library, child_origin, depth + 1);
                    if let (Some(pid), Some(&first_cid)) = (root_id, child_ids.first()) {
                        if let Some(ce) = world.get_mut(first_cid) {
                            ce.parent = Some(pid);
                            ce.transform = Transform {
                                position: child_ref.local_offset,
                                rotation: child_ref.local_rotation,
                                scale: child_ref.local_scale,
                            };
                            if let Some(ref tag) = child_ref.tag_override {
                                ce.tags.insert(tag.clone());
                            }
                        }
                    }
                    spawned.extend(child_ids);
                }
            }
        }
        spawned
    }

    /// Marks a property (`"mesh"`, `"material"`, `"scale"`, `"position"`) as overridden on an instance.
    pub fn mark_instance_override(entity: &mut Entity, field_name: &str) {
        let mut link = entity
            .components
            .get("PrefabInstance")
            .and_then(|v| serde_json::from_value::<PrefabInstanceLink>(v.clone()).ok())
            .unwrap_or_default();
        link.overridden_fields.insert(field_name.to_string());
        if let Ok(val) = serde_json::to_value(link) {
            entity.components.insert("PrefabInstance".into(), val);
        }
    }

    /// Propagates changes from this `Prefab` asset to all live `World` instances (`§4`).
    /// Returns `(updated_instances, skipped_or_preserved_overrides)`.
    pub fn propagate_to_world(
        &self,
        world: &mut World,
        library: &PrefabLibrary,
        policy: ConflictPolicy,
    ) -> (usize, usize) {
        let effective = self.resolve_effective_entities(library, 0);
        let mut updated = 0usize;
        let mut preserved = 0usize;
        for ent in world.entities.values_mut() {
            let Some(mut link) = ent
                .components
                .get("PrefabInstance")
                .and_then(|v| serde_json::from_value::<PrefabInstanceLink>(v.clone()).ok())
            else {
                continue;
            };
            if link.prefab_name != self.name {
                continue;
            }
            let Some(tpl) = effective.get(link.template_index) else {
                continue;
            };
            let allow_field = |f: &str| -> bool {
                policy == ConflictPolicy::OverwriteWithPrefab || !link.overridden_fields.contains(f)
            };
            if allow_field("mesh") {
                ent.mesh = tpl.mesh.clone();
            } else {
                preserved += 1;
            }
            if allow_field("material") {
                ent.material = tpl.material.clone();
            } else {
                preserved += 1;
            }
            if allow_field("scale") {
                ent.transform.scale = tpl.transform.scale;
            } else {
                preserved += 1;
            }
            for (ck, cv) in &tpl.components {
                if ck == "PrefabInstance" || ck == "PrefabSource" {
                    continue;
                }
                let fkey = format!("component:{ck}");
                if allow_field(&fkey) {
                    ent.components.insert(ck.clone(), cv.clone());
                } else {
                    preserved += 1;
                }
            }
            if policy == ConflictPolicy::OverwriteWithPrefab {
                link.overridden_fields.clear();
            }
            link.prefab_version = self.version;
            if let Ok(val) = serde_json::to_value(link) {
                ent.components.insert("PrefabInstance".into(), val);
            }
            updated += 1;
        }
        (updated, preserved)
    }

    /// Compares a live `Entity` instance against its resolved `Prefab` template (`WS84`),
    /// covering properties (`mesh`, `material`, `scale`, `rotation`, `tags`) and all gameplay/UI components.
    pub fn compare_instance(
        &self,
        instance: &Entity,
        library: &PrefabLibrary,
    ) -> Vec<PrefabPropertyDiff> {
        let link = instance
            .components
            .get("PrefabInstance")
            .and_then(|v| serde_json::from_value::<PrefabInstanceLink>(v.clone()).ok())
            .unwrap_or_default();
        let effective = self.resolve_effective_entities(library, 0);
        let Some(tpl) = effective.get(link.template_index).or_else(|| effective.first()) else {
            return Vec::new();
        };
        let mut diffs = Vec::new();

        if instance.mesh != tpl.mesh {
            diffs.push(PrefabPropertyDiff {
                field_path: "mesh".into(),
                category: "Property".into(),
                prefab_value_summary: tpl.mesh.clone().unwrap_or_else(|| "<none>".into()),
                instance_value_summary: instance.mesh.clone().unwrap_or_else(|| "<none>".into()),
                explicitly_marked: link.overridden_fields.contains("mesh"),
            });
        }
        if instance.material != tpl.material {
            diffs.push(PrefabPropertyDiff {
                field_path: "material".into(),
                category: "Property".into(),
                prefab_value_summary: tpl.material.clone().unwrap_or_else(|| "<none>".into()),
                instance_value_summary: instance.material.clone().unwrap_or_else(|| "<none>".into()),
                explicitly_marked: link.overridden_fields.contains("material"),
            });
        }
        if (instance.transform.scale - tpl.transform.scale).length_squared() > 1e-6 {
            diffs.push(PrefabPropertyDiff {
                field_path: "scale".into(),
                category: "Transform".into(),
                prefab_value_summary: format!(
                    "[{:.2}, {:.2}, {:.2}]",
                    tpl.transform.scale.x, tpl.transform.scale.y, tpl.transform.scale.z
                ),
                instance_value_summary: format!(
                    "[{:.2}, {:.2}, {:.2}]",
                    instance.transform.scale.x, instance.transform.scale.y, instance.transform.scale.z
                ),
                explicitly_marked: link.overridden_fields.contains("scale"),
            });
        }
        if instance.transform.rotation.dot(tpl.transform.rotation).abs() < 0.9999 {
            diffs.push(PrefabPropertyDiff {
                field_path: "rotation".into(),
                category: "Transform".into(),
                prefab_value_summary: format!("{:?}", tpl.transform.rotation),
                instance_value_summary: format!("{:?}", instance.transform.rotation),
                explicitly_marked: link.overridden_fields.contains("rotation"),
            });
        }

        let clean_tags = |s: &std::collections::HashSet<String>| -> BTreeSet<String> {
            s.iter()
                .filter(|t| t.as_str() != "PrefabInstance")
                .cloned()
                .collect()
        };
        let tpl_tags = clean_tags(&tpl.tags);
        let inst_tags = clean_tags(&instance.tags);
        if tpl_tags != inst_tags {
            diffs.push(PrefabPropertyDiff {
                field_path: "tags".into(),
                category: "Tags".into(),
                prefab_value_summary: format!("{:?}", tpl_tags),
                instance_value_summary: format!("{:?}", inst_tags),
                explicitly_marked: link.overridden_fields.contains("tags"),
            });
        }

        let all_comp_keys: BTreeSet<String> = tpl
            .components
            .keys()
            .chain(instance.components.keys())
            .filter(|k| k.as_str() != "PrefabInstance" && k.as_str() != "PrefabSource")
            .cloned()
            .collect();
        for ck in all_comp_keys {
            let tv = tpl.components.get(&ck);
            let iv = instance.components.get(&ck);
            if tv != iv {
                let fpath = format!("component:{ck}");
                diffs.push(PrefabPropertyDiff {
                    field_path: fpath.clone(),
                    category: "Component".into(),
                    prefab_value_summary: tv
                        .map(|v| serde_json::to_string(v).unwrap_or_default())
                        .unwrap_or_else(|| "<absent>".into()),
                    instance_value_summary: iv
                        .map(|v| serde_json::to_string(v).unwrap_or_default())
                        .unwrap_or_else(|| "<removed>".into()),
                    explicitly_marked: link.overridden_fields.contains(&fpath),
                });
            }
        }
        diffs
    }

    /// Applies one (`Some(field_path)`) or all (`None`) overrides from `instance` back into this `Prefab` asset (`WS84`).
    pub fn apply_instance_overrides_to_prefab(
        &mut self,
        instance: &mut Entity,
        field_filter: Option<&str>,
    ) -> usize {
        let mut link = instance
            .components
            .get("PrefabInstance")
            .and_then(|v| serde_json::from_value::<PrefabInstanceLink>(v.clone()).ok())
            .unwrap_or(PrefabInstanceLink {
                prefab_name: self.name.clone(),
                template_index: 0,
                prefab_version: self.version,
                overridden_fields: BTreeSet::new(),
            });
        let idx = link.template_index;
        if self.entities.is_empty() {
            let mut base_ent = instance.clone();
            base_ent.transform.position = Vec3::ZERO;
            self.entities.push(base_ent);
        }
        let Some(tpl) = self.entities.get_mut(idx) else {
            return 0;
        };
        let mut applied = 0usize;
        let matches_f = |f: &str| field_filter.map(|flt| flt == f).unwrap_or(true);

        if matches_f("mesh") && tpl.mesh != instance.mesh {
            tpl.mesh = instance.mesh.clone();
            link.overridden_fields.remove("mesh");
            applied += 1;
        }
        if matches_f("material") && tpl.material != instance.material {
            tpl.material = instance.material.clone();
            link.overridden_fields.remove("material");
            applied += 1;
        }
        if matches_f("scale") && (tpl.transform.scale - instance.transform.scale).length_squared() > 1e-6 {
            tpl.transform.scale = instance.transform.scale;
            link.overridden_fields.remove("scale");
            applied += 1;
        }
        if matches_f("rotation") && tpl.transform.rotation.dot(instance.transform.rotation).abs() < 0.9999 {
            tpl.transform.rotation = instance.transform.rotation;
            link.overridden_fields.remove("rotation");
            applied += 1;
        }
        if matches_f("tags") {
            let mut new_tags = instance.tags.clone();
            new_tags.remove("PrefabInstance");
            if tpl.tags != new_tags {
                tpl.tags = new_tags;
                link.overridden_fields.remove("tags");
                applied += 1;
            }
        }

        let comp_keys: BTreeSet<String> = tpl
            .components
            .keys()
            .chain(instance.components.keys())
            .filter(|k| k.as_str() != "PrefabInstance" && k.as_str() != "PrefabSource")
            .cloned()
            .collect();
        for ck in comp_keys {
            let fpath = format!("component:{ck}");
            if matches_f(&fpath) && tpl.components.get(&ck) != instance.components.get(&ck) {
                if let Some(iv) = instance.components.get(&ck) {
                    tpl.components.insert(ck.clone(), iv.clone());
                } else {
                    tpl.components.remove(&ck);
                }
                link.overridden_fields.remove(&fpath);
                applied += 1;
            }
        }

        if applied > 0 {
            self.version += 1;
            link.prefab_version = self.version;
            if let Ok(val) = serde_json::to_value(link) {
                instance.components.insert("PrefabInstance".into(), val);
            }
        }
        applied
    }

    /// Reverts one (`Some(field_path)`) or all (`None`) overrides on `instance` back to this `Prefab` template (`WS84`).
    pub fn revert_instance_overrides(
        &self,
        instance: &mut Entity,
        library: &PrefabLibrary,
        field_filter: Option<&str>,
    ) -> usize {
        let mut link = instance
            .components
            .get("PrefabInstance")
            .and_then(|v| serde_json::from_value::<PrefabInstanceLink>(v.clone()).ok())
            .unwrap_or_default();
        let effective = self.resolve_effective_entities(library, 0);
        let Some(tpl) = effective.get(link.template_index).or_else(|| effective.first()) else {
            return 0;
        };
        let mut reverted = 0usize;
        let matches_f = |f: &str| field_filter.map(|flt| flt == f).unwrap_or(true);

        if matches_f("mesh") && instance.mesh != tpl.mesh {
            instance.mesh = tpl.mesh.clone();
            link.overridden_fields.remove("mesh");
            reverted += 1;
        }
        if matches_f("material") && instance.material != tpl.material {
            instance.material = tpl.material.clone();
            link.overridden_fields.remove("material");
            reverted += 1;
        }
        if matches_f("scale") && (instance.transform.scale - tpl.transform.scale).length_squared() > 1e-6 {
            instance.transform.scale = tpl.transform.scale;
            link.overridden_fields.remove("scale");
            reverted += 1;
        }
        if matches_f("rotation") && instance.transform.rotation.dot(tpl.transform.rotation).abs() < 0.9999 {
            instance.transform.rotation = tpl.transform.rotation;
            link.overridden_fields.remove("rotation");
            reverted += 1;
        }
        if matches_f("tags") {
            let mut restored = tpl.tags.clone();
            restored.insert("PrefabInstance".into());
            if instance.tags != restored {
                instance.tags = restored;
                link.overridden_fields.remove("tags");
                reverted += 1;
            }
        }

        let comp_keys: BTreeSet<String> = tpl
            .components
            .keys()
            .chain(instance.components.keys())
            .filter(|k| k.as_str() != "PrefabInstance" && k.as_str() != "PrefabSource")
            .cloned()
            .collect();
        for ck in comp_keys {
            let fpath = format!("component:{ck}");
            if matches_f(&fpath) && instance.components.get(&ck) != tpl.components.get(&ck) {
                if let Some(tv) = tpl.components.get(&ck) {
                    instance.components.insert(ck.clone(), tv.clone());
                } else {
                    instance.components.remove(&ck);
                }
                link.overridden_fields.remove(&fpath);
                reverted += 1;
            }
        }

        link.prefab_version = self.version;
        if let Ok(val) = serde_json::to_value(link) {
            instance.components.insert("PrefabInstance".into(), val);
        }
        reverted
    }

    /// Creates a child `Prefab` Variant inheriting from `self` and capturing current differences on `instance` (`WS84`).
    pub fn create_variant_from_instance(
        &self,
        variant_name: impl Into<String>,
        instance: &Entity,
        library: &PrefabLibrary,
    ) -> Prefab {
        let effective = self.resolve_effective_entities(library, 0);
        let link = instance
            .components
            .get("PrefabInstance")
            .and_then(|v| serde_json::from_value::<PrefabInstanceLink>(v.clone()).ok())
            .unwrap_or_default();
        let idx = link.template_index;
        let mut ov = PrefabVariantOverride {
            entity_index: idx,
            ..Default::default()
        };
        if let Some(tpl) = effective.get(idx).or_else(|| effective.first()) {
            if instance.mesh != tpl.mesh {
                ov.mesh = instance.mesh.clone();
            }
            if instance.material != tpl.material {
                ov.material = instance.material.clone();
            }
            if (instance.transform.scale - tpl.transform.scale).length_squared() > 1e-6 {
                let sx = if tpl.transform.scale.x.abs() > 1e-5 { instance.transform.scale.x / tpl.transform.scale.x } else { 1.0 };
                let sy = if tpl.transform.scale.y.abs() > 1e-5 { instance.transform.scale.y / tpl.transform.scale.y } else { 1.0 };
                let sz = if tpl.transform.scale.z.abs() > 1e-5 { instance.transform.scale.z / tpl.transform.scale.z } else { 1.0 };
                ov.scale_mult = Some(Vec3::new(sx, sy, sz));
            }
            for t in &instance.tags {
                if t != "PrefabInstance" && !tpl.tags.contains(t) {
                    ov.add_tags.push(t.clone());
                }
            }
            for (ck, cv) in &instance.components {
                if ck != "PrefabInstance" && ck != "PrefabSource" && tpl.components.get(ck) != Some(cv) {
                    ov.component_overrides.insert(ck.clone(), cv.clone());
                }
            }
        }
        Prefab {
            name: variant_name.into(),
            category: self.category.clone(),
            version: 1,
            base_prefab: Some(self.name.clone()),
            child_prefabs: Vec::new(),
            variant_overrides: vec![ov],
            entities: Vec::new(),
        }
    }

    pub fn save_to_file(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(p) = path.parent() {
            if !p.as_os_str().is_empty() {
                std::fs::create_dir_all(p)?;
            }
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    pub fn load_from_file(path: &Path) -> anyhow::Result<Self> {
        Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
    }
}

#[derive(Default)]
pub struct PrefabLibrary {
    pub prefabs: HashMap<String, Prefab>,
}

impl PrefabLibrary {
    pub fn with_defaults() -> Self {
        let mut lib = Self::default();
        lib.insert(Prefab::from_entity(
            "PF_UrbanStreetLamp",
            "City",
            &Entity::new("StreetLamp")
                .with_transform(Transform {
                    position: Vec3::ZERO,
                    rotation: glam::Quat::IDENTITY,
                    scale: Vec3::new(0.25, 4.0, 0.25),
                })
                .with_mesh("cube", "iron")
                .with_tag("CityProp"),
        ));
        lib.insert(Prefab::from_entity(
            "PF_WoodenCrate",
            "Props",
            &Entity::new("WoodenCrate")
                .with_mesh("cube", "wood")
                .with_tag("Prop"),
        ));
        lib.insert(Prefab::from_entity(
            "PF_MetalBarrel",
            "Props",
            &Entity::new("MetalBarrel")
                .with_transform(Transform {
                    position: Vec3::ZERO,
                    rotation: glam::Quat::IDENTITY,
                    scale: Vec3::new(0.7, 1.2, 0.7),
                })
                .with_mesh("sphere", "metal")
                .with_tag("Prop"),
        ));
        lib
    }

    pub fn get(&self, name: &str) -> Option<&Prefab> {
        self.prefabs.get(name).or_else(|| match name {
            "PF_StreetLamp_Palermo" => self.prefabs.get("PF_UrbanStreetLamp"),
            "PF_HorrorCrate" => self.prefabs.get("PF_WoodenCrate"),
            _ => None,
        })
    }

    pub fn insert(&mut self, prefab: Prefab) {
        self.prefabs.insert(prefab.name.clone(), prefab);
    }

    pub fn list(&self) -> Vec<&Prefab> {
        let mut v: Vec<_> = self.prefabs.values().collect();
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_prefab_variant_overrides_and_propagation_preserve_instance_edits() {
        let mut lib = PrefabLibrary::with_defaults();
        let mut base = Prefab::from_entity(
            "PF_BaseCrate",
            "Props",
            &Entity::new("Crate")
                .with_mesh("cube", "wood")
                .with_tag("Prop"),
        );
        base.child_prefabs.push(NestedPrefabRef {
            prefab_name: "PF_MetalBarrel".into(),
            local_offset: Vec3::new(1.0, 0.0, 0.0),
            local_rotation: Quat::IDENTITY,
            local_scale: Vec3::ONE,
            tag_override: Some("NestedChild".into()),
        });
        lib.insert(base);

        let variant = Prefab {
            name: "PF_IronCrateVariant".into(),
            category: "Props".into(),
            version: 2,
            base_prefab: Some("PF_BaseCrate".into()),
            child_prefabs: Vec::new(),
            variant_overrides: vec![PrefabVariantOverride {
                entity_index: 0,
                material: Some("iron".into()),
                add_tags: vec!["Armored".into()],
                ..Default::default()
            }],
            entities: Vec::new(),
        };
        lib.insert(variant.clone());

        let mut world = World::new("PrefabTest");
        let ids = variant.spawn_into_ex(&mut world, &lib, Vec3::new(2.0, 0.0, 3.0), 0);
        assert_eq!(
            ids.len(),
            2,
            "Variant + nested child prefab should spawn 2 entities"
        );
        assert_eq!(world.get(ids[0]).unwrap().material.as_deref(), Some("iron"));
        assert!(world.get(ids[0]).unwrap().tags.contains("Armored"));
        assert_eq!(world.get(ids[1]).unwrap().parent, Some(ids[0]));

        // Override material on instance, then propagate prefab update with PreserveInstanceOverride
        if let Some(inst) = world.get_mut(ids[0]) {
            inst.material = Some("gold".into());
            Prefab::mark_instance_override(inst, "material");
        }
        let mut updated_var = variant;
        updated_var.version = 3;
        updated_var.variant_overrides[0].scale_mult = Some(Vec3::splat(1.5));
        let (updated, preserved) = updated_var.propagate_to_world(
            &mut world,
            &lib,
            ConflictPolicy::PreserveInstanceOverride,
        );
        assert_eq!(updated, 1);
        assert_eq!(preserved, 1);
        assert_eq!(world.get(ids[0]).unwrap().material.as_deref(), Some("gold"));
        assert!((world.get(ids[0]).unwrap().transform.scale.x - 1.5).abs() < 1e-4);
    }

    #[test]
    fn prefab_compare_apply_revert_and_variant_cover_gameplay_components() {
        let mut lib = PrefabLibrary::default();
        let mut npc_ent = Entity::new("Npc_Metallaro").with_mesh("humanoid", "mat_metallaro");
        npc_ent.components.insert(
            "DragonNpc".into(),
            serde_json::json!({ "persistent_id": "npc.base", "level": 10 }),
        );
        let mut base_pf = Prefab::from_entity("PF_NpcMetallaro", "NPC", &npc_ent);
        lib.insert(base_pf.clone());

        let mut world = World::new("PrefabNpcDiff");
        let spawned = base_pf.spawn_into_ex(&mut world, &lib, Vec3::ZERO, 0);
        let id = spawned[0];

        {
            let inst = world.get_mut(id).unwrap();
            inst.material = Some("mat_boss_gold".into());
            inst.components.insert(
                "DragonNpc".into(),
                serde_json::json!({ "persistent_id": "npc.boss", "level": 30 }),
            );
            Prefab::mark_instance_override(inst, "material");
            Prefab::mark_instance_override(inst, "component:DragonNpc");
        }

        let diffs = base_pf.compare_instance(world.get(id).unwrap(), &lib);
        assert_eq!(diffs.len(), 2);
        assert!(diffs.iter().any(|d| d.field_path == "material"));
        assert!(diffs.iter().any(|d| d.field_path == "component:DragonNpc"));

        // Create a variant directly from the modified instance
        let variant = base_pf.create_variant_from_instance(
            "PF_NpcMetallaro_BossVariant",
            world.get(id).unwrap(),
            &lib,
        );
        lib.insert(variant.clone());
        let var_ids = variant.spawn_into_ex(&mut world, &lib, Vec3::new(5.0, 0.0, 0.0), 0);
        assert_eq!(
            world.get(var_ids[0]).unwrap().components["DragonNpc"]["level"],
            30
        );

        // Revert only material override, keeping DragonNpc component override
        {
            let inst = world.get_mut(id).unwrap();
            assert_eq!(
                base_pf.revert_instance_overrides(inst, &lib, Some("material")),
                1
            );
        }
        assert_eq!(
            world.get(id).unwrap().material.as_deref(),
            Some("mat_metallaro")
        );
        assert_eq!(world.get(id).unwrap().components["DragonNpc"]["level"], 30);

        // Apply remaining component override up into the base Prefab
        {
            let inst = world.get_mut(id).unwrap();
            assert_eq!(base_pf.apply_instance_overrides_to_prefab(inst, None), 1);
        }
        assert_eq!(base_pf.entities[0].components["DragonNpc"]["level"], 30);
        lib.insert(base_pf.clone());
        assert!(base_pf.compare_instance(world.get(id).unwrap(), &lib).is_empty());
    }
}
