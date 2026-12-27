(() => {
  const D = window.SpeedCraftDefaults;
  let settings = D.deepClone(D.DEFAULT_SETTINGS);
  let activeTabId = null;
  let activeUrl = "";
  let activeHost = "";

  const els = {
    statusDot: document.getElementById("statusDot"),
    siteToggleBtn: document.getElementById("siteToggleBtn"),
    optionsBtn: document.getElementById("optionsBtn"),
    speedValue: document.getElementById("speedValue"),
    remainingValue: document.getElementById("remainingValue"),
    decBtn: document.getElementById("decBtn"),
    toggle1xBtn: document.getElementById("toggle1xBtn"),
    incBtn: document.getElementById("incBtn"),
    presetsBar: document.getElementById("presetsBar"),
    cinemaBtn: document.getElementById("cinemaBtn"),
    pipBtn: document.getElementById("pipBtn"),
    autoPipBtn: document.getElementById("autoPipBtn"),
    muteBtn: document.getElementById("muteBtn"),
    skipBtn: document.getElementById("skipBtn"),
    shotBtn: document.getElementById("shotBtn"),
    footerNote: document.getElementById("footerNote")
  };

  function sendToTab(msg, cb) {
    if (!activeTabId) return;
    chrome.tabs.sendMessage(activeTabId, msg, (res) => {
      if (chrome.runtime.lastError) {
        if (cb) cb(null);
        return;
      }
      if (cb) cb(res);
    });
  }

  function saveSettings(partial) {
    settings = D.mergeSettings({ ...settings, ...partial });
    chrome.storage.sync.set({ settings });
  }

  function renderPresets(currentSpeed) {
    els.presetsBar.textContent = "";
    const presets = settings.speedPresets || [1, 1.25, 1.5, 1.75, 2, 2.5, 3];
    presets.forEach((p) => {
      const btn = document.createElement("button");
      btn.textContent = `${p}`;
      if (Math.abs(currentSpeed - p) < 0.01) btn.classList.add("active");
      btn.addEventListener("click", () => applySpeed(p));
      els.presetsBar.appendChild(btn);
    });
  }

  function updateSiteButton() {
    const allowed = D.isUrlAllowed(activeUrl, settings);
    els.statusDot.classList.toggle("off", !allowed);
    els.siteToggleBtn.textContent = allowed ? "Site ON" : "Site OFF";
    els.siteToggleBtn.classList.toggle("active", allowed);
  }

  function applySpeed(val) {
    const next = Math.round(Math.min(16, Math.max(0.1, val)) * 100) / 100;
    const prev = settings.currentSpeed;
    const patch = { currentSpeed: next };
    if (next !== 1) patch.lastSpeed = next;
    else if (prev && prev !== 1) patch.lastSpeed = prev;
    saveSettings(patch);
    els.speedValue.textContent = `${next}x`;
    renderPresets(next);
    sendToTab({ type: "SET_SPEED", speed: next }, (res) => {
      if (res && res.remaining) els.remainingValue.textContent = res.remaining;
    });
  }

  function refreshStatus() {
    els.skipBtn.textContent = `Skip +${settings.skipIntroSeconds || 85}s`;
    els.autoPipBtn.classList.toggle("active", Boolean(settings.autoPip));
    updateSiteButton();

    sendToTab({ type: "GET_STATUS" }, (res) => {
      if (!res) {
        els.speedValue.textContent = `${settings.currentSpeed}x`;
        els.remainingValue.textContent = "No tab access";
        renderPresets(settings.currentSpeed);
        els.footerNote.textContent = activeHost || "Open a video page";
        return;
      }

      els.speedValue.textContent = `${res.speed}x`;
      els.remainingValue.textContent = res.hasVideo ? (res.remaining || "Live") : "No video";
      els.cinemaBtn.classList.toggle("active", Boolean(res.cinema));
      els.pipBtn.classList.toggle("active", Boolean(res.pip));
      els.muteBtn.classList.toggle("active", Boolean(res.muted));
      els.autoPipBtn.classList.toggle("active", Boolean(res.autoPip));
      renderPresets(res.speed);
      els.footerNote.textContent = res.active ? (res.host || "Active") : `Disabled on ${res.host || "this site"}`;
    });
  }

  els.decBtn.addEventListener("click", () => {
    const cur = parseFloat(els.speedValue.textContent) || settings.currentSpeed;
    applySpeed(cur - (settings.speedSmallStep || 0.25));
  });

  els.incBtn.addEventListener("click", () => {
    const cur = parseFloat(els.speedValue.textContent) || settings.currentSpeed;
    applySpeed(cur + (settings.speedSmallStep || 0.25));
  });

  els.toggle1xBtn.addEventListener("click", () => {
    const cur = parseFloat(els.speedValue.textContent) || settings.currentSpeed;
    if (Math.abs(cur - 1) > 0.01) {
      saveSettings({ lastSpeed: cur });
      applySpeed(1);
    } else {
      applySpeed(settings.lastSpeed && settings.lastSpeed !== 1 ? settings.lastSpeed : settings.defaultSpeed);
    }
  });

  els.cinemaBtn.addEventListener("click", () => {
    sendToTab({ type: "RUN_COMMAND", command: "cinema" }, (res) => {
      if (res) els.cinemaBtn.classList.toggle("active", Boolean(res.cinema));
    });
  });

  els.pipBtn.addEventListener("click", () => {
    sendToTab({ type: "RUN_COMMAND", command: "pip" }, (res) => {
      if (res) els.pipBtn.classList.toggle("active", Boolean(res.pip));
    });
  });

  els.autoPipBtn.addEventListener("click", () => {
    const next = !settings.autoPip;
    saveSettings({ autoPip: next });
    els.autoPipBtn.classList.toggle("active", next);
    els.footerNote.textContent = next ? "Auto-PiP enabled" : "Auto-PiP disabled";
  });

  els.muteBtn.addEventListener("click", () => {
    sendToTab({ type: "RUN_COMMAND", command: "mute" }, (res) => {
      if (res) els.muteBtn.classList.toggle("active", Boolean(res.muted));
    });
  });

  els.skipBtn.addEventListener("click", () => {
    sendToTab({ type: "RUN_COMMAND", command: "skipIntro" });
  });

  els.shotBtn.addEventListener("click", () => {
    sendToTab({ type: "RUN_COMMAND", command: "screenshot" });
    els.footerNote.textContent = "Capturing frame...";
  });

  els.siteToggleBtn.addEventListener("click", () => {
    if (!activeHost) return;
    const disabled = new Set(settings.disabledHosts || []);
    if (disabled.has(activeHost)) {
      disabled.delete(activeHost);
      // If site wasn't in allowlist, add origin so toggle actually enables it
      const origin = (() => {
        try {
          return new URL(activeUrl).origin;
        } catch {
          return "";
        }
      })();
      const list = [...(settings.allowlist || [])];
      if (origin && list.length && !list.some((p) => activeUrl.startsWith(p))) {
        list.push(origin);
      }
      saveSettings({ disabledHosts: Array.from(disabled), allowlist: list });
    } else {
      disabled.add(activeHost);
      saveSettings({ disabledHosts: Array.from(disabled) });
    }
    setTimeout(refreshStatus, 60);
  });

  els.optionsBtn.addEventListener("click", () => {
    chrome.runtime.openOptionsPage();
  });

  chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
    const tab = tabs && tabs[0];
    activeTabId = tab?.id ?? null;
    activeUrl = tab?.url ?? "";
    try {
      activeHost = activeUrl ? new URL(activeUrl).hostname : "";
    } catch {
      activeHost = "";
    }

    chrome.storage.sync.get("settings", (res) => {
      settings = D.mergeSettings(res && res.settings);
      refreshStatus();
    });
  });
})();
