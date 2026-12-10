# DragonVault User Guide

## 1. Opening DragonVault in the Editor
In `engine-editor`, open the top **Window / Tools** menu and click **DragonVault — Content Library...**.

### Layout
- **Top Bar**: Live search bar, provider filters (`All`, `Official`, `Project`, `Installed`), Grid/List view toggle, Sort selector, and `Refresh`.
- **Left Sidebar**: Dynamic categories with live counts and `Favorites` filter.
- **Center Pane**: Content cards showing title, stable `ContentId`, category pill, and favorite star (`★`).
- **Right Inspector**: Full metadata, live engine compatibility check, transitive **Selective Packaging Closure** preview, and actions (`+ Add to Scene`, `Create Variant`).

## 2. Using DragonVault via CLI
```powershell
engine-cli vault list
engine-cli vault search celestial --category VFX
engine-cli vault inspect rde.official.vfx.celestial_wave
engine-cli vault dependencies rde.official.skill.charged_energy_attack
engine-cli vault validate path\to\pack.rdepack.json
engine-cli vault bench --out docs\benchmarks\mandato16_dragonvault_bench.json
```

## 3. Using DragonVault via MCP / AI Agents
Available MCP tools in `engine_ai`:
- `vault.search`
- `vault.list_categories`
- `vault.inspect`
- `vault.resolve_dependencies`
- `vault.validate`
- `vfx.create_variant`
- `skill.create_asset`

## 4. Importing reusable PBR materials

Open **DragonVault — Universal Content Library** in the destination project, select **Materials** and search for `PalermoAnime`. The Inspector shows the painted base color. **Importa nel progetto** copies the material’s three maps into `Content/MaterialPacks` and saves a material in `Saved/materials`. Select a mesh before importing to assign the material immediately. To import a single map, use the **Textures** category.

Base color uses sRGB. Tangent-space normals and packed metallic/roughness use linear samples. Roughness is in the green channel and metallic in the blue channel. The corresponding records appear in each material’s dependency list.

After adding or changing maps in an engine pack, regenerate its DragonVault catalog and commit the updated manifest with the source files.

```powershell
python tools/publish-material-pack.py content/MaterialPacks/PalermoAnime
```
