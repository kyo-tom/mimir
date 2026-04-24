"""
Git and filesystem tools for the code Q&A agent.
Repos are cached in CODE_CACHE_DIR (default: <project_root>/code-cache).
"""
import os
import re
import shutil
import subprocess
import threading
import time
from collections.abc import Callable
from pathlib import Path

from .ssh_setup import get_env as _ssh_env

_PROJECT_ROOT = Path(__file__).parent.parent.parent  # src/mimir -> src -> project root
CODE_CACHE_DIR = Path(os.environ.get("CODE_CACHE_DIR", _PROJECT_ROOT / "code-cache"))

# ── Danger check for run_shell ───────────────────────────────────────────────

_DANGER_RE = re.compile(
    r">>|"                        # append redirection
    r"(?<![=\-!<>])>(?![>=])|"   # single output redirection (not >=, ->, =>)
    r"\brm\b|"                    # rm
    r"git\s+commit|"
    r"git\s+push|"
    r"\bchmod\b|"
    r"\bsudo\b|"
    r"\bcurl\b|"
    r"\bwget\b",
    re.IGNORECASE,
)


def _check_dangerous(command: str) -> str | None:
    m = _DANGER_RE.search(command)
    return m.group() if m else None


# ── Command classification ────────────────────────────────────────────────────

_SEARCH_CMD_RE = re.compile(r'\b(grep|find|rg|ag|ack)\b')
_READ_CMD_RE   = re.compile(r'\b(cat|sed|head|tail|awk)\b')
_LIST_CMD_RE   = re.compile(r'\b(ls|tree)\b')


def classify_command(command: str) -> str:
    """Return 'search' | 'read' | 'list' | 'other'."""
    if _SEARCH_CMD_RE.search(command):
        return "search"
    if _READ_CMD_RE.search(command):
        return "read"
    if _LIST_CMD_RE.search(command):
        return "list"
    return "other"


# ── ShellCache ────────────────────────────────────────────────────────────────

_UNCACHEABLE_RE = re.compile(r'\$\(|\`|\bdate\b|\$\{|\$[A-Z_]')


class ShellCache:
    """Thread-safe per-session shell command result cache.

    Key: (project_name, command) → result string.
    git_checkout invalidates all entries for a project.
    Only successful results are cached.
    Uses threading.Lock because get/set are called from asyncio.to_thread workers.
    """

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self._data: dict[tuple[str, str], str] = {}

    def get(self, project_name: str, command: str) -> str | None:
        with self._lock:
            return self._data.get((project_name, command))

    def set(self, project_name: str, command: str, result: str) -> None:
        if _UNCACHEABLE_RE.search(command):
            return  # commands with dynamic content are not cached
        with self._lock:
            self._data[(project_name, command)] = result

    def invalidate_project(self, project_name: str) -> None:
        with self._lock:
            keys = [k for k in self._data if k[0] == project_name]
            for k in keys:
                del self._data[k]


# ── Tool definitions (passed to Claude) ─────────────────────────────────────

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
        "name": "run_shell",
        "description": (
            "Run a shell command inside the project repository directory. "
            "Use this for all code exploration: grep, find, cat, head, awk, sed, ls, etc. "
            "Examples: 'grep -rn \"class Foo\" --include=\"*.java\"', "
            "'find . -name \"*.xml\" | head -20', "
            "'sed -n \"10,50p\" src/main/Foo.java'. "
            "Output is truncated at 8000 chars. Timeout 30s. "
            "Dangerous commands (rm, git push/commit, sudo, curl, wget, output redirection) are blocked."
        ),
        "input_schema": {
            "type": "object",
            "properties": {
                "project_name": {
                    "type": "string",
                    "description": "Local directory name of the project (sets the working directory)",
                },
                "command": {
                    "type": "string",
                    "description": "Shell command to execute inside the project root",
                },
            },
            "required": ["project_name", "command"],
        },
    },
]

# ── Tool execution ───────────────────────────────────────────────────────────


def execute_tool(
    name: str,
    inputs: dict,
    progress_cb: Callable[[str], None] | None = None,
) -> str:
    try:
        if name == "git_clone_or_update":
            return _git_clone_or_update(**inputs, progress_cb=progress_cb)
        elif name == "git_checkout":
            return _git_checkout(**inputs)
        elif name == "git_list_tags":
            return _git_list_tags(**inputs)
        elif name == "run_shell":
            return _run_shell(**inputs)
        else:
            return f"Unknown tool: {name}"
    except Exception as e:
        return f"Error executing {name}: {e}"


# ── Helpers ──────────────────────────────────────────────────────────────────


def _run(cmd: list[str], cwd: Path | None = None, timeout: int = 120) -> tuple[bool, str]:
    env = {**os.environ, **_ssh_env()}
    result = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, timeout=timeout)
    output = (result.stdout + result.stderr).strip()
    return result.returncode == 0, output


def _repo_path(project_name: str) -> Path:
    return CODE_CACHE_DIR / project_name


def _update_last_accessed(project_name: str) -> None:
    try:
        (_repo_path(project_name) / ".mimir_last_accessed").write_text(str(time.time()))
    except Exception:
        pass


def _check_disk_space() -> str | None:
    try:
        CODE_CACHE_DIR.mkdir(parents=True, exist_ok=True)
        usage = shutil.disk_usage(CODE_CACHE_DIR)
        if usage.free < 2 * 1024 ** 3:
            free_mb = usage.free // (1024 ** 2)
            return f"Rejected: disk space too low ({free_mb} MB free, need 2 GB)."
    except Exception:
        pass
    return None


def cleanup_old_repos(days: int = 30) -> list[str]:
    """Delete repos not accessed in the last `days` days. Returns list of removed project names."""
    if not CODE_CACHE_DIR.exists():
        return []
    now = time.time()
    cutoff = days * 86400
    removed = []
    for project_dir in CODE_CACHE_DIR.iterdir():
        if not project_dir.is_dir():
            continue
        marker = project_dir / ".mimir_last_accessed"
        if not marker.exists():
            continue
        try:
            last = float(marker.read_text())
            if now - last > cutoff:
                shutil.rmtree(project_dir)
                removed.append(project_dir.name)
        except Exception:
            pass
    return removed


# ── Tool implementations ─────────────────────────────────────────────────────


def _git_clone_or_update(
    repo_url: str,
    project_name: str,
    progress_cb: Callable[[str], None] | None = None,
) -> str:
    CODE_CACHE_DIR.mkdir(parents=True, exist_ok=True)

    disk_err = _check_disk_space()
    if disk_err:
        return disk_err

    repo = _repo_path(project_name)

    if repo.exists():
        ok, out = _run(["git", "fetch", "--all", "--tags", "--prune"], cwd=repo)
        if not ok:
            return f"fetch failed: {out}"
        _update_last_accessed(project_name)
        return f"Updated '{project_name}' (fetched latest tags & branches).\nPath: {repo}"

    # Clone with live progress via Popen
    env = {**os.environ, **_ssh_env()}
    cmd = ["git", "clone", "--progress", repo_url, str(repo)]
    try:
        proc = subprocess.Popen(
            cmd,
            stderr=subprocess.PIPE,
            stdout=subprocess.DEVNULL,
            text=True,
            env=env,
            bufsize=1,
        )
        assert proc.stderr is not None
        for line in proc.stderr:
            line = line.strip()
            if progress_cb and line and (
                "Receiving objects" in line
                or "Resolving deltas" in line
                or "Counting objects" in line
            ):
                progress_cb(line)
        proc.wait(timeout=300)
    except subprocess.TimeoutExpired:
        proc.kill()
        return "Clone timed out (300s)."
    except Exception as e:
        return f"Clone failed: {e}"

    if proc.returncode != 0:
        return f"Clone failed (exit {proc.returncode})."

    _update_last_accessed(project_name)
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


def _run_shell(project_name: str, command: str) -> str:
    blocked = _check_dangerous(command)
    if blocked:
        return f"Blocked: command contains dangerous pattern '{blocked}'. Use read-only commands only."

    repo = _repo_path(project_name)
    if not repo.exists():
        return f"Repo '{project_name}' not found locally. Run git_clone_or_update first."

    env = {**os.environ, **_ssh_env()}
    try:
        result = subprocess.run(
            command,
            shell=True,
            cwd=repo,
            capture_output=True,
            text=True,
            timeout=30,
            env=env,
        )
        output = (result.stdout + result.stderr).strip()
    except subprocess.TimeoutExpired:
        return "Command timed out (30s). Try a more targeted command."
    except Exception as e:
        return f"Command failed: {e}"

    if not output:
        return "(no output)"

    if len(output) > 8000:
        output = output[:8000] + "\n\n... [truncated at 8000 chars]"

    return output
