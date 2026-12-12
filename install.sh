#!/usr/bin/env bash
# Install Focus Anchor on Linux: private venv with PySide6, CLI symlink and desktop launcher.
set -euo pipefail

APP_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/focus-anchor"
VENV="$DATA_DIR/venv"
PYTHON="${PYTHON:-python3}"

"$PYTHON" -c 'import sys; sys.exit(0 if sys.version_info >= (3, 10) else 1)' \
  || { echo "Python 3.10+ is required" >&2; exit 1; }

mkdir -p "$DATA_DIR" "$HOME/.local/bin" "$HOME/.local/share/applications"
if [[ ! -x "$VENV/bin/python" ]]; then
  "$PYTHON" -m venv "$VENV" || { echo "Install python3-venv first (sudo apt install python3-venv)" >&2; exit 1; }
fi
"$VENV/bin/python" -m pip install --quiet --upgrade pip
if [[ "${1:-}" == "--dev" ]]; then
  "$VENV/bin/python" -m pip install --quiet -e "$APP_DIR"
else
  "$VENV/bin/python" -m pip install --quiet --upgrade "$APP_DIR"
fi

ln -sf "$VENV/bin/focus-anchor" "$HOME/.local/bin/focus-anchor"
"$VENV/bin/python" "$APP_DIR/scripts/make_icon.py" "$DATA_DIR/focus-anchor.png" >/dev/null 2>&1 || true
chmod +x "$APP_DIR/focus-anchor" "$APP_DIR/scripts/setup-shortcut.sh"

cat > "$HOME/.local/share/applications/focus-anchor.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Focus Anchor
Comment=Single-task HUD, interrupt stack and detour guard
Exec=$HOME/.local/bin/focus-anchor
Icon=$DATA_DIR/focus-anchor.png
Terminal=false
Categories=Utility;Office;
StartupNotify=false
StartupWMClass=focus-anchor
DESKTOP

update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
echo "Installed: $HOME/.local/bin/focus-anchor"
echo "Run: focus-anchor &"
echo "Optional GNOME shortcut (Super+Shift+T): $APP_DIR/scripts/setup-shortcut.sh"
