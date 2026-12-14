# Focus Anchor / achor

Lightweight Linux task companion, written in Rust with GTK 3 and SQLite. Keeps the
Focus Anchor task workflow, with a compact floating HUD, optional imported pet, and
BB, Codex, and Claude activity cards.

The native Linux interface follows the upstream slate palette and
compact task hierarchy. The floating controls share one window with the pet;
secondary task actions live in menus instead of an always-visible toolbar.
Reference palette: [upstream main GTK styles](https://github.com/siluthfi/focus-anchor/blob/main/focus_anchor/styles.py).
Reference interaction: [Pets controls](https://learn.chatgpt.com/docs/pets).

## Task management

The companion has two modes, selected in **Settings → Companion mode**:

- **Focus timer** shows the active task, next step, and Start/Pause controls.
- **Task list** shows today's tasks with **Done** and edit actions aligned on the right, with no timer or Start focus controls. Switching to this mode pauses the timer and focus reminders.

In Task list mode, choose **More → Mark in progress** on the task to pin its name
above Anchor. This marker stays visible when the list is collapsed, without a
timer or mode switch. Complete the task or use **Clear in progress** to remove it.

Task actions include subtasks, moving to Inbox, and deleting with confirmation. Start/Pause and interruption actions appear only in Focus mode. Capture does not choose the companion mode.

In Task list mode, **Tasks** expands/collapses up to three compact rows; **All tasks** opens the full manager. With a pet enabled, controls start hidden: click the pet to show or hide the shortcut toolbar. Active agent status stays visible in one compact line even when the toolbar and lists are closed. The avatar sits beside the status and controls inside the same header, with no empty row above. Controls and opened trays share one panel; opening Activity replaces the summary instead of repeating it. Without a pet, the regular compact panel remains. The default avatar size is 48 pixels and the default panel width is 340 pixels. Adjust **Panel width** in Settings from 280 to 440 pixels; **Show pet** and **Pet size** are independent settings.

The current date stays visible. **Tasks** opens your task list; **Activity** opens
BB, Codex, and Claude threads. These are separate lists. Use **+** to add a task
or Calendar in Tasks/More to browse scheduled work. Drag the pet, its toolbar grip, or the full Anchor header to move the companion, including when no pet is enabled. The position is saved across restarts.

Keyboard shortcuts work while Anchor is focused: Ctrl+N for Add task, Ctrl+1 for Tasks, Ctrl+2 for Activity, Ctrl+3 for Calendar, Ctrl+, for Settings, and Escape to close/collapse. They are also listed in Settings.

New tasks need only a title. Task type, queue, and scheduled date have persistent
labels; next step, due time, and notes are under **More details**. Future tasks
are saved in Inbox and appear on the calendar. Completed tasks appear on their
completion date.

- Always-on-top task HUD, next step, Start/Pause timer, and quick capture.
- Today, Inbox, and completed tasks; focus, reorder, edit, and move tasks.
- Sela interruptions restore the previous task when the interruption is done.
- Descriptions, subtasks, completion notes, and Markdown exports (today/week/all).
- Link BB threads to tasks and open them using the local `bb` CLI.
- Configurable WIP limit and X11 detour guard with Return to Work.

The existing SQLite database stays at `~/.local/share/focus-anchor/data.db`.
Legacy schemas are backed up beside the database before adding missing columns.
No Python interpreter or Python modules are used by the application.

## Install a release

Linux x86_64 with GTK 3 and Windows 10/11 x86_64 (WebView2) are supported. On Debian/Ubuntu, install the runtime with
`sudo apt install libgtk-3-0 webp-pixbuf-loader`. X11 is recommended; XWayland can display the windows,
but inspecting and activating native Wayland windows is compositor dependent.

Download `install-release.sh` from a published GitHub release, then run:

```sh
bash install-release.sh
```

The downloader verifies SHA256SUMS and retains downloaded release directories.
Rust is not required. Set `FOCUS_ANCHOR_VERSION=vX.Y.Z` to select a version or
`FOCUS_ANCHOR_REPO=owner/focus-anchor` to use a fork. Release assets become available
when a maintainer publishes a `v*` tag with the workflow enabled.

Both `focus-anchor` and `achor` start the same native application.

```sh
focus-anchor                 # HUD and companion controls
focus-anchor --queue         # Today / Inbox / Done / Activity / Calendar / Settings
focus-anchor --capture       # Quick capture
focus-anchor --sela          # Urgent interruption
focus-anchor --pets          # Import or select a pet
focus-anchor --agents        # Agent sessions
focus-anchor --calendar      # Tasks by date
focus-anchor --no-pet        # Task manager only
focus-anchor --status        # Current task
focus-anchor --week          # Completed tasks this week
focus-anchor --export today  # Markdown: today, week, or all
```

## Task images

Use **Add image** in New task or Edit task, or paste a screenshot with **Ctrl+V** while the editor is focused. PNG, JPEG, and WebP are supported, up to six images of 10 MB each. Click a thumbnail to view it and use Remove to discard it. Images are saved with the task; Cancel leaves the saved attachments unchanged. Images stay in the SQLite database and its backups, without external file paths to maintain.

## Pets

Pets are optional. Turn **Show pet** off in Settings to keep the compact task
controls without an avatar; enabling it again restores the selected package.
Static or hidden pets use a one-second UI tick on Linux; animated packs retain the faster animation tick. Collapsed Activity trays create no hidden rows.
The default avatar size is 48 pixels. The floating panel remains usable without
importing or selecting any pet.

The picker includes Default (the existing Anchor app icon), None (controls only), and local packages. Existing selections are preserved. Choose a local package
in Settings, or import a folder, `pet.json`, or ZIP. Import copies the manifest
and spritesheet into the local library, so the source folder can be moved later.

Supported local packages:

- Codex v1/v2: `displayName` (or `name`), `spritesheetPath`, and
  `spriteVersionNumber`; 8×9 or 8×11 spritesheet grids.
- [Claude Pet](https://github.com/daghlny/claude-pet): `name`, `slug`,
  `spritesheet`, and optional `grid`; the 9×8 Claude layout is normalized into
  the same animation states. Claude tools using the Codex format work too.

Pet animations follow live task and agent activity: idle, working, waiting for
input, reviewing, failed, and a brief completion reaction. Pausing a timer does
not count as completion. The pet greets on startup and uses left/right movement
poses while being dragged. Both desktops share the Rust state rules; frames are
cached, and a missing pose falls back to visible idle frames. A static package
such as the Anchor logo remains static. Row meanings and timing follow the
[Codex animation contract](https://github.com/openai/skills/blob/main/skills/.curated/hatch-pet/references/animation-rows.md).

PNG and WebP spritesheets are supported. Other formats such as Shimeji packs
are not handled by this importer.

The chooser discovers packages in `~/.codex/pets`, `~/.claude-pet/pets`,
`~/.codepet/pets`, and `~/.claude/pets`, plus the imported library.
`CODEX_HOME` and `CLAUDE_PET_HOME` override the corresponding directories.
Transparent frames are skipped, decoded frames are cached, and unchanged cards
are retained to avoid blank-frame and refresh flicker.

```sh
achor --list-pets
achor --import-pet /path/to/pet.zip
```

## Agent activity

The companion starts with its thread tray collapsed. A compact Working / Needs input summary remains visible while agents are active. Click the summary or Activity to open up to three active agent rows with provider
icons, state, and the latest public action. Click again to collapse, or choose
View all for the searchable Activity tab. Hovering does not open or resize it.
Live work takes priority over historical errors in the shared pet animation state. Labels and controls in the native Linux app use English.

- **BB:** install `bb-plugin-focus-anchor` on the BB server. Configure its
  `hostName` and `statePath` settings to write the desktop cache (default
  `~/.cache/focus-anchor-bb.json`). `FOCUS_ANCHOR_BB_STATE` overrides the reader.
  The optional bridge uses TypeScript because it runs in BB's plugin SDK.
- **Codex:** reads bounded tails of recent local session logs. Only public
  lifecycle events and summaries are shown. Sessions with stale activity are
  marked unknown instead of assumed to be running.
- **Claude:** use Settings → Claude hooks, or run
  `focus-anchor --setup-claude-hooks`. This explicitly adds status hooks while
  preserving existing Claude settings and saves a backup first. Compatible
  `~/.claude-pet/events.jsonl` logs are also read. Hooks record only bounded public
  event fields, not tool inputs or responses.

BB thread opening requires a working local `bb` CLI connected to the relevant
project/server. A stale or temporarily incomplete bridge snapshot is retained
with an unknown status after its heartbeat expires.

## Windows

The upstream Rust/Tauri application from PR #2 in `app/` is retained. Its companion uses the same package parser and session readers as Linux, with the same on-demand activity tray and preview picker. Download `focus-anchor-windows-x86_64-setup.exe` from GitHub Releases, or use `install.ps1` to download and launch
the latest published Windows installer. `-Installer PATH` uses a local installer.
The legacy Python/Qt implementation and Python installer have been removed.
The Linux native GTK app and Windows Tauri app share the existing database schema;
their desktop UI implementations remain separate.

## Build and check

Requires Rust 1.88+, a C compiler, pkg-config, and GTK 3 development libraries.
SQLite is bundled into the binary.

```sh
sudo apt install build-essential pkg-config libgtk-3-dev webp-pixbuf-loader xvfb
cargo build --locked --release -j 1
./install.sh
cargo fmt --check
cargo test --locked -j 1
cargo clippy --locked --all-targets -- -D warnings
node tests/test_bridge_summary.mjs
xvfb-run -a target/release/focus-anchor --self-test-ui /tmp/focus-anchor-ui
scripts/package-release.sh
bash tests/release.sh
```

The UI check uses an isolated database/configuration and generated test sprites;
it does not select a pet or modify tasks in your normal profile. It saves a JSON
report and screenshots. The CI runs the checks, builds a Linux x86_64 bundle,
and publishes checksummed assets only on `v*` tags.
