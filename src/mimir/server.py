"""
FastAPI server with WebSocket endpoint for Mimir Code Q&A Agent.
"""
import json
import os
from pathlib import Path

import yaml
from dotenv import load_dotenv
from fastapi import FastAPI, WebSocket, WebSocketDisconnect
from fastapi.responses import FileResponse, JSONResponse
from fastapi.staticfiles import StaticFiles

load_dotenv()

from .ssh_setup import setup as setup_ssh
setup_ssh()

app = FastAPI(title="Mimir Code Q&A Agent")

# Project root: src/mimir/ → src/ → project root
ROOT_DIR = Path(__file__).parent.parent.parent
FRONTEND_DIR = ROOT_DIR / "frontend"
PROJECTS_FILE = ROOT_DIR / "projects.yml"
app.mount("/static", StaticFiles(directory=str(FRONTEND_DIR)), name="static")


def load_projects() -> dict[str, str]:
    if not PROJECTS_FILE.exists():
        return {}
    with open(PROJECTS_FILE, encoding="utf-8") as f:
        data = yaml.safe_load(f) or {}
    return data.get("projects", {})


@app.get("/")
async def index():
    return FileResponse(str(FRONTEND_DIR / "index.html"))


@app.get("/api/projects")
async def get_projects():
    """Return configured projects as {name: repo_url} dict."""
    return JSONResponse(load_projects())


@app.websocket("/ws/ask")
async def websocket_ask(ws: WebSocket):
    await ws.accept()
    try:
        raw = await ws.receive_text()
        payload = json.loads(raw)

        project_name = payload.get("project_name", "").strip()
        git_ref = payload.get("git_ref", "").strip()
        question = payload.get("question", "").strip()

        # repo_url: use payload value or fall back to projects.yml
        repo_url = payload.get("repo_url", "").strip()
        if not repo_url and project_name:
            repo_url = load_projects().get(project_name, "")

        if not all([repo_url, project_name, git_ref, question]):
            await ws.send_json({"type": "error", "text": "Missing required fields (repo_url not found in payload or projects.yml)."})
            await ws.close()
            return

        from .agent import run_agent

        async for event in run_agent(repo_url, project_name, git_ref, question):
            await ws.send_json(event)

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
