// Voice Typing floating popup controller

(function () {
  "use strict";

  var STATES = ["idle", "recording", "processing", "done"];
  var COMPACT_W = 256;
  var COMPACT_H = 152;
  var EXPANDED_H = 250;

  var $ = function (id) { return document.getElementById(id); };
  var popup = $("popup");
  var titlebar = $("titlebar");
  var closeBtn = $("closeBtn");
  var settingsBtn = $("settingsBtn");
  var micBtn = $("micBtn");
  var micHalo = $("micHalo");
  var helpBtn = $("helpBtn");
  var statusText = $("statusText");
  var copyBtn = $("copyBtn");
  var errorToast = $("errorToast");
  var helpDrawer = $("helpDrawer");
  var helpShortcut = $("helpShortcut");
  var helpModel = $("helpModel");
  var audioFileInput = $("audioFileInput");

  var tauri = (typeof window !== "undefined" && window.__TAURI__) || null;
  var invoke = tauri && tauri.core ? tauri.core.invoke : function () { return Promise.resolve(); };
  var win = tauri && tauri.window ? tauri.window.getCurrentWindow() : null;

  var state = "idle";
  var lastResult = "";
  var resetTimer = null;
  var errorTimer = null;
  var modelReady = false;
  var activeModel = "tiny.en";

  function setState(next) {
    if (STATES.indexOf(next) === -1) next = "idle";
    state = next;
    STATES.forEach(function (s) { popup.classList.remove(s); });
    popup.classList.add(next);
    copyBtn.hidden = next !== "done" || !lastResult;

    if (next === "recording") {
      statusText.textContent = "Listening…";
      micHalo.style.transform = "";
    } else if (next === "processing") {
      statusText.textContent = "Transcribing…";
      micHalo.style.transform = "";
    } else if (next === "idle") {
      statusText.textContent = modelReady ? "Ready · On-device" : "Loading model…";
      micHalo.style.transform = "";
    }
  }

  function onLevels(levels) {
    if (state !== "recording" || !Array.isArray(levels) || levels.length === 0) return;
    var peak = 0;
    for (var i = 0; i < levels.length; i++) {
      if (levels[i] > peak) peak = levels[i];
    }
    var scale = 0.96 + Math.min(0.45, peak * 1.4);
    micHalo.style.transform = "scale(" + scale.toFixed(3) + ")";
  }

  function onPartial(text) {
    if (state !== "recording" || !text) return;
    statusText.textContent = text;
  }

  function onResult(payload) {
    var text = payload && typeof payload === "object" ? payload.text || "" : String(payload || "");
    var latencyMs = payload && payload.latencyMs ? payload.latencyMs : null;
    var pasted = payload && payload.pasted;
    lastResult = text.trim();

    if (!lastResult) {
      statusText.textContent = "No speech detected";
      setState("idle");
      return;
    }

    var suffix = latencyMs !== null ? " (" + latencyMs + "ms)" : "";
    statusText.textContent = (pasted ? "Pasted: " : "Copied: ") + lastResult + suffix;
    setState("done");

    if (resetTimer) window.clearTimeout(resetTimer);
    resetTimer = window.setTimeout(function () {
      if (state === "done") {
        setState("idle");
      }
    }, 3200);
  }

  function showError(msg) {
    if (!errorToast) return;
    errorToast.textContent = msg || "Error";
    errorToast.hidden = false;
    if (errorTimer) window.clearTimeout(errorTimer);
    errorTimer = window.setTimeout(function () {
      errorToast.hidden = true;
    }, 4500);
  }

  // Dragging from titlebar or card background
  function enableDrag(el) {
    if (!el) return;
    el.addEventListener("mousedown", function (ev) {
      if (ev.button !== 0) return;
      if (ev.target && ev.target.closest("button, input, label")) return;
      if (win && win.startDragging) win.startDragging();
    });
  }
  enableDrag(titlebar);
  enableDrag(popup);

  closeBtn.addEventListener("click", function () {
    invoke("hide_overlay");
  });

  settingsBtn.addEventListener("click", function () {
    invoke("open_settings");
  });

  micBtn.addEventListener("click", function () {
    if (resetTimer) window.clearTimeout(resetTimer);
    invoke("toggle_recording").catch(function (err) {
      showError(String(err));
      setState("idle");
    });
  });

  copyBtn.addEventListener("click", function () {
    if (lastResult) {
      invoke("copy_result", { text: lastResult });
      statusText.textContent = "Copied to clipboard";
    }
  });

  helpBtn.addEventListener("click", function () {
    var opening = helpDrawer.hidden;
    helpDrawer.hidden = !opening;
    invoke("resize_overlay", {
      width: COMPACT_W,
      height: opening ? EXPANDED_H : COMPACT_H
    });
  });

  if (audioFileInput) {
    audioFileInput.addEventListener("change", function () {
      var file = audioFileInput.files && audioFileInput.files[0];
      if (!file) return;
      // In Tauri webviews on Linux, file.path or full path isn't exposed by standard File API;
      // prompt or pass file.path if available
      if (file.path) {
        setState("processing");
        invoke("transcribe_audio_file", { path: file.path })
          .then(function (res) {
            onResult({ text: res.text, latencyMs: res.latencyMs, pasted: false });
          })
          .catch(function (err) {
            showError(String(err));
            setState("idle");
          });
      } else {
        showError("Drop a file path or use WAV/MP3 path via Settings");
      }
      audioFileInput.value = "";
    });
  }

  window.addEventListener("keydown", function (ev) {
    if (ev.key === "Escape" && state === "recording") {
      setState("idle");
      invoke("cancel_recording");
    }
  });

  // Tauri events
  if (tauri && tauri.event && tauri.event.listen) {
    tauri.event.listen("vt://state", function (e) { setState(e.payload); });
    tauri.event.listen("vt://levels", function (e) { onLevels(e.payload); });
    tauri.event.listen("vt://partial", function (e) { onPartial(e.payload); });
    tauri.event.listen("vt://result", function (e) { onResult(e.payload); });
    tauri.event.listen("vt://error", function (e) { showError(e.payload); });
    tauri.event.listen("vt://model-status", function (e) {
      var p = e.payload || {};
      modelReady = !!p.ready;
      if (p.model) activeModel = p.model;
      helpModel.textContent = activeModel + " (Local AI)";
      if (state === "idle") {
        statusText.textContent = modelReady ? "Ready · On-device" : "Loading model…";
      }
    });
    tauri.event.listen("vt://model-progress", function (e) {
      var p = e.payload || {};
      if (state === "idle" && p.status === "downloading") {
        statusText.textContent = "Downloading " + p.model + " (" + (p.percent || 0) + "%)";
      }
    });
  }

  // Boot: read settings & model status
  Promise.all([
    invoke("get_settings").catch(function () { return null; }),
    invoke("get_model_status").catch(function () { return null; })
  ]).then(function (res) {
    var s = res[0];
    var m = res[1];
    if (s && s.recordingShortcut) {
      helpShortcut.textContent = s.recordingShortcut.replace(/Control\+/g, "Ctrl+");
    }
    if (m) {
      modelReady = !!m.ready;
      if (m.model) activeModel = m.model;
      helpModel.textContent = activeModel + " (Local AI)";
    }
    setState("idle");
  });
})();
