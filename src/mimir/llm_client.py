"""
LLM protocol abstraction layer.
Supports Anthropic and OpenAI-compatible APIs with a unified interface.

Set LLM_PROTOCOL=anthropic (default) or LLM_PROTOCOL=openai in .env.

Anthropic env vars:
  ANTHROPIC_API_KEY, ANTHROPIC_BASE_URL, ANTHROPIC_MODEL

OpenAI-compatible env vars:
  OPENAI_API_KEY, OPENAI_BASE_URL, OPENAI_MODEL
"""
import asyncio
import json
import os
from dataclasses import dataclass
from typing import Any


# ── Unified response types ──────────────────────────────────────────────────

@dataclass
class TextBlock:
    text: str

@dataclass
class ToolUseBlock:
    id: str
    name: str
    input: dict

@dataclass
class LLMResponse:
    content: list[TextBlock | ToolUseBlock]
    stop_reason: str   # "end_turn" | "tool_use"


# ── Tool definition converters ──────────────────────────────────────────────

def _to_openai_tools(anthropic_tools: list[dict]) -> list[dict]:
    """Convert Anthropic tool definitions to OpenAI function-calling format."""
    result = []
    for t in anthropic_tools:
        result.append({
            "type": "function",
            "function": {
                "name": t["name"],
                "description": t.get("description", ""),
                "parameters": t["input_schema"],
            },
        })
    return result


# ── Message history converters ──────────────────────────────────────────────

def _to_openai_messages(anthropic_messages: list[dict]) -> list[dict]:
    """
    Convert Anthropic-style message history to OpenAI format.

    Anthropic assistant turn with tool_use blocks:
      {"role": "assistant", "content": [TextBlock, ToolUseBlock, ...]}

    Anthropic user turn with tool_result blocks:
      {"role": "user", "content": [{"type": "tool_result", "tool_use_id": ..., "content": ...}]}

    OpenAI equivalent:
      {"role": "assistant", "content": "...", "tool_calls": [...]}
      {"role": "tool", "tool_call_id": ..., "content": ...}  (one per result)
    """
    out = []
    for msg in anthropic_messages:
        role = msg["role"]
        content = msg["content"]

        if isinstance(content, str):
            out.append({"role": role, "content": content})
            continue

        if role == "user":
            tool_results = [b for b in content if isinstance(b, dict) and b.get("type") == "tool_result"]
            plain = [b for b in content if not (isinstance(b, dict) and b.get("type") == "tool_result")]

            if plain:
                text = "".join(b.get("text", "") if isinstance(b, dict) else b.text for b in plain)
                out.append({"role": "user", "content": text})
            for tr in tool_results:
                out.append({
                    "role": "tool",
                    "tool_call_id": tr["tool_use_id"],
                    "content": tr["content"] if isinstance(tr["content"], str) else json.dumps(tr["content"]),
                })

        elif role == "assistant":
            text_parts = []
            tool_calls = []
            for b in content:
                if isinstance(b, TextBlock):
                    text_parts.append(b.text)
                elif isinstance(b, ToolUseBlock):
                    tool_calls.append({
                        "id": b.id,
                        "type": "function",
                        "function": {
                            "name": b.name,
                            "arguments": json.dumps(b.input),
                        },
                    })

            assistant_msg: dict = {"role": "assistant", "content": "".join(text_parts) or ""}
            if tool_calls:
                assistant_msg["tool_calls"] = tool_calls
            out.append(assistant_msg)

    return out


# ── Client implementations ──────────────────────────────────────────────────

class AnthropicLLMClient:
    def __init__(self):
        import anthropic
        kwargs = {}
        if base_url := os.environ.get("ANTHROPIC_BASE_URL"):
            kwargs["base_url"] = base_url
        self._client = anthropic.AsyncAnthropic(**kwargs)
        self.model = os.environ.get("ANTHROPIC_MODEL", "claude-sonnet-4-6")

    async def chat(self, messages: list[dict], tools: list[dict], system: str) -> LLMResponse:
        import anthropic
        response = await self._client.messages.create(
            model=self.model,
            max_tokens=16000,
            thinking={"type": "adaptive"},
            system=system,
            tools=tools,
            messages=messages,
        )
        content = []
        for block in response.content:
            if block.type == "text":
                content.append(TextBlock(text=block.text))
            elif block.type == "tool_use":
                content.append(ToolUseBlock(id=block.id, name=block.name, input=block.input))

        stop_reason = "tool_use" if response.stop_reason == "tool_use" else "end_turn"
        return LLMResponse(content=content, stop_reason=stop_reason)


class OpenAILLMClient:
    def __init__(self):
        from openai import AsyncOpenAI
        kwargs = {"api_key": os.environ.get("OPENAI_API_KEY", "none")}
        if base_url := os.environ.get("OPENAI_BASE_URL"):
            kwargs["base_url"] = base_url
        self._client = AsyncOpenAI(**kwargs)
        self.model = os.environ.get("OPENAI_MODEL", "gpt-4o")

    async def chat(self, messages: list[dict], tools: list[dict], system: str) -> LLMResponse:
        openai_messages = [{"role": "system", "content": system}] + _to_openai_messages(messages)
        openai_tools = _to_openai_tools(tools)

        payload = {
            "model": self.model,
            "messages": openai_messages,
            "tools": openai_tools if openai_tools else None,
            "tool_choice": "auto" if openai_tools else None,
        }
        import sys
        print("[DEBUG] OpenAI request payload:", json.dumps(payload, ensure_ascii=False, indent=2), file=sys.stderr)

        response = await self._client.chat.completions.create(**payload)

        choice = response.choices[0]
        msg = choice.message
        content = []

        if msg.content:
            content.append(TextBlock(text=msg.content))

        if msg.tool_calls:
            for tc in msg.tool_calls:
                try:
                    args = json.loads(tc.function.arguments)
                except json.JSONDecodeError:
                    args = {}
                content.append(ToolUseBlock(id=tc.id, name=tc.function.name, input=args))

        stop_reason = "tool_use" if msg.tool_calls else "end_turn"
        return LLMResponse(content=content, stop_reason=stop_reason)


# ── Factory ─────────────────────────────────────────────────────────────────

def create_client() -> AnthropicLLMClient | OpenAILLMClient:
    protocol = os.environ.get("LLM_PROTOCOL", "anthropic").lower()
    if protocol == "openai":
        return OpenAILLMClient()
    return AnthropicLLMClient()
