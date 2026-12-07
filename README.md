# Voice Typing for Linux

**Ultra-low-latency, 100% on-device AI Voice Typing & Speech Recognition popup for Ubuntu and Linux.**

Voice Typing brings a clean, lightweight floating dictation popup (inspired by Windows 11 Voice Typing) to Ubuntu (Wayland & X11) and other Linux distributions. Powered locally by **whisper.cpp** (`whisper-rs`) inside a native **Tauri 2** Rust binary, it transcribes speech entirely on-device—no cloud APIs, no internet required, and zero audio leaves your machine.

---

## Key Features

- **100% On-Device AI Speech Recognition**: Runs locally using `whisper.cpp` with native CPU (`AVX2` / `FMA`) acceleration and keeps the active model preloaded in RAM for sub-200ms transcription latency.
- **Minimal Floating Popup UI**: Compact, draggable, always-on-top widget with a Settings gear button, one-click blue Microphone button (with live audio-reactive halo), Help drawer, and Close-to-Tray button.
- **Real-Time Live Captions**: Streams partial transcription inside the popup while you speak.
- **Instant Auto-Paste (Wayland & X11)**: Copies transcribed text via `wl-copy` / `xclip` and pastes automatically (`wtype` / `ydotool` / `xdotool`) with terminal-aware `Ctrl+Shift+V` detection and optional clipboard preservation.
- **Audio File Transcription**: Transcribe pre-recorded `.wav`, `.mp3`, `.m4a`, `.ogg`, `.flac`, or `.webm` files completely offline.
- **Custom Text Replacements & Filler Removal**: Automatically strips `"um"`, `"uh"`, `"er"`, `"ah"` and applies custom phrase replacement rules before pasting.
- **System Tray & Global Shortcut**: Runs quietly in the system tray; trigger anytime with `Ctrl+Shift+Space` (configurable) or by clicking the tray icon.

---

## Use Cases

- Real-time dictation and voice-driven note-taking across any Linux app
- Accessibility and hands-free desktop typing
- Live captioning and quick transcription of recorded audio interviews or lectures

---

## Quick Install (Ubuntu / Debian / Fedora / Arch)

```bash
git clone https://github.com/hyper1819/voice-typing-for-linux.git
cd voice-typing-for-linux
chmod +x install.sh
./install.sh
```

Then launch **Voice Typing** from your desktop application menu or run:

```bash
~/.local/bin/voice-typing-for-linux
```

---

## Manual Build (Ubuntu)

```bash
sudo apt update && sudo apt install -y \
  build-essential pkg-config cmake clang libclang-dev \
  libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev \
  libasound2-dev wl-clipboard wtype xclip xdotool

cd src-tauri
RUSTFLAGS="-C target-cpu=native" cargo build --release
```

---

## On-Device Speech Models

Models are stored locally in `~/.local/share/voice-typing/models/` and can be switched anytime in **Settings**:

| Model | Size | Language | Latency (Ryzen/Core CPU) | Best For |
| :--- | :--- | :--- | :--- | :--- |
| `tiny.en` *(default)* | 75 MB | English | ~80–150 ms | Instant real-time voice typing |
| `base.en` | 142 MB | English | ~200–350 ms | Balanced speed & accuracy |
| `small.en` | 466 MB | English | ~500–900 ms | High-accuracy dictation & files |
| `tiny` | 75 MB | 99 languages | ~100–180 ms | Fast multilingual dictation |
| `base` | 142 MB | 99 languages | ~250–400 ms | Balanced multilingual |
| `small` | 466 MB | 99 languages | ~600–1000 ms | High-accuracy multilingual |

---

## Default Shortcuts

| Action | Shortcut |
| :--- | :--- |
| Toggle Voice Typing | `Ctrl + Shift + Space` |
| Cancel Recording | `Esc` |

---

## Configuration Paths

- **Settings:** `~/.config/voice-typing/settings.json`
- **Local Models:** `~/.local/share/voice-typing/models/`

---

## License

[MIT](LICENSE)
