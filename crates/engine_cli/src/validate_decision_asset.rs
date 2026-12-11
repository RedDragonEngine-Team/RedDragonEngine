use anyhow::Result;
use engine_gameplay::ai_framework::DecisionAsset;
use std::path::Path;

/// Parse and validate a decision asset without starting the editor or a game world.
pub fn validate(path: &Path) -> Result<()> {
    let asset = DecisionAsset::load(path).map_err(anyhow::Error::msg)?;
    println!("Valid decision asset '{}' ({})", asset.name, path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_gameplay::ai_framework::{DecisionAsset, DecisionModel};
    use std::fs;

    #[test]
    fn validates_json_and_ron_assets() {
        let asset = DecisionAsset::example_assets()
            .remove("BT_Guard_Default")
            .unwrap();
        let dir = std::env::temp_dir().join(format!("decision-asset-cli-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let json_path = dir.join("asset.json");
        let ron_path = dir.join("asset.ron");
        fs::write(&json_path, serde_json::to_string(&asset).unwrap()).unwrap();
        fs::write(&ron_path, ron::to_string(&asset).unwrap()).unwrap();
        assert!(validate(&json_path).is_ok());
        assert!(validate(&ron_path).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn reports_invalid_asset_schema() {
        let asset = DecisionAsset {
            schema_version: 99,
            name: "bad".into(),
            model: DecisionModel::BehaviorTree { branches: vec![] },
        };
        let path = std::env::temp_dir().join(format!("bad-decision-{}.json", uuid::Uuid::new_v4()));
        fs::write(&path, serde_json::to_string(&asset).unwrap()).unwrap();
        assert!(validate(&path).is_err());
        fs::remove_file(path).unwrap();
    }
}
