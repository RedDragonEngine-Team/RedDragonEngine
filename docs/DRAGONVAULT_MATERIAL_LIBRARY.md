# DragonVault Universal Material Library — Official Architecture & Publishing Guide

> **Version**: 1.0.0 (`Mandato 68-LIB`)  
> **Scope**: Engine-wide official PBR material collections, GitHub Releases binary distribution, SHA-256 verification, Editor Asset Browser integration, project-local variants, and selective standalone packaging.

---

## 1. Purpose & Separation Rule

**DragonVault** stores generic, reusable, versioned PBR material collections inside the RedDragonEngine repository so **any game or tool project** can consume production-ready materials without duplicating source folders or depending on any specific game project or developer workstation.

- **Engine generic assets**: live under `assets/DragonVault/Materials/Collections/<CollectionDir>/`.
- **Project overrides & instances**: live inside each project (`<Project>/Saved/materials/` or `<Project>/Content/materials/`) referencing `parent_material` (`dragonvault.material.<collection>.<cat>.<slug>`). Editing or tinting a material inside a game project **never** mutates the shared DragonVault master collection.
- **No game-specific coupling**: architectural inspiration / provenance (e.g. Mediterranean urban architecture) may be recorded in descriptive metadata, but engine code and library paths must never require a specific game repository.

---

## 2. Official Directory Hierarchy

```text
assets/
└── DragonVault/
    └── Materials/
        ├── collections.json                          # Registry of all official collections (Git-tracked)
        └── Collections/
            └── MediterraneanAnime/                   # Official Collection #1 (slug: mediterranean-anime)
                ├── Facades/                          # *.mat.json (Git) + *.png (GitHub Release ZIP)
                ├── Stone/
                ├── Concrete/
                ├── Roads/
                ├── Sidewalks/
                ├── Wood/
                ├── Metals/
                ├── Roofs/
                ├── Manifest/
                │   ├── collection.json               # Full asset manifest, PBR params, SHA-256 hashes & archive URLs
                │   └── registry_index.json           # Lightweight browsing index
                └── Licenses/
                    └── LICENSE.md                    # Collection licensing & attribution terms
```

Future collections follow the exact same layout under `assets/DragonVault/Materials/Collections/<PascalCaseCollectionName>/` with optional category folders (`Interiors/`, `Fabrics/`, `Terrain/`, `Vegetation/`, `Decals/`, `Emissive/`, `Characters/`, `Vehicles/`, `Special/`).

---

## 3. Naming Conventions & Stable Asset IDs

Every official material uses a globally unique, path-independent dot-separated `ContentId`:

```text
dragonvault.material.<collection_slug>.<category_slug>.<material_slug>
```

Examples from `mediterranean-anime` (`v1.0.0`):
- `dragonvault.material.mediterranean.facade.sicilian_ochre_plaster`
- `dragonvault.material.mediterranean.stone.calcarenite_tuff_masonry`
- `dragonvault.material.mediterranean.concrete.smooth_concrete`
- `dragonvault.material.mediterranean.road.worn_urban_asphalt`
- `dragonvault.material.mediterranean.sidewalk.basole_sidewalk_paving`
- `dragonvault.material.mediterranean.wood.green_shutter_painted_wood`
- `dragonvault.material.mediterranean.metal.black_painted_iron`
- `dragonvault.material.mediterranean.roof.traditional_sicilian_coppi`

Rules:
- Lowercase ASCII alphanumeric + `_` only (`ContentId::parse` rejects whitespace, path separators, drive letters, and `..`).
- `legacy_id` (e.g. `fac005_sicilian_ochre_plaster`) may be retained in `Manifest/collection.json` for backward-compatible scene/binding migration.

---

## 4. PBR Texture Specifications & Asset Lifecycle

### Map Channels & Color Spaces
| Map Suffix | Channels | Color Space | Recommended Resolution | Purpose |
|---|---|---|---|---|
| `*_basecolor.png` | RGB (sRGB) | `sRGB` | `2048 × 2048` | Unlit / de-lighted diffuse albedo |
| `*_normal.png` | XYZ tangent | `Linear` (`OpenGL +Y`) | `2048 × 2048` | Unit-normalized tangent-space normal map |
| `*_orm.png` | `R=AO, G=Roughness, B=Metallic` | `Linear` | `1024 × 1024` | Packed PBR surface response |
| `*_height.png` | Grayscale | `Linear` | `1024 × 1024` (optional) | High-relief parallax / height displacement |

### Clear Distinction of Asset Forms
1. **Original artist sources** (`2K` photo/concept inputs): kept separately with original creators; **never** required by engine users to use finished collections.
2. **Distributed runtime textures** (`*.png` in collection category ZIPs): curated, seamless, SHA-256 verified masters (`2048×2048` BaseColor/Normal, `1024×1024` ORM/Height).
3. **GPU-compressed runtime formats** (`BC1` / `BC5` / `BC7`): uploaded & transcoded cleanly with mipmaps and texture residency budgeting (`Low / Medium / High / Ultra`).
4. **Local `.etex` Derived Data Cache (DDC)**: machine-local binary cache generated automatically on demand; **never** committed to Git or Release archives.
5. **Project Variants (`*.mat.json`)**: lightweight local JSON instances referencing `parent_material` with overridden colors, roughness, UV tiling scale, or shader graphs.
6. **LOD / Quality Profiles**: handled through mipmap streaming & GPU residency limits — **never** duplicate full texture sets per quality preset.

---

## 5. Distribution Strategy (Git + GitHub Releases)

Keeping > 1 GB of PNG binaries inside standard Git commits bloats every clone permanently. Instead:

- **Git (`main`) tracks**:
  - `assets/DragonVault/Materials/collections.json`
  - `Collections/*/Manifest/*.json`
  - `Collections/*/Licenses/LICENSE.md`
  - `Collections/*/<Category>/*.mat.json`
- **GitHub Releases hosts**:
  - Versioned category `.zip` archives (`<slug>-v<semver>-<category>.zip`), tagged `dragonvault-<slug>-v<semver>`
  - `collection.json` and `SHA256SUMS.txt`
- **`.gitignore`** explicitly excludes `assets/DragonVault/Materials/Collections/**/*.{png,etex,zip}` and `.installed_state.json`.

This provides **zero paid storage fees**, fast incremental per-category downloads, full SHA-256 integrity checks, and clean offline caching.

---

## 6. CLI Commands (Workstation Recovery, Verification & Updates)

All commands are implemented in `engine-cli` (`crates/engine_cli/src/vault_cmd.rs`):

```powershell
# 1. List available DragonVault collections & local verification status
target\release\engine-cli.exe assets list

# 2. Download, extract, and SHA-256 verify all categories of a collection
target\release\engine-cli.exe assets install mediterranean-anime

# 3. Verify every .mat.json and PNG against Manifest/collection.json SHA-256 hashes
target\release\engine-cli.exe assets verify mediterranean-anime

# 4. Update or repair only missing / corrupted archives without re-downloading valid ones
target\release\engine-cli.exe assets update mediterranean-anime
```

Optional flags:
- `--target-dir <path>`: install/verify against a specific engine root (`RDE_ENGINE_ROOT` is also honored automatically).
- `--cache-dir <path>`: override local download ZIP cache directory.
- `--offline-dir <path>`: install/repair offline from pre-downloaded `.zip` files.
- `--force`: force re-extraction of all archives.

---

## 7. Editor, Runtime & Selective Standalone Packaging

1. **Editor DragonVault Asset Browser** (`Tools -> DragonVault`):
   - Automatically indexes all official collections via `open_default_dragonvault`.
   - Supports search by name/tag/category, badge inspection (`BaseColor 2K · Normal 2K · ORM 1K`), direct **"Importa nel progetto"** (`Saved/materials/<slug>.mat.json`), and **"+ Variante"** (`create_variant_in_project`).
2. **Runtime & PIE**:
   - Texture lookup falls back cleanly via `engine_core::material_packs::resolve_engine_texture` so DragonVault assets work immediately without copying gigabytes into project folders.
3. **Selective Standalone Packaging** (`engine-cli package-world` / Editor Packager):
   - Collects only materials referenced by scene entities, meshes, and project material libraries (`Saved/materials/`, `Content/materials/`).
   - Resolves DragonVault texture maps automatically and copies **only** the textures needed by the packaged game into `Content/Textures/Packaged/` (rewriting `game.materials.json` to portable relative paths).
   - Standalone builds never include unused collection assets and never depend on the engine directory at runtime.

---

## 8. Adding a New Official Collection (Checklist)

1. Choose a descriptive `slug` (e.g. `industrial-metalwork`) and `SemVer` (`1.0.0`).
2. Organize materials under `assets/DragonVault/Materials/Collections/<CollectionName>/<Category>/` using semantic category folders (`Architectural`, `Natural`, `Industrial`, `Metals`, `Interiors`, `Fabrics`, `Terrain`, `Vegetation`, `Decals`, `Emissive`, `Characters`, `Vehicles`, etc.).
3. Assign globally unique `dragonvault.material.<short_collection>.<category>.<name>` IDs.
4. Populate `Manifest/collection.json` (resolutions, color spaces, OpenGL +Y normal convention, physical scale in meters, provenance, license, exact SHA-256 of every `.mat.json` and `.png`).
5. Package category `.zip` archives using `ZIP_DEFLATED`, record archive SHA-256s in `Manifest/collection.json` + `SHA256SUMS.txt`.
6. Register the collection in `assets/DragonVault/Materials/collections.json` and include `Licenses/LICENSE.md`.
7. Publish the tag `dragonvault-<slug>-v<semver>` as a GitHub Release on `RedDragonEngine-Team/RedDragonEngine`.
8. Test on a clean isolated workspace using `engine-cli assets install <slug> --target-dir <clean_dir>` and `engine-cli assets verify <slug> --target-dir <clean_dir>`.
