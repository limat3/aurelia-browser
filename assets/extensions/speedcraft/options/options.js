(() => {
  const D = window.SpeedCraftDefaults;
  let settings = D.deepClone(D.DEFAULT_SETTINGS);
  let recordingId = null;

  const $ = (id) => document.getElementById(id);

  function showToast(msg) {
    const el = $("toast");
    el.textContent = msg;
    el.classList.add("show");
    clearTimeout(showToast._t);
    showToast._t = setTimeout(() => el.classList.remove("show"), 1800);
  }

  function renderForm() {
    $("enabled").checked = Boolean(settings.enabled);
    $("defaultSpeed").value = settings.defaultSpeed;
    $("speedSmallStep").value = settings.speedSmallStep;
    $("seekStep").value = settings.seekStep;
    $("volumeStep").value = settings.volumeStep;
    $("skipIntroSeconds").value = settings.skipIntroSeconds;
    $("cinemaOpacity").value = settings.cinemaOpacity;
    $("speedPresets").value = (settings.speedPresets || []).join(", ");

    $("scrollSpeedEnabled").checked = Boolean(settings.scrollSpeedEnabled);
    $("mouseScrollStep").value = settings.mouseScrollStep;

    $("fsTransitionEnabled").checked = Boolean(settings.fullscreenTransition?.enabled);
    $("fsTransitionSpeed").value = settings.fullscreenTransition?.speed || "auto";
    $("autoPip").checked = Boolean(settings.autoPip);
    $("hideShorts").checked = Boolean(settings.hideShorts);

    $("osdEnabled").checked = Boolean(settings.osd?.enabled);
    $("osdShowRemaining").checked = Boolean(settings.osd?.showRemainingTime);
    $("osdScale").value = settings.osd?.scale ?? 0.74;
    $("osdOffset").value = settings.osd?.offset ?? 0;
    $("osdRounding").value = settings.osd?.rounding ?? 0;
    $("osdDuration").value = settings.osd?.durationMs ?? 1400;

    $("allowlist").value = (settings.allowlist || []).join("\n");
    renderKeybinds();
  }

  function renderKeybinds() {
    const container = $("keybindsList");
    container.textContent = "";
    (settings.keybinds || []).forEach((kb) => {
      const row = document.createElement("div");
      row.className = "kb-row";

      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.checked = Boolean(kb.enabled);
      cb.addEventListener("change", () => {
        kb.enabled = cb.checked;
      });

      const label = document.createElement("span");
      label.textContent = kb.label || kb.id;

      const btn = document.createElement("button");
      btn.className = "kb-btn";
      btn.textContent = recordingId === kb.id ? "Press key..." : D.formatKeybind(kb);
      if (recordingId === kb.id) btn.classList.add("recording");
      btn.addEventListener("click", () => {
        recordingId = recordingId === kb.id ? null : kb.id;
        renderKeybinds();
      });

      row.appendChild(cb);
      row.appendChild(label);
      row.appendChild(btn);
      container.appendChild(row);
    });
  }

  window.addEventListener("keydown", (e) => {
    if (!recordingId) return;
    if (["ShiftLeft", "ShiftRight", "ControlLeft", "ControlRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight"].includes(e.code)) {
      return;
    }
    e.preventDefault();
    e.stopPropagation();

    const kb = (settings.keybinds || []).find((k) => k.id === recordingId);
    if (!kb) return;

    if (e.code === "Escape") {
      recordingId = null;
      renderKeybinds();
      return;
    }

    if (e.code === "Backspace" || e.code === "Delete") {
      kb.code = "";
      kb.shiftKey = false;
      kb.ctrlKey = false;
      kb.altKey = false;
      kb.metaKey = false;
    } else {
      kb.code = e.code;
      kb.shiftKey = e.shiftKey;
      kb.ctrlKey = e.ctrlKey;
      kb.altKey = e.altKey;
      kb.metaKey = e.metaKey;
    }

    recordingId = null;
    renderKeybinds();
  });

  function readForm() {
    const presets = $("speedPresets")
      .value.split(",")
      .map((s) => parseFloat(s.trim()))
      .filter((n) => Number.isFinite(n) && n >= 0.1 && n <= 16);

    const allowlist = $("allowlist")
      .value.split("\n")
      .map((s) => s.trim())
      .filter(Boolean);

    return D.mergeSettings({
      ...settings,
      enabled: $("enabled").checked,
      defaultSpeed: parseFloat($("defaultSpeed").value) || 1.75,
      speedSmallStep: parseFloat($("speedSmallStep").value) || 0.25,
      seekStep: parseInt($("seekStep").value, 10) || 5,
      volumeStep: parseFloat($("volumeStep").value) || 0.2,
      skipIntroSeconds: parseInt($("skipIntroSeconds").value, 10) || 85,
      cinemaOpacity: Math.min(0.98, Math.max(0.1, parseFloat($("cinemaOpacity").value) || 0.85)),
      speedPresets: presets.length ? presets : D.DEFAULT_SETTINGS.speedPresets,
      scrollSpeedEnabled: $("scrollSpeedEnabled").checked,
      mouseScrollStep: parseFloat($("mouseScrollStep").value) || 0.25,
      fullscreenTransition: {
        enabled: $("fsTransitionEnabled").checked,
        speed: $("fsTransitionSpeed").value || "auto"
      },
      autoPip: $("autoPip").checked,
      hideShorts: $("hideShorts").checked,
      osd: {
        ...settings.osd,
        enabled: $("osdEnabled").checked,
        showRemainingTime: $("osdShowRemaining").checked,
        scale: parseFloat($("osdScale").value) || 0.74,
        offset: parseInt($("osdOffset").value, 10) || 0,
        rounding: parseInt($("osdRounding").value, 10) || 0,
        durationMs: parseInt($("osdDuration").value, 10) || 1400
      },
      allowlist
    });
  }

  $("saveBtn").addEventListener("click", () => {
    settings = readForm();
    chrome.storage.sync.set({ settings }, () => {
      showToast("Settings saved");
    });
  });

  $("resetBtn").addEventListener("click", () => {
    if (!confirm("Reset all SpeedCraft settings to defaults?")) return;
    settings = D.deepClone(D.DEFAULT_SETTINGS);
    chrome.storage.sync.set({ settings }, () => {
      renderForm();
      showToast("Defaults restored");
    });
  });

  $("exportBtn").addEventListener("click", () => {
    const data = JSON.stringify(readForm(), null, 2);
    const blob = new Blob([data], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "speedcraft-settings.json";
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  });

  $("importBtn").addEventListener("click", () => $("importFile").click());
  $("importFile").addEventListener("change", (e) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = () => {
      try {
        const parsed = JSON.parse(String(reader.result));
        settings = D.mergeSettings(parsed);
        chrome.storage.sync.set({ settings }, () => {
          renderForm();
          showToast("Settings imported");
        });
      } catch {
        showToast("Invalid JSON file");
      }
    };
    reader.readAsText(file);
    e.target.value = "";
  });

  chrome.storage.sync.get("settings", (res) => {
    settings = D.mergeSettings(res && res.settings);
    renderForm();
  });
})();
