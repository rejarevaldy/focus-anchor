"""System-wide hotkeys on Windows via RegisterHotKey (Linux uses the desktop's shortcut settings).

The combo string looks like "Ctrl+Alt+T". Two hotkeys are registered: the combo itself
(quick capture) and the combo plus Shift (urgent interrupt / Sela).
"""

from __future__ import annotations

import sys
import threading
from typing import Optional

from PySide6.QtCore import QObject, Signal

MOD_ALT = 0x0001
MOD_CONTROL = 0x0002
MOD_SHIFT = 0x0004
MOD_WIN = 0x0008
MOD_NOREPEAT = 0x4000
WM_HOTKEY = 0x0312
WM_QUIT = 0x0012

_NAMED_KEYS = {
    "SPACE": 0x20,
    "ENTER": 0x0D,
    "RETURN": 0x0D,
    "TAB": 0x09,
    "ESC": 0x1B,
    "INSERT": 0x2D,
    "HOME": 0x24,
    "END": 0x23,
    "PAGEUP": 0x21,
    "PAGEDOWN": 0x22,
    "PAUSE": 0x13,
    "`": 0xC0,
    ";": 0xBA,
    "/": 0xBF,
    ".": 0xBE,
    ",": 0xBC,
}


def parse_combo(combo: str) -> Optional[tuple[int, int]]:
    """Parse "Ctrl+Alt+T" into (modifiers, virtual key). Returns None when invalid."""
    parts = [p.strip().upper() for p in (combo or "").replace(" ", "").split("+") if p.strip()]
    if not parts:
        return None
    mods = 0
    for p in parts[:-1]:
        if p in ("CTRL", "CONTROL"):
            mods |= MOD_CONTROL
        elif p == "ALT":
            mods |= MOD_ALT
        elif p == "SHIFT":
            mods |= MOD_SHIFT
        elif p in ("WIN", "SUPER", "META"):
            mods |= MOD_WIN
        else:
            return None
    key = parts[-1]
    if len(key) == 1 and key.isalnum():
        vk = ord(key)
    elif key.startswith("F") and key[1:].isdigit() and 1 <= int(key[1:]) <= 24:
        vk = 0x70 + int(key[1:]) - 1
    elif key in _NAMED_KEYS:
        vk = _NAMED_KEYS[key]
    else:
        return None
    if mods == 0:
        return None  # a bare key would hijack normal typing
    return mods, vk


class GlobalHotkeys(QObject):
    """Owns a background thread with its own Win32 message loop."""

    capture = Signal()
    sela = Signal()
    failed = Signal(str)

    def __init__(self) -> None:
        super().__init__()
        self._thread: Optional[threading.Thread] = None
        self._thread_id = 0
        self._combo = ""

    @staticmethod
    def supported() -> bool:
        return sys.platform == "win32"

    def register(self, combo: str) -> None:
        self.unregister()
        self._combo = combo
        parsed = parse_combo(combo)
        if not self.supported() or parsed is None:
            return
        ready = threading.Event()
        self._thread = threading.Thread(target=self._loop, args=(parsed, ready), name="focus-anchor-hotkey", daemon=True)
        self._thread.start()
        ready.wait(1.0)

    def unregister(self) -> None:
        if self._thread is not None and self._thread_id:
            import ctypes

            ctypes.windll.user32.PostThreadMessageW(self._thread_id, WM_QUIT, 0, 0)
            self._thread.join(1.0)
        self._thread = None
        self._thread_id = 0

    def _loop(self, parsed: tuple[int, int], ready: threading.Event) -> None:
        import ctypes
        from ctypes import wintypes

        user32 = ctypes.windll.user32
        kernel32 = ctypes.windll.kernel32
        self._thread_id = kernel32.GetCurrentThreadId()
        mods, vk = parsed
        ok_capture = user32.RegisterHotKey(None, 1, mods | MOD_NOREPEAT, vk)
        ok_sela = True
        if not mods & MOD_SHIFT:
            ok_sela = user32.RegisterHotKey(None, 2, mods | MOD_SHIFT | MOD_NOREPEAT, vk)
        ready.set()
        if not ok_capture:
            self.failed.emit(self._combo)
        elif not ok_sela:
            self.failed.emit(f"Shift+{self._combo}")
        msg = wintypes.MSG()
        try:
            while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
                if msg.message == WM_HOTKEY:
                    if msg.wParam == 1:
                        self.capture.emit()
                    elif msg.wParam == 2:
                        self.sela.emit()
        finally:
            user32.UnregisterHotKey(None, 1)
            user32.UnregisterHotKey(None, 2)
