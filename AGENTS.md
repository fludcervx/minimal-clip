# Minimal Clip contributor workflow

Keep this recorder separate from other products. Preserve upstream attribution, license notices, local clips/settings, current-machine source discovery and user-selected appearance. Do not add packing/obfuscation or runtime Python/FFmpeg installation.

Run headless checks first. Never launch, focus or stop a recorder or run native UI/capture tests while the user may be gaming without consent. Native ignored tests run individually, not all at once. Manual Stop and full Exit override automation.

After committed changes, Publish.ps1 tests/builds and synchronizes the local stable executable, desktop shortcut and share/source packages. Standalone clones use outputs/ by default; -OutputRoot customizes it. It refuses to replace a running executable. Never force-terminate a recorder to publish.

Export-OpenSource.ps1 validates and exports committed HEAD without Git history. Do not publish local development history, personal profiles/configs/logs/captures or signing credentials. No remote push, release or online updater is implied by local packaging. See CONTRIBUTING.md and docs/github-publishing.md.
