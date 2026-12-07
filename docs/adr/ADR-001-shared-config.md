# ADR-001: Share ~/.config/Voicy/ config directory with Electron Voicy

**Status:** Accepted
**Date:** Sprint 0

## Context
Voicy Electron stores all state in `~/.config/Voicy/` (config.json, user-settings.json, config.js). The user has Pro subscription, 1935 recordings history, custom modes (Prompt Optimizer, Bangla), and text replacements configured.

## Decision
voicy-fast reads and writes the SAME directory and files verbatim. No migration, no separate config dir.

## Consequences
- ✅ Zero setup: all existing modes/settings/shortcuts carry over instantly
- ✅ Can coexist with Electron Voicy (both read same files)
- ⚠️ Must preserve unknown JSON fields on write (serde flatten)
- ⚠️ If Voicy updates its config schema, we must handle gracefully (catch-all fields)
