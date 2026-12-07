// Voice Typing — Settings Window Controller

(function () {
  "use strict";

  var $ = function (id) { return document.getElementById(id); };
  var tauri = (typeof window !== "undefined" && window.__TAURI__) || null;
  var invoke = tauri && tauri.core ? tauri.core.invoke : function () { return Promise.resolve(); };

  var modelSelect = $("modelSelect");
  var modelDesc = $("modelDesc");
  var languageInput = $("languageInput");
  var liveCaptionsToggle = $("liveCaptionsToggle");
  var shortcutBtn = $("shortcutBtn");
  var shortcutLabel = $("shortcutLabel");
  var autoPasteToggle = $("autoPasteToggle");
  var preserveClipboardToggle = $("preserveClipboardToggle");
  var playSoundToggle = $("playSoundToggle");
  var fillersToggle = $("fillersToggle");
  var silenceSelect = $("silenceSelect");
  var audioPathInput = $("audioPathInput");
  var transcribeFileBtn = $("transcribeFileBtn");
  var fileTranscriptOut = $("fileTranscriptOut");
  var replacementList = $("replacementList");
  var addReplacementBtn = $("addReplacementBtn");
  var statusToast = $("statusToast");

  var settings = {};
  var models = [];
  var toastTimer = null;

  function toast(msg) {
    statusToast.textContent = msg || "Saved";
    statusToast.hidden = false;
    if (toastTimer) window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(function () { statusToast.hidden = true; }, 2200);
  }

  function formatAccel(accel) {
    return (accel || "Control+Shift+Space").replace(/Control\+/g, "Ctrl+");
  }

  function savePatch(patch) {
    return invoke("save_settings", { patch: patch }).then(function (updated) {
      if (updated) settings = updated;
      toast("Saved");
    }).catch(function (e) {
      toast("Error: " + e);
    });
  }

  function renderModels() {
    modelSelect.textContent = "";
    models.forEach(function (m) {
      var opt = document.createElement("option");
      opt.value = m.id;
      opt.textContent = m.id + " (" + m.sizeMb + " MB)" + (m.installed ? " ✓" : "");
      modelSelect.appendChild(opt);
    });
    if (settings.model) {
      modelSelect.value = settings.model;
    }
    var cur = models.find(function (m) { return m.id === modelSelect.value; });
    if (cur) modelDesc.textContent = cur.description;
  }

  function renderReplacements() {
    var list = Array.isArray(settings.textReplacements) ? settings.textReplacements : [];
    replacementList.textContent = "";
    list.forEach(function (item, idx) {
      var row = document.createElement("div");
      row.className = "list-row";
      var findInput = document.createElement("input");
      findInput.className = "input";
      findInput.placeholder = "Find phrase";
      findInput.value = item.find || "";
      var repInput = document.createElement("input");
      repInput.className = "input";
      repInput.placeholder = "Replace with";
      repInput.value = item.replace || "";
      var delBtn = document.createElement("button");
      delBtn.className = "btn btn-ghost";
      delBtn.textContent = "✕";
      delBtn.type = "button";

      var commit = function () {
        list[idx] = { id: item.id || String(idx), find: findInput.value, replace: repInput.value };
        savePatch({ textReplacements: list });
      };
      findInput.addEventListener("change", commit);
      repInput.addEventListener("change", commit);
      delBtn.addEventListener("click", function () {
        list.splice(idx, 1);
        savePatch({ textReplacements: list }).then(renderReplacements);
      });

      row.appendChild(findInput);
      row.appendChild(repInput);
      row.appendChild(delBtn);
      replacementList.appendChild(row);
    });
  }

  modelSelect.addEventListener("change", function () {
    var id = modelSelect.value;
    var cur = models.find(function (m) { return m.id === id; });
    if (cur) modelDesc.textContent = cur.description;
    toast("Loading " + id + "…");
    invoke("select_model", { modelId: id }).then(function () {
      toast("Model " + id + " ready");
      return invoke("list_models");
    }).then(function (m) {
      if (m) { models = m; renderModels(); }
    }).catch(function (e) {
      toast("Model error: " + e);
    });
  });

  languageInput.addEventListener("change", function () {
    savePatch({ recordingLanguage: languageInput.value.trim() || "en" });
  });
  liveCaptionsToggle.addEventListener("change", function () {
    savePatch({ liveCaptions: liveCaptionsToggle.checked });
  });
  autoPasteToggle.addEventListener("change", function () {
    savePatch({ autoPaste: autoPasteToggle.checked });
  });
  preserveClipboardToggle.addEventListener("change", function () {
    savePatch({ preserveClipboard: preserveClipboardToggle.checked });
  });
  playSoundToggle.addEventListener("change", function () {
    savePatch({ playSound: playSoundToggle.checked });
  });
  fillersToggle.addEventListener("change", function () {
    savePatch({ removeFillers: fillersToggle.checked });
  });
  silenceSelect.addEventListener("change", function () {
    savePatch({ autoStopOnSilenceDurationMs: Number(silenceSelect.value) });
  });

  // Shortcut capture
  var capturing = false;
  shortcutBtn.addEventListener("click", function () {
    capturing = true;
    shortcutLabel.textContent = "Press keys…";
  });
  window.addEventListener("keydown", function (ev) {
    if (!capturing) return;
    ev.preventDefault();
    if (["Control", "Shift", "Alt", "Meta"].indexOf(ev.key) !== -1) return;
    capturing = false;
    var parts = [];
    if (ev.ctrlKey) parts.push("Control");
    if (ev.altKey) parts.push("Alt");
    if (ev.shiftKey) parts.push("Shift");
    if (ev.metaKey) parts.push("Super");
    var k = ev.key === " " ? "Space" : ev.key.length === 1 ? ev.key.toUpperCase() : ev.key;
    parts.push(k);
    var accel = parts.join("+");
    shortcutLabel.textContent = formatAccel(accel);
    invoke("set_shortcut", { electronAccel: accel }).then(function () {
      toast("Shortcut updated");
    }).catch(function (e) {
      toast("Shortcut error: " + e);
    });
  });

  transcribeFileBtn.addEventListener("click", function () {
    var p = audioPathInput.value.trim();
    if (!p) return toast("Enter an audio file path");
    transcribeFileBtn.disabled = true;
    transcribeFileBtn.textContent = "Transcribing…";
    invoke("transcribe_audio_file", { path: p }).then(function (res) {
      fileTranscriptOut.value = res.text || "(no speech detected)";
      toast("Done in " + res.latencyMs + "ms (copied to clipboard)");
    }).catch(function (e) {
      toast("Error: " + e);
    }).finally(function () {
      transcribeFileBtn.disabled = false;
      transcribeFileBtn.textContent = "Transcribe";
    });
  });

  addReplacementBtn.addEventListener("click", function () {
    if (!Array.isArray(settings.textReplacements)) settings.textReplacements = [];
    settings.textReplacements.push({ id: String(Date.now()), find: "", replace: "" });
    renderReplacements();
  });

  // Boot
  Promise.all([
    invoke("get_settings").catch(function () { return {}; }),
    invoke("list_models").catch(function () { return []; })
  ]).then(function (res) {
    settings = res[0] || {};
    models = res[1] || [];
    shortcutLabel.textContent = formatAccel(settings.recordingShortcut);
    languageInput.value = settings.recordingLanguage || "en";
    liveCaptionsToggle.checked = settings.liveCaptions !== false;
    autoPasteToggle.checked = settings.autoPaste !== false;
    preserveClipboardToggle.checked = !!settings.preserveClipboard;
    playSoundToggle.checked = settings.playSound !== false;
    fillersToggle.checked = settings.removeFillers !== false;
    silenceSelect.value = String(settings.autoStopOnSilenceDurationMs || 300000);
    renderModels();
    renderReplacements();
  });
})();
