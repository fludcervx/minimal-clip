# Owned operations (0.1.1)

## Owners and transitions

- UI thread owns App, save admission, settings draft/apply and capture intent.
- Jobs owns up to two accepted clip workers and their typed results. Workers
  publish to its mailbox, then send a data-free wakeup. The timer is a fallback
  if wake delivery fails. Unknown/replayed window payloads are never pointers.
- A result is delivered once. A worker is reaped only after its result was
  delivered AND its native thread exited; this avoids a drain/reap race.
- Recording owns its worker, stop signal and terminal result. poll only joins
  an already-exited worker. Compatibility callbacks must not wait for the UI.
- PendingFile owns a CREATE_NEW .part or unique config temporary. The final
  MP4 appears only after flush/close and a no-replace rename. Drop removes only
  that operation's temporary. It never removes or truncates the final path.
- Config.commit_with validates and persists BEFORE replacing active values.
  Failure leaves active configuration unchanged. UI drafts stay open on error.
  Persistence success is distinct from encoder readiness or a startup warning.

## Capture intent and exit

Active -> Stopping -> Stopped -> Active (explicit Resume only).

Stop requests the normal recording to finalize, joins capture on an owned stop
worker, clears ring history, and then reports Stopped. Accepted clip snapshots
still finish. Stopped means no owned video/audio/recording workers remain.
Applying settings while stopped does not restart capture. A normal new launch
still uses the configured defaults and starts capture.

Exit sets quitting, rejects new saves/recordings/resumes/applies, finalizes
accepted files, stops capture and exits the message loop. Settings-window Close
only hides the controls. It does not imply Stop or Exit. --quit,
--stop-capture and --resume-capture control an existing instance without
launching another capture process or opening settings.

The supported shutdown guarantee is orderly application exit, not recovery
from power failure, OS termination, a process crash or hung storage/driver.
Forced termination can leave .part files. Never automatically delete another
process's/stale partial file; new saves select a different suffix.

## Regression checks

Run cargo test --release --locked for isolated queue/config/file tests.
Native tests share UI globals and must be run separately by exact test name,
never all --ignored tests concurrently:

- app::integration_tests::quit_drains_accepted_save_and_wakeup_payloads_are_ignored
- app::integration_tests::stop_resume_and_exit_release_capture_and_clear_history
- app::integration_tests::tray_save_keeps_foreground (MINIMAL_CLIP_TEST_OUTPUT)
- settings::integration_tests::independent_duration_controls
- mux::tests::decodes_capture_test_mp4 (MINIMAL_CLIP_TEST_FILE)
- audio::tests::activates_process_loopback

The tray test captures a real clip AND a normal recording, immediately exits
after requesting stop, and checks only newly created outputs. The decoder test
must be run for both. No test may target a user's live recorder or configuration.

Pending Stage B+: capture health aggregation, same-PID audio retries, retention
under video loss, broader config/device round-trip, hotkey rollback, staged
release promotion/signing/hardening, simpler profile UI and detection policy.


## 0.2.0 capture targets and dashboard

UI thread owns the settings draft and current page. Navigation never commits changes. Save clip uses the selected duration against the ACTIVE history without applying capture-setting drafts. Save settings uses Config.commit_with; target/audio/quality changes restart the pipeline. Reset loads defaults into the draft, retains the saved clips folder, and deletes no recordings.

Display capture uses DXGI duplication. Windows/program capture uses a free-threaded Windows Graphics Capture pool owned by the video worker, closed through Drop. HWNDs are not persisted; selection stores executable basename and optional exact title. A session checks HWND existence, PID identity, visibility and minimize state. Missing targets never trigger desktop capture. Multiple program windows have no priority policy yet. Audio is independently configured and can continue while video waits.

Audio publishes source peak activity (after gain), connection state and a timestamp to the ring; the UI only samples this telemetry. Stale activity expires to zero/unavailable after one second. Stop clears it. Meters create no monitoring playback, overlay, window activation or extra microphone source. Saving never creates an overlay or activates a different window.

Additional exact native tests (run separately):
- app::integration_tests::dashboard_live_capture_lifecycle
- capture::tests::window_capture_has_no_desktop_fallback (MINIMAL_CLIP_TEST_OUTPUT must be fresh; writes window-capture.mp4 and program-capture.mp4)
- mux::tests::decodes_capture_test_mp4: set MINIMAL_CLIP_TEST_VIDEO_ONLY=1 only for the intentionally silent window/program fixtures; omit it for monitor recordings to require both video and audio decoding.


## 0.2.1 editing contracts

Shortcut labels never capture keys. Picker lifetime is Open -> Closing -> Closed with a reentrant close guard. The candidate lives in native dropdown/checkbox controls; only Apply copies it into the parent draft. Cancel, Escape via IsDialogMessage, owner shutdown and deactivation must not commit it. Save settings is still the persistence boundary. Ordinary typing keys require a modifier in the picker.

App-local pre_translate clears focused edit selection before dispatching a mouse click elsewhere. Edit subclasses clear selection on keyboard-focus loss. These are scoped to the app message loop and controls; no desktop mouse/keyboard hook is used.

Source rows carry their original window index in CB_ITEMDATA. Filtering/sorting/deduplicating labels must never change the executable/title identity returned by read(). Unavailable placeholders have item data -1. Only the relevant screen or window/program selector is visible.

Additional native checks, only when the user explicitly confirms that foreground interaction is safe:
- settings::integration_tests::shortcut_picker_and_mouse_focus_are_explicit
- settings::integration_tests::source_choices_keep_exact_identity

During gameplay, run only headless builds and non-UI checks; do not run ignored tests that open windows or create capture workers.


## 0.3.0 audio ownership

Config compiles the audio policy, target slot and deduplicated app rules. Pipeline owns an Arc<AtomicU32> target PID shared by video/audio, plus a mutex-protected Levels vector whose ordering matches the immutable routing. The video worker publishes PID only after obtaining a window frame and clears it on errors, restart or stop. The audio worker responds to PID changes, closes mismatched sources, and gates target samples against the currently published PID at mix time. No system-audio fallback is permitted for window-follow policy. Extra apps/mic are explicit independent sources.

Source FIFOs keep raw PCM on the shared timeline. Gain is applied at the mix boundary, so muted/reopened sources cannot briefly reuse their original gain. Levels-only changes keep routing/track order and update shared levels; route changes recreate Pipeline. Main mix includes mic+apps when system is off. When system is on, app streams are auxiliary tracks only. Related process trees are not captured twice.

Migration: absence of audio_extras_enabled inherits the previous separate_audio_tracks activation state while retaining raw rule strings. New volume suffixes are optional; legacy app rules default to 100%. Unit tests do not create audio clients or capture windows. Live source routing, native UI and glass checks require explicit permission for an interruption-free testing interval.

## Lightweight recovery adaptation

Capture health has explicit Starting, Live, Recovering and Stopped phases, independently from user capture intent and recording/save jobs. Source acquisition and encoded output are observed separately. Missing source retries stay at 2 seconds. Other repeated failures back off 2/4/8/10 seconds, resetting after 10 seconds of sustained encoded output. Retry waits check Stop every 100 ms; recovery cannot resume a manually stopped pipeline or change the selected source.

An encoder producing no output for over 8 seconds after source acquisition requests a native session restart. Source inactivity by itself never restarts capture: a static window is valid. This does not detect every frozen browser picture or unblock a driver call that never returns. Source-quiet and dropped-frame hints are available in the tray tooltip; recovery/readiness uses the existing dashboard status and actions. No new overlay, controls or appearance tokens.

Reference: Glint v1.1.0 supervisor ideas, separately implemented for the existing native workers. FreeFlow speech-session/shortcut/profile concepts remain planned for the voice/profile stage; no Electron/Python/speech model or cloud provider is included.

## Saved apps and optional target selection (0.5.0)

Config persists versioned capture/audio-only profile documents under the current user. New profiles are empty. Profiles never override appearance, startup, shortcuts or media folders. Remember is explicit and promotes the app; Use/Forget are draft operations committed by Apply. Failed persistence leaves active state unchanged.

Automation is disabled by default and respects a manual source lock. Manual source changes lock the choice; explicitly enabling Auto follow unlocks it in the draft. The selector sees approved profiles and current window identity only. A candidate must persist three seconds. Exact-window profiles require the saved title; program profiles allow an available window of the saved executable. No available target means wait/keep the current choice, never choose a display fallback.

UI-owned polling runs once per second only when auto-selection is enabled. Stop/Stopping/Exit, source lock, accepted saves, active recordings and open settings block/reset selection. Applying a new automatic target uses the same validated persistence and capture-restart path as a manual change; switching clears old replay. There is no background service or foreground hook. Stop remains a session override. Profiles are local personal data and are excluded from releases/public exports.

## Visual source chooser

The chooser discovers current-machine windows and screens when opened or explicitly refreshed. It does not start a capture pipeline or persist a source. Search and paging operate on its own snapshot; changing a tab/search/page clears selection. Cancel, Escape and owner shutdown discard it and release every DWM thumbnail. Up to six current-page window previews use the compositor; screen cards show display identity and resolution.

Use source revalidates the chosen window handle/process/title or current monitor identity. A closed or changed source requires refresh instead of silently selecting another window or the desktop. Confirmation updates source fields and manual lock in the main settings draft only. Apply remains the persistence/restart boundary, including the existing replay-loss confirmation. Exact-window/program persistence semantics and audio-following policy are unchanged.

## Preserve before applying capture changes

Source/format/audio-route changes offer Save replay and apply, Apply without saving, and Cancel. Save replay snapshots the full available history at confirmation and queues one owned save job. Pending configuration is not committed until the MP4 save succeeds. Failure keeps the previous settings/history; an already accepted file write is drained on Stop/Exit. Manual Stop/Exit cancel pending configuration and any automatic restart. Appearance and level-only changes do not need capture restart.

The stop worker owns pipeline shutdown. UI polling joins it only after completion, finishes active session recording first, clears old replay after producers stop, and then starts the new pipeline unless canceled. A blocked driver may delay completion but must not block the UI polling path. This is not power-loss/crash recovery or automatic clip stitching.

Missing window targets enter Waiting before creating a capture device. A periodic source-discovery check allows the selected app to return, without presenting each absence as a capture failure. Audio extras still follow their explicit choices; followed-app audio requires the video PID.
