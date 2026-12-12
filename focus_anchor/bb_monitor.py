"""Background monitor for local BB threads via the Focus Anchor BB plugin bridge file."""

from __future__ import annotations

import json
import os
import re
import subprocess
import threading
import urllib.error
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Optional

from .paths import cache_dir, config_dir


@dataclass(frozen=True)
class BBThreadSummary:
    id: str
    title: str
    status: str  # "active" | "idle" | "error"
    updated_at: str = ""


@dataclass(frozen=True)
class BBMonitorSnapshot:
    active: tuple[BBThreadSummary, ...]
    newly_finished: tuple[BBThreadSummary, ...]
    newly_errored: tuple[BBThreadSummary, ...]
    recent_finished: tuple[BBThreadSummary, ...]
    recent_threads: tuple[BBThreadSummary, ...] = ()
    available: bool = True


def default_bridge_path() -> Path:
    env_path = os.environ.get("FOCUS_ANCHOR_BB_STATE")
    if env_path:
        return Path(env_path)
    return cache_dir() / "focus-anchor-bb.json"


def default_open_config_path() -> Path:
    return config_dir() / "bb-open.json"


def _plugin_endpoint(route: str) -> Optional[tuple[str, str, str]]:
    """Return (endpoint, token, ssh_host) for a Focus Anchor plugin route, or None if unconfigured."""
    cfg_path = default_open_config_path()
    bridge_path = default_bridge_path()
    if not cfg_path.is_file():
        return None
    try:
        cfg = json.loads(cfg_path.read_text(encoding="utf-8"))
        token = str(cfg.get("token") or "").strip()
        ssh_host = str(cfg.get("sshHost") or "").strip()
        base_url = str(cfg.get("baseUrl") or "").rstrip("/")
        if not token:
            return None
        if not base_url and bridge_path.is_file():
            bridge = json.loads(bridge_path.read_text(encoding="utf-8"))
            base_url = str(bridge.get("loopbackBaseUrl") or "").rstrip("/")
        if not base_url:
            return None
    except (OSError, ValueError):
        return None
    return f"{base_url}/api/v1/plugins/focus-anchor/http/{route}", token, ssh_host


def _post_plugin(endpoint: str, token: str, ssh_host: str, payload: dict, timeout: float) -> str:
    """POST JSON to the plugin. Direct HTTP when reachable, else curl over SSH on the BB host.

    The token is never placed on a command line: urllib sends it as a header, and the SSH path
    feeds it to `curl -K -` over stdin.
    """
    body = json.dumps(payload)
    if not ssh_host:
        req = urllib.request.Request(
            endpoint,
            data=body.encode("utf-8"),
            method="POST",
            headers={"Content-Type": "application/json", "x-bb-plugin-token": token},
        )
        try:
            with urllib.request.urlopen(req, timeout=timeout) as resp:  # noqa: S310 - local/bb URL
                return resp.read().decode("utf-8", errors="replace")
        except (OSError, urllib.error.URLError, ValueError):
            return ""
    escaped = body.replace("\\", "\\\\").replace('"', '\\"')
    curl_cfg = (
        f'url = "{endpoint}"\n'
        f'request = "POST"\n'
        f'header = "Content-Type: application/json"\n'
        f'header = "x-bb-plugin-token: {token}"\n'
        f'data = "{escaped}"\n'
    )
    cmd = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=4", ssh_host, f"curl -sS -m {int(timeout)} -K -"]
    try:
        proc = subprocess.run(
            cmd,
            input=curl_cfg,
            text=True,
            capture_output=True,
            timeout=timeout + 4.0,
            check=False,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
    except (OSError, subprocess.SubprocessError):
        return ""
    return proc.stdout if proc.returncode == 0 else ""


def open_bb_thread(thread_id: str) -> None:
    """Ask the Focus Anchor BB plugin to open a specific thread in the active BB client."""
    if not thread_id or not re.match(r"^thr_[a-zA-Z0-9_-]+$", thread_id):
        return
    target = _plugin_endpoint("open")
    if target is None:
        return
    endpoint, token, ssh_host = target
    threading.Thread(
        target=_post_plugin,
        args=(endpoint, token, ssh_host, {"threadId": thread_id}, 5.0),
        daemon=True,
    ).start()


def resolve_bb_thread_titles(
    thread_ids: list[str],
    on_resolved: Callable[[dict[str, str]], None],
) -> None:
    """Resolve real BB thread titles for arbitrary thread IDs via the plugin /resolve route."""
    clean_ids = [
        tid.strip()
        for tid in thread_ids
        if tid and re.match(r"^thr_[a-zA-Z0-9_-]+$", tid.strip())
    ][:50]
    if not clean_ids:
        return
    target = _plugin_endpoint("resolve")
    if target is None:
        return
    endpoint, token, ssh_host = target

    def _run() -> None:
        raw = _post_plugin(endpoint, token, ssh_host, {"threadIds": clean_ids}, 6.0)
        if not raw.strip():
            return
        try:
            resp = json.loads(raw)
        except ValueError:
            return
        resolved: dict[str, str] = {}
        for item in resp.get("threads") or []:
            tid = str(item.get("id") or "")
            title = str(item.get("title") or "").strip()
            if tid and title and title != tid:
                resolved[tid] = title
        if resolved:
            on_resolved(resolved)

    threading.Thread(target=_run, daemon=True).start()


def _parse_entry(entry: dict, fallback_status: str) -> Optional[BBThreadSummary]:
    if not isinstance(entry, dict):
        return None
    tid = str(entry.get("id") or "")
    if not tid:
        return None
    title = (entry.get("title") or "").strip() or f"Thread {tid[:10]}"
    status = str(entry.get("status") or fallback_status).lower()
    updated_at = str(entry.get("updatedAt") or "")
    return BBThreadSummary(id=tid, title=title, status=status, updated_at=updated_at)


def parse_threads_json(raw_json: str) -> list[BBThreadSummary]:
    data = json.loads(raw_json)
    if not isinstance(data, list):
        return []
    out: list[BBThreadSummary] = []
    for entry in data:
        item = _parse_entry(entry, "idle")
        if item is not None:
            out.append(item)
    return out


class BBStateTracker:
    """Pure state-diff tracker for BB thread transitions (active -> idle / error)."""

    def __init__(self, max_recent: int = 6) -> None:
        self._initialized = False
        self._prev_statuses: dict[str, str] = {}
        self._seen_finished_keys: set[tuple[str, str]] = set()
        self._seen_errored_keys: set[tuple[str, str]] = set()
        self._recent_finished: list[BBThreadSummary] = []
        self._max_recent = max_recent

    def update(self, threads: list[BBThreadSummary]) -> BBMonitorSnapshot:
        active = tuple(t for t in threads if t.status == "active")
        newly_finished: list[BBThreadSummary] = []
        newly_errored: list[BBThreadSummary] = []

        if self._initialized:
            for t in threads:
                prev = self._prev_statuses.get(t.id)
                if prev == "active" and t.status == "idle":
                    newly_finished.append(t)
                    self._push_recent(t)
                elif prev == "active" and t.status == "error":
                    newly_errored.append(t)
        else:
            self._initialized = True

        self._prev_statuses = {t.id: t.status for t in threads}
        return BBMonitorSnapshot(
            active=active,
            newly_finished=tuple(newly_finished),
            newly_errored=tuple(newly_errored),
            recent_finished=tuple(self._recent_finished),
            available=True,
        )

    def update_from_bridge(self, payload: dict) -> BBMonitorSnapshot:
        active_list = [
            item
            for entry in (payload.get("active") or [])
            if (item := _parse_entry(entry, "active")) is not None
        ]
        finished_list = [
            item
            for entry in (payload.get("recentFinished") or [])
            if (item := _parse_entry(entry, "idle")) is not None
        ]
        errored_list = [
            item
            for entry in (payload.get("recentErrored") or [])
            if (item := _parse_entry(entry, "error")) is not None
        ]
        recent_all = [
            item
            for entry in (payload.get("recentThreads") or [])
            if (item := _parse_entry(entry, "idle")) is not None
        ]

        newly_finished: list[BBThreadSummary] = []
        newly_errored: list[BBThreadSummary] = []

        for item in finished_list:
            key = (item.id, item.updated_at)
            if key not in self._seen_finished_keys:
                self._seen_finished_keys.add(key)
                if self._initialized:
                    newly_finished.append(item)

        for item in errored_list:
            key = (item.id, item.updated_at)
            if key not in self._seen_errored_keys:
                self._seen_errored_keys.add(key)
                if self._initialized:
                    newly_errored.append(item)

        self._initialized = True
        self._recent_finished = finished_list[: self._max_recent]

        return BBMonitorSnapshot(
            active=tuple(active_list),
            newly_finished=tuple(newly_finished),
            newly_errored=tuple(newly_errored),
            recent_finished=tuple(self._recent_finished),
            recent_threads=tuple(recent_all),
            available=True,
        )

    def _push_recent(self, thread: BBThreadSummary) -> None:
        self._recent_finished = [t for t in self._recent_finished if t.id != thread.id]
        self._recent_finished.insert(0, thread)
        del self._recent_finished[self._max_recent :]


class BBMonitor:
    """Watches ~/.cache/focus-anchor-bb.json written in real time by bb-plugin-focus-anchor."""

    def __init__(
        self,
        on_snapshot: Callable[[BBMonitorSnapshot], None],
        interval_seconds: float = 1.0,
        bridge_path: Optional[Path] = None,
    ) -> None:
        self._on_snapshot = on_snapshot
        self._interval = max(0.5, interval_seconds)
        self._bridge_path = bridge_path or default_bridge_path()
        self._tracker = BBStateTracker()
        self._stop = threading.Event()
        self._thread: Optional[threading.Thread] = None
        self._last_mtime_ns: int = -1
        self.enabled: bool = True

    def start(self) -> None:
        if self._thread and self._thread.is_alive():
            return
        self._stop.clear()
        self._thread = threading.Thread(target=self._loop, daemon=True)
        self._thread.start()

    def stop(self) -> None:
        self._stop.set()

    def _loop(self) -> None:
        while not self._stop.is_set():
            if self.enabled:
                snap = self._poll_bridge()
                if snap is not None:
                    self._on_snapshot(snap)
            self._stop.wait(self._interval)

    def _poll_bridge(self) -> Optional[BBMonitorSnapshot]:
        try:
            st = self._bridge_path.stat()
        except OSError:
            return None
        if st.st_mtime_ns == self._last_mtime_ns:
            return None
        try:
            payload = json.loads(self._bridge_path.read_text(encoding="utf-8"))
            if not isinstance(payload, dict):
                return None
            self._last_mtime_ns = st.st_mtime_ns
            return self._tracker.update_from_bridge(payload)
        except (OSError, ValueError):
            return None
