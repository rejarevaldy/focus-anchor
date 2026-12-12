"""Visual system for the Qt UI: palette, Qt stylesheet, and a small stroke-icon set.

Direction (unslop pass): steady, exact, a little firm. The world is an instrument panel at
night: graphite surfaces, figures that read at a glance, and one signal light. The sky accent
(#38BDF8, from the original GTK styles) is reserved for the running timer, the timebox line
and the #1 selection. Everything else is neutral; semantic colours only carry meaning.
Spacing sits on a 4px grid; radius is 8 for controls, 12 for cards, 16-20 for windows.
"""

from __future__ import annotations

import sys
from functools import lru_cache

from PySide6.QtCore import QByteArray, QRectF, Qt
from PySide6.QtGui import QColor, QFont, QGuiApplication, QIcon, QPainter, QPixmap
from PySide6.QtSvg import QSvgRenderer

# --- graphite ramp (dark) ---------------------------------------------------
DEEP = "#0F0F10"        # deepest surface (behind cards in a window)
BG = "#141415"          # page / window background
SURFACE = "#19191B"     # cards, HUD
SURFACE_2 = "#232325"   # raised: inputs, hovered rows, selected segment
BORDER = "#262628"      # hairline (primary text at ~8%)
BORDER_STRONG = "#333336"
FOCUS = "#6B6B72"       # keyboard focus ring, neutral
TEXT = "#EDEDED"        # primary text
TEXT_STRONG = TEXT
MUTED = "#A1A1A6"       # secondary text
FAINT = "#85858B"       # muted text, meta, icons at rest
# --- signal + semantic --------------------------------------------------------
ACCENT = "#38BDF8"
ACCENT_HOVER = "#7DD3FC"
ACCENT_INK = "#06131C"
WARN = "#E9A23B"
WARN_INK = "#1F1300"
DANGER = "#E5484D"
DONE = "#4CC38A"
DONE_INK = "#03170F"

if sys.platform == "win32":
    UI_FONT = "Segoe UI"
    MONO_FONT = "Cascadia Mono"
else:
    UI_FONT = "Inter"
    MONO_FONT = "JetBrains Mono"


def app_font() -> QFont:
    font = QFont(UI_FONT)
    font.setPointSizeF(9.75 if sys.platform == "win32" else 10.0)
    font.setStyleHint(QFont.SansSerif)
    return font


def mono_font(point_size: float = 9.0, weight: int = 400) -> QFont:
    font = QFont(MONO_FONT)
    font.setStyleHint(QFont.Monospace)
    font.setPointSizeF(point_size)
    font.setWeight(QFont.Weight(weight))
    return font


STYLESHEET = f"""
QWidget {{
    color: {TEXT};
    font-family: "{UI_FONT}";
}}
QMainWindow, QDialog, QWidget#Page {{
    background: {BG};
}}
QToolTip {{
    background: {SURFACE_2};
    color: {TEXT};
    border: 1px solid {BORDER_STRONG};
    padding: 4px 8px;
    border-radius: 6px;
}}

/* ---------- text roles: primary / secondary / muted ---------- */
QLabel[role="title"] {{ font-size: 13pt; font-weight: 500; color: {TEXT}; }}
QLabel[role="heading"] {{ font-size: 11pt; font-weight: 500; color: {TEXT}; }}
QLabel[role="task"] {{ font-size: 10.5pt; font-weight: 500; color: {TEXT}; }}
QLabel[role="muted"] {{ color: {MUTED}; }}
QLabel[role="faint"] {{ color: {FAINT}; font-size: 9pt; }}
QLabel[role="step"] {{ color: {MUTED}; }}
QLabel[role="field"] {{ color: {MUTED}; font-size: 9pt; }}
QLabel[role="status"] {{ color: {MUTED}; }}
QLabel[role="error"] {{ color: {DANGER}; }}
QLabel[role="day"] {{ color: {FAINT}; font-size: 9pt; padding-top: 8px; }}
QLabel[role="divider"] {{ color: {FAINT}; font-size: 9pt; padding: 8px 0 0 0; }}
QLabel[role="keycap"] {{
    color: {MUTED}; background: {SURFACE_2}; border: 1px solid {BORDER_STRONG};
    border-bottom-width: 2px; border-radius: 4px; padding: 0 4px; min-height: 0;
}}

/* ---------- meta: quiet text, no pills ---------- */
QLabel[meta="kind"] {{ color: {FAINT}; font-size: 9pt; }}
QLabel[meta="due"] {{ color: {MUTED}; font-family: "{MONO_FONT}"; font-size: 9pt; }}
QLabel[meta="stack"] {{ color: {WARN}; font-size: 9pt; }}
QLabel[meta="rank"] {{ color: {FAINT}; font-family: "{MONO_FONT}"; font-size: 9pt; }}
QLabel[meta="rank"][active="true"] {{ color: {ACCENT}; }}

/* ---------- buttons ---------- */
QPushButton, QToolButton {{
    background: {SURFACE_2};
    border: 1px solid {BORDER_STRONG};
    border-radius: 8px;
    padding: 4px 12px;
    min-height: 20px;
    color: {TEXT};
}}
QPushButton:hover, QToolButton:hover {{ background: #2A2A2D; border-color: #3E3E42; }}
QPushButton:pressed, QToolButton:pressed {{ background: #2F2F33; }}
QPushButton:disabled, QToolButton:disabled {{ color: {FAINT}; background: {SURFACE}; border-color: {BORDER}; }}
QPushButton:focus, QToolButton:focus {{ border-color: {FOCUS}; }}
QPushButton[variant="primary"] {{ background: {TEXT}; border-color: {TEXT}; color: {BG}; font-weight: 500; }}
QPushButton[variant="primary"]:hover {{ background: #FFFFFF; border-color: #FFFFFF; }}
QPushButton[variant="primary"]:disabled {{ background: {SURFACE_2}; border-color: {BORDER}; color: {FAINT}; }}
QPushButton[variant="ghost"], QToolButton[variant="ghost"] {{ background: transparent; border-color: transparent; color: {MUTED}; }}
QPushButton[variant="ghost"]:hover, QToolButton[variant="ghost"]:hover {{ background: {SURFACE_2}; color: {TEXT}; }}
QPushButton[variant="icon"], QToolButton[variant="icon"] {{
    background: transparent; border: 1px solid transparent; padding: 4px; border-radius: 8px; color: {MUTED};
}}
QPushButton[variant="icon"]:hover, QToolButton[variant="icon"]:hover {{ background: {SURFACE_2}; border-color: {BORDER}; color: {TEXT}; }}
QPushButton[variant="link"] {{ background: transparent; border: none; padding: 0; color: {MUTED}; text-align: left; }}
QPushButton[variant="link"]:hover {{ color: {TEXT}; }}
QPushButton[variant="chip"] {{
    background: transparent; border: 1px solid {BORDER_STRONG}; border-radius: 8px; padding: 2px 8px;
    color: {MUTED}; text-align: left;
}}
QPushButton[variant="chip"]:hover {{ color: {TEXT}; border-color: {FOCUS}; }}
QToolButton::menu-indicator {{ image: none; width: 0; }}

/* ---------- inputs ---------- */
QLineEdit, QPlainTextEdit, QSpinBox, QComboBox {{
    background: {SURFACE_2};
    border: 1px solid {BORDER_STRONG};
    border-radius: 8px;
    padding: 4px 8px;
    min-height: 24px;
    color: {TEXT};
    selection-background-color: #3A3A3F;
    selection-color: {TEXT};
}}
QPlainTextEdit {{ padding: 4px 4px; }}
QLineEdit:focus, QPlainTextEdit:focus, QSpinBox:focus, QComboBox:focus {{ border-color: {FOCUS}; }}
QLineEdit[size="large"] {{ font-size: 11pt; padding: 8px 12px; }}
QLineEdit[invalid="true"] {{ border-color: {DANGER}; }}
QComboBox::drop-down {{ border: none; width: 24px; }}
QComboBox QAbstractItemView {{
    background: {SURFACE_2}; border: 1px solid {BORDER_STRONG}; selection-background-color: #2F2F33; outline: none;
}}
QSpinBox::up-button, QSpinBox::down-button {{ width: 0; border: none; }}
QCheckBox, QRadioButton {{ spacing: 8px; color: {TEXT}; }}
QCheckBox::indicator, QRadioButton::indicator {{
    width: 16px; height: 16px; border: 1px solid {BORDER_STRONG}; background: {SURFACE_2};
}}
QCheckBox::indicator {{ border-radius: 4px; }}
QRadioButton::indicator {{ border-radius: 8px; }}
QCheckBox::indicator:hover, QRadioButton::indicator:hover {{ border-color: {FOCUS}; }}
QCheckBox::indicator:checked, QRadioButton::indicator:checked {{ background: {TEXT}; border-color: {TEXT}; }}
QCheckBox[done="true"] {{ color: {FAINT}; text-decoration: line-through; }}

/* ---------- segmented control (kind picker) ---------- */
QPushButton[segment="true"] {{ border-radius: 0; padding: 4px 12px; background: {SURFACE}; color: {MUTED}; }}
QPushButton[segment="true"][first="true"] {{ border-top-left-radius: 8px; border-bottom-left-radius: 8px; }}
QPushButton[segment="true"][last="true"] {{ border-top-right-radius: 8px; border-bottom-right-radius: 8px; border-left: none; }}
QPushButton[segment="true"]:checked {{ background: {SURFACE_2}; color: {TEXT}; }}

/* ---------- containers ---------- */
QFrame[card="true"] {{
    background: {SURFACE};
    border: 1px solid {BORDER};
    border-radius: 12px;
}}
QFrame[card="true"]:hover {{ border-color: {BORDER_STRONG}; }}
QFrame[card="true"][state="active"] {{ background: #1C1C1F; border-color: {BORDER_STRONG}; }}
QFrame[card="true"][state="waiting"] {{ background: {BG}; border-style: dashed; }}
QFrame[notes="true"] {{ background: {BG}; border: 1px solid {BORDER}; border-radius: 8px; }}
QFrame[sep="true"] {{ background: {BORDER}; max-height: 1px; min-height: 1px; border: none; }}
QScrollArea, QScrollArea > QWidget > QWidget {{ background: transparent; border: none; }}
QScrollBar:vertical {{ background: transparent; width: 8px; margin: 4px 0; }}
QScrollBar::handle:vertical {{ background: {BORDER_STRONG}; border-radius: 4px; min-height: 32px; }}
QScrollBar::handle:vertical:hover {{ background: {FAINT}; }}
QScrollBar::add-line, QScrollBar::sub-line, QScrollBar::add-page, QScrollBar::sub-page {{ height: 0; background: none; }}

QTabWidget::pane {{ border: none; border-top: 1px solid {BORDER}; top: -1px; }}
QTabBar::tab {{
    background: transparent; color: {FAINT}; padding: 8px 12px; margin-right: 4px; border: none;
    border-bottom: 1px solid transparent;
}}
QTabBar::tab:hover {{ color: {MUTED}; }}
QTabBar::tab:selected {{ color: {TEXT}; border-bottom-color: {TEXT}; }}

QMenu {{
    background: {SURFACE_2}; border: 1px solid {BORDER_STRONG}; border-radius: 8px; padding: 4px;
}}
QMenu::item {{ padding: 4px 24px 4px 8px; min-height: 24px; border-radius: 4px; }}
QMenu::item:selected {{ background: #2F2F33; }}
QMenu::item:disabled {{ color: {FAINT}; }}
QMenu::separator {{ height: 1px; background: {BORDER}; margin: 4px 8px; }}
QMenu::icon {{ padding-left: 8px; }}

/* the signature: the timebox line */
QProgressBar {{ background: {SURFACE_2}; border: none; border-radius: 1px; max-height: 2px; }}
QProgressBar::chunk {{ background: {ACCENT}; border-radius: 1px; }}
QProgressBar[tone="paused"]::chunk {{ background: {FAINT}; }}
QProgressBar[tone="chat"]::chunk {{ background: {WARN}; }}
QProgressBar[tone="fun"]::chunk {{ background: {DANGER}; }}
"""

# --- icons -----------------------------------------------------------------
# 24x24 stroke icons in the style of Lucide (ISC licence), stroke colour injected at render time.
_ICON_PATHS: dict[str, str] = {
    "play": '<polygon points="6 3 20 12 6 21 6 3"/>',
    "pause": '<rect x="14" y="4" width="4" height="16" rx="1"/><rect x="6" y="4" width="4" height="16" rx="1"/>',
    "check": '<path d="M20 6 9 17l-5-5"/>',
    "zap": '<path d="M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z"/>',
    "undo": '<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5a5.5 5.5 0 0 1-5.5 5.5H11"/>',
    "link": '<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/><path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>',
    "list-checks": '<path d="m3 17 2 2 4-4"/><path d="m3 7 2 2 4-4"/><path d="M13 6h8"/><path d="M13 12h8"/><path d="M13 18h8"/>',
    "list": '<path d="M3 12h.01"/><path d="M3 18h.01"/><path d="M3 6h.01"/><path d="M8 12h13"/><path d="M8 18h13"/><path d="M8 6h13"/>',
    "plus": '<path d="M5 12h14"/><path d="M12 5v14"/>',
    "smile": '<circle cx="12" cy="12" r="10"/><path d="M8 14s1.5 2 4 2 4-2 4-2"/><path d="M9 9h.01"/><path d="M15 9h.01"/>',
    "x": '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
    "arrow-up": '<path d="m5 12 7-7 7 7"/><path d="M12 19V5"/>',
    "arrow-down": '<path d="M12 5v14"/><path d="m19 12-7 7-7-7"/>',
    "to-top": '<path d="M5 3h14"/><path d="m18 13-6-6-6 6"/><path d="M12 7v14"/>',
    "inbox": '<polyline points="22 12 16 12 14 15 10 15 8 12 2 12"/><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/>',
    "pencil": '<path d="M21.17 6.81a1 1 0 0 0-3.99-3.99L3.84 16.17a2 2 0 0 0-.5.83l-1.32 4.35a.5.5 0 0 0 .62.62l4.35-1.32a2 2 0 0 0 .83-.5z"/>',
    "trash": '<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>',
    "clock": '<circle cx="12" cy="12" r="10"/><polyline points="12 6 12 12 16 14"/>',
    "copy": '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
    "download": '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><path d="M12 15V3"/>',
    "notes": '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/><path d="M16 13H8"/><path d="M16 17H8"/><path d="M10 9H8"/>',
    "loader": '<path d="M21 12a9 9 0 1 1-6.22-8.56"/>',
    "alert": '<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
    "more": '<circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/>',
    "sort": '<path d="m3 16 4 4 4-4"/><path d="M7 20V4"/><path d="M11 4h10"/><path d="M11 8h7"/><path d="M11 12h4"/>',
    "anchor": '<path d="M12 22V8"/><path d="M5 12H2a10 10 0 0 0 20 0h-3"/><circle cx="12" cy="5" r="3"/>',
    "search": '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
    "external": '<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>',
    "eye-off": '<path d="M10.73 5.08A10.74 10.74 0 0 1 21.94 12a10.75 10.75 0 0 1-1.44 2.49"/><path d="M14.08 14.16a3 3 0 0 1-4.24-4.24"/><path d="M17.48 17.5a10.75 10.75 0 0 1-15.42-5.15 1 1 0 0 1 0-.7 10.75 10.75 0 0 1 4.45-5.14"/><path d="m2 2 20 20"/>',
    "arrow-right": '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>',
    "square": '<rect width="18" height="18" x="3" y="3" rx="2"/>',
    "square-check": '<rect width="18" height="18" x="3" y="3" rx="2"/><path d="m9 12 2 2 4-4"/>',
    "corner": '<path d="M4 4v7a4 4 0 0 0 4 4h12"/><path d="m15 10 5 5-5 5"/>',
    "move": '<path d="M12 2v20"/><path d="m15 19-3 3-3-3"/><path d="m19 9 3 3-3 3"/><path d="M2 12h20"/><path d="m5 9-3 3 3 3"/><path d="m9 5 3-3 3 3"/>',
}


def _svg(name: str, color: str, stroke: float) -> bytes:
    body = _ICON_PATHS.get(name, "")
    fill = color if name in ("play",) else "none"
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" '
        f'fill="{fill}" stroke="{color}" stroke-width="{stroke}" stroke-linecap="round" '
        f'stroke-linejoin="round">{body}</svg>'
    ).encode("utf-8")


@lru_cache(maxsize=256)
def icon(name: str, color: str = MUTED, size: int = 16, stroke: float = 1.5) -> QIcon:
    ratio = 2.0
    app = QGuiApplication.instance()
    if app is not None:
        ratio = max(ratio, app.devicePixelRatio())
    px = int(size * ratio)
    pixmap = QPixmap(px, px)
    pixmap.fill(Qt.transparent)
    renderer = QSvgRenderer(QByteArray(_svg(name, color, stroke)))
    painter = QPainter(pixmap)
    painter.setRenderHint(QPainter.Antialiasing)
    renderer.render(painter, QRectF(0, 0, px, px))
    painter.end()
    pixmap.setDevicePixelRatio(ratio)
    return QIcon(pixmap)


def stylesheet() -> str:
    """STYLESHEET plus indicator images (QSS needs real files for `image:`)."""
    import tempfile
    from pathlib import Path

    folder = Path(tempfile.gettempdir()) / "focus-anchor-assets"
    folder.mkdir(parents=True, exist_ok=True)
    check = folder / "check-v2.png"
    if not check.exists():
        icon("check", BG, 14, 2.5).pixmap(28, 28).save(str(check))
    url = check.as_posix()
    return STYLESHEET + f"""
QCheckBox::indicator:checked {{ image: url("{url}"); }}
"""


def app_icon() -> QIcon:
    """Rounded accent tile with an anchor glyph, used for windows and the tray."""
    result = QIcon()
    for size in (16, 24, 32, 48, 64, 128, 256):
        pixmap = QPixmap(size, size)
        pixmap.fill(Qt.transparent)
        painter = QPainter(pixmap)
        painter.setRenderHint(QPainter.Antialiasing)
        painter.setPen(Qt.NoPen)
        painter.setBrush(QColor(ACCENT))
        radius = size * 0.24
        painter.drawRoundedRect(QRectF(0, 0, size, size), radius, radius)
        pad = size * 0.18
        renderer = QSvgRenderer(QByteArray(_svg("anchor", ACCENT_INK, 2.4)))
        renderer.render(painter, QRectF(pad, pad, size - 2 * pad, size - 2 * pad))
        painter.end()
        result.addPixmap(pixmap)
    return result
