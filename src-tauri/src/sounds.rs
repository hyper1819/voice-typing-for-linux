#![allow(dead_code)]
//! Sound effects — plays start/stop recording cues.
//! Voicy plays start-pop.mp3 on recording start, stop-pop.mp3 on stop.
//! We shell out to mpv (available on system) for zero-dependency playback.

use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Resolve the assets directory (relative to the executable in dev,
/// or bundled alongside in release).
fn assets_dir() -> PathBuf {
    // In dev: exe is at src-tauri/target/debug/voicy-fast → assets/ is 3 levels up
    if let Ok(exe) = std::env::current_exe() {
        let candidate = exe
            .parent().and_then(|p| p.parent()) // target/debug → target
            .and_then(|p| p.parent()) // target → src-tauri
            .and_then(|p| p.parent()) // src-tauri → project root
            .map(|p| p.join("assets"));
        if let Some(dir) = candidate {
            if dir.exists() {
                return dir;
            }
        }
    }
    // Fallback: next to exe
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("assets")))
        .unwrap_or_else(|| PathBuf::from("assets"))
}

/// Fire-and-forget: play an mp3 file without blocking.
fn play_async(path: &std::path::Path) {
    let _ = Command::new("mpv")
        .args(["--no-video", "--really-quiet", "--no-terminal"])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// Play the recording-start sound cue.
pub fn play_start() {
    let path = assets_dir().join("start-pop.mp3");
    if path.exists() {
        play_async(&path);
    }
}

/// Play the recording-stop sound cue.
pub fn play_stop() {
    let path = assets_dir().join("stop-pop.mp3");
    if path.exists() {
        play_async(&path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_dir_resolves() {
        let dir = assets_dir();
        // In test context the exe is in target/debug/deps, so 3 parents up
        // should reach the project root where assets/ lives.
        println!("assets_dir: {:?}", dir);
        // Just verify it doesn't panic; existence depends on cwd
    }

    #[test]
    fn play_functions_dont_panic() {
        // mpv may not find the file in test context — that's fine, no panic
        play_start();
        play_stop();
    }
}
