# ADR-006: Hotkey Semantics & Tray

**Status:** Accepted · **Sprint:** 5 · **Date:** 2025

## Context

Voicy's recording shortcut (`Control+Shift+Space`) is a **toggle**, not push-to-talk:
press → start recording, press again → stop + transcribe + paste. Electron's
`shortcuts/recording.js` additionally guards against accidental double-presses with a
rapid-press filter and a burst detector.

## Decisions

1. **Toggle semantics preserved.** `handle_toggle()` reads session state and dispatches
   `Start` / `Stop` / `Ignore`. No push-to-talk variant (not in Voicy).

2. **Rapid-press guard ported verbatim.** Voicy constants from
   `dist/src/main/util/constants.js`: `RAPID_PRESS_THRESHOLD = 2`,
   `RAPID_PRESS_WINDOW = 600ms`. Any 3rd press within 600ms of the window start is
   suppressed. Burst (12+ presses in window) resets the guard — Voicy shows a dialog;
   we log only (no modal UX in a headless overlay app).

3. **Accelerator format: parse Electron strings into Tauri's `Shortcut`.**
   `electron_to_tauri_accelerator()` normalizes tokens (`Ctrl`→`Control`,
   `CommandOrControl`→`Control` on Linux, `Meta`→`Super`). Invalid input falls back to
   `Control+Shift+Space`. Shortcut comes from `config.json` `recordingShortcut` field,
   re-read on startup (not hot-reloaded — Voicy requires app restart for shortcut
   changes too).

4. **Single-flight via session state.** `session::start_recording` errors unless state
   is `Idle`, so racing hotkey presses cannot spawn two pipelines. No separate mutex
   needed.

5. **Tray menu built programmatically** via `TrayIconBuilder` + `on_menu_event`.
   Items: Start/Stop Recording, Cancel Recording, Quit. Uses default window icon.
   Tray declared in `tauri.conf.json` (`main-tray`) for the icon resource; the menu
   and event handler are Rust-side only.

6. **State snapshot is non-blocking.** `try_lock()` on session mutex; if contested
   (recording just started), assume `Idle` → worst case a redundant `Start` which
   `start_recording` rejects. Never block the hotkey callback thread.

## Consequences

- Hotkey behaviour is indistinguishable from Voicy for the daily use-case.
- No burst dialog means 12+ rapid presses silently re-enable recording after reset —
  acceptable (Voicy's dialog is informational only).
- `editModeShortcut` (Ctrl+Shift+Z) and `pasteLastTranscript` deferred to Sprint 6
  (they depend on the edit-mode UI and transcript history, neither of which exist yet).