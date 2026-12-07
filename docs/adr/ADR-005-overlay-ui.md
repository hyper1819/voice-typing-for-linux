# ADR-005: UI Overlay — Raw Canvas Waveform + CSS State Machine

## Status
Accepted

## Context
Sprint 4 replaces the Electron recording window with a Tauri 2 transparent frameless overlay. The overlay must show: a live waveform during recording, a processing animation, and the final transcript. It must feel instant (<50 ms show/hide) and never block input to the underlying app.

Voicy's original implementation uses Electron's `BrowserWindow` with `transparent: true` and an `AnalyserNode` for frequency data. Our Rust pipeline already owns the audio; there is no Web Audio context in the renderer.

## Decision

### 1. Waveform: per-band RMS from Rust, canvas render in JS
- `overlay.rs::levels_from_chunk()` splits each 1024-sample PCM chunk into 32 bands and returns normalised RMS `[0.0, 1.0]`.
- Rust emits `voicy://levels` (~15.6 Hz) alongside the chunk drain loop.
- `overlay.js` draws 32 mirrored bars on a `<canvas>` with exponential smoothing (α = 0.3).

### 2. State machine: CSS classes on a single `#card` element
States: `idle → recording → processing → done`.  
Transitions set/unset classes; CSS handles all animation (transform + opacity only). No JS-driven per-frame CSS changes.

### 3. Processing animation: pure CSS keyframes
70 bars with staggered `animation-delay` (negative values) create the shimmer. No canvas redraws during processing.

### 4. No backdrop-filter
Voicy's own CSS comments warn: on a transparent window `backdrop-filter` samples nothing and wastes a composited surface per repaint. We use a semi-opaque gradient card instead.

### 5. Window management
- Pre-created at startup, `visible: false`, `alwaysOnTop: true`, `focus: false`.
- Show/hide via `window.show()` / `window.hide()` — no create/destroy overhead.
- Drag-to-move via `data-tauri-drag-region` + `core:window:allow-start-dragging`.
- `withGlobalTauri: true` so the renderer can call `__TAURI__.core.invoke` and `__TAURI__.event.listen` without an ES-module import.

### 6. Event flow
| Direction | Channel | Payload |
|---|---|---|
| Rust → JS | `voicy://state` | `"recording"` / `"processing"` / `"done"` / `"idle"` |
| Rust → JS | `voicy://levels` | `[f32; 32]` |
| Rust → JS | `voicy://result` | transcript string |
| JS → Rust | `invoke("cancel_recording")` | — |
| JS → Rust | `invoke("copy_result", {text})` | transcript string |
| JS → Rust | `invoke("finish_overlay")` | — (hides window) |

## Consequences
- **Positive**: zero-copy waveform data path; no bundler; canvas is GPU-accelerated; state transitions are declarative.
- **Positive**: `withGlobalTauri` avoids any `npm install` / build step for the renderer.
- **Negative**: `withGlobalTauri` exposes `__TAURI__` to any injected script — acceptable for a local-only utility with `csp: null` on a trusted origin.
- **Negative**: CSS-only processing animation is less flexible than a JS-driven one; acceptable trade-off for simplicity.

## Alternatives considered
- **SVG waveform**: unnecessary complexity for 32 bars; canvas is simpler and faster.
- **Web Audio AnalyserNode in renderer**: audio never enters the webview; would require a second capture pipeline.
- **Svelte/Solid component framework**: adds build step, bundle size, and runtime overhead for a single-card overlay.
