#!/usr/bin/env bash
# Sprint 0 acceptance test — scaffold compiles, config parses, protocol correct
set -euo pipefail
cd "$(dirname "$0")/.."

echo "▶ 1. cargo check (compiles?)"
(cd src-tauri && cargo check 2>&1 | tail -3)

echo "▶ 2. cargo test (config + ws protocol)"
(cd src-tauri && cargo test -- --nocapture 2>&1 | grep -E 'test |running|result')

echo "▶ 3. config round-trip preserves fields"
(cd src-tauri && cargo test parses_real_config_roundtrip 2>&1 | grep -q 'test result: ok') && echo "  ✅ round-trip OK"

echo "▶ 4. custom modes present"
(cd src-tauri && cargo test parses_real_settings 2>&1 | grep -q 'test result: ok') && echo "  ✅ settings OK"

echo "▶ 5. ADRs exist"
test -f docs/adr/ADR-001-shared-config.md && test -f docs/adr/ADR-002-ws-protocol.md && echo "  ✅ ADRs OK"

echo ""
echo "🎉 Sprint 0 PASSED"
