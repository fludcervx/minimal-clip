# Validation and known limits

Version 0.5.5: 52 default tests passed; 19 native/device tests are opt-in.

A Windows desktop test exercised the actual Save clip button against a disposable animated window. The resulting MP4 decoded, played in Windows Media Player and appeared with a thumbnail in the Library. The public 0.5.3 ZIP was downloaded into a fresh folder, its published SHA256 verified, and its exact executable exercised through Save clip, Library thumbnail and moving playback. The new visual chooser was also exercised in a 0.5.4 development build through source selection, Apply, Save clip and Library thumbnail. Test settings were restored byte-for-byte; only a silent disposable source was recorded.

Tab switching now batches control visibility and redraws the content area. Native checks covered settings drafts and page transitions. High-frame-rate flicker measurements and broad hardware testing remain outstanding.

Capture depends on the source continuing to render. Minimized windows, protected video, browser background behavior, GPU/memory pressure and blocked drivers can interrupt capture. Long-session and multi-device audio-sync testing is incomplete.

The Library is read-only and scans a bounded set of local MP4s. Windows thumbnail providers may be unavailable or slow; unsupported files show a fallback.

Release packages include license notices and are checked for accidental local settings, recordings, credentials and builder paths. These checks are not a complete security audit or antivirus certification. Builds are unsigned; an earlier download antivirus alert remains unresolved. No online updater is included.

The visual source chooser keeps its browsing state separate from saved settings. Cancel/Escape discard the selection; Use source updates only a draft. Exact-window cards reject duplicate program/title identities rather than claiming PID-specific persistence. App following intentionally chooses one available window. Native regressions cover filtering, cleared hidden-card regions, stale-source rejection, source identity, rounded controls, owner shutdown and draft preservation. Window previews use up to six DWM thumbnails on the current page and release them when changed/closed. Screen cards show display identity/resolution rather than live desktop previews. Missing, protected or minimized windows may have no preview. Multi-monitor hot-plug and broad accessibility/device testing remain incomplete.
