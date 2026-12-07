# CONTEXT.md — Voicy-Fast Domain Glossary

> Maintained by grill-with-docs skill. Every domain term used in code, ADRs, and conversations must appear here.

## Core Concepts

| Term | Definition |
|---|---|
| **Recording Session** | One hotkey-press → transcript-paste cycle. States: idle → capturing → streaming → processing → pasting → idle |
| **Overlay** | The frameless transparent window shown near cursor during recording |
| **Result Bubble** | Small popup showing transcript preview before pasting |
| **Custom Mode** | User-defined prompt that modifies transcription output (e.g., Bangla translator, Prompt Optimizer) |
| **Rewrite Mode** | Hotkey (default Ctrl+Shift+Z, configurable): captures selected text, transcribes speech, replaces selection in-place |
| **Paste Strategy** | How transcript reaches focused app: xdotool typing or clipboard+Ctrl+V |
| **Silence Auto-Stop** | RMS-based detection that stops recording after N ms of silence |
| **Text Replacement** | Find/replace rules applied to transcript before paste |
| **Region** | Voicy server region (eu/us) determining WS endpoint |
| **PCM Chunk** | Raw binary 16kHz mono PCM16 audio segment sent as WS binary frame |
| **Streaming Session** | Active WebSocket connection for real-time transcription |
| **Seam** | Public boundary between modules where tests observe behavior (TDD skill term) |

## Voicy Server Protocol (reverse-engineered)

| Field | Value |
|---|---|
| WS Endpoint | `wss://{region}.usevoicy.com/transcribe` |
| HTTP API | `https://{region}.usevoicy.com` |
| Auth | apiKey via `VOICY_API_KEY` env var (fallback: compile-time default) |
| Audio Format | PCM16 LE, 16kHz, mono — sent as **binary WS frames** |
| Chunk Size | 1024 samples = 2048 bytes per frame |
| Open Init | `{"type":"init","distinctId":"...","clientVersion":"2.4.7"}` |
| Final Init | `{"type":"init","mode":"default"}` (sent before "done") |
| End Signal | Literal text `"done"` |
| Server Response | `{"text":"...","done":true,"timing":{...}}` |
| Client Region | `eu` (from user config) |

## Config Files (shared with Voicy Electron)

| File | Purpose |
|---|---|
| `~/.config/Voicy/config.json` | Account, shortcuts, quota, region |
| `~/.config/Voicy/user-settings.json` | All user preferences, custom modes, text replacements |
| `~/.config/Voicy/config.js` | Region endpoints + apiKey (CommonJS module) |

## Platform Integration

| Term | Definition |
|---|---|
| **AT-SPI** | Accessibility API used to detect focused application/text field |
| **MPRIS** | D-Bus media player interface — pause/resume system media during recording |
| **uinput** | Linux kernel input for synthetic keyboard events (fallback paste) |
| **GNOME Hotkey** | org.gnome.settings-daemon MediaKeys registration for global shortcuts |

## Sprint Status

| Sprint | Status | Key Deliverable |
|---|---|---|
| 0 | ✅ Done | Project scaffold, 7 tests, git init |
| 1 | ✅ Done | Audio DSP (float_to_i16, rms, SilenceDetector, PcmChunker), 12 tests |
| 2 | ✅ Done | Mic capture (cpal), WS protocol (binary PCM), session orchestrator, 40 tests |
| 3 | ✅ Done | Paste & Focus: xdotool/xclip, text replacements, clipboard save/restore |
| 4 | ✅ Done | UI Overlay: waveform canvas, state machine, result bubble, 28 JS tests |
| 5 | ✅ Done | Hotkeys & Tray: toggle hotkey, rapid-press guard, tray menu |
| 6 | ✅ Done | Custom modes (digits 1-9), sound effects, dynamic digit shortcuts |
| 7 | ✅ Done | Settings UI: format mode parity, settings window, live shortcut swap |
| 8 | ✅ Done | Rewrite mode (configurable hotkey), paste‑back, clipboard restore, ADR‑009, E2E test, final binary build |

## Key Decisions (ADR references)

- **ADR-001**: Reuse existing Voicy config files verbatim
- **ADR-002**: Same WS protocol as Voicy Electron (binary PCM frames)
- **ADR-004**: Paste via xdotool keystroke + xclip clipboard
- **ADR-005**: Overlay UI — raw canvas waveform, no backdrop-filter, CSS-bar processing
- **ADR-006**: Hotkey semantics & tray decisions
- **ADR-007**: Custom modes & sound effects
- **ADR-008**: Settings UI — merge-patch persistence, live shortcut swap, format mode parity
- **Audio backend**: cpal (Rust native, zero-copy)
- **WS client**: tokio-tungstenite with rustls-tls
- **Paste**: xdotool first, clipboard fallback
- **UI**: raw HTML/CSS/JS (no framework)
- **Window**: Pre-created hidden transparent frameless window, show/hide <50ms

## Test Commands

```bash
cd ~/Projects/voicy-fast/src-tauri
export PATH="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:$PATH"

# Unit tests (47 pass, 9 ignored)
cargo test

# UI tests (28 pass, Node DOM mock)
cd ~/Projects/voicy-fast && node tests/ui.test.mjs

# File-based E2E (deterministic, uses speech fixture)
cargo test e2e_file_transcribe -- --ignored --nocapture

# Live mic E2E (protocol validation, no speech assertion)
cargo test e2e_record_transcribe -- --ignored --nocapture

# Live mic E2E with speech assertion (requires human speaking)
VOICY_LIVE_SPEECH=1 cargo test e2e_record_transcribe -- --ignored --nocapture

# Mic probe
cargo test probe_mic_signal -- --ignored --nocapture

# List input devices
cargo test list_input_devices -- --ignored --nocapture
```

---

## Test Commands

```bash
cargo test --quiet && cargo clippy --quiet

# File-based E2E (deterministic, no mic needed)
cargo test e2e_file_transcribe -- --ignored --nocapture

# Loopback E2E (electrical: default source -> monitor; acoustic: speakers -> mic)
~/Projects/voicy-fast/tests/loopback-e2e.sh

# Live mic E2E (requires human speaking)
VOICY_LIVE_SPEECH=1 cargo test e2e_record_transcribe -- --ignored --nocapture
```

---

## Sprint 3 — Paste & Focus (done)

- **paste.rs**: ports Voicy paste.js semantics — text replacements → xclip write → 40ms → xdotool Ctrl+V (Ctrl+Shift+V in terminals) → clipboard restore after 1000ms if preserveClipboard && clipboard unchanged
- **Text replacements**: fancy-regex port of Voicy's bounded patterns (lookbehind/lookahead on word chars, `[,.]?` consumed, case-insensitive, first-rule-wins per key)
- **Terminal classes** (Voicy x11.js): terminal, konsole, xterm, rxvt, foot, alacritty, tilix, guake, kitty, wezterm
- **Focused window**: `xdotool getwindowfocus getwindowclassname` (user's active app: `zen`)
- **Wayland**: deferred — user on X11; wl-copy/wl-paste available if needed later
- **AT-SPI**: deferred — X11 xdotool path covers focused-app detection for this machine
- ADR-004: xdotool keystroke + xclip clipboard (rejected: libXtst FFI, uinput, wl-copy)
- Tests: 7 unit + 2 live X11 + e2e_paste_keystroke (ignored, manual)
- Integration: `tests/paste-test.sh` (loopback transcribe → paste into focused window)

---

## Sprint 4 — UI Overlay (done)

- **overlay.rs**: `levels_from_chunk()` → 32-band RMS levels streamed as `voicy://levels` events
- **ui/overlay.js**: IIFE exposing `window.VoicyOverlay` — `renderBars` (mirrored waveform, peak-at-center), `setState`, `setLevels`, `showResult`; listens on `voicy://state|levels|result` via `window.__TAURI__.event.listen`
- **ui/styles.css**: ported Voicy recording-window look — frosted card, teal `#20c4df` brand, NO backdrop-filter (transparent window), transform/opacity-only animations, CSS processing bars
- **session.rs**: emits `voicy://state` (recording/processing/done/idle) + `voicy://levels` per chunk
- **main.rs**: `copy_result`, `finish_overlay`, `show_overlay`, `hide_overlay` commands; emitter wired via `OnceLock<AppHandle>` in setup
- **tauri.conf.json**: `withGlobalTauri: true`, 420×120 frameless transparent always-on-top window
- Tests: 7 Rust (overlay.rs) + 28 JS (`node tests/ui.test.mjs`) = 47 Rust + 28 JS total

---

## Sprint 5 — Hotkeys & Tray (done)

- **hotkeys.rs**: `to_tauri_accelerator()` (Electron→Tauri token normalization), `RapidPressGuard` (threshold=2, window=600ms, burst=12), `decide_toggle()` state machine — 16 unit tests
- **main.rs**: shortcut read from `config.json` `recordingShortcut` (fallback `Control+Shift+Space`), toggle → start/stop session via `toggle_pipeline()`, tray menu (Toggle Recording, Cancel, Quit) via `TrayIconBuilder` + `on_menu_event`
- **Rapid-press semantics**: Voicy constants ported verbatim from `dist/src/main/util/constants.js` (THRESHOLD=2, WINDOW=600ms); burst resets guard silently (no modal)
- **Single-flight**: `session::start_recording` errors unless Idle — no separate mutex needed
- **API details learned**: `on_shortcut` accepts `&str` via `TryInto<ShortcutWrapper>` (not `&String` — must pass `accel.as_str()`); tray uses `on_menu_event` (not `on_menu_item`); `MenuId` implements `AsRef<str>` + `PartialEq<&str>`; `MenuItemBuilder::with_id().build()`; async Tauri commands with `State` refs must return `Result`
- ADR-006: hotkey semantics & tray decisions
- Tests: 63 Rust + 34 JS total, clippy clean (`-D warnings`)

---

## Sprint 6 — Custom Modes & Sounds (done)

- **Custom modes**: digits 1-9 select/toggle user modes mid-recording (Voicy `custom-modes.js` semantics). `RecordingSession.selected_mode: Option<usize>`; resolved at stop into `Mode::Custom` + `customPrompt` for `final_init_payload`. Same digit twice deselects.
- **Digit lifecycle**: registered in `session::start_recording`, unregistered via `unregister_mode_shortcuts()` on stop/cancel — bare digits never steal typing outside a recording (matches Voicy register/unregister timing)
- **Central shortcut handler** (`Builder::with_handler`): one closure dispatches hotkey / Escape / digits by matching the `Shortcut` value (hotkey parsed via `Shortcut::from_str`, digits via `digit_index(Code::DigitN)`, Escape by key+empty mods). Replaced Sprint 5's per-shortcut `on_shortcut` closures
- **Overlay mode UI**: `voicy://modes` + `voicy://custom-mode` events → Voicy-style mode buttons above the waveform (key badge + title, `.selected` state); clickable via new `select_mode` command → same `select_custom_mode` path as the hotkey
- **sounds.rs**: fire-and-forget `mpv --no-video --really-quiet --no-terminal` playback of `assets/start-pop.mp3` / `stop-pop.mp3`, gated by `playSound` setting; `assets_dir()` resolves relative to exe
- **Window expand for mode buttons** (Voicy `expandRecordingWindowForCustomModes`): `start_recording` grows the overlay window by 42px per mode via `set_size(LogicalSize)`; shrink back to 420×120 on cancel and on the 2.5s auto-hide after done
- **Skipped (inactive in user settings)**: media pause (`pauseMediaWhileRecording: None`)
- **API notes**: `GlobalShortcutExt` is at `tauri_plugin_global_shortcut::GlobalShortcutExt` (not `tauri::plugin`); `Shortcut` is `Copy` (clippy forbids `.clone()`); `"1".parse::<Shortcut>()` works; `with_handler` fires for every registered shortcut
- ADR-007: custom modes & sound decisions
- Tests: 66 Rust + 45 JS (11 new mode-UI tests), clippy clean (`-D warnings`)

---

## Sprint 7 — Settings UI & Format Parity (done)

- **Protocol parity fix**: Voicy sends `mode:"format"` when `experimentalFeatures: true` and no custom mode is selected. `ws.rs::final_init_payload` now takes 5 params (mode, custom_prompt, format: Option<bool>, format_options, app_context). `session.rs::stop_recording` reads `experimentalFeatures` (default true), builds `formatOptions` (`{paragraphs, lists, removeFillers}` from settings), and passes them through. Extract-result semantics: format→`formatted||text`, custom→`customResult||text`, standard→`text`
- **fasterProcessing**: client-side only in Voicy (controls when audio is sent). We always stream → effectively always on, no protocol change
- **config.rs::merge_settings(patch)**: mirrors Voicy's per-key `settings.set()` — reads user-settings.json as raw `serde_json::Value`, merges patch keys, writes back (unknown fields preserved). Special case: `autoStopOnSilenceDurationMs == 300000` sets `autoStopOnSilence: false` (Voicy migration logic)
- **config.rs::set_recording_shortcut**: persists accelerator to config.json `recordingShortcut`
- **main.rs new commands**: `save_settings(patch)`, `set_shortcut(electron_accel)` (live hotkey swap via `CurrentHotkey(Arc<Mutex<Shortcut>>)` managed state — unregisters old, registers new), `open_settings`
- **Settings window**: declared in tauri.conf.json (560×680, hidden), opened via tray "Settings…" item. Raw HTML/CSS/JS, same design tokens as overlay (white cards, cyan `#20c4df`, no backdrop-filter)
- **settings.js**: loads `get_settings`+`get_config`, renders all toggles/selects/lists; toggle/select change → `save_settings` patch; custom modes CRUD (title input, prompt via `window.prompt`, delete); text replacements CRUD; shortcut capture via keydown → Electron accelerator → `set_shortcut`
- **API notes**: settings window is a normal focused window (unlike overlay `focus: false`), so webview keydown works for shortcut capture; `bool(v, def)` helper defaults match Voicy's settings store defaults (playSound=true, formatParagraphs=true, formatLists=true, formatRemoveFillers=false, experimentalFeatures=true)
- **FILE_LOCK test mutex**: tests that mutate user-settings.json/config.json on disk serialize via a static Mutex to avoid parallel-write races
- ADR-008: settings UI decisions
- Tests: 73 Rust + 45 overlay JS + 58 settings JS = 73 Rust + 103 JS total, clippy clean (`-D warnings`)

---

*Last updated: Rename Edit Mode → Rewrite Mode; configurable rewrite hotkey; settings window icon fix*