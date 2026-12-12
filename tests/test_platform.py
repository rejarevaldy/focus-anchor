"""Tests for the cross-platform layer: i18n, IPC, hotkey parsing and window-system backend."""

from __future__ import annotations

import os
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

from focus_anchor import i18n
from focus_anchor.db import TaskStore
from focus_anchor.ipc import IPCServer, send_command


class TestI18n(unittest.TestCase):
    def test_every_string_has_both_languages(self) -> None:
        for key, pair in i18n.STRINGS.items():
            self.assertEqual(len(pair), len(i18n.SUPPORTED), key)
            self.assertTrue(all(pair), f"empty translation for {key}")

    def test_placeholders_match_between_languages(self) -> None:
        import string

        fmt = string.Formatter()
        for key, (en, idn) in i18n.STRINGS.items():
            en_fields = {f for _, f, _, _ in fmt.parse(en) if f}
            id_fields = {f for _, f, _, _ in fmt.parse(idn) if f}
            self.assertEqual(en_fields, id_fields, key)

    def test_explicit_language_and_fallback(self) -> None:
        self.assertEqual(i18n.tr("queue.tab_done", "en"), "Done")
        self.assertEqual(i18n.tr("queue.tab_done", "id"), "Selesai")
        self.assertEqual(i18n.tr("missing.key"), "missing.key")
        self.assertIn(i18n.resolve_language("auto"), i18n.SUPPORTED)

    def test_english_markdown_export(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            store = TaskStore(Path(tmp) / "t.db")
            try:
                t = store.add_task("Ship Windows build", kind="major")
                store.update_done_notes(t.id, problem="GTK on Windows", solution="Qt", action="Ported UI")
                store.complete_task(t.id)
                md = store.format_completed_markdown(scope="week", lang="en")
                self.assertIn("# Completed — This week", md)
                self.assertIn("Total completed: **1 tasks**", md)
                self.assertIn("Problem: GTK on Windows", md)
                self.assertIn("Solution: Qt", md)
            finally:
                store.close()


class TestHotkeyParsing(unittest.TestCase):
    def setUp(self) -> None:
        try:
            from focus_anchor.qt.hotkey import MOD_ALT, MOD_CONTROL, MOD_SHIFT, parse_combo
        except ImportError:
            self.skipTest("PySide6 not installed")
        self.parse = parse_combo
        self.mods = (MOD_CONTROL, MOD_ALT, MOD_SHIFT)

    def test_parse_valid(self) -> None:
        ctrl, alt, shift = self.mods
        self.assertEqual(self.parse("Ctrl+Alt+T"), (ctrl | alt, ord("T")))
        self.assertEqual(self.parse("ctrl + shift + space"), (ctrl | shift, 0x20))
        self.assertEqual(self.parse("Alt+F9"), (alt, 0x78))

    def test_parse_invalid(self) -> None:
        self.assertIsNone(self.parse(""))
        self.assertIsNone(self.parse("T"))
        self.assertIsNone(self.parse("Ctrl+Hyper+T"))
        self.assertIsNone(self.parse("Ctrl+NotAKey"))


class TestIPC(unittest.TestCase):
    def test_round_trip(self) -> None:
        os.environ["FOCUS_ANCHOR_IPC"] = (
            rf"\\.\pipe\focus-anchor-test-{os.getpid()}"
            if sys.platform == "win32"
            else str(Path(tempfile.gettempdir()) / f"fa-test-{os.getpid()}.sock")
        )
        try:
            self.assertFalse(send_command("SHOW"))
            got: list[str] = []
            event = threading.Event()
            server = IPCServer(lambda cmd: (got.append(cmd), event.set()))
            self.assertTrue(server.start())
            try:
                deadline = time.monotonic() + 3
                while not send_command("CAPTURE") and time.monotonic() < deadline:
                    time.sleep(0.05)
                self.assertTrue(event.wait(3))
                self.assertEqual(got, ["CAPTURE"])
            finally:
                server.stop()
        finally:
            os.environ.pop("FOCUS_ANCHOR_IPC", None)


class TestWindowSystem(unittest.TestCase):
    def test_backend_calls_do_not_raise(self) -> None:
        from focus_anchor import winsys

        win = winsys.get_active_window()
        if win is not None:
            self.assertIsInstance(win.searchable_text, str)
        self.assertIsInstance(winsys.list_windows(), list)
        self.assertFalse(winsys.activate_window(0))


if __name__ == "__main__":
    unittest.main()
