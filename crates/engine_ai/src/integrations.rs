//! One-click AI Client Configuration Generators & Local LLM Agent Templates.
//! Generates ready-to-use MCP & OpenAI Tool-Calling configs for:
//! - Google Antigravity (`mcp_config.json`)
//! - Claude Code (`.mcp.json`)
//! - OpenAI Codex (`~/.codex/config.toml`)
//! - LM Studio (`~/.lmstudio/mcp.json`)
//! - Unsloth / Ollama / vLLM / LM Studio Python Tool-Calling Agent (`unsloth_lmstudio_agent.py`)

use serde_json::json;
use std::path::{Path, PathBuf};

/// Normalize a Windows/POSIX executable path using forward slashes so JSON/TOML configs are always valid.
pub fn normalize_exe_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Resolve the best available `engine-cli.exe` path relative to workspace root or current executable.
pub fn detect_cli_exe(workspace_root: &Path) -> PathBuf {
    let release = workspace_root
        .join("target")
        .join("release")
        .join("engine-cli.exe");
    if release.exists() {
        return release;
    }
    let debug = workspace_root
        .join("target")
        .join("debug")
        .join("engine-cli.exe");
    if debug.exists() {
        return debug;
    }
    if let Ok(cur) = std::env::current_exe() {
        if let Some(dir) = cur.parent() {
            let sibling = dir.join("engine-cli.exe");
            if sibling.exists() {
                return sibling;
            }
        }
    }
    debug
}

/// Ready-to-use Google Antigravity MCP config (`mcp_config.json`).
pub fn antigravity_mcp_json(cli_exe: &Path, bridge_addr: &str) -> String {
    let exe = normalize_exe_path(cli_exe);
    let doc = json!({
        "mcpServers": {
            "rust-vulkan-engine": {
                "command": exe,
                "args": ["--addr", bridge_addr, "mcp-stdio"],
                "env": {}
            }
        }
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// Ready-to-use Claude Code project `.mcp.json` (auto-discovered by Claude Code in the workspace!).
pub fn claude_code_mcp_json(cli_exe: &Path, bridge_addr: &str) -> String {
    let exe = normalize_exe_path(cli_exe);
    let doc = json!({
        "mcpServers": {
            "rust-vulkan-engine": {
                "type": "stdio",
                "command": exe,
                "args": ["--addr", bridge_addr, "mcp-stdio"]
            }
        }
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// Ready-to-use OpenAI Codex CLI config snippet (`~/.codex/config.toml`).
pub fn codex_config_toml(cli_exe: &Path, bridge_addr: &str) -> String {
    let exe = normalize_exe_path(cli_exe);
    format!(
        "# Add this block to ~/.codex/config.toml\n\
         [mcp_servers.rust_vulkan_engine]\n\
         command = \"{}\"\n\
         args = [\"--addr\", \"{}\", \"mcp-stdio\"]\n\
         startup_timeout_sec = 15\n\
         tool_timeout_sec = 60\n",
        exe, bridge_addr
    )
}

/// Ready-to-use LM Studio MCP config (`~/.lmstudio/mcp.json`) supporting both Streamable HTTP and stdio.
pub fn lmstudio_mcp_json(cli_exe: &Path, bridge_addr: &str) -> String {
    let exe = normalize_exe_path(cli_exe);
    let doc = json!({
        "mcpServers": {
            "rust-vulkan-engine": {
                "url": format!("http://{}/mcp", bridge_addr)
            },
            "rust-vulkan-engine-stdio": {
                "command": exe,
                "args": ["--addr", bridge_addr, "mcp-stdio"]
            }
        }
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// Zero-dependency Python 3 tool-calling agent script for **LM Studio**, **Unsloth**, **Ollama**, and **vLLM**.
/// Uses the Engine's live `/openai/tools` and `/openai/tool_call` HTTP endpoints directly!
pub fn unsloth_lmstudio_python_agent(bridge_addr: &str) -> String {
    format!(
        r#"#!/usr/bin/env python3
"""
Zero-Dependency Local LLM Agent for Rust + Vulkan Engine
Works out-of-the-box with:
  - LM Studio   : --llm-url http://127.0.0.1:1234/v1  --model local-model
  - Ollama      : --llm-url http://127.0.0.1:11434/v1 --model qwen2.5:7b
  - Unsloth/vLLM: --llm-url http://127.0.0.1:8000/v1  --model unsloth/Qwen2.5-7B-Instruct

Usage:
  python unsloth_lmstudio_agent.py "Create a dramatic nighttime courtyard with 3 warm point lights"
  python unsloth_lmstudio_agent.py   # interactive REPL mode
"""

import argparse
import json
import sys
import urllib.request
import urllib.error


def http_json(url: str, payload=None, timeout: int = 120):
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    req = urllib.request.Request(
        url,
        data=data,
        headers={{"Content-Type": "application/json", "Accept": "application/json"}},
        method="POST" if data is not None else "GET",
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def run_agent(engine_url: str, llm_url: str, model: str, user_prompt: str, max_steps: int = 8):
    # 1. Fetch live OpenAI-compatible tool schemas + scene snapshot from the Vulkan Engine
    tools = http_json(f"{{engine_url}}/openai/tools").get("tools", [])
    scene = http_json(f"{{engine_url}}/resources/scene")

    messages = [
        {{
            "role": "system",
            "content": (
                "You are an expert 3D Game Engine AI assistant controlling a live Rust + Vulkan 1.3 Engine. "
                "Use the provided tools to spawn actors, lights, materials, edit BP_ThirdPersonCharacter variables, "
                "tune GI lighting, and inspect the scene. Keep answers concise.\n"
                f"Current scene summary: level={{scene.get('level')}}, entities={{scene.get('entity_count')}}, "
                f"blueprints={{scene.get('blueprints')}}."
            ),
        }},
        {{"role": "user", "content": user_prompt}},
    ]

    for step in range(max_steps):
        resp = http_json(
            f"{{llm_url.rstrip('/')}}/chat/completions",
            {{
                "model": model,
                "messages": messages,
                "tools": tools,
                "tool_choice": "auto",
                "temperature": 0.2,
            }},
        )
        msg = resp["choices"][0]["message"]
        messages.append(msg)

        tool_calls = msg.get("tool_calls") or []
        if not tool_calls:
            print("\n[AI]:", msg.get("content", "(done)"))
            return

        for tc in tool_calls:
            fn = tc["function"]["name"]
            raw_args = tc["function"].get("arguments", "{{}}")
            args = json.loads(raw_args) if isinstance(raw_args, str) else raw_args
            print(f"  -> [Tool #{{step + 1}}] {{fn}}({{json.dumps(args)}})")
            result = http_json(
                f"{{engine_url}}/openai/tool_call",
                {{"name": fn, "arguments": args, "agent_id": f"local-llm:{{model}}"}},
            )
            messages.append(
                {{
                    "role": "tool",
                    "tool_call_id": tc.get("id", fn),
                    "name": fn,
                    "content": json.dumps(result),
                }}
            )

    print("\n[AI]: Reached max tool steps.")


def main():
    p = argparse.ArgumentParser(description="Local LLM (LM Studio / Unsloth / Ollama) Agent for Rust Vulkan Engine")
    p.add_argument("prompt", nargs="*", help="Prompt to execute (omit for interactive mode)")
    p.add_argument("--engine-url", default="http://{bridge}", help="Live Engine HTTP/MCP bridge URL")
    p.add_argument("--llm-url", default="http://127.0.0.1:1234/v1", help="OpenAI-compatible LLM server URL")
    p.add_argument("--model", default="local-model", help="Model name loaded in LM Studio / Unsloth / Ollama")
    args = p.parse_args()

    try:
        health = http_json(f"{{args.engine_url}}/health")
        print(f"Connected to Engine: {{health.get('engine')}} | Level: {{health.get('level')}} | Tools: {{health.get('tools_count')}}")
    except Exception as exc:
        print(f"ERROR: Cannot reach live Engine at {{args.engine_url}} ({{exc}})")
        print("Start engine-editor.exe (or `engine-cli serve-http`) first!")
        sys.exit(1)

    if args.prompt:
        run_agent(args.engine_url, args.llm_url, args.model, " ".join(args.prompt))
    else:
        print("Interactive mode — type a command (or 'exit' to quit):")
        while True:
            try:
                line = input("\nYou> ").strip()
            except (EOFError, KeyboardInterrupt):
                break
            if not line or line.lower() in ("exit", "quit"):
                break
            run_agent(args.engine_url, args.llm_url, args.model, line)


if __name__ == "__main__":
    main()
"#,
        bridge = bridge_addr
    )
}

/// Write all ready-to-use AI client config files into the workspace:
/// - `<root>/.mcp.json` (auto-discovered by Claude Code)
/// - `<root>/ai_configs/antigravity_mcp.json`
/// - `<root>/ai_configs/claude_mcp.json`
/// - `<root>/ai_configs/codex_config.toml`
/// - `<root>/ai_configs/lmstudio_mcp.json`
/// - `<root>/ai_configs/unsloth_lmstudio_agent.py`
/// - `<root>/ai_configs/README.md`
pub fn write_all_ai_configs(
    workspace_root: &Path,
    cli_exe: &Path,
    bridge_addr: &str,
) -> anyhow::Result<Vec<PathBuf>> {
    let ai_dir = workspace_root.join("ai_configs");
    std::fs::create_dir_all(&ai_dir)?;

    let mut written = Vec::new();

    let claude_root = workspace_root.join(".mcp.json");
    let claude_json = claude_code_mcp_json(cli_exe, bridge_addr);
    std::fs::write(&claude_root, &claude_json)?;
    written.push(claude_root);

    let files: Vec<(&str, String)> = vec![
        ("antigravity_mcp.json", antigravity_mcp_json(cli_exe, bridge_addr)),
        ("claude_mcp.json", claude_json),
        ("codex_config.toml", codex_config_toml(cli_exe, bridge_addr)),
        ("lmstudio_mcp.json", lmstudio_mcp_json(cli_exe, bridge_addr)),
        ("unsloth_lmstudio_agent.py", unsloth_lmstudio_python_agent(bridge_addr)),
        (
            "README.md",
            format!(
                "# AI Agent Quick-Connect Guide (MCP + HTTP + OpenAI Tools)\n\n\
                 While `engine-editor.exe` is running, the live multi-protocol AI bridge listens on **`http://{addr}`**:\n\n\
                 - **MCP Streamable HTTP**: `POST http://{addr}/mcp`\n\
                 - **OpenAI Tools Schema (LM Studio / Unsloth / Ollama)**: `GET http://{addr}/openai/tools`\n\
                 - **Direct Tool Execution**: `POST http://{addr}/openai/tool_call`\n\
                 - **Live Scene Snapshot**: `GET http://{addr}/resources/scene`\n\
                 - **Health Check**: `GET http://{addr}/health`\n\
                 - **MCP Stdio Proxy**: `{exe} --addr {addr} mcp-stdio`\n\n\
                 ## 1. Google Antigravity\n\
                 Copy `ai_configs/antigravity_mcp.json` into your Antigravity MCP config (`mcp_config.json`).\n\n\
                 ## 2. Claude Code\n\
                 Already configured! `.mcp.json` in the project root is auto-discovered by Claude Code.\n\n\
                 ## 3. OpenAI Codex\n\
                 Append `ai_configs/codex_config.toml` to `~/.codex/config.toml`.\n\n\
                 ## 4. LM Studio\n\
                 Copy `ai_configs/lmstudio_mcp.json` to `~/.lmstudio/mcp.json` (works directly via `http://{addr}/mcp`!).\n\n\
                 ## 5. Unsloth / LM Studio / Ollama / vLLM (Python Agent)\n\
                 ```bash\n\
                 python ai_configs/unsloth_lmstudio_agent.py \"Spawn 2 warm point lights and increase WalkSpeed to 6.5\"\n\
                 ```\n",
                addr = bridge_addr,
                exe = normalize_exe_path(cli_exe),
            ),
        ),
    ];

    for (name, content) in files {
        let p = ai_dir.join(name);
        std::fs::write(&p, content)?;
        written.push(p);
    }

    Ok(written)
}
