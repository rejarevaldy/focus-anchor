"""Small reusable widgets and helpers for the Qt UI."""

from __future__ import annotations

from typing import Callable, Optional

from PySide6.QtCore import QSize, Qt, Signal
from PySide6.QtGui import QFontMetrics
from PySide6.QtWidgets import (
    QButtonGroup,
    QDialog,
    QFrame,
    QHBoxLayout,
    QLabel,
    QLayout,
    QPushButton,
    QSizePolicy,
    QVBoxLayout,
    QWidget,
)

from ..i18n import tr
from . import theme

# Buttons stay neutral; meaning lives in the icon colour (done = green, warn = amber).
_ICON_COLOR = {
    "primary": theme.BG,
    "done": theme.DONE,
    "warn": theme.WARN,
    "ghost": theme.FAINT,
    "icon": theme.MUTED,
    "danger": theme.DANGER,
    "chip": theme.FAINT,
}


def repolish(widget: QWidget) -> None:
    style = widget.style()
    style.unpolish(widget)
    style.polish(widget)
    widget.update()


def set_prop(widget: QWidget, name: str, value: object) -> None:
    if widget.property(name) != value:
        widget.setProperty(name, value)
        repolish(widget)


def button(
    text: str = "",
    icon_name: Optional[str] = None,
    variant: Optional[str] = None,
    tooltip: Optional[str] = None,
    on_click: Optional[Callable[[], None]] = None,
) -> QPushButton:
    btn = QPushButton(text)
    btn.setCursor(Qt.PointingHandCursor)
    btn.setAutoDefault(False)
    if variant:
        btn.setProperty("variant", variant)
    if icon_name:
        btn.setIcon(theme.icon(icon_name, _ICON_COLOR.get(variant or "", theme.MUTED)))
        btn.setIconSize(QSize(16, 16))
    if tooltip:
        btn.setToolTip(tooltip)
    if on_click is not None:
        btn.clicked.connect(lambda *_: on_click())
    return btn


def icon_button(
    icon_name: str,
    tooltip: str,
    on_click: Optional[Callable[[], None]] = None,
    text: str = "",
) -> QPushButton:
    btn = button(text, icon_name, "icon", tooltip, on_click)
    btn.setFocusPolicy(Qt.TabFocus)
    return btn


def set_button_icon(btn: QPushButton, icon_name: str, color: Optional[str] = None) -> None:
    variant = btn.property("variant") or ""
    btn.setIcon(theme.icon(icon_name, color or _ICON_COLOR.get(variant, theme.MUTED)))


def label(text: str = "", role: Optional[str] = None, wrap: bool = False) -> QLabel:
    lbl = QLabel(text)
    if role:
        lbl.setProperty("role", role)
    if wrap:
        lbl.setWordWrap(True)
    lbl.setTextFormat(Qt.PlainText)
    return lbl


def chip(text: str, kind: str) -> QLabel:
    """Quiet meta text (rank, due time, parked count) — no pills."""
    lbl = QLabel(text)
    lbl.setProperty("meta", kind)
    lbl.setSizePolicy(QSizePolicy.Fixed, QSizePolicy.Fixed)
    lbl.setTextFormat(Qt.PlainText)
    return lbl


def icon_label(name: str, color: str = theme.FAINT, size: int = 16) -> QLabel:
    lbl = QLabel()
    lbl.setPixmap(theme.icon(name, color, size).pixmap(size, size))
    lbl.setFixedSize(size, size)
    return lbl


def kind_chip(kind: str) -> QWidget:
    """Task type as muted text; Major carries a small dot so the two read apart at a glance."""
    box = QWidget()
    lay = QHBoxLayout(box)
    lay.setContentsMargins(0, 0, 0, 0)
    lay.setSpacing(4)
    if kind == "major":
        dot = QLabel()
        dot.setFixedSize(6, 6)
        dot.setStyleSheet(f"background: {theme.MUTED}; border-radius: 3px;")
        lay.addWidget(dot, 0, Qt.AlignVCenter)
    lay.addWidget(chip(tr("kind.major") if kind == "major" else tr("kind.support"), "kind"))
    box.setSizePolicy(QSizePolicy.Fixed, QSizePolicy.Fixed)
    return box


def keycap(text: str) -> QLabel:
    lbl = QLabel(text)
    lbl.setProperty("role", "keycap")
    lbl.setTextFormat(Qt.PlainText)
    lbl.setFont(theme.mono_font(7.5))
    lbl.setFixedHeight(18)
    lbl.setAlignment(Qt.AlignCenter)
    return lbl


def shortcut_hint(pairs: list[tuple[str, str]]) -> QWidget:
    """Row of `[key] action` pairs, e.g. [Enter] save  [Esc] cancel."""
    box = QWidget()
    lay = QHBoxLayout(box)
    lay.setContentsMargins(0, 0, 0, 0)
    lay.setSpacing(4)
    for idx, (keys, action) in enumerate(pairs):
        if idx:
            lay.addSpacing(8)
        for part_idx, part in enumerate(keys.split("+")):
            if part_idx:
                lay.addWidget(label("+", "faint"))
            lay.addWidget(keycap(part))
        lay.addWidget(label(action, "faint"))
    return box


def separator() -> QFrame:
    line = QFrame()
    line.setProperty("sep", True)
    return line


def card(state: str = "") -> tuple[QFrame, QVBoxLayout]:
    frame = QFrame()
    frame.setProperty("card", True)
    if state:
        frame.setProperty("state", state)
    lay = QVBoxLayout(frame)
    lay.setContentsMargins(16, 12, 16, 12)
    lay.setSpacing(8)
    return frame, lay


def clear_layout(layout: QLayout) -> None:
    while layout.count():
        item = layout.takeAt(0)
        widget = item.widget()
        if widget is not None:
            widget.hide()
            widget.deleteLater()
        elif item.layout() is not None:
            clear_layout(item.layout())


def hbox(*widgets: QWidget, spacing: int = 6, margins: int = 0) -> QHBoxLayout:
    lay = QHBoxLayout()
    lay.setSpacing(spacing)
    lay.setContentsMargins(margins, margins, margins, margins)
    for w in widgets:
        if w is None:
            lay.addStretch(1)
        else:
            lay.addWidget(w)
    return lay


class ElidedLabel(QLabel):
    """Single-line label that elides with an ellipsis instead of growing the window."""

    def __init__(self, text: str = "", role: Optional[str] = None) -> None:
        super().__init__()
        self._full = text
        if role:
            self.setProperty("role", role)
        self.setSizePolicy(QSizePolicy.Ignored, QSizePolicy.Preferred)
        self.setMinimumWidth(40)
        self.setTextFormat(Qt.PlainText)
        self._apply()

    def setFullText(self, text: str) -> None:  # noqa: N802 - Qt naming style
        self._full = text
        self._apply()

    def fullText(self) -> str:  # noqa: N802
        return self._full

    def resizeEvent(self, event) -> None:  # noqa: N802
        super().resizeEvent(event)
        self._apply()

    def _apply(self) -> None:
        metrics = QFontMetrics(self.font())
        width = max(10, self.width())
        super().setText(metrics.elidedText(self._full, Qt.ElideRight, width))


class KindPicker(QWidget):
    """Segmented Support / Major control."""

    changed = Signal(str)

    def __init__(self, kind: str = "support", with_hints: bool = False) -> None:
        super().__init__()
        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        lay.setSpacing(0)
        self._group = QButtonGroup(self)
        self._buttons: dict[str, QPushButton] = {}
        for idx, key in enumerate(("support", "major")):
            text = tr(f"kind.{key}_hint") if with_hints else tr(f"kind.{key}")
            btn = QPushButton(text)
            btn.setCheckable(True)
            btn.setCursor(Qt.PointingHandCursor)
            btn.setProperty("segment", True)
            btn.setProperty("first", idx == 0)
            btn.setProperty("last", idx == 1)
            self._group.addButton(btn)
            self._buttons[key] = btn
            lay.addWidget(btn)
            btn.toggled.connect(lambda on, k=key: on and self.changed.emit(k))
        self.set_kind(kind)

    def kind(self) -> str:
        return "major" if self._buttons["major"].isChecked() else "support"

    def set_kind(self, kind: str) -> None:
        self._buttons["major" if kind == "major" else "support"].setChecked(True)


class BaseDialog(QDialog):
    """Dialog with a heading, a body layout and a right-aligned footer."""

    def __init__(
        self,
        parent: Optional[QWidget],
        title: str,
        heading: str = "",
        width: int = 500,
        on_top: bool = False,
    ) -> None:
        super().__init__(parent)
        self.setWindowTitle(title)
        self.setWindowIcon(theme.app_icon())
        flags = self.windowFlags() & ~Qt.WindowContextHelpButtonHint
        if on_top:
            flags |= Qt.WindowStaysOnTopHint
        self.setWindowFlags(flags)
        self.setMinimumWidth(width)
        outer = QVBoxLayout(self)
        outer.setContentsMargins(24, 20, 24, 20)
        outer.setSpacing(16)
        if heading:
            self.heading = label(heading, "heading", wrap=True)
            outer.addWidget(self.heading)
        self.body = QVBoxLayout()
        self.body.setSpacing(10)
        outer.addLayout(self.body, 1)
        self.footer = QHBoxLayout()
        self.footer.setSpacing(8)
        outer.addLayout(self.footer)

    enter_accepts = False

    def keyPressEvent(self, event) -> None:  # noqa: N802
        # Enter never "clicks" a random auto-default button: it either accepts the dialog
        # (simple forms) or is left to the focused input (returnPressed handlers).
        if event.key() in (Qt.Key_Return, Qt.Key_Enter):
            if self.enter_accepts:
                self.accept()
            event.accept()
            return
        super().keyPressEvent(event)

    def add_footer_hint(self, pairs: list[tuple[str, str]]) -> None:
        self.footer.addWidget(shortcut_hint(pairs))

    def add_footer_buttons(self, *buttons: QPushButton) -> None:
        self.footer.addStretch(1)
        for btn in buttons:
            self.footer.addWidget(btn)

    def field(self, text: str) -> QLabel:
        lbl = label(text, "field")
        self.body.addWidget(lbl)
        return lbl
