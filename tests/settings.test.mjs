// Sprint 7 settings-window tests — run in Node with a minimal DOM mock.
// Usage: node tests/settings.test.mjs   (or: npm run test:settings)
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

// ---------- fixtures (mirror the real user-settings.json shape) ----------
const FIX_SETTINGS = {
  recordingLanguage: "en",
  playSound: true,
  preserveClipboard: false,
  autoStopOnSilenceDurationMs: 5000,
  experimentalFeatures: true,
  formatParagraphs: true,
  formatLists: true,
  formatRemoveFillers: false,
  customModes: [
    { id: 1, title: "Prompt Optimizer", prompt: "optimize" },
    { id: 2, title: "Bangla", prompt: "bangla" },
  ],
  textReplacements: [{ id: 1, find: "best app ever", replace: "Voicy" }],
};
const FIX_CONFIG = { recordingShortcut: "Ctrl+Shift+Space", voicyRegion: "eu" };

// ---------- minimal DOM mock ----------
function makeEl(tag) {
  let _text = "";
  const el = {
    tagName: String(tag).toUpperCase(),
    children: [],
    _classes: new Set(),
    value: "",
    checked: false,
    hidden: false,
    placeholder: "",
    type: "",
    style: {},
    get textContent() { return _text; },
    set textContent(v) { _text = String(v); if (_text === "") el.children.length = 0; },
    get className() { return [...this._classes].join(" "); },
    set className(v) { this._classes = new Set(v.split(/\s+/).filter(Boolean)); },
    classList: {
      add(...c) { c.forEach((x) => el._classes.add(x)); },
      remove(...c) { c.forEach((x) => el._classes.delete(x)); },
      contains(c) { return el._classes.has(c); },
    },
    _listeners: {},
    addEventListener(type, fn) { (el._listeners[type] ??= []).push(fn); },
    fire(type) { (el._listeners[type] ?? []).forEach((f) => f({ target: el })); },
    appendChild(c) { el.children.push(c); return c; },
    append(...nodes) { nodes.forEach((n) => el.children.push(n)); },
    setAttribute() {},
    click() { (el._listeners.click ?? []).forEach((f) => f({})); },
    focus() {},
    querySelectorAll(sel) {
      // Only supports ".class" selectors — enough for these tests.
      const cls = sel.startsWith(".") ? sel.slice(1) : null;
      const out = [];
      const walk = (n) => {
        for (const c of n.children ?? []) {
          if (cls && c._classes?.has(cls)) out.push(c);
          walk(c);
        }
      };
      walk(el);
      return out;
    },
  };
  return el;
}

const ids = [
  "shortcutBtn", "shortcutLabel", "rewriteShortcutBtn", "rewriteShortcutLabel",
  "languageInput", "playSoundToggle",
  "preserveClipboardToggle", "silenceSelect", "experimentalToggle",
  "paragraphsToggle", "listsToggle", "fillersToggle", "modeList",
  "replacementList", "addModeBtn", "addReplacementBtn",
];
const els = Object.fromEntries(ids.map((i) => [i, makeEl(i)]));
const docListeners = {};
const ipcCalls = [];
const responses = { get_settings: FIX_SETTINGS, get_config: FIX_CONFIG };

const sandbox = {
  console,
  Date,
  setTimeout,
  clearTimeout,
  document: {
    getElementById: (id) => els[id] ?? null,
    createElement: (tag) => makeEl(tag),
    addEventListener: (type, fn) => { (docListeners[type] ??= []).push(fn); },
  },
  window: {
    prompt: () => null,
    __TAURI__: {
      core: {
        invoke: (cmd, args) => {
          ipcCalls.push([cmd, args]);
          return Promise.resolve(responses[cmd] ?? {});
        },
      },
    },
  },
};
sandbox.globalThis = sandbox;

const src = readFileSync(join(root, "ui", "settings.js"), "utf8");
vm.runInNewContext(src, sandbox, { filename: "settings.js" });
const VS = sandbox.window.VoicySettings;
const flush = () => new Promise((r) => setTimeout(r, 0));
const lastPatch = () => {
  for (let i = ipcCalls.length - 1; i >= 0; i--) {
    if (ipcCalls[i][0] === "save_settings") return ipcCalls[i][1]?.patch;
  }
  return undefined;
};

// ---------- tests ----------
section("module contract");
ok(typeof VS === "object" && VS !== null, "VoicySettings exported");
ok(typeof VS.formatElectron === "function", "formatElectron exported");
ok(typeof VS.render === "function", "render exported");
ok(typeof VS._internal === "object", "_internal test handle exported");

section("initial load");
ok(ipcCalls.some(([c]) => c === "get_settings"), "load invokes get_settings");
ok(ipcCalls.some(([c]) => c === "get_config"), "load invokes get_config");
await flush();
ok(els.languageInput.value === "en", "load renders language input");
ok(els.shortcutLabel.textContent === "Ctrl+Shift+Space", "load renders shortcut label");

section("formatElectron (Electron accelerator format)");
ok(
  VS.formatElectron({ ctrlKey: true, shiftKey: true, key: " " }) === "Control+Shift+Space",
  "Ctrl+Shift+Space"
);
ok(VS.formatElectron({ ctrlKey: true, key: "a" }) === "Control+A", "letter uppercased");
ok(VS.formatElectron({ key: "Control" }) === null, "bare modifier rejected");
ok(
  VS.formatElectron({ altKey: true, metaKey: true, key: "x" }) === "Alt+Super+X",
  "Alt+Super ordering"
);

section("render (general)");
{
  VS._internal.settings = { ...FIX_SETTINGS };
  VS._internal.config = { ...FIX_CONFIG };
  VS.render();
  ok(els.playSoundToggle.checked === true, "playSound toggle reflects true");
  ok(els.preserveClipboardToggle.checked === false, "preserveClipboard reflects false");
  ok(els.silenceSelect.value === "5000", "silence duration select = 5000");
  ok(els.experimentalToggle.checked === true, "experimentalFeatures toggle true");
  ok(els.paragraphsToggle.checked === true, "formatParagraphs toggle true");
  ok(els.fillersToggle.checked === false, "formatRemoveFillers toggle false");
}

section("render (custom modes)");
{
  ok(els.modeList.children.length === 2, "two mode rows rendered");
  const row0 = els.modeList.children[0];
  ok(row0.children[0].textContent === "1", "first row key badge = 1");
  ok(els.modeList.children[1].children[0].textContent === "2", "second row key badge = 2");
  ok(row0.children[1].value === "Prompt Optimizer", "mode title input populated");
  VS._internal.settings.customModes = [];
  VS._internal.renderModes();
  ok(els.modeList.children.length === 1, "empty modes shows single message");
  ok(els.modeList.children[0].textContent.includes("No custom modes"), "empty message text");
  VS._internal.settings.customModes = FIX_SETTINGS.customModes;
}

section("render (text replacements)");
{
  VS._internal.renderReplacements();
  ok(els.replacementList.children.length === 1, "one replacement row rendered");
  const row = els.replacementList.children[0];
  ok(row.children[0].value === "best app ever", "find input populated");
  ok(row.children[2].value === "Voicy", "replace input populated");
  VS._internal.settings.textReplacements = [];
  VS._internal.renderReplacements();
  ok(els.replacementList.children[0].textContent.includes("No replacements"), "empty message text");
  VS._internal.settings.textReplacements = FIX_SETTINGS.textReplacements;
}

section("mode editing");
{
  VS.render();
  const before = ipcCalls.length;
  const row0 = els.modeList.children[0];
  row0.children[3].click(); // delete button
  ok(VS._internal.settings.customModes.length === 1, "delete removes the mode");
  ok(ipcCalls.length > before, "delete triggers save");
  ok(lastPatch()?.customModes?.length === 1, "patch contains remaining mode");

  VS._internal.settings.customModes = FIX_SETTINGS.customModes;
  VS.render();
  const titleInput = els.modeList.children[0].children[1];
  titleInput.value = "Renamed";
  titleInput.fire("change");
  ok(VS._internal.settings.customModes[0].title === "Renamed", "title change updates state");
  ok(lastPatch()?.customModes?.[0]?.title === "Renamed", "title change saved");

  const addBefore = VS._internal.settings.customModes.length;
  els.addModeBtn.click();
  ok(VS._internal.settings.customModes.length === addBefore + 1, "add mode appends");
  ok(lastPatch()?.customModes?.length === addBefore + 1, "add mode saved");
  VS._internal.settings.customModes = FIX_SETTINGS.customModes;
}

section("replacement editing");
{
  VS.render();
  const row = els.replacementList.children[0];
  row.children[0].value = "new find";
  row.children[0].fire("change");
  ok(VS._internal.settings.textReplacements[0].find === "new find", "find change updates state");
  ok(lastPatch()?.textReplacements?.[0]?.find === "new find", "find change saved");

  els.addReplacementBtn.click();
  ok(VS._internal.settings.textReplacements.length === 2, "add replacement appends");
  els.replacementList.children[1].children[3].click();
  ok(VS._internal.settings.textReplacements.length === 1, "delete replacement removes");
  VS._internal.settings.textReplacements = FIX_SETTINGS.textReplacements;
}

section("toggles & selects save patches");
{
  els.playSoundToggle.checked = false;
  els.playSoundToggle.fire("change");
  ok(lastPatch()?.playSound === false, "playSound patch sent");
  ok(VS._internal.settings.playSound === false, "playSound state updated");

  els.silenceSelect.value = "300000";
  els.silenceSelect.fire("change");
  ok(lastPatch()?.autoStopOnSilenceDurationMs === 300000, "silence duration patch sent");
  ok(VS._internal.settings.autoStopOnSilenceDurationMs === 300000, "silence state updated");
}

section("shortcut capture");
{
  VS._internal.config = { recordingShortcut: "Ctrl+Shift+Space" };
  els.shortcutBtn.click();
  ok(els.shortcutLabel.textContent.includes("Press"), "listening shows prompt text");
  ok(els.shortcutBtn.classList.contains("listening"), "listening class added");

  const kd = { ctrlKey: true, shiftKey: true, key: " ", preventDefault() {}, stopPropagation() {} };
  (docListeners.keydown ?? []).forEach((f) => f(kd));
  ok(els.shortcutLabel.textContent === "Control+Shift+Space", "captured combo displayed");
  ok(els.shortcutBtn.classList.contains("listening") === false, "listening class removed");
  const sc = ipcCalls.filter(([c]) => c === "set_shortcut").pop();
  ok(sc?.[1]?.electronAccel === "Control+Shift+Space", "set_shortcut invoked with accelerator");

  // Bare modifier should not end capture
  els.shortcutBtn.click();
  (docListeners.keydown ?? []).forEach((f) => f({ key: "Shift", preventDefault() {}, stopPropagation() {} }));
  ok(els.shortcutBtn.classList.contains("listening"), "bare modifier keeps listening");
}

section("rewrite shortcut capture");
{
  VS._internal.config = {
    recordingShortcut: "Ctrl+Shift+Space",
    editModeShortcut: "Control+Shift+Z",
  };
  VS.render();
  ok(
    els.rewriteShortcutLabel.textContent === "Control+Shift+Z",
    "render shows rewrite shortcut label"
  );
  els.rewriteShortcutBtn.click();
  ok(
    els.rewriteShortcutLabel.textContent.includes("Press"),
    "rewrite listening shows prompt text"
  );
  ok(
    els.rewriteShortcutBtn.classList.contains("listening"),
    "rewrite listening class added"
  );
  const kd = { ctrlKey: true, shiftKey: true, key: "z", preventDefault() {}, stopPropagation() {} };
  (docListeners.keydown ?? []).forEach((f) => f(kd));
  ok(
    els.rewriteShortcutLabel.textContent === "Control+Shift+Z",
    "captured rewrite combo displayed"
  );
  ok(
    els.rewriteShortcutBtn.classList.contains("listening") === false,
    "rewrite listening class removed"
  );
  const sc = ipcCalls.filter(([c]) => c === "set_rewrite_shortcut").pop();
  ok(sc?.[1]?.electronAccel === "Control+Shift+Z", "set_rewrite_shortcut invoked with accelerator");
}

// ---------- summary ----------
console.log("");
if (failures > 0) {
  console.error(`${failures} SETTINGS TEST(S) FAILED`);
  process.exit(1);
}
console.log("ALL SETTINGS TESTS PASSED");