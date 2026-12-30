# Validation and known limits

Version 0.5.6: 56 default tests passed; native/device checks are opt-in.

Verified on a Windows desktop:
- Real Save clip, local MP4 decoding/playback and Library thumbnail flow.
- Applying an appearance-only change during live capture retained replay and did not show a restart dialog.
- Save replay and apply produced a full available-buffer MP4 before the frame-rate change. Both video and audio decoded, and capture resumed. The UI remained responsive.
- Missing saved targets wait without repeated capture-device attempts; Stop cancels waiting and pending restarts.
- Native audio cards, mute, device-page navigation and draft isolation.

Actual per-process audio was tested with two quiet synthetic tone apps through WASAPI, AAC, MP4 and decoding: the chosen app alone, both apps, chosen-app mute, extra app at 50%, and both muted. The default microphone connected and produced encoded packets in a separate in-memory check; no microphone file was saved. This does not certify physical microphone sound quality or every app/device.

Regression checks cover failed preservation retaining settings/history, manual Stop overriding pending changes, nonblocking stop-worker polling, appearance-only restart detection, independent replay durations, source identity and existing lifecycle/file ownership rules.

The preservation file is a snapshot of available history at confirmation. It is not continuous crash recovery, automatic stitching, or recovery of missing frames. Save failure prevents that requested settings change. Current session recordings finish normally. Levels affect new audio; buffered audio stays as recorded.

Capture depends on the source continuing to render. Minimized/protected content, background throttling, memory/GPU pressure and blocked drivers can interrupt it. Moving shutdown off the UI thread does not make a blocked driver cancelable. Exact targets persist by program/title; app following intentionally chooses one available window. Browser audio can include other windows sharing a process.

Short synthetic resource measurements are local acceptance evidence, not game-performance certification. Replay RAM scales with bitrate and history; GPU memory and broad hardware behavior were not certified.

The Library remains read-only and uses Windows thumbnail providers. Source preview availability depends on Windows. Multi-monitor hot-plug, broad accessibility and clean-VM testing remain incomplete. Builds are unsigned; prior antivirus download reports are not conclusively resolved. No online updater is included.
