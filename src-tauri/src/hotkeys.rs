#![allow(dead_code)]
//! Hotkey semantics — port of Voicy's `main/shortcuts/recording.js`.
//!
//! Voicy constants (dist/src/main/util/constants.js):
//!   RAPID_PRESS_THRESHOLD = 2, RAPID_PRESS_WINDOW = 600ms → suppress
//!   Burst = 12+ presses inside that same window (its 3s check is vacuous
//!   because the history is filtered to 600ms before counting).
//!
//! Recording shortcut is a TOGGLE: press → start; press again → stop+process.

use std::collections::VecDeque;

pub const RAPID_PRESS_THRESHOLD: usize = 2;
pub const RAPID_PRESS_WINDOW_MS: u64 = 600;
pub const BURST_COUNT: usize = 12;

/// Monotonic-ish wall clock in ms (for press timestamps).
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Convert a Voicy/Electron accelerator string into Tauri's (global_hotkey)
/// accelerator format. Returns None for empty or malformed input.
///
/// Electron and Tauri share most tokens (Control, Shift, Alt, Space, F1…),
/// so this is normalization + a few renames:
///   Ctrl→Control, Meta/Command/Cmd→Super, Option→Alt, Esc→Escape
pub fn to_tauri_accelerator(electron: &str) -> Option<String> {
    let parts: Vec<&str> = electron.split('+').map(str::trim).collect();
    if parts.is_empty() || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    let mut out = Vec::with_capacity(parts.len());
    for part in parts {
        let token = match part.to_ascii_lowercase().as_str() {
            "commandorcontrol" | "cmdorctrl" => "CommandOrControl".to_string(),
            "control" | "ctrl" => "Control".to_string(),
            "shift" => "Shift".to_string(),
            "alt" | "option" => "Alt".to_string(),
            "super" => "Super".to_string(),
            "meta" | "command" | "cmd" | "win" | "windows" => "Super".to_string(),
            "esc" => "Escape".to_string(),
            "space" => "Space".to_string(),
            other => {
                if other.len() == 1 {
                    other.to_ascii_uppercase()
                } else if other.len() > 1
                    && other.starts_with('f')
                    && other[1..].chars().all(|c| c.is_ascii_digit())
                {
                    format!("F{}", &other[1..])
                } else {
                    // Unknown tokens (e.g. MediaPlayPause) pass through —
                    // Tauri rejects them at registration time.
                    part.to_string()
                }
            }
        };
        out.push(token);
    }
    Some(out.join("+"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RapidVerdict {
    Allowed,
    /// ≥ RAPID_PRESS_THRESHOLD presses inside the window — suppress.
    Rapid,
    /// ≥ BURST_COUNT presses inside the window — suppress + reset history.
    Burst,
}

/// Sliding-window rapid-press detector (Voicy `isRapidShortcutPress`).
#[derive(Debug, Default)]
pub struct RapidPressGuard {
    history: VecDeque<u64>,
}

impl RapidPressGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a press at `now_ms` and return whether it should act.
    pub fn check(&mut self, now_ms: u64) -> RapidVerdict {
        self.history.push_back(now_ms);
        // Voicy keeps entries where (now - t) <= WINDOW.
        while let Some(&oldest) = self.history.front() {
            if now_ms.saturating_sub(oldest) > RAPID_PRESS_WINDOW_MS {
                self.history.pop_front();
            } else {
                break;
            }
        }
        if self.history.len() >= BURST_COUNT {
            self.history.clear();
            RapidVerdict::Burst
        } else if self.history.len() >= RAPID_PRESS_THRESHOLD {
            RapidVerdict::Rapid
        } else {
            RapidVerdict::Allowed
        }
    }

    pub fn reset(&mut self) {
        self.history.clear();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    Start,
    Stop,
    Ignore,
}

/// Voicy toggle semantics: idle→start, recording→stop; rapid/burst suppressed.
/// While Processing, Voicy would start a fresh recording; we ignore until the
/// current one finishes (simpler state machine — revisit if users race it).
pub fn decide_toggle(state: crate::session::SessionState, verdict: RapidVerdict) -> HotkeyAction {
    if verdict != RapidVerdict::Allowed {
        return HotkeyAction::Ignore;
    }
    match state {
        crate::session::SessionState::Idle => HotkeyAction::Start,
        crate::session::SessionState::Recording => HotkeyAction::Stop,
        crate::session::SessionState::Processing => HotkeyAction::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionState;

    // --- accelerator conversion ---

    #[test]
    fn passthrough_standard_voicy_shortcut() {
        assert_eq!(
            to_tauri_accelerator("Control+Shift+Space").as_deref(),
            Some("Control+Shift+Space")
        );
    }

    #[test]
    fn ctrl_and_case_normalized() {
        assert_eq!(
            to_tauri_accelerator("ctrl+shift+z").as_deref(),
            Some("Control+Shift+Z")
        );
    }

    #[test]
    fn meta_and_command_map_to_super() {
        assert_eq!(
            to_tauri_accelerator("Meta+Space").as_deref(),
            Some("Super+Space")
        );
        assert_eq!(to_tauri_accelerator("Command+T").as_deref(), Some("Super+T"));
    }

    #[test]
    fn option_maps_to_alt_esc_to_escape() {
        assert_eq!(
            to_tauri_accelerator("Option+Esc").as_deref(),
            Some("Alt+Escape")
        );
    }

    #[test]
    fn fkeys_normalized() {
        assert_eq!(to_tauri_accelerator("f9").as_deref(), Some("F9"));
    }

    #[test]
    fn empty_and_malformed_rejected() {
        assert_eq!(to_tauri_accelerator(""), None);
        assert_eq!(to_tauri_accelerator("Control+"), None);
        assert_eq!(to_tauri_accelerator("+Space"), None);
    }

    // --- rapid-press guard ---

    #[test]
    fn first_press_allowed() {
        let mut g = RapidPressGuard::new();
        assert_eq!(g.check(0), RapidVerdict::Allowed);
    }

    #[test]
    fn second_press_within_window_is_rapid() {
        let mut g = RapidPressGuard::new();
        g.check(0);
        assert_eq!(g.check(100), RapidVerdict::Rapid);
    }

    #[test]
    fn press_after_window_allowed_again() {
        let mut g = RapidPressGuard::new();
        g.check(0);
        assert_eq!(g.check(601), RapidVerdict::Allowed);
    }

    #[test]
    fn boundary_exactly_600ms_still_rapid() {
        // Voicy keeps entries with delta <= 600ms.
        let mut g = RapidPressGuard::new();
        g.check(0);
        assert_eq!(g.check(600), RapidVerdict::Rapid);
    }

    #[test]
    fn twelve_presses_in_window_is_burst_then_resets() {
        let mut g = RapidPressGuard::new();
        let mut last = RapidVerdict::Allowed;
        for i in 0..12u64 {
            last = g.check(i * 40);
        }
        assert_eq!(last, RapidVerdict::Burst);
        // Burst clears history → next press is fresh.
        assert_eq!(g.check(12 * 40), RapidVerdict::Allowed);
    }

    #[test]
    fn reset_clears_history() {
        let mut g = RapidPressGuard::new();
        g.check(0);
        g.reset();
        assert_eq!(g.check(10), RapidVerdict::Allowed);
    }

    // --- toggle decision ---

    #[test]
    fn toggle_idle_starts() {
        assert_eq!(
            decide_toggle(SessionState::Idle, RapidVerdict::Allowed),
            HotkeyAction::Start
        );
    }

    #[test]
    fn toggle_recording_stops() {
        assert_eq!(
            decide_toggle(SessionState::Recording, RapidVerdict::Allowed),
            HotkeyAction::Stop
        );
    }

    #[test]
    fn toggle_processing_ignores() {
        assert_eq!(
            decide_toggle(SessionState::Processing, RapidVerdict::Allowed),
            HotkeyAction::Ignore
        );
    }

    #[test]
    fn rapid_and_burst_ignore() {
        assert_eq!(
            decide_toggle(SessionState::Idle, RapidVerdict::Rapid),
            HotkeyAction::Ignore
        );
        assert_eq!(
            decide_toggle(SessionState::Recording, RapidVerdict::Burst),
            HotkeyAction::Ignore
        );
    }
}