//! Config module — stores Voice Typing settings in ~/.config/voice-typing/settings.json
//! and speech models in ~/.local/share/voice-typing/models/.
//! Auto-creates default configuration on first run so the app works out of the box.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSettings {
    #[serde(default = "default_shortcut")]
    pub recording_shortcut: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_language")]
    pub recording_language: String,
    #[serde(default = "default_true")]
    pub auto_paste: bool,
    #[serde(default)]
    pub preserve_clipboard: bool,
    #[serde(default = "default_true")]
    pub play_sound: bool,
    #[serde(default = "default_true")]
    pub live_captions: bool,
    #[serde(default = "default_true")]
    pub remove_fillers: bool,
    /// 0 or 300000 = disabled; otherwise milliseconds of silence before auto-stop
    #[serde(default = "default_silence_ms")]
    pub auto_stop_on_silence_duration_ms: u64,
    #[serde(default)]
    pub text_replacements: Vec<serde_json::Value>,
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn default_shortcut() -> String {
    "Control+Shift+Space".into()
}
fn default_model() -> String {
    "tiny.en".into()
}
fn default_language() -> String {
    "en".into()
}
fn default_true() -> bool {
    true
}
fn default_silence_ms() -> u64 {
    300_000
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            recording_shortcut: default_shortcut(),
            model: default_model(),
            recording_language: default_language(),
            auto_paste: true,
            preserve_clipboard: false,
            play_sound: true,
            live_captions: true,
            remove_fillers: true,
            auto_stop_on_silence_duration_ms: default_silence_ms(),
            text_replacements: Vec::new(),
            extra: serde_json::Map::new(),
        }
    }
}

pub fn config_dir() -> Result<PathBuf> {
    let base = dirs::config_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
        .context("no config dir")?;
    let dir = base.join("voice-typing");
    if !dir.exists() {
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    Ok(dir)
}

pub fn models_dir() -> Result<PathBuf> {
    let base = dirs::data_local_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join(".local/share")))
        .context("no data dir")?;
    let dir = base.join("voice-typing").join("models");
    if !dir.exists() {
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    Ok(dir)
}

pub fn settings_path() -> Result<PathBuf> {
    Ok(config_dir()?.join("settings.json"))
}

pub fn read_settings() -> Result<UserSettings> {
    let path = settings_path()?;
    if !path.exists() {
        let def = UserSettings::default();
        let _ = write_settings(&def);
        return Ok(def);
    }
    let raw = std::fs::read_to_string(&path)
        .with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_str(&raw).context("parsing settings.json")
}

pub fn write_settings(s: &UserSettings) -> Result<()> {
    let path = settings_path()?;
    let json = serde_json::to_string_pretty(s)?;
    std::fs::write(&path, json).context("writing settings.json")
}

pub fn merge_settings(patch: &serde_json::Value) -> Result<UserSettings> {
    let cur = read_settings().unwrap_or_default();
    let mut val = serde_json::to_value(&cur)?;
    let dst = val
        .as_object_mut()
        .context("settings must serialize as object")?;
    let src = patch
        .as_object()
        .context("settings patch must be a JSON object")?;
    for (k, v) in src {
        dst.insert(k.clone(), v.clone());
    }
    let updated: UserSettings = serde_json::from_value(val)?;
    write_settings(&updated)?;
    Ok(updated)
}

pub fn set_recording_shortcut(accel: &str) -> Result<()> {
    merge_settings(&serde_json::json!({ "recordingShortcut": accel })).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_roundtrip() {
        let s = UserSettings::default();
        assert_eq!(s.model, "tiny.en");
        assert_eq!(s.recording_language, "en");
        assert!(s.auto_paste);
        let json = serde_json::to_string(&s).unwrap();
        let parsed: UserSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.recording_shortcut, s.recording_shortcut);
    }
}
