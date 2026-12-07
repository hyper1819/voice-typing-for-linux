#!/usr/bin/env bash
# Deterministic live-path E2E: route default input to the output MONITOR source,
# play known speech through the default sink, capture via our cpal pipeline,
# transcribe via WS. Proves mic->chunk->WS->transcript without a human present.
set -u
MIC_SRC="alsa_input.pci-0000_00_1f.3.analog-stereo"
MON_SRC="alsa_output.pci-0000_00_1f.3.analog-stereo.monitor"
AUDIO="/home/zer0/Downloads/Video Resume Beige.m4a"
export PATH="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:$PATH"

command -v ffplay >/dev/null || { echo "ffplay missing"; exit 1; }
cd "$(dirname "$0")/../src-tauri" || exit 1

echo "=== sink state ==="
pactl get-sink-volume @DEFAULT_SINK@ | head -1
pactl get-sink-mute @DEFAULT_SINK@

echo "=== routing default input -> monitor (electrical loopback) ==="
pactl set-default-source "$MON_SRC"
pactl get-default-source

echo "=== starting 5s capture test, playing speech after 1.2s ==="
cargo test e2e_record_transcribe -- --ignored --nocapture > /tmp/loopback-out.txt 2>&1 &
TEST_PID=$!
sleep 1.2
ffplay -nodisp -autoexit -loglevel error -t 6 "$AUDIO" >/dev/null 2>&1 &
PLAY_PID=$!
wait $TEST_PID
TEST_RC=$?
kill $PLAY_PID 2>/dev/null

echo "=== restoring default input -> mic ==="
pactl set-default-source "$MIC_SRC"
pactl get-default-source

echo "=== results ==="
grep -E "peak=|vad_kept|Transcript|protocol validated|capture saved" /tmp/loopback-out.txt
echo "test exit code: $TEST_RC"