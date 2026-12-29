# Product direction

## Current 0.5.2 foundation

Minimal Clip keeps Fludworks colors, glass and clean pill controls. Dashboard groups saving/buffering and recording, with a current-source action and recorded-audio meters. Capture separates Screen, exact Window and Program choices; the Windows-selected-window outline stays enabled. Source/audio discovery is local to the current machine. Saved profiles are empty for a new user.

Capture now offers Remember app, Use and Forget for local per-app capture/audio profiles. Remembering moves that app to highest priority. Profile loading is a draft until Apply. Manual source selection locks the choice; the Audio page keeps explicit source/mic/extra-app choices and levels.

Library provides read-only local MP4 thumbnail cards, default-player playback and Open folder. Discovery and thumbnail extraction run in bounded workers; Refresh updates the newest-first results. Six cards per page keep previews small. Ink, Burnished Copper, Deep Ink, Paper After Dark and Oxblood join the retained Paper and Violet presets, with a small “by Fludworks” signature. Palette and capture/audio mode choices are visible buttons; saved/history durations have independent sliders. Live capture text reflects recent video rather than a static decorative status.

Optional Auto follow selects only saved, currently available targets by profile order, after a three-second stable candidate. It is off by default and never resumes a manually stopped recorder. Active recording, accepted save jobs and open settings defer switching. A switch clears prior replay; the checkbox help and guide explain this. There is no desktop fallback or general game catalog. Exact-title profiles stay exact; Program mode tolerates title changes and explicitly means one available program window.

## Next UI/UX stages

- A more compact single capture card showing source, audio, saved profile and readiness together, with advanced capture controls tucked away.
- Icons/thumbnails and clearer grouped Window/Program/Screen selection, retaining keyboard/accessibility behavior and accurate current-machine identity.
- Explicit drag/reorder profile priorities, optional reviewed local game recognition and visible switch reasons. Suggestions before broader automatic policies.
- Dashboard recent gallery, rename/pin, then non-destructive edited copies and storage policy.
- Optional local voice phrases with chosen listening sources, session identity/cancellation, confidence/cooldown/deduplication and measured CPU/RAM cost. No cloud account/subscription requirement or focused-text injection.
- Clip extension can create an extended copy from retained history; it cannot reconstruct discarded footage. Overwriting originals must be explicit.
- Online updates require a configured release origin, publisher verification, recording deferral and tested install/rollback. Local Publish.ps1 is not internet updating.

Keep ordinary use quiet: no recorder overlay, focus stealing, mouse interception, automatic game-setting changes or hidden restart after Exit. Performance and real decoded motion matter more than a decorative skin. Static sources must not be mislabeled as confirmed freezes. Per-app selection is a scope control, not a complete privacy guarantee.
