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

    let mut graphs = Vec::new();
    let valid = compile_graph(&mut graph, &mut Vec::new(), &mut graphs);
    Ok(json!({
        "schema_version": 1,
        "blueprint": graph.name,
        "valid": valid,
        "graphs": graphs,
    }))
}

fn compile_graph(
    graph: &mut BlueprintGraph,
    path: &mut Vec<(String, String)>,
    reports: &mut Vec<Value>,
) -> bool {
    let report = graph.compile();
    let mut valid = report.status != CompileStatus::Error;
    reports.push(json!({ "path": path, "report": report }));

    for (kind, name, child) in graph
        .functions
        .iter_mut()
        .map(|f| ("function", &f.name, f.graph.as_mut()))
        .chain(
            graph
                .macros
                .iter_mut()
                .map(|m| ("macro", &m.name, m.graph.as_mut())),
        )
        .chain(
            graph
                .extra_graphs
                .iter_mut()
                .map(|g| ("event_graph", &g.name, g.graph.as_mut())),
        )
    {
        path.push((kind.to_owned(), name.clone()));
        valid &= compile_graph(child, path, reports);
        path.pop();
    }
    valid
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

        let mut reports = Vec::new();
        assert!(!compile_graph(&mut root, &mut Vec::new(), &mut reports));
        assert_eq!(reports[0]["report"]["status"], "UpToDate");
        assert_eq!(reports[1]["path"], json!([["function", "Nested"]]));
        assert_eq!(reports[1]["report"]["status"], "Error");
    }
}

