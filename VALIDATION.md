# Validation for 0.5.0

This document covers the current native Windows build. Historical developer logs and recordings are not distributed.

- Existing unit coverage: config validation/persistence, bounded save jobs, file ownership, replay retention, independent durations/audio alignment, rendering alpha, hotkeys and recovery policy.
- Profile coverage: approved-target priority/debounce, manual lock/busy deferral, exact window vs program rules, persisted profile round trip, preservation of global appearance/folder/startup choices and malformed/oversized data handling.
- Opt-in native tests: real window capture, covered/unfocused decoded motion, concurrent replay/session saving, media decoding, graceful Stop/Exit, stopped-status stability and settings/source identity. Run individually only at an approved desktop break.
- Export validation: committed source snapshot, no Git history, required MIT/credits/notices, no runtime config/log/media/key files, no current-machine home paths or high-confidence secret patterns. This is not exhaustive secret detection.

Known limits: no universal game/browser rendering guarantee, no long-session memory or multi-device perceptual audio-sync certification, no interruption of a blocked driver call, no online updater or trusted publisher signature. Optional auto-selection waits while recording, saving or settings are open and clears old replay when switching approved sources. It cannot restore unavailable footage. Current native caption/fixed layout and OS acrylic remain; source thumbnails, clip library and voice triggers are later work.

Exact final checks and remaining gaps are recorded by the maintainer when preparing each release. Do not infer native/UI validation solely from default unit-test success.

## Release preparation checks

Headless profile/replay/config/rendering/recovery coverage passes, including profile persistence and global-setting isolation, audio carry-over, priority/debounce/lock/busy gates and ambiguous-instance rejection. Native profile Use/Remember/Forget draft controls, exact source identity and stopped-status/guide fit tests passed separately after desktop approval. No personal configuration was persisted by those fixtures.

A fresh history-free source snapshot built successfully in a separate folder. Source archive checks found no .git metadata, runtime config, logs, recordings, private keys or legacy packing tools. Negative export fixtures confirmed that fake credentials and environment files are rejected, the last good ZIP is preserved and rejected pending ZIPs are removed. Release compiler path remapping removed the current builder home path from the executable; this is metadata normalization, not binary packing.

GitHub-hosted CI has not run until the owner creates/publishes the new repository. Public source export excludes developer history; upstream/private local history is retained locally rather than rewritten. These checks are scoped evidence, not an exhaustive secret, security or legal audit.
