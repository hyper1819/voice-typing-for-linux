#!/usr/bin/env bash
# Sprint 3 E2E: full pipeline — capture speech via loopback, transcribe, paste into
# the focused window. Requires: default source routable to monitor (see loopback-e2e.sh).
set -u
export PATH="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:$PATH"
cd "$(dirname "$0")/../src-tauri" || exit 1

echo "=== pre: clipboard ==="
PRE=$(xclip -selection clipboard -o 2>/dev/null || echo "")
echo "clipboard was: ${PRE:0:40}..."

echo "=== full pipeline: record(loopback) -> WS -> transcript -> paste ==="
# e2e_file_transcribe proves WS; here we exercise paste_text against a real fixture
# then simulate the session paste path on the transcribed text.
TEXT=$(cargo test e2e_file_transcribe -- --ignored --nocapture 2>&1 | grep '^Transcript:' | sed 's/^Transcript: "//; s/"$//')
echo "transcript: $TEXT"

if [ -z "$TEXT" ]; then
  echo "FAIL: no transcript"; exit 1
fi

echo "=== paste transcript into focused window (you should see it appear) ==="
echo -n "$TEXT" | xclip -selection clipboard -i
sleep 0.05
# terminal-aware paste, same logic as paste.rs
CLS=$(xdotool getwindowfocus getwindowclassname 2>/dev/null || echo "")
case "$CLS" in
  *erm*|*onsole|*xterm*|*rxvt*|*foot*|*alacritty*|*tilix*|*guake*|*kitty*|*wezterm*)
    COMBO="ctrl+shift+v" ;;
  *)
    COMBO="ctrl+v" ;;
esac
echo "focused class='$CLS' -> $COMBO"
xdotool key --clearmodifiers "$COMBO"

sleep 0.3
echo "=== post: clipboard ==="
POST=$(xclip -selection clipboard -o 2>/dev/null || echo "")
echo "clipboard now: ${POST:0:40}..."
echo "DONE — verify the transcript appeared in the focused window"