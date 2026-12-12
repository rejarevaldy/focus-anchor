"""Desktop companion pet: Codex v1/v2 spritesheets (~/.codex/pets) + live BB thread cards."""

from __future__ import annotations

import time
from dataclasses import dataclass
from typing import Callable, Optional

from PySide6.QtCore import QPoint, QRect, QSize, Qt, QTimer
from PySide6.QtGui import QGuiApplication, QImage, QPixmap
from PySide6.QtWidgets import QFrame, QHBoxLayout, QLabel, QMenu, QVBoxLayout, QWidget

from ..i18n import tr
from ..pets import ATLAS_COLS, ATLAS_ROWS_V1, ATLAS_ROWS_V2, STATE_TO_ROW, PetPackage, discover_pets
from . import theme
from .widgets import ElidedLabel, icon_button, label

__all__ = ["PetWindow", "SpriteSheetFrames", "StackCardItem", "discover_pets"]

CARD_WIDTH = 268
_ALPHA_TABLE = bytes(1 if a > 24 else 0 for a in range(256))


def _has_visible_pixels(img: QImage) -> bool:
    argb = img.convertToFormat(QImage.Format_ARGB32)
    raw = bytes(argb.constBits())[: argb.sizeInBytes()]
    # Format_ARGB32 is stored B,G,R,A on little-endian machines.
    return raw[3::4].translate(_ALPHA_TABLE).count(1) >= 6


class SpriteSheetFrames:
    """Slices a Codex v1 (8x9) or v2 (8x11) atlas into scaled QPixmap frames per state."""

    def __init__(self, sprite_path, target_height: int = 112, sprite_version: Optional[int] = None) -> None:
        sheet = QImage(str(sprite_path))
        if sheet.isNull():
            raise ValueError(f"cannot load spritesheet {sprite_path}")
        img_w, img_h = sheet.width(), sheet.height()
        rows = ATLAS_ROWS_V2 if (sprite_version == 2 or img_h >= int(img_w * 1.35)) else ATLAS_ROWS_V1
        cell_w = img_w // ATLAS_COLS
        cell_h = img_h // rows
        self.atlas_rows = rows
        self.cell_width = cell_w
        self.cell_height = cell_h
        scale = target_height / max(1, cell_h)
        self.frame_width = max(1, round(cell_w * scale))
        self.frame_height = max(1, round(cell_h * scale))

        self._rows: dict[str, list[QPixmap]] = {}
        for state, row in STATE_TO_ROW.items():
            if row >= rows:
                continue
            frames: list[QPixmap] = []
            for col in range(ATLAS_COLS):
                cell = sheet.copy(QRect(col * cell_w, row * cell_h, cell_w, cell_h))
                if _has_visible_pixels(cell):
                    scaled = cell.scaled(
                        self.frame_width, self.frame_height, Qt.KeepAspectRatio, Qt.SmoothTransformation
                    )
                    frames.append(QPixmap.fromImage(scaled))
            if frames:
                self._rows[state] = frames

    def get_frames(self, state: str) -> list[QPixmap]:
        return self._rows.get(state) or self._rows.get("idle") or []


@dataclass(frozen=True)
class StackCardItem:
    key: str
    kind: str  # "running" | "done" | "error" | "info"
    title: str
    subtitle: str = ""
    dismissible: bool = True
    opens_bb: bool = True
    thread_id: Optional[str] = None


_KIND_COLOR = {
    "running": theme.ACCENT,
    "done": theme.DONE,
    "error": theme.DANGER,
    "info": theme.FAINT,
}


class _Card(QFrame):
    def __init__(self, item: StackCardItem, extra: int, on_click: Callable[[], None], on_dismiss: Callable[[], None]):
        super().__init__()
        color = _KIND_COLOR.get(item.kind, theme.FAINT)
        self.setCursor(Qt.PointingHandCursor)
        self.setFixedWidth(CARD_WIDTH)
        self.setStyleSheet(
            f"_Card {{ background: {theme.SURFACE}; border: 1px solid {theme.BORDER_STRONG}; border-radius: 12px; }}"
            f" _Card:hover {{ border-color: {theme.FOCUS}; }}"
        )
        self._on_click = on_click
        lay = QHBoxLayout(self)
        lay.setContentsMargins(12, 8, 8, 8)
        lay.setSpacing(8)
        dot = QLabel()
        dot.setFixedSize(8, 8)
        dot.setStyleSheet(f"background: {color}; border-radius: 4px;")
        dot_box = QVBoxLayout()
        dot_box.setContentsMargins(0, 6, 0, 0)
        dot_box.addWidget(dot)
        dot_box.addStretch(1)
        lay.addLayout(dot_box)
        text = QVBoxLayout()
        text.setSpacing(0)
        title = ElidedLabel(" ".join(item.title.split()), "task")
        title.setToolTip(item.title)
        text.addWidget(title)
        if item.subtitle:
            text.addWidget(ElidedLabel(item.subtitle, "faint"))
        lay.addLayout(text, 1)
        if extra > 0:
            count = label(f"+{extra}", "faint")
            count.setFont(theme.mono_font(9.0))
            lay.addWidget(count, 0, Qt.AlignVCenter)
        elif item.dismissible:
            lay.addWidget(icon_button("x", "", on_dismiss), 0, Qt.AlignTop)

    def mouseReleaseEvent(self, event) -> None:  # noqa: N802
        if event.button() == Qt.LeftButton and self.rect().contains(event.position().toPoint()):
            self._on_click()
        super().mouseReleaseEvent(event)


class PetWindow(QWidget):
    """One transparent always-on-top window: the sprite on top, a deck of thread cards below."""

    def __init__(
        self,
        pet_id: str,
        on_select_pet: Callable[[str], None],
        on_open_bb: Callable[[Optional[str]], None],
        on_hide_requested: Callable[[], None],
        on_moved: Callable[[QPoint], None],
    ) -> None:
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.setWindowTitle("Focus Anchor Pet")
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self._on_select_pet = on_select_pet
        self._on_open_bb = on_open_bb
        self._on_hide_requested = on_hide_requested
        self._on_moved = on_moved

        self.pets: list[PetPackage] = []
        self.current_pet: Optional[PetPackage] = None
        self.frames: Optional[SpriteSheetFrames] = None
        self._base_state = "idle"
        self._override_state: Optional[str] = None
        self._override_until = 0.0
        self._frame_idx = 0
        self._running: list[StackCardItem] = []
        self._notices: list[StackCardItem] = []
        self._hover = False
        self._pinned = False
        self._press_global: Optional[QPoint] = None
        self._dragging = False
        self._placed = False

        root = QVBoxLayout(self)
        root.setContentsMargins(4, 4, 4, 4)
        root.setSpacing(8)
        self.sprite = QLabel()
        self.sprite.setAlignment(Qt.AlignRight | Qt.AlignBottom)
        self.sprite.setCursor(Qt.OpenHandCursor)
        root.addWidget(self.sprite, 0, Qt.AlignRight)
        self.stack_host = QWidget()
        self.stack = QVBoxLayout(self.stack_host)
        self.stack.setContentsMargins(0, 0, 0, 0)
        self.stack.setSpacing(8)
        root.addWidget(self.stack_host, 0, Qt.AlignRight)
        self.sprite.installEventFilter(self)

        self._anim = QTimer(self)
        self._anim.setInterval(160)
        self._anim.timeout.connect(self._tick)
        self._collapse = QTimer(self)
        self._collapse.setSingleShot(True)
        self._collapse.setInterval(400)
        self._collapse.timeout.connect(self._rebuild)

        self.load_pet(pet_id)

    # ------------------------------------------------------------------ pets
    def load_pet(self, pet_id: str) -> bool:
        self.pets = discover_pets()
        if not self.pets:
            self.current_pet = None
            self.frames = None
            return False
        chosen = next((p for p in self.pets if p.id == pet_id), self.pets[0])
        try:
            self.frames = SpriteSheetFrames(chosen.spritesheet_path, 112, chosen.sprite_version)
        except (ValueError, OSError):
            return False
        self.current_pet = chosen
        self._frame_idx = 0
        self.sprite.setFixedSize(QSize(self.frames.frame_width, self.frames.frame_height))
        self.sprite.setToolTip(tr("pet.tooltip", name=chosen.display_name))
        self._render()
        return True

    def has_pet(self) -> bool:
        return self.frames is not None

    # ------------------------------------------------------------------ visibility
    def show_pet(self, saved_pos: str = "") -> None:
        if self.frames is None:
            return
        self._rebuild()
        self.show()
        if not self._placed:
            self._place(saved_pos)
            self._placed = True
        self._anim.start()

    def hide_pet(self) -> None:
        self._anim.stop()
        self.hide()

    def _place(self, saved_pos: str) -> None:
        if saved_pos and "," in saved_pos:
            try:
                x, y = (int(v) for v in saved_pos.split(",", 1))
                if any(s.availableGeometry().contains(QPoint(x, y)) for s in QGuiApplication.screens()):
                    self.move(x, y)
                    return
            except ValueError:
                pass
        self.reset_position()

    def reset_position(self) -> None:
        screen = QGuiApplication.primaryScreen()
        if screen is None:
            return
        geo = screen.availableGeometry()
        self.adjustSize()
        self.move(geo.right() - self.width() - 20, geo.bottom() - self.height() - 140)

    def _clamp_to_screen(self) -> None:
        screen = QGuiApplication.screenAt(self.geometry().center()) or QGuiApplication.primaryScreen()
        if screen is None:
            return
        geo = screen.availableGeometry()
        x = min(max(self.x(), geo.left()), geo.right() - self.width())
        y = min(max(self.y(), geo.top()), geo.bottom() - self.height())
        if (x, y) != (self.x(), self.y()):
            self.move(x, y)

    # ------------------------------------------------------------------ state
    def set_base_state(self, state: str) -> None:
        if state in STATE_TO_ROW and state != self._base_state:
            self._base_state = state
            self._frame_idx = 0

    def set_running_threads(self, items: list[StackCardItem]) -> None:
        if items != self._running:
            self._running = items[:4]
            self._rebuild()

    def push_notice(self, item: StackCardItem, reaction_state: Optional[str] = None, reaction_seconds: float = 5.0) -> None:
        self._notices = [c for c in self._notices if c.key != item.key]
        self._notices.insert(0, item)
        del self._notices[4:]
        if reaction_state in STATE_TO_ROW:
            self._override_state = reaction_state
            self._override_until = time.monotonic() + reaction_seconds
            self._frame_idx = 0
        self._rebuild()

    def dismiss_notice(self, key: str) -> None:
        self._notices = [c for c in self._notices if c.key != key]
        self._rebuild()

    def trigger_reaction(
        self,
        state: str,
        message: Optional[str] = None,
        duration_seconds: float = 4.0,
        bubble_seconds: float = 6.0,
        bubble_style: str = "info",
    ) -> None:
        if state in STATE_TO_ROW:
            self._override_state = state
            self._override_until = time.monotonic() + duration_seconds
            self._frame_idx = 0
        if message:
            kind = bubble_style if bubble_style in ("done", "error") else "info"
            key = f"react:{int(time.monotonic() * 1000)}"
            self.push_notice(StackCardItem(key=key, kind=kind, title=message, opens_bb=False))
            if bubble_seconds > 0:
                QTimer.singleShot(int(bubble_seconds * 1000), lambda k=key: self.dismiss_notice(k))

    def _expanded(self) -> bool:
        return self._pinned or self._hover

    def _cards(self) -> list[StackCardItem]:
        return [*self._running, *self._notices][:6]

    def _rebuild(self) -> None:
        while self.stack.count():
            w = self.stack.takeAt(0).widget()
            if w is not None:
                w.hide()
                w.deleteLater()
        cards = self._cards()
        if not cards:
            self.stack_host.hide()
        else:
            self.stack_host.show()
            if self._expanded() or len(cards) == 1:
                self.stack.setSpacing(8)
                for item in cards:
                    self.stack.addWidget(self._card(item, 0))
            else:
                self.stack.setSpacing(0)
                self.stack.addWidget(self._card(cards[0], len(cards) - 1))
                for depth in range(1, min(3, len(cards))):
                    peek = QFrame()
                    inset = 12 * depth
                    peek.setFixedSize(CARD_WIDTH - 2 * inset, 4)
                    peek.setStyleSheet(
                        f"background: {theme.SURFACE}; border: 1px solid {theme.BORDER_STRONG}; border-top: none;"
                        f" border-bottom-left-radius: 6px; border-bottom-right-radius: 6px;"
                    )
                    self.stack.addWidget(peek, 0, Qt.AlignHCenter)
        bottom_before = self.geometry().bottom()
        self.adjustSize()
        if self.isVisible() and self._placed:
            # Grow upwards from the bottom edge so the deck never runs off the screen.
            self.move(self.x(), bottom_before - self.height() + 1)
            self._clamp_to_screen()

    def _card(self, item: StackCardItem, extra: int) -> QWidget:
        def on_click() -> None:
            if extra > 0 and not self._expanded():
                self._pinned = True
                self._rebuild()
                return
            if item.opens_bb:
                self._on_open_bb(item.thread_id)
            if item.dismissible:
                self.dismiss_notice(item.key)

        return _Card(item, extra, on_click, lambda: self.dismiss_notice(item.key))

    # ------------------------------------------------------------------ animation
    def _active_state(self) -> str:
        if self._override_state and time.monotonic() < self._override_until:
            return self._override_state
        self._override_state = None
        return self._base_state

    def _render(self) -> None:
        if self.frames is None:
            return
        frames = self.frames.get_frames(self._active_state())
        if frames:
            self.sprite.setPixmap(frames[self._frame_idx % len(frames)])

    def _tick(self) -> None:
        if self.frames is None:
            return
        frames = self.frames.get_frames(self._active_state())
        if frames:
            self._frame_idx = (self._frame_idx + 1) % len(frames)
            self._render()

    # ------------------------------------------------------------------ events
    def enterEvent(self, event) -> None:  # noqa: N802
        self._hover = True
        self._collapse.stop()
        if len(self._cards()) > 1:
            self._rebuild()
        super().enterEvent(event)

    def leaveEvent(self, event) -> None:  # noqa: N802
        self._hover = False
        self._collapse.start()
        super().leaveEvent(event)

    def eventFilter(self, obj, event) -> bool:  # noqa: N802
        if obj is not self.sprite:
            return False
        et = event.type()
        if et == event.Type.MouseButtonPress:
            if event.button() == Qt.RightButton:
                self._context_menu(event.globalPosition().toPoint())
                return True
            if event.button() == Qt.LeftButton:
                self._press_global = event.globalPosition().toPoint()
                self._drag_offset = self._press_global - self.frameGeometry().topLeft()
                self._dragging = False
                return True
        elif et == event.Type.MouseMove and self._press_global is not None:
            now = event.globalPosition().toPoint()
            if not self._dragging and (now - self._press_global).manhattanLength() >= 4:
                self._dragging = True
                handle = self.windowHandle()
                if handle is not None and handle.startSystemMove():
                    self._press_global = None
                    return True
            if self._dragging:
                self.move(now - self._drag_offset)
            return True
        elif et == event.Type.MouseButtonRelease and event.button() == Qt.LeftButton:
            if self._press_global is not None and not self._dragging:
                self._pinned = not self._pinned
                self._rebuild()
            self._press_global = None
            self._dragging = False
            return True
        return False

    def moveEvent(self, event) -> None:  # noqa: N802
        super().moveEvent(event)
        if self.isVisible() and self._placed:
            self._on_moved(self.pos())

    def _context_menu(self, pos: QPoint) -> None:
        menu = QMenu(self)
        menu.addAction(theme.icon("external", theme.FAINT), tr("pet.menu_open_bb")).triggered.connect(
            lambda *_: self._on_open_bb(None)
        )
        menu.addAction(theme.icon("move", theme.FAINT), tr("pet.menu_reset")).triggered.connect(
            lambda *_: self.reset_position()
        )
        menu.addSeparator()
        self.pets = discover_pets()
        for pkg in self.pets:
            act = menu.addAction(pkg.display_name)
            act.setCheckable(True)
            act.setChecked(bool(self.current_pet and pkg.id == self.current_pet.id))
            act.triggered.connect(lambda *_, pid=pkg.id: self._select_pet(pid))
        menu.addSeparator()
        menu.addAction(theme.icon("eye-off", theme.FAINT), tr("pet.menu_hide")).triggered.connect(
            lambda *_: self._on_hide_requested()
        )
        menu.exec(pos)

    def _select_pet(self, pet_id: str) -> None:
        if self.load_pet(pet_id) and self.current_pet is not None:
            self._on_select_pet(pet_id)
            self.trigger_reaction("waving", tr("pet.hello", name=self.current_pet.display_name), 3.0, 4.0)
