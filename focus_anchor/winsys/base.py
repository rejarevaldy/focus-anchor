"""Platform-neutral window description shared by every window-system backend."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class WindowInfo:
    window_id: int
    wm_class: str  # X11: WM_CLASS · Windows: "<exe name> <window class>"
    title: str

    @property
    def searchable_text(self) -> str:
        return f"{self.wm_class} {self.title}".lower()

    @property
    def short_label(self) -> str:
        if self.title:
            return self.title[:48] + ("…" if len(self.title) > 48 else "")
        return self.wm_class or hex(self.window_id)
