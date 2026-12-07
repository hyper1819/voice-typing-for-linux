#![allow(dead_code)] // Tauri command wiring lands at end of Sprint 3
//! Paste & focus — ports Voicy's paste.js / paste-strategy.js / x11.js / text-replacements.js.
//!
//! Voicy's X11 flow (adapter.js timing):
//!   1. applyTextReplacements(transcript, settings.textReplacements)
//!   2. write result to clipboard
//!   3. wait attemptDelaysMs[0] = 40ms
//!   4. inject Ctrl+V (Ctrl+Shift+V when the focused window is a terminal)
//!   5. if preserveClipboard: after 1000ms, restore prior clipboard snapshot
//!      (only if the clipboard still contains the transcript we pasted)
//!
//! ADR-004: xdotool keystroke injection + xclip clipboard (X11).
//! Wayland fallback: wl-paste/wl-copy for clipboard when WAYLAND_DISPLAY is set.

use std::io::Write;
use std::process::{Command, Stdio};

/// True when running under a Wayland compositor (wl-paste/wl-copy available).
fn is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// Voicy capture.js timing: poll clipboard for up to 700ms after Ctrl+C.
const CAPTURE_POLL_TIMEOUT_MS: u64 = 700;
const CAPTURE_POLL_INTERVAL_MS: u64 = 50;

/// Voicy x11.js TERMINAL_CLASSES — focused terminals get Ctrl+Shift+V.
const TERMINAL_CLASSES: [&str; 10] = [
    "terminal", "konsole", "xterm", "rxvt", "foot",
    "alacritty", "tilix", "guake", "kitty", "wezterm",
];

/// Voicy adapter.js pasteTiming()
pub const PASTE_DELAY_MS: u64 = 40;
pub const CLIPBOARD_RESTORE_DELAY_MS: u64 = 1000;

#[derive(Debug, Clone)]
pub struct TextReplacement {
    pub find: String,
    pub replace: String,
}

/// Parse Voicy's user-settings.json `textReplacements` entries
/// ({id, find, replace}) — tolerates missing fields.
pub fn parse_replacements(values: &[serde_json::Value]) -> Vec<TextReplacement> {
    values
        .iter()
        .filter_map(|v| {
            let find = v.get("find")?.as_str()?.to_string();
            let replace = v.get("replace").and_then(|r| r.as_str()).unwrap_or("").to_string();
            Some(TextReplacement { find, replace })
        })
        .collect()
}

/// Port of Voicy's `$()` — escaped find term with word-boundary lookarounds.
/// Lookbehind only when the term starts with a word char; lookahead when it ends with one.
fn bounded_pattern(find: &str) -> String {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut p = String::new();
    if find.chars().next().is_some_and(is_word) {
        p.push_str(r"(?<![\p{L}\p{N}_])");
    }
    p.push_str(&fancy_regex::escape(find));
    if find.chars().next_back().is_some_and(is_word) {
        p.push_str(r"(?![\p{L}\p{N}_])");
    }
    p
}

/// Port of Voicy's `applyTextReplacements`:
/// case-insensitive, first rule wins per lowercased key, trailing `[,.]?` consumed.
pub fn apply_text_replacements(text: &str, rules: &[TextReplacement]) -> String {
    let active: Vec<&TextReplacement> = rules.iter().filter(|r| !r.find.is_empty()).collect();
    if active.is_empty() {
        return text.to_string();
    }
    // First-wins map keyed by lowercased find (JS Map insertion order semantics)
    let mut map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for r in &active {
        map.entry(r.find.to_lowercase()).or_insert_with(|| r.replace.clone());
    }
    let alts: Vec<String> = active.iter().map(|r| bounded_pattern(&r.find)).collect();
    let pattern = format!("(?i)({})[,.]?", alts.join("|"));
    let re = match fancy_regex::Regex::new(&pattern) {
        Ok(r) => r,
        Err(_) => return text.to_string(), // bad pattern → Voicy would throw; we degrade gracefully
    };
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for cap in re.captures_iter(text) {
        let Ok(cap) = cap else { break };
        let Some(m) = cap.get(0) else { continue };
        out.push_str(&text[last..m.start()]);
        let matched = cap.get(1).map(|g| g.as_str()).unwrap_or("");
        let rep = map
            .get(&matched.to_lowercase())
            .cloned()
            .unwrap_or_else(|| matched.to_string());
        out.push_str(&rep);
        last = m.end();
    }
    out.push_str(&text[last..]);
    out
}

/// Port of Voicy's `focusedWindowIsTerminal` class matching (lowercase contains).
pub fn is_terminal_class(class: &str) -> bool {
    let c = class.to_lowercase();
    TERMINAL_CLASSES.iter().any(|t| c.contains(t))
}

fn xdotool_output(args: &[&str]) -> Option<String> {
    let out = Command::new("xdotool").args(args).stderr(Stdio::null()).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Focused window class via X11 (Voicy x11.js uses XGetInputFocus + XGetClassHint).
/// getwindowfocus mirrors XGetInputFocus; falls back to the active window.
pub fn focused_window_class() -> Option<String> {
    let cls = xdotool_output(&["getwindowfocus", "getwindowclassname"])
        .or_else(|| xdotool_output(&["getactivewindow", "getwindowclassname"]));
    cls.filter(|s| !s.is_empty())
}

/// Read CLIPBOARD selection. Wayland: wl-paste; X11: xclip -o.
pub fn clipboard_read() -> Option<String> {
    let out = if is_wayland() {
        Command::new("wl-paste")
            .args(["--no-newline"])
            .stderr(Stdio::null())
            .output()
            .ok()?
    } else {
        Command::new("xclip")
            .args(["-selection", "clipboard", "-o"])
            .stderr(Stdio::null())
            .output()
            .ok()?
    };
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Write CLIPBOARD selection. Wayland: wl-copy; X11: xclip -i.
pub fn clipboard_write(text: &str) -> anyhow::Result<()> {
    let mut child = if is_wayland() {
        Command::new("wl-copy")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?
    } else {
        Command::new("xclip")
            .args(["-selection", "clipboard", "-i"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?
    };
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes())?;
    }
    child.wait()?;
    Ok(())
}

fn find_ydotool_socket() -> Option<String> {
    if let Ok(s) = std::env::var("YDOTOOL_SOCKET") {
        if std::path::Path::new(&s).exists() {
            return Some(s);
        }
    }
    if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
        let sock = format!("{}/.ydotool_socket", xdg);
        if std::path::Path::new(&sock).exists() {
            return Some(sock);
        }
    }
    if std::path::Path::new("/tmp/.ydotool_socket").exists() {
        return Some("/tmp/.ydotool_socket".into());
    }
    None
}

/// Inject Ctrl+V (or Ctrl+Shift+V in terminals).
/// Priority:
///   1. ydotool (works on Ubuntu GNOME Wayland, KDE Wayland, Sway, and X11)
///   2. wtype (native Wayland wlroots/KDE)
///   3. xdotool (X11 and XWayland apps)
/// Returns true if keystroke was injected, false if clipboard-only.
pub fn paste_keystroke(in_terminal: bool) -> bool {
    // 1. ydotool (Linux uinput — works everywhere including Ubuntu GNOME Wayland)
    // Linux keycodes: 29=LCtrl, 42=LShift, 47=V
    let ydo_args: Vec<&str> = if in_terminal {
        vec!["key", "29:1", "42:1", "47:1", "47:0", "42:0", "29:0"]
    } else {
        vec!["key", "29:1", "47:1", "47:0", "29:0"]
    };
    let mut ydo_cmd = Command::new("ydotool");
    ydo_cmd
        .args(&ydo_args)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(sock) = find_ydotool_socket() {
        ydo_cmd.env("YDOTOOL_SOCKET", sock);
    }
    if let Ok(st) = ydo_cmd.status() {
        if st.success() {
            return true;
        }
    }

    if is_wayland() {
        // 2. wtype (wlroots/KDE virtual keyboard)
        let wtype_args: Vec<&str> = if in_terminal {
            vec!["-M", "ctrl", "-M", "shift", "-P", "v", "-p", "v", "-m", "shift", "-m", "ctrl"]
        } else {
            vec!["-M", "ctrl", "-P", "v", "-p", "v", "-m", "ctrl"]
        };
        if let Ok(st) = Command::new("wtype")
            .args(&wtype_args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
        {
            if st.success() {
                return true;
            }
        }
    }

    // 3. xdotool (X11 or XWayland)
    let combo = if in_terminal { "ctrl+shift+v" } else { "ctrl+v" };
    if let Ok(st) = Command::new("xdotool")
        .args(["key", "--clearmodifiers", combo])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
    {
        return st.success();
    }
    false
}

/// Full paste sequence. Returns `(final_text, pasted_via_keystroke)`.
/// Never errors if clipboard write succeeds even when Wayland blocks key injection.
pub fn paste_text(
    text: &str,
    auto_paste: bool,
    preserve: bool,
    rules: &[TextReplacement],
) -> anyhow::Result<(String, bool)> {
    let out = apply_text_replacements(text, rules);
    let snapshot = if preserve && auto_paste {
        clipboard_read()
    } else {
        None
    };

    clipboard_write(&out)?;
    if !auto_paste {
        return Ok((out, false));
    }

    std::thread::sleep(std::time::Duration::from_millis(PASTE_DELAY_MS));
    let in_terminal = focused_window_class().is_some_and(|c| is_terminal_class(&c));
    let injected = paste_keystroke(in_terminal);

    if injected {
        if let Some(prev) = snapshot {
            let pasted = out.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(CLIPBOARD_RESTORE_DELAY_MS));
                if clipboard_read().as_deref() == Some(pasted.as_str()) {
                    let _ = clipboard_write(&prev);
                }
            });
        }
    }
    Ok((out, injected))
}

// ── Rewrite mode selection capture (Voicy capture.js) ──────────────────

/// Read the PRIMARY selection (mouse-highlighted text).
/// Wayland: wl-paste -p; X11: xclip -selection primary.
pub fn primary_selection_read() -> Option<String> {
    let out = if is_wayland() {
        Command::new("wl-paste")
            .args(["--primary", "--no-newline"])
            .stderr(Stdio::null())
            .output()
            .ok()?
    } else {
        Command::new("xclip")
            .args(["-selection", "primary", "-o"])
            .stderr(Stdio::null())
            .output()
            .ok()?
    };
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if text.trim().is_empty() { None } else { Some(text) }
}

/// Snapshot current clipboard content (Voicy captureClipboardSnapshot).
pub fn clipboard_snapshot() -> Option<String> {
    clipboard_read()
}

/// Restore the clipboard to a prior state (Voicy capture.js restore).
pub fn clipboard_restore(text: &str) {
    if text.is_empty() {
        // Voicy clears the clipboard when there was no prior content
        let _ = Command::new("xclip")
            .args(["-selection", "clipboard", "-i", "/dev/null"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    } else {
        let _ = clipboard_write(text);
    }
}

/// Capture the user's selected text for rewrite mode.
/// Order (Voicy capture.js):
///   1. Try X11 PRIMARY selection (mouse highlight, no clipboard touch)
///   2. Fallback: clear clipboard → simulate Ctrl+C → poll up to 700ms → restore
///
/// Returns (selected_text, pre-edit clipboard snapshot for restore).
pub fn capture_selection() -> (Option<String>, Option<String>) {
    let snapshot = clipboard_read();

    // 1. PRIMARY selection — zero side effects
    if let Some(text) = primary_selection_read() {
        return (Some(text), snapshot);
    }

    // 2. Ctrl+C fallback
    let _ = Command::new("xdotool")
        .args(["key", "--clearmodifiers", "ctrl+c"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    // Poll clipboard until non-empty or timeout (Voicy: 700ms, 50ms interval)
    let deadline = std::time::Instant::now()
        + std::time::Duration::from_millis(CAPTURE_POLL_TIMEOUT_MS);
    let mut captured: Option<String> = None;
    loop {
        if let Some(text) = clipboard_read() {
            if !text.trim().is_empty() {
                captured = Some(text);
                break;
            }
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(CAPTURE_POLL_INTERVAL_MS));
    }

    // Restore the clipboard to its pre-capture state
    match &snapshot {
        Some(prev) => clipboard_restore(prev),
        None => clipboard_restore(""),
    }

    (captured, snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(find: &str, replace: &str) -> TextReplacement {
        TextReplacement { find: find.into(), replace: replace.into() }
    }

    // --- text replacements (user's real rule: "best app ever" → "Voicy") ---
    #[test]
    fn replacement_applies_case_insensitively() {
        let out = apply_text_replacements("Best App Ever is great", &[rule("best app ever", "Voicy")]);
        assert_eq!(out, "Voicy is great");
    }

    #[test]
    fn replacement_consumes_trailing_punctuation() {
        let out = apply_text_replacements("it is the best app ever.", &[rule("best app ever", "Voicy")]);
        assert_eq!(out, "it is the Voicy"); // trailing "." consumed, matching Voicy
        let out2 = apply_text_replacements("the best app ever, honestly", &[rule("best app ever", "Voicy")]);
        assert_eq!(out2, "the Voicy honestly");
    }

    #[test]
    fn word_boundaries_prevent_partial_matches() {
        // 'e' follows the term → lookahead blocks
        assert_eq!(
            apply_text_replacements("best app everest", &[rule("best app ever", "Voicy")]),
            "best app everest"
        );
        // word char precedes → lookbehind blocks
        assert_eq!(
            apply_text_replacements("xbest app ever", &[rule("best app ever", "Voicy")]),
            "xbest app ever"
        );
    }

    #[test]
    fn multiple_rules_and_first_wins_key() {
        let rules = [rule("hello", "hi"), rule("HELLO", "nope"), rule("world", "earth")];
        let out = apply_text_replacements("hello world", &rules);
        assert_eq!(out, "hi earth"); // duplicate key: first rule wins
    }

    #[test]
    fn empty_rules_noop() {
        assert_eq!(apply_text_replacements("unchanged", &[]), "unchanged");
        assert_eq!(apply_text_replacements("unchanged", &[rule("", "x")]), "unchanged");
    }

    #[test]
    fn parse_rules_from_settings_shape() {
        let v: Vec<serde_json::Value> = serde_json::from_str(
            r#"[{"id":1784133147705,"find":"best app ever","replace":"Voicy"}]"#,
        ).unwrap();
        let rules = parse_replacements(&v);
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].find, "best app ever");
        assert_eq!(rules[0].replace, "Voicy");
    }

    // --- terminal detection ---
    #[test]
    fn terminal_class_detection() {
        assert!(is_terminal_class("kitty"));
        assert!(is_terminal_class("Alacritty"));
        assert!(is_terminal_class("org.gnome.Terminal"));
        assert!(is_terminal_class("konsole"));
        assert!(!is_terminal_class("firefox"));
        assert!(!is_terminal_class("Code"));
    }

    // --- live X11 integration (needs DISPLAY + xclip/xdotool) ---
    #[tokio::test]
    #[ignore]
    async fn clipboard_roundtrip_via_xclip() {
        let original = clipboard_read();
        let marker = format!("voicy-fast-test-{}", std::process::id());
        clipboard_write(&marker).expect("xclip write");
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert_eq!(clipboard_read().as_deref(), Some(marker.as_str()));
        // restore
        if let Some(prev) = original {
            clipboard_write(&prev).ok();
        }
    }

    #[tokio::test]
    #[ignore]
    async fn focused_window_class_readable() {
        let cls = focused_window_class();
        println!("focused window class: {:?}", cls);
        assert!(cls.is_some(), "xdotool should report a focused window class on X11");
    }

    /// E2E: paste "Voicy paste test <ts>" into whatever window is focused.
    /// Run manually: focus a text field, then
    ///   cargo test e2e_paste_keystroke -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn e2e_paste_keystroke() {
        let text = format!("Voicy paste test {}", std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_secs());
        let rules = [rule("voicy", "VOICY-FAST")];
        let (pasted, _) = paste_text(&text, true, true, &rules).expect("paste");
        println!("pasted: {:?}", pasted);
        assert!(pasted.contains("VOICY-FAST"));
    }

    /// E2E: capture selected text. Select some text in any app first, then:
    ///   cargo test capture_selection_test -- --ignored --nocapture
    #[tokio::test]
    #[ignore]
    async fn capture_selection_test() {
        let (sel, snap) = capture_selection();
        println!("captured selection: {:?}", sel);
        println!("clipboard snapshot: {:?}", snap);
        // Don't assert non-empty — depends on user's selection state
    }
}