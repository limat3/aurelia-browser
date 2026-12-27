(() => {
  const D = window.SpeedCraftDefaults;
  if (!D) return;

  let settings = D.deepClone(D.DEFAULT_SETTINGS);
  let active = false;
  let lastHoveredVideo = null;
  let osdTimer = null;
  let osdEl = null;
  let cinemaOverlay = null;
  let cinemaTarget = null;
  let cinemaActive = false;
  let fsState = null; // { el, video, width, height } while something is fullscreen
  let fsZoom = null; // the running zoom
  let scanTimer = 0;
  let bezelTimer = null;

  const observedVideos = new WeakSet();

  // ---- Settings & Activation ----

  function loadSettings(cb) {
    chrome.storage.sync.get("settings", (res) => {
      settings = D.mergeSettings(res && res.settings);
      active = D.isUrlAllowed(location.href, settings);
      syncShorts();
      if (active) {
        applySpeedToAllVideos(settings.currentSpeed);
        syncAutoPip();
      } else {
        disableAutoPip();
        exitCinema();
      }
      if (typeof cb === "function") cb();
    });
  }

  function saveSettings(partial) {
    settings = D.mergeSettings({ ...settings, ...partial });
    chrome.storage.sync.set({ settings });
  }

  chrome.storage.onChanged.addListener((changes, area) => {
    if (area === "sync" && changes.settings) {
      settings = D.mergeSettings(changes.settings.newValue);
      active = D.isUrlAllowed(location.href, settings);
      syncShorts();
      if (active) {
        applySpeedToAllVideos(settings.currentSpeed);
        syncAutoPip();
      } else {
        disableAutoPip();
        exitCinema();
      }
    }
  });

  // CSS does the hiding, so it also covers items YouTube loads later.
  function syncShorts() {
    // an attribute, because YouTube can overwrite the class list while loading
    document.documentElement.toggleAttribute("data-sc-hide-shorts", Boolean(active && settings.hideShorts));
  }

  // ---- Video Discovery ----

  function getAllVideos() {
    const list = Array.from(document.querySelectorAll("video"));
    // Shallow shadow DOM check for players like some streaming sites
    document.querySelectorAll("*").forEach((el) => {
      if (el.shadowRoot) {
        el.shadowRoot.querySelectorAll("video").forEach((v) => list.push(v));
      }
    });
    return Array.from(new Set(list));
  }

  function getPrimaryVideo() {
    if (lastHoveredVideo && document.contains(lastHoveredVideo)) {
      return lastHoveredVideo;
    }
    const videos = getAllVideos().filter((v) => v.readyState >= 0);
    if (!videos.length) return null;

    // Prefer playing video with largest visible area
    let best = null;
    let bestScore = -1;
    for (const v of videos) {
      const rect = v.getBoundingClientRect();
      const area = Math.max(0, rect.width) * Math.max(0, rect.height);
      const playingBonus = !v.paused && !v.ended ? 1e9 : 0;
      const score = playingBonus + area;
      if (score > bestScore) {
        bestScore = score;
        best = v;
      }
    }
    return best;
  }

  function attachVideo(v) {
    if (observedVideos.has(v)) return;
    observedVideos.add(v);

    v.addEventListener("mouseenter", () => {
      lastHoveredVideo = v;
    });

    v.addEventListener("loadedmetadata", () => {
      if (active && settings.currentSpeed) {
        setVideoRate(v, settings.currentSpeed);
      }
      if (active && settings.autoPip) {
        try {
          v.autoPictureInPicture = true;
        } catch {}
      }
    });

    v.addEventListener("play", () => {
      if (active && settings.currentSpeed && Math.abs(v.playbackRate - settings.currentSpeed) > 0.001) {
        setVideoRate(v, settings.currentSpeed);
      }
    });

    if (active) {
      setVideoRate(v, settings.currentSpeed);
      if (settings.autoPip) {
        try {
          v.autoPictureInPicture = true;
        } catch {}
      }
    }
  }

  function scanVideos() {
    getAllVideos().forEach(attachVideo);
  }

  // A scan walks the whole page, and sites like YouTube change it constantly: at most 4 scans a second.
  const observer = new MutationObserver(() => {
    scanTimer ||= setTimeout(() => {
      scanTimer = 0;
      scanVideos();
    }, 250);
  });

  // ---- OSD Indicator ----

  function ensureOsd() {
    const parent = document.fullscreenElement || document.documentElement;
    if (!osdEl) {
      osdEl = document.createElement("div");
      osdEl.id = "speedcraft-osd";
    }
    if (osdEl.parentElement !== parent) {
      parent.appendChild(osdEl);
    }

    const osd = settings.osd || D.DEFAULT_SETTINGS.osd;
    const offset = Number.isFinite(osd.offset) ? osd.offset : 0;
    const scale = Number.isFinite(osd.scale) ? osd.scale : 0.74;
    const rounding = Number.isFinite(osd.rounding) ? osd.rounding : 0;

    osdEl.style.left = `${offset}px`;
    osdEl.style.bottom = `${offset}px`;
    osdEl.style.borderRadius = `${rounding}px`;
    osdEl.style.transform = `scale(${scale})`;
    return osdEl;
  }

  function showOsd(mainText, subText) {
    if (!settings.osd || !settings.osd.enabled) return;
    const el = ensureOsd();
    el.textContent = "";
    const main = document.createElement("span");
    main.textContent = mainText;
    el.appendChild(main);

    if (subText) {
      const sub = document.createElement("span");
      sub.className = "sc-osd-muted";
      sub.textContent = `· ${subText}`;
      el.appendChild(sub);
    }

    el.classList.add("sc-visible");
    clearTimeout(osdTimer);
    const duration = (settings.osd && settings.osd.durationMs) || 1400;
    osdTimer = setTimeout(() => {
      if (osdEl) osdEl.classList.remove("sc-visible");
    }, duration);
  }

  function showSpeedOsd(video, rate) {
    const rounded = roundSpeed(rate);
    const left = settings.osd && settings.osd.showRemainingTime
      ? D.formatRemainingTime(video, rounded)
      : "";
    showOsd(`${rounded}x`, left);
  }

  // ---- Core Playback Actions ----

  function roundSpeed(val) {
    return Math.round(Math.min(16, Math.max(0.1, val)) * 100) / 100;
  }

  function setVideoRate(video, rate) {
    if (!video) return;
    const next = roundSpeed(rate);
    try {
      video.playbackRate = next;
    } catch {}
  }

  function applySpeedToAllVideos(rate) {
    const next = roundSpeed(rate);
    getAllVideos().forEach((v) => setVideoRate(v, next));
  }

  function setSpeed(rate, show = true) {
    const video = getPrimaryVideo();
    const next = roundSpeed(rate);
    const prev = settings.currentSpeed;
    const update = { currentSpeed: next };
    if (next !== 1) update.lastSpeed = next;
    else if (prev && prev !== 1) update.lastSpeed = prev;

    saveSettings(update);
    applySpeedToAllVideos(next);
    if (show) showSpeedOsd(video, next);
  }

  function adjustSpeed(delta) {
    const video = getPrimaryVideo();
    const current = video ? video.playbackRate : settings.currentSpeed;
    setSpeed(current + delta, true);
  }

  function toggleSpeed() {
    const video = getPrimaryVideo();
    const current = video ? video.playbackRate : settings.currentSpeed;
    if (Math.abs(current - 1) > 0.01) {
      saveSettings({ lastSpeed: roundSpeed(current) });
      setSpeed(1, true);
    } else {
      const target = settings.lastSpeed && settings.lastSpeed !== 1
        ? settings.lastSpeed
        : settings.defaultSpeed || 1.75;
      setSpeed(target, true);
    }
  }

  function seek(delta) {
    const video = getPrimaryVideo();
    if (!video) return;
    const next = Math.max(0, Math.min(video.duration || Infinity, (video.currentTime || 0) + delta));
    video.currentTime = next;
    const sign = delta >= 0 ? "+" : "";
    const left = settings.osd && settings.osd.showRemainingTime
      ? D.formatRemainingTime(video, video.playbackRate)
      : "";
    showOsd(`${sign}${delta}s`, left);
  }

  function adjustVolume(delta) {
    const video = getPrimaryVideo();
    if (!video) return;
    video.muted = false;
    const next = Math.round(Math.min(1, Math.max(0, video.volume + delta)) * 100) / 100;
    video.volume = next;
    showOsd(`Vol ${Math.round(next * 100)}%`);
  }

  function toggleMute() {
    const video = getPrimaryVideo();
    if (!video) return;
    video.muted = !video.muted;
    showOsd(video.muted ? "Muted" : `Vol ${Math.round(video.volume * 100)}%`);
  }

  // ---- Fullscreen (Safari-style zoom) ----
  // "fullscreenchange" fires before the first frame of the new layout is painted. The real video is
  // lifted into the top layer there and zoomed from its old place to its new one, hiding the site's
  // own layout jumps. Only translate, scale and opacity move, so a busy page can't make it stutter.

  const pageRects = new WeakMap(); // video or player around it -> its box in the page before fullscreen

  let pointer = null; // last mouse position in the page: shows where the page sits on the screen
  let pageColor = "#fff";

  window.addEventListener("pointermove", (e) => {
    if (document.fullscreenElement) return;
    pointer = { x: e.screenX, y: e.screenY, clientX: e.clientX, clientY: e.clientY };
  }, { capture: true, passive: true });

  function rememberPageRects() {
    if (!active || document.fullscreenElement) return;
    pageColor = getPageColor();
    for (const v of document.querySelectorAll("video")) {
      // any element around the video may be the one that goes fullscreen
      for (let el = v; el; el = el.parentElement) pageRects.set(el, el.getBoundingClientRect());
    }
  }
  // Going fullscreen always takes a click or a key press.
  window.addEventListener("pointerdown", rememberPageRects, true);
  window.addEventListener("keydown", rememberPageRects, true);

  function getPageColor() {
    for (const el of [document.documentElement, document.body, document.querySelector("ytd-app")]) {
      const color = el && getComputedStyle(el).backgroundColor;
      if (color && !/, 0\)$/.test(color)) return color;
    }
    return "#fff";
  }

  // How far the page's top-left corner is from the screen's: the browser's bars, and anything docked above them.
  // Call it while fullscreen, when the window starts at the screen's corner. Page zoom scales page pixels only.
  function getPageOffset() {
    if (!pointer) return { x: 0, y: 0 };
    const zoom = screen.width / innerWidth;
    return {
      x: (pointer.x - window.screenX) / zoom - pointer.clientX,
      y: (pointer.y - window.screenY) / zoom - pointer.clientY
    };
  }

  function moved(r, x, y) {
    return new DOMRect(r.x + x, r.y + y, r.width, r.height);
  }

  function largestVideo(root) {
    const area = (v) => v.offsetWidth * v.offsetHeight;
    return [...root.querySelectorAll("video")].sort((a, b) => area(b) - area(a))[0];
  }

  function isOnScreen(r) {
    return r.width >= 40 && r.height >= 40 && r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;
  }

  function getFsDurationMs() {
    const mode = settings.fullscreenTransition?.speed || "auto";
    if (mode === "fast") return 350;
    if (mode === "slow") return 750;
    if (mode === "auto" && window.matchMedia("(prefers-reduced-motion: reduce)").matches) return 0;
    return 550;
  }

  // from, to: video boxes in viewport coordinates.
  function zoomVideo(video, from, to, entering) {
    const ratio = video.videoWidth / video.videoHeight;
    const pictureWidth = (r) => Math.min(r.width, r.height * ratio);
    const view = new DOMRect(0, 0, innerWidth, innerHeight);
    const frame = (r) => ({
      translate: `${r.x + r.width / 2 - view.width / 2}px ${r.y + r.height / 2 - view.height / 2}px`,
      scale: pictureWidth(r) / pictureWidth(view)
    });
    const opts = { duration: getFsDurationMs(), easing: "cubic-bezier(0.32, 0.72, 0, 1)", fill: "both" };
    const backdrop = { ...opts, pseudoElement: "::backdrop" };
    const fsEl = document.fullscreenElement;

    // YouTube makes the whole page fullscreen: its old layout is gone, so dim from the page's colour instead.
    const wholePage = fsEl === document.documentElement;

    video.setAttribute("data-sc-zoom", entering && !wholePage ? "" : "black");
    if (video !== fsEl) {
      video.popover = "manual";
      video.showPopover();
    }
    const move = video.animate([from, to].map(frame), opts);
    const animations = [move];
    if (entering && !wholePage) {
      animations.push(fsEl.animate({ opacity: [0, 1] }, backdrop));
      if (video !== fsEl) animations.push(fsEl.animate({ opacity: [0, 1] }, opts));
    } else if (entering) {
      animations.push(video.animate({ backgroundColor: [pageColor, "#000"] }, backdrop));
    } else {
      animations.push(video.animate({ opacity: [1, 0] }, backdrop));
    }

    const zoom = {
      video,
      stop() {
        if (fsZoom !== zoom) return;
        fsZoom = null;
        animations.forEach((a) => a.cancel());
        video.popover = null;
        video.removeAttribute("data-sc-zoom");
      }
    };
    fsZoom = zoom;
    move.onfinish = zoom.stop;
  }

  function onFullscreenZoom(fsEl) {
    const last = fsState;
    const video = !fsEl ? last?.video : fsEl.matches("video") ? fsEl : largestVideo(fsEl);
    // Switched back mid-zoom: carry on from where the video is now.
    const current = fsZoom && fsZoom.video === video ? video.getBoundingClientRect() : null;
    fsZoom?.stop();
    const offset = fsEl ? getPageOffset() : last?.offset;
    fsState = fsEl ? { el: fsEl, video, offset, width: innerWidth, height: innerHeight } : null;

    // An embedded frame can't draw outside itself or see where it sits on the page.
    if (!active || !settings.fullscreenTransition?.enabled || !getFsDurationMs() || window !== window.top) return;
    if (!video?.isConnected || !video.videoWidth || (fsEl && last)) return;

    const page = pageRects.get(video);
    if (fsEl) {
      const from = current || page;
      if (from && isOnScreen(from)) zoomVideo(video, moved(from, offset.x, offset.y), new DOMRect(0, 0, innerWidth, innerHeight), true);
      return;
    }
    // Sites resize the video itself a little later, but its player is already back in place.
    const player = last.el.getBoundingClientRect();
    const oldPlayer = pageRects.get(last.el);
    const to = page && oldPlayer
      ? new DOMRect(player.x + page.x - oldPlayer.x, player.y + page.y - oldPlayer.y, page.width, page.height)
      : player;
    const from = current || new DOMRect(0, 0, last.width, last.height);
    if (isOnScreen(to)) zoomVideo(video, moved(from, -offset.x, -offset.y), to, false);
  }

  function toggleFullscreen() {
    const video = getPrimaryVideo();
    if (!video) return;
    // Enter through YouTube's own button so its layout stays correct. Exit directly, like Esc:
    // the button can lose track and ask to enter again.
    const ytButton = video.closest(".html5-video-player")?.querySelector(".ytp-fullscreen-button");
    if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
    else if (ytButton) ytButton.click();
    else (video.closest(".watch-video, .player-container") || video).requestFullscreen().catch(() => {});
  }

  // YouTube's big play/pause icon flashes on each click of a double-click; hide it for mouse clicks.
  function hideBezel() {
    document.documentElement.classList.add("sc-hide-bezel");
    clearTimeout(bezelTimer);
    bezelTimer = setTimeout(() => document.documentElement.classList.remove("sc-hide-bezel"), 1200);
  }
  window.addEventListener("pointerdown", (e) => {
    if (active && settings.fullscreenTransition?.enabled && e.target.closest?.(".html5-video-container")) hideBezel();
  }, true);

  document.addEventListener("fullscreenchange", () => {
    const fsEl = document.fullscreenElement;
    if (osdEl && osdEl.parentElement) {
      const parent = fsEl || document.documentElement;
      if (osdEl.parentElement !== parent) parent.appendChild(osdEl);
    }

    onFullscreenZoom(fsEl);
  });

  // ---- PiP & Auto-PiP ----

  async function togglePip() {
    const video = getPrimaryVideo();
    if (!video) return;
    try {
      if (document.pictureInPictureElement) {
        await document.exitPictureInPicture();
        showOsd("PiP off");
      } else {
        await video.requestPictureInPicture();
        showOsd("PiP on");
      }
    } catch {
      showOsd("PiP unavailable");
    }
  }

  function syncAutoPip() {
    const enabled = Boolean(active && settings.autoPip);
    getAllVideos().forEach((v) => {
      try {
        v.autoPictureInPicture = enabled;
      } catch {}
    });

    if ("mediaSession" in navigator) {
      try {
        if (enabled) {
          navigator.mediaSession.setActionHandler("enterpictureinpicture", () => {
            const v = getPrimaryVideo();
            if (v && !document.pictureInPictureElement) {
              v.requestPictureInPicture().catch(() => {});
            }
          });
        } else {
          navigator.mediaSession.setActionHandler("enterpictureinpicture", null);
        }
      } catch {}
    }
  }

  function disableAutoPip() {
    getAllVideos().forEach((v) => {
      try {
        v.autoPictureInPicture = false;
      } catch {}
    });
    if ("mediaSession" in navigator) {
      try {
        navigator.mediaSession.setActionHandler("enterpictureinpicture", null);
      } catch {}
    }
  }

  // ---- Cinema Mode ----

  function exitCinema() {
    if (cinemaOverlay) {
      cinemaOverlay.classList.remove("sc-visible");
      setTimeout(() => {
        if (cinemaOverlay && cinemaOverlay.parentElement) cinemaOverlay.remove();
      }, 220);
    }
    if (cinemaTarget) {
      cinemaTarget.classList.remove("speedcraft-cinema-target");
      cinemaTarget = null;
    }
    cinemaActive = false;
  }

  function toggleCinema() {
    const video = getPrimaryVideo();
    if (!video) return;
    if (cinemaActive) {
      exitCinema();
      showOsd("Cinema off");
      return;
    }

    if (!cinemaOverlay) {
      cinemaOverlay = document.createElement("div");
      cinemaOverlay.id = "speedcraft-cinema-overlay";
      cinemaOverlay.addEventListener("click", () => {
        exitCinema();
        showOsd("Cinema off");
      });
    }
    cinemaOverlay.style.background = `rgba(0, 0, 0, ${settings.cinemaOpacity ?? 0.85})`;
    document.body.appendChild(cinemaOverlay);

    cinemaTarget = video.closest(".html5-video-player, .watch-video, .player-container") || video;
    cinemaTarget.classList.add("speedcraft-cinema-target");
    requestAnimationFrame(() => cinemaOverlay.classList.add("sc-visible"));
    cinemaActive = true;
    showOsd("Cinema on");
  }

  // ---- Screenshot (Download PNG + Copy to Clipboard) ----

  function sanitizeFilename(str) {
    return (str || "video")
      .replace(/[<>:"/\\|?*]+/g, "")
      .replace(/\s+/g, "-")
      .slice(0, 48);
  }

  function formatTimestamp(sec) {
    const total = Math.floor(sec || 0);
    const m = Math.floor(total / 60);
    const s = total % 60;
    return `${String(m).padStart(2, "0")}-${String(s).padStart(2, "0")}`;
  }

  function takeScreenshot() {
    const video = getPrimaryVideo();
    if (!video || !video.videoWidth || !video.videoHeight) {
      showOsd("No video frame");
      return;
    }

    const canvas = document.createElement("canvas");
    canvas.width = video.videoWidth;
    canvas.height = video.videoHeight;
    const ctx = canvas.getContext("2d");
    try {
      ctx.drawImage(video, 0, 0, canvas.width, canvas.height);
    } catch {
      showOsd("Screenshot blocked", "CORS/DRM");
      return;
    }

    let blobPromise;
    try {
      blobPromise = new Promise((resolve, reject) => {
        canvas.toBlob((blob) => {
          if (blob) resolve(blob);
          else reject(new Error("tainted"));
        }, "image/png");
      });
    } catch {
      showOsd("Screenshot blocked", "CORS/DRM");
      return;
    }

    blobPromise
      .then(async (blob) => {
        const title = sanitizeFilename(document.title);
        const ts = formatTimestamp(video.currentTime);
        const filename = `frame-${title}-${ts}.png`;

        // 1. Download PNG
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = filename;
        document.body.appendChild(a);
        a.click();
        a.remove();
        setTimeout(() => URL.revokeObjectURL(url), 1500);

        // 2. Copy to clipboard
        let copied = false;
        if (navigator.clipboard && window.ClipboardItem) {
          try {
            await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
            copied = true;
          } catch {}
        }

        showOsd(copied ? "Saved + Copied" : "Saved PNG", copied ? filename.slice(0, 22) : "clipboard denied");
      })
      .catch(() => {
        showOsd("Screenshot blocked", "CORS/DRM");
      });
  }

  // ---- Input / Keybind Matching ----

  function isTypingContext(target) {
    if (!target) return false;
    const tag = (target.tagName || "").toLowerCase();
    if (tag === "input" || tag === "textarea" || tag === "select") return true;
    if (target.isContentEditable) return true;
    const role = target.getAttribute && target.getAttribute("role");
    if (role === "textbox" || role === "searchbox") return true;
    return false;
  }

  function matchesKeybind(e, kb) {
    if (!kb || !kb.enabled || !kb.code) return false;
    if (e.code !== kb.code) return false;
    return (
      Boolean(e.shiftKey) === Boolean(kb.shiftKey) &&
      Boolean(e.ctrlKey) === Boolean(kb.ctrlKey) &&
      Boolean(e.altKey) === Boolean(kb.altKey) &&
      Boolean(e.metaKey) === Boolean(kb.metaKey)
    );
  }

  function runCommand(id) {
    switch (id) {
      case "speedDown":
        adjustSpeed(-(settings.speedSmallStep || 0.25));
        break;
      case "speedUp":
        adjustSpeed(settings.speedSmallStep || 0.25);
        break;
      case "speedToggle":
        toggleSpeed();
        break;
      case "seekBack":
        seek(-(settings.seekStep || 5));
        break;
      case "seekForward":
        seek(settings.seekStep || 5);
        break;
      case "volumeUp":
        adjustVolume(settings.volumeStep || 0.2);
        break;
      case "volumeDown":
        adjustVolume(-(settings.volumeStep || 0.2));
        break;
      case "mute":
        toggleMute();
        break;
      case "fullscreen":
        toggleFullscreen();
        break;
      case "pip":
        togglePip();
        break;
      case "cinema":
        toggleCinema();
        break;
      case "skipIntro":
        seek(settings.skipIntroSeconds || 85);
        break;
      case "screenshot":
        takeScreenshot();
        break;
    }
  }

  window.addEventListener(
    "keydown",
    (e) => {
      if (!active) return;
      if (isTypingContext(e.target)) return;

      const video = getPrimaryVideo();
      if (!video) return;

      const keybinds = settings.keybinds || [];
      for (const kb of keybinds) {
        if (matchesKeybind(e, kb)) {
          e.preventDefault();
          e.stopImmediatePropagation();
          runCommand(kb.id);
          return;
        }
      }
    },
    true
  );

  // ---- Hold Right Button + Scroll = Speed; Middle Click = Toggle ----

  function isPointOverVideo(clientX, clientY, video) {
    if (!video) return false;
    const rect = video.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return false;
    return (
      clientX >= rect.left &&
      clientX <= rect.right &&
      clientY >= rect.top &&
      clientY <= rect.bottom
    );
  }

  let middleHeld = false; // middle button went down on a video
  let right = null; // set when the right button goes down on a video

  function claim(e) {
    e.preventDefault();
    e.stopImmediatePropagation();
  }

  window.addEventListener("mousedown", (e) => {
    if (e.button !== 1 && e.button !== 2) return;
    middleHeld = false;
    right = null;
    if (!active || !settings.scrollSpeedEnabled) return;
    // Links keep their normal middle-click (open in new tab).
    if (e.button === 1 && e.target.closest?.("a")) return;
    const video = document.fullscreenElement
      ? getPrimaryVideo()
      : getAllVideos().find((v) => isPointOverVideo(e.clientX, e.clientY, v));
    if (!video) return;
    lastHoveredVideo = video;
    if (e.button === 2) {
      right = { scrolled: false };
      return;
    }
    middleHeld = true;
    claim(e); // also stops the browser's autoscroll
  }, true);

  window.addEventListener("wheel", (e) => {
    // e.buttons & 2 = still held, in case the release happened outside the page
    if (!right || !(e.buttons & 2) || !e.deltaY) return;
    claim(e);
    right.scrolled = true;
    const step = settings.mouseScrollStep || 0.25;
    adjustSpeed(e.deltaY < 0 ? step : -step);
  }, { passive: false, capture: true });

  // The menu opens on release: block it only if this hold changed the speed.
  window.addEventListener("contextmenu", (e) => {
    if (right?.scrolled) claim(e);
    right = null;
  }, true);

  window.addEventListener("mouseup", (e) => {
    if (e.button !== 1 || !middleHeld) return;
    claim(e);
    toggleSpeed();
  }, true);

  window.addEventListener("auxclick", (e) => {
    if (e.button !== 1 || !middleHeld) return;
    claim(e);
    middleHeld = false;
  }, true);

  // ---- Popup Messaging ----

  chrome.runtime.onMessage.addListener((msg, sender, sendResponse) => {
    if (!msg || !msg.type) return;

    if (msg.type === "GET_STATUS") {
      const video = getPrimaryVideo();
      sendResponse({
        hasVideo: Boolean(video),
        speed: video ? roundSpeed(video.playbackRate) : settings.currentSpeed,
        remaining: video ? D.formatRemainingTime(video, video.playbackRate) : "",
        muted: video ? Boolean(video.muted) : false,
        pip: Boolean(document.pictureInPictureElement),
        cinema: cinemaActive,
        autoPip: Boolean(settings.autoPip),
        host: location.hostname,
        active
      });
      return;
    }

    if (msg.type === "SET_SPEED") {
      setSpeed(msg.speed, true);
      const video = getPrimaryVideo();
      sendResponse({
        speed: roundSpeed(msg.speed),
        remaining: video ? D.formatRemainingTime(video, msg.speed) : ""
      });
      return;
    }

    if (msg.type === "RUN_COMMAND") {
      runCommand(msg.command);
      const video = getPrimaryVideo();
      sendResponse({
        ok: true,
        muted: video ? Boolean(video.muted) : false,
        pip: Boolean(document.pictureInPictureElement),
        cinema: cinemaActive
      });
      return;
    }
  });

  // ---- Init ----

  loadSettings(() => {
    scanVideos();
    observer.observe(document.documentElement, { childList: true, subtree: true });
  });
})();
