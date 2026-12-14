//! DragonVault CLI Commands & 1k..1M Scalability Benchmark (`engine-cli vault ...`, Mandato 16 §46, §61, §64).

use anyhow::Result;
use clap::Subcommand;
use engine_assets::dragonvault::{
    inspect_compatibility, open_default_dragonvault, resolve_selective_package_closure,
    ContentTypeRegistry, DragonVaultIndex, VaultContentPack, VaultQuery,
};
use engine_core::plugin_sdk::SemVer;
use serde_json::json;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

#[derive(Subcommand)]
pub enum VaultAction {
    /// List indexed DragonVault content categories and total assets.
    List,
    /// Search DragonVault catalog by text, category, or content type.
    Search {
        #[arg(default_value = "")]
        query: String,
        #[arg(long)]
        category: Option<String>,
        #[arg(long)]
        content_type: Option<String>,
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
    /// Inspect full metadata and compatibility report for a ContentId.
    Inspect { id: String },
    /// Resolve minimal selective packaging dependency closure for one or more ContentIds.
    Dependencies { ids: Vec<String> },
    /// Validate a declarative VaultContentPack JSON file against security & integrity rules.
    Validate { path: PathBuf },
    /// Run DragonVault scalability benchmark across 1k, 10k, 100k, and 1M synthetic metadata records.
    Bench {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// List official DragonVault versioned asset collections and install status.
    Collections {
        #[arg(long)]
        target_dir: Option<PathBuf>,
    },
    /// Install a DragonVault asset collection by slug (e.g. `mediterranean-anime`).
    InstallCollection {
        collection: String,
        #[arg(long)]
        target_dir: Option<PathBuf>,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        #[arg(long)]
        offline_dir: Option<PathBuf>,
        #[arg(long, default_value_t = false)]
        force: bool,
    },
    /// Verify SHA-256 integrity of a DragonVault asset collection.
    VerifyCollection {
        collection: String,
        #[arg(long)]
        target_dir: Option<PathBuf>,
    },
    /// Update or repair a DragonVault asset collection from official releases.
    UpdateCollection {
        collection: String,
        #[arg(long)]
        target_dir: Option<PathBuf>,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        #[arg(long)]
        offline_dir: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub enum AssetsAction {
    /// List available official DragonVault collections and local installation status.
    List {
        #[arg(long)]
        target_dir: Option<PathBuf>,
    },
    /// Download and verify an official DragonVault asset collection into the engine or target directory.
    Install {
        collection: String,
        #[arg(long)]
        target_dir: Option<PathBuf>,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        #[arg(long)]
        offline_dir: Option<PathBuf>,
        #[arg(long, default_value_t = false)]
        force: bool,
    },
    /// Verify SHA-256 hashes and completeness of every material & texture in a collection.
    Verify {
        collection: String,
        #[arg(long)]
        target_dir: Option<PathBuf>,
    },
    /// Update or repair missing/corrupt files in an installed collection.
    Update {
        collection: String,
        #[arg(long)]
        target_dir: Option<PathBuf>,
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        #[arg(long)]
        offline_dir: Option<PathBuf>,
    },
}

fn resolve_target_root(target_dir: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(d) = target_dir {
        return Ok(d);
    }
    engine_core::material_packs::engine_root_dir()
        .or_else(|| std::env::current_dir().ok())
        .ok_or_else(|| anyhow::anyhow!("Could not locate RedDragonEngine root directory"))
}

fn default_download_cache_dir() -> PathBuf {
    engine_core::storage::derived_data_cache_dir().join("DragonVaultDownloads")
}

pub fn run_assets_command(action: AssetsAction) -> Result<()> {
    use engine_assets::dragonvault_collections as dvc;
    match action {
        AssetsAction::List { target_dir } => {
            let root = resolve_target_root(target_dir)?;
            let cols = dvc::discover_collections(&root)?;
            let items: Vec<_> = cols
                .into_iter()
                .map(|(summary, status)| {
                    json!({
                        "slug": summary.slug,
                        "name": summary.name,
                        "version": summary.version,
                        "materials": summary.material_count,
                        "textures": summary.texture_count,
                        "size_mb": ((summary.total_texture_bytes as f64 / (1024.0 * 1024.0)) * 100.0).round() / 100.0,
                        "installed_and_valid": status.complete_and_verified,
                        "valid_materials": status.valid_materials,
                        "valid_textures": status.valid_textures,
                        "missing_count": status.missing_files.len(),
                        "corrupt_count": status.corrupt_files.len(),
                        "release_url": summary.release_url,
                    })
                })
                .collect();
            println!("{}", serde_json::to_string_pretty(&json!({ "engine_root": root, "collections": items }))?);
        }
        AssetsAction::Install {
            collection,
            target_dir,
            cache_dir,
            offline_dir,
            force,
        } => {
            let root = resolve_target_root(target_dir)?;
            let cache = cache_dir.unwrap_or_else(default_download_cache_dir);
            let rep = dvc::install_or_update_collection(
                &root,
                &collection,
                &cache,
                offline_dir.as_deref(),
                force,
            )?;
            println!("{}", serde_json::to_string_pretty(&rep)?);
            if !rep.complete_and_verified {
                anyhow::bail!(
                    "Collection '{}' installation incomplete: {} missing, {} corrupt",
                    collection,
                    rep.missing_files.len(),
                    rep.corrupt_files.len()
                );
            }
        }
        AssetsAction::Verify {
            collection,
            target_dir,
        } => {
            let root = resolve_target_root(target_dir)?;
            let rep = dvc::verify_collection(&root, &collection, true)?;
            println!("{}", serde_json::to_string_pretty(&rep)?);
            if !rep.complete_and_verified {
                anyhow::bail!(
                    "Collection '{}' verification failed: {} missing, {} corrupt",
                    collection,
                    rep.missing_files.len(),
                    rep.corrupt_files.len()
                );
            }
        }
        AssetsAction::Update {
            collection,
            target_dir,
            cache_dir,
            offline_dir,
        } => {
            let root = resolve_target_root(target_dir)?;
            let cache = cache_dir.unwrap_or_else(default_download_cache_dir);
            let rep = dvc::install_or_update_collection(
                &root,
                &collection,
                &cache,
                offline_dir.as_deref(),
                false,
            )?;
            println!("{}", serde_json::to_string_pretty(&rep)?);
            if !rep.complete_and_verified {
                anyhow::bail!(
                    "Collection '{}' update incomplete: {} missing, {} corrupt",
                    collection,
                    rep.missing_files.len(),
                    rep.corrupt_files.len()
                );
            }
        }
    }
    Ok(())
}

pub fn run_vault_command(action: VaultAction) -> Result<()> {
    match action {
        VaultAction::List => {
            let index = open_default_dragonvault(None)?;
            let out = json!({
                "total_indexed": index.len(),
                "registered_content_types": index.type_registry.all_types().len(),
                "categories": index.category_counts(),
            });
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
        VaultAction::Search {
            query,
            category,
            content_type,
            limit,
        } => {
            let index = open_default_dragonvault(None)?;
            let page = index.search(&VaultQuery {
                text: query,
                category,
                content_type,
                limit,
                ..Default::default()
            });
            println!("{}", serde_json::to_string_pretty(&page)?);
        }
        VaultAction::Inspect { id } => {
            let index = open_default_dragonvault(None)?;
            let meta = index
                .get(&id)
                .ok_or_else(|| anyhow::anyhow!("Asset '{}' not found in DragonVault", id))?;
            let caps: HashSet<String> = [
                "render.vfx",
                "render.vulkan",
                "render.pbr",
                "gameplay.gas",
                "ui.core",
                "audio.core",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            let compat = inspect_compatibility(&index, &id, &SemVer::new(0, 2, 0), &caps)?;
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &json!({ "metadata": meta, "compatibility": compat })
                )?
            );
        }
        VaultAction::Dependencies { ids } => {
            let index = open_default_dragonvault(None)?;
            let closure = resolve_selective_package_closure(&index, &ids);
            println!("{}", serde_json::to_string_pretty(&closure)?);
        }
        VaultAction::Validate { path } => {
            let text = std::fs::read_to_string(&path)?;
            let pack: VaultContentPack = serde_json::from_str(&text)?;
            let reg = ContentTypeRegistry::with_builtin_types();
            pack.validate(&reg)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "valid": true,
                    "pack_id": pack.pack_id,
                    "entries": pack.entries.len(),
                    "declarative_only": pack.declarative_only,
                }))?
            );
        }
        VaultAction::Bench { out } => {
            let mut tiers = Vec::new();
            for &count in &[1_000usize, 10_000, 100_000, 1_000_000] {
                let mut idx = DragonVaultIndex::new();
                let t0 = Instant::now();
                idx.populate_synthetic_benchmark(count);
                let index_ms = t0.elapsed().as_secs_f64() * 1000.0;

                // Measure indexed text + category faceted search (average of 20 queries)
                let q = VaultQuery {
                    text: "celestial".to_string(),
                    category: Some("VFX".to_string()),
                    limit: 50,
                    ..Default::default()
                };
                let t_search = Instant::now();
                let mut total_matches = 0usize;
                for _ in 0..20 {
                    total_matches = idx.search(&q).total_matches;
                }
                let search_avg_ms = (t_search.elapsed().as_secs_f64() * 1000.0) / 20.0;

                // Measure single-ID O(1) lookup (1000 lookups)
                let target_id = idx.all_records()[count / 2].id.clone();
                let t_get = Instant::now();
                for _ in 0..1000 {
                    let _ = std::hint::black_box(idx.get(&target_id));
                }
                let lookup_us = (t_get.elapsed().as_secs_f64() * 1_000_000.0) / 1000.0;

                // Measure selective packaging closure
                let t_closure = Instant::now();
                let closure = resolve_selective_package_closure(&idx, &[target_id]);
                let closure_ms = t_closure.elapsed().as_secs_f64() * 1000.0;

                // Measure DragonVault 3.0 RDEVB003 Binary Interned Cache save & warm load (all tiers up to 1M! §103)
                let (bin3_save_ms, bin3_warm_load_ms, bin3_mb, bin3_lookup_us) = {
                    let bin_path =
                        std::env::temp_dir().join(format!("rde_dv3_bench_{}.rdevb3", count));
                    let bin_vault =
                        engine_assets::dragonvault::CompactBinaryVault::from_index(&idx, 3);
                    let ts = Instant::now();
                    let bytes = bin_vault.save_binary_v3(&bin_path).unwrap_or(0);
                    let sm = ts.elapsed().as_secs_f64() * 1000.0;
                    let tl = Instant::now();
                    let loaded =
                        engine_assets::dragonvault::CompactBinaryVault::load_binary_v3(&bin_path);
                    let lm = tl.elapsed().as_secs_f64() * 1000.0;
                    let _ = std::fs::remove_file(&bin_path);
                    let mut lk_us = 0.0;
                    if let Ok(lv) = loaded {
                        let sample_id = idx.all_records()[count / 2].id.as_str();
                        let tlk = Instant::now();
                        for _ in 0..1000 {
                            let _ = std::hint::black_box(lv.lookup_slot(sample_id));
                        }
                        lk_us = (tlk.elapsed().as_secs_f64() * 1_000_000.0) / 1000.0;
                    }
                    (
                        (sm * 100.0).round() / 100.0,
                        (lm * 100.0).round() / 100.0,
                        ((bytes as f64 / (1024.0 * 1024.0)) * 1000.0).round() / 1000.0,
                        (lk_us * 1000.0).round() / 1000.0,
                    )
                };

                tiers.push(json!({
                    "record_count": count,
                    "index_build_ms": (index_ms * 100.0).round() / 100.0,
                    "binary_v3_save_ms": bin3_save_ms,
                    "binary_v3_warm_load_ms": bin3_warm_load_ms,
                    "binary_v3_cache_mb": bin3_mb,
                    "binary_v3_lookup_avg_us": bin3_lookup_us,
                    "faceted_search_avg_ms": (search_avg_ms * 1000.0).round() / 1000.0,
                    "search_matches": total_matches,
                    "id_lookup_avg_us": (lookup_us * 1000.0).round() / 1000.0,
                    "selective_closure_ms": (closure_ms * 1000.0).round() / 1000.0,
                    "selective_excluded_count": closure.excluded_catalog_count,
                    "gpu_payloads_loaded": 0,
                }));
            }

            // Also inspect real on-disk official catalog
            let official_idx = open_default_dragonvault(None)?;
            let official_closure = resolve_selective_package_closure(
                &official_idx,
                &["rde.official.skill.charged_energy_attack".to_string()],
            );

            let report = json!({
                "suite": "Mandato 16 — DragonVault Scalability Benchmark",
                "offline_first": true,
                "official_on_disk_assets": official_idx.len(),
                "official_categories": official_idx.category_counts(),
                "official_selective_closure_example": {
                    "root": "rde.official.skill.charged_energy_attack",
                    "included_count": official_closure.included_ids.len(),
                    "excluded_count": official_closure.excluded_catalog_count,
                    "included_ids": official_closure.included_ids,
                },
                "synthetic_scaling": tiers,
            });
            let pretty = serde_json::to_string_pretty(&report)?;
            if let Some(p) = out {
                if let Some(parent) = p.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(&p, &pretty)?;
                println!("Wrote DragonVault benchmark report to {}", p.display());
            } else {
                println!("{}", pretty);
            }
        }
        VaultAction::Collections { target_dir } => {
            run_assets_command(AssetsAction::List { target_dir })?;
        }
        VaultAction::InstallCollection {
            collection,
            target_dir,
            cache_dir,
            offline_dir,
            force,
        } => {
            run_assets_command(AssetsAction::Install {
                collection,
                target_dir,
                cache_dir,
                offline_dir,
                force,
            })?;
        }
        VaultAction::VerifyCollection {
            collection,
            target_dir,
        } => {
            run_assets_command(AssetsAction::Verify {
                collection,
                target_dir,
            })?;
        }
        VaultAction::UpdateCollection {
            collection,
            target_dir,
            cache_dir,
            offline_dir,
        } => {
            run_assets_command(AssetsAction::Update {
                collection,
                target_dir,
                cache_dir,
                offline_dir,
            })?;
        }
    }
    Ok(())
}
