//! DragonFX Showcase 3.0 CLI Launcher & Dynamic Catalog Inspector (`engine-cli showcase`, Mandato 18 §38–§42).

use anyhow::Result;
use engine_assets::dragonvault::{open_default_dragonvault, VaultQuery};
use engine_render::niagara::dragonfx_ultra::VfxPhysicalSurface;
use serde_json::{json, Value};
use std::path::Path;

pub fn run_showcase(env_id: Option<&str>, list: bool) -> Result<()> {
    let cfg_path = Path::new("examples/dragonfx_showcase/showcase_config.json");
    let cfg_text = std::fs::read_to_string(cfg_path)?;
    let cfg: Value = serde_json::from_str(&cfg_text)?;
    let index = open_default_dragonvault(None)?;

    let envs = cfg
        .get("environments")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    if list || env_id.is_none() {
        let hero_page = index.search(&VaultQuery {
            tags: vec!["hero_vfx".to_string()],
            limit: 64,
            ..Default::default()
        });
        let surface_samples: Vec<Value> = [
            VfxPhysicalSurface::Metal,
            VfxPhysicalSurface::Wood,
            VfxPhysicalSurface::Glass,
            VfxPhysicalSurface::Water,
            VfxPhysicalSurface::Ice,
            VfxPhysicalSurface::Concrete,
        ]
        .iter()
        .map(|s| {
            let spec = s.resolve_impact_vfx(1.5, 65.0);
            json!({
                "surface": format!("{:?}", s),
                "vfx_id": spec.primary_vfx_id,
                "hit_stop_s": spec.hit_stop_s,
                "camera_shake": spec.camera_shake_amplitude,
            })
        })
        .collect();

        let out = json!({
            "showcase": cfg.get("showcase_name").and_then(|v| v.as_str()).unwrap_or("DragonFX Showcase 3.0"),
            "environments_count": envs.len(),
            "environments": envs.iter().filter_map(|e| e.get("id").and_then(|v| v.as_str())).collect::<Vec<_>>(),
            "dynamic_dragonvault_total_assets": index.len(),
            "hero_vfx_count": hero_page.total_matches,
            "categories": index.category_counts(),
            "surface_interaction_samples": surface_samples,
        });
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }

    let target = env_id.unwrap();
    let found = envs
        .iter()
        .find(|e| e.get("id").and_then(|v| v.as_str()) == Some(target))
        .ok_or_else(|| anyhow::anyhow!("Showcase environment '{}' not found", target))?;

    let filter = found.get("default_vault_filter");
    let q = VaultQuery {
        category: filter
            .and_then(|f| f.get("category"))
            .and_then(|v| v.as_str())
            .map(String::from),
        subcategory: filter
            .and_then(|f| f.get("subcategory"))
            .and_then(|v| v.as_str())
            .map(String::from),
        limit: 50,
        ..Default::default()
    };
    let page = index.search(&q);
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "active_environment": found,
            "matching_dragonvault_assets": page.total_matches,
            "sample_asset_ids": page.items.iter().take(10).map(|i| &i.id).collect::<Vec<_>>(),
        }))?
    );
    Ok(())
}
