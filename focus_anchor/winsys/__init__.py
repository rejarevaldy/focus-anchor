"""Window-system abstraction: picks the Win32 or X11 backend at import time.

Exposes `get_active_window()`, `activate_window(id)`, `list_windows()` and `find_bb_window_id()`.
On unsupported sessions (e.g. pure Wayland, macOS) every call degrades to a harmless no-op.
"""

from __future__ import annotations

import sys
from typing import Optional

from .base import WindowInfo

__all__ = [
    "WindowInfo",
    "BACKEND",
    "get_active_window",
    "activate_window",
    "list_windows",
    "find_bb_window_id",
]

if sys.platform == "win32":
    from .windows import activate_window, get_active_window, list_windows

    BACKEND = "win32"
elif sys.platform.startswith("linux"):
    from .x11 import activate_window, get_active_window, list_windows

    BACKEND = "x11"
else:  # pragma: no cover - other platforms
    BACKEND = "none"

    def get_active_window() -> Optional[WindowInfo]:
        return None

    def activate_window(window_id: int) -> bool:
        return False

    def list_windows() -> list[WindowInfo]:
        return []


def find_bb_window_id() -> Optional[int]:
    """Find the BB desktop app window, falling back to a browser tab showing getbb.app."""
    browser_fallback: Optional[int] = None
    for win in list_windows():
        text = win.searchable_text
        if "bb-desktop" in text or text.split(" ", 1)[0] in ("bb", "bb-desktop"):
            return win.window_id
        if browser_fallback is None and ("getbb.app" in text or "bb —" in text):
            browser_fallback = win.window_id
    return browser_fallback
