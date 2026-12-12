"""Always-on-top mini HUD: task #1, next step, timebox and one-click actions."""

from __future__ import annotations

import time
from typing import TYPE_CHECKING, Optional

from PySide6.QtCore import QPoint, QRectF, Qt
from PySide6.QtGui import QColor, QGuiApplication, QPainter, QPainterPath, QPen
from PySide6.QtWidgets import QHBoxLayout, QLabel, QMenu, QProgressBar, QVBoxLayout, QWidget

from ..i18n import tr
from . import theme
from .widgets import ElidedLabel, button, chip, icon_button, label, set_button_icon, set_prop

if TYPE_CHECKING:
    from .app import FocusAnchorApp

HUD_WIDTH = 404


def fmt_mmss(seconds: int) -> str:
    seconds = max(0, int(seconds))
    m, s = divmod(seconds, 60)
    return f"{m:02d}:{s:02d}"


class TimerPill(ElidedLabel):
    """Monospace timer whose colours follow the focus/detour state."""

    # The one bright element: figures light up only while the block is running.
    _TONES = {
        "running": theme.ACCENT,
        "paused": theme.FAINT,
        "chat": theme.WARN,
        "fun": theme.DANGER,
    }

    def __init__(self) -> None:
        super().__init__("25:00")
        self.setFont(theme.mono_font(12.0, 500))
        self.setAlignment(Qt.AlignRight | Qt.AlignVCenter)
        self.setMinimumWidth(64)
        self.set_tone("paused")

    def set_tone(self, tone: str) -> None:
        self.setStyleSheet(f"color: {self._TONES.get(tone, theme.FAINT)}; padding: 0 0 0 8px;")

    def sizeHint(self):  # noqa: N802
        hint = super().sizeHint()
        hint.setWidth(max(64, self.fontMetrics().horizontalAdvance(self.fullText()) + 12))
        return hint


class HudWindow(QWidget):
    def __init__(self, app: "FocusAnchorApp") -> None:
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.app = app
        self.setObjectName("Hud")
        self.setWindowTitle("Focus Anchor")
        self.setWindowIcon(theme.app_icon())
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setMinimumWidth(HUD_WIDTH)
        self.setMaximumWidth(HUD_WIDTH + 140)
        self._border = QColor(theme.BORDER)
        self._press_pos: Optional[QPoint] = None
        self._press_global = QPoint()
        self._system_move = False
        self.compact = app.store.get_setting("hud_compact") == "1"
        self._build()

    # ------------------------------------------------------------------ layout
    def _build(self) -> None:
        root = QVBoxLayout(self)
        root.setContentsMargins(16, 12, 16, 12)
        root.setSpacing(8)

        top = QHBoxLayout()
        top.setSpacing(8)
        self.rank = chip("#1", "rank")
        self.rank.setProperty("active", True)
        self.title = ElidedLabel("", "task")
        self.stack = chip("", "stack")
        self.timer = TimerPill()
        top.addWidget(self.rank)
        top.addWidget(self.title, 1)
        top.addWidget(self.stack)
        top.addWidget(self.timer)
        root.addLayout(top)

        self.step_btn = button("", variant="link", on_click=self.app.open_quick_step_edit)
        self.step_icon = QLabel()
        self.step_icon.setFixedSize(16, 16)
        self.step_icon.setAttribute(Qt.WA_TransparentForMouseEvents)
        self.step_lbl = ElidedLabel("", "step")
        self.step_lbl.setAttribute(Qt.WA_TransparentForMouseEvents)
        step_lay = QHBoxLayout(self.step_btn)
        step_lay.setContentsMargins(0, 0, 0, 0)
        step_lay.setSpacing(8)
        step_lay.addWidget(self.step_icon)
        step_lay.addWidget(self.step_lbl, 1)
        self.step_btn.setMinimumHeight(20)
        root.addWidget(self.step_btn)

        self.banner = label("", "status", wrap=True)
        root.addWidget(self.banner)

        self.progress = QProgressBar()
        self.progress.setTextVisible(False)
        self.progress.setRange(0, 1000)
        self.progress.setFixedHeight(2)
        root.addWidget(self.progress)

        self.actions = QWidget()
        row = QHBoxLayout(self.actions)
        row.setContentsMargins(0, 4, 0, 0)
        row.setSpacing(4)
        self.btn_focus = button(tr("hud.start"), "play", "primary", on_click=self.app.toggle_focus)
        self.btn_done = button(tr("hud.done"), "check", "done", on_click=self.app.complete_active_task)
        self.btn_sela = button(tr("hud.sela"), "zap", "warn", on_click=lambda: self.app.open_capture_dialog(True))
        self.btn_return = icon_button("undo", "", self.app.return_to_work_window)
        for b in (self.btn_focus, self.btn_done, self.btn_sela):
            row.addWidget(b)
        row.addWidget(self.btn_return)
        row.addStretch(1)
        self.btn_threads = icon_button("link", "", self._on_threads_click)
        self.btn_subtasks = icon_button("list-checks", "", self._on_subtasks_click)
        self.btn_queue = icon_button("list", "", lambda: self.app.open_queue_window())
        self.btn_add = icon_button("plus", "", lambda: self.app.open_capture_dialog(False))
        self.btn_pet = icon_button("smile", "", self.app.toggle_pet_visibility)
        for b in (self.btn_threads, self.btn_subtasks, self.btn_queue, self.btn_add, self.btn_pet):
            row.addWidget(b)
        root.addWidget(self.actions)
        self._apply_compact()

    def _apply_texts(self) -> None:
        self.btn_sela.setText(tr("hud.sela"))
        self.btn_sela.setToolTip(tr("hud.sela_tip"))
        self.btn_done.setText(tr("hud.done"))
        self.btn_return.setToolTip(tr("hud.return_tip"))
        self.btn_threads.setToolTip(tr("hud.threads_tip"))
        self.btn_subtasks.setToolTip(tr("hud.subtasks_tip"))
        self.btn_queue.setToolTip(tr("hud.queue_tip"))
        self.btn_add.setToolTip(tr("hud.add_tip"))
        self.btn_pet.setToolTip(tr("hud.pet_tip"))
        self.timer.setToolTip(tr("hud.collapse_tip"))

    def _apply_compact(self) -> None:
        for w in (self.actions, self.progress):
            w.setVisible(not self.compact)
        if self.compact:
            self.step_btn.hide()
            self.banner.hide()
        self.adjustSize()

    # ------------------------------------------------------------------ refresh
    def refresh(self, detour_label: Optional[str] = None, detour_kind: str = "") -> None:
        app = self.app
        store = app.store
        self._apply_texts()
        active = store.get_active_task()
        depth = store.interrupt_stack_depth()

        if active is None:
            self.rank.hide()
            self.title.setFullText(tr("hud.empty_title"))
            self.title.setToolTip(tr("hud.empty_hint"))
            self.step_btn.hide()
            self.btn_done.setEnabled(False)
            self.btn_sela.setEnabled(False)
            self.btn_threads.hide()
            self.btn_subtasks.hide()
        else:
            self.rank.show()
            prefix = f"[{active.due_time}] " if active.due_time else ""
            self.title.setFullText(f"{prefix}{active.title}")
            tip = f"{active.title}\n\n{active.description}" if active.description else active.title
            self.title.setToolTip(tip)
            self.btn_done.setEnabled(True)
            self.btn_sela.setEnabled(True)

            subs = store.list_subtasks(active.id)
            open_subs = [s for s in subs if not s.is_done]
            done_count = len(subs) - len(open_subs)
            step_text, step_icon = "", "arrow-right"
            if active.next_step:
                step_text = active.next_step
            elif open_subs:
                step_text, step_icon = f"{open_subs[0].title}   {done_count}/{len(subs)}", "square"
            elif active.kind == "major":
                step_text, step_icon = tr("hud.step_prompt"), "pencil"
            self.step_icon.setPixmap(theme.icon(step_icon, theme.FAINT, 16).pixmap(16, 16))
            self.step_lbl.setFullText(step_text)
            self.step_btn.setVisible(bool(step_text) and not self.compact)
            self.step_btn.setToolTip(active.next_step or "")

            links = store.list_task_threads(active.id)
            self.btn_threads.setText(f" {len(links)}" if links else "")
            self.btn_threads.setVisible(True)
            self.btn_subtasks.setText(f" {done_count}/{len(subs)}" if subs else "")
            self.btn_subtasks.setVisible(True)

        if depth > 0:
            self.stack.setText(tr("hud.parked", n=depth))
            self.stack.show()
        else:
            self.stack.hide()

        # timer + border tone
        timebox_total = max(60, store.get_int_setting("timebox_minutes", 25) * 60)
        if detour_label:
            self.timer.setFullText(detour_label)
            tone = "fun" if detour_kind == "entertainment" else "chat"
            self.timer.set_tone(tone)
            set_prop(self.progress, "tone", tone)
            self._border = QColor(theme.DANGER if tone == "fun" else theme.WARN)
        else:
            self.timer.setFullText(fmt_mmss(app.timebox_remaining))
            tone = "running" if app.focus_running else "paused"
            self.timer.set_tone(tone)
            set_prop(self.progress, "tone", "" if app.focus_running else "paused")
            self._border = QColor(theme.BORDER_STRONG)
        self.timer.updateGeometry()
        elapsed = timebox_total - max(0, app.timebox_remaining)
        self.progress.setValue(int(1000 * min(1.0, max(0.0, elapsed / timebox_total))))
        if app.queue_win is not None:
            app.queue_win.sync_timebox(self.progress.value(), self.progress.property("tone") or "")

        self.btn_focus.setText(tr("hud.pause") if app.focus_running else tr("hud.start"))
        set_button_icon(self.btn_focus, "pause" if app.focus_running else "play")
        self.btn_return.setEnabled(app.resolve_return_window_id(active) is not None)

        if app.banner_message and time.monotonic() < app.banner_until:
            self.banner.setText(app.banner_message)
            self.banner.setVisible(not self.compact)
        else:
            app.banner_message = ""
            self.banner.hide()

        self.update()
        self.adjustSize()

    # ------------------------------------------------------------------ menus
    def _popup(self, menu: QMenu, anchor: QWidget) -> None:
        menu.exec(anchor.mapToGlobal(QPoint(0, anchor.height() + 2)))

    def _on_subtasks_click(self) -> None:
        active = self.app.store.get_active_task()
        if active is None:
            return
        subs = self.app.store.list_subtasks(active.id)
        if not subs:
            self.app.open_add_subtask_dialog(active)
            return
        menu = QMenu(self)
        for st in subs:
            act = menu.addAction(theme.icon("square-check" if st.is_done else "square", theme.FAINT), st.title[:52])
            act.triggered.connect(lambda *_, sid=st.id: self.app.toggle_subtask(sid))
        menu.addSeparator()
        add = menu.addAction(theme.icon("plus", theme.FAINT), tr("hud.add_subtask"))
        add.triggered.connect(lambda *_: self.app.open_add_subtask_dialog(active))
        self._popup(menu, self.btn_subtasks)

    def _on_threads_click(self) -> None:
        active = self.app.store.get_active_task()
        if active is None:
            return
        links = self.app.store.list_task_threads(active.id)
        if not links:
            self.app.open_link_thread_dialog(active)
            return
        if len(links) == 1:
            self.app.focus_bb_window(links[0].thread_id)
            return
        menu = QMenu(self)
        for lk in links:
            act = menu.addAction(theme.icon("link", theme.FAINT), lk.thread_title[:52])
            act.triggered.connect(lambda *_, tid=lk.thread_id: self.app.focus_bb_window(tid))
        menu.addSeparator()
        add = menu.addAction(theme.icon("plus", theme.FAINT), tr("hud.add_thread"))
        add.triggered.connect(lambda *_: self.app.open_link_thread_dialog(active))
        self._popup(menu, self.btn_threads)

    # ------------------------------------------------------------------ position
    def place_initial(self) -> None:
        saved = self.app.store.get_setting("hud_pos")
        screen = QGuiApplication.primaryScreen()
        if saved and "," in saved:
            try:
                x, y = (int(v) for v in saved.split(",", 1))
                pt = QPoint(x, y)
                if any(s.availableGeometry().contains(pt) for s in QGuiApplication.screens()):
                    self.move(pt)
                    return
            except ValueError:
                pass
        if screen is not None:
            geo = screen.availableGeometry()
            self.move(geo.x() + geo.width() - HUD_WIDTH - 20, geo.y() + 18)

    def _save_position(self) -> None:
        pos = self.pos()
        self.app.store.set_setting("hud_pos", f"{pos.x()},{pos.y()}")

    # ------------------------------------------------------------------ events
    def paintEvent(self, _event) -> None:  # noqa: N802
        painter = QPainter(self)
        painter.setRenderHint(QPainter.Antialiasing)
        rect = QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5)
        path = QPainterPath()
        path.addRoundedRect(rect, 16, 16)
        painter.fillPath(path, QColor(theme.SURFACE))
        painter.setPen(QPen(self._border, 1.0))
        painter.drawPath(path)

    def mousePressEvent(self, event) -> None:  # noqa: N802
        if event.button() == Qt.LeftButton:
            self._press_global = event.globalPosition().toPoint()
            self._press_pos = self._press_global - self.frameGeometry().topLeft()
            self._system_move = False
            event.accept()
        else:
            super().mousePressEvent(event)

    def mouseMoveEvent(self, event) -> None:  # noqa: N802
        if self._press_pos is None or not (event.buttons() & Qt.LeftButton):
            return
        now = event.globalPosition().toPoint()
        if not self._system_move and (now - self._press_global).manhattanLength() >= 4:
            handle = self.windowHandle()
            if handle is not None and handle.startSystemMove():
                self._system_move = True
                self._press_pos = None
                return
            self._system_move = True  # manual fallback below
        if self._system_move and self._press_pos is not None:
            self.move(now - self._press_pos)
        event.accept()

    def mouseReleaseEvent(self, event) -> None:  # noqa: N802
        self._press_pos = None
        super().mouseReleaseEvent(event)

    def moveEvent(self, event) -> None:  # noqa: N802
        super().moveEvent(event)
        if self.isVisible():
            self.app.schedule(800, self._save_position, key="hud_pos")

    def mouseDoubleClickEvent(self, event) -> None:  # noqa: N802
        if event.button() == Qt.LeftButton:
            self.compact = not self.compact
            self.app.store.set_setting("hud_compact", "1" if self.compact else "0")
            self._apply_compact()
            self.refresh()
            event.accept()
