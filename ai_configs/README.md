# AI Agent Quick-Connect Guide (MCP + HTTP + OpenAI Tools)

While `engine-editor.exe` is running, the live multi-protocol AI bridge listens on **`http://127.0.0.1:7777`**:

- **MCP Streamable HTTP**: `POST http://127.0.0.1:7777/mcp`
- **OpenAI Tools Schema (LM Studio / Unsloth / Ollama)**: `GET http://127.0.0.1:7777/openai/tools`
- **Direct Tool Execution**: `POST http://127.0.0.1:7777/openai/tool_call`
- **Live Scene Snapshot**: `GET http://127.0.0.1:7777/resources/scene`
- **Health Check**: `GET http://127.0.0.1:7777/health`
- **MCP Stdio Proxy**: `D:/Storage/Project/Engine/target/debug/engine-cli.exe --addr 127.0.0.1:7777 mcp-stdio`

## 1. Google Antigravity
Copy `ai_configs/antigravity_mcp.json` into your Antigravity MCP config (`mcp_config.json`).

## 2. Claude Code
Already configured! `.mcp.json` in the project root is auto-discovered by Claude Code.

## 3. OpenAI Codex
Append `ai_configs/codex_config.toml` to `~/.codex/config.toml`.

## 4. LM Studio
Copy `ai_configs/lmstudio_mcp.json` to `~/.lmstudio/mcp.json` (works directly via `http://127.0.0.1:7777/mcp`!).

## 5. Unsloth / LM Studio / Ollama / vLLM (Python Agent)
```bash
python ai_configs/unsloth_lmstudio_agent.py "Spawn 2 warm point lights and increase WalkSpeed to 6.5"
```
