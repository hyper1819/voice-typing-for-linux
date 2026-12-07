# v0.1.10 — Esc-grab harden (bug: Esc stuck system-wide after cancel)

## Root-cause investigation (live on user's X11, Cinnamon/muffin)
- Reproduced with an Xlib key-probe window + xdotool XTEST on DISPLAY=:0.
  Confirmed: (1) no grab → focused window receives Esc; (2) during recording
  → Esc swallowed (grabbed); (3) after cancel → **still swallowed** (bug).
- Plugin internals (tauri-plugin-global-shortcut 2.3.2 → global-hotkey 0.8.0):
  register/unregister are symmetric XGrabKey/XUngrabKey over 4 NumLock/Caps
  combos on the root window, via a dedicated X11 events thread — the code path
  *should* release. The failure mode is therefore "silent" — the plugin's
  internal `is_registered` map can desync from the real X server grab state:
  - `unregister` returns Result that code swallowed with `let _ =`
  - manager `unregister` treats a dead events-thread as Ok (send+recv ignored)
- Harness gotcha: XTEST keys go to the *focused* window; an unfocused probe
  yields false "grabbed" readings. Verified probe focus before trusting output.

## Fix (committed, CI building)
`session::unregister_mode_shortcuts` — on every stop/cancel/error path:
1. Individual unregisters, unconditionally, logging failures (no is_registered
   trust — the map can be stale).
2. `gs.unregister_all()` brute-force — forces every grab through the plugin's
   X11 events thread → guaranteed XUngrabKey, e.g. Escape.
3. Re-register the two persistent desktop hotkeys (toggle + rewrite) read from
   `CurrentHotkey`/`CurrentRewriteHotkey` managed state, so normal desktop
   behavior is restored after the all-release.

Plus:
- `start_recording`: register Escape/digits unconditionally + log failures.
- Escape handler: logs each global Esc press + whether it cancels.
- `is_registered` no longer gates anything in session.rs.

## Verification to run after deploy
1. `RUST_LOG=info ~/bin/voicy-fast &`
2. toggle (Ctrl+Shift+Space) → Escape (cancel) → Escape again → expect:
   - log: `Global Esc press -> cancel? true` then unregister lines;
   - Esc works normally in other apps (no second-cancel, no dead Esc).
3. Repeat with silence auto-stop (default stop path) — same expectations.
4. Tray shows `Voicy Fast v0.1.10`.
