#!/usr/bin/env bash
# Dual capture: our cpal pipeline vs ffmpeg/Pulse reference, same device, same moment.
# SPEAK LOUDLY during the 8-second window.
set -u
SRC="alsa_input.pci-0000_00_1f.3.analog-stereo"
DIR="$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:$PATH"

OLD_VOL=$(pactl get-source-volume "$SRC" 2>/dev/null | grep -oE '[0-9]+%' | head -1)
echo "🔊 mic volume was $OLD_VOL — raising to 80% for test"
pactl set-source-volume "$SRC" 80%

echo "🎤 DUAL CAPTURE — SPEAK LOUDLY NOW (8 seconds)..."
# Reference path: PulseAudio → ffmpeg resampler → 16k mono s16le
ffmpeg -hide_banner -loglevel error -f pulse -i "$SRC" -t 8 -ar 16000 -ac 1 -f s16le -y /tmp/voicy-ref-capture.pcm &
FF=$!
sleep 0.5

# Our path: cpal → our chunker (saves /tmp/voicy-e2e-capture.pcm)
cd "$DIR/src-tauri"
cargo test e2e_record_transcribe -- --ignored --nocapture 2>&1 | grep -vE "^\s*(Compiling|Downloaded|Downloading)"
wait $FF

echo ""
echo "=== capture files ==="
ls -la /tmp/voicy-ref-capture.pcm /tmp/voicy-e2e-capture.pcm 2>/dev/null
echo ""
echo "To transcribe the ffmpeg reference capture:"
echo "  VOICY_TEST_PCM=/tmp/voicy-ref-capture.pcm cargo test e2e_file_transcribe -- --ignored --nocapture"