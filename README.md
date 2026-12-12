# Focus Anchor

Lightweight desktop focus & task companion for **Windows and Linux** (**Python 3 + Qt/PySide6 + SQLite**), built for developers juggling major multi-session work and frequent small support tasks.

## Features

- **Always-on-Top Mini HUD (1 Screen = 1 Task)** — active task `#1`, its next step or first open subtask, a timebox with a progress line, and one-click actions (`Start/Pause`, `Done`, `Interrupt`, `Back to work`, linked BB threads, subtasks, queue, quick capture, pet). Drag it anywhere (position is remembered); double-click to collapse it to a single line.
- **Strict Daily Queue + Visual WIP Limit** — `#1..#N` active context slots (default `3`, configurable) separated from waiting tasks, plus an `Inbox` tab.
- **Interrupt / “Sela” (Context Stack)** — park the current task when an urgent support request arrives; completing the interruption automatically restores the previous task and its work window.
- **Descriptions, Subtasks & Done Notes** — multi-line descriptions, per-task checklists, and optional post-completion notes (**Problem / Solution / Action**) editable anytime in the `Done` tab.
- **Weekly Markdown Export** — review completed tasks by week/day/all, copy as Markdown, export `.md`, or run `focus-anchor --week`.
- **Detour Guard & Auto-Return** — remembers your last work window; gives a configurable grace period for chat apps (default 2m) and a fast nudge for distraction sites (default 20s). Works on **Windows** (Win32) and **Linux X11**.
- **Desktop Companion Pet + Optional BB Integration** — loads local Codex v1/v2 spritesheets from `~/.codex/pets/` and pairs with the optional `bb-plugin-focus-anchor/` bridge plugin to show live BB thread cards under the pet and jump straight to threads on click.
- **English & Bahasa Indonesia** — follows the system language by default; switch anytime in Settings.
- **Windows extras** — tray icon, global shortcut (`Ctrl+Alt+T` capture, `Ctrl+Alt+Shift+T` interrupt; configurable), Start Menu entry and optional autostart.

## Requirements

- Python 3.10+
- Windows 10/11, or Linux with **X11 / Xorg** for the detour guard and always-on-top (`xprop` installed). On Wayland the HUD works but window inspection is unavailable.
- PySide6 (installed automatically by the installers below)

## Install — Windows (desktop app, recommended)

Download `Focus Anchor_<version>_x64-setup.exe` from the [Releases](https://github.com/siluthfi/focus-anchor/releases) page and run it. It installs per user (no admin), adds a Start Menu entry, and updates itself from GitHub Releases (**Settings → Check for updates**).

The desktop app (`app/`) is a **Tauri 2** build: a Rust core (`app/src-tauri/core`) with the same SQLite schema as the Python version, and a SolidJS UI rendered by the WebView2 runtime that ships with Windows 10/11. The installer is a few MB and needs no Python. Your existing `%LOCALAPPDATA%\focus-anchor\data.db` is picked up as is.

The same executable takes the CLI flags below (`focus-anchor.exe --status`, `--week`, `--capture`, …); a second launch forwards its flag to the running app.

> Builds are not code-signed yet, so Windows SmartScreen shows "unknown publisher" on first install: choose **More info → Run anyway**.

## Install — Windows (Python version)

```powershell
git clone https://github.com/siluthfi/focus-anchor.git
cd focus-anchor
powershell -ExecutionPolicy Bypass -File .\install.ps1            # add -Autostart to start at sign-in
```

This creates a private virtual environment in `%LOCALAPPDATA%\focus-anchor\venv`, a **Focus Anchor** Start Menu shortcut, and starts the app. Tasks live in `%LOCALAPPDATA%\focus-anchor\data.db`. Uninstall with `.\install.ps1 -Uninstall` (keeps your tasks).

## Install — Linux

```bash
git clone https://github.com/siluthfi/focus-anchor.git
cd focus-anchor
./install.sh                  # needs python3-venv
./scripts/setup-shortcut.sh   # optional GNOME shortcut: Super+Shift+T -> quick capture
```

Tasks live in `~/.local/share/focus-anchor/data.db` (unchanged from 0.1, so existing data carries over).

## Usage

```bash
focus-anchor            # Launch Mini HUD + Companion Pet (or bring the running one forward)
focus-anchor --capture  # Quick-capture popup
focus-anchor --sela     # Urgent interrupt popup
focus-anchor --queue    # Queue / Inbox / Done / Settings
focus-anchor --week     # Print this week's completed tasks in Markdown
focus-anchor --status   # Print current #1 task
focus-anchor --quit     # Quit the running instance
```

On Windows the CLI is `%LOCALAPPDATA%\focus-anchor\venv\Scripts\focus-anchor.exe`. A second launch never starts a second copy: commands are forwarded to the running instance (Unix socket on Linux, named pipe on Windows).

### Keyboard

| Where | Keys |
| --- | --- |
| Quick capture | `Enter` save · `Shift+Enter` save as interrupt · `Ctrl+Enter` inside the description · `Esc` cancel |
| Timebox finished | `Enter` continue +15 min |
| Detour overlay | `Esc` +2 min |
| Queue window | `Esc` / `Ctrl+W` close |

## Optional: BB Thread Bridge (`bb-plugin-focus-anchor`)

1. Install `./bb-plugin-focus-anchor` on your BB server (`bb plugin install <path>`). If the server is remote, set `FOCUS_ANCHOR_HOST_NAME` (the machine running Focus Anchor) and `FOCUS_ANCHOR_STATE_PATH` (e.g. `/home/you/.cache/focus-anchor-bb.json` or `C:/Users/you/.cache/focus-anchor-bb.json`).
2. To enable 1-click jumping to a thread, save your plugin token (`bb plugin token focus-anchor`) into the config file — `~/.config/focus-anchor/bb-open.json` on Linux, `%APPDATA%\focus-anchor\bb-open.json` on Windows (keep it private):

```json
{
  "token": "<your-plugin-token>",
  "sshHost": "<optional-ssh-alias-if-the-bb-server-is-remote>",
  "baseUrl": "<optional: BB server URL if reachable directly>"
}
```

## Development

### Desktop app (Tauri)

```powershell
cd app
npm ci
npm run tauri dev       # needs Rust (rustup) and the MSVC Build Tools
npm run tauri build     # NSIS installer in app/src-tauri/target/release/bundle/nsis
cargo test --manifest-path src-tauri/core/Cargo.toml
```

`npm run dev` alone serves the UI in a browser with an in-memory mock backend: open `http://localhost:1420/#hud`, `#queue`, `#capture?sela=1`, `#overlay?category=chat` (add `&lang=id` for Indonesian). CI (`.github/workflows/desktop.yml`) runs the core tests on Windows and Linux and builds the installer; pushing a `v*` tag drafts a release with the installer and the signed update manifest.

### Python version

```bash
python -m pip install -e .            # or: ./install.sh --dev / .\install.ps1 -Dev
python -m unittest discover -s tests -v
python -m focus_anchor                # run from the checkout
```

Layout: `focus_anchor/db.py` (SQLite store), `guard.py` (detour state machine), `bb_monitor.py` (BB bridge), `i18n.py` (all UI strings, EN + ID), `winsys/` (Win32 and X11 window backends), `ipc.py` (single instance), `qt/` (PySide6 UI: HUD, queue, dialogs, pet, theme, tray, hotkeys).

## License

MIT
