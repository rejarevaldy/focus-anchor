#!/usr/bin/env bash
# Optional companion; does not alter the default Focus Anchor installation.
set -euo pipefail
PET_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_DIR="$(cd "$PET_DIR/.." && pwd)"
binary_path="$PET_DIR/bin/achor"
if [[ ! -x "$binary_path" ]]; then
  "${CARGO:-cargo}" build --locked --manifest-path "$PET_DIR/Cargo.toml" --release -j 1
  binary_path="$PET_DIR/target/release/achor"
fi
mkdir -p "$HOME/.local/bin" "$HOME/.local/lib/focus-anchor" "$HOME/.local/share/applications"
install -m 755 "$binary_path" "$HOME/.local/lib/focus-anchor/achor.new"
mv "$HOME/.local/lib/focus-anchor/achor.new" "$HOME/.local/lib/focus-anchor/achor"
# shlex quotes paths safely, including home/repository names containing spaces.
python3 - "$APP_DIR" <<'PY'
import os, pathlib, shlex, sys
home = pathlib.Path.home()
launcher = home / '.local/bin/achor'
launcher.write_text('#!/bin/sh\nexport GDK_BACKEND=x11\nexport FOCUS_ANCHOR_ROOT=' + shlex.quote(sys.argv[1]) + '\nexec ' + shlex.quote(str(home / '.local/lib/focus-anchor/achor')) + ' "$@"\n')
launcher.chmod(0o755)
command = str(launcher).replace('\\', '\\\\').replace('"', '\\"').replace('`', '\\`').replace('$', '\\$').replace('%', '%%')
(home / '.local/share/applications/achor.desktop').write_text('[Desktop Entry]\nType=Application\nName=achor\nComment=Focus Anchor desktop pet\nExec="' + command + '"\nIcon=face-smile\nTerminal=false\nCategories=Utility;\nStartupNotify=false\n')
PY
printf 'Installed achor. Open it from the application menu.\n'
