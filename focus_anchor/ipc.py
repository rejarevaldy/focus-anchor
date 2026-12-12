"""Single-instance IPC so `focus-anchor --capture` talks instantly to a running instance.

Linux uses a user-private Unix socket; Windows uses a per-user named pipe. Both come from
`multiprocessing.connection`, so there are no extra dependencies.
"""

from __future__ import annotations

import getpass
import os
import re
import threading
from multiprocessing.connection import Client, Listener
from pathlib import Path
from typing import Callable

from .paths import IS_WINDOWS

_AUTHKEY = b"focus-anchor-ipc-v1"


def _user_tag() -> str:
    if hasattr(os, "getuid"):
        return str(os.getuid())
    try:
        name = getpass.getuser()
    except Exception:  # noqa: BLE001 - getuser can raise several OS-specific errors
        name = "user"
    return re.sub(r"[^A-Za-z0-9_.-]", "_", name) or "user"


def ipc_address() -> str:
    override = os.environ.get("FOCUS_ANCHOR_IPC")
    if override:
        return override
    if IS_WINDOWS:
        return rf"\\.\pipe\focus-anchor-{_user_tag()}"
    runtime = os.environ.get("XDG_RUNTIME_DIR")
    base = Path(runtime) if runtime else Path("/tmp")
    return str(base / f"focus-anchor-{_user_tag()}.sock")


def _family(address: str) -> str:
    return "AF_PIPE" if address.startswith("\\\\") else "AF_UNIX"


def send_command(command: str) -> bool:
    """Deliver a command to a running instance. Returns False when none is listening."""
    address = ipc_address()
    if _family(address) == "AF_UNIX" and not os.path.exists(address):
        return False
    try:
        with Client(address, family=_family(address), authkey=_AUTHKEY) as conn:
            conn.send_bytes(command.strip().encode("utf-8")[:256])
        return True
    except (OSError, EOFError, ValueError):
        return False


class IPCServer:
    def __init__(self, on_command: Callable[[str], None]) -> None:
        self._on_command = on_command
        self._stop = threading.Event()
        self._listener: Listener | None = None
        self._thread: threading.Thread | None = None
        self._address = ipc_address()

    def start(self) -> bool:
        family = _family(self._address)
        if family == "AF_UNIX" and os.path.exists(self._address):
            try:
                os.unlink(self._address)
            except OSError:
                pass
        try:
            self._listener = Listener(self._address, family=family, authkey=_AUTHKEY)
        except OSError:
            return False
        self._thread = threading.Thread(target=self._serve, name="focus-anchor-ipc", daemon=True)
        self._thread.start()
        return True

    def _serve(self) -> None:
        assert self._listener is not None
        while not self._stop.is_set():
            try:
                conn = self._listener.accept()
            except (OSError, EOFError):
                if self._stop.is_set():
                    break
                continue
            except Exception:  # noqa: BLE001 - e.g. AuthenticationError from a stray client
                continue
            with conn:
                try:
                    if conn.poll(1.0):
                        data = conn.recv_bytes(256).decode("utf-8", errors="ignore").strip()
                        if data:
                            self._on_command(data)
                except (OSError, EOFError):
                    pass

    def stop(self) -> None:
        self._stop.set()
        if self._listener is not None:
            try:
                self._listener.close()
            except OSError:
                pass
        if _family(self._address) == "AF_UNIX" and os.path.exists(self._address):
            try:
                os.unlink(self._address)
            except OSError:
                pass
