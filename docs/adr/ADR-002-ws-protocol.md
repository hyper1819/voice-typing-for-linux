# ADR-002: WebSocket Protocol — Port Verbatim from Voicy

**Status:** Accepted
**Date:** Sprint 0

## Context
Voicy streams PCM audio over WebSocket to its servers. Reverse-engineered from `base-session.js`, `ws-dispatch.js`, `streaming-session.js`.

## Protocol Specification

| Step | Detail |
|---|---|
| **Endpoint** | `wss://{region}.usevoicy.com/transcribe?api_key={key}[&language={lang}][&session_id={sid}]` |
| **Regions** | `eu` → eu.usevoicy.com, `us` → us.usevoicy.com |
| **API Key** | Via `VOICY_API_KEY` env var (ws.rs `api_key()`), empty default |
| **Audio format** | PCM16 LE, 16kHz, mono |
| **Chunk encoding** | Raw PCM16 LE bytes in **binary** frames, 1024 samples (64 ms) each — unencoded, as Voicy's worklet sends them |
| **Init message** | `{"type":"init","dictionary":str?,"distinctId":str?,"clientVersion":str?}` sent after open |
| **Audio messages** | Binary frames (see `Chunk encoding`) |
| **Chunk timing** | Chunks streamed live during recording; final init + `"done"` at stop; on any live failure, a fresh socket re-uploads the buffer |
| **End signal** | Literal string `"done"` |
| **Custom mode** | `{"init":{"mode":"custom","customPrompt":str,"format":bool,"formatOptions":obj}}` via `setMode()` |
| **Language** | Query param `language={code}` (omitted if "auto") |
| **Reconnect** | Up to MAX_RECONNECT_ATTEMPTS with RECONNECT_DELAY_MS between |
| **Batch fallback** | If WS fails, falls back to HTTP POST batch upload (`post-batch.js`) |

## Decision
Implement in Rust with `tokio-tungstenite`. Same message format, same query params, same init payload structure. Region read from config.json.

## Consequences
- ✅ Server sees identical client behavior — no API changes needed
- ✅ Custom modes, language, dictionary all work identically
- ⚠️ If Voicy changes protocol, we must update (but unlikely for a production API)
