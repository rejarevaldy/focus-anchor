"""Write the Focus Anchor app icon to a file (.ico on Windows, .png elsewhere)."""

from __future__ import annotations

import sys

from PySide6.QtGui import QGuiApplication

from focus_anchor.qt.theme import app_icon


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: make_icon.py <output.ico|output.png>", file=sys.stderr)
        return 2
    _app = QGuiApplication.instance() or QGuiApplication(["make_icon"])  # noqa: F841
    size = 256
    ok = app_icon().pixmap(size, size).save(sys.argv[1])
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
