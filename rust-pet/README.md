# achor (optional Rust pet)

A small, transparent desktop pet for Focus Anchor. Drag to move; right-click for
pet/size controls and the existing Queue/Capture/Sela actions. Click the pet to
show compact BB thread cards with status and the latest completion summary.
The default pet is drawn locally; no Codex assets or network access are required.
Choose an image from the Pet menu, or use an installed Codex v1/v2 spritesheet.

The Python app remains the task manager. This companion reads the existing
`focus-anchor-bb.json` bridge file; it adds no server, database, or BB plugin.
The bridge is a last-published snapshot, not proof that BB is currently connected.
Summaries appear after the updated bridge receives a completion event; older
thread entries remain usable without a summary.

## Release install

A release bundle includes `rust-pet/bin/achor`; its installer uses that binary
without Cargo. Run the release downloader with `--with-rust-pet`.

## Build and install

Linux, Rust 1.88+, and GTK 3 development libraries are required. On Debian/Ubuntu,
GTK's linker libraries are provided by `libgtk-3-dev`.

```sh
./rust-pet/install.sh
achor
```

The normal `./install.sh` and `focus-anchor` behavior are unchanged. To use achor
instead of the Python pet, start Focus Anchor with `focus-anchor --no-pet`.
This startup flag does not change saved pet preferences or affect an already
running Python instance; hide its pet first if both are running.

The launcher uses X11/XWayland to request always-on-top and all-workspace hints.
Window managers may handle these hints differently; exclusive fullscreen is not
guaranteed. No autostart entry is created. Quit from the pet's menu.

## Files and controls

- Size starts at 72 logical pixels; the menu offers 56/72/96. Position, image,
  and animation preferences are stored in `$XDG_CONFIG_HOME/focus-anchor/achor.json`
  (default `~/.config/focus-anchor/achor.json`). Existing task data is untouched.
- A built-in Cat works without image files. Custom images are referenced in place,
  not copied or uploaded. Keep the selected file available. Other image formats
  supported by GdkPixbuf are displayed as a static frame; Codex atlases animate.
- Codex assets are discovered under `$CODEX_HOME/pets` (default `~/.codex/pets`).
- BB uses `$FOCUS_ANCHOR_BB_STATE`, or `$XDG_CACHE_HOME/focus-anchor-bb.json`.
  Missing/invalid bridge files leave the pet usable and show an unavailable status.
- Queue/Capture/Sela reuse the checkout's `focus-anchor --no-pet` through
  `FOCUS_ANCHOR_ROOT`. BB thread clicks require `bb` on PATH.

## Checks

```sh
cargo test --manifest-path rust-pet/Cargo.toml
cargo clippy --manifest-path rust-pet/Cargo.toml --all-targets -- -D warnings
```
