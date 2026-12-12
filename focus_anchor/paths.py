"""Per-platform locations for data, config, and cache files.

Linux keeps the XDG layout used since 0.1. Windows uses %LOCALAPPDATA% (data/cache)
and %APPDATA% (config). Every path can still be overridden by environment variables.
"""

from __future__ import annotations

import os
import sys
from pathlib import Path

IS_WINDOWS = sys.platform == "win32"
APP_NAME = "focus-anchor"


def _env_dir(var: str, fallback: Path) -> Path:
    raw = os.environ.get(var)
    return Path(raw) if raw else fallback


def data_dir() -> Path:
    if IS_WINDOWS:
        return _env_dir("LOCALAPPDATA", Path.home() / "AppData" / "Local") / APP_NAME
    return _env_dir("XDG_DATA_HOME", Path.home() / ".local" / "share") / APP_NAME


def config_dir() -> Path:
    if IS_WINDOWS:
        return _env_dir("APPDATA", Path.home() / "AppData" / "Roaming") / APP_NAME
    return _env_dir("XDG_CONFIG_HOME", Path.home() / ".config") / APP_NAME


def cache_dir() -> Path:
    # The BB bridge plugin writes `~/.cache/focus-anchor-bb.json` by default on every OS,
    # so the cache root stays `~/.cache` on Windows too (unless XDG_CACHE_HOME is set).
    return _env_dir("XDG_CACHE_HOME", Path.home() / ".cache")


def pets_dir() -> Path:
    codex_home = os.environ.get("CODEX_HOME")
    if codex_home:
        return Path(codex_home) / "pets"
    return Path.home() / ".codex" / "pets"
