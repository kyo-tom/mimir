"""
FastAPI server with WebSocket endpoint for Mimir Code Q&A Agent.
"""
import asyncio
import json
import os
import time
from contextlib import asynccontextmanager
from pathlib import Path

import yaml
from dotenv import load_dotenv
from fastapi import FastAPI, WebSocket, WebSocketDisconnect
from fastapi.responses import FileResponse, JSONResponse
from fastapi.staticfiles import StaticFiles

load_dotenv()

from .history import get_history, save_qa
from .ssh_setup import setup as setup_ssh
from .tools import ShellCache, cleanup_old_repos

setup_ssh()

ROOT_DIR = Path(__file__).parent.parent.parent
FRONTEND_DIR = ROOT_DIR / "frontend"
PROJECTS_FILE = ROOT_DIR / "projects.yml"

# ── Session store ────────────────────────────────────────────────────────────

# session_id -> list of message dicts (JSON-serializable)
sessions: dict[str, list[dict]] = {}
# session_id -> last-accessed timestamp
session_timestamps: dict[str, float] = {}
# session_id -> ShellCache (per-session shell result cache)
session_caches: dict[str, ShellCache] = {}

SESSION_TTL = 2 * 3600  # 2 hours


async def _periodic_cleanup() -> None:
    """Background task: clean sessions and old repos periodically."""
    while True:
        await asyncio.sleep(3600)  # every hour
        now = time.time()

        # Expire inactive sessions
        expired = [sid for sid, ts in session_timestamps.items() if now - ts > SESSION_TTL]
        for sid in expired:
            sessions.pop(sid, None)
            session_timestamps.pop(sid, None)
            session_caches.pop(sid, None)

        # Clean repos not accessed in 30 days (runs in thread to avoid blocking)
        try:
            removed = await asyncio.to_thread(cleanup_old_repos, 30)
            if removed:
                print(f"[cleanup] Removed old repos: {removed}")
        except Exception as e:
            print(f"[cleanup] Error cleaning repos: {e}")


@asynccontextmanager
async def lifespan(app: FastAPI):
    task = asyncio.create_task(_periodic_cleanup())
    yield
    task.cancel()
    try:
        await task
    except asyncio.CancelledError:
        pass


app = FastAPI(title="Mimir Code Q&A Agent", lifespan=lifespan)
app.mount("/static", StaticFiles(directory=str(FRONTEND_DIR)), name="static")


# ── Helpers ──────────────────────────────────────────────────────────────────


def load_projects() -> dict[str, str]:
    if not PROJECTS_FILE.exists():
        return {}
    with open(PROJECTS_FILE, encoding="utf-8") as f:
        data = yaml.safe_load(f) or {}
    return data.get("projects", {})


# ── HTTP routes ──────────────────────────────────────────────────────────────


@app.get("/")
async def index():
    return FileResponse(str(FRONTEND_DIR / "index.html"))


@app.get("/api/projects")
async def get_projects():
    return JSONResponse(load_projects())


@app.get("/api/session/{session_id}/clear")
async def clear_session(session_id: str):
    sessions.pop(session_id, None)
    session_timestamps.pop(session_id, None)
    session_caches.pop(session_id, None)
    return JSONResponse({"ok": True})


@app.get("/api/history")
async def api_history(project: str = "", ref: str = "", limit: int = 50):
    rows = get_history(
        project_name=project or None,
        git_ref=ref or None,
        limit=min(limit, 200),
    )
    return JSONResponse(rows)


# ── WebSocket handler ────────────────────────────────────────────────────────


@app.websocket("/ws/ask")
async def websocket_ask(ws: WebSocket):
    await ws.accept()
    try:
        raw = await ws.receive_text()
        payload = json.loads(raw)

        project_name = payload.get("project_name", "").strip()
        git_ref = payload.get("git_ref", "").strip()
        question = payload.get("question", "").strip()
        session_id = payload.get("session_id", "").strip()

        repo_url = payload.get("repo_url", "").strip()
        if not repo_url and project_name:
            repo_url = load_projects().get(project_name, "")

        if not all([repo_url, project_name, git_ref, question]):
            await ws.send_json({
                "type": "error",
                "text": "Missing required fields (repo_url not found in payload or projects.yml).",
            })
            await ws.close()
            return

        # Load session history if available
        initial_messages: list[dict] | None = None
        if session_id and session_id in sessions:
            initial_messages = sessions[session_id]

        # Get or create per-session shell cache
        cache: ShellCache | None = None
        if session_id:
            if session_id not in session_caches:
                session_caches[session_id] = ShellCache()
            cache = session_caches[session_id]

        # Container for updated messages after the agent finishes
        out_messages: list[dict] = []

        from .agent import run_agent

        answer_parts: list[str] = []

        async for event in run_agent(
            repo_url=repo_url,
            project_name=project_name,
            git_ref=git_ref,
            question=question,
            initial_messages=initial_messages,
            out_messages=out_messages,
            shell_cache=cache,
        ):
            if event["type"] == "text_delta":
                answer_parts.append(event["text"])
            await ws.send_json(event)

        # Persist session
        if session_id and out_messages:
            sessions[session_id] = out_messages
            session_timestamps[session_id] = time.time()

        # Save Q&A to history
        answer = "".join(answer_parts).strip()
        if answer:
            try:
                await asyncio.to_thread(save_qa, project_name, git_ref, question, answer)
            except Exception as e:
                print(f"[history] Failed to save: {e}")

    except WebSocketDisconnect:
        pass
    except Exception as e:
        try:
            await ws.send_json({"type": "error", "text": str(e)})
        except Exception:
            pass


def main():
    import uvicorn
    uvicorn.run("mimir.server:app", host="0.0.0.0", port=8000, reload=True)


if __name__ == "__main__":
    main()
