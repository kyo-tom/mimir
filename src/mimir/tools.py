"""
Git and filesystem tools for the code Q&A agent.
Repos are cached in CODE_CACHE_DIR (default: ~/code-cache).
"""
import os
import subprocess
from pathlib import Path

from .ssh_setup import get_env as _ssh_env

CODE_CACHE_DIR = Path(os.environ.get("CODE_CACHE_DIR", Path.home() / "code-cache"))

# ── tool definitions (passed to Claude) ────────────────────────────────────

TOOL_DEFINITIONS = [
    {
        "name": "git_clone_or_update",
        "description": (
            "Clone a git repository if it doesn't exist locally, or fetch the latest "
            "changes if it already does. Use this before checking out a specific tag."
        ),
        "input_schema": {
            "type": "object",
            "properties": {
                "repo_url": {
                    "type": "string",
                    "description": "SSH or HTTPS URL of the git repository (e.g. git@gitlab.com:org/repo.git)",
                },
                "project_name": {
                    "type": "string",
                    "description": "Short name used as the local directory name (e.g. 'chunjun')",
                },
            },
            "required": ["repo_url", "project_name"],
        },
    },
    {
        "name": "git_checkout",
        "description": "Checkout a specific tag, branch, or commit in the local repo.",
        "input_schema": {
            "type": "object",
            "properties": {
                "project_name": {"type": "string", "description": "Local directory name of the project"},
                "ref": {"type": "string", "description": "Tag, branch, or commit hash to checkout"},
            },
            "required": ["project_name", "ref"],
        },
    },
    {
        "name": "git_list_tags",
        "description": "List all available tags in the local repository.",
        "input_schema": {
            "type": "object",
            "properties": {
                "project_name": {"type": "string"},
            },
            "required": ["project_name"],
        },
    },
    {
        "name": "list_directory",
        "description": "List files and directories at the given path inside the project.",
        "input_schema": {
            "type": "object",
            "properties": {
                "project_name": {"type": "string"},
                "path": {
                    "type": "string",
                    "description": "Relative path inside the project (empty string for root)",
                    "default": "",
                },
            },
            "required": ["project_name"],
        },
    },
    {
        "name": "read_file",
        "description": "Read the content of a file inside the project. Truncated at 60,000 characters.",
        "input_schema": {
            "type": "object",
            "properties": {
                "project_name": {"type": "string"},
                "file_path": {"type": "string", "description": "Relative path to the file"},
            },
            "required": ["project_name", "file_path"],
        },
    },
    {
        "name": "search_code",
        "description": (
            "Search for a pattern (regex or plain text) across all files in the project. "
            "Returns matching lines with file paths and line numbers. "
            "Use this to locate classes, methods, config keys, or parameter names."
        ),
        "input_schema": {
            "type": "object",
            "properties": {
                "project_name": {"type": "string"},
                "pattern": {"type": "string", "description": "Search pattern (supports regex)"},
                "file_glob": {
                    "type": "string",
                    "description": "Optional glob to restrict search (e.g. '*.java', '*.xml')",
                    "default": "",
                },
                "max_results": {
                    "type": "integer",
                    "description": "Maximum number of matching lines to return",
                    "default": 60,
                },
            },
            "required": ["project_name", "pattern"],
        },
    },
]

# ── tool execution ──────────────────────────────────────────────────────────

def execute_tool(name: str, inputs: dict) -> str:
    try:
        if name == "git_clone_or_update":
            return _git_clone_or_update(**inputs)
        elif name == "git_checkout":
            return _git_checkout(**inputs)
        elif name == "git_list_tags":
            return _git_list_tags(**inputs)
        elif name == "list_directory":
            return _list_directory(**inputs)
        elif name == "read_file":
            return _read_file(**inputs)
        elif name == "search_code":
            return _search_code(**inputs)
        else:
            return f"Unknown tool: {name}"
    except Exception as e:
        return f"Error executing {name}: {e}"


def _run(cmd: list[str], cwd: Path | None = None, timeout: int = 120) -> tuple[bool, str]:
    env = {**os.environ, **_ssh_env()}
    result = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, timeout=timeout)
    output = (result.stdout + result.stderr).strip()
    return result.returncode == 0, output


def _repo_path(project_name: str) -> Path:
    return CODE_CACHE_DIR / project_name


def _git_clone_or_update(repo_url: str, project_name: str) -> str:
    CODE_CACHE_DIR.mkdir(parents=True, exist_ok=True)
    repo = _repo_path(project_name)

    if repo.exists():
        ok, out = _run(["git", "fetch", "--all", "--tags", "--prune"], cwd=repo)
        if not ok:
            return f"fetch failed: {out}"
        return f"Updated '{project_name}' (fetched latest tags & branches).\nPath: {repo}"
    else:
        ok, out = _run(["git", "clone", repo_url, str(repo)], timeout=300)
        if not ok:
            return f"clone failed: {out}"
        return f"Cloned '{project_name}' from {repo_url}.\nPath: {repo}"


def _git_checkout(project_name: str, ref: str) -> str:
    repo = _repo_path(project_name)
    if not repo.exists():
        return f"Repo '{project_name}' not found locally. Run git_clone_or_update first."
    ok, out = _run(["git", "checkout", ref], cwd=repo)
    if not ok:
        return f"checkout failed: {out}"
    return f"Checked out '{ref}' in '{project_name}'."


def _git_list_tags(project_name: str) -> str:
    repo = _repo_path(project_name)
    if not repo.exists():
        return f"Repo '{project_name}' not found."
    ok, out = _run(["git", "tag", "--sort=-version:refname"], cwd=repo)
    if not ok:
        return f"Failed to list tags: {out}"
    tags = [t for t in out.splitlines() if t.strip()]
    return "\n".join(tags[:100]) if tags else "No tags found."


def _list_directory(project_name: str, path: str = "") -> str:
    base = _repo_path(project_name)
    target = base / path if path else base
    if not target.exists():
        return f"Path not found: {path}"

    items = sorted(target.iterdir(), key=lambda p: (p.is_file(), p.name))
    lines = []
    for item in items[:200]:
        if item.name.startswith("."):
            continue
        kind = "/" if item.is_dir() else ""
        size = f"  ({item.stat().st_size:,} bytes)" if item.is_file() else ""
        lines.append(f"{item.name}{kind}{size}")
    return "\n".join(lines) if lines else "(empty directory)"


def _read_file(project_name: str, file_path: str) -> str:
    full = _repo_path(project_name) / file_path
    if not full.exists():
        return f"File not found: {file_path}"
    if not full.is_file():
        return f"Not a file: {file_path}"

    try:
        content = full.read_text(encoding="utf-8", errors="replace")
    except Exception as e:
        return f"Could not read file: {e}"

    limit = 60_000
    if len(content) > limit:
        content = content[:limit] + f"\n\n... [truncated — file is {len(content):,} chars total]"
    return content


def _search_code(project_name: str, pattern: str, file_glob: str = "", max_results: int = 60) -> str:
    repo = _repo_path(project_name)
    if not repo.exists():
        return f"Repo '{project_name}' not found."

    cmd = ["grep", "-rn", "--color=never", "-E", pattern]
    if file_glob:
        cmd += [f"--include={file_glob}"]
    cmd += ["--exclude-dir=.git", str(repo)]

    try:
        result = subprocess.run(cmd, capture_output=True, text=True, timeout=30)
    except subprocess.TimeoutExpired:
        return "Search timed out (30s). Try a more specific pattern or file glob."

    lines = [l for l in result.stdout.splitlines() if l.strip()]
    # Strip the absolute path prefix so output is readable
    prefix = str(repo) + "/"
    lines = [l.replace(prefix, "", 1) for l in lines]

    if not lines:
        return f"No matches found for pattern '{pattern}'."

    total = len(lines)
    shown = lines[:max_results]
    result_text = "\n".join(shown)
    if total > max_results:
        result_text += f"\n\n... [{total - max_results} more matches not shown. Use file_glob to narrow the search.]"
    return result_text
