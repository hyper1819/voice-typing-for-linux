// Sprint 4 UI tests — run in Node with a minimal DOM mock.
// Usage: node tests/ui.test.mjs   (or: npm run test:ui)
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { dirname, join } from "node:path";
import vm from "node:vm";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
let failures = 0;
function ok(cond, name) {
  if (cond) console.log("  ✓", name);
  else { failures++; console.error("  ✗ FAIL:", name); }
}
function section(s) { console.log("\n" + s); }

// ---------- minimal DOM mock ----------
function makeEl(id) {
  let _text = "";
  const el = {
    id,
    children: [],
    _classes: new Set(),
    dataset: {},
    style: {},
    get textContent() { return _text; },
    set textContent(v) { _text = String(v); if (_text === "") el.children.length = 0; },
    hidden: false,
    _listeners: {},
    get className() { return [...this._classes].join(" "); },
    set className(v) { this._classes = new Set(v.split(/\s+/).filter(Boolean)); },
    classList: {
      add(...c) { c.forEach((x) => el._classes.add(x)); },
      remove(...c) { c.forEach((x) => el._classes.delete(x)); },
      contains(c) { return el._classes.has(c); },
      toggle(c, force) {
        const on = force === undefined ? !el._classes.has(c) : !!force;
        if (on) el._classes.add(c); else el._classes.delete(c);
        return on;
      },
    },
    addEventListener(type, fn) { (el._listeners[type] ??= []).push(fn); },
    removeEventListener() {},
    appendChild(c) { el.children.push(c); return c; },
    getContext() {
      return {
        clearRect() {},
        fillRect() {},
        set fillStyle(_) {},
      };
    },
    getBoundingClientRect() { return { width: 280, height: 40 }; },
    click() { (el._listeners.click ?? []).forEach((f) => f({})); },
    offsetWidth: 280,
    offsetHeight: 40,
  };
  return el;
}

const ids = ["card", "modes", "status", "result", "hint", "cancelBtn", "hideBtn", "copyBtn", "waveform"];
const els = Object.fromEntries(ids.map((i) => [i, makeEl(i)]));
const keyListeners = [];

const ipcCalls = [];
const listenHandlers = {};
const timeouts = [];

const sandbox = {
  console,
  document: {
    getElementById: (id) => els[id] ?? null,
    createElement: (tag) => makeEl(tag),
    addEventListener: () => {},
  },
  window: {
    addEventListener: (type, fn) => { if (type === "keydown") keyListeners.push(fn); },
    removeEventListener: () => {},
    matchMedia: () => ({ matches: false }),
    setTimeout: (fn, ms) => { timeouts.push({ fn, ms }); return timeouts.length; },
    clearTimeout: () => {},
    __TAURI__: {
      event: {
        listen: (name, fn) => { listenHandlers[name] = fn; return Promise.resolve(() => {}); },
      },
      core: { invoke: (cmd, args) => { ipcCalls.push([cmd, args]); return Promise.resolve(); } },
      window: { getCurrentWindow: () => ({
        hide: () => { ipcCalls.push(["__window_hide"]); return Promise.resolve(); },
        startDragging: () => { ipcCalls.push(["__window_startDragging"]); return Promise.resolve(); },
      }) },
    },
  },
};
sandbox.globalThis = sandbox;
sandbox.window.VoicyOverlay = undefined;

const src = readFileSync(join(root, "ui", "overlay.js"), "utf8");
vm.runInNewContext(src, sandbox, { filename: "overlay.js" });
const VO = sandbox.window.VoicyOverlay;

// ---------- tests ----------
section("module contract");
ok(typeof VO.renderBars === "function", "renderBars exported");
ok(typeof VO.setState === "function", "setState exported");
ok(typeof VO.setLevels === "function", "setLevels exported");
ok(typeof VO.showResult === "function", "showResult exported");
ok(Array.isArray(VO.STATES) && VO.STATES.includes("recording"), "STATES exported");

section("initial state");
ok(els.card.classList.contains("idle"), "card starts idle");
ok(els.status.textContent.length > 0, "status has initial text");

section("renderBars");
{
  const bars = VO.renderBars([0.5, 1.0, 0.25], 7); // 7 bars → mirrored to 13
  ok(bars.length === 7, "renders requested bar count (32 on device, 7 in test)");
  ok(Math.abs(bars[3] - 1.0) < 0.01, "center bar = loudest level");
  ok(Math.abs(bars[2] - bars[4]) < 0.001, "symmetric mirror");
  ok(bars.every((b) => b >= 0 && b <= 1), "clamped to [0,1]");
  const smooth = VO.renderBars([1.0], 3, [0, 0, 0], 0.5);
  ok(smooth[1] < 1.0 && smooth[1] > 0.4, "smoothing damps jumps");
}

section("state transitions");
{
  VO.setState("recording");
  ok(els.card.classList.contains("recording"), "card enters recording");
  ok(!els.cancelBtn.hidden, "cancel visible while recording");
  ok(/listening|recording/i.test(els.status.textContent), "status says listening");

  VO.setState("processing");
  ok(els.card.classList.contains("processing"), "card enters processing");
  ok(els.cancelBtn.hidden, "cancel hidden while processing");

  VO.setState("idle");
  ok(els.card.classList.contains("idle"), "card returns to idle");
}

section("levels event");
{
  VO.setState("recording");
  ok(typeof listenHandlers["voicy://levels"] === "function", "levels listener registered");
  listenHandlers["voicy://levels"]({ payload: [0.1, 0.9, 0.4] });
  ok(els.waveform.dataset.active === "1", "waveform marked active on levels");
}

section("state + result events");
{
  ok(typeof listenHandlers["voicy://state"] === "function", "state listener registered");
  listenHandlers["voicy://state"]({ payload: "recording" });
  ok(els.card.classList.contains("recording"), "event switches to recording");

  ok(typeof listenHandlers["voicy://result"] === "function", "result listener registered");
  listenHandlers["voicy://result"]({ payload: "Hello world" });
  ok(els.result.textContent.includes("Hello world"), "result bubble shows transcript");
  ok(els.card.classList.contains("done"), "card enters done");
  ok(!els.copyBtn.hidden, "copy button visible on result");
}

section("keyboard: Escape cancels while recording");
{
  VO.setState("recording");
  ipcCalls.length = 0;
  keyListeners.forEach((fn) => fn({ key: "Escape" }));
  ok(ipcCalls.some(([c]) => c === "cancel_recording"), "Escape → cancel_recording");
  ok(els.card.classList.contains("idle"), "Escape returns card to idle");

  ipcCalls.length = 0;
  VO.setState("idle");
  keyListeners.forEach((fn) => fn({ key: "Escape" }));
  ok(!ipcCalls.some(([c]) => c === "cancel_recording"), "Escape ignored when not recording");
}

section("custom modes");
{
  ok(typeof VO.setModes === "function", "setModes exported");
  ok(typeof VO.setCustomMode === "function", "setCustomMode exported");
  ok(typeof listenHandlers["voicy://modes"] === "function", "modes listener registered");
  ok(typeof listenHandlers["voicy://custom-mode"] === "function", "custom-mode listener registered");

  VO.setState("recording");
  listenHandlers["voicy://modes"]({ payload: [{ title: "Prompt Optimizer" }, { title: "Bangla" }] });
  ok(els.modes.children.length === 2, "mode buttons rendered");
  ok(!els.modes.hidden, "modes visible while recording");
  ok(els.modes.children[0].children[1].textContent === "Prompt Optimizer", "mode title rendered");
  ok(els.modes.children[0].children[0].textContent === "1", "mode key badge rendered");

  // select mode 1 via event
  listenHandlers["voicy://custom-mode"]({ payload: { index: 1, title: "Bangla" } });
  ok(els.modes.children[1].classList.contains("selected"), "selected mode highlighted");
  ok(!els.modes.children[0].classList.contains("selected"), "other mode not highlighted");

  // New recording start: the backend's report wins over the stale highlight
  VO.setState("idle");
  VO.setState("recording");
  listenHandlers["voicy://modes"]({ payload: [{ title: "Prompt Optimizer" }, { title: "Bangla" }] });
  ok(els.modes.children.some((b) => b.classList.contains("selected")), "precondition: highlight survives a re-render");
  listenHandlers["voicy://custom-mode"]({ payload: null });
  ok(
    !els.modes.children.some((b) => b.classList.contains("selected")),
    "stale highlight cleared when backend reports no active mode"
  );
  listenHandlers["voicy://custom-mode"]({ payload: { index: 1, title: "Bangla" } });
  ok(
    els.modes.children[1].classList.contains("selected") &&
      els.modes.children.filter((b) => b.classList.contains("selected")).length === 1,
    "backend-reported sticky mode highlighted, and only it"
  );

  // deselect via null payload
  listenHandlers["voicy://custom-mode"]({ payload: null });
  ok(!els.modes.children.some((b) => b.classList.contains("selected")), "deselection clears highlight");

  // clicking a mode button invokes select_mode
  ipcCalls.length = 0;
  els.modes.children[0]._listeners.click.forEach((f) => f({}));
  ok(ipcCalls.some(([c, a]) => c === "select_mode" && a && a.index === 0), "mode click → select_mode");

  // modes hidden outside recording
  VO.setState("processing");
  ok(els.modes.hidden, "modes hidden while processing");
  VO.setState("idle");
}

section("buttons");
{
  ipcCalls.length = 0;
  els.cancelBtn.click();
  ok(ipcCalls.some(([c]) => c === "cancel_recording"), "cancel button → cancel_recording");

  ipcCalls.length = 0;
  els.hideBtn.click();
  ok(ipcCalls.some(([c]) => c === "__window_hide"), "hide button hides window");

  ipcCalls.length = 0;
  els.copyBtn.click();
  ok(ipcCalls.some(([c]) => c === "copy_result"), "copy button → copy_result");
}

section("drag region");
{
  ipcCalls.length = 0;
  (els.card._listeners.mousedown ?? []).forEach((fn) => fn({ target: els.card, button: 0 }));
  ok(ipcCalls.some(([c]) => c === "__window_startDragging"), "mousedown on card starts drag");
  ipcCalls.length = 0;
  (els.card._listeners.mousedown ?? []).forEach((fn) => fn({ target: els.cancelBtn, button: 0 }));
  ok(!ipcCalls.some(([c]) => c === "__window_startDragging"), "mousedown on button does not drag");
}

console.log(failures === 0 ? "\nALL UI TESTS PASSED" : `\n${failures} FAILURE(S)`);
process.exit(failures === 0 ? 0 : 1);