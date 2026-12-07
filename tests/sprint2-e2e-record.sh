#!/usr/bin/env bash
# Sprint 2 E2E: capture 3s from mic, transcribe, verify non-empty text
set -euo pipefail
cd "$(dirname "$0")/../src-tauri"
export PATH="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin:$PATH"
cargo test --quiet
cargo clippy --all-targets --quiet 2>&1 | grep -c '^error' && exit 1 || true
echo "E2E: record+transcribe test binary..."
cargo test e2e -- --nocapture --ignored 2>&1 | tail -20
echo "SPRINT 2 E2E PASS"
