# Universal Content Asset Format (`ContentMetadata` & Declarative Payloads)

## 1. Stable Namespaced `ContentId`
Every asset is identified independently of its physical file path using dot-separated segments (`3..N` alphanumeric/underscore/hyphen segments, no `..`, `/`, or `\`):
- Official: `rde.official.vfx.celestial_wave`, `rde.official.skill.charged_energy_attack`, `rde.official.vfx_material.anime_energy`
- Project: `project.demo.vfx.plasma_wave`
- User / Pack: `author.pack.vfx.custom_slash`

## 2. Catalog Manifest (`manifest.json`)
`VaultDirectoryManifest` stores lightweight `ContentMetadata` records:
- Identity: `id`, `content_type`, `schema_version`, `version` (SemVer), `revision`, `cooked_format_version`
- Presentation: `title`, `short_description`, `description`, `category`, `subcategory`, `tags`
- Governance: `author`, `publisher`, `license`, `attributions`, `provenance`
- Compatibility & Graph: `min_engine_version`, `required_capabilities`, `dependencies`, `base_asset_id`
- Integrity & Location: `content_hash`, `size_bytes`, `payload_path`

## 3. Standalone Official Content Layout
All 34 official assets live on disk under `content/official/` and are editable without recompiling Rust:
- `content/official/vfx/*.vfx.json` (8 official VFX showcases + variants)
- `content/official/skills/*.skill.json` (8 official generic Skills)
- `content/official/materials/*.vfxmat.json` (12 official VFX materials sharing base shaders)
- `content/official/modules/*.vfxmod.json` (6 reusable VFX module definitions)
