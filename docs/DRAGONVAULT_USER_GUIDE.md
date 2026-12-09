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
