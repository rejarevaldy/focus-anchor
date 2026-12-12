"""Qt application controller: owns the store, guard, tick loop and every window."""

from __future__ import annotations

import sys
import time
from typing import Callable, Optional

from PySide6.QtCore import QObject, QPoint, QTimer, Signal
from PySide6.QtWidgets import QApplication, QMenu, QSystemTrayIcon, QWidget

from ..bb_monitor import BBMonitor, BBMonitorSnapshot, open_bb_thread, resolve_bb_thread_titles
from ..db import Task, TaskStore
from ..guard import DetourGuard, GuardConfig
from ..i18n import set_language, tr
from ..ipc import IPCServer
from ..paths import pets_dir
from ..winsys import activate_window, find_bb_window_id, get_active_window
from . import dialogs, theme
from .hotkey import GlobalHotkeys
from .hud import HudWindow, fmt_mmss
from .pet import PetWindow, StackCardItem
from .queue_window import QueueWindow


class _Bridge(QObject):
    """Marshals callbacks from worker threads onto the Qt main thread."""

    command = Signal(str)
    snapshot = Signal(object)
    titles = Signal(object)


class FocusAnchorApp:
    def __init__(self, qapp: QApplication, initial_action: Optional[str] = None) -> None:
        self.qapp = qapp
        self.store = TaskStore()
        set_language(self.store.get_setting("language"))
        self.guard = DetourGuard(self._load_guard_config())

        self.focus_running = False
        self.timebox_remaining = self._timebox_seconds()
        self._last_tick = time.monotonic()
        self.banner_message = ""
        self.banner_until = 0.0
        self.bb_snapshot = BBMonitorSnapshot(
            active=(), newly_finished=(), newly_errored=(), recent_finished=(), available=False
        )
        self._resolving_titles = False
        self._timers: dict[str, QTimer] = {}
        self._timer_fns: dict[str, Callable[[], None]] = {}

        self.queue_win: Optional[QueueWindow] = None
        self.capture_win: Optional[dialogs.CaptureDialog] = None
        self.overlay_win: Optional[dialogs.DetourOverlay] = None
        self.timebox_win: Optional[dialogs.TimeboxDialog] = None

        self.bridge = _Bridge()
        self.bridge.command.connect(self._on_ipc_command)
        self.bridge.snapshot.connect(self._on_bb_snapshot)
        self.bridge.titles.connect(self._apply_resolved_titles)

        self.hud = HudWindow(self)
        self.hud.place_initial()
        self.hud.refresh()
        self.hud.show()

        self.pet = PetWindow(
            pet_id=self.store.get_setting("pet_id"),
            on_select_pet=lambda pid: self.store.set_setting("pet_id", pid),
            on_open_bb=self.focus_bb_window,
            on_hide_requested=self.toggle_pet_visibility,
            on_moved=self._on_pet_moved,
        )
        if self.store.get_bool_setting("pet_enabled") and self.pet.has_pet():
            self.pet.show_pet(self.store.get_setting("pet_pos"))

        self.bb_monitor = BBMonitor(on_snapshot=self.bridge.snapshot.emit, interval_seconds=1.0)
        self.bb_monitor.enabled = self.store.get_bool_setting("bb_monitor_enabled")
        self.bb_monitor.start()

        self.ipc = IPCServer(self.bridge.command.emit)
        self.ipc.start()

        self.hotkeys = GlobalHotkeys()
        self.hotkeys.capture.connect(lambda: self.open_capture_dialog(False))
        self.hotkeys.sela.connect(lambda: self.open_capture_dialog(True))
        self.hotkeys.failed.connect(lambda combo: self.flash_banner(tr("banner.hotkey_failed", combo=combo), 8.0))
        self.hotkeys.register(self.store.get_setting("capture_hotkey"))

        self._build_tray()

        self._tick_timer = QTimer()
        self._tick_timer.setInterval(1000)
        self._tick_timer.timeout.connect(self._on_tick)
        self._tick_timer.start()

        qapp.aboutToQuit.connect(self._shutdown)

        if initial_action == "capture":
            QTimer.singleShot(0, lambda: self.open_capture_dialog(False))
        elif initial_action == "sela":
            QTimer.singleShot(0, lambda: self.open_capture_dialog(True))
        elif initial_action == "queue":
            QTimer.singleShot(0, self.open_queue_window)

    # ------------------------------------------------------------------ helpers
    def _timebox_seconds(self) -> int:
        return self.store.get_int_setting("timebox_minutes", 25) * 60

    def _load_guard_config(self) -> GuardConfig:
        return GuardConfig(
            enabled=self.store.get_bool_setting("guard_enabled"),
            chat_detour_seconds=self.store.get_int_setting("chat_detour_seconds", 120),
            entertainment_detour_seconds=self.store.get_int_setting("entertainment_detour_seconds", 20),
            chat_keywords=tuple(self.store.get_keywords("chat_keywords")),
            entertainment_keywords=tuple(self.store.get_keywords("entertainment_keywords")),
        )

    def schedule(self, ms: int, fn: Callable[[], None], key: str) -> None:
        """Debounced single-shot call keyed by name (latest `fn` wins)."""
        self._timer_fns[key] = fn
        timer = self._timers.get(key)
        if timer is None:
            timer = QTimer()
            timer.setSingleShot(True)
            timer.timeout.connect(lambda k=key: self._timer_fns[k]())
            self._timers[key] = timer
        timer.start(ms)

    def _own_window_ids(self) -> set[int]:
        ids: set[int] = set()
        for widget in QApplication.topLevelWidgets():
            if widget.isVisible():
                try:
                    ids.add(int(widget.winId()))
                except (TypeError, ValueError, RuntimeError):
                    pass
        return ids

    def _dialog_parent(self) -> Optional[QWidget]:
        return self.queue_win if self.queue_win is not None and self.queue_win.isVisible() else None

    def flash_banner(self, message: str, duration: float = 5.0) -> None:
        self.banner_message = message
        self.banner_until = time.monotonic() + duration
        self.hud.refresh()

    def refresh_all(self) -> None:
        self.hud.refresh()
        if self.queue_win is not None:
            self.queue_win.populate()

    def resolve_return_window_id(self, active: Optional[Task]) -> Optional[int]:
        if active and active.last_work_window_id:
            return active.last_work_window_id
        if self.guard.last_work_window:
            return self.guard.last_work_window.window_id
        return None

    # ------------------------------------------------------------------ tray
    def _build_tray(self) -> None:
        self.tray: Optional[QSystemTrayIcon] = None
        if not QSystemTrayIcon.isSystemTrayAvailable():
            return
        tray = QSystemTrayIcon(theme.app_icon())
        tray.setToolTip("Focus Anchor")
        tray.activated.connect(
            lambda reason: self.show_hud() if reason == QSystemTrayIcon.Trigger else None
        )
        self.tray = tray
        self._rebuild_tray_menu()
        tray.show()

    def _rebuild_tray_menu(self) -> None:
        if self.tray is None:
            return
        menu = QMenu()
        menu.addAction(theme.icon("anchor", theme.FAINT), tr("tray.show_hud")).triggered.connect(self.show_hud)
        menu.addAction(theme.icon("plus", theme.FAINT), tr("tray.capture")).triggered.connect(
            lambda: self.open_capture_dialog(False)
        )
        menu.addAction(theme.icon("zap", theme.WARN), tr("tray.sela")).triggered.connect(
            lambda: self.open_capture_dialog(True)
        )
        menu.addAction(theme.icon("list", theme.FAINT), tr("tray.queue")).triggered.connect(self.open_queue_window)
        menu.addSeparator()
        menu.addAction(theme.icon("x", theme.FAINT), tr("tray.quit")).triggered.connect(self.qapp.quit)
        self._tray_menu = menu
        self.tray.setContextMenu(menu)

    def show_hud(self) -> None:
        self.hud.show()
        self.hud.raise_()
        self.hud.refresh()

    # ------------------------------------------------------------------ IPC
    def _on_ipc_command(self, cmd: str) -> None:
        verb = cmd.strip().upper()
        if verb == "CAPTURE":
            self.open_capture_dialog(False)
        elif verb == "SELA":
            self.open_capture_dialog(True)
        elif verb == "QUEUE":
            self.open_queue_window()
        elif verb == "SHOW":
            self.show_hud()
        elif verb == "QUIT":
            self.qapp.quit()

    # ------------------------------------------------------------------ pet & BB
    def toggle_pet_visibility(self) -> None:
        if not self.pet.has_pet():
            self.flash_banner(tr("banner.no_pet", path=str(pets_dir())), 5.0)
            return
        if self.pet.isVisible():
            self.pet.hide_pet()
            self.store.set_setting("pet_enabled", "0")
        else:
            self.pet.show_pet(self.store.get_setting("pet_pos"))
            self.store.set_setting("pet_enabled", "1")
            self.pet.trigger_reaction("waving", self._pet_status_summary(), 2.5, 6.0)

    def _on_pet_moved(self, pos: QPoint) -> None:
        self.schedule(800, lambda: self.store.set_setting("pet_pos", f"{pos.x()},{pos.y()}"), key="pet_pos")

    def focus_bb_window(self, thread_id: Optional[str] = None) -> None:
        if thread_id:
            open_bb_thread(thread_id)
        win_id = find_bb_window_id()
        if win_id and activate_window(win_id):
            self.flash_banner(tr("banner.opening_thread") if thread_id else tr("banner.focus_bb"), 3.0)
        elif thread_id:
            self.flash_banner(tr("banner.routing_thread"), 3.0)
        else:
            self.flash_banner(tr("banner.bb_not_found"), 3.0)

    def _pet_status_summary(self) -> str:
        lines: list[str] = []
        active = self.bb_snapshot.active
        if active:
            lines.append(tr("pet.bb_running", n=len(active)))
            lines.extend(t.title[:44] for t in active[:3])
        else:
            lines.append(tr("pet.bb_none"))
        task = self.store.get_active_task()
        if task:
            lines.append(tr("pet.focus", title=task.title[:44]))
        return "\n".join(lines)

    def resolve_titles(self, thread_ids: list[str]) -> None:
        resolve_bb_thread_titles(thread_ids, self.bridge.titles.emit)

    def _apply_resolved_titles(self, resolved: dict) -> None:
        self._resolving_titles = False
        if self.store.update_thread_titles(resolved) > 0:
            self.refresh_all()

    def _on_bb_snapshot(self, snap: BBMonitorSnapshot) -> None:
        self.bb_snapshot = snap
        self._sync_pet_state()

        title_map = {
            t.id: t.title for t in (*snap.recent_threads, *snap.recent_finished, *snap.active) if t.id and t.title != t.id
        }
        if title_map and self.store.update_thread_titles(title_map) > 0:
            self.refresh_all()
        unresolved = self.store.list_unresolved_thread_ids()
        if unresolved and not self._resolving_titles:
            self._resolving_titles = True
            self.resolve_titles(unresolved)

        def subtitle(tid: str, status: str) -> str:
            linked = self.store.find_task_for_thread(tid)
            if linked is not None:
                return tr("pet.task_prefix", title=linked.title[:26], status=status)
            return tr("pet.click_open", status=status)

        self.pet.set_running_threads(
            [
                StackCardItem(
                    key=f"run:{t.id}",
                    kind="running",
                    title=t.title,
                    subtitle=subtitle(t.id, tr("pet.status_running")),
                    dismissible=False,
                    thread_id=t.id,
                )
                for t in snap.active
            ]
        )
        for t in snap.newly_finished:
            self.pet.push_notice(
                StackCardItem(f"done:{t.id}", "done", t.title, subtitle(t.id, tr("pet.status_done")), thread_id=t.id),
                reaction_state="jumping",
                reaction_seconds=6.0,
            )
        for t in snap.newly_errored:
            self.pet.push_notice(
                StackCardItem(f"err:{t.id}", "error", t.title, subtitle(t.id, tr("pet.status_error")), thread_id=t.id),
                reaction_state="failed",
                reaction_seconds=6.0,
            )

    def _sync_pet_state(self, detour_category: str = "") -> None:
        if detour_category == "entertainment":
            self.pet.set_base_state("failed")
        elif detour_category == "chat":
            self.pet.set_base_state("waiting")
        elif self.bb_snapshot.active or self.focus_running:
            self.pet.set_base_state("running")
        else:
            self.pet.set_base_state("idle")

    # ------------------------------------------------------------------ core actions
    def toggle_focus(self) -> None:
        if not self.focus_running:
            if self.store.get_active_task() is None:
                self.open_capture_dialog(False)
                return
            if self.timebox_remaining <= 0:
                self.timebox_remaining = self._timebox_seconds()
            self.focus_running = True
            self._last_tick = time.monotonic()
        else:
            self.focus_running = False
        self.guard.reset_detour()
        self._sync_pet_state()
        self.hud.refresh()

    def _after_complete(self, done_task: Optional[Task], resumed: Optional[Task], title: str) -> None:
        self.timebox_remaining = self._timebox_seconds()
        self.guard.reset_detour()
        if resumed:
            self.flash_banner(tr("banner.done_resume", title=resumed.title), 7.0)
            if resumed.last_work_window_id:
                activate_window(resumed.last_work_window_id)
        else:
            nxt = self.store.get_active_task()
            if nxt:
                self.flash_banner(tr("banner.done_next", title=nxt.title), 5.0)
            else:
                self.focus_running = False
                self.flash_banner(tr("banner.all_done"), 6.0)
        if self.pet.isVisible():
            self.pet.trigger_reaction("jumping", tr("pet.task_done", title=title[:42]), 4.0, 6.0, "done")
        self._sync_pet_state()
        self.refresh_all()
        if done_task is not None:
            QTimer.singleShot(0, lambda: self.open_done_notes_dialog(done_task, True))

    def complete_active_task(self) -> None:
        active = self.store.get_active_task()
        if active is None:
            return
        done_task, resumed = self.store.complete_task(active.id)
        self._after_complete(done_task, resumed, active.title)

    def complete_task(self, task_id: int) -> None:
        active = self.store.get_active_task()
        if active is not None and active.id == task_id:
            self.complete_active_task()
            return
        task = self.store.get_task(task_id)
        done_task, _ = self.store.complete_task(task_id)
        self.refresh_all()
        if done_task is not None and task is not None:
            if self.pet.isVisible():
                self.pet.trigger_reaction("jumping", tr("pet.task_done", title=task.title[:42]), 4.0, 6.0, "done")
            QTimer.singleShot(0, lambda: self.open_done_notes_dialog(done_task, True))

    def return_to_work_window(self) -> None:
        win_id = self.resolve_return_window_id(self.store.get_active_task())
        if self.overlay_win is not None:
            self.overlay_win.close()
            self.overlay_win = None
        self.guard.reset_detour()
        if win_id and activate_window(win_id):
            self.flash_banner(tr("banner.returned"), 3.0)
        else:
            self.flash_banner(tr("banner.no_work_window"), 3.0)

    def capture_task(
        self, title: str, kind: str, next_step: str, due_time: str, description: str, as_sela: bool, to_inbox: bool
    ) -> None:
        if as_sela:
            new_t, prev_t = self.store.interrupt_with_new_task(
                title=title, kind=kind, next_step=next_step, due_time=due_time, description=description
            )
            self.timebox_remaining = self._timebox_seconds()
            self.focus_running = True
            self._last_tick = time.monotonic()
            self.guard.reset_detour()
            msg = (
                tr("banner.sela_active", new=new_t.title, prev=prev_t.title)
                if prev_t
                else tr("banner.started", title=new_t.title)
            )
            self.flash_banner(msg, 5.0)
        else:
            bucket = "inbox" if to_inbox else "today"
            t = self.store.add_task(
                title=title, kind=kind, next_step=next_step, bucket=bucket, due_time=due_time, description=description
            )
            self.flash_banner(tr("banner.added_inbox" if to_inbox else "banner.added_today", title=t.title), 4.0)
        self.refresh_all()

    def extend_timebox(self, task_id: int, breadcrumb: str) -> None:
        if breadcrumb:
            self.store.update_task(task_id, next_step=breadcrumb)
        self.timebox_remaining = 15 * 60
        self.focus_running = True
        self._last_tick = time.monotonic()
        self.refresh_all()

    def rotate_task(self, breadcrumb: str) -> None:
        nxt = self.store.rotate_active_down(breadcrumb=breadcrumb)
        self.timebox_remaining = self._timebox_seconds()
        self.focus_running = True
        self._last_tick = time.monotonic()
        if nxt:
            self.flash_banner(tr("banner.rotated", title=nxt.title), 4.0)
        self.refresh_all()

    def toggle_subtask(self, subtask_id: int) -> None:
        self.store.toggle_subtask(subtask_id)
        self.refresh_all()

    # ------------------------------------------------------------------ tick loop
    def _on_tick(self) -> None:
        now = time.monotonic()
        dt = max(0.0, now - self._last_tick)
        self._last_tick = now

        if self.focus_running:
            self.timebox_remaining = max(0, int(round(self.timebox_remaining - dt)))
            if self.timebox_remaining == 0:
                self.focus_running = False
                self.guard.reset_detour()
                self.hud.refresh()
                self.open_timebox_dialog()
                return

        result = self.guard.tick(
            now=now,
            active_window=get_active_window(),
            own_window_ids=self._own_window_ids(),
            focus_session_active=self.focus_running,
        )
        if result.state == "work" and result.window is not None:
            task = self.store.get_active_task()
            if task and task.last_work_window_id != result.window.window_id:
                self.store.set_task_work_window(task.id, result.window.window_id, result.window.title)
            if self.overlay_win is not None:
                self.overlay_win.close()
                self.overlay_win = None
            self._sync_pet_state()
            self.hud.refresh()
        elif result.state == "detour":
            tag = tr("hud.detour_chat") if result.category == "chat" else tr("hud.detour_fun")
            self._sync_pet_state(result.category)
            self.hud.refresh(f"{tag} {fmt_mmss(result.remaining_seconds)}", result.category)
        elif result.state == "snoozed":
            self._sync_pet_state("chat")
            self.hud.refresh(f"+{fmt_mmss(result.remaining_seconds)}", "chat")
        elif result.state == "trigger_overlay":
            self._sync_pet_state(result.category)
            self.hud.refresh(tr("hud.back_to_work"), result.category)
            self.open_detour_overlay(result.category, result.matched_keyword, result.elapsed_seconds)
        else:
            self._sync_pet_state()
            self.hud.refresh()

    # ------------------------------------------------------------------ windows
    def open_quick_step_edit(self) -> None:
        task = self.store.get_active_task()
        if task is not None:
            dialogs.open_step_edit(self, task, None)

    def open_capture_dialog(self, sela_mode: bool = False) -> None:
        if self.capture_win is not None:
            self.capture_win.close()
        dlg = dialogs.CaptureDialog(self, sela_mode)
        dlg.finished.connect(lambda *_: setattr(self, "capture_win", None))
        self.capture_win = dlg
        dlg.show_centered()

    def open_detour_overlay(self, category: str, keyword: str, elapsed: int) -> None:
        if self.overlay_win is not None:
            self.overlay_win.raise_()
            return
        win = dialogs.DetourOverlay(self, category, keyword, elapsed)
        win.destroyed.connect(lambda *_: setattr(self, "overlay_win", None))
        self.overlay_win = win
        win.show_centered()

    def open_timebox_dialog(self) -> None:
        if self.timebox_win is not None:
            self.timebox_win.raise_()
            return
        task = self.store.get_active_task()
        if task is None:
            return
        dlg = dialogs.TimeboxDialog(self, task)
        dlg.finished.connect(lambda *_: setattr(self, "timebox_win", None))
        self.timebox_win = dlg
        dlg.show_centered()

    def open_queue_window(self, tab: Optional[int] = None) -> None:
        if self.queue_win is None:
            win = QueueWindow(self)
            win.destroyed.connect(lambda *_: setattr(self, "queue_win", None))
            self.queue_win = win
        else:
            self.queue_win.populate()
        if tab is not None:
            self.queue_win.tabs.setCurrentIndex(tab)
        self.queue_win.show()
        self.queue_win.raise_()
        self.queue_win.activateWindow()

    def open_done_notes_dialog(self, task: Task, just_completed: bool = False) -> None:
        dialogs.open_done_notes(self, task, just_completed, self._dialog_parent())

    def open_edit_task_dialog(self, task: Task) -> None:
        dialogs.open_edit_task(self, task, self._dialog_parent())

    def open_add_subtask_dialog(self, task: Task) -> None:
        dialogs.open_subtasks(self, task, self._dialog_parent())

    def open_link_thread_dialog(self, task: Task) -> None:
        dialogs.open_link_threads(self, task, self._dialog_parent())

    # ------------------------------------------------------------------ settings
    def apply_settings(self, language_changed: bool = False) -> None:
        self.guard.update_config(self._load_guard_config())
        self.bb_monitor.enabled = self.store.get_bool_setting("bb_monitor_enabled")
        if not self.focus_running:
            self.timebox_remaining = self._timebox_seconds()
        pet_id = self.store.get_setting("pet_id")
        if self.pet.current_pet is None or self.pet.current_pet.id != pet_id:
            self.pet.load_pet(pet_id)
        if self.store.get_bool_setting("pet_enabled"):
            self.pet.show_pet(self.store.get_setting("pet_pos"))
        else:
            self.pet.hide_pet()
        self.hotkeys.register(self.store.get_setting("capture_hotkey"))
        if language_changed:
            set_language(self.store.get_setting("language"))
            self._rebuild_tray_menu()
            if self.queue_win is not None:
                self.queue_win.close()
                self.queue_win = None
                QTimer.singleShot(0, lambda: self.open_queue_window(QueueWindow.TAB_SETTINGS))
        self.refresh_all()

    # ------------------------------------------------------------------ lifecycle
    def _shutdown(self) -> None:
        self._tick_timer.stop()
        self.hotkeys.unregister()
        self.bb_monitor.stop()
        self.ipc.stop()
        if self.tray is not None:
            self.tray.hide()
        self.store.close()


def run(initial_action: Optional[str] = None) -> int:
    if sys.platform == "win32":
        try:  # own taskbar identity instead of python.exe's
            import ctypes

            ctypes.windll.shell32.SetCurrentProcessExplicitAppUserModelID("FocusAnchor.App")
        except (AttributeError, OSError):
            pass
    qapp = QApplication.instance() or QApplication(sys.argv)
    qapp.setApplicationName("Focus Anchor")
    qapp.setDesktopFileName("focus-anchor")
    qapp.setQuitOnLastWindowClosed(False)
    qapp.setStyle("Fusion")
    qapp.setFont(theme.app_font())
    qapp.setStyleSheet(theme.stylesheet())
    qapp.setWindowIcon(theme.app_icon())
    app = FocusAnchorApp(qapp, initial_action)
    qapp._focus_anchor = app  # keep a strong reference for the lifetime of the loop
    return qapp.exec()
