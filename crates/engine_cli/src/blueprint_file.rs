use anyhow::{bail, Context, Result};
use engine_scripting::{BlueprintGraph, CompileStatus};
use serde_json::{json, Value};
use std::io::BufReader;
use std::path::Path;

pub fn validate(path: &Path) -> Result<()> {
    let report = read_report(path)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report["valid"] == false {
        bail!("Blueprint validation failed for {}", path.display());
    }
    Ok(())
}

fn read_report(path: &Path) -> Result<Value> {
    let file = std::fs::File::open(path)
        .with_context(|| format!("Opening Blueprint {}", path.display()))?;
    let mut graph: BlueprintGraph = serde_json::from_reader(BufReader::new(file))
        .with_context(|| format!("Reading Blueprint {}", path.display()))?;

    Ok(build_report(&mut graph))
}

fn build_report(graph: &mut BlueprintGraph) -> Value {
    let graphs = graph.compile_hierarchy();
    let valid = graphs
        .iter()
        .all(|item| item.report.status != CompileStatus::Error);
    json!({
        "schema_version": 1,
        "blueprint": graph.name,
        "valid": valid,
        "graphs": graphs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_scripting::{BlueprintFunction, BlueprintNodeKind};

    #[test]
    fn reports_compilation_errors_in_nested_graphs() {
        let mut root = BlueprintGraph::new("Root");
        let mut nested = BlueprintGraph::new("Nested");
        nested.add_node(
            "Missing",
            [0.0; 2],
            BlueprintNodeKind::CallFunction {
                function_name: "Missing".into(),
            },
        );
        root.functions.push(BlueprintFunction {
            name: "Nested".into(),
            category: String::new(),
            is_pure: false,
            inputs: Vec::new(),
            outputs: Vec::new(),
            graph: Box::new(nested),
        });

        let outcome = build_report(&mut root);
        assert_eq!(outcome["valid"], false);
        let reports = &outcome["graphs"];
        assert_eq!(reports[0]["report"]["status"], "UpToDate");
        assert_eq!(reports[1]["path"], json!([["function", "Nested"]]));
        assert_eq!(reports[1]["report"]["status"], "Error");
    }
}

