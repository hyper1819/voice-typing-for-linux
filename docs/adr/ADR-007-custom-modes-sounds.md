# ADR-007 — Custom Modes & Sound Effects

**Status:** Accepted (Sprint 6)

## Context

Voicy 2.4.7 supports two mid-recording conveniences we must replicate:

1. **Custom modes** — user-defined prompts (e.g. "Prompt Optimizer", "Bangla")
   selected during a recording via bare digit keys 1-9
   (`CUSTOM_MODE_SHORTCUTS = ["1".."9"]` in `custom-modes.js`). The selected
   mode changes the WS `finalInitPayload` to `mode:"custom"` + `customPrompt`,
   and the server returns `customResult` instead of `text`.
2. **Sound cues** — `start-pop.mp3` on record start, `stop-pop.mp3` on stop,
   gated by the `playSound` user setting (default true).

Scoped out explicitly: **edit mode** (`editMode: false` in user settings) and
**pauseMediaWhileRecording** (`None`) — neither is active for this user.

## Decisions

### Custom modes

- **Digit shortcuts are registered/unregistered per recording session**, not
  permanently. `session::start_recording` registers `1..=min(modes.len(), 9)`;
  `unregister_mode_shortcuts` runs on stop, cancel, and error paths. This
  mirrors Voicy (`registerCustomModeShortcuts` in `beginRecordingHudSession`,
  `unregisterCustomModeShortcuts` in `transitionRecordingToProcessing` and
  `RECORDING_CANCELLED`) and — critically — means bare digits never steal
  typing outside a recording.
- **One central plugin handler** (`Builder::with_handler`) dispatches all
  shortcuts by matching the `Shortcut` value: the parsed hotkey, `Escape`
  (no mods), and bare digits via `digit_index(Code::Digit1..Digit9)`.
  Replaces Sprint 5's per-shortcut `on_shortcut` closures. `Shortcut` is
  `Copy` (clippy: no `.clone()`).
- **Selection is a toggle** (Voicy `performCustomModeShortcut`): pressing the
  same digit twice deselects. State lives in
  `RecordingSession.selected_mode: Option<usize>`, cleared on start/cancel and
  `.take()`n at stop.
- **Mode resolution at stop**: index → `settings.custom_modes[idx].prompt` →
  `Mode::Custom` + prompt into `final_init_payload`. Falls back to
  `Mode::Standard` if index is invalid or prompt missing.
- **Overlay feedback**: `voicy://modes` (list, on recording start) and
  `voicy://custom-mode` (`{index,title}` or `null`) events render Voicy-style
  mode buttons above the waveform (key badge + title, `.selected` highlight).
  Buttons are clickable → `select_mode` Tauri command → same
  `select_custom_mode` path as the hotkey.

### Sound effects

- **mpv subprocess**, fire-and-forget: `mpv --no-video --really-quiet
  --no-terminal <file>` with stdio nulled. mpv is present on the system;
  spawn failure is silently ignored (sound is a nicety, never a blocker).
- **Assets resolution**: `assets_dir()` walks up from the executable
  (target/debug → src-tauri → project root) to find `assets/`, falling back to
  next-to-exe for packaged builds. Original mp3s copied verbatim from the
  extracted AppImage.

## Consequences / API notes learned

- `tauri_plugin_global_shortcut::Builder::with_handler` receives
  `(&AppHandle, &Shortcut, ShortcutEvent)` for **every registered** shortcut;
  `Shortcut` is `global_hotkey::HotKey` (`Copy`, fields `mods`, `key`).
- `Shortcut::from_str("1")` parses bare digits (`parse_key` maps `"1"` →
  `Code::Digit1`).
- `GlobalShortcutExt` lives at
  `tauri_plugin_global_shortcut::GlobalShortcutExt` (NOT `tauri::plugin::...`);
  implemented for all `Manager<R>` so `app.global_shortcut()` and
  `handle.global_shortcut()` both work.
- `is_registered` / `register` / `unregister` accept anything
  `TryInto<ShortcutWrapper>` — `&str` works.
- Node DOM mock gotcha: setting `textContent = ""` must clear children
  (overlay.js rebuilds mode buttons via `textContent = ""` + `appendChild`).

## Rejected alternatives

- **rodio/symphonia in-process audio**: extra deps + audio device contention
  with the mic capture; mpv is already installed and decouples playback.
- **Permanent digit registration + state guard in handler**: works, but digits
  would be globally consumed 24/7 (Voicy deliberately avoids this).
- **Edit-mode / media-pause support**: settings inactive for this user;
  deferred (edit mode possibly Sprint 7).

</parameter>
</function>
</invoke>