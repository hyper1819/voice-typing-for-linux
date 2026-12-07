# ADR-008: Settings UI

**Status:** Accepted
**Sprint:** 7
**Date:** 2026-09-08

## Context

Voicy's settings window lets users change recording language, silence auto-stop duration, sound effects, clipboard preservation, experimental formatting, custom modes (CRUD), and text replacements (CRUD). voicy-fast needs a settings UI that writes to the same `~/.config/Voicy/user-settings.json` so both apps stay in sync.

The overlay is a frameless transparent always-on-top window. The settings window is a normal resizable window with standard chrome.

## Decision

### Window creation

Settings window declared statically in `tauri.conf.json` (`label: "settings"`, 560x680, `visible: false`, `url: "settings.html"`). Opened via tray menu "Settings..." item or `open_settings` command.

### Settings persistence

`save_settings(patch)` command calls `config::merge_settings(&patch)` which reads `user-settings.json` as `serde_json::Value`, merges the patch keys, writes back. Unknown fields are preserved. Special case: `autoStopOnSilenceDurationMs == 300000` sets `autoStopOnSilence: false`.

### Shortcut capture

Settings JS listens for keydown events when user clicks the shortcut button. Converts KeyboardEvent to Electron accelerator format then calls `set_shortcut` command which unregisters old hotkey, registers new one, persists to `config.json`. Bare modifiers are rejected.

### UI technology

Raw HTML/CSS/JS matching overlay design tokens: white cards on `#f4f4f5` background, cyan accent `#20c4df`, system-ui font, no backdrop-filter. Toggle switches use CSS-only slider pattern.

### Scope

Included: recording language, silence auto-stop, play sound, preserve clipboard, experimental features, format paragraphs/lists/fillers, custom modes CRUD, text replacements CRUD, shortcut display/capture.

Excluded: microphone volume, edit mode, MPRIS media pause, dictionary, auto-start on boot.

## Consequences

- Settings changes take effect immediately (hotkey swap is live, mode/format changes apply next recording)
- Both Voicy and voicy-fast read/write the same JSON files
- 45 settings UI tests validate rendering, CRUD operations, toggle patches, shortcut capture
- Config file mutations serialized via FILE_LOCK mutex in tests

</parameter>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

<tool_call>
</function>
</tool_call>

......