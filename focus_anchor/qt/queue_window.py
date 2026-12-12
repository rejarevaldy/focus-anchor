"""Queue window: Today / Inbox / Done tabs plus Settings."""

from __future__ import annotations

import sys
from datetime import datetime
from typing import TYPE_CHECKING, Optional

from PySide6.QtCore import Qt
from PySide6.QtGui import QGuiApplication, QKeySequence, QShortcut
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QFormLayout,
    QFrame,
    QHBoxLayout,
    QLineEdit,
    QMenu,
    QMessageBox,
    QProgressBar,
    QScrollArea,
    QSpinBox,
    QTabWidget,
    QVBoxLayout,
    QWidget,
)

from ..db import Task
from ..i18n import tr
from ..paths import pets_dir
from . import theme
from .dialogs import step_line, subtasks_widget, thread_chips_widget
from .pet import discover_pets
from .widgets import KindPicker, button, card, chip, clear_layout, icon_button, kind_chip, label, set_prop

if TYPE_CHECKING:
    from .app import FocusAnchorApp


def _scroll_page() -> tuple[QScrollArea, QVBoxLayout]:
    inner = QWidget()
    lay = QVBoxLayout(inner)
    lay.setContentsMargins(0, 4, 8, 12)
    lay.setSpacing(8)
    area = QScrollArea()
    area.setWidgetResizable(True)
    area.setFrameShape(QFrame.NoFrame)
    area.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
    area.setWidget(inner)
    return area, lay


class QueueWindow(QWidget):
    TAB_TODAY, TAB_INBOX, TAB_DONE, TAB_SETTINGS = range(4)

    def __init__(self, app: "FocusAnchorApp") -> None:
        super().__init__(None, Qt.Window)
        self.app = app
        self.setObjectName("Page")
        self.setWindowTitle(tr("queue.title"))
        self.setWindowIcon(theme.app_icon())
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.resize(704, 640)
        self._first_line: Optional[QProgressBar] = None
        self._last_timebox: tuple[int, str] = (0, "paused")
        self.setMinimumSize(520, 420)

        outer = QVBoxLayout(self)
        outer.setContentsMargins(24, 20, 24, 20)
        outer.setSpacing(16)

        # quick-add bar
        add_row = QHBoxLayout()
        add_row.setSpacing(8)
        self.q_entry = QLineEdit()
        self.q_entry.setPlaceholderText(tr("queue.add_placeholder"))
        self.q_entry.setProperty("size", "large")
        self.q_entry.returnPressed.connect(self._quick_add)
        self.q_kind = KindPicker("support")
        add_row.addWidget(self.q_entry, 1)
        add_row.addWidget(self.q_kind)
        add_row.addWidget(button(tr("common.add"), "plus", "primary", on_click=self._quick_add))
        outer.addLayout(add_row)

        self.tabs = QTabWidget()
        self.tabs.setDocumentMode(True)
        outer.addWidget(self.tabs, 1)

        # Today
        today = QWidget()
        t_lay = QVBoxLayout(today)
        t_lay.setContentsMargins(0, 12, 0, 0)
        t_lay.setSpacing(8)
        bar = QHBoxLayout()
        self.today_summary = label("", "muted")
        bar.addWidget(self.today_summary, 1)
        bar.addWidget(
            button(tr("queue.sort_quick"), "sort", "ghost", tr("queue.sort_quick_tip"), on_click=self._sort_quick)
        )
        t_lay.addLayout(bar)
        self.today_scroll, self.today_box = _scroll_page()
        t_lay.addWidget(self.today_scroll, 1)
        self.tabs.addTab(today, tr("queue.tab_today"))

        # Inbox
        inbox = QWidget()
        i_lay = QVBoxLayout(inbox)
        i_lay.setContentsMargins(0, 12, 0, 0)
        self.inbox_scroll, self.inbox_box = _scroll_page()
        i_lay.addWidget(self.inbox_scroll, 1)
        self.tabs.addTab(inbox, tr("queue.tab_inbox"))

        # Done
        done = QWidget()
        d_lay = QVBoxLayout(done)
        d_lay.setContentsMargins(0, 12, 0, 0)
        d_lay.setSpacing(8)
        dbar = QHBoxLayout()
        dbar.setSpacing(8)
        self.scope = QComboBox()
        for key, text in (("week", "queue.scope_week"), ("today", "queue.scope_today"), ("all", "queue.scope_all")):
            self.scope.addItem(tr(text), key)
        self.scope.currentIndexChanged.connect(lambda *_: self.populate_done())
        dbar.addWidget(self.scope)
        self.done_summary = label("", "muted")
        dbar.addWidget(self.done_summary, 1)
        dbar.addWidget(button(tr("queue.copy_md"), "copy", "primary", on_click=self._copy_md))
        dbar.addWidget(button(tr("queue.export_md"), "download", on_click=self._export_md))
        d_lay.addLayout(dbar)
        self.done_status = label("", "status", wrap=True)
        self.done_status.hide()
        d_lay.addWidget(self.done_status)
        self.done_scroll, self.done_box = _scroll_page()
        d_lay.addWidget(self.done_scroll, 1)
        self.tabs.addTab(done, tr("queue.tab_done"))

        self.tabs.addTab(self._build_settings(), tr("queue.tab_settings"))

        QShortcut(QKeySequence("Ctrl+W"), self, activated=self.close)
        QShortcut(QKeySequence(Qt.Key_Escape), self, activated=self.close)
        self.populate()

    def sync_timebox(self, value: int, tone: str) -> None:
        self._last_timebox = (value, tone)
        line = self._first_line
        if line is None:
            return
        try:
            line.setValue(value)
            set_prop(line, "tone", tone)
        except RuntimeError:  # the card was rebuilt and its line deleted
            self._first_line = None

    # ------------------------------------------------------------------ actions
    def _after_change(self) -> None:
        self.app.refresh_all()

    def _quick_add(self) -> None:
        text = self.q_entry.text().strip()
        if not text:
            return
        self.app.store.add_task(title=text, kind=self.q_kind.kind(), bucket="today")
        self.q_entry.clear()
        self._after_change()

    def _sort_quick(self) -> None:
        self.app.store.sort_quick_wins_first()
        self._after_change()

    def _move(self, task_id: int, direction: int) -> None:
        self.app.store.move_position(task_id, direction)
        self._after_change()

    def _promote(self, task_id: int) -> None:
        self.app.store.bring_to_top(task_id)
        self._after_change()

    def _to_bucket(self, task_id: int, bucket: str) -> None:
        self.app.store.move_bucket(task_id, bucket)
        self._after_change()

    def _delete(self, task: Task) -> None:
        box = QMessageBox(self)
        box.setWindowTitle(tr("common.delete"))
        box.setText(tr("queue.delete_confirm", title=task.title))
        box.setStandardButtons(QMessageBox.Cancel | QMessageBox.Yes)
        box.button(QMessageBox.Yes).setText(tr("common.delete"))
        box.button(QMessageBox.Cancel).setText(tr("common.cancel"))
        box.setDefaultButton(QMessageBox.Cancel)
        if box.exec() == QMessageBox.Yes:
            self.app.store.delete_task(task.id)
            self._after_change()

    def _copy_md(self) -> None:
        md = self.app.store.format_completed_markdown(scope=self.scope.currentData() or "week")
        QGuiApplication.clipboard().setText(md)
        self._status(tr("queue.copied"))

    def _export_md(self) -> None:
        scope = self.scope.currentData() or "week"
        md = self.app.store.format_completed_markdown(scope=scope)
        reports = self.app.store.db_path.parent / "reports"
        reports.mkdir(parents=True, exist_ok=True)
        now = datetime.now()
        iso_year, iso_week, _ = now.isocalendar()
        if scope == "today":
            name = tr("queue.export_today", date=now.strftime("%Y-%m-%d"))
        elif scope == "all":
            name = tr("queue.export_all", date=now.strftime("%Y-%m-%d"))
        else:
            name = tr("queue.export_week", week=f"{iso_year}-W{iso_week:02d}")
        out = reports / name
        out.write_text(md, encoding="utf-8")
        self._status(tr("queue.exported", path=str(out)))

    def _status(self, text: str) -> None:
        self.done_status.setText(text)
        self.done_status.show()

    # ------------------------------------------------------------------ population
    def populate(self) -> None:
        self.populate_lists()
        self.populate_done()

    def populate_lists(self) -> None:
        store = self.app.store
        keep_today = self.today_scroll.verticalScrollBar().value()
        keep_inbox = self.inbox_scroll.verticalScrollBar().value()
        clear_layout(self.today_box)
        clear_layout(self.inbox_box)
        self._first_line = None

        today = store.list_tasks("today")
        done_today = len(store.list_completed_since(store.start_of_today()))
        max_active = store.get_int_setting("max_active_today", 3)
        active_cnt = min(len(today), max_active)
        waiting = max(0, len(today) - max_active)
        if waiting:
            self.today_summary.setText(
                tr("queue.summary_waiting", active=active_cnt, max=max_active, waiting=waiting, done=done_today)
            )
        else:
            self.today_summary.setText(tr("queue.summary", active=active_cnt, max=max_active, done=done_today))

        if not today:
            self.today_box.addWidget(self._empty(tr("queue.today_empty")))
        for idx, task in enumerate(today):
            if idx == max_active:
                self.today_box.addWidget(label(tr("queue.waiting_divider", max=max_active), "divider"))
            self.today_box.addWidget(
                self._task_card(task, rank=idx + 1, total=len(today), is_today=True, waiting=idx >= max_active)
            )
        self.today_box.addStretch(1)

        inbox = store.list_tasks("inbox")
        if not inbox:
            self.inbox_box.addWidget(self._empty(tr("queue.inbox_empty")))
        for task in inbox:
            self.inbox_box.addWidget(self._task_card(task, rank=None, total=len(inbox), is_today=False))
        self.inbox_box.addStretch(1)

        self.tabs.setTabText(self.TAB_TODAY, f"{tr('queue.tab_today')}  {len(today)}")
        self.tabs.setTabText(self.TAB_INBOX, f"{tr('queue.tab_inbox')}  {len(inbox)}" if inbox else tr("queue.tab_inbox"))
        self.today_scroll.verticalScrollBar().setValue(keep_today)
        self.inbox_scroll.verticalScrollBar().setValue(keep_inbox)

    def populate_done(self) -> None:
        store = self.app.store
        keep = self.done_scroll.verticalScrollBar().value()
        clear_layout(self.done_box)
        scope = self.scope.currentData() or "week"
        since = None if scope == "all" else (store.start_of_today() if scope == "today" else store.start_of_week())
        tasks = store.list_completed_since(since)
        self.done_summary.setText(tr("queue.done_count", n=len(tasks)))
        if not tasks:
            self.done_box.addWidget(self._empty(tr("queue.done_empty")))
        grouped: dict[str, list[Task]] = {}
        for t in tasks:
            grouped.setdefault((t.completed_at or "")[:10] or "—", []).append(t)
        for day, items in grouped.items():
            self.done_box.addWidget(label(f"{day}  ·  {tr('queue.day_count', n=len(items))}", "day"))
            for task in items:
                self.done_box.addWidget(self._done_card(task))
        self.done_box.addStretch(1)
        self.done_scroll.verticalScrollBar().setValue(keep)

    def _empty(self, text: str) -> QWidget:
        lbl = label(text, "muted", wrap=True)
        lbl.setAlignment(Qt.AlignCenter)
        lbl.setContentsMargins(24, 40, 24, 24)
        return lbl

    # ------------------------------------------------------------------ cards
    def _header(self, task: Task, rank: Optional[int], active: bool, done_time: str = "") -> QHBoxLayout:
        row = QHBoxLayout()
        row.setSpacing(8)
        if rank is not None:
            rank_chip = chip(f"#{rank}", "rank")
            rank_chip.setProperty("active", active)
            row.addWidget(rank_chip, 0, Qt.AlignTop)
            rank_chip.setContentsMargins(0, 2, 0, 0)
        title = label(task.title, "task", wrap=True)
        title.setTextInteractionFlags(Qt.TextSelectableByMouse)
        row.addWidget(title, 1)
        if done_time:
            row.addWidget(chip(done_time, "due"), 0, Qt.AlignTop)
        if task.due_time:
            row.addWidget(chip(task.due_time, "due"), 0, Qt.AlignTop)
        row.addWidget(kind_chip(task.kind), 0, Qt.AlignTop)
        return row

    def _common_body(self, lay: QVBoxLayout, task: Task, step_icon: str = "arrow-right") -> None:
        if task.description:
            lay.addWidget(label(task.description, "muted", wrap=True))
        if task.next_step:
            lay.addLayout(step_line(task.next_step, step_icon))
        links = thread_chips_widget(self.app, task.id, self._after_change)
        if links is not None:
            lay.addWidget(links)
        subs = subtasks_widget(self.app, task.id, self._after_change)
        if subs is not None:
            lay.addWidget(subs)

    def _more_button(self, entries: list[tuple[str, str, object]]) -> QWidget:
        btn = icon_button("more", tr("queue.more"))
        menu = QMenu(btn)
        for icon_name, text, cb in entries:
            if icon_name == "-":
                menu.addSeparator()
                continue
            color = theme.DANGER if icon_name == "trash" else theme.FAINT
            act = menu.addAction(theme.icon(icon_name, color), text)
            act.triggered.connect(lambda *_, f=cb: f())
        btn.clicked.connect(lambda *_: menu.exec(btn.mapToGlobal(btn.rect().bottomLeft())))
        return btn

    def _task_card(self, task: Task, rank: Optional[int], total: int, is_today: bool, waiting: bool = False) -> QFrame:
        active = is_today and rank == 1
        frame, lay = card("active" if active else ("waiting" if waiting else ""))
        lay.addLayout(self._header(task, rank, active))
        if active:
            # Signature: the same timebox line as the HUD, only on task #1.
            self._first_line = QProgressBar()
            self._first_line.setTextVisible(False)
            self._first_line.setRange(0, 1000)
            self._first_line.setFixedHeight(2)
            lay.addWidget(self._first_line)
            self.sync_timebox(*self._last_timebox)
        self._common_body(lay, task)

        actions = QHBoxLayout()
        actions.setSpacing(4)
        actions.setContentsMargins(0, 4, 0, 0)
        app = self.app
        if is_today:
            actions.addWidget(button(tr("hud.done"), "check", "done", on_click=lambda: app.complete_task(task.id)))
            if rank and rank > 1:
                actions.addWidget(button(tr("queue.make_first"), "to-top", on_click=lambda: self._promote(task.id)))
        else:
            actions.addWidget(
                button(tr("queue.to_today"), "arrow-up", "primary", on_click=lambda: self._to_bucket(task.id, "today"))
            )
        actions.addWidget(button(tr("queue.thread"), "link", "ghost", on_click=lambda: app.open_link_thread_dialog(task)))
        actions.addWidget(button(tr("queue.subtask"), "list-checks", "ghost", on_click=lambda: app.open_add_subtask_dialog(task)))
        actions.addStretch(1)
        if is_today and rank:
            up = icon_button("arrow-up", tr("queue.move_up"), lambda: self._move(task.id, -1))
            down = icon_button("arrow-down", tr("queue.move_down"), lambda: self._move(task.id, 1))
            up.setEnabled(rank > 1)
            down.setEnabled(rank < total)
            actions.addWidget(up)
            actions.addWidget(down)
        menu_entries: list[tuple[str, str, object]] = [("pencil", tr("common.edit"), lambda: app.open_edit_task_dialog(task))]
        if is_today:
            menu_entries.append(("inbox", tr("queue.to_inbox"), lambda: self._to_bucket(task.id, "inbox")))
        menu_entries += [("-", "", None), ("trash", tr("common.delete"), lambda: self._delete(task))]
        actions.addWidget(self._more_button(menu_entries))
        lay.addLayout(actions)
        return frame

    def _done_card(self, task: Task) -> QFrame:
        frame, lay = card()
        lay.addLayout(self._header(task, None, False, done_time=(task.completed_at or "")[11:16]))
        self._common_body(lay, task, step_icon="corner")
        has_notes = bool(task.done_problem or task.done_solution or task.done_action)
        if has_notes:
            notes = QFrame()
            notes.setProperty("notes", True)
            n_lay = QFormLayout(notes)
            n_lay.setContentsMargins(12, 8, 12, 8)
            n_lay.setHorizontalSpacing(12)
            n_lay.setVerticalSpacing(4)
            for key, val in (
                ("notes.problem", task.done_problem),
                ("notes.solution", task.done_solution),
                ("notes.action", task.done_action),
            ):
                if val:
                    n_lay.addRow(label(tr(key), "field"), label(val, wrap=True))
            lay.addWidget(notes)

        app = self.app
        actions = QHBoxLayout()
        actions.setSpacing(4)
        actions.setContentsMargins(0, 4, 0, 0)
        actions.addWidget(
            button(
                tr("queue.edit_notes") if has_notes else tr("queue.add_notes"),
                "notes",
                None if has_notes else "primary",
                on_click=lambda: app.open_done_notes_dialog(task, False),
            )
        )
        actions.addWidget(button(tr("queue.thread"), "link", "ghost", on_click=lambda: app.open_link_thread_dialog(task)))
        actions.addWidget(button(tr("queue.subtask"), "list-checks", "ghost", on_click=lambda: app.open_add_subtask_dialog(task)))
        actions.addStretch(1)
        actions.addWidget(
            self._more_button(
                [
                    ("pencil", tr("common.edit"), lambda: app.open_edit_task_dialog(task)),
                    ("undo", tr("queue.back_today"), lambda: self._to_bucket(task.id, "today")),
                    ("-", "", None),
                    ("trash", tr("common.delete"), lambda: self._delete(task)),
                ]
            )
        )
        lay.addLayout(actions)
        return frame

    # ------------------------------------------------------------------ settings
    def _build_settings(self) -> QWidget:
        store = self.app.store
        area, lay = _scroll_page()
        lay.setSpacing(12)

        def section(title: str) -> QFormLayout:
            if forms:
                lay.addSpacing(12)
            lay.addWidget(label(title, "heading"))
            form = QFormLayout()
            form.setLabelAlignment(Qt.AlignLeft | Qt.AlignVCenter)
            form.setHorizontalSpacing(16)
            form.setVerticalSpacing(8)
            form.setFieldGrowthPolicy(QFormLayout.ExpandingFieldsGrow)
            lay.addLayout(form)
            forms.append(form)
            return form

        forms: list[QFormLayout] = []  # noqa: F841 - filled by section()

        def spin(key: str, lo: int, hi: int, fallback: int, unit: str) -> QSpinBox:
            box = QSpinBox()
            box.setRange(lo, hi)
            box.setValue(store.get_int_setting(key, fallback))
            box.setSuffix(tr(unit))
            box.setFixedWidth(128)
            return box

        focus = section(tr("settings.section_focus"))
        self.s_timebox = spin("timebox_minutes", 1, 240, 25, "unit.minutes")
        self.s_max = spin("max_active_today", 1, 20, 3, "")
        self.s_max.setSuffix("")
        focus.addRow(tr("settings.timebox"), self.s_timebox)
        focus.addRow(tr("settings.max_active"), self.s_max)

        guard = section(tr("settings.section_guard"))
        self.s_guard = QCheckBox(tr("settings.guard_enabled"))
        self.s_guard.setChecked(store.get_bool_setting("guard_enabled"))
        guard.addRow(self.s_guard)
        self.s_chat_sec = spin("chat_detour_seconds", 5, 3600, 120, "unit.seconds")
        self.s_ent_sec = spin("entertainment_detour_seconds", 3, 3600, 20, "unit.seconds")
        guard.addRow(tr("settings.chat_sec"), self.s_chat_sec)
        guard.addRow(tr("settings.ent_sec"), self.s_ent_sec)
        self.s_chat_kw = QLineEdit(store.get_setting("chat_keywords"))
        self.s_ent_kw = QLineEdit(store.get_setting("entertainment_keywords"))
        guard.addRow(tr("settings.chat_kw"), self.s_chat_kw)
        guard.addRow(tr("settings.ent_kw"), self.s_ent_kw)
        guard.addRow(" ", label(tr("settings.kw_hint"), "faint"))

        comp = section(tr("settings.section_companion"))
        self.s_pet = QCheckBox(tr("settings.pet_enabled"))
        self.s_pet.setChecked(store.get_bool_setting("pet_enabled"))
        comp.addRow(self.s_pet)
        self.s_bb = QCheckBox(tr("settings.bb_enabled"))
        self.s_bb.setChecked(store.get_bool_setting("bb_monitor_enabled"))
        comp.addRow(self.s_bb)
        self.s_pet_id = QComboBox()
        pets = discover_pets()
        for pkg in pets:
            self.s_pet_id.addItem(pkg.display_name, pkg.id)
        idx = self.s_pet_id.findData(store.get_setting("pet_id"))
        if idx >= 0:
            self.s_pet_id.setCurrentIndex(idx)
        if not pets:
            self.s_pet_id.addItem(tr("settings.no_pets", path=str(pets_dir())), "")
            self.s_pet_id.setEnabled(False)
        comp.addRow(tr("settings.pet"), self.s_pet_id)

        general = section(tr("settings.section_general"))
        self.s_lang = QComboBox()
        for value, text in (("auto", tr("settings.lang_auto")), ("en", "English"), ("id", "Bahasa Indonesia")):
            self.s_lang.addItem(text, value)
        lidx = self.s_lang.findData(store.get_setting("language") or "auto")
        self.s_lang.setCurrentIndex(max(0, lidx))
        self.s_lang.setFixedWidth(224)
        general.addRow(tr("settings.language"), self.s_lang)
        self.s_hotkey: Optional[QLineEdit] = None
        if sys.platform == "win32":
            self.s_hotkey = QLineEdit(store.get_setting("capture_hotkey"))
            self.s_hotkey.setPlaceholderText("Ctrl+Alt+T")
            self.s_hotkey.setFixedWidth(224)
            general.addRow(tr("settings.hotkey"), self.s_hotkey)
            general.addRow(" ", label(tr("settings.hotkey_hint"), "faint"))

        # One label column width for every section so fields line up.
        from PySide6.QtWidgets import QLabel

        label_width = 0
        for form in forms:
            for i in range(form.rowCount()):
                item = form.itemAt(i, QFormLayout.LabelRole)
                if item is not None and isinstance(item.widget(), QLabel):
                    label_width = max(label_width, item.widget().sizeHint().width())
        for form in forms:
            for i in range(form.rowCount()):
                item = form.itemAt(i, QFormLayout.LabelRole)
                if item is not None and item.widget() is not None:
                    item.widget().setMinimumWidth(label_width)
        self.s_pet_id.setMinimumWidth(224)

        save_row = QHBoxLayout()
        self.s_status = label("", "status")
        save_row.addWidget(button(tr("settings.save"), "check", "primary", on_click=self._save_settings))
        save_row.addWidget(self.s_status, 1)
        lay.addLayout(save_row)
        lay.addStretch(1)
        return area

    def _save_settings(self) -> None:
        store = self.app.store
        old_lang = store.get_setting("language")
        store.set_setting("timebox_minutes", str(self.s_timebox.value()))
        store.set_setting("max_active_today", str(self.s_max.value()))
        store.set_setting("guard_enabled", "1" if self.s_guard.isChecked() else "0")
        store.set_setting("chat_detour_seconds", str(self.s_chat_sec.value()))
        store.set_setting("entertainment_detour_seconds", str(self.s_ent_sec.value()))
        store.set_setting("chat_keywords", self.s_chat_kw.text().strip())
        store.set_setting("entertainment_keywords", self.s_ent_kw.text().strip())
        store.set_setting("pet_enabled", "1" if self.s_pet.isChecked() else "0")
        store.set_setting("bb_monitor_enabled", "1" if self.s_bb.isChecked() else "0")
        pet_id = self.s_pet_id.currentData()
        if pet_id:
            store.set_setting("pet_id", pet_id)
        new_lang = self.s_lang.currentData() or "auto"
        store.set_setting("language", new_lang)
        if self.s_hotkey is not None:
            store.set_setting("capture_hotkey", self.s_hotkey.text().strip())
        self.app.apply_settings(language_changed=new_lang != old_lang)
        if new_lang == old_lang:
            self.s_status.setText(tr("settings.saved"))
            set_prop(self.s_status, "role", "status")
