# DragonVault Architecture (`engine_assets::dragonvault`)

## 1. Philosophy & Architectural Boundaries
**DragonVault** is RedDragonEngine's local-first, offline-first, provider-independent universal content ecosystem.

- **Ownership**: Lives in `crates/engine_assets/src/dragonvault.rs` (NOT inside `engine_render`), keeping `engine_render` focused strictly on GPU simulation and rendering.
- **No Parallel Resource Manager**: DragonVault indexes lightweight `ContentMetadata`, resolves dependencies, and validates packs, while delegating actual runtime resource lifecycle and deduplication to `AssetRegistry` (`engine_core`).
- **Offline-First**: Zero mandatory accounts, zero login, zero payments, zero cloud backend, zero remote telemetry. `RemoteContentProviderContract` defines the future contract while remaining strictly disabled offline.

## 2. Layered Dataflow
```mermaid
flowchart LR
    P1[OfficialContentProvider\ncontent/official/] --> IDX[DragonVaultIndex\nInverted Tag/Token/Category Indexes]
    P2[LocalContentProvider] --> IDX
    P3[ProjectContentProvider] --> IDX
    P4[InstalledPackProvider] --> IDX
    P5[RemoteContentProviderContract\nOffline Stub] -.-> IDX
    IDX --> UI[Editor DragonVault Panel]
    IDX --> CLI[engine-cli vault]
    IDX --> MCP[MCP vault.* Tools]
    IDX --> PKG[SelectivePackageClosure\nExport ONLY referenced assets]
    IDX --> LOCK[VaultProjectLockfile\nSemVer + Blake3 Pinning]
```

## 3. Metadata vs Payload Separation
- Indexing and browsing ONLY read `manifest.json` or lightweight `*.meta.json` sidecars.
- Heavy binary assets (meshes, textures, audio, VFX payloads) are **never** loaded during catalog browse or search (`gpu_payloads_loaded = 0`).
- **Variant vs Fork**: Variants set `base_asset_id` and store only sparse parameter overrides without duplicating base shaders, textures, or meshes.
