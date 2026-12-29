# Validation for 0.5.1

This document covers the current native Windows build. Historical developer logs and recordings are not distributed.

- Existing unit coverage: config validation/persistence, bounded save jobs, file ownership, replay retention, independent durations/audio alignment, rendering alpha, hotkeys and recovery policy.
- Profile coverage: approved-target priority/debounce, manual lock/busy deferral, exact window vs program rules, persisted profile round trip, preservation of global appearance/folder/startup choices and malformed/oversized data handling.
- Opt-in native tests: real window capture, covered/unfocused decoded motion, concurrent replay/session saving, media decoding, graceful Stop/Exit, stopped-status stability and settings/source identity. Run individually only at an approved desktop break.
- Export validation: committed source snapshot, no Git history, required MIT/credits/notices, no runtime config/log/media/key files, no current-machine home paths or high-confidence secret patterns. This is not exhaustive secret detection.

Known limits: no universal game/browser rendering guarantee, no long-session memory or multi-device perceptual audio-sync certification, no interruption of a blocked driver call, no online updater or trusted publisher signature. Optional auto-selection waits while recording, saving or settings are open and clears old replay when switching approved sources. It cannot restore unavailable footage. Current native caption/fixed layout and OS acrylic remain; source thumbnails, thumbnail galleries and voice triggers are later work. Library enumeration is read-only, nonrecursive and asynchronous; it shows up to 100 MP4 files from at most 4096 matches. Refresh loads new saves; use Open folder for all files. A blocked network enumeration cannot be canceled, but does not block capture/UI or settings close.

Exact final checks and remaining gaps are recorded by the maintainer when preparing each release. Do not infer native/UI validation solely from default unit-test success.

## Release preparation checks

Headless profile/replay/config/rendering/recovery coverage passes, including profile persistence and global-setting isolation, audio carry-over, priority/debounce/lock/busy gates and ambiguous-instance rejection. Native profile Use/Remember/Forget draft controls, exact source identity and stopped-status/guide fit tests passed separately after desktop approval. No personal configuration was persisted by those fixtures.

A fresh history-free source snapshot built successfully in a separate folder. Source archive checks found no .git metadata, runtime config, logs, recordings, private keys or legacy packing tools. Negative export fixtures confirmed that fake credentials and environment files are rejected, the last good ZIP is preserved and rejected pending ZIPs are removed. Release compiler path remapping removed the current builder home path from the executable; this is metadata normalization, not binary packing.

The initial 0.5.0 GitHub-hosted Windows build passed. Each later source push must pass its own checks. Public source export excludes developer history; upstream/private local history is retained locally rather than rewritten. These checks are scoped evidence, not an exhaustive secret, security or legal audit.

## 0.5.1 verification scope

Completed before packaging: 49 default tests passed (15 opt-in tests ignored); the native library/navigation/theme-draft fixture and stopped-status/appearance/guide-fit fixture passed individually. The optional no-std release configuration checked successfully with two existing unused-function warnings. No actual personal clip was opened, deleted or modified during these fixtures.

Regression coverage exercises reentrant application-state access from a substituted shell action, without launching Explorer. This verifies that the folder-open path releases its mutable state borrow before calling Windows; it does not establish the stack trace of the earlier user-reported crash. Library discovery fixtures cover empty/missing folders, filtering, result limits and preservation of files. Appearance coverage includes legacy/new theme persistence, preset/custom accent behavior and buffered text rendering for Ink and Copper. A separately opt-in native fixture checks library navigation/loading and theme drafts without recording, playing files or saving personal settings. Live Explorer/player behavior and perceptual glass quality require separate desktop checks.
