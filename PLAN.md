# Voicy-Fast — Master Plan
> Tauri 2 rewrite of Voicy's UI shell. Same backend protocol, same config files, ~10x faster.

---

## 1. Skill Usage Map (when to load which skill)

| SDLC Phase | Skill | Use Case |
|---|---|---|
| **Planning & Research** | `grill-with-docs` | ADR decisions (config sharing, protocol port, paste strategy). Maintains `docs/adr/` + `CONTEXT.md` glossary |
| | `agent-browser` | Research usevoicy.com docs, verify WS handshake headers, capture API behavior |
| **Architecture** | `improve-codebase-architecture` | Module depth review between sprints; ensures seams stay clean |
| **Implementation** | `tdd` | Red→green for: config parser, WS protocol, silence detector, paste pipeline, text replacements |
| | `ui-ux-pro-max` | Recording overlay + settings UI design (palette, spacing, animation timing) |
| | `frontend-design` | Distinctive visual identity for overlay — not generic Electron look |
| **Review** | `web-design-guidelines` | UI code audit against Web Interface Guidelines (a11y, interaction) |
| | `improve-codebase-architecture` | Post-sprint architecture review: shallow modules, seam violations |
| **Testing** | `tdd` | Integration test definitions, seam confirmation before writing tests |
| | `debugging-wizard` | Any failure: reproduce → isolate → hypothesize → fix → prevent. Mandatory for WS/paste bugs |
| **Coordination** | `herdr` | Multi-agent parallel work (e.g., one pane on Rust audio, one on UI HTML) |
| **Not used** | `supabase-postgres-best-practices` | No database in this project |
| | `find-skills` | Only if we hit a gap (e.g., need a packaging skill later) |

---

## 2. SDLC Lifecycle

```
Requirements → Design → Implementation → Testing → Deployment → Maintenance
     ↑_____________ Agile (2-week sprints) _____________↓
                  Scrum: backlog → sprint → review → retro
```

### Artifacts
| Artifact | Location |
|---|---|
| This plan | `~/Projects/voicy-fast/PLAN.md` |
| Domain glossary | `~/Projects/voicy-fast/CONTEXT.md` |
| ADRs | `~/Projects/voicy-fast/docs/adr/` |
| Test scripts | `~/Projects/voicy-fast/tests/` (bash + cargo test) |
| Sprint backlog | `~/Projects/voicy-fast/docs/backlog.md` |

---

## 3. Sprint Backlog (Scrum)

### Sprint 0 — Scaffold [1 session]
- [ ] `cargo tauri init` project structure
- [ ] Cargo.toml deps: tauri, cpal, tokio, tokio-tungstenite, zbus, serde, serde_json, base64, dirs
- [ ] tauri.conf.json: transparent frameless window, tray, global-shortcut plugin
- [ ] Config loader: read `~/.config/Voicy/config.json` + `user-settings.json` + `config.js`
- [ ] **Test:** config parse round-trip (TDD red→green)
- [ ] **ADR-001:** Share Voicy config dir (decision: read-only first, write later)

### Sprint 1 — Audio Pipeline [1 session]
- [ ] cpal mic capture (16kHz mono PCM, matching Voicy's worklet)
- [ ] Silence detector (port of `silence-detector.js`: RMS threshold + configurable duration)
- [ ] PCM → base64 chunk encoding (port of `blob-base64.js`)
- [ ] **Test:** silence detection unit tests, PCM encoding golden values
- [ ] **ADR-002:** Audio format (16kHz f32 → PCM16 LE, mono)

### Sprint 2 — WebSocket Protocol [1 session]
- [ ] Port `streaming-session.js` + `ws-dispatch.js` message format exactly
- [ ] tokio-tungstenite client → `wss://eu.usevoicy.com`
- [ ] Auth: apiKey header/query from config.js
- [ ] Streaming: send chunks, receive partial + final transcripts
- [ ] **Test:** mock WS server integration test; live smoke test script
- [ ] **ADR-003:** Protocol fidelity — replicate Electron's exact headers/UA

### Sprint 3 — Paste & Focus [1 session]
- [ ] xdotool type + xclip clipboard path (port of `paste.js` / `paste-strategy.js`)
- [ ] Clipboard save/restore (`preserveClipboard` setting)
- [ ] AT-SPI focused-app detection via zbus (port of `atspi.js`)
- [ ] **Test:** paste into xterm integration test (script: `tests/paste-test.sh`)
- [ ] **ADR-004:** Paste strategy (xdotool first, clipboard fallback)

### Sprint 4 — UI Overlay [1 session]
- [ ] Recording overlay: minimal HTML/CSS (waveform, status text, cancel/hide)
- [ ] Show/hide in <50ms (pre-created window, `show()`/`hide()`)
- [ ] Position near cursor (port of `bounds-calculator.js` logic)
- [ ] Result bubble (transcript preview before paste)
- [ ] **Skills:** `ui-ux-pro-max` + `frontend-design` for visual design
- [ ] **Test:** `tests/ui-smoke.sh` — window appears, element present, closes

### Sprint 5 — Hotkeys & Tray [1 session]
- [ ] Global shortcut: `Ctrl+Shift+Space` (record), `Ctrl+Shift+Z` (rewrite mode)
- [ ] System tray: start/stop recording, open settings, quit
- [ ] Autostart: write `~/.config/autostart/voicy-fast.desktop`
- [ ] **Test:** hotkey trigger → recording state change (integration)

### Sprint 6 — Feature Parity [1 session]
- [ ] Custom modes (read from user-settings.json, apply prompt to WS session)
- [ ] Text replacements (port of `text-replacements.js`)
- [ ] Sound effects (start-pop.mp3 / stop-pop.mp3)
- [ ] MPRIS media pause/resume via zbus
- [ ] Rewrite mode flow
- [ ] **Test:** text replacement unit tests; custom mode integration

### Sprint 7 — Settings UI [1 session]
- [ ] Single HTML page: all settings from user-settings.json
- [ ] Read/write via Tauri commands (Rust serde_json)
- [ ] **Skill:** `web-design-guidelines` review before merge
- [ ] **Test:** settings round-trip (change → save → reload → verify)

### Sprint 8 — Package & Ship [1 session]
- [ ] `cargo tauri build` → release binary
- [ ] AppImage wrapper script
- [ ] `tests/full-e2e.sh` — end-to-end: hotkey → record 3s → transcript → paste
- [ ] Performance benchmarks vs Electron (startup, RAM, hotkey latency)
- [ ] Install to `~/Applications/voicy-fast`

---

## 4. Testing Strategy

| Layer | Tool | Location |
|---|---|---|
| Unit (Rust) | `cargo test` | `src-tauri/src/**/mod.rs` `#[cfg(test)]` |
| Integration | `cargo test --features integration` | `src-tauri/tests/` |
| E2E scripts | bash | `tests/*.sh` |
| UI smoke | bash + xdotool | `tests/ui-smoke.sh` |
| WS protocol | mock server (tokio) | `src-tauri/tests/ws_mock.rs` |
| Perf | `hyperfine` | `tests/bench.sh` |

**Rule (TDD skill):** Every feature gets its test BEFORE implementation. One vertical slice per cycle. No horizontal "write all tests then all code."

**Rule (debugging-wizard):** Any bug gets: reproduce → isolate → hypothesis → fix → regression test. No guessing.

---

## 5. Definition of Done (per sprint)

1. All checklist items implemented
2. `cargo test` passes (0 failures)
3. `cargo clippy` clean (no warnings)
4. E2E script for that feature passes
5. ADR written if any architectural decision was made
6. CONTEXT.md updated if new domain terms introduced

---

## 6. Project Location

```
~/Projects/voicy-fast/          ← git repo
├── PLAN.md                     ← this file
├── CONTEXT.md                  ← domain glossary (grill-with-docs maintains)
├── docs/
│   ├── adr/                    ← architecture decision records
│   └── backlog.md              ← sprint tracking
├── src-tauri/                  ← Rust core
├── ui/                         ← HTML/CSS/JS (no bundler)
└── tests/                      ← bash E2E scripts
```

---

## 7. Execution Protocol

1. **Before each sprint:** load relevant skills per the map above
2. **During implementation:** TDD red→green, one slice at a time
3. **After each sprint:** `cargo clippy` + relevant test suite + commit
4. **Architecture review:** after Sprint 3 and Sprint 6, run `improve-codebase-architecture`
5. **UI review:** after Sprint 4 and Sprint 7, run `web-design-guidelines`
6. **Debugging:** any failure → load `debugging-wizard` methodology immediately
7. **Multi-agent:** if parallelizing (Rust + UI simultaneously), use `herdr` skill for coordination

---

*Generated: Sprint 0 ready to begin. Awaiting confirmation to scaffold.*
