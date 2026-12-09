# DragonVault Content Pack Format (`VaultContentPack`)

## 1. Structure
A `VaultContentPack` is a self-describing, declarative JSON archive containing:
- `schema_version` (`1`)
- `pack_id` (valid `ContentId`, e.g. `author.demo.pack.energy_starter`)
- `display_name`, `version` (SemVer), `author`, `license`, `min_engine_version`
- `declarative_only: bool` (MUST be `true` for standard pack import)
- `entries: Vec<VaultPackEntry>` (each entry pairs `ContentMetadata`, a safe `relative_payload_path`, and `payload_json`)
- `integrity_hash`: deterministic `blake3` hash over pack metadata and all entry hashes

## 2. Security & Transactional Installation
`VaultContentPack::validate` and `install_transactional` treat all external packs as untrusted:
1. Rejects `declarative_only == false` (zero arbitrary native code execution).
2. Rejects any `..`, leading `/`, or leading `\` in `pack_id`, `ContentId`, or `relative_payload_path`.
3. Enforces per-type `max_payload_bytes` limits from `ContentTypeRegistry` (e.g. 16 MB for JSON VFX/UI, up to 512 MB for binary 3D models/terrains).
4. Verifies `blake3` `integrity_hash` before staging.
5. Extracts into `.staging_<pack_id>`, writes `manifest.json`, and atomically swaps into the target directory; failures leave existing packs untouched.
