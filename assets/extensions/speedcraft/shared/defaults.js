(() => {
  const DEFAULT_ALLOWLIST = [
    "https://www.youtube.com",
    "https://www.netflix.com",
    "https://www.twitch.tv",
    "https://www.hulu.com",
    "https://www.disneyplus.com",
    "https://play.max.com",
    "https://www.amazon.com/gp/video",
    "https://www.primevideo.com",
    "https://tv.apple.com",
    "https://www.crunchyroll.com",
    "https://www.dailymotion.com",
    "https://www.bilibili.com",
    "https://vimeo.com"
  ];

  const DEFAULT_KEYBINDS = [
    { id: "speedDown", label: "Speed down", code: "KeyA", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "speedToggle", label: "Toggle 1x / last speed", code: "KeyS", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "speedUp", label: "Speed up", code: "KeyD", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "seekBack", label: "Seek backward", code: "KeyQ", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "seekForward", label: "Seek forward", code: "KeyE", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "volumeUp", label: "Volume up", code: "KeyW", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "volumeDown", label: "Volume down", code: "KeyX", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "mute", label: "Mute / unmute", code: "KeyM", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "fullscreen", label: "Fullscreen", code: "KeyF", shiftKey: true, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "pip", label: "Picture-in-Picture", code: "KeyG", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "cinema", label: "Cinema (darken page)", code: "KeyH", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "skipIntro", label: "Skip intro / sponsor", code: "Tab", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true },
    { id: "screenshot", label: "Screenshot (save + copy)", code: "KeyC", shiftKey: false, ctrlKey: false, altKey: false, metaKey: false, enabled: true }
  ];

  const DEFAULT_SETTINGS = {
    enabled: true,
    defaultSpeed: 1.75,
    currentSpeed: 1,
    lastSpeed: 1.75,
    speedSmallStep: 0.25,
    speedBigStep: 0.5,
    scrollSpeedEnabled: true,
    mouseScrollStep: 0.25,
    seekStep: 5,
    volumeStep: 0.2,
    skipIntroSeconds: 85,
    speedPresets: [1, 1.25, 1.5, 1.75, 2, 2.5, 3],
    osd: {
      enabled: true,
      position: "BL",
      offset: 0,
      scale: 0.74,
      rounding: 0,
      durationMs: 1400,
      showRemainingTime: true
    },
    fullscreenTransition: {
      enabled: true,
      speed: "auto" // "auto" | "fast" | "medium" | "slow"
    },
    autoPip: false,
    hideShorts: true,
    cinemaOpacity: 0.85,
    allowlist: [...DEFAULT_ALLOWLIST],
    disabledHosts: [],
    keybinds: DEFAULT_KEYBINDS.map((k) => ({ ...k }))
  };

  function deepClone(obj) {
    return JSON.parse(JSON.stringify(obj));
  }

  function mergeSettings(raw) {
    const base = deepClone(DEFAULT_SETTINGS);
    if (!raw || typeof raw !== "object") return base;

    const merged = {
      ...base,
      ...raw,
      osd: { ...base.osd, ...(raw.osd || {}) },
      fullscreenTransition: {
        ...base.fullscreenTransition,
        ...(raw.fullscreenTransition || {})
      },
      allowlist: Array.isArray(raw.allowlist) ? raw.allowlist : base.allowlist,
      disabledHosts: Array.isArray(raw.disabledHosts) ? raw.disabledHosts : base.disabledHosts,
      speedPresets: Array.isArray(raw.speedPresets) && raw.speedPresets.length
        ? raw.speedPresets
        : base.speedPresets
    };

    if (Array.isArray(raw.keybinds) && raw.keybinds.length) {
      const byId = new Map(raw.keybinds.map((k) => [k.id, k]));
      merged.keybinds = base.keybinds.map((def) => (byId.has(def.id) ? { ...def, ...byId.get(def.id) } : def));
    }

    return merged;
  }

  function formatKeybind(kb) {
    if (!kb || !kb.code) return "Unbound";
    const parts = [];
    if (kb.ctrlKey) parts.push("Ctrl");
    if (kb.altKey) parts.push("Alt");
    if (kb.shiftKey) parts.push("Shift");
    if (kb.metaKey) parts.push("Meta");
    let keyName = kb.code;
    if (keyName.startsWith("Key")) keyName = keyName.slice(3);
    else if (keyName.startsWith("Digit")) keyName = keyName.slice(5);
    else if (keyName === "ArrowLeft") keyName = "←";
    else if (keyName === "ArrowRight") keyName = "→";
    else if (keyName === "ArrowUp") keyName = "↑";
    else if (keyName === "ArrowDown") keyName = "↓";
    else if (keyName === "Space") keyName = "Space";
    parts.push(keyName);
    return parts.join("+");
  }

  function isUrlAllowed(url, settings) {
    if (!url || !settings || !settings.enabled) return false;
    let host = "";
    try {
      const u = new URL(url);
      host = u.hostname;
    } catch {
      return false;
    }

    if (Array.isArray(settings.disabledHosts) && settings.disabledHosts.includes(host)) {
      return false;
    }

    const list = Array.isArray(settings.allowlist) ? settings.allowlist : [];
    if (!list.length) return true;
    return list.some((prefix) => {
      const trimmed = (prefix || "").trim();
      return trimmed && url.startsWith(trimmed);
    });
  }

  function formatRemainingTime(video, rate) {
    if (!video || !isFinite(video.duration) || video.duration <= 0) return "";
    const effectiveRate = rate && rate > 0 ? rate : video.playbackRate || 1;
    const rawLeft = Math.max(0, video.duration - (video.currentTime || 0));
    const realLeft = rawLeft / effectiveRate;
    const totalSec = Math.round(realLeft);
    const hrs = Math.floor(totalSec / 3600);
    const mins = Math.floor((totalSec % 3600) / 60);
    const secs = totalSec % 60;
    const pad = (n) => String(n).padStart(2, "0");
    return hrs > 0 ? `${hrs}:${pad(mins)}:${pad(secs)} left` : `${mins}:${pad(secs)} left`;
  }

  window.SpeedCraftDefaults = {
    DEFAULT_ALLOWLIST,
    DEFAULT_KEYBINDS,
    DEFAULT_SETTINGS,
    deepClone,
    mergeSettings,
    formatKeybind,
    isUrlAllowed,
    formatRemainingTime
  };
})();
