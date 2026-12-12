# Focus Anchor

Lightweight Linux desktop focus & task companion (**Python 3 + GTK 3 + SQLite + X11**) built for developers juggling major multi-session work and frequent small support tasks.

## Features

- **Always-on-Top Mini HUD (1 Screen = 1 Task)** — displays active task `#1`, optional next-step / first open subtask, 25-minute timebox, and 1-click actions (`Start/Pause`, `Done`, `Sela`, `Return to Work`, `Subtasks`, `Linked BB Threads`, `Queue`, `Quick Capture`).
- **Strict Daily Queue + Visual WIP Limit** — `#1..#N` active context slots (default `3`, configurable in Settings) separated from waiting today tasks, plus an `Inbox` tab.
- **Sela (Context Stack)** — park the current task when an urgent support request interrupts; completing the interruption automatically restores the previous task and its work window.
- **Descriptions, Subtasks & Done Notes** — optional multi-line descriptions, per-task subtask checklists, and optional post-completion notes (**Problem / Solution / Action**) editable anytime in the `Selesai` tab.
- **Weekly Markdown Export** — review completed tasks by week/day/all, copy as Markdown, export `.md`, or run `focus-anchor --week`.
- **X11 Detour Guard & Auto-Return** — remembers your last work window; gives a configurable grace period for chat apps (default 2m) and a fast nudge for entertainment sites (default 20s). *(Requires X11 / Ubuntu on Xorg for window inspection & always-on-top.)*
- **Desktop Companion Pet + Optional BB Integration** — loads local Codex v1/v2 spritesheets from `~/.codex/pets/` and pairs with the optional `bb-plugin-focus-anchor/` bridge plugin to show live BB thread cards underneath the pet and jump straight to threads on click.

## Requirements

- Linux desktop (**X11 / Xorg** recommended for Always-on-Top and window watcher)
- Python 3.10+, GTK 3 (`python3-gi`, `gir1.2-gtk-3.0`), `xprop`

## Quick Install

```bash
git clone https://github.com/siluthfi/focus-anchor.git
cd focus-anchor
./install.sh
```

Run:

```bash
focus-anchor            # Launch Mini HUD + Companion Pet
focus-anchor --capture  # Instant quick-capture popup
focus-anchor --sela     # Urgent interruption popup
focus-anchor --queue    # Open Queue / Inbox / Selesai / Settings
focus-anchor --week     # Print this week's completed tasks in Markdown
focus-anchor --status   # Print current #1 task
```

Optional GNOME global shortcut (`Super+Shift+T`):

```bash
./scripts/setup-shortcut.sh
```

## Optional: BB Thread Bridge (`bb-plugin-focus-anchor`)

1. Install `./bb-plugin-focus-anchor` on your BB server (`bb plugin install <path>`), setting `FOCUS_ANCHOR_HOST_NAME` and `FOCUS_ANCHOR_STATE_PATH` if the server is remote.
2. To enable 1-click jumping directly to a thread, save your plugin token (`bb plugin token focus-anchor`) into `~/.config/focus-anchor/bb-open.json` (`chmod 600`):

```json
{
  "token": "<your-plugin-token>",
  "sshHost": "<optional-ssh-alias-if-remote>"
}
```

## Install from a release

Linux x86_64 releases include a prebuilt optional pet; Rust is only needed when
building from source. Install the GTK/Python requirements above, then download
`install-release.sh` from the release assets and run:

```bash
bash install-release.sh --with-rust-pet
```

Omit `--with-rust-pet` for the existing Python app only. The downloader checks
`SHA256SUMS`, installs into a separate release directory, and keeps older versions
for rollback. Set `FOCUS_ANCHOR_VERSION=vX.Y.Z` to choose a release. Nothing is
published until a maintainer pushes a version tag after merging this workflow.

## Optional Rust pet

`achor` is a small, always-on-top Rust companion that reuses the existing BB bridge
and task manager. It supports a built-in pet, custom images, and optional Codex
sprites. The default Python app and installer are unchanged. See
[`rust-pet/README.md`](rust-pet/README.md) for installation. Start Focus Anchor with
`--no-pet` when using the external companion to avoid showing two pets.

The bridge target can also be configured in BB plugin settings (`hostName` and
`statePath`); existing environment variables remain the defaults. Completion
events publish an optional short `lastAction` summary for pet cards.

## Tests

```bash
python3 -m unittest discover -s tests -v
```

## Release workflow

PRs run Python/BB/Rust checks and build a downloadable Linux x86_64 artifact.
Pushing a `v*` tag runs the same checks, then publishes the package, checksums,
and installer as GitHub release assets. Publishing is restricted to tag pushes;
PR checks have read-only permissions. Builds target Ubuntu 22.04 (glibc 2.35+).

## License

MIT
