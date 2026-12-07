# ADR-009: Rewrite Mode Architecture

**Status:** Accepted
**Date:** 2026-09-09
**Context:** Voicy Fast (Tauri port) needs to support the rewrite feature from the original Electron app: pressing the rewrite hotkey (default `Control+Shift+Z`, user-configurable) captures the current text selection, starts a dictation session, transcribes speech, and replaces the selection with the transcribed text – all while preserving the original clipboard contents.

## Decision

We implement rewrite mode as a special recording session that:

1. **Captures the current selection** and clipboard snapshot on trigger.
2. **Starts a recording session** with the `is_rewriting` flag set to `true`.
3. **Displays an "✎ Rewrite" badge** on the overlay during recording.
4. **On stop**, transcribes audio, then **pastes the transcribed text** back into the focused application, replacing the original selection.
5. **Restores the clipboard** to its pre-rewrite state after pasting.

The rewrite flow is gated by a **global shortcut** read from `config.json` (`editModeShortcut`, kept for compatibility with the original Voicy app; default `Control+Shift+Z`). The shortcut is registered at startup and re-registered dynamically when the user changes it in Settings.

## Architecture

### 1. Shortcut Registration

- The rewrite shortcut is parsed from `config.edit_mode_shortcut` in `main.rs` using `tauri_plugin_global_shortcut`.
- The handler compares the pressed shortcut against the managed state `CurrentRewriteHotkey(Arc<Mutex<Shortcut>>)`; on match it calls `rewrite_pipeline`, which invokes `session::start_rewrite_recording`.
- `start_rewrite_recording` handles edge cases: returns an error if no text is selected, or if already recording/processing.
- The `set_rewrite_shortcut` Tauri command lets the Settings UI change the hotkey at runtime; it parses the Electron accelerator, registers the new shortcut, and updates both `config.json` and the managed state.

### 2. Selection Capture

```rust
pub async fn start_rewrite_recording(app: &AppState) -> Result<(), String> {
    let (selected_text, snapshot) = tokio::task::spawn_blocking(capture_selection)
        .await
        .map_err(|e| format!("selection capture join: {}", e))?;
    // ...
}
```

`capture_selection` (from `paste.rs`) uses X11 selection APIs (or platform equivalents) to get the currently selected text and a clipboard snapshot.

### 3. Recording Session

- `RecordingSession` gains fields: `is_rewriting: bool`, `selected_text: Option<String>`, `clipboard_snapshot: Option<String>`.
- On rewrite-mode start, these are set before `start_recording` is called.
- The overlay is notified via the `voicy://rewrite-mode` event with `true`.

### 4. Overlay UI Indicator

- `#rewriteBadge` element in `index.html` is toggled via `rewriteMode` state in `overlay.js`.
- `.rewrite-badge` is styled as a red pill at top-right of `.card` (requires `position: relative` on `.card`).
- Visibility uses `hidden` attribute and opacity transition for compositor-safe animation.

### 5. Transcription Init

On stop, rewrite sessions send `rewrite_init_payload` (with `selectedText`) on the `/edit` WS endpoint, mirroring the original app's `edit-session.js`; normal recordings send the mode/format init on `/transcribe`. The server returns the result in the `editedText` field.

### 6. Paste-Back on Stop

In `stop_recording`:

```rust
// Capture is_rewriting and snapshot before dropping session guard
let is_rewriting = session.is_rewriting;
let clipboard_snap = session.clipboard_snapshot.clone();
drop(session);
// ...
// After transcription, if result is non-empty:
if !result.trim().is_empty() {
    let preserve = settings.extra.get("preserveClipboard")...;
    let rules = crate::paste::parse_replacements(&settings.text_replacements);
    let to_paste = result.clone();
    let snap = if is_rewriting { clipboard_snap.clone() } else { None };
    tokio::task::spawn_blocking(move || {
        crate::paste::paste_text(&to_paste, preserve, &rules)?;
        if let Some(snap_text) = snap {
            crate::paste::clipboard_restore(&snap_text);
        }
        Ok::<_, String>(())
    }).await?;
}
```

- `paste_text` handles terminal detection (uses `Ctrl+Shift+V` in terminals) and text replacement rules.
- `clipboard_restore` restores the snapshot after a delay (1000ms) to ensure the paste operation completes.
- The result is also emitted via `voicy://result` to show in the overlay.

### 7. State Machine

| State     | Rewrite indicator | Allowed actions                          |
|-----------|-------------------|------------------------------------------|
| `Idle`    | hidden            | rewrite hotkey starts rewrite session    |
| `Recording` | shown (`✎ Rewrite`) | Stop/Cancel, custom mode selection   |
| `Processing` | shown until done | (no user input)                         |
| `Done`    | hidden after paste | result shown then auto-hide             |

## Rationale

- **Dynamic shortcut via managed state** lets users change the rewrite hotkey in Settings without restarting, mirroring the recording-shortcut pattern (`CurrentHotkey`).
- **Clipboard snapshot & restore** ensures the user's original clipboard content is not lost.
- **Terminal-aware pasting** matches Voicy's Electron behaviour, supporting both GUI and terminal applications.
- **Overlay badge** provides clear visual feedback that the session is in rewrite mode, reducing confusion.
- **Event-driven UI** keeps the overlay reactive without polling.

## Naming & Compatibility

- UI, code identifiers, and docs use **Rewrite** (e.g. `Mode::Rewrite`, `setRewriteMode`, `voicy://rewrite-mode`).
- Wire/config compatibility keys are preserved: the JSON config key stays `editModeShortcut`, the WS endpoint path stays `/edit`, and the server result field stays `editedText`.

## Consequences

- The paste-back path now depends on `xclip`/`xsel` (or Wayland equivalents) being installed for selection capture and paste operations.
- `clipboard_restore` is called in a blocking task; ensure it doesn't block the async runtime (already done).
- The rewrite flag must be cleared after the session ends (done in `cancel_recording` and `stop_recording`).

## Testing

- Unit tests in `session.rs` and `ws.rs` verify state transitions, payload construction, and error conditions.
- `tests/rewrite-e2e.sh` is an ignored E2E script for manual validation with a real selection and audio.

## See Also

- ADR-004 (Paste Strategy)
- ADR-005 (Overlay UI)
- `src-tauri/src/session.rs`
- `src-tauri/src/paste.rs`
- `ui/overlay.js`