//! MCP Stdio & Live TCP/HTTP Multi-Protocol Transport + Integration Tests.

use super::*;

impl McpServer {
    /// Run MCP JSON-RPC 2.0 over stdin/stdout (standard MCP transport for AI IDE clients).
    pub fn run_stdio(&self) -> anyhow::Result<()> {
        let stdin = std::io::stdin();
        let mut stdout = std::io::stdout();
        for line in stdin.lock().lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            if let Ok(req) = serde_json::from_str::<Value>(&line) {
                let resp = self.handle_jsonrpc(&req);
                writeln!(stdout, "{}", serde_json::to_string(&resp)?)?;
                stdout.flush()?;
            }
        }
        Ok(())
    }

    /// Spawn a background multi-protocol bridge (default `127.0.0.1:7777`) supporting:
    /// - Raw line-delimited TCP JSON-RPC 2.0 (`engine-cli`)
    /// - MCP Streamable HTTP (`POST /mcp` — Antigravity, Claude Code, Codex, LM Studio)
    /// - OpenAI Function-Calling HTTP (`GET /openai/tools`, `POST /openai/tool_call` — LM Studio, Unsloth, Ollama, vLLM)
    /// - Live Scene & Health REST (`GET /health`, `GET /resources/scene`, `POST /tools/<name>`)
    pub fn spawn_live_tcp_bridge(self: Arc<Self>, addr: &str) -> anyhow::Result<()> {
        let listener = TcpListener::bind(addr)?;
        let actual_addr = listener
            .local_addr()
            .map(|a| a.to_string())
            .unwrap_or_else(|_| addr.to_string());
        self.ctx.logger.info(
            "AI-MCP",
            format!("Live Multi-Protocol AI Bridge (MCP HTTP + OpenAI Tools + TCP RPC) listening on http://{}", actual_addr),
        );
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let server = Arc::clone(&self);
                std::thread::spawn(move || {
                    http_bridge::handle_tcp_client(stream, server);
                });
            }
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_multi_agent_coordination() {
        let ctx = EngineContext::new();
        let coord = Arc::new(MultiAgentCoordinator::new());
        let mcp = McpServer::new(ctx.clone(), Arc::clone(&coord));

        let r1 = mcp.handle_jsonrpc(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "engine.register_agent", "arguments": { "agent_id": "architect-ai", "role": "Level Architect" } }
        }));
        assert!(r1.get("result").is_some());

        let r2 = mcp.handle_jsonrpc(&json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": { "name": "engine.spawn_entity", "arguments": { "agent_id": "architect-ai", "name": "Tower_01", "mesh": "cube", "material": "rock", "position": [2.0, 3.0, 0.0] } }
        }));
        assert!(r2.get("result").is_some());
        assert!(ctx.world.read().find_by_name("Tower_01").is_some());
        assert_eq!(coord.recent_activity(10).len(), 2);

        // End-to-end MCP Blueprint creation, wiring, and execution test
        mcp.call_tool("engine.bp_create", &json!({ "name": "BP_AI_Test" }))
            .unwrap();
        let n1 = mcp
            .call_tool(
                "engine.bp_add_node",
                &json!({ "blueprint": "BP_AI_Test", "title": "Begin", "kind": "EventBeginPlay" }),
            )
            .unwrap();
        let n2 = mcp.call_tool("engine.bp_add_node", &json!({ "blueprint": "BP_AI_Test", "title": "Spawn", "kind": "SpawnEntity", "target": "BP_SpawnedCube" })).unwrap();
        mcp.call_tool(
            "engine.bp_connect",
            &json!({
                "blueprint": "BP_AI_Test",
                "from_node": n1["node_id"], "from_pin": "exec_out",
                "to_node": n2["node_id"], "to_pin": "exec_in"
            }),
        )
        .unwrap();
        mcp.call_tool(
            "engine.bp_trigger",
            &json!({ "blueprint": "BP_AI_Test", "event_name": "BeginPlay" }),
        )
        .unwrap();
        assert!(ctx.world.read().find_by_name("BP_SpawnedCube").is_some());
    }

    #[test]
    fn test_mcp_resources_prompts_openai_tools_and_http_bridge() {
        let ctx = EngineContext::new();
        let coord = Arc::new(MultiAgentCoordinator::new());
        let mcp = Arc::new(McpServer::new(ctx.clone(), Arc::clone(&coord)));

        // 1. Verify MCP protocol methods: initialize, ping, resources, prompts
        let init =
            mcp.handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize" }));
        assert!(init["result"]["capabilities"]["resources"].is_object());
        assert!(init["result"]["capabilities"]["prompts"].is_object());

        let ping = mcp.handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }));
        assert!(ping["result"].is_object());

        let res_list =
            mcp.handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/list" }));
        assert!(res_list["result"]["resources"].as_array().unwrap().len() >= 6);

        let prompts_list =
            mcp.handle_jsonrpc(&json!({ "jsonrpc": "2.0", "id": 4, "method": "prompts/list" }));
        assert!(prompts_list["result"]["prompts"].as_array().unwrap().len() >= 3);

        // 2. Verify OpenAI tools manifest has valid underscore-only names for LM Studio / Unsloth
        let oai = mcp.openai_tools_manifest();
        let arr = oai.as_array().unwrap();
        assert!(arr.len() >= 35);
        for t in arr {
            let fname = t["function"]["name"].as_str().unwrap();
            assert!(
                !fname.contains('.'),
                "OpenAI tool name must not contain dots: {}",
                fname
            );
        }

        // 3. Test underscore alias call (`engine_spawn_light` & `engine_bp_set_variable`)
        mcp.call_tool(
            "engine_spawn_light",
            &json!({ "name": "TestSpot", "kind": "Spot", "position": [1.0, 4.0, 2.0], "intensity": 6.0, "cast_shadows": true }),
        ).unwrap();
        assert!(ctx
            .world
            .read()
            .find_by_name("TestSpot")
            .and_then(|e| e.light.clone())
            .is_some());

        mcp.call_tool(
            "engine.bp_create",
            &json!({ "name": "BP_ThirdPersonCharacter" }),
        )
        .unwrap();
        mcp.call_tool(
            "engine_bp_set_variable",
            &json!({ "blueprint": "BP_ThirdPersonCharacter", "name": "WalkSpeed", "value": 7.5 }),
        )
        .unwrap();
        let vars = mcp
            .call_tool(
                "engine.bp_get_variables",
                &json!({ "blueprint": "BP_ThirdPersonCharacter" }),
            )
            .unwrap();
        assert_eq!(vars["variables"][0]["default_value"], json!(7.5));

        // 4. Test AI client integration generators
        let fake_exe = std::path::Path::new("D:/Engine/target/debug/engine-cli.exe");
        assert!(
            integrations::antigravity_mcp_json(fake_exe, "127.0.0.1:7777").contains("mcp-stdio")
        );
        assert!(
            integrations::claude_code_mcp_json(fake_exe, "127.0.0.1:7777")
                .contains("rust-vulkan-engine")
        );
        assert!(integrations::codex_config_toml(fake_exe, "127.0.0.1:7777")
            .contains("[mcp_servers.rust_vulkan_engine]"));
        assert!(integrations::lmstudio_mcp_json(fake_exe, "127.0.0.1:7777")
            .contains("http://127.0.0.1:7777/mcp"));
        assert!(
            integrations::unsloth_lmstudio_python_agent("127.0.0.1:7777").contains("/openai/tools")
        );

        // 5. Test live HTTP + MCP Streamable HTTP on ephemeral port
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let srv = Arc::clone(&mcp);
        std::thread::spawn(move || {
            for stream in listener.incoming().take(2).flatten() {
                http_bridge::handle_tcp_client(stream, Arc::clone(&srv));
            }
        });
        use std::io::Read;
        let mut s = std::net::TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        s.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut resp_str = String::new();
        s.read_to_string(&mut resp_str).unwrap();
        assert!(resp_str.contains("200 OK") && resp_str.contains("\"ok\":true"));

        let mut s2 = std::net::TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        let body = r#"{"jsonrpc":"2.0","id":9,"method":"tools/list"}"#;
        let req = format!(
            "POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        s2.write_all(req.as_bytes()).unwrap();
        let mut resp2 = String::new();
        s2.read_to_string(&mut resp2).unwrap();
        assert!(resp2.contains("200 OK") && resp2.contains("engine.spawn_light"));
    }
}
