"""Focus Anchor command-line entry point (shared by Linux and Windows)."""

from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path

from . import __version__
from .db import TaskStore
from .i18n import set_language, tr
from .ipc import send_command


def _configure_stdout() -> None:
    # Windows consoles default to a legacy code page; task titles are often non-ASCII.
    for stream in (sys.stdout, sys.stderr):
        if stream is not None and hasattr(stream, "reconfigure"):
            try:
                stream.reconfigure(encoding="utf-8", errors="replace")
            except (OSError, ValueError):
                pass


def main(argv: list[str] | None = None) -> int:
    _configure_stdout()
    parser = argparse.ArgumentParser(
        prog="focus-anchor",
        description="Single-task HUD, interrupt stack and detour guard for Windows and Linux.",
    )
    parser.add_argument("--capture", action="store_true", help="open the quick-capture popup")
    parser.add_argument("--sela", action="store_true", help="open the urgent interrupt (Sela) popup")
    parser.add_argument("--queue", action="store_true", help="open the queue window")
    parser.add_argument("--status", action="store_true", help="print the active #1 task")
    parser.add_argument("--week", action="store_true", help="print this week's completed tasks as Markdown")
    parser.add_argument("--quit", action="store_true", help="ask a running instance to quit")
    parser.add_argument("--lang", choices=("auto", "en", "id"), help="language for --status / --week output")
    parser.add_argument("--version", action="store_true", help="print the version")
    args = parser.parse_args(argv)

    if args.version:
        print(f"focus-anchor {__version__}")
        return 0

    if args.week or args.status:
        store = TaskStore()
        try:
            set_language(args.lang or store.get_setting("language"))
            if args.week:
                print(store.format_completed_markdown(scope="week"), end="")
            else:
                active = store.get_active_task()
                if active is None:
                    print(tr("cli.no_active"))
                else:
                    step = f" -> {active.next_step}" if active.next_step else ""
                    n = len(store.list_tasks("today"))
                    print(tr("cli.status", kind=active.kind, title=active.title, step=step, n=n))
        finally:
            store.close()
        return 0

    if args.quit:
        return 0 if send_command("QUIT") else 1

    # Forward to an already-running instance (single instance per user).
    if args.capture and send_command("CAPTURE"):
        return 0
    if args.sela and send_command("SELA"):
        return 0
    if args.queue and send_command("QUEUE"):
        return 0
    if not (args.capture or args.sela or args.queue) and send_command("SHOW"):
        return 0

    # Single-seat X11 sessions launched from a shell without DISPLAY.
    if sys.platform.startswith("linux") and not os.environ.get("DISPLAY") and Path("/tmp/.X11-unix/X1").exists():
        os.environ["DISPLAY"] = ":1"

    try:
        from .qt.app import run
    except ImportError as exc:  # pragma: no cover - depends on environment
        print(f"PySide6 is required for the desktop UI: {exc}\n  pip install PySide6", file=sys.stderr)
        return 1

    initial = "sela" if args.sela else ("capture" if args.capture else ("queue" if args.queue else None))
    return run(initial)


def gui_main() -> int:
    """Entry point for the windowed launcher (no console on Windows)."""
    return main()


if __name__ == "__main__":
    raise SystemExit(main())
