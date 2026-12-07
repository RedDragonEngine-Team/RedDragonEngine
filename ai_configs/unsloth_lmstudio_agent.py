#!/usr/bin/env python3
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
        headers={"Content-Type": "application/json", "Accept": "application/json"},
        method="POST" if data is not None else "GET",
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def run_agent(engine_url: str, llm_url: str, model: str, user_prompt: str, max_steps: int = 8):
    # 1. Fetch live OpenAI-compatible tool schemas + scene snapshot from the Vulkan Engine
    tools = http_json(f"{engine_url}/openai/tools").get("tools", [])
    scene = http_json(f"{engine_url}/resources/scene")

    messages = [
        {
            "role": "system",
            "content": (
                "You are an expert 3D Game Engine AI assistant controlling a live Rust + Vulkan 1.3 Engine. "
                "Use the provided tools to spawn actors, lights, materials, edit BP_ThirdPersonCharacter variables, "
                "tune GI lighting, and inspect the scene. Keep answers concise.\n"
                f"Current scene summary: level={scene.get('level')}, entities={scene.get('entity_count')}, "
                f"blueprints={scene.get('blueprints')}."
            ),
        },
        {"role": "user", "content": user_prompt},
    ]

    for step in range(max_steps):
        resp = http_json(
            f"{llm_url.rstrip('/')}/chat/completions",
            {
                "model": model,
                "messages": messages,
                "tools": tools,
                "tool_choice": "auto",
                "temperature": 0.2,
            },
        )
        msg = resp["choices"][0]["message"]
        messages.append(msg)

        tool_calls = msg.get("tool_calls") or []
        if not tool_calls:
            print("\n[AI]:", msg.get("content", "(done)"))
            return

        for tc in tool_calls:
            fn = tc["function"]["name"]
            raw_args = tc["function"].get("arguments", "{}")
            args = json.loads(raw_args) if isinstance(raw_args, str) else raw_args
            print(f"  -> [Tool #{step + 1}] {fn}({json.dumps(args)})")
            result = http_json(
                f"{engine_url}/openai/tool_call",
                {"name": fn, "arguments": args, "agent_id": f"local-llm:{model}"},
            )
            messages.append(
                {
                    "role": "tool",
                    "tool_call_id": tc.get("id", fn),
                    "name": fn,
                    "content": json.dumps(result),
                }
            )

    print("\n[AI]: Reached max tool steps.")


def main():
    p = argparse.ArgumentParser(description="Local LLM (LM Studio / Unsloth / Ollama) Agent for Rust Vulkan Engine")
    p.add_argument("prompt", nargs="*", help="Prompt to execute (omit for interactive mode)")
    p.add_argument("--engine-url", default="http://127.0.0.1:7777", help="Live Engine HTTP/MCP bridge URL")
    p.add_argument("--llm-url", default="http://127.0.0.1:1234/v1", help="OpenAI-compatible LLM server URL")
    p.add_argument("--model", default="local-model", help="Model name loaded in LM Studio / Unsloth / Ollama")
    args = p.parse_args()

    try:
        health = http_json(f"{args.engine_url}/health")
        print(f"Connected to Engine: {health.get('engine')} | Level: {health.get('level')} | Tools: {health.get('tools_count')}")
    except Exception as exc:
        print(f"ERROR: Cannot reach live Engine at {args.engine_url} ({exc})")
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
