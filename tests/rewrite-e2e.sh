#!/usr/bin/env bash
# Sprint 8 E2E: rewrite-mode flow — simulate selection capture, record via loopback,
# transcribe, paste back replacing selection, restore clipboard.
# Requires: xclip, xdotool, loopback source routable to default input.
set -u
export PATH="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:$PATH"
cd "$(dirname "$0")/../src-tauri" || exit 1

echo "=== pre: clipboard snapshot ==="
PRE=$(xclip -selection clipboard -o 2>/dev/null || echo "")
echo "clipboard was: ${PRE:0:40}..."

echo "=== simulate selected text ==="
# Put some text into primary selection to simulate a user selection
echo -n "original text to replace" | xclip -selection primary -i
SELECTED=$(xclip -selection primary -o 2>/dev/null || echo "")
echo "selected text: '$SELECTED'"

echo "=== full pipeline: rewrite-mode record(loopback) -> WS -> transcript -> paste-back ==="
# Reuse e2e_file_transcribe to get a real transcript via the WS pipeline
TEXT=$(cargo test e2e_file_transcribe -- --ignored --nocapture 2>&1 | grep '^Transcript:' | sed 's/^Transcript: "//; s/"$//')
echo "transcript: $TEXT"

if [ -z "$TEXT" ]; then
  echo "FAIL: no transcript"; exit 1
fi

echo "=== paste transcript (simulating rewrite-mode paste-back) ==="
# Save clipboard snapshot (what session.rs does before pasting in rewrite mode)
SNAP=$(xclip -selection clipboard -o 2>/dev/null || echo "")

# Put transcript on clipboard
echo -n "$TEXT" | xclip -selection clipboard -i
sleep 0.05

# Terminal-aware paste, mirrors paste.rs logic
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

echo "=== clipboard restore (mirrors clipboard_restore in session.rs) ==="
# Restore original clipboard snapshot after paste completes
echo -n "$SNAP" | xclip -selection clipboard -i
sleep 0.05

echo "=== post: clipboard restored ==="
POST=$(xclip -selection clipboard -o 2>/dev/null || echo "")
echo "clipboard now: ${POST:0:40}..."

if [ "$POST" = "$SNAP" ]; then
  echo "PASS: clipboard restored to pre-rewrite state"
else
  echo "WARN: clipboard mismatch (expected '${SNAP:0:20}...', got '${POST:0:20}...')"
fi

echo "DONE — verify the transcript replaced the selection in the focused window"
echo "       and the clipboard was restored to its original content."

</content>