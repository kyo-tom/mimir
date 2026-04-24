"""SQLite-based Q&A history for Mimir."""
import sqlite3
import time
from pathlib import Path

_ROOT_DIR = Path(__file__).parent.parent.parent
_DB_PATH = _ROOT_DIR / "mimir_history.db"


def _get_conn() -> sqlite3.Connection:
    conn = sqlite3.connect(str(_DB_PATH))
    conn.row_factory = sqlite3.Row
    return conn


def _init_db() -> None:
    with _get_conn() as conn:
        conn.execute("""
            CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                project_name TEXT NOT NULL,
                git_ref TEXT NOT NULL,
                question TEXT NOT NULL,
                answer TEXT NOT NULL,
                created_at REAL NOT NULL
            )
        """)


_init_db()


def save_qa(project_name: str, git_ref: str, question: str, answer: str) -> None:
    with _get_conn() as conn:
        conn.execute(
            "INSERT INTO history (project_name, git_ref, question, answer, created_at) VALUES (?, ?, ?, ?, ?)",
            (project_name, git_ref, question, answer, time.time()),
        )


def get_history(
    project_name: str | None = None,
    git_ref: str | None = None,
    limit: int = 50,
) -> list[dict]:
    with _get_conn() as conn:
        conditions: list[str] = []
        params: list = []
        if project_name:
            conditions.append("project_name = ?")
            params.append(project_name)
        if git_ref:
            conditions.append("git_ref = ?")
            params.append(git_ref)

        where = (" WHERE " + " AND ".join(conditions)) if conditions else ""
        params.append(limit)

        rows = conn.execute(
            f"SELECT id, project_name, git_ref, question, answer, created_at FROM history{where} ORDER BY created_at DESC LIMIT ?",
            params,
        ).fetchall()

        return [dict(row) for row in rows]
