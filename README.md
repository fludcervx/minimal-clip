# Minimal Clip
### Replay recorder by Fludworks

Save the moment without leaving your game. Minimal Clip keeps a rolling replay buffer and saves clips or full recordings as local MP4 files.

**[Download for Windows x64](https://github.com/fludcervx/minimal-clip/releases/latest/download/Minimal-Clip-Windows-x64.zip)** · [All releases](https://github.com/fludcervx/minimal-clip/releases)

## Get started

1. Download the ZIP and extract it to a folder.
2. Open **minimal-clip.exe**.
3. Click the **video source card**, pick a window/app card or a screen, then **Use source → Apply**.
4. Choose how much history to keep and how much to save. Press **Save clip** when something happens.

Clips go to **Videos → Minimal Clip** by default. Change the folder in Settings. Closing the window keeps the recorder in the tray; **Exit app** quits completely.

## Features

- Independent replay-buffer and saved-clip durations.
- A searchable visual window/app chooser with live previews, plus separate numbered screen cards. Optional app following handles changing window titles. The Windows selection outline stays enabled.
- Audio that follows your chosen app, searchable extra-app cards, mute/level controls and an optional microphone. Device choices stay on a separate page.
- Saved app profiles and optional priority-based automatic selection.
- Local thumbnail library with playback and Open folder.
- Tray controls, keyboard shortcuts and full-session recording.
- Save available replay before applying source/format changes. Capture restarts in the background; unavailable saved apps wait quietly.
- Fludworks palettes, adjustable tinted glass and custom accent colors.

No account, subscription, telemetry or game injection. No Python or FFmpeg installation required.

## Before you record

Window capture never silently switches to the desktop. A minimized window or an app that stops rendering in the background can still interrupt capture. Browser audio may include other windows sharing its process.

This is an unsigned early release. Windows may show an unknown-publisher warning. There is no automatic updater yet. See [validation and known limits](VALIDATION.md).

## Build and contribute

Requires Windows x64, stable Rust (MSVC), Visual Studio C++ Build Tools and a Windows SDK.

```powershell
cargo test --release --locked
cargo build --release --locked
```

The executable is in `target/release`. See [contributing](CONTRIBUTING.md), [capture contracts](docs/operations-contract.md), [palettes](docs/fludworks-palettes.md) and [security reporting](SECURITY.md).

## License and credits

MIT licensed. You can use, modify, share and sell it while preserving the required notices.

Built on [Bufferless by veyzyn](https://github.com/veyzyn/bufferless). Original copyrights and dependency notices are retained in [credits](CREDITS.md), [LICENSE](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md).
