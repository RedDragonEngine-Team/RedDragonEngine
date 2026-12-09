//! Persistent Entity Identifiers & Persistence Policies (`engine_core::persistence_id`) — §4, §10.
//!
//! Decouples runtime ECS `EntityId` from stable `PersistentId` so entities keep their identity
//! across region unload/reload, save/load, and deterministic procedural generation.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PersistentId(pub Uuid);

impl PersistentId {
    pub fn new_random() -> Self {
        Self(Uuid::new_v4())
    }

    /// Deterministic ID derived from `namespace` + `local_key` using `blake3` (independent of spawn order!).
    pub fn from_seed_key(namespace: &str, local_key: &str) -> Self {
        let mut h = blake3::Hasher::new();
        h.update(b"RDE_PERSISTENT_ID_V1");
        h.update(namespace.as_bytes());
        h.update(b"::");
        h.update(local_key.as_bytes());
        let out = h.finalize();
        let mut bytes = [0u8; 16];
        bytes.copy_from_slice(&out.as_bytes()[..16]);
        Self(Uuid::from_bytes(bytes))
    }
}

impl Default for PersistentId {
    fn default() -> Self {
        Self::new_random()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PersistencePolicy {
    #[default]
    Persistent,
    SessionOnly,
    Temporary,
    ProceduralReproducible,
    Derived,
    SaveOnChange,
    NeverSave,
}
