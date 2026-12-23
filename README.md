# Focus Anchor

Focus Anchor is a desktop task list and focus timer. Keep today's work in a small panel, capture interruptions, and see when a BB, Codex, or Claude session needs your input. The Linux app uses GTK 3 and the Windows app uses Tauri.

## Install

### Linux

For a published release, download `install-release.sh` from [GitHub Releases](https://github.com/siluthfi/focus-anchor/releases). On Debian or Ubuntu, install GTK 3 and the WebP loader, then run the installer:

```sh
sudo apt install libgtk-3-0 webp-pixbuf-loader
bash install-release.sh
focus-anchor
```

The x86_64 installer verifies the download checksum and installs to `~/.local` by default. It doesn't require Rust. Set `FOCUS_ANCHOR_VERSION` to install a specific tag or `FOCUS_ANCHOR_REPO` to use a fork. If there is no published bundle, use the source build below.

### Windows

On Windows 10 or 11 x86_64 with WebView2, run `focus-anchor-windows-x86_64-setup.exe` from [GitHub Releases](https://github.com/siluthfi/focus-anchor/releases). You can also run `.\install.ps1` from PowerShell to fetch the latest installer or pass `-Installer <path>` to use a local copy.

## Daily use

- **Tasks.** Use **+** to add a task. On Linux, Enter saves it and opens its note. Switch between Today, Inbox, and All, or drag a task to reorder it. Open the full task manager for the calendar, subtasks, linked threads, and completion notes.
- **Notes.** Paste text or an image with Ctrl+V. Click a thumbnail to open it or use **Remove** to delete it. Tasks can hold up to six PNG, JPEG, or WebP images of 10 MB each. Images are stored in SQLite and included in database backups.
- **Focus.** Choose **Focus timer** in **Settings → Mode**. Use **Sela** to park the active task during an interruption. The distraction guard uses window titles, with configurable keywords and grace periods. On Wayland, title detection and returning to a window depend on the app's desktop accessibility support.
- **Activity.** Open **Activity** to see agent sessions that are working, waiting for input, or finished. **All activity** opens the searchable history. **Settings → Animate working indicator** controls motion.
- **Panel.** Drag the header to move it. On Linux, Ctrl+M minimizes or restores it. Enable **Open Anchor at login** in Settings to start it when you sign in.

On Linux, Ctrl+N adds a task, Ctrl+2 opens Activity, and Ctrl+3 opens Calendar. The `achor` command also launches Focus Anchor.

```sh
focus-anchor --capture       # Add a task
focus-anchor --queue         # Open the task manager
focus-anchor --sela          # Record an interruption
focus-anchor --agents        # Open agent activity
focus-anchor --export week   # Print completed tasks in Markdown
```

## Connect agent activity

- **BB** — install [`bb-plugin-focus-anchor`](bb-plugin-focus-anchor/) on your BB server. Configure `hostName` and `statePath` so the plugin writes a snapshot the desktop can read. The default cache is `~/.cache/focus-anchor-bb.json`. Set `FOCUS_ANCHOR_BB_STATE` to use another path. Opening a thread requires a local `bb` CLI connected to the same server.
- **Codex** — local session logs are read automatically. Activity shows recent lifecycle events and summaries.
- **Claude** — enable **Claude hooks** in Settings or run `focus-anchor --setup-claude-hooks`. The command backs up your settings before adding status hooks. Existing compatible `~/.claude-pet/events.jsonl` logs also work.

## Build from source

On Debian or Ubuntu, install the GTK development libraries and use Rust 1.88 or later:

```sh
sudo apt install build-essential pkg-config libgtk-3-dev webp-pixbuf-loader
git clone https://github.com/siluthfi/focus-anchor.git
cd focus-anchor
./install.sh
```

The native Linux app is in [`src/`](src/). The Tauri app lives in [`app/`](app/) and both use the [shared Rust core](app/src-tauri/core/).

```sh
cargo fmt --check
cargo test --locked -j 1
cargo clippy --locked --all-targets -- -D warnings
node tests/test_bridge_summary.mjs
```

To run the GTK UI checks, install `xvfb` and build the release binary:

```sh
cargo build --locked --release -j 1
xvfb-run -a target/release/focus-anchor --self-test-ui /tmp/focus-anchor-ui
```

The UI checks use an isolated profile and write a JSON report and screenshots to the output directory. GitHub Actions builds the Linux bundle and Windows installer. Version tags publish the release assets.

## License

[MIT](LICENSE)
