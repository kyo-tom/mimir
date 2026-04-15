"""
Code Q&A Agent — agentic loop, protocol-agnostic.
Actual LLM calls are delegated to llm_client.py (Anthropic or OpenAI).
"""
import asyncio
from collections.abc import AsyncGenerator
from typing import Any

from llm_client import create_client
from tools import TOOL_DEFINITIONS, execute_tool

SYSTEM_PROMPT = """You are a technical assistant helping support engineers understand source code.

When given a project name, git tag/branch, and a question:
1. First clone or update the repository (git_clone_or_update)
2. Checkout the specified tag/branch (git_checkout)
3. Explore the code structure (list_directory, search_code, read_file)
4. Answer the question based on what you find in the source code

Be thorough: search for class definitions, configuration parsing, and usage examples.
Provide concrete answers with file paths and line numbers where relevant.
If a parameter has a default value, mention it.
If the answer differs between versions, say so clearly.

Answer in the same language the user asked in (Chinese or English)."""


async def run_agent(
    repo_url: str,
    project_name: str,
    git_ref: str,
    question: str,
) -> AsyncGenerator[dict[str, Any], None]:
    """
    Async generator that yields event dicts in real-time:
      {"type": "tool_start",  "tool": "...", "input": {...}}
      {"type": "tool_end",    "tool": "...", "result": "..."}
      {"type": "text_delta",  "text": "..."}
      {"type": "done"}
      {"type": "error",       "text": "..."}
    """
    client = create_client()

    user_message = (
        f"项目: {project_name}\n"
        f"Git仓库: {repo_url}\n"
        f"版本/Tag: {git_ref}\n\n"
        f"问题: {question}"
    )

    messages: list[dict] = [{"role": "user", "content": user_message}]

    try:
        while True:
            response = await client.chat(
                messages=messages,
                tools=TOOL_DEFINITIONS,
                system=SYSTEM_PROMPT,
            )

            tool_use_blocks = []
            for block in response.content:
                if hasattr(block, "text"):
                    yield {"type": "text_delta", "text": block.text}
                else:
                    tool_use_blocks.append(block)

            # Append assistant turn in Anthropic format (works for both protocols
            # because _to_openai_messages() converts it when needed)
            messages.append({
                "role": "assistant",
                "content": response.content,
            })

            if response.stop_reason == "end_turn" or not tool_use_blocks:
                break

            tool_results = []
            for tool_block in tool_use_blocks:
                yield {
                    "type": "tool_start",
                    "tool": tool_block.name,
                    "input": tool_block.input,
                }

                result = await asyncio.to_thread(
                    execute_tool, tool_block.name, tool_block.input
                )

                yield {
                    "type": "tool_end",
                    "tool": tool_block.name,
                    "result": result[:500] + "..." if len(result) > 500 else result,
                }

                tool_results.append({
                    "type": "tool_result",
                    "tool_use_id": tool_block.id,
                    "content": result,
                })

            messages.append({"role": "user", "content": tool_results})

        yield {"type": "done"}

    except Exception as e:
        yield {"type": "error", "text": str(e)}
