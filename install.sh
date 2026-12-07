#!/usr/bin/env bash
set -euo pipefail

echo "=== Voice Typing for Linux — Installer ==="

install_deps_ubuntu() {
  sudo apt update
  sudo apt install -y \
    build-essential pkg-config cmake clang libclang-dev \
    libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev \
    libasound2-dev wl-clipboard ydotool wtype xclip xdotool

  # Configure uinput access for ydotool so auto-paste works on Ubuntu Wayland
  if [ ! -f /etc/udev/rules.d/80-uinput.rules ]; then
    echo 'KERNEL=="uinput", MODE="0660", GROUP="input", OPTIONS+="static_node=uinput"' | \
      sudo tee /etc/udev/rules.d/80-uinput.rules >/dev/null
    sudo udevadm control --reload-rules && sudo udevadm trigger || true
  fi
  sudo usermod -aG input "$USER" || true
  if [ -e /dev/uinput ]; then
    sudo chgrp input /dev/uinput && sudo chmod 0660 /dev/uinput || true
  fi
}

install_deps_fedora() {
  sudo dnf install -y \
    gcc gcc-c++ make cmake clang clang-devel pkgconf-pkg-config \
    webkit2gtk4.1-devel librsvg2-devel libayatana-appindicator-gtk3-devel \
    alsa-lib-devel wl-clipboard wtype xclip xdotool
}

install_deps_arch() {
  sudo pacman -S --needed --noconfirm \
    base-devel cmake clang webkit2gtk-4.1 librsvg libayatana-appindicator \
    alsa-lib wl-clipboard wtype xclip xdotool
}

if command -v apt >/dev/null 2>&1; then
  echo "[1/4] Installing Ubuntu/Debian dependencies..."
  install_deps_ubuntu
elif command -v dnf >/dev/null 2>&1; then
  echo "[1/4] Installing Fedora dependencies..."
  install_deps_fedora
elif command -v pacman >/dev/null 2>&1; then
  echo "[1/4] Installing Arch Linux dependencies..."
  install_deps_arch
else
  echo "Unsupported package manager. Install webkit2gtk-4.1, alsa, cmake, clang, and wl-clipboard/xclip manually."
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "[2/4] Installing Rust toolchain..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

echo "[3/4] Building Voice Typing (release + native CPU optimization)..."
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$SCRIPT_DIR/src-tauri"
RUSTFLAGS="-C target-cpu=native" cargo build --release

echo "[4/4] Installing binary, icon, and desktop launcher..."
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons/hicolor/256x256/apps"
cp "target/release/voice-typing-for-linux" "$HOME/.local/bin/voice-typing-for-linux"
chmod +x "$HOME/.local/bin/voice-typing-for-linux"
cp "icons/icon-256.png" "$HOME/.local/share/icons/hicolor/256x256/apps/voice-typing-for-linux.png"

cat <<EOF > "$HOME/.local/share/applications/voice-typing-for-linux.desktop"
[Desktop Entry]
Name=Voice Typing for Linux
Comment=Ultra-low-latency on-device Speech Recognition & Voice Typing
Exec=$HOME/.local/bin/voice-typing-for-linux
Icon=voice-typing-for-linux
Terminal=false
Type=Application
Categories=Utility;AudioVideo;Accessibility;
Keywords=voice;typing;dictation;speech;whisper;stt;
EOF

update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true

echo ""
echo "✓ Voice Typing for Linux installed!"
echo "  Launch from your App Menu ('Voice Typing for Linux') or run: ~/.local/bin/voice-typing-for-linux"
