"""Per-session environment construction for isolated native launches."""

from __future__ import annotations

import os
from pathlib import Path

from .report import write_json


def session_environment_key(session: str, language: str, theme: str) -> str:
    return f"{session}-{language.casefold()}-{theme.casefold()}"


def isolated_environment(
    run_dir: Path,
    workspace: Path,
    session: str,
    language: str = "en-US",
    theme: str = "Dark",
) -> dict[str, str]:
    key = session_environment_key(session, language, theme)
    app_dir = run_dir / f"app-{key}"
    backup_dir = app_dir / "backups"
    backup_dir.mkdir(parents=True)
    # Keep the welcome session's requested folder inside this private run,
    # with no loadable fixture or inherited last-session configuration.
    folder = (
        workspace
        if session == "loaded"
        else run_dir / "welcome-folder-does-not-exist"
    )
    write_json(
        app_dir / "config.json",
        {
            "last_game_folder": str(folder),
            "current_language": language,
            "theme_mode": theme.casefold(),
        },
    )
    environment = os.environ.copy()
    environment.update(
        GTK_IM_MODULE="gtk-im-context-simple",
        FEFW_APP_DIR=str(app_dir),
        FEFW_BACKUP_DIR=str(backup_dir),
        GDK_BACKEND="x11",
        QT_IM_MODULE="simple",
        XMODIFIERS="@im=none",
    )
    return environment


def isolated_environments(
    run_dir: Path, workspace: Path, language: str = "en-US", theme: str = "Dark"
) -> dict[str, dict[str, str]]:
    return {
        session: isolated_environment(run_dir, workspace, session, language, theme)
        for session in ("welcome", "loaded")
    }
