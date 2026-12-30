# Contributing to Minimal Clip

Use the stable Rust MSVC Windows build described in README. Keep dependencies small, preserve MIT notices and upstream credits, and keep changes scoped to this recorder.

Default checks: `cargo fmt --check`, `cargo test --release --locked`, `cargo build --release --locked`. The optional `cargo check --release --locked --features nostd` checks compilation only; the legacy packed build is not a supported release.

Native ignored tests can open windows, change foreground or capture disposable media. Run one named test at a time only with the computer user's consent at a safe break. Never run every ignored test concurrently. Use MINIMAL_CLIP_TEST_OUTPUT for isolated test media; no personal settings or captures belong in Git.

For source/profile work, test exact-window identity, program title changes, missing/ambiguous targets, priority, debounce, source lock, Stop/Exit, active recordings, saves, settings drafts and persistence failure. Auto selection must never switch to screen capture as a fallback or resume a manually stopped recorder. Windows capture borders stay enabled. Preserve keyboard/accessibility behavior and user-selected appearance tokens.

For PRs, describe the user-visible trigger/change, validation and remaining limits. Mark device/UI tests that were not run. Don't attach unredacted logs or real recordings by default. Pull-request builds have read-only permissions. Version tags publish portable Windows releases after the checks pass.

See docs/operations-contract.md for owned-operation and shutdown contracts. Publish.ps1 synchronizes local artifacts only; remote releases require explicit maintainer action.

