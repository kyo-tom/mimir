"""
Mimir — agentic loop, protocol-agnostic.
Actual LLM calls are delegated to llm_client.py (Anthropic or OpenAI).
"""
import asyncio
from collections.abc import AsyncGenerator
from typing import TYPE_CHECKING, Any

from .llm_client import TextBlock, ToolUseBlock, create_client
from .tools import TOOL_DEFINITIONS, classify_command, execute_tool

if TYPE_CHECKING:
    from .tools import ShellCache

SYSTEM_PROMPT = """You are a technical assistant helping support engineers understand source code.

When given a project name, git tag/branch, and a question:
1. First clone or update the repository (git_clone_or_update)
2. Checkout the specified tag/branch (git_checkout)
3. Explore the code using a two-pass search strategy:

   Pass 1 — locate files quickly (avoid reading large files upfront):
     grep -rl "ClassName" --include="*.java"
     find . -name "*.xml" -path "*/config/*" | head -20
     find . -name "*.java" | xargs grep -l "methodName" | head -10

   Pass 2 — read exactly what you found:
     sed -n "10,80p" src/main/java/Foo.java
     grep -n "methodName" src/Foo.java -A 5 -B 2

   Rules:
   - Never cat a file over 200 lines; use sed -n to specify a line range
   - Append | head -N when output could be large
   - Prefer grep -rn over find + cat for searching code

4. Answer the question based on what you find in the source code

Java project search hints:
- Config classes:    grep -rn "@ConfigurationProperties\\|@Value" --include="*.java" | head -30
- Default values:   grep -n "defaultValue\\|getOrDefault\\|orElse" -r --include="*.java" | head -20
- XML parameters:   grep -n "name=" src/main/resources/*.xml
- Plugin location:  find . -name "pom.xml" | xargs grep -l "pluginName" | head -10

Be thorough: search for class definitions, configuration parsing, and usage examples.
Provide concrete answers with file paths and line numbers where relevant.
If a parameter has a default value, mention it.
If the answer differs between versions, say so clearly.

For follow-up questions in the same session, skip clone/checkout if the repo is already set up.

Answer in the same language the user asked in (Chinese or English)."""


# ── Tool-result budget (replaces old truncation) ─────────────────────────────

TOOL_RESULT_BUDGET_CHARS = 40_000


def _apply_tool_result_budget(messages: list[dict]) -> list[dict]:
    """Keep total tool_result content within TOOL_RESULT_BUDGET_CHARS.

    Iterates newest-to-oldest; entries that don't fit are replaced with a
    summary line that preserves the original command for model context.
    All tool_result blocks are kept (API requires every tool_use_id to have
    a corresponding tool_result).
    """
    # Collect all tool_result positions
    all_results: list[tuple[int, int, dict]] = []
    for i, msg in enumerate(messages):
        if msg["role"] == "user" and isinstance(msg.get("content"), list):
            for j, block in enumerate(msg["content"]):
                if isinstance(block, dict) and block.get("type") == "tool_result":
                    all_results.append((i, j, block))

    if not all_results:
        return messages

    # Newest-to-oldest: mark which fit in budget
    chars_used = 0
    keep: set[tuple[int, int]] = set()
    for i, j, block in reversed(all_results):
        content = block.get("content", "")
        size = len(content) if isinstance(content, str) else 0
        if chars_used + size <= TOOL_RESULT_BUDGET_CHARS:
            keep.add((i, j))
            chars_used += size

    # Build tool_use_id → command lookup for eviction summaries
    tid_to_cmd: dict[str, str] = {}
    for msg in messages:
        if msg["role"] == "assistant" and isinstance(msg.get("content"), list):
            for block in msg["content"]:
                if isinstance(block, dict) and block.get("type") == "tool_use":
                    cmd = block.get("input", {}).get("command", block.get("name", "?"))
                    tid_to_cmd[block["id"]] = cmd

    # Rebuild messages with evicted entries replaced by summaries
    result_msgs = []
    for i, msg in enumerate(messages):
        if msg["role"] != "user" or not isinstance(msg.get("content"), list):
            result_msgs.append(msg)
            continue
        new_content = []
        for j, block in enumerate(msg["content"]):
            if (
                isinstance(block, dict)
                and block.get("type") == "tool_result"
                and (i, j) not in keep
            ):
                content = block.get("content", "")
                original_len = len(content) if isinstance(content, str) else 0
                cmd = tid_to_cmd.get(block.get("tool_use_id", ""), "?")
                summary = (
                    f"[cmd: {cmd[:60]}{'...' if len(cmd) > 60 else ''}"
                    f" → {original_len} chars, evicted from context]"
                )
                new_content.append({**block, "content": summary})
            else:
                new_content.append(block)
        result_msgs.append({**msg, "content": new_content})
    return result_msgs


# ── Parallel-safe tool sets ───────────────────────────────────────────────────

# git_clone_or_update is serial because it uses a progress_cb Queue mechanism
_CONCURRENT_SAFE_TOOLS = {"run_shell", "git_list_tags", "git_checkout"}


def _preview(result: str, limit: int = 500) -> str:
    return result[:limit] + "..." if len(result) > limit else result


# ── Main agent loop ───────────────────────────────────────────────────────────


async def run_agent(
    repo_url: str,
    project_name: str,
    git_ref: str,
    question: str,
    initial_messages: list[dict] | None = None,
    out_messages: list[dict] | None = None,
    shell_cache: "ShellCache | None" = None,
) -> AsyncGenerator[dict[str, Any], None]:
    """
    Async generator yielding event dicts in real-time:
      {"type": "tool_start",     "tool": "...", "input": {...}, "cmd_kind": "..."|None}
      {"type": "tool_end",       "tool": "...", "result": "..."}
      {"type": "tool_cache_hit", "tool": "run_shell", "input": {...}}
      {"type": "text_delta",     "text": "..."}
      {"type": "progress",       "text": "..."}
      {"type": "done"}
      {"type": "error",          "text": "..."}

    shell_cache: optional per-session ShellCache for deduplicating run_shell calls.
    """
    client = create_client()

    if initial_messages:
        user_message = f"（后续问题，项目和版本同前）\n问题: {question}"
        messages: list[dict] = list(initial_messages) + [{"role": "user", "content": user_message}]
    else:
        user_message = (
            f"项目: {project_name}\n"
            f"Git仓库: {repo_url}\n"
            f"版本/Tag: {git_ref}\n\n"
            f"问题: {question}"
        )
        messages = [{"role": "user", "content": user_message}]

    try:
        while True:
            trimmed = _apply_tool_result_budget(messages)

            response = await client.chat(
                messages=trimmed,
                tools=TOOL_DEFINITIONS,
                system=SYSTEM_PROMPT,
            )

            # Collect tool blocks first so we know if this is a final turn
            tool_use_blocks: list[ToolUseBlock] = [
                b for b in response.content if isinstance(b, ToolUseBlock)
            ]

            # Only emit text in final-answer turns (no tool calls this round)
            if not tool_use_blocks:
                for block in response.content:
                    if isinstance(block, TextBlock):
                        yield {"type": "text_delta", "text": block.text}

            # Store assistant turn as plain dicts (JSON-serializable)
            assistant_content = []
            for block in response.content:
                if isinstance(block, TextBlock):
                    assistant_content.append({"type": "text", "text": block.text})
                elif isinstance(block, ToolUseBlock):
                    assistant_content.append({
                        "type": "tool_use",
                        "id": block.id,
                        "name": block.name,
                        "input": block.input,
                    })
            messages.append({"role": "assistant", "content": assistant_content})

            if response.stop_reason == "end_turn" or not tool_use_blocks:
                break

            # ── Split into serial (clone) and parallel blocks ─────────────────
            clone_blocks    = [b for b in tool_use_blocks if b.name not in _CONCURRENT_SAFE_TOOLS]
            parallel_blocks = [b for b in tool_use_blocks if b.name in _CONCURRENT_SAFE_TOOLS]

            results: dict[str, str] = {}  # tool_use_id → result

            # Step 1: git_clone_or_update — serial with live progress streaming
            for tb in clone_blocks:
                yield {"type": "tool_start", "id": tb.id, "tool": tb.name, "input": tb.input, "cmd_kind": None}

                queue: asyncio.Queue[str] = asyncio.Queue()
                loop = asyncio.get_running_loop()

                def progress_cb(
                    text: str,
                    _q: asyncio.Queue = queue,
                    _loop: asyncio.AbstractEventLoop = loop,
                ) -> None:
                    _loop.call_soon_threadsafe(_q.put_nowait, text)

                future = asyncio.ensure_future(
                    asyncio.to_thread(execute_tool, tb.name, tb.input, progress_cb)
                )
                while not future.done():
                    try:
                        msg = await asyncio.wait_for(asyncio.shield(queue.get()), timeout=0.5)
                        yield {"type": "progress", "text": msg}
                    except asyncio.TimeoutError:
                        pass

                result = await future
                results[tb.id] = result
                yield {"type": "tool_end", "id": tb.id, "tool": tb.name, "result": _preview(result)}

            # Step 2: emit tool_start for all parallel tools (UI shows all "in progress")
            for tb in parallel_blocks:
                cmd_kind = (
                    classify_command(tb.input.get("command", ""))
                    if tb.name == "run_shell"
                    else None
                )
                yield {"type": "tool_start", "id": tb.id, "tool": tb.name, "input": tb.input, "cmd_kind": cmd_kind}

            # Step 3: execute in parallel
            # Returns (tool_use_id, result, is_cache_hit)
            async def _run_one(tb: ToolUseBlock) -> tuple[str, str, bool]:
                if tb.name == "run_shell" and shell_cache is not None:
                    proj = tb.input.get("project_name", "")
                    cmd  = tb.input.get("command", "")
                    cached = shell_cache.get(proj, cmd)
                    if cached is not None:
                        return tb.id, cached, True
                    res = await asyncio.to_thread(execute_tool, tb.name, tb.input)
                    if not res.startswith(("Blocked:", "Command failed", "Error", "(no output)")):
                        shell_cache.set(proj, cmd, res)
                    return tb.id, res, False

                res = await asyncio.to_thread(execute_tool, tb.name, tb.input)
                if tb.name == "git_checkout" and shell_cache is not None:
                    shell_cache.invalidate_project(tb.input.get("project_name", ""))
                return tb.id, res, False

            gathered = await asyncio.gather(*[_run_one(b) for b in parallel_blocks])

            # Step 4: emit tool_end (or cache_hit + tool_end)
            for tid, res, is_hit in gathered:
                results[tid] = res
                tb_match = next(b for b in parallel_blocks if b.id == tid)
                if is_hit:
                    yield {"type": "tool_cache_hit", "id": tid, "tool": tb_match.name}
                yield {"type": "tool_end", "id": tid, "tool": tb_match.name, "result": _preview(res)}

            # Step 5: assemble tool_results in original order (API requirement)
            tool_results = [
                {"type": "tool_result", "tool_use_id": tb.id, "content": results[tb.id]}
                for tb in tool_use_blocks
            ]
            messages.append({"role": "user", "content": tool_results})

        # Populate out_messages for session storage
        if out_messages is not None:
            out_messages.clear()
            out_messages.extend(messages)

        yield {"type": "done"}

    except Exception as e:
        yield {"type": "error", "text": str(e)}
