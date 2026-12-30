# Validation and known limits

Version 0.5.3: 50 default tests passed; 17 native/device tests are opt-in.

A Windows desktop test exercised the actual Save clip button against a disposable animated window. The resulting MP4 decoded, played in Windows Media Player and appeared with a thumbnail in the Library. This manual flow used a debug build; the optimized release passed the automated tests and packaging checks.

Tab switching now batches control visibility and redraws the content area. Native checks covered settings drafts and page transitions. High-frame-rate flicker measurements and broad hardware testing remain outstanding.

Capture depends on the source continuing to render. Minimized windows, protected video, browser background behavior, GPU/memory pressure and blocked drivers can interrupt capture. Long-session and multi-device audio-sync testing is incomplete.

The Library is read-only and scans a bounded set of local MP4s. Windows thumbnail providers may be unavailable or slow; unsupported files show a fallback.

Release packages include license notices and are checked for accidental local settings, recordings, credentials and builder paths. These checks are not a complete security audit or antivirus certification. Builds are unsigned; an earlier download antivirus alert remains unresolved. No online updater is included.
