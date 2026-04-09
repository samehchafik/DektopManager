# DeskManager

A lightweight virtual desktop indicator for macOS built with Tauri 2. Displays the current desktop name in a small floating window that stays on top of all spaces.

## Features

- **Desktop indicator** -- Shows the current virtual desktop number or custom name in a minimal floating window
- **Custom naming** -- Long-press on the desktop name to rename it (e.g. "Work", "Music", "Code")
- **Navigation arrows** -- Switch between desktops using left/right arrows directly from the widget
- **Auto-hide** -- The window fades out after 3 seconds of inactivity, reappears on desktop switch
- **System tray** -- Lives in the menu bar with Show/Quit options; left-click toggles visibility
- **Global shortcut** -- `Cmd+Ctrl+B` to summon the window from anywhere
- **Draggable** -- Click and drag to reposition the window anywhere on screen
- **Always on top** -- Floats above all windows, visible on every desktop
- **No dock icon** -- Runs as a background accessory, no presence in the Dock or Cmd+Tab
- **Persistent config** -- Desktop names are saved in `~/Library/Application Support/com.sameh.deskmanager/config.json`
- **Smart cleanup** -- When a desktop is removed, orphaned name entries are cleaned up automatically
- **Code signed** -- Signed with Developer ID for distribution outside the App Store

## Requirements

- macOS 10.15+
- Rust toolchain
- Tauri CLI (`cargo install tauri-cli`)

## Build

```bash
cd src-tauri
cargo tauri build
```

The built app is in `src-tauri/target/release/bundle/macos/DeskManager.app`.

## Development

```bash
cd src-tauri
cargo tauri dev
```

## Architecture

- **Frontend**: Pure HTML/CSS/JS in `dist/` -- no bundler, no npm
- **Backend**: Rust with Tauri 2, using private macOS CoreGraphics APIs (`CGSMainConnectionID`, `CGSGetActiveSpace`, `CGSCopyManagedDisplaySpaces`) to detect virtual desktops
- **Config**: JSON file mapping Space IDs to custom names, with automatic orphan cleanup
- **Navigation**: Desktop switching via `osascript` simulating `Ctrl+Arrow` key events

## License

MIT
