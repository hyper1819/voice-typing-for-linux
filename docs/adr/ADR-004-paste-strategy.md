# ADR-004: Paste Strategy — xdotool keystroke + xclip clipboard

## Status
Accepted (Sprint 3)

## Context
Voicy's paste path (`paste.js` + `platform/linux/input.js` + `x11.js`):
1. Apply text replacements to transcript
2. Write result to clipboard
3. Wait 40ms (`attemptDelaysMs[0]`)
4. Inject Ctrl+V keystroke (Ctrl+Shift+V in terminals) via libXtst XTestFakeKeyEvent
5. If `preserveClipboard`: after 1000ms, restore prior clipboard **only if** it still contains the pasted transcript

## Decision
- **xdotool** for keystroke injection (`xdotool key --clearmodifiers ctrl+v` / `ctrl+shift+v`)
- **xclip** for clipboard read/write (`xclip -selection clipboard -o` / `-i`)
- Terminal detection via `xdotool getwindowfocus getwindowclassname` matched against Voicy's 10-class list
- Clipboard restore on detached OS thread (non-blocking, same as Voicy's setTimeout)
- Session calls paste only when transcript is non-empty

## Rejected alternatives
- **LibX11/libXtst FFI directly** (Voicy's approach via koffi): more work in Rust; xdotool already links libXtst
- **wl-copy/wl-paste** (Wayland): user is on X11 (`XDG_SESSION_TYPE=x11`); can add later
- **uinput** (Voicy's Wayland fallback): needs root/setup; unnecessary on X11
- **xdotool type**: slow for long text; clipboard+Ctrl+V is instant

## Consequences
- Runtime deps: `xdotool`, `xclip` (both present: `/usr/bin/xdotool` v4.20260303.1, `/usr/bin/xclip`)
- No native X11 crate needed — keeps binary small
- Wayland support deferred (would need wl-clipboard + portal keystroke injection)