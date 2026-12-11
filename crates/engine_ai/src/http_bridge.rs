//! Multi-Protocol Transport Layer for `McpServer`:
//! Auto-detects HTTP (MCP Streamable HTTP `/mcp`, OpenAI Tools `/openai/tools`, `/openai/tool_call`,
//! `/tools/<name>`, `/resources/scene`, `/health`) vs raw line-delimited TCP JSON-RPC on the same port.

use crate::McpServer;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;

fn write_http_json(stream: &mut TcpStream, status: &str, body: &Value) {
    let payload = serde_json::to_string(body).unwrap_or_else(|_| "{}".into());
    let resp = format!(
        "HTTP/1.1 {}\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, Authorization, Mcp-Session-Id\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n{}",
        status,
        payload.len(),
        payload
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn handle_http_request(
    mut stream: TcpStream,
    first_line: String,
    mut reader: BufReader<TcpStream>,
    server: Arc<McpServer>,
) {
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");

    let mut content_length: usize = 0;
    loop {
        let mut hline = String::new();
        if reader.read_line(&mut hline).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = hline.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("Content-Length") {
                content_length = v.trim().parse().unwrap_or(0);
            }
        }
    }

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, Mcp-Session-Id\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.flush();
        return;
    }

    let mut body_bytes = vec![0u8; content_length.min(4 * 1024 * 1024)];
    if !body_bytes.is_empty() {
        let _ = reader.read_exact(&mut body_bytes);
    }
    let body_json: Value = serde_json::from_slice(&body_bytes).unwrap_or(json!({}));

    match (method, path) {
        ("GET", "/") | ("GET", "/health") => {
            let tools_count = server
                .tools_manifest()
                .as_array()
                .map(|a| a.len())
                .unwrap_or(0);
            let w = server.ctx.world.read();
            write_http_json(
                &mut stream,
                "200 OK",
                &json!({
                    "ok": true,
                    "engine": "Rust + Vulkan 1.3 AI-Native Engine",
                    "level": w.level_name,
                    "entity_count": w.entities.len(),
                    "tools_count": tools_count,
                    "endpoints": {
                        "mcp_http": "/mcp",
                        "openai_tools": "/openai/tools",
                        "openai_tool_call": "/openai/tool_call",
                        "direct_tool": "/tools/<tool_name>",
                        "scene_snapshot": "/resources/scene"
                    }
                }),
            );
        }
        ("GET", "/openai/tools") => {
            write_http_json(
                &mut stream,
                "200 OK",
                &json!({ "tools": server.openai_tools_manifest() }),
            );
        }
        ("GET", "/resources/scene") => {
            match server.call_tool("engine.get_scene_snapshot", &json!({})) {
                Ok(v) => write_http_json(&mut stream, "200 OK", &v),
                Err(e) => write_http_json(
                    &mut stream,
                    "500 Internal Server Error",
                    &json!({ "error": e.to_string() }),
                ),
            }
        }
        ("POST", "/mcp") => {
            let resp = server.handle_jsonrpc(&body_json);
            write_http_json(&mut stream, "200 OK", &resp);
        }
        ("POST", "/openai/tool_call") => {
            let tname = body_json.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let mut args = body_json.get("arguments").cloned().unwrap_or(json!({}));
            if let Some(aid) = body_json.get("agent_id").and_then(|v| v.as_str()) {
                if args.get("agent_id").is_none() {
                    args["agent_id"] = json!(aid);
                }
            }
            match server.call_tool(tname, &args) {
                Ok(v) => {
                    write_http_json(&mut stream, "200 OK", &json!({ "ok": true, "result": v }))
                }
                Err(e) => write_http_json(
                    &mut stream,
                    "400 Bad Request",
                    &json!({ "ok": false, "error": e.to_string() }),
                ),
            }
        }
        ("POST", p) if p.starts_with("/tools/") => {
            let tname = &p["/tools/".len()..];
            match server.call_tool(tname, &body_json) {
                Ok(v) => {
                    write_http_json(&mut stream, "200 OK", &json!({ "ok": true, "result": v }))
                }
                Err(e) => write_http_json(
                    &mut stream,
                    "400 Bad Request",
                    &json!({ "ok": false, "error": e.to_string() }),
                ),
            }
        }
        _ => {
            write_http_json(
                &mut stream,
                "404 Not Found",
                &json!({ "error": format!("Unknown endpoint {} {}", method, path) }),
            );
        }
    }
}

pub fn handle_tcp_client(mut stream: TcpStream, server: Arc<McpServer>) {
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut first_line = String::new();
    if reader.read_line(&mut first_line).unwrap_or(0) == 0 {
        return;
    }

    if first_line.starts_with("GET ")
        || first_line.starts_with("POST ")
        || first_line.starts_with("OPTIONS ")
    {
        handle_http_request(stream, first_line, reader, server);
        return;
    }

    if let Ok(req) = serde_json::from_str::<Value>(&first_line) {
        let resp = server.handle_jsonrpc(&req);
        if let Ok(s) = serde_json::to_string(&resp) {
            let _ = writeln!(stream, "{}", s);
            let _ = stream.flush();
        }
    }
    for line in reader.lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        if let Ok(req) = serde_json::from_str::<Value>(&line) {
            let resp = server.handle_jsonrpc(&req);
            if let Ok(s) = serde_json::to_string(&resp) {
                let _ = writeln!(stream, "{}", s);
                let _ = stream.flush();
            }
        }
    }
}
