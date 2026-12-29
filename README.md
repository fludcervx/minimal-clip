# Minimal Clip by Fludworks

A small, local Windows replay recorder. Keep recent footage, save the moment, or record a session to MP4.

**Version 0.5.0 · MIT · Windows x64 · native Rust/Win32**

Minimal Clip builds on [Bufferless by veyzyn](https://github.com/veyzyn/bufferless). Original copyright and licenses are retained. See [credits](CREDITS.md) and [third-party notices](THIRD_PARTY_NOTICES.md).

## What works

- Rolling replay history with an independently selected saved duration; save available partial history immediately.
- Screen, exact-window or program capture. The Windows capture outline stays enabled for selected windows. Window capture never silently falls back to the desktop.
- Audio follows the captured app by default. Optional system audio, microphone, extra app tracks and recording levels are configurable independently from playback volume.
- Local saved-app profiles for capture quality, durations and audio choices. Remember an app once; Use restores its choices into the settings draft.
- Optional automatic selection of approved saved apps, highest priority first. Manual source selection locks the source. Automatic selection never starts a stopped recorder or interrupts a recording/save.
- Tray, global shortcuts, normal recording, graceful Stop/Exit and bounded native capture recovery.
- Fludworks Paper, Ink, Burnished Copper, Deep Ink, Paper After Dark, Oxblood and Violet Glass, with visible palette choices, custom accent and adjustable tint. [Palette reference](docs/fludworks-palettes.md).
- Read-only Library shows local MP4 thumbnail cards, six per page, with Play, Refresh and Open folder. Scans run in the background; up to 100 files are shown from a bounded scan. Files stay in the chosen output folder. Windows generates thumbnails in bounded background workers; unsupported or corrupt media gets a labelled fallback.
- Visible capture/audio mode choices and independent Save last / Replay buffer sliders reduce menu hunting. Changes remain drafts until Apply; Save clip uses the displayed saved duration.

No account, telemetry, subscription, Python/FFmpeg installation, game injection or recorder overlay. No runtime speech model or browser shell is bundled. Voice triggers and an embedded video editor remain planned.

## Quick start

1. Run `minimal-clip.exe` and open it from the tray.
2. In Capture, choose Entire screen, One window or Program. Program follows one available window of that executable; Window pins an exact title. Apply changes.
3. Audio defaults to Follow chosen capture. Add a microphone or optional apps only when wanted.
4. On Dashboard, choose Replay buffer and Save last, then Save clip. Start recording runs until Stop recording.
5. Close returns to tray. Stop capture clears replay and stays stopped until Resume. Exit app finishes accepted files and quits completely.

### Remembered apps and optional automation

In Capture, choose a current app and its audio/quality preferences, then **Remember app** and Apply. Remembering an existing app updates it and moves it to the highest priority. **Use** loads a running saved app into the draft and locks the source; Apply commits it. **Forget** removes only its profile, never clips.

**Auto follow saved apps** is off by default. When enabled and unlocked, a higher-priority approved target must remain available for three seconds before selection. Switching clears old replay. Recording, accepted saves and an open settings window defer automatic changes. Ambiguous duplicate titles or separate program instances are not automatically selected. No available approved target means keep the current choice/wait; never capture the desktop as a fallback. Exact-window profiles require that title; choose Program if title changes should be tolerated. The app does not infer every installed game or secretly change another program's settings.

Clips default to the current user's Windows Videos/Minimal Clip folder; custom folders are retained. Preferences, profiles and logs stay locally in `%APPDATA%/minimal-clip` and must not be committed or included in releases. Logs can contain source titles and paths: redact before sharing.

## Build from source

Install stable Rust with the `x86_64-pc-windows-msvc` toolchain and Visual Studio Build Tools with Desktop development with C++ and a Windows SDK. Windows 11 is recommended for native acrylic and current per-app capture support.

```powershell
cargo test --release --locked
cargo build --release --locked
```

The executable is `target/release/minimal-clip.exe`. Standard builds are unpacked. Native device/UI tests are opt-in and must run individually at a safe desktop break; see [CONTRIBUTING.md](CONTRIBUTING.md).

`./Publish.ps1` tests/builds and synchronizes the local stable executable, desktop shortcut, share ZIP and source ZIP. A standalone checkout writes to `outputs`; `-OutputRoot` chooses another location. `-NoDesktopShortcut` supports CI/test use. Release builds remap local compiler paths and reject a binary that still contains the builder home path. It refuses to replace a running recorder. This is local packaging, not internet publication or automatic updating.

`./Export-OpenSource.ps1` produces a checked source-only snapshot of committed HEAD without Git history. Legacy upstream C/packing tools and marketing screenshots are excluded through `.gitattributes`; original upstream sources remain linked in the credits. Use a fresh repository for this snapshot rather than pushing private development history. [GitHub setup](docs/github-publishing.md).

## Limits and roadmap

Covered/unfocused capture is supported while the source keeps rendering. Minimized/hidden windows, protected content, browser/game background limits and memory/GPU exhaustion can interrupt pictures. Recovery is best effort; a driver call that never returns cannot be interrupted by the worker timeout. Source selection limits scope but is not a complete privacy guarantee. Browser windows sharing a process may also share captured audio; exact per-tab audio isolation is not guaranteed. Appearance uses Windows acrylic, not exact CSS blur semantics.

This release is unsigned and has no online updater. An earlier download antivirus alert was not conclusively diagnosed; no clean bill of health is claimed. Build/signing and future update distribution remain separate work.

See [architecture and operation contracts](docs/operations-contract.md), [validation](VALIDATION.md), [product direction](docs/product-roadmap.md), and [security reporting](SECURITY.md).

## License

MIT: you may use, modify, share and sell the software under the included terms. Preserve upstream copyright, the MIT permission notice and applicable dependency notices. Fludworks branding does not imply affiliation with upstream contributors. Code signing and any future service terms are separate from this source license.
